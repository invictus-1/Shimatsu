// SPDX-License-Identifier: GPL-3.0-only

//! The real work, away from the window so it never freezes: reading the list, removing, cleaning, undoing.
//! The window asks; this answers with news, and wakes the window each time.
use crate::{problem_list::Problem, problems};
use shimatsu_core::{names::*, State, Vault, World};
use shimatsu_list::{self as list, find::{self, Found, Scan, Who}, watch, Program};
use shimatsu_remove::{self as remove, helper::Helper, run, startup::{self, Entry}, Before, Way};
use std::{
    sync::{atomic::{AtomicBool, Ordering::Relaxed}, mpsc, Arc},
    time::{Duration, Instant},
};

pub enum Ask {
    Extensions,
    List,
    /// These, one after the other; quietly where they allow it if there are several.
    /// The programs, and how quiet their uninstallers are: never (0), for several (1), whenever they can (2).
    Remove(Vec<Program>, u8, bool),
    /// Deletes for good what has been in the box longer than `KEEP` days.
    Tidy,
    /// What was ticked, by removal and by what was found.
    Clean(Vec<(usize, Vec<usize>)>),
    /// `true`: something newer is in the way, and goes into the box.
    Undo(String, bool),
    /// Deletes these for good from the box: lines of History, each with its jobs.
    Erase(Vec<String>),
    /// What starts by itself, read again.
    Startup,
    /// Turns one of those on or off.
    Turn(Entry, bool),
    /// What programs left behind that went long ago. The list before, if it was read already.
    Old,
    /// The answer to "it's still running", and to "its settings couldn't be saved": go on or not. With the number of the
    /// question that was on the screen: a click answers no other.
    Hang(bool, u32),
    /// Ask the programs that have leftovers open to close, then try those again.
    CloseAndRetry,
    /// Watch this setup, started with these words after it (only trials give any).
    Watch(String, String),
    /// The person says the setup is finished, though something of it still runs.
    WatchDone,
    /// Stop watching; nothing is kept.
    WatchCancel,
    /// Reads the kept lists again: the tray part may have written one.
    Records,
    /// Puts this list into the box, with the lists of its updates. Never deleted outright: History can bring it back.
    DropList(std::path::PathBuf),
    /// Windows' list of programs changed: the worker tells the window, which reads it again when nothing is going on.
    Changed,
    /// Asks GitHub for the newest Shimatsu. `true`: the daily look, which says nothing if nothing's new or it failed.
    Check(bool),
    /// Downloads this release's setup, checks its signature and says where it is.
    Fetch(crate::update::Release),
    /// Show a list kept from earlier again.
    ShowWatched(std::path::PathBuf),
    /// Everything a watched setup brought, when it made no entry to remove it by: into the box.
    TakeBack(std::path::PathBuf),
}

#[derive(Clone, Debug)]
pub enum Watching {
    /// Windows asks whether its reporting may run.
    Asking,
    /// The photo before or after.
    Photo(bool),
    /// The setup runs. `traced`: Windows reports who does what.
    Setup { name: String, secs: u64, still: Vec<String>, traced: bool },
}

/// What a watched setup did, ready to be shown.
#[derive(Clone)]
pub struct Watched { pub rec: watch::Record, pub program: Option<Program>, pub found: Vec<Found>, pub bytes: u64 }

#[derive(Clone, Debug)]
pub enum Stage {
    /// Noting what it has before its uninstaller takes the proof away.
    Looking(String),
    /// Its uninstaller runs. Quiet: without its window. Raised: Windows gave it administrator rights.
    Running { name: String, quiet: bool, raised: bool, secs: u64 },
    /// It has run a long time. Can be stopped, unless it has administrator rights.
    Hung { name: String, waiting: Vec<String>, mins: u64, can_stop: bool, ask: u32 },
    /// Undo couldn't give back its settings, because they couldn't be saved. Nothing was started yet.
    Unsaved { name: String, why: String, ask: u32 },
    /// Windows removes a Store app.
    Store(String),
    /// Steam asks the person; we wait to see it gone.
    Steam(String, u32),
    /// Looking at what stayed.
    Finding(String),
}

#[derive(Clone, Debug)]
pub enum Outcome {
    Gone,
    /// Through us, because its uninstaller is missing or broken.
    Forced,
    /// Went long ago, as far as anyone can tell. `true`: folders that no program is called like.
    Old(bool),
    /// Still installed: cancelled, failed, or it only said it was done.
    Still(String),
    /// Not even started, with the reason.
    Not(String),
}

#[derive(Clone)]
pub struct Done { pub program: Program, pub outcome: Outcome, pub found: Vec<Found> }

/// How many days things stay in the box, as Settings says. 0 in trials: nothing is deleted.
pub static KEEP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The helper, which then empties its own box of what's too old, too. Not when something is to come back out of it.
/// Notes a problem, but the same one at most once in ten minutes: how often something failed can tell how much there is.
#[track_caller]
pub fn trouble(p: Problem) {
    static LAST: std::sync::Mutex<Vec<(Problem, Instant)>> = std::sync::Mutex::new(vec![]);
    let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner());
    l.retain(|(_, at)| at.elapsed() < Duration::from_secs(600));
    if l.iter().any(|(q, _)| *q == p) { return; }
    l.push((p, Instant::now()));
    drop(l);
    problems::note(p, problems::Detail::None);
}
/// Notes `p`, unless the reason is no problem: the person said no, or a rule or another program holds it, and the page
/// says so. The reason itself goes no further than this.
#[track_caller]
fn blame(why: &str, p: Problem) { if let Some(p) = problem_of(why, p) { trouble(p); } }
fn problem_of(why: &str, p: Problem) -> Option<Problem> {
    use shimatsu_core::No;
    if [SILENT, "The helper is gone.", "The administrator helper isn't running any more."].contains(&why) { return Some(Problem::HelperSilent); }
    // It never started, and that is noted already.
    if why.starts_with(SAID_NO) || why.starts_with(NO_START) { return None; }
    let is = |n: &[No]| n.iter().any(|n| n.to_string() == why);
    // Coming back, "it isn't there" means the backup is gone. That's the one thing that must not go unnoticed.
    let normal = if p == Problem::UndoStays { is(&[No::Taken, No::Unplugged, No::Without, No::Guarded, No::InUse, No::Raised, No::OtherWindow]) } else {
        why == AGAIN || remove::by_rule(why) || shimatsu_core::KEPT.contains(&why) || is(&[No::InUse, No::Taken, No::Away, No::Unplugged, No::Elsewhere, No::Raised, No::OtherWindow, No::Without, No::Needed, No::Changed])
    };
    (!normal).then_some(p)
}
const NO_START: &str = "Shimatsu couldn't get administrator rights.";
const SILENT: &str = "The helper didn't answer.";
const AGAIN: &str = "It's installed again, so nothing of it was taken.";
const SAID_NO: &str = "You said no";

fn no_helper(e: String) -> String { if e.starts_with(SAID_NO) { e } else { trouble(Problem::HelperStart); format!("{NO_START} {e}") } }
fn start_helper(tidy: bool) -> Result<Helper, String> {
    let mut h = Helper::start().map_err(no_helper)?;
    let days = KEEP.load(Relaxed);
    if days > 0 && tidy { h.tidy(days); }
    Ok(h)
}

#[derive(Clone, Debug)]
pub struct Past {
    /// One or more jobs, by `|`. `A:` before one in the helper's box.
    pub id: String, pub title: String, pub time: u64, pub bytes: u64, pub things: usize, pub keep: bool, pub forced: bool,
    /// Its settings were saved before its uninstaller ran.
    pub saved: bool,
    /// In which boxes those are: the person's own (1), the administrator's (2).
    saved_in: u8,
    /// When the oldest part of this line went in.
    start: u64,
    /// How many things it left behind went into the box.
    pub left: usize,
    program: Vec<u16>,
    /// Each thing in it, and how big it is.
    pub what: Vec<(String, u64)>,
}

/// One line for each time a program was removed: its saved settings and what it left behind, wherever they are.
/// Removed, installed again and removed again makes two lines. Undo of one mustn't bring back the other's.
fn one_line_each(mut v: Vec<Past>) -> Vec<Past> {
    v.sort_by_key(|p| std::cmp::Reverse(p.time));
    let mut out: Vec<Past> = vec![];
    for p in v {
        let way = |t: &str| t.starts_with(shimatsu_core::vault::MADE_WAY);
        // Newest first, so the settings saved before its uninstaller ran end a line. What's older than that was an earlier time.
        let near = |o: &Past| !p.program.is_empty() && o.program == p.program && !way(&o.title) && !way(&p.title) && o.saved_in & p.saved_in == 0
            && o.start.abs_diff(p.time) <= match (o.saved, p.saved) { (true, false) => return false, (true, true) => 120, (false, false) => 300, (false, true) => 3600 };
        match out.iter_mut().find(|o| near(o)) {
            Some(o) => {
                o.id = format!("{}|{}", o.id, p.id);
                o.start = p.time;
                o.bytes += p.bytes; o.things += p.things; o.left += p.left;
                o.what.extend(p.what);
                o.keep &= p.keep; o.forced |= p.forced; o.saved |= p.saved; o.saved_in |= p.saved_in;
                if !p.title.starts_with(shimatsu_core::vault::SAVED) { o.title = p.title; }
            }
            None => out.push(p),
        }
    }
    out
}

pub enum News {
    Extensions(Vec<crate::extensions::Extension>),
    /// A list went into the box, or why it didn't: in words.
    Dropped(String),
    Listed(Vec<Program>),
    /// The list as it was the last time, only to show until the fresh one comes. Nothing is removed by it.
    Kept(Vec<Program>),
    /// Which programs of the last list protect this PC: known only once the whole PC was looked at.
    Guarded(Vec<bool>),
    /// Windows' list of programs changed while the window is open.
    Changed,
    /// About Shimatsu's own updates.
    Update(Up),
    Sized(usize, u64),
    Stage(Stage),
    /// A round of removing is over; what stayed, for each.
    Left(Vec<Done>),
    /// Into the box: how many, how big, and what stayed with the reason.
    Cleaned { boxed: usize, bytes: u64, stays: Vec<(String, String)>,
        /// Programs that have some of it open, and may be asked to close.
        busy: Vec<String> },
    History(Vec<Past>),
    Startup(Vec<Entry>),
    Watching(Watching),
    Watched(Watched),
    /// Lists kept from earlier watching, newest first.
    Records(Vec<watch::Record>),
    /// Watching ended without a list, with why.
    WatchEnded(String),
    /// What's back, what isn't and why. The names of the jobs, if something newer is in the place of some of it.
    Undone(shimatsu_remove::helper::Back, Option<String>),
    /// Deleted for good; what isn't and why, and how many things in the box can't be read and so stayed.
    Erased(Vec<String>, usize),
    Failed(String),
}

pub struct Live { pub ask: mpsc::Sender<Ask>, pub news: mpsc::Receiver<News>, pub quit: Arc<AtomicBool>, /// "Stop after this one".
    pub stop: Arc<AtomicBool>, /// Someone waits: counting how big programs are can go on later.
    pub hurry: Arc<AtomicBool> }
impl Live {
    /// First the wish, then the hurry: the worker takes the hurry back before it looks for wishes, so none is overlooked.
    pub fn ask(&self, a: Ask) { let _ = self.ask.send(a); self.hurry.store(true, Relaxed); }
    pub fn close(&self) { self.quit.store(true, Relaxed); self.hurry.store(true, Relaxed); }
}

/// How long an uninstaller may run before we ask: quiet ones should be quick, others wait for the person.
const QUIET_WAIT: u64 = 180;
const OPEN_WAIT: u64 = 900;

/// Something running an uninstaller: here, or in the helper with administrator rights.
trait Track { fn busy(&mut self) -> bool; fn running(&mut self) -> Vec<String>; fn stop(&mut self) -> bool; fn code(&mut self) -> Option<u32>; fn raised(&self) -> bool; fn can_stop(&self) -> bool; }
impl Track for run::Running {
    fn busy(&mut self) -> bool { run::Running::busy(self) }
    fn running(&mut self) -> Vec<String> { run::Running::running(self) }
    fn stop(&mut self) -> bool { run::Running::stop(self) }
    fn code(&mut self) -> Option<u32> { run::Running::code(self) }
    fn raised(&self) -> bool { self.raised }
    // Windows gave it rights we don't have, so it can't be stopped from here.
    fn can_stop(&self) -> bool { !self.raised }
}
struct There<'a> { h: &'a mut Helper, id: u32, last: (bool, Option<u32>, Vec<String>) }
impl Track for There<'_> {
    fn busy(&mut self) -> bool { if let Ok(s) = self.h.state(self.id) { self.last = s; } else { self.last = (false, None, vec![]); } self.last.0 }
    fn running(&mut self) -> Vec<String> { self.last.2.clone() }
    fn stop(&mut self) -> bool { self.h.stop(self.id) }
    fn code(&mut self) -> Option<u32> { self.last.1 }
    fn raised(&self) -> bool { true }
    fn can_stop(&self) -> bool { true }
}

/// What the window wants, one after another. While the worker waits for an answer, other wishes are put aside, not lost.
struct Asks { rx: mpsc::Receiver<Ask>, aside: std::cell::RefCell<std::collections::VecDeque<Ask>> }
impl Asks {
    fn new(rx: mpsc::Receiver<Ask>) -> Asks { Asks { rx, aside: Default::default() } }
    fn recv(&self) -> Result<Ask, mpsc::RecvError> { let a = self.aside.borrow_mut().pop_front(); a.map_or_else(|| self.rx.recv(), Ok) }
    fn recv_timeout(&self, d: Duration) -> Result<Ask, mpsc::RecvTimeoutError> { let a = self.aside.borrow_mut().pop_front(); a.map_or_else(|| self.rx.recv_timeout(d), Ok) }
    fn try_recv(&self) -> Result<Ask, mpsc::TryRecvError> { let a = self.aside.borrow_mut().pop_front(); a.map_or_else(|| self.rx.try_recv(), Ok) }
    /// The answer to question `ask`, if it comes in time. One to an earlier question is dropped. An error: the window is gone.
    fn answer(&self, ask: u32, d: Duration) -> Result<Option<bool>, ()> {
        match self.rx.recv_timeout(d) {
            Ok(Ask::Hang(yes, n)) => Ok((n == ask).then_some(yes)),
            Ok(a) => { self.keep(a); Ok(None) }
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(()),
        }
    }
    fn keep(&self, a: Ask) { if !matches!(a, Ask::Hang(..) | Ask::WatchDone | Ask::WatchCancel) { self.aside.borrow_mut().push_back(a); } }
}
/// A number no other question has.
fn question() -> u32 { static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0); LAST.fetch_add(1, Relaxed) + 1 }

#[cfg(test)]
mod asks_tests {
    use super::*;
    const SOON: Duration = Duration::from_millis(50);
    /// A double click on "Uninstall anyway": the next program with that trouble is still asked about.
    #[test]
    fn a_double_click_answers_one_question() {
        let (tx, rx) = mpsc::channel();
        let asks = Asks::new(rx);
        let (first, second) = (question(), question());
        for _ in 0..2 { tx.send(Ask::Hang(true, first)).unwrap(); }
        assert_eq!(asks.answer(first, SOON), Ok(Some(true)));
        assert_eq!(asks.answer(second, SOON), Ok(None), "nobody has answered this one");
        tx.send(Ask::Hang(false, second)).unwrap();
        assert_eq!(asks.answer(second, SOON), Ok(Some(false)));
        drop(tx);
        assert_eq!(asks.answer(second, SOON), Err(()));
    }
    /// "Check for updates" pressed while a question is open is done afterwards, not forgotten.
    #[test]
    fn a_wish_during_a_question_is_done_afterwards() {
        let (tx, rx) = mpsc::channel();
        let asks = Asks::new(rx);
        let n = question();
        for a in [Ask::Check(false), Ask::WatchDone, Ask::Records, Ask::Hang(true, n)] { tx.send(a).unwrap(); }
        let mut got = None;
        for _ in 0..4 { got = got.or(asks.answer(n, SOON).unwrap()); }
        assert_eq!(got, Some(true));
        assert!(matches!(asks.try_recv(), Ok(Ask::Check(false))) && matches!(asks.recv(), Ok(Ask::Records)));
        assert!(asks.recv_timeout(SOON).is_err(), "what only counted while a setup was watched is gone");
    }
}

/// None means we could not confirm completion. Never look for leftovers in that case.
fn follow(t: &mut dyn Track, name: &str, quiet: bool, q: &AtomicBool, ask_rx: &Asks, send: &dyn Fn(News)) -> Option<bool> {
    let limit = if quiet { QUIET_WAIT } else { OPEN_WAIT };
    let mut asked_at = Duration::ZERO;
    let t0 = Instant::now();
    let mut stopped = false;
    loop {
        if q.load(Relaxed) { return None; }
        if !t.busy() {
            t.code()?;
            // Recheck after Windows has had time to report a later child.
            std::thread::sleep(Duration::from_millis(800));
            if q.load(Relaxed) { return None; }
            if !t.busy() { return t.code().map(|_| stopped); }
        }
        let secs = t0.elapsed().as_secs();
        if t0.elapsed() - asked_at > Duration::from_secs(limit) {
            let ask = question();
            send(News::Stage(Stage::Hung { name: name.into(), waiting: t.running(), mins: secs / 60, can_stop: t.can_stop(), ask }));
            // Wait for an answer, but go on by itself if it ends meanwhile.
            loop {
                match ask_rx.answer(ask, Duration::from_millis(500)) {
                    Ok(Some(true)) => { asked_at = t0.elapsed(); break; }
                    Ok(Some(false)) => { stopped = t.stop(); asked_at = t0.elapsed(); break; }
                    Err(()) => return None,
                    _ => { if q.load(Relaxed) { return None; } if !t.busy() { break; } }
                }
            }
            if stopped { continue; }
        }
        send(News::Stage(Stage::Running { name: name.into(), quiet, raised: t.raised(), secs }));
        // Catch short-lived children sooner. Keep the long wait and final settling interval.
        std::thread::sleep(Duration::from_millis(if secs < 3 { 100 } else { 400 }));
    }
}

#[cfg(test)]
mod follow_clock {
    use super::*;
    struct Lost;
    impl Track for Lost {
        fn busy(&mut self) -> bool { false }
        fn running(&mut self) -> Vec<String> { vec![] }
        fn stop(&mut self) -> bool { unreachable!() }
        fn code(&mut self) -> Option<u32> { None }
        fn raised(&self) -> bool { true }
        fn can_stop(&self) -> bool { false }
    }
    #[test]
    fn a_lost_helper_never_means_done() {
        let (_tx, rx) = mpsc::channel();
        let rx = Asks::new(rx);
        assert_eq!(follow(&mut Lost, "Night Ink", true, &AtomicBool::new(false), &rx, &|_| {}), None);
        assert_eq!(follow(&mut Sample(Instant::now()), "Night Ink", true, &AtomicBool::new(true), &rx, &|_| {}), None);
    }
    struct Sample(Instant);
    impl Track for Sample {
        fn busy(&mut self) -> bool { self.0.elapsed().as_millis() < 525 }
        fn running(&mut self) -> Vec<String> { vec![] }
        fn stop(&mut self) -> bool { panic!("unexpected stop") }
        fn code(&mut self) -> Option<u32> { Some(0) }
        fn raised(&self) -> bool { false }
        fn can_stop(&self) -> bool { false }
    }
    #[test]
    fn made_up_child_wait() {
        let (_tx, rx) = mpsc::channel();
        let rx = Asks::new(rx);
        for _ in 0..3 {
            let mut sample = Sample(Instant::now());
            assert_eq!(follow(&mut sample, "Night Ink", true, &AtomicBool::new(false), &rx, &|_| {}), Some(false));
            let ms = sample.0.elapsed().as_millis();
            assert!(ms >= 525);
            println!("own 125 ms, then child 400 ms (simulated), overhead {} ms, total {ms} ms", ms - 525);
        }
    }
}

/// Into the box: what was ticked, for each removed program. What needs administrator rights goes through the helper.
fn clean_rounds(picked: &[(usize, Vec<usize>)], rounds: &[(Program, Before, Vec<Found>)], v: &mut Vault, helper: &mut Option<Helper>, send: &dyn Fn(News)) -> (usize, u64, Vec<(String, String)>) {
                    let (mut boxed, mut bytes, mut stays) = (0, 0, vec![]);
                    for (r, which) in picked {
                        let Some((p, b, found)) = rounds.get(*r) else { continue };
                        // It may have been installed again while the list was open.
                        if p.broken == list::Broken::None && (!p.keys.is_empty() || matches!(p.from, list::From::Store(..))) && remove::still_there(p) { stays.push((p.name.clone(), AGAIN.into())); continue; }
                        let mut f: Vec<Found> = found.clone();
                        for (i, x) in f.iter_mut().enumerate() { x.ticked = which.contains(&i); }
                        match remove::clean(v, p, b, &f, now()) {
                            Ok((j, skipped)) => {
                                let job = &v.jobs[j];
                                boxed += job.boxed().count();
                                bytes += job.size();
                                let admin_word = shimatsu_core::No::NeedsAdmin.to_string();
                                let denied = shimatsu_core::No::Denied.to_string();
                                // What a service or task that stayed still needs. If that one goes to the helper, so does this.
                                let needed_word = shimatsu_core::No::Needed.to_string();
                                let (mut raise, mut needed) = (vec![], vec![]);
                                for i in &job.items {
                                    if let State::Stays(why) = &i.state {
                                        if *why == admin_word || *why == denied { raise.push(shimatsu_core::Item::new(i.what.clone(), i.by_hand, &i.note)); }
                                        else if *why == needed_word { needed.push(shimatsu_core::Item::new(i.what.clone(), i.by_hand, &i.note)); }
                                        else { stays.push((i.what.to_string(), why.to_string())); }
                                    } else if matches!(i.state, State::Going | State::Waiting) { stays.push((i.what.to_string(), shimatsu_core::No::Half.to_string())); }
                                }
                                let title = job.title.clone();
                                if raise.is_empty() { for i in &needed { stays.push((i.what.to_string(), needed_word.clone())); } } else { raise.append(&mut needed); }
                                if !raise.is_empty() {
                                    if helper.as_ref().is_none_or(|h| !h.alive()) {
                                        send(News::Stage(Stage::Finding("Windows asks for administrator rights".into())));
                                        *helper = match start_helper(true) { Ok(h) => Some(h), Err(e) => { for i in &raise { stays.push((i.what.to_string(), e.clone())); } None } };
                                        send(News::Stage(Stage::Finding("Putting it into the box".into())));
                                    }
                                    if let Some(h) = helper.as_mut() {
                                        match h.clean(&title, &b.who.id, &raise) {
                                            Ok((_, n, by, st)) => { boxed += n; bytes += by; stays.extend(st); }
                                            Err(e) => { for i in &raise { stays.push((i.what.to_string(), e.clone())); } }
                                        }
                                    }
                                }
                                for (x, why) in skipped { stays.push((remove::what_of(&x.thing).to_string(), why)); }
                            }
                            Err(e) => stays.push((p.name.clone(), e.to_string())),
                        }
                    }
    for s in &stays { blame(&s.1, Problem::CleanStays); }
    (boxed, bytes, stays)
}

/// What stayed because a program has it open: which program, said in its place. Returns those a person may
/// have closed: the removal, the thing, its place, and how it's shown.
fn in_use(picked: &[(usize, Vec<usize>)], rounds: &[(Program, Before, Vec<Found>)], stays: &mut [(String, String)]) -> Vec<(usize, usize, String, String, Vec<String>)> {
    let word = shimatsu_core::No::InUse.to_string();
    let mut out = vec![];
    for (what, why) in stays.iter_mut().filter(|s| s.1 == word) {
        let Some((r, i, path)) = picked.iter().flat_map(|(r, which)| which.iter().map(move |i| (*r, *i))).find_map(|(r, i)| {
            let f = rounds.get(r)?.2.get(i)?;
            let shimatsu_list::find::Thing::Path(p) = &f.thing else { return None };
            (remove::what_of(&f.thing).to_string() == *what).then(|| (r, i, show(p)))
        }) else { continue };
        let who = remove::held::holders(&path);
        *why = remove::held::say(&who);
        if !who.is_empty() && who.iter().all(|h| h.closable) { out.push((r, i, path, what.clone(), who.into_iter().map(|h| h.name).collect())); }
    }
    out
}
fn busy_names(held: &[(usize, usize, String, String, Vec<String>)]) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for n in held.iter().flat_map(|h| h.4.iter()) { if !v.contains(n) { v.push(n.clone()); } }
    v
}

/// What a kept list is about now: the program it made, if it's still installed, and what of it is there.
fn show_watched(rec: watch::Record, t: &World) -> Watched {
    let all = list::all(t);
    let program = all.iter().find(|p| p.keys.iter().any(|k| rec.keys.iter().any(|r| r.eq_ignore_ascii_case(&show(k))))).cloned();
    let who = program.as_ref().map(Who::of).unwrap_or_else(|| Who { name: rec.setup_name(), ..Default::default() });
    let others: Vec<Who> = all.iter().filter(|o| program.as_ref().is_none_or(|p| o.keys != p.keys && !o.helps(p))).map(Who::light).collect();
    let found = find::find_with(&who, &others, &Scan::new(t), t, Some(&rec));
    let bytes = found.iter().map(|f| f.bytes).sum();
    Watched { rec, program, found, bytes }
}
/// A program for a setup that made no entry in Windows' list: only to name what goes into the box.
fn nameless(name: &str) -> Program {
    Program { from: list::From::Setup, keys: vec![], name: name.into(), maker: String::new(), version: String::new(), day: None, about: false, used: None, home: None, told: false, outside: None, unplugged: false, claims: None, icon: String::new(), only_me: true, remove: String::new(), quiet: String::new(), broken: list::Broken::NoUninstaller, hidden: None, role: list::Role::Own, guarded: false }
}
/// Small letters of what to ask Windows' reporting about.
type Wanted = std::collections::HashSet<String>;

fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
/// The person's own box.
pub fn own_box() -> Name { box_home() }
fn box_home() -> Name {
    let l = std::env::var("LOCALAPPDATA").unwrap_or_default();
    w(&format!(r"{l}\Shimatsu\Box"))
}

/// What the administrator's box holds, as it was when the helper last said so. Only an administrator can look inside,
/// and Windows asking each time Shimatsu opens would be a nuisance, so History shows this until the helper runs again.
/// It only says what to show: the helper looks in its own box, never here.
fn noted_file() -> std::path::PathBuf { std::path::PathBuf::from(show(&box_home())).with_file_name("admin-box.txt") }
fn noted() -> Vec<shimatsu_remove::helper::Job> {
    // The whole box may be gone meanwhile. "Not allowed to look" means it's there.
    if matches!(std::fs::symlink_metadata(show(&remove::helper::admin_box())), Err(e) if e.kind() == std::io::ErrorKind::NotFound) { return vec![]; }
    let path = noted_file();
    if !std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= 32 << 20) { return vec![]; }
    std::fs::read_to_string(path).unwrap_or_default().lines().filter_map(remove::helper::Job::read).collect()
}
fn note(jobs: &[shimatsu_remove::helper::Job]) {
    let text: String = jobs.iter().map(|j| j.line() + "\n").collect();
    let f = noted_file();
    if std::fs::read_to_string(&f).unwrap_or_default() == text { return; }
    if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
    if f.parent().is_none_or(|d| shimatsu_core::files::walk(&w(&d.to_string_lossy()), false).is_err()) { return; }
    // A failed refresh must not truncate the only previous snapshot.
    let temp = f.with_extension(format!("{}.part", std::process::id()));
    let Ok(mut out) = std::fs::File::create_new(&temp) else { return };
    if std::io::Write::write_all(&mut out, text.as_bytes()).and_then(|_| out.sync_all()).is_ok() {
        drop(out);
        let _ = std::fs::rename(temp, f);
    }
}

/// A list kept from earlier watching. One place for all who read one, so the line in the problem log doesn't tell which.
fn read_list(file: std::path::PathBuf, send: &dyn Fn(News)) -> Option<watch::Record> {
    let rec = watch::one(&file);
    if rec.is_none() {
        // Deleted meanwhile is no problem of Shimatsu's. The page shows what's there now.
        let there = file.exists();
        if there { trouble(Problem::WatchRead); }
        send(News::Failed(if there { "That list couldn't be read." } else { "That list isn't there any more." }.into()));
        send(News::Records(watch::all()));
    }
    rec
}
/// What "Check for updates" came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Up {
    Checking,
    /// Nothing newer. `true`: the daily look said so.
    Fresh(bool),
    Newer(crate::update::Release, bool),
    Failed(String, bool),
    Fetching,
    /// Downloaded and signed by the suite's key: ready to open.
    Ready(crate::update::Receipt),
}

/// The whole look at this PC, which takes seconds on a full one: who lives where and who protects it. The list is read
/// without it; removing and finding leftovers wait for it.
enum Later { Waiting(mpsc::Receiver<shimatsu_core::Res<World>>), Ready(World), Failed(String) }
impl Later {
    fn start() -> Later {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || { let _ = tx.send(World::here()); });
        Later::Waiting(rx)
    }
    /// Takes it in if it came meanwhile. True once, when it came.
    fn arrived(&mut self) -> bool {
        let Later::Waiting(rx) = self else { return false };
        match rx.try_recv() {
            Ok(Ok(t)) => { *self = Later::Ready(t); true }
            Ok(Err(e)) => { *self = Later::Failed(e.to_string()); false }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => { *self = Later::Failed("it stopped halfway".into()); false }
        }
    }
    fn ready(&self) -> Option<&World> { if let Later::Ready(t) = self { Some(t) } else { None } }
    /// Waits for it.
    fn get(&mut self) -> Result<&World, String> {
        if let Later::Waiting(rx) = self { *self = match rx.recv() { Ok(Ok(t)) => Later::Ready(t), Ok(Err(e)) => Later::Failed(e.to_string()), Err(_) => Later::Failed("it stopped halfway".into()) }; }
        match self { Later::Ready(t) => Ok(t), Later::Failed(e) => Err(e.clone()), Later::Waiting(_) => unreachable!() }
    }
}
/// The fresh program for one the window shows, which may be from the kept list: removing goes only by a fresh look.
/// Whether it protects this PC is asked again, of the whole look.
fn fresh(p: &Program, all: &[Program], t: &World) -> Option<Program> {
    // A package is read again from its tool's root, never taken from the list.
    if let list::From::Managed(m, id) = &p.from {
        let mut f = m.find(id)?;
        f.guarded = t.protects(&f.keys, f.home.as_deref().unwrap_or_default());
        return Some(f);
    }
    let mut f = all.iter().find(|f| list::kept::same(f, p) && f.name == p.name)?.clone();
    f.guarded = t.protects(&f.keys, f.home.as_deref().unwrap_or_default());
    Some(f)
}
/// Sizes known from before, for the programs of a new list: only where the version is the same.
fn sizes_from(known: &[(Program, u64)], all: &[Program]) -> Vec<u64> {
    all.iter().map(|p| known.iter().find(|(k, _)| list::kept::same(k, p)).filter(|(k, _)| k.version == p.version).map_or(0, |k| k.1)).collect()
}
/// Rings when Windows' list of programs changes, while the window is open. Quiet for a moment first: a setup writes a lot.
fn listen(ask: mpsc::Sender<Ask>, quit: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut bell = watch::always::Bell::new();
        while !quit.load(Relaxed) {
            if !bell.wait(2000) { continue; }
            while bell.wait(1500) { if quit.load(Relaxed) { return; } }
            if ask.send(Ask::Changed).is_err() { return; }
        }
    });
}
/// Starts the worker. `wake` is called after each piece of news.
pub fn start(wake: impl Fn() + Send + Sync + 'static) -> Live {
    let wake = Arc::new(wake);
    let (ask_tx, ask_rx) = mpsc::channel::<Ask>();
    let (news_tx, news_rx) = mpsc::channel::<News>();
    let quit = Arc::new(AtomicBool::new(false));
    let q = quit.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let st = stop.clone();
    let hurry = Arc::new(AtomicBool::new(false));
    let hu = hurry.clone();
    listen(ask_tx.clone(), quit.clone());
    // Going online has a thread of its own, so a slow answer never holds anything else up.
    let (up_tx, up_wake) = (news_tx.clone(), wake.clone());
    let online = move |job: Box<dyn FnOnce() -> Up + Send>| { let (tx, w) = (up_tx.clone(), up_wake.clone()); std::thread::spawn(move || { let _ = tx.send(News::Update(job())); w(); }); };
    std::thread::spawn(move || {
        run::no_boxes();
        let ask_rx = Asks::new(ask_rx);
        let send = |n: News| { let _ = news_tx.send(n); wake(); };
        // Things a program had open the last time, and what that cleaning came to.
        let mut held: Vec<(usize, usize, String, String, Vec<String>)> = vec![];
        let mut last: (usize, u64, Vec<(String, String)>) = (0, 0, vec![]);
        // The person said no when Windows asked: not asked again for the rest of this round.
        let mut declined: Option<String>;
        // The list as it was, at once. Only for showing: what goes is decided by a fresh look.
        let mut known: Vec<(Program, u64)> = vec![];
        if let Some((p, sizes)) = list::kept::load() {
            send(News::Kept(p.clone()));
            for (i, &b) in sizes.iter().enumerate() { if b > 0 { send(News::Sized(i, b)); } }
            known = p.into_iter().zip(sizes).collect();
        }
        let folders = match World::folders() { Ok(t) => t, Err(e) => { trouble(Problem::LookAtPc); send(News::Failed(format!("Shimatsu couldn't look at this PC: {e}"))); return; } };
        let mut later = Later::start();
        macro_rules! whole { () => { match later.get() { Ok(t) => t, Err(e) => { trouble(Problem::LookAtPc); send(News::Failed(format!("Shimatsu couldn't look at this PC: {e}"))); break; } } } }
        // Why the box is shut, if it is. Another window may have it, or Shimatsu was started as administrator.
        let mut shut = String::new();
        let mut vault = match Vault::open(&box_home(), false, Box::new(World::here)) { Ok(v) => Some(v), Err(e) => { shut = e.to_string(); blame(&shut, Problem::BoxShut); send(News::Failed(format!("The box couldn't be opened: {e}"))); None } };
        if vault.as_ref().is_some_and(|v| !v.lost.is_empty()) { trouble(Problem::BoxUnread); }
        let mut all: Vec<Program> = vec![];
        let mut rounds: Vec<(Program, Before, Vec<Found>)> = vec![];
        // Started the first time something needs administrator rights; until the window closes.
        let mut helper: Option<Helper> = None;
        let confirmed = std::cell::Cell::new(false);
        let history = |v: &Option<Vault>, h: &mut Option<Helper>| {
            let past = |id: String, j: remove::helper::Job| {
                let remove::helper::Job { title, time, bytes, things, keep, program, what, .. } = j;
                let saved = title.starts_with(shimatsu_core::vault::SAVED);
                let what: Vec<(String, u64)> = what.into_iter().map(|(w, b)| (crate::ui::own(w), b)).collect();
                let what = if saved { what.into_iter().map(|(w, b)| (format!("Settings as they were: {w}"), b)).collect() } else { what };
                Past { what, start: time, saved_in: if !saved { 0 } else if id.starts_with("A:") { 2 } else { 1 }, id, forced: title.contains("by force"), saved, left: if saved { 0 } else { things }, title, time, bytes, things, keep, program }
            };
            let mut out: Vec<Past> = v.as_ref().map(|v| v.jobs.iter().filter(|j| j.boxed().count() > 0).map(|j| past(j.id.clone(), remove::helper::Job::of(j))).collect()).unwrap_or_default();
            let response = h.as_mut().filter(|h| h.alive()).and_then(|h| h.jobs().ok());
            confirmed.set(response.is_some());
            let there = match response { Some(j) => { note(&j); j } None => noted() };
            for j in there { out.push(past(format!("A:{}", j.id), j)); }
            one_line_each(out)
        };
        send(News::History(history(&vault, &mut helper)));
        send(News::Records(watch::all()));
        // Whose size isn't counted yet. That can take minutes on a full PC, so it's only done while nobody wants anything.
        let mut sizes = std::collections::VecDeque::<usize>::new();
        // The sizes of `all`, as far as counted.
        let mut counted: Vec<u64> = vec![];
        loop {
            hu.store(false, Relaxed);
            if later.arrived() && !all.is_empty() {
                let t = later.ready().unwrap();
                let g: Vec<bool> = all.iter().map(|p| t.protects(&p.keys, p.home.as_deref().unwrap_or_default())).collect();
                if g.iter().zip(&all).any(|(g, p)| *g != p.guarded) { for (p, g) in all.iter_mut().zip(&g) { p.guarded = *g; } send(News::Guarded(g)); }
            }
            let a = if sizes.is_empty() && later.ready().is_some() { ask_rx.recv().map_err(|_| mpsc::TryRecvError::Disconnected) }
                else if sizes.is_empty() { ask_rx.recv_timeout(Duration::from_millis(300)).map_err(|e| if e == mpsc::RecvTimeoutError::Timeout { mpsc::TryRecvError::Empty } else { mpsc::TryRecvError::Disconnected }) }
                else { ask_rx.try_recv() };
            if q.load(Relaxed) { break; }
            let a = match a {
                Ok(a) => a,
                Err(mpsc::TryRecvError::Disconnected) => break,
                Err(mpsc::TryRecvError::Empty) => {
                    let Some(&i) = sizes.front() else { continue };
                    let b = all.get(i).filter(|p| !matches!(p.from, list::From::Managed(..))).map_or(0, |p| list::size::of(p, &all, &hu).bytes());
                    // Broken off halfway: that's no number yet.
                    if hu.load(Relaxed) { continue; }
                    sizes.pop_front();
                    if b > 0 { send(News::Sized(i, b)); if let Some(c) = counted.get_mut(i) { *c = b; } }
                    // All counted: kept for the next time the window opens.
                    if sizes.is_empty() { let _ = list::kept::save(&all, &counted); }
                    continue;
                }
            };
            // The other window may have closed meanwhile.
            if vault.is_none() && !matches!(a, Ask::Hang(..)) { match Vault::open(&box_home(), false, Box::new(World::here)) { Ok(v) => { vault = Some(v); send(News::History(history(&vault, &mut helper))); } Err(e) => shut = e.to_string() } }
            // A cached line is for display only. Show the current, authenticated list
            // and let the person choose again before granting any authority over it.
            let admin = |ids: &str| ids.split('|').any(|i| i.starts_with("A:"));
            let uses_cache = match &a {
                Ask::Undo(ids, _) => admin(ids),
                Ask::Erase(lines) => lines.iter().any(|s| admin(s)),
                _ => false,
            };
            if uses_cache && (!confirmed.get() || helper.as_ref().is_none_or(|h| !h.alive())) {
                if helper.as_ref().is_none_or(|h| !h.alive()) { helper = start_helper(false).ok(); }
                send(News::History(history(&vault, &mut helper)));
                let why = if confirmed.get() { "Administrator history refreshed. Review it and choose again." }
                    else { "Could not confirm administrator history. Nothing changed." };
                send(News::Failed(why.into()));
                continue;
            }
            match a {
                Ask::Extensions => send(News::Extensions(crate::extensions::list())),
                Ask::List => {
                    later.arrived();
                    if !counted.is_empty() { known = std::mem::take(&mut all).into_iter().zip(counted.iter().copied()).collect(); }
                    all = list::all(later.ready().unwrap_or(&folders)).into_iter().filter(|p| p.hidden.is_none()).collect();
                    all.extend(list::packages::installed());
                    all.sort_by_cached_key(|p| p.name.to_lowercase());
                    send(News::Listed(all.clone()));
                    // What it knew stays until it's counted again; what's new or has another version is counted first.
                    counted = sizes_from(&known, &all);
                    for (i, &b) in counted.iter().enumerate() { if b > 0 { send(News::Sized(i, b)); } }
                    let (old, new): (Vec<usize>, Vec<usize>) = (0..all.len()).partition(|&i| counted[i] > 0);
                    sizes = new.into_iter().chain(old).collect();
                    let _ = list::kept::save(&all, &counted);
                }
                Ask::Changed => send(News::Changed),
                Ask::Check(daily) => online(Box::new(move || match crate::update::latest() {
                    Ok(Some(r)) if r.newer() => Up::Newer(r, daily),
                    Ok(_) => Up::Fresh(daily),
                    Err(e) => { if !daily { trouble(Problem::UpdateCheck); } Up::Failed(e.words(), daily) }
                })),
                Ask::Fetch(r) => { send(News::Update(Up::Fetching)); online(Box::new(move || match crate::update::fetch(&r) { Ok(f) => Up::Ready(f), Err(e) => { trouble(Problem::UpdateFetch); Up::Failed(e, false) } })); }
                Ask::Tidy => {
                    // Asked now, not when the window opened: the person may have chosen longer meanwhile.
                    let days = KEEP.load(Relaxed);
                    let n = if days == 0 { 0 } else { vault.as_mut().map_or(0, |v| v.tidy(now(), days)) };
                    if n > 0 { send(News::History(history(&vault, &mut helper))); }
                }
                Ask::Remove(progs, quiet, mut point) => {
                    let world = whole!();
                    let several = match quiet { 0 => false, 1 => progs.len() > 1, _ => true };
                    let mut done = vec![];
                    rounds.clear();
                    declined = None;
                    // The box is closed, and the person said to go on without.
                    let mut without = false;
                    for p in progs {
                        if q.load(Relaxed) || (!done.is_empty() && st.load(Relaxed)) { break; }
                        let Some(p) = fresh(&p, &all, world) else {
                            done.push(Done { program: p, outcome: Outcome::Not("It isn't in Windows' list any more, or it changed. Shimatsu reads the list again.".into()), found: vec![] });
                            continue;
                        };
                        let name = p.name.clone();
                        send(News::Stage(Stage::Looking(name.clone())));
                        let b = remove::before(&p, &world);
                        let way = remove::way(&p, several);
                        if point && !matches!(way, Way::Refused(_)) && remove::still_there(&p) {
                            send(News::Stage(Stage::Finding("Checking a Windows restore point".into())));
                            if helper.as_ref().is_none_or(|h| !h.alive()) { helper = start_helper(false).ok(); }
                            if !helper.as_mut().is_some_and(|h| h.restore_point()) {
                                done.push(Done { program: p.clone(), outcome: Outcome::Not("Stopped before removal. Windows couldn't confirm a restore point. Check System Protection or turn off Restore point in Settings.".into()), found: vec![] });
                                rounds.push((p, b, vec![]));
                                break;
                            }
                            point = false;
                            if q.load(Relaxed) || st.load(Relaxed) { break; }
                        }
                        // Installed for everyone: removing it needs administrator rights. The helper runs it,
                        // so Windows asks once for all of them, not once for each. But not for a program that protects this PC:
                        // its own uninstaller opens by itself, and Windows asks about that one.
                        let everyone = if matches!(way, Way::Own { .. }) && !p.guarded { p.keys.iter().find(|k| show(&up(k)).starts_with(r"\REGISTRY\MACHINE\SOFTWARE\")).cloned() } else { None };
                        let choco = matches!(way, Way::Managed(list::packages::Manager::Chocolatey, _));
                        // What a Chocolatey package put into Windows' list of programs, as Chocolatey noted it: known before,
                        // so its leftovers are recognised, and it has to be gone too before anything is looked for.
                        let linked: Vec<(Program, Before)> = match &way {
                            Way::Managed(list::packages::Manager::Chocolatey, id) => {
                                let names = list::packages::chocolatey_entries(id);
                                if names.is_empty() { vec![] } else {
                                    list::all(world).into_iter().filter(|e| e.keys.iter().any(|k| show(k).rsplit('\\').next().is_some_and(|n| names.contains(&n.to_lowercase()))))
                                        .map(|e| { let b = remove::before(&e, world); (e, b) }).collect()
                                }
                            }
                            _ => vec![],
                        };
                        let need = helper.as_ref().is_none_or(|h| !h.alive());
                        if (everyone.is_some() || choco) && need && declined.is_none() && remove::still_there(&p) {
                            send(News::Stage(Stage::Finding("Windows asks for administrator rights".into())));
                            match start_helper(true) { Ok(h) => helper = Some(h), Err(e) => declined = Some(e) }
                            send(News::Stage(Stage::Looking(name.clone())));
                        }
                        // Its settings first, each in the box that can give them back.
                        let mut unsaved: Option<String> = None;
                        if !p.guarded && declined.is_none() && !matches!(way, Way::Refused(_)) && remove::still_there(&p) {
                            let (mine, shared) = remove::settings_by_place(&b);
                            match vault.as_mut() {
                                _ if mine.is_empty() => {}
                                Some(v) => match remove::save_these(v, &p, &b, mine, now()) {
                                    Ok(id) => unsaved = id.and_then(|id| v.jobs.iter().find(|j| j.id == id)).and_then(|j| j.items.iter().find_map(|i| match &i.state { State::Stays(why) if !remove::by_rule(why) => Some(why.clone()), _ => None })),
                                    Err(e) => unsaved = Some(e.to_string()),
                                },
                                None if without => {}
                                None => unsaved = Some(shut.clone()),
                            }
                            if let Some(h) = helper.as_mut().filter(|h| everyone.is_some() && !shared.is_empty() && h.alive()) {
                                match h.save(&p.name, &b.who.id, &shared) { Ok(r) => { if let Some((_, why)) = r.3.into_iter().find(|s| !remove::by_rule(&s.1)) { unsaved = Some(why); } } Err(e) => unsaved = Some(e) }
                            }
                        }
                        if let Some(why) = unsaved {
                            blame(&why, Problem::SaveFirst);
                            let ask = question();
                            send(News::Stage(Stage::Unsaved { name: name.clone(), why, ask }));
                            let go = loop { match ask_rx.answer(ask, Duration::from_millis(500)) { Ok(Some(yes)) => break yes, Err(()) => break false, _ => if q.load(Relaxed) { break false } } };
                            if !go { done.push(Done { program: p.clone(), outcome: Outcome::Not("Its settings couldn't be saved, so you left it as it is.".into()), found: vec![] }); rounds.push((p, b, vec![])); continue; }
                            without = true;
                            // The helper ends by itself when nobody asks it anything for a while, and the person may have taken their time.
                            if everyone.is_some() && declined.is_none() && helper.as_ref().is_none_or(|h| !h.alive()) {
                                send(News::Stage(Stage::Finding("Windows asks for administrator rights".into())));
                                match start_helper(true) { Ok(h) => helper = Some(h), Err(e) => declined = Some(e) }
                            }
                        }
                        // It may have gone with an earlier one: Firefox takes its update service along.
                        let outcome = if !remove::still_there(&p) { Outcome::Gone } else { match &way {
                            Way::Refused(why) => Outcome::Not(why.clone()),
                            Way::Forced(_) => Outcome::Forced,
                            Way::Store(full) => { send(News::Stage(Stage::Store(name.clone()))); match remove::remove_store(full) { Ok(()) => Outcome::Gone, Err(e) => Outcome::Still(format!("Windows couldn't remove it: {e}")) } }
                            Way::Steam(id) => {
                                if !remove::hand_to_steam(id) { Outcome::Not("Steam didn't open. Is it installed?".into()) } else {
                                    let ask = question();
                                    send(News::Stage(Stage::Steam(name.clone(), ask)));
                                    let t0 = Instant::now();
                                    let mut stop = false;
                                    while remove::still_there(&p) && !stop && t0.elapsed() < Duration::from_secs(OPEN_WAIT) {
                                        if ask_rx.answer(ask, Duration::from_millis(1500)) == Ok(Some(false)) { stop = true; }
                                    }
                                    if remove::still_there(&p) { Outcome::Still("Steam didn't remove it. Maybe you said no there.".into()) } else { Outcome::Gone }
                                }
                            }
                            Way::Managed(m, id) => {
                                // Its tool's word, and then a look: the package gone, and what it put into Windows' list gone too.
                                let judge = |finished: Option<bool>, code: Option<u32>| {
                                    let Some(stopped) = finished else {
                                        st.store(true, Relaxed);
                                        return Outcome::Not(format!("Lost track of {}. Check that it finished before looking for leftovers. The queue has stopped.", m.label()));
                                    };
                                    let left = linked.iter().find(|(e, _)| remove::still_there(e)).map(|(e, _)| e.name.clone());
                                    if stopped { Outcome::Still(format!("You stopped {}, so the package may still be there.", m.label())) }
                                    else if !remove::managed_ended(code) { Outcome::Still(format!("{} said it couldn't remove it{}.", m.label(), code.map_or(String::new(), |c| format!(" (code {c})")))) }
                                    else if remove::still_there(&p) { Outcome::Still(format!("{} ended, but the package is still there.", m.label())) }
                                    else if let Some(n) = left { Outcome::Still(format!("{} removed the package, but {n} is still in Windows' list of programs.", m.label())) }
                                    else { Outcome::Gone }
                                };
                                match m {
                                    // From this account, never through the helper.
                                    list::packages::Manager::Scoop => match remove::start_scoop(id) {
                                        run::Start::Ok(mut r) => {
                                            r.own(&[]);
                                            let stopped = follow(&mut r, &name, false, &q, &ask_rx, &send);
                                            let code = r.code();
                                            judge(stopped, code)
                                        }
                                        run::Start::Missing => Outcome::Not("Windows PowerShell is missing, so Scoop can't run.".into()),
                                        run::Start::NeedsAdmin => Outcome::Not("Scoop asked for administrator rights. Shimatsu removes only Scoop packages of your own account.".into()),
                                        run::Start::Failed(e) => Outcome::Not(e),
                                    },
                                    list::packages::Manager::Chocolatey => match (helper.as_mut(), &declined) {
                                        (Some(h), _) if h.alive() => match h.choco(id) {
                                            Ok(rid) => {
                                                let mut t = There { h, id: rid, last: (true, None, vec![]) };
                                                let stopped = follow(&mut t, &name, false, &q, &ask_rx, &send);
                                                let code = t.code();
                                                t.h.done(rid);
                                                judge(stopped, code)
                                            }
                                            Err(e) => Outcome::Not(e),
                                        },
                                        (_, Some(e)) => Outcome::Not(e.clone()),
                                        _ => Outcome::Not("The administrator helper isn't running any more.".into()),
                                    },
                                }
                            }
                            Way::Own { line, quiet, .. } => {
                                let judge = |finished: Option<bool>, code: Option<u32>| {
                                    let Some(stopped) = finished else {
                                        st.store(true, Relaxed);
                                        return Outcome::Not("Lost track of the uninstaller. Check that it finished before looking for leftovers. The queue has stopped.".into());
                                    };
                                    if !remove::still_there(&p) { Outcome::Gone }
                                    else if stopped { Outcome::Still("You stopped its uninstaller, so it's still installed.".into()) }
                                    else if code == Some(1602) { Outcome::Still("Its uninstaller was cancelled.".into()) }
                                    else { Outcome::Still("Its uninstaller ended, but the program is still installed.".into()) }
                                };
                                let own = remove::own_files(&b, line);
                                // Here in the window, without more rights than it has. If the uninstaller needs more, Windows asks about that file.
                                let here = |send: &dyn Fn(News)| match remove::start(line) {
                                    run::Start::Ok(mut r) => {
                                        r.own(&own);
                                        let stopped = follow(&mut r, &name, *quiet, &q, &ask_rx, send);
                                        let code = r.code();
                                        judge(stopped, code)
                                    }
                                    run::Start::NeedsAdmin => Outcome::Not("It needs administrator rights.".into()),
                                    run::Start::Missing => Outcome::Not("Its uninstaller is missing.".into()),
                                    run::Start::Failed(e) => Outcome::Not(e),
                                };
                                if let Some(key) = everyone {
                                    match (helper.as_mut(), &declined) {
                                        (Some(h), _) if h.alive() => match h.run(&key, *quiet, &own) {
                                            Ok(id) => {
                                                let mut t = There { h, id, last: (true, None, vec![]) };
                                                let stopped = follow(&mut t, &name, *quiet, &q, &ask_rx, &send);
                                                let code = t.code();
                                                t.h.done(id);
                                                judge(stopped, code)
                                            }
                                            // Other programs could have changed that file, so the helper doesn't lend it its rights.
                                            Err(e) if e == remove::helper::ASK => here(&send),
                                            Err(e) => Outcome::Not(e),
                                        },
                                        (_, Some(e)) => Outcome::Not(e.clone()),
                                        _ => Outcome::Not("The administrator helper isn't running any more.".into()),
                                    }
                                } else { here(&send) }
                            }
                        } };
                        // Only that it was an uninstaller: not whose, and not that Steam or the Store was asked.
                        if let (Outcome::Not(why), Way::Own { .. }, None) = (&outcome, &way, &declined) { blame(why, Problem::UninstallerStart); }
                        let found = if matches!(outcome, Outcome::Gone | Outcome::Forced) {
                            send(News::Stage(Stage::Finding(name.clone())));
                            // As it is now: what was one of this PC's protectors until a moment ago may have leftovers, too.
                            match World::here() {
                                Ok(t) => {
                                    let mut f = remove::leftovers(&p, &b, &t);
                                    for (e, eb) in &linked { remove::merge(&mut f, remove::leftovers(e, eb, &t)); }
                                    f
                                }
                                Err(_) => {
                                    st.store(true, Relaxed);
                                    done.push(Done { program: p.clone(), outcome: Outcome::Not("The list of protected files could not be refreshed. No leftovers were selected.".into()), found: vec![] });
                                    rounds.push((p, b, vec![]));
                                    break;
                                }
                            }
                        } else { vec![] };
                        done.push(Done { program: p.clone(), outcome, found: found.clone() });
                        rounds.push((p, b, found));
                    }
                    send(News::Left(done));
                    send(News::History(history(&vault, &mut helper)));
                }
                Ask::Clean(picked) => {
                    let Some(v) = vault.as_mut() else { send(News::Failed(format!("Nothing was cleaned. {shut}"))); continue };
                    let (boxed, bytes, mut stays) = clean_rounds(&picked, &rounds, v, &mut helper, &send);
                    held = in_use(&picked, &rounds, &mut stays);
                    last = (boxed, bytes, stays.clone());
                    send(News::Cleaned { boxed, bytes, stays, busy: busy_names(&held) });
                    send(News::History(history(&vault, &mut helper)));
                }
                Ask::CloseAndRetry => {
                    let Some(v) = vault.as_mut() else { send(News::Failed(format!("Nothing was cleaned. {shut}"))); continue };
                    // Asked politely, the way Windows does before an update. Then only those things are tried again.
                    for (_, _, path, _, _) in &held { remove::held::close(path); }
                    std::thread::sleep(Duration::from_millis(800));
                    let mut picked: Vec<(usize, Vec<usize>)> = vec![];
                    for (r, i, _, _, _) in &held { match picked.iter_mut().find(|p| p.0 == *r) { Some(p) => p.1.push(*i), None => picked.push((*r, vec![*i])) } }
                    let tried: Vec<String> = held.iter().map(|h| h.3.clone()).collect();
                    let (boxed, bytes, mut stays) = clean_rounds(&picked, &rounds, v, &mut helper, &send);
                    held = in_use(&picked, &rounds, &mut stays);
                    last.0 += boxed;
                    last.1 += bytes;
                    last.2.retain(|(w, _)| !tried.contains(w));
                    last.2.extend(stays);
                    send(News::Cleaned { boxed: last.0, bytes: last.1, stays: last.2.clone(), busy: busy_names(&held) });
                    send(News::History(history(&vault, &mut helper)));
                }
                Ask::Undo(ids, swap) => {
                    // Newest first: what it left behind, then the settings saved before its uninstaller ran.
                    let mut all = remove::helper::Back::default();
                    let mut add = |b: remove::helper::Back| { all.done += b.done; all.taken += b.taken; all.wrong.extend(b.wrong); };
                    let fail = |e: String| remove::helper::Back { wrong: vec![e], ..Default::default() };
                    // Some of it is in the administrator's box: without the helper nothing comes back, rather than half of it.
                    if ids.split('|').any(|i| i.starts_with("A:")) && helper.as_ref().is_none_or(|h| !h.alive()) {
                        send(News::Stage(Stage::Finding("Windows asks for administrator rights".into())));
                        match start_helper(false) { Ok(h) => helper = Some(h), Err(e) => { send(News::Failed(format!("{e} So nothing was brought back yet."))); continue; } }
                        send(News::Stage(Stage::Finding("Bringing it back".into())));
                    }
                    for id in ids.split('|') {
                        if let Some(id) = id.strip_prefix("A:") {
                            match helper.as_mut() { Some(h) => add(h.undo(id, swap).unwrap_or_else(fail)), None => add(fail("The administrator helper isn't running any more.".into())) }
                        } else if let Some(v) = vault.as_mut() {
                            match v.undo(id, None, if swap { shimatsu_core::Clash::Swap } else { shimatsu_core::Clash::Ask }, now()) {
                                Ok(r) => add(remove::helper::back_of(v, id, r)),
                                Err(e) => add(fail(e.to_string())),
                            }
                        } else { add(fail(shut.clone())); }
                    }
                    for w in &all.wrong { blame(w.rsplit_once(": ").map_or(w, |w| w.1), Problem::UndoStays); }
                    let clash = (all.taken > 0).then_some(ids);
                    send(News::Undone(all, clash));
                    send(News::History(history(&vault, &mut helper)));
                }
                Ask::Erase(lines) => {
                    let (theirs, mine): (Vec<&str>, Vec<&str>) = lines.iter().flat_map(|l| l.split('|')).partition(|i| i.starts_with("A:"));
                    let (mut wrong, mut lost) = (vec![], vault.as_ref().map_or(0, |v| v.lost.len()));
                    // The administrator's part first. If the person says no there, nothing goes, rather than half of it.
                    if !theirs.is_empty() {
                        send(News::Stage(Stage::Finding("Windows asks for administrator rights".into())));
                        if let Some(h) = helper.take() { h.end(); }
                        let ids: Vec<String> = theirs.iter().map(|i| i[2..].to_string()).collect();
                        match Helper::start_to_erase(&ids).map_err(no_helper) {
                            Ok(mut h) => {
                                send(News::Stage(Stage::Finding("Deleting it for good".into())));
                                match h.erase() { Ok((w, n)) => { wrong.extend(w); lost += n; } Err(e) => wrong.push(e) }
                                helper = Some(h);
                            }
                            Err(e) => { send(News::Failed(format!("{e} So nothing was deleted."))); continue; }
                        }
                    }
                    for id in mine {
                        let Some(v) = vault.as_mut() else { wrong.push(shut.clone()); break };
                        let title = v.jobs.iter().find(|j| j.id == id).map(|j| j.title.clone()).unwrap_or_default();
                        match v.erase(id) { Ok(()) | Err(shimatsu_core::No::Gone) => {} Err(e) => wrong.push(format!("{title}: {e}")) }
                    }
                    for w in &wrong { blame(w.rsplit_once(": ").map_or(w, |w| w.1), Problem::EraseStays); }
                    send(News::Erased(wrong, lost));
                    send(News::History(history(&vault, &mut helper)));
                }
                Ask::Startup => send(News::Startup(startup::list())),
                Ask::Turn(e, on) => {
                    let mut r = startup::set(e.place, &e.name, on);
                    if r == Err(shimatsu_core::No::NeedsAdmin) || r == Err(shimatsu_core::No::Denied) {
                        if let Some(word) = startup::word(e.place) {
                            if helper.as_ref().is_none_or(|h| !h.alive()) {
                                send(News::Stage(Stage::Finding("Windows asks for administrator rights".into())));
                                match start_helper(true) { Ok(h) => helper = Some(h), Err(e) => { send(News::Failed(e)); send(News::Startup(startup::list())); continue; } }
                            }
                            if let Some(h) = helper.as_mut() { r = h.startup(word, &e.name, on).map_err(shimatsu_core::No::Failed); }
                        }
                    }
                    if let Err(w) = r { blame(&w.to_string(), Problem::StartupTurn); send(News::Failed(format!("{} stayed as it was. {w}", e.title))); }
                    send(News::Startup(startup::list()));
                }
                Ask::Old => {
                    let world = whole!();
                    let all = list::all(world);
                    let old = find::old::find(&all, &Scan::new(&world), &world, &watch::all(), find::old::QUIET, &st);
                    rounds.clear();
                    let mut done = vec![];
                    for o in old {
                        // Not a removal by force: the program went long ago.
                        let p = Program { broken: list::Broken::None, ..nameless(&o.who.name) };
                        done.push(Done { program: p.clone(), outcome: Outcome::Old(o.who.homes.is_empty() && o.rec.is_none()), found: o.found.clone() });
                        rounds.push((p, Before { who: o.who, settings: vec![], rec: o.rec }, o.found));
                    }
                    // Nothing found is an answer, too.
                    if done.is_empty() { done.push(Done { program: nameless("Old leftovers"), outcome: Outcome::Old(false), found: vec![] }); rounds.push((nameless("Old leftovers"), Before { who: Who::default(), settings: vec![], rec: None }, vec![])); }
                    send(News::Left(done));
                }
                Ask::Watch(setup, args) => {
                    let name = std::path::Path::new(&setup).file_stem().map_or("The setup".into(), |s| s.to_string_lossy().into_owned());
                    // Windows' reporting needs administrator rights, so the helper runs it. Without, only the photos are compared.
                    // A trial of what happens when the person says no to Windows' question.
                    let plain = cfg!(feature = "try") && std::env::var_os("SHIMATSU_TRY_PLAIN").is_some();
                    if !plain && helper.as_ref().is_none_or(|h| !h.alive()) {
                        send(News::Watching(Watching::Asking));
                        if let Ok(h) = start_helper(true) { helper = Some(h); }
                    }
                    let traced = !plain && helper.as_mut().is_some_and(|h| h.alive() && h.watch().is_ok());
                    send(News::Watching(Watching::Photo(true)));
                    let w = watch::Watching::begin(&folders.sid, &setup);
                    // Started as the person, the way a double-click would. Windows asks if the setup wants administrator rights.
                    let sys = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
                    let (file, rest) = if setup.to_lowercase().ends_with(".msi") { (format!(r"{sys}\System32\msiexec.exe"), format!("/i \"{setup}\" {args}")) } else { (setup.clone(), args.clone()) };
                    let started = match run::start(&format!("\"{file}\" {rest}")) { run::Start::NeedsAdmin => run::start_raised(&file, &rest), s => s };
                    let stop_trace = |h: &mut Option<Helper>| { if traced { if let Some(h) = h.as_mut() { let _ = h.seen(&Wanted::new()); } } };
                    let mut r = match started {
                        run::Start::Ok(r) => r,
                        run::Start::Missing => { stop_trace(&mut helper); send(News::WatchEnded("The setup isn't there any more.".into())); continue; }
                        run::Start::NeedsAdmin => { stop_trace(&mut helper); send(News::WatchEnded("The setup needs administrator rights.".into())); continue; }
                        run::Start::Failed(e) => { blame(&e, Problem::WatchStart); stop_trace(&mut helper); send(News::WatchEnded(e)); continue; }
                    };
                    let t0 = Instant::now();
                    let mut cancel = false;
                    while r.busy() {
                        if q.load(Relaxed) { cancel = true; break; }
                        send(News::Watching(Watching::Setup { name: name.clone(), secs: t0.elapsed().as_secs(), still: r.running(), traced }));
                        match ask_rx.rx.recv_timeout(Duration::from_millis(400)) { Ok(Ask::WatchDone) => break, Ok(Ask::WatchCancel) => { cancel = true; break; } Ok(a) => ask_rx.keep(a), Err(_) => {} }
                    }
                    drop(r);
                    if cancel { stop_trace(&mut helper); send(News::WatchEnded("Stopped watching. Nothing was kept.".into())); continue; }
                    send(News::Watching(Watching::Photo(false)));
                    // Some setups write a little more as they end, and Windows reports a moment late.
                    std::thread::sleep(Duration::from_millis(2500));
                    if traced {
                        for _ in 0..50 {
                            match helper.as_mut().and_then(|h| h.quiet()) { Some((quiet, alive)) if quiet > 5.0 || (quiet > 1.5 && !alive) => break, None => break, _ => {} }
                            std::thread::sleep(Duration::from_millis(400));
                        }
                    }
                    let fresh = w.after();
                    let seen = if traced { helper.as_mut().and_then(|h| h.seen(&watch::wanted(&fresh)).ok()) } else { None };
                    let mut rec = w.record(&fresh, seen.as_ref());
                    if let Err(e) = rec.save() { trouble(Problem::WatchSave); send(News::Failed(format!("The list couldn't be kept: {e}"))); }
                    send(News::Watched(show_watched(rec, whole!())));
                    send(News::Records(watch::all()));
                }
                Ask::Records => send(News::Records(watch::all())),
                Ask::DropList(file) => {
                    let Some(v) = vault.as_mut() else { send(News::Dropped(format!("The list stays. {shut}"))); continue };
                    let Some(rec) = watch::all().into_iter().find(|r| r.file == file) else { send(News::Records(watch::all())); send(News::Dropped("That list isn't there any more.".into())); continue };
                    let items: Vec<shimatsu_core::Item> = rec.parts.iter().map(|p| shimatsu_core::Item::new(shimatsu_core::What::File(w(&p.to_string_lossy())), true, "Shimatsu's list of what came with it")).collect();
                    let said = match v.remove(&format!("{}, Shimatsu's list", rec.setup_name()), None, items, now()) {
                        Ok(j) if v.jobs[j].boxed().count() == rec.parts.len() => "The list is in Shimatsu's box. History can bring it back.".to_string(),
                        Ok(j) if v.jobs[j].boxed().count() > 0 => "Part of the list is in Shimatsu's box; the rest is in use. History can bring it back.".into(),
                        Ok(_) => "The list stays: another program is using it. Try again in a moment.".into(),
                        Err(e) => format!("The list stays: {e}"),
                    };
                    send(News::Records(watch::all()));
                    send(News::History(history(&vault, &mut helper)));
                    send(News::Dropped(said));
                }
                Ask::ShowWatched(file) => {
                    if let Some(rec) = read_list(file, &send) { send(News::Watched(show_watched(rec, whole!()))); }
                }
                Ask::TakeBack(file) => {
                    let Some(rec) = read_list(file, &send) else { continue };
                    let w = show_watched(rec, whole!());
                    let p = nameless(&w.rec.setup_name());
                    // It has no entry to go by, so its list stands for it. Then both boxes' parts are one line in History.
                    let id = shimatsu_core::names::w(&format!("watched {}", w.rec.file.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned())));
                    let b = Before { who: Who { id, name: p.name.clone(), ..Default::default() }, settings: vec![], rec: Some(w.rec.clone()) };
                    rounds.clear();
                    rounds.push((p.clone(), b, w.found.clone()));
                    send(News::Left(vec![Done { program: p, outcome: Outcome::Forced, found: w.found }]));
                }
                Ask::Hang(..) | Ask::WatchDone | Ask::WatchCancel => {}
            }
        }
    });
    Live { ask: ask_tx, news: news_rx, quit, stop, hurry }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn made_up(name: &str, version: &str) -> Program { Program { version: version.into(), keys: vec![w(&format!(r"\REGISTRY\MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{name}"))], ..nameless(name) } }
    /// Removing goes by the fresh list only: a row from the kept list that no longer matches is nothing to remove.
    #[test]
    fn only_a_fresh_program_is_removed() {
        let fresh_list = [made_up("Lantern", "2"), made_up("Maple", "1")];
        let t = World::default();
        assert_eq!(fresh(&made_up("Lantern", "1"), &fresh_list, &t).unwrap().version, "2");
        // Damaged or made by someone else: a known entry under another name.
        assert!(fresh(&Program { name: "Notepad".into(), ..made_up("Lantern", "2") }, &fresh_list, &t).is_none());
        assert!(fresh(&made_up("Birch", "1"), &fresh_list, &t).is_none());
        // Whether it protects this PC is never taken from the list.
        let mut g = made_up("Maple", "1");
        g.guarded = true;
        assert!(!fresh(&g, &fresh_list, &t).unwrap().guarded);
    }
    #[test]
    fn sizes_known_from_before_only_for_the_same_version() {
        let known = vec![(made_up("Lantern", "1"), 500), (made_up("Maple", "1"), 700)];
        assert_eq!(sizes_from(&known, &[made_up("Maple", "1"), made_up("Lantern", "2"), made_up("Birch", "1")]), [700, 0, 0]);
    }
    /// What the person decided, or what a rule keeps, is never noted: it would tell what they have.
    #[test]
    fn only_real_problems_are_noted() {
        use shimatsu_core::No;
        let of = |w: &str| problem_of(w, Problem::CleanStays);
        for n in [No::Guarded, No::InUse, No::Taken, No::Raised, No::Ours, No::Lives("Kite".into())] { assert_eq!(of(&n.to_string()), None, "{n}"); }
        assert_eq!((of("You said no when Windows asked."), of(AGAIN)), (None, None));
        for n in [No::Denied, No::Damaged, No::Full, No::Half, No::Failed("Kite".into())] { assert_eq!(of(&n.to_string()), Some(Problem::CleanStays), "{n}"); }
        let helper = include_str!("../../remove/src/helper.rs");
        for w in [SILENT, "The helper is gone."] { assert!(helper.contains(w)); assert_eq!(of(w), Some(Problem::HelperSilent)); }
        for w in shimatsu_core::KEPT { assert_eq!(of(w), None); }
        assert_eq!(of(&format!("{NO_START} The helper didn't answer.")), None);
        // Bringing back is different: something missing from the box is the worst that can happen.
        let back = |n: No| problem_of(&n.to_string(), Problem::UndoStays);
        assert_eq!((back(No::Gone), back(No::Link), back(No::Damaged)), (Some(Problem::UndoStays), Some(Problem::UndoStays), Some(Problem::UndoStays)));
        assert_eq!((back(No::Taken), back(No::Without)), (None, None));
        assert!(helper.contains(&format!("\"{SAID_NO}")) && include_str!("../../remove/src/run.rs").contains(&format!("\"{SAID_NO}")));
    }
    #[test]
    fn each_removal_has_a_line_of_its_own() {
        let p = |id: &str, title: &str, time, saved_in: u8| Past { what: vec![], id: id.into(), title: title.into(), time, start: time, bytes: 1, things: 1, keep: false, forced: false, saved: saved_in > 0, saved_in, left: (saved_in == 0) as usize, program: vec![65] };
        let save = format!("{}Kite", shimatsu_core::vault::SAVED);
        let way = format!("{}Kite", shimatsu_core::vault::MADE_WAY);
        let ids = |v: Vec<Past>| one_line_each(v).into_iter().map(|p| p.id).collect::<Vec<_>>();
        // Settings in both boxes, half an hour in its uninstaller, then leftovers in both.
        assert_eq!(ids(vec![p("1", &save, 100, 1), p("A:1", &save, 101, 2), p("2", "Kite", 1900, 0), p("A:2", "Kite", 1905, 0)]), ["A:2|2|A:1|1"]);
        // Removed twice within the hour.
        assert_eq!(ids(vec![p("1", &save, 100, 1), p("2", "Kite", 110, 0), p("3", &save, 900, 1), p("4", "Kite", 910, 0)]), ["4|3", "2|1"]);
        assert_eq!(ids(vec![p("1", &save, 100, 1), p("A:1", &save, 900, 2), p("2", "Kite", 910, 0)]), ["2|A:1", "1"]);
        // What made way is never part of it.
        assert_eq!(ids(vec![p("1", "Kite", 100, 0), p("2", &way, 120, 0), p("3", "Kite", 140, 0)]), ["3|1", "2"]);
    }
}
