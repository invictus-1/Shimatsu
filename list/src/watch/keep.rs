// SPDX-License-Identifier: GPL-3.0-only

//! The part of automatic watching that stays. It sleeps until a program comes or changes, waits until its setup is done,
//! and lets a short-lived helper look. What it knows is on disk while something is going on, so a restart or a power cut
//! in the middle loses nothing that Windows still knows.
use super::{always::*, books::{self, Books}, esc, journal::Log, put, unesc, Sure};
use crate::find::scan::tasks;
use shimatsu_core::World;
use std::{sync::{atomic::{AtomicBool, Ordering::Relaxed}, Mutex}, time::{Duration, Instant}};

// ---- when to look ----

/// What there is to see at one moment.
#[derive(Default)]
pub struct Sight {
    /// Windows' list of programs changed.
    pub rang: bool,
    pub running: Vec<Process>,
    /// Windows' installer is at work.
    pub works: bool,
    /// Shimatsu's window is removing or watching something itself.
    pub busy: bool,
    /// A game or film fills the screen, or the battery runs.
    pub hold: bool,
}
#[derive(Debug, PartialEq)]
pub enum Do { Sleep, Look }
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Phase {
    #[default]
    Quiet,
    /// Something came. `moved`: when a setup last did something.
    Coming { rang: u64, moved: u64, due: u64 },
    /// Noted already, but its setup is still open.
    Open { since: u64, gone: Option<u64> },
}
/// After the last sign of life, when no setup is left.
const CALM: u64 = 15;
/// A setup that is open but writes nothing this long is on its last page, or forgotten.
const STILL: u64 = 180;
/// After this long it's looked at in any case. What comes later is added.
const LONG: u64 = 1800;
const HOLD: u64 = 4 * 3600;
const GIVE_UP: u64 = 12 * 3600;

/// Decides when to look. Times in seconds, from any start.
#[derive(Default)]
pub struct Waiter { pub phase: Phase, pub runs: Vec<Process>, pub again: Vec<String>, last: (u64, usize), busy: Option<u64> }
impl Waiter {
    pub fn see(&mut self, t: u64, s: &Sight) -> Do {
        if s.rang { self.phase = match self.phase { Phase::Coming { rang, due, .. } => Phase::Coming { rang, moved: t, due }, _ => Phase::Coming { rang: t, moved: t, due: 0 } }; }
        if self.phase == Phase::Quiet { return Do::Sleep; }
        for p in &s.running { if !self.runs.iter().any(|r| r.file == p.file && (r.since == p.since || r.id == p.id)) { self.runs.push(p.clone()); } }
        let there = !s.running.is_empty() || s.works;
        let life = (s.running.iter().map(|p| p.wrote).sum(), s.running.len());
        let moves = life != self.last || s.works || s.busy;
        self.last = life;
        match &mut self.phase {
            Phase::Quiet => Do::Sleep,
            Phase::Coming { rang, moved, due } => {
                if moves { *moved = t; }
                // The window works itself. After that it has to be calm for a moment, too, but the waiting doesn't begin anew.
                if s.busy { self.busy = Some(t); return Do::Sleep; }
                let (still, long) = (t - *moved, t - *rang);
                if (long < LONG || self.busy.is_some_and(|b| t - b < CALM)) && still < if there { STILL } else { CALM } { return Do::Sleep; }
                if *due == 0 { *due = t; }
                if s.hold && t - *due < HOLD { Do::Sleep } else { Do::Look }
            }
            Phase::Open { since, gone } => {
                if there {
                    *gone = None;
                    if t - *since >= GIVE_UP { *self = Waiter::default(); }
                    return Do::Sleep;
                }
                let g = *gone.get_or_insert(t);
                if t - g < CALM || s.busy || s.hold && t - g < HOLD { Do::Sleep } else { Do::Look }
            }
        }
    }
    /// After a look. `noted`: the programs it wrote down. `open`: their setup is still there. It keeps its beginning: a long
    /// setup may make its own entry only at the end, and what was noted already isn't noted twice.
    pub fn looked(&mut self, t: u64, open: bool, noted: Vec<String>) {
        for n in noted { if !self.again.contains(&n) { self.again.push(n); } }
        if !open || self.again.is_empty() { *self = Waiter::default(); return; }
        self.phase = Phase::Open { since: t, gone: None };
    }
    /// How long to the next look around, in milliseconds. `None`: as the journal wants it.
    fn pace(&self, t: u64, hold: bool) -> Option<u32> {
        match self.phase {
            Phase::Quiet => None,
            Phase::Coming { due, .. } if due > 0 && hold => Some(30_000),
            Phase::Coming { rang, .. } => Some(if t - rang < 120 { 1_000 } else { 3_000 }),
            Phase::Open { gone: None, .. } => Some(15_000),
            Phase::Open { .. } => Some(3_000),
        }
    }
}

/// Better not now: a game, a film or a presentation fills the screen, or the laptop runs on its battery.
fn hold() -> bool {
    use windows_sys::Win32::{System::Power::*, UI::Shell::*};
    unsafe {
        let mut n = 0;
        if SHQueryUserNotificationState(&mut n) >= 0 && [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&n) { return true; }
        let mut p: SYSTEM_POWER_STATUS = std::mem::zeroed();
        GetSystemPowerStatus(&mut p) != 0 && p.ACLineStatus == 0
    }
}

// ---- what it knows, on disk and for the helper ----

#[derive(Default, Debug)]
pub struct Known {
    pub told: Told,
    /// A setup that began before this has nothing to do with what comes now.
    pub floor: u64,
    /// Something was going on.
    pub active: bool,
    pub log: Log,
}
const HEAD: &str = "Shimatsu waits\t1";
impl Known {
    pub fn text(&self) -> String {
        let mut o = format!("{HEAD}\nawake\t{}\nfloor\t{}\nactive\t{}\n", self.told.awake, self.floor, self.active as u8);
        for r in &self.told.setups { o += &format!("run\t{}\t{}\n", r.since, esc(&r.file)); }
        for a in &self.told.again { o += &format!("again\t{}\n", esc(a)); }
        o + "\n" + &self.log.text() + "end\n"
    }
    /// `None` if it isn't whole.
    pub fn parse(t: &str) -> Option<Known> {
        let t = t.strip_suffix("\nend\n")?;
        let (head, log) = t.split_once("\n\n").unwrap_or((t, ""));
        let mut l = head.lines();
        if l.next()? != HEAD { return None; }
        let mut k = Known { log: Log::parse(log), ..Known::default() };
        for line in l {
            match line.split('\t').collect::<Vec<_>>()[..] {
                ["awake", n] => k.told.awake = n.parse().ok()?,
                ["floor", n] => k.floor = n.parse().ok()?,
                ["active", n] => k.active = n == "1",
                ["run", n, f] => { let file = unesc(f); k.told.setups.push(Process { id: 0, parent: 0, name: file.rsplit('\\').next().unwrap_or("").into(), since: n.parse().ok()?, file, wrote: 0 }) }
                ["again", a] => k.told.again.push(unesc(a)),
                _ => {}
            }
        }
        Some(k)
    }
    pub fn load() -> Option<Known> { Known::parse(&std::fs::read_to_string(folder().join(FILE)).ok()?) }
    pub fn save(&self) -> std::io::Result<()> { put(&folder().join(FILE), self.text().as_bytes()) }
}
const FILE: &str = "waiting.txt";
const PAUSED: &str = "paused";
/// All that may lie there. `trouble` is the tray part's own.
pub const FILES: [&str; 6] = ["before.bin", "before.bin.new", FILE, "waiting.txt.new", PAUSED, "trouble"];
/// Paused by the person. Stays so after a restart, until they say otherwise.
pub fn paused() -> bool { folder().join(PAUSED).exists() }
pub fn set_paused(on: bool) -> std::io::Result<()> {
    let f = folder().join(PAUSED);
    if on { std::fs::create_dir_all(folder())?; std::fs::write(f, "") } else { match std::fs::remove_file(f) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e), _ => Ok(()) } }
}
/// What it remembers of this PC goes when it's turned off. The lists of programs stay.
pub fn forget() { for f in FILES { let _ = std::fs::remove_file(folder().join(f)); } let _ = std::fs::remove_dir(folder()); }

// ---- the helper ----

/// Half-written lists from a power cut. Only names that only Shimatsu gives, and only once nobody can still be at them.
fn drop_halves(dir: &std::path::Path, old: u64) {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        let ours = name.strip_suffix(".part").and_then(|n| n.split_once('-')).is_some_and(|(a, b)| number(a) && number(b));
        let quiet = || f.metadata().ok().filter(|m| m.is_file()).and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|e| e.as_secs() >= old);
        if ours && quiet() { let _ = std::fs::remove_file(f.path()); }
    }
}

/// A program it wrote down.
#[derive(Clone, Debug, PartialEq)]
pub struct Noted { pub key: String, pub certain: usize, pub unsure: usize, pub name: String, /// New, and seen as it came: no update, and not found afterwards.
    pub first: bool, /// The name of its list.
    pub file: String }
impl Noted {
    fn line(&self) -> String { format!("noted\t{}\t{}\t{}\t{}\t{}\t{}", esc(&self.key), self.certain, self.unsure, esc(&self.name), self.first as u8, esc(&self.file)) }
    fn read(l: &str) -> Option<Noted> { match l.split('\t').collect::<Vec<_>>()[..] { ["noted", k, c, u, n, first, f] => Some(Noted { key: unesc(k), certain: c.parse().ok()?, unsure: u.parse().ok()?, name: unesc(n), first: first == "1", file: unesc(f) }), _ => None } }
}
const DONE: &str = "done";
/// The helper's whole work. It has its own short life, so the part that stays never needs much memory.
/// `first`: remembers how things are. `look`: what is new since then. Nothing comes back if it failed.
pub fn work(what: &str, told: &str) -> Option<String> {
    const HANDS: usize = 2;
    super::always::CALM.store(true, Relaxed);
    let t = World::here().ok()?;
    let time = windows_now();
    let list = programs(&t);
    let jobs: Vec<String> = tasks().into_iter().map(|t| t.0).collect();
    drop_halves(&super::folder(), 24 * 3600);
    let before = Books::load();
    let Some(mut before) = before.filter(|_| what == "look") else {
        let (b, _, _) = books::look(books::places(&t.sid), None, time, HANDS);
        b.with(marks(&list), jobs).save().ok()?;
        return Some(DONE.into());
    };
    // The clock was set back: no time in the registry says anything any more.
    if before.time > time + 60 * SECOND { before.time = 0; }
    let known = Known::parse(told)?;
    let (b, new, _) = books::look(books::places(&t.sid), Some(&before), time, HANDS);
    let (found, lost) = records(&before, &new, &known.log, &list, &known.told, &super::all());
    let mut out = String::new();
    for mut r in found {
        // First the lists, then the books: cut off between the two, the next look finds the same again and adds nothing twice.
        r.save().ok()?;
        let n = |s: Sure| r.entries.iter().filter(|e| e.sure == s).count();
        out += &(Noted { key: r.keys.first().cloned().unwrap_or_default(), certain: n(Sure::Certain), unsure: n(Sure::Probably), name: r.name.clone(), first: r.adds.is_empty() && r.auto == super::Auto::Seen && !r.keys.iter().any(|k| before.programs.iter().any(|b| b.0 == *k))
            // Parts that Windows' own list leaves out aren't programs anybody installed.
            && list.iter().any(|p| p.hidden.is_none() && p.keys.iter().any(|k| r.keys.iter().any(|q| q.eq_ignore_ascii_case(&shimatsu_core::names::show(k))))), file: r.file.file_name().map_or_else(String::new, |f| f.to_string_lossy().into_owned()) }.line() + "\n");
    }
    // Another setup began meanwhile. Its first traces would be in the new books already, and nobody would see them as new.
    let more = setups(time).iter().any(|p| !known.told.setups.iter().any(|s| s.file == p.file));
    (if more { before } else { b }).with(marks(&list), jobs).save().ok()?;
    Some(format!("{out}lost\t{lost}\nkept\t{}\n{DONE}", more as u8))
}
/// What the helper said, if it came to its end.
pub fn heard(said: &str) -> Option<Vec<Noted>> { (said.lines().last() == Some(DONE)).then(|| said.lines().filter_map(Noted::read).collect()) }

/// Starts the helper, tells it what it needs and waits for its answer, but not for ever.
pub fn ask(exe: &std::path::Path, args: &[&str], told: &str) -> Option<String> {
    use std::{io::{Read, Write}, process::*};
    let mut c = Command::new(exe).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let (mut to, mut from) = (c.stdin.take()?, c.stdout.take()?);
    let told = told.as_bytes().to_vec();
    std::thread::spawn(move || { let _ = to.write_all(&told); });
    let (send, said) = std::sync::mpsc::channel();
    std::thread::spawn(move || { let mut s = String::new(); let ok = from.read_to_string(&mut s).is_ok(); let _ = send.send(ok.then_some(s)); });
    for _ in 0..3000 {
        match said.recv_timeout(Duration::from_millis(200)) {
            Ok(s) => return c.wait().ok().filter(|e| e.success()).and(s),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if !STOP.load(Relaxed) => {}
            Err(_) => break,
        }
    }
    let _ = c.kill();
    let _ = c.wait();
    None
}

// ---- staying ----

pub static STOP: AtomicBool = AtomicBool::new(false);
pub static PAUSE: AtomicBool = AtomicBool::new(false);
static CALL: Mutex<Option<Call>> = Mutex::new(None);
/// After changing one of these two.
pub fn call() { if let Some(c) = *CALL.lock().unwrap() { c.ring(); } }

pub enum Said<'a> { Noted(&'a [Noted]), /// The helper didn't come to its end, three times.
    Failed, Words(String) }
pub struct Hands<'a> {
    /// Starts the helper and gives back what it said.
    pub help: &'a dyn Fn(&str, &str) -> Option<String>,
    pub busy: &'a dyn Fn() -> bool,
    pub say: &'a dyn Fn(Said),
}

/// Did the person sign in just now? The desktop's age says so; the PC's doesn't, with Windows' fast startup.
fn fresh() -> bool { let now = windows_now(); processes().iter().filter(|p| p.name.eq_ignore_ascii_case("explorer.exe")).map(|p| p.since).min().is_some_and(|s| now.saturating_sub(s) < 300 * SECOND) }
/// How long until the journal is read again: the less, the faster it fills.
fn pause(part: f64, slept: f64) -> u32 { if part <= 0.0 { 15_000 } else { (slept.max(1.0) * 0.2 / part * 1000.0).clamp(5_000.0, 15_000.0) as u32 } }

/// Until `STOP`. Its own thread, please.
pub fn run(h: &Hands) {
    // Only for the names and versions in Windows' list. The helper, which decides what belongs to whom, knows everything.
    let Ok(world) = World::folders() else { (h.say)(Said::Failed); return };
    let words = |s: String| (h.say)(Said::Words(s));
    let born = Instant::now();
    let mut bell = Bell::new();
    *CALL.lock().unwrap() = Some(bell.call());
    // Just signed in: everything starts now, and this can wait. Not if it was turned on this moment.
    let mut rest = if fresh() && folder().join("before.bin").exists() { 60 } else { 0 };
    'afresh: loop {
        let mut begun = None;
        if PAUSE.load(Relaxed) { forget_waiting(); begun = through_pause(h, &mut bell); rest = 0; }
        if STOP.load(Relaxed) { return; }
        let (log, here) = begun.unwrap_or_else(|| { let now = windows_now(); (Log::begin(now), now) });
        let mut awake = here;
        let mut w = Waiter::default();
        let (mut log, mut floor) = (log, awake);
        let mut was = Books::marks();
        if was.is_some() {
            if let Some(k) = Known::load() {
                (log, floor) = (k.log, k.floor);
                log.more(awake);
                if k.active { (awake, w.runs, w.again) = (k.told.awake, k.told.setups, k.told.again); w.phase = Phase::Coming { rang: 0, moved: 0, due: 0 }; }
            }
        }
        let (mut read, mut read_next) = (Instant::now(), 0u32);
        let (mut names, mut tidy, mut fails, mut wait_until) = (None::<Instant>, Instant::now(), 0u64, 0u64);
        let mut rang = false;
        loop {
            let t = born.elapsed().as_secs();
            if STOP.load(Relaxed) { save(&w, &log, awake, floor); return; }
            if PAUSE.load(Relaxed) { continue 'afresh; }
            // The journal forgets, so it's read in time.
            if read.elapsed().as_millis() as u32 >= read_next {
                let part = log.read(windows_now());
                if part > 0.5 { words(format!("{:.0} % of the journal went by", part * 100.0)); }
                read_next = if w.phase == Phase::Quiet { pause(part, read.elapsed().as_secs_f64()) } else { 5_000 };
                read = Instant::now();
            }
            if t >= rest && t >= wait_until {
                if was.is_none() {
                    // Nothing to compare with yet, or it was damaged.
                    let now = windows_now();
                    let done = (h.help)("first", "").as_deref().and_then(heard).is_some();
                    if STOP.load(Relaxed) { return; }
                    if done { was = Books::marks(); floor = now; words("first look done".into()); fails = 0; }
                    if was.is_none() { fails += 1; wait_until = t + 600 * fails.min(6); if fails == 3 { (h.say)(Said::Failed); } }
                }
                // The names alone, in case the bell doesn't ring, and once at the start.
                if w.phase == Phase::Quiet && was.is_some() && names.is_none_or(|n| n.elapsed() > Duration::from_secs(300)) {
                    names = Some(Instant::now());
                    log.more(windows_now());
                    if was.as_ref() != Some(&marks(&programs(&world))) { rang = true; }
                }
                if rang && w.phase == Phase::Quiet { floor = floor.max(windows_now().saturating_sub(3 * 3600 * SECOND)); save(&w, &log, awake, floor); }
                let mut s = Sight::default();
                if rang || w.phase != Phase::Quiet {
                    // The clock may have been set back.
                    if floor > windows_now() { floor = windows_now().saturating_sub(3 * 3600 * SECOND); }
                    // Windows' installer stays a while after its work, so it says itself when that is done.
                    let (packages, running): (Vec<Process>, Vec<Process>) = setups(floor).into_iter().partition(|p| p.name.eq_ignore_ascii_case("msiexec.exe"));
                    s = Sight { rang, running, works: installer_works(), busy: (h.busy)(), hold: hold() };
                    for p in packages { if p.file.to_lowercase().ends_with(".msi") && !w.runs.iter().any(|r| r.file == p.file) { w.runs.push(p); } }
                }
                let holds = s.hold;
                if was.is_some() && w.see(t, &s) == Do::Look {
                    let open = !s.running.is_empty() || s.works;
                    log.read(windows_now());
                    read = Instant::now();
                    for r in &w.runs { words(format!("setup seen: {}", r.file)); }
                    let now = windows_now();
                    save(&w, &log, awake, floor);
                    // Something was written to Windows' list, but no program came, went or has another version: nothing to look for.
                    // Unless a setup ran: it may have installed the same version over itself.
                    let same = w.again.is_empty() && w.runs.is_empty() && was.as_ref() == Some(&marks(&programs(&world)));
                    let said = if same { Some(format!("nothing new\n{DONE}")) } else { (h.help)("look", &known(&w, &log, awake, floor).text()) };
                    // Stopped meanwhile: no failure, and what it waited for is on disk.
                    if said.is_none() && STOP.load(Relaxed) { return; }
                    match said.as_deref().and_then(heard) {
                        Some(noted) => {
                            words(format!("looked{}: {}", if open { ", its setup is still open" } else { "" }, said.unwrap_or_default().replace('\n', " | ")));
                            w.looked(t, open, noted.iter().map(|n| n.key.clone()).collect());
                            // A setup that is still open is seen again when something else comes from it.
                            if w.phase == Phase::Quiet && !open { floor = now; }
                            // If something changed while it looked, the bell has rung or the names say so.
                            (was, names, fails) = (Books::marks(), None, 0);
                            if !noted.is_empty() { (h.say)(Said::Noted(&noted)); }
                        }
                        None => {
                            fails += 1;
                            words(format!("the helper failed, {fails}"));
                            // Not now, then. Three times, and it lets this one go.
                            if fails < 3 { wait_until = t + 300 * fails; } else { (h.say)(Said::Failed); w = Waiter::default(); fails = 0; wait_until = t + 3600; names = Some(Instant::now()); }
                        }
                    }
                    save(&w, &log, awake, floor);
                    tidy = Instant::now();
                    if w.phase == Phase::Quiet { awake = here; words(format!("waiting: {} changes read, {} kept", log.changes, log.kept())); }
                } else if (names.is_some() || was.is_some() && w.phase != Phase::Quiet) && fails == 0 && tidy.elapsed() > Duration::from_secs(if matches!(w.phase, Phase::Open { .. }) { 600 } else { 60 }) {
                    tidy = Instant::now();
                    let now = windows_now();
                    if w.phase == Phase::Quiet {
                        // Half an hour back is enough, or to where a setup began that is still running.
                        let runs = setups(now.saturating_sub(3 * 3600 * SECOND));
                        let first = runs.iter().map(|p| p.since.saturating_sub(60 * SECOND)).min().unwrap_or(now);
                        log.forget(first.min(now.saturating_sub(1800 * SECOND)));
                        if !runs.is_empty() { save(&w, &log, awake, floor); }
                    } else { save(&w, &log, awake, floor); }
                }
                rang = false;
                let next = w.pace(t, holds).unwrap_or(read_next).min(read_next.max(1000));
                rang |= bell.wait(next);
            } else { rang |= bell.wait(read_next.clamp(1000, 15_000)); }
        }
    }
}
fn known(w: &Waiter, log: &Log, awake: u64, floor: u64) -> Known { Known { told: Told { setups: w.runs.clone(), again: w.again.clone(), awake }, floor, active: w.phase != Phase::Quiet, log: log.clone() } }
/// If it can't be written, a restart in the middle knows less. Nothing else depends on it.
fn save(w: &Waiter, log: &Log, awake: u64, floor: u64) { let _ = known(w, log, awake, floor).save(); }
fn forget_waiting() { let _ = std::fs::remove_file(folder().join(FILE)); }
/// Sleeps through a pause, then remembers how things are now. The journal is read from before that on.
fn through_pause(h: &Hands, bell: &mut Bell) -> Option<(Log, u64)> {
    (h.say)(Said::Words("paused".into()));
    while PAUSE.load(Relaxed) && !STOP.load(Relaxed) { bell.wait(u32::MAX); }
    if STOP.load(Relaxed) { return None; }
    let now = windows_now();
    let log = Log::begin(now);
    // What came meanwhile isn't noted. If this fails, the old books have to go, or it would be.
    if (h.help)("first", "").as_deref().and_then(heard).is_none() { let _ = std::fs::remove_file(folder().join("before.bin")); }
    (h.say)(Said::Words("going on".into()));
    Some((log, now))
}

#[cfg(test)]
#[path = "keep_tests.rs"]
mod tests;
