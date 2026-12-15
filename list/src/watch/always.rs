// SPDX-License-Identifier: GPL-3.0-only

//! Automatic watching. Windows wakes it when its list of programs changes. Then its journal says which files are new,
//! the registry is compared with the last look, and the rules say what came with the program.
//! Only reads, apart from its own lists in Shimatsu's folder. Needs no administrator.
use super::{books::{Books, New}, journal::Log, now, photo::{self, What}, rules::{self, Came, Says, Thing}, Auto, Entry, Record, Sure};
use crate::{classic, find::who::{self, Who}, Program};
use shimatsu_core::{names::*, World};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, ptr::{null, null_mut}};
use windows_sys::Win32::Foundation::*;

/// Windows counts time in ten-millionths of a second.
pub const SECOND: u64 = 10_000_000;
pub fn windows_now() -> u64 { (now() + 11_644_473_600) * SECOND }

pub fn folder() -> PathBuf { PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join(r"Shimatsu\Always") }

/// Looking steps aside for everything else, also at the disk. Set for each thread: for a whole process Windows would
/// also keep its memory so small that it has to fetch it back all the time.
pub static CALM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(super) fn calm() { use windows_sys::Win32::System::Threading::*; if CALM.load(std::sync::atomic::Ordering::Relaxed) { unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN); } } }

// ---- which programs, and when ----

pub fn programs(t: &World) -> Vec<Program> { classic::list(t) }
/// Every entry with its version, to see what came, went or was updated.
pub fn marks(list: &[Program]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = list.iter().flat_map(|p| p.keys.iter().map(|k| (show(k), p.version.replace(['\t', '\n', '\r'], " ")))).collect();
    v.sort();
    v
}

/// Lies where setups lie: in the folder for temporary files, or in Downloads itself or one folder further.
fn unpacked(low: &str) -> bool {
    low.contains(r"\appdata\local\temp\") || low.rsplit_once(r"\downloads\").is_some_and(|(_, rest)| rest.matches('\\').count() < 2)
}
/// What a programmer's tools build and start all day, also under names like "x-setup.exe".
fn built(low: &str) -> bool { [r"\debug\build\", r"\debug\deps\", r"\release\build\", r"\release\deps\", r"\target\debug\", r"\target\release\", r"\node_modules\"].iter().any(|w| low.contains(w)) }
/// A setup's name without its ending: Inno Setup unpacks "x.exe" as "x.tmp" and goes on there.
fn stem(name: &str) -> String { name.rsplit_once('.').map_or(name, |n| n.0).to_lowercase() }

#[derive(Clone, Debug)]
pub struct Process { pub id: usize, pub parent: usize, pub name: String, pub since: u64, pub file: String, /// How much it wrote so far, in bytes.
    pub wrote: u64 }
/// Everything that runs, also what runs as administrator.
pub fn processes() -> Vec<Process> {
    #[link(name = "ntdll")]
    unsafe extern "system" { fn NtQuerySystemInformation(class: u32, out: *mut std::ffi::c_void, len: u32, need: *mut u32) -> i32; }
    let mut room = vec![0u64; 1 << 16];
    loop {
        let mut need = 0;
        let s = unsafe { NtQuerySystemInformation(5, room.as_mut_ptr() as _, (room.len() * 8) as u32, &mut need) };
        if s == 0 { break; }
        if s != 0xC0000004u32 as i32 || room.len() > 1 << 23 { return vec![]; }
        room = vec![0; need as usize / 8 + 8192];
    }
    let mut out = vec![];
    let mut at = room.as_ptr() as *const u8;
    unsafe {
        loop {
            let q = |o: usize| (at.add(o) as *const usize).read_unaligned();
            let n = (at.add(56) as *const u16).read_unaligned() as usize / 2;
            let name = if q(64) == 0 { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(q(64) as *const u16, n)) };
            out.push(Process { id: q(80), parent: q(88), name, since: q(32) as u64, file: String::new(), wrote: q(240) as u64 });
            let step = (at as *const u32).read_unaligned();
            if step == 0 { break; }
            at = at.add(step as usize);
        }
    }
    out
}
pub fn file_of(id: usize) -> String {
    use windows_sys::Win32::System::Threading::*;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id as u32);
        if h.is_null() { return file_said(id); }
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n);
        CloseHandle(h);
        if ok == 0 { String::new() } else { String::from_utf16_lossy(&b[..n as usize]) }
    }
}
/// The same for what runs as another account: Windows tells it without opening the program, as "\Device\HarddiskVolume3\…".
fn file_said(id: usize) -> String {
    #[link(name = "ntdll")]
    unsafe extern "system" { fn NtQuerySystemInformation(class: u32, out: *mut std::ffi::c_void, len: u32, need: *mut u32) -> i32; }
    let mut b = vec![0u16; 2048];
    // The number, then a text's length, its room and where it is.
    let mut q = [id, 4096 << 16, b.as_mut_ptr() as usize];
    if unsafe { NtQuerySystemInformation(0x58, q.as_mut_ptr() as _, 24, null_mut()) } != 0 { return String::new(); }
    let said = String::from_utf16_lossy(&b[..((q[1] & 0xffff) / 2).min(2048)]);
    let there = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
    (0..26u8).filter(|i| there & 1 << i != 0).map(|i| (b'A' + i) as char).find_map(|c| {
        let mut d = [0u16; 512];
        let n = unsafe { windows_sys::Win32::Storage::FileSystem::QueryDosDeviceW(wz(&format!("{c}:")).as_ptr(), d.as_mut_ptr(), 512) };
        let d = String::from_utf16_lossy(&d[..d.iter().position(|x| *x == 0).unwrap_or(0).min(n as usize)]);
        said.strip_prefix(&d).filter(|r| !d.is_empty() && r.starts_with('\\')).map(|r| format!("{c}:{r}"))
    }).unwrap_or_default()
}
/// What looks like a setup among what runs, started after the last look: the first of its chain, which the person started.
pub fn setups(after: u64) -> Vec<Process> {
    let all = processes();
    let by: HashMap<usize, &Process> = all.iter().map(|p| (p.id, p)).collect();
    const NOT: [&str; 15] = ["trustedinstaller.exe", "tiworker.exe", "installagent.exe", "explorer.exe", "services.exe", "svchost.exe", "powershell.exe", "pwsh.exe", "cmd.exe", "wininit.exe", "system", "sihost.exe", "conhost.exe", "consent.exe", "seikatsu.exe"];
    let mut out: Vec<Process> = vec![];
    let like = |p: &Process, file: &str| {
        let (name, low) = (p.name.to_lowercase(), file.to_lowercase());
        !NOT.contains(&name.as_str()) && !built(&low) && (name == "msiexec.exe" || ["setup", "install", ".tmp"].iter().any(|w| name.contains(w)) || unpacked(&low))
    };
    for p in all.iter().filter(|p| p.since > after && p.id > 4) {
        let file = file_of(p.id);
        if !like(p, &file) { continue; }
        // Up to the one the person started, but not to the browser they started it from. A number can be given out
        // again, so a parent has to be older.
        let mut top = Process { file, ..p.clone() };
        let wrote = p.wrote;
        while let Some(q) = by.get(&top.parent).filter(|q| q.since <= top.since && q.since > after) {
            let file = file_of(q.id);
            if !like(q, &file) && stem(&q.name) != stem(&top.name) { break; }
            top = Process { file, ..(*q).clone() };
        }
        // What its helpers write counts as its own.
        match out.iter_mut().find(|o| o.id == top.id) { Some(o) => o.wrote += wrote, None => out.push(Process { wrote, ..top }) }
    }
    for p in out.iter_mut().filter(|p| p.name.eq_ignore_ascii_case("msiexec.exe")) { if let Some(f) = package(&line_of(p.id)) { p.file = f; } }
    out
}
/// The line a program was started with. Empty if Windows doesn't say.
fn line_of(id: usize) -> String {
    use windows_sys::Win32::System::Threading::*;
    #[link(name = "ntdll")]
    unsafe extern "system" { fn NtQueryInformationProcess(p: HANDLE, class: i32, out: *mut std::ffi::c_void, len: u32, used: *mut u32) -> i32; }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id as u32);
        if h.is_null() { return String::new(); }
        // A length, then where the text is, then the text itself.
        let (mut b, mut n) = (vec![0u64; 8300], 0);
        let s = NtQueryInformationProcess(h, 60, b.as_mut_ptr() as _, (b.len() * 8) as u32, &mut n);
        CloseHandle(h);
        let len = (b[0] & 0xffff) as usize / 2;
        if s != 0 || 16 + len * 2 > n as usize { return String::new(); }
        String::from_utf16_lossy(std::slice::from_raw_parts((b.as_ptr() as *const u16).add(8), len))
    }
}
/// The package that Windows' installer was started with.
fn package(line: &str) -> Option<String> {
    let is = |s: &&str| s.to_lowercase().ends_with(".msi");
    line.split('"').skip(1).step_by(2).map(str::trim).find(is).or_else(|| line.split_whitespace().find(is)).map(str::to_string)
}
/// Is Windows' installer at work right now? It holds this while it installs, whoever started it.
pub fn installer_works() -> bool {
    use windows_sys::Win32::System::Threading::*;
    unsafe {
        let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, windows_sys::w!("Global\\_MSIExecute"));
        if h.is_null() { return GetLastError() == ERROR_ACCESS_DENIED; }
        CloseHandle(h);
        true
    }
}

/// What the waiting part tells the one that looks.
#[derive(Clone, Debug, Default)]
pub struct Told {
    /// The setups that were seen running.
    pub setups: Vec<Process>,
    /// Programs that were noted already while their setup was still open: now it has gone on or closed.
    pub again: Vec<String>,
    /// Since when somebody was watching. What came before that came unseen.
    pub awake: u64,
}
fn seconds(windows: u64) -> u64 { (windows / SECOND).saturating_sub(11_644_473_600) }
/// Shimatsu itself isn't noted: only its own uninstaller knows how to take it away.
fn ours(p: &Program) -> bool { p.keys.iter().any(|k| show(k).to_lowercase().ends_with(r"\currentversion\uninstall\shimatsu")) }
/// When its entry in Windows' list was last written.
fn entry_time(p: &Program) -> Option<u64> {
    #[cfg(test)] if let Some(t) = super::stage::entry_time(p) { return t; }
    p.keys.iter().filter_map(|k| shimatsu_core::reg::Key::open(None, k, shimatsu_core::reg::Rights { admin: false }, false).ok()?.written().ok()).min()
}

/// The lists for the programs that are new or have a new version. `known`: the lists there are already.
/// Also says how many new files couldn't be found by their number: gone again, or only administrators may ask.
pub fn records(before: &Books, new: &[New], log: &Log, list: &[Program], told: &Told, known: &[Record]) -> (Vec<Record>, usize) {
    let setups = &told.setups[..];
    // 0: the clock was set back, so nobody knows when the last look was.
    let last = if before.time == 0 { windows_now() } else { before.time };
    let old: HashMap<&str, &str> = before.programs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let again = |p: &Program| p.keys.iter().any(|k| told.again.iter().any(|a| a.eq_ignore_ascii_case(&show(k))));
    // The same version installed over itself: Windows' list looks the same, but its own setup ran and wrote its entry again.
    let over = |p: &Program| its_setups(p, setups).iter().map(|s| s.since).min().is_some_and(|b| entry_time(p).is_some_and(|e| e >= b));
    let came: Vec<&Program> = list.iter().filter(|p| !ours(p) && (again(p) || over(p) || p.keys.iter().any(|k| old.get(show(k).as_str()) != Some(&p.version.as_str())))).collect();
    if came.is_empty() { return (vec![], 0); }
    // A setup around a package makes two entries for one program, and the package hides its own. The one that is shown gets all.
    let inside = |p: &Program, q: &Program| p.hidden == Some(crate::Hidden::Asked) && q.hidden.is_none() && who::product(&p.name) == who::product(&q.name) && p.maker == q.maker && (p.home.is_none() || q.home.is_none() || p.home == q.home);
    let around = |p: &Program| { let v: Vec<&Program> = came.iter().copied().filter(|q| inside(p, q)).collect(); if let [q] = v[..] { Some(q.keys.clone()) } else { None } };
    let packed_in: Vec<(Vec<Name>, &Program)> = came.iter().filter_map(|p| Some((around(p)?, *p))).collect();
    let came: Vec<&Program> = came.iter().copied().filter(|p| !packed_in.iter().any(|(_, i)| i.keys == p.keys)).collect();
    // The list an addition goes to, if the program was there before or was noted already. `None` inside: "Install with
    // Shimatsu" saw this very installation, and knows it better.
    let there = |p: &Program| p.keys.iter().any(|k| old.contains_key(show(k).as_str()));
    let base: Vec<Option<Option<&Record>>> = came.iter().map(|p| {
        let r = known.iter().find(|r| r.keys.iter().any(|k| p.keys.iter().any(|q| show(q).eq_ignore_ascii_case(k))))?;
        let now = r.end >= seconds(last);
        if now && r.auto == Auto::No && !r.joined { return Some(None); }
        (now || there(p) || again(p)).then_some(Some(r))
    }).collect();
    // Without a setup that was seen: from a minute before its entry was made, as the registry tells it, or before its
    // folder was. Many setups make the entry last, and are gone right after.
    let entry = || new.iter().filter(|n| n.what == What::Key && came.iter().any(|p| p.keys.iter().any(|k| show(k).eq_ignore_ascii_case(&n.path)))).map(|n| n.when).min();
    // A folder much older than its entry was there before, whoever made it.
    let home = || { let seen = entry(); came.iter().filter(|p| !there(p)).filter_map(|p| p.home.as_ref()).filter_map(|h| { use std::os::windows::fs::MetadataExt; std::fs::metadata(show(h)).ok().map(|m| m.creation_time()) }).filter(|t| *t >= last && seen.is_none_or(|e| *t + 3 * 3600 * SECOND >= e)).min() };
    // An update has no new entry: it was written again at its end.
    let update = || came.iter().filter(|p| there(p)).filter_map(|p| entry_time(p)).min().map(|t| t.saturating_sub(240 * SECOND));
    let from = setups.iter().map(|s| s.since).min().or_else(|| entry().into_iter().chain(home()).chain(update()).min().map(|t| t.saturating_sub(60 * SECOND))).unwrap_or(last);
    let (made, lost) = log.made(from);
    let mine = folder().parent().map(|p| p.to_string_lossy().to_lowercase() + "\\").unwrap_or_default();
    let mut paths: HashSet<(bool, String)> = HashSet::new();
    let mut things: Vec<Thing> = vec![];
    let mut put = |dir: bool, path: String, things: &mut Vec<Thing>| {
        let low = path.to_lowercase();
        if !low.starts_with(&mine) && paths.insert((dir, low)) { things.push(Thing::new(if dir { What::Dir } else { What::File }, &path, "")); }
    };
    let young = |h: &str| { use std::os::windows::fs::MetadataExt; std::fs::metadata(h).is_ok_and(|m| m.is_dir() && m.creation_time() >= from) };
    // A file that only got another name or place can be older than all this.
    let mut carried: HashSet<String> = made.iter().filter(|m| m.moved && !m.folder).map(|m| m.path.to_lowercase()).collect();
    // A folder that only got another name or place holds what it held before.
    for m in made.into_iter().filter(|m| !(m.folder && m.moved) || young(&m.path)) { put(m.folder, m.path, &mut things); }
    for n in new.iter().filter(|n| n.when >= from) { things.push(Thing { what: n.what, path: n.path.clone(), text: n.text.clone(), mark: n.mark }); }
    things.extend(others_parts(&things));
    for (p, runs) in crate::find::scan::tasks() { if !before.tasks.contains(&p) { things.push(Thing { what: What::Task, mark: photo::fnv(runs.as_bytes()), path: p, text: runs }); } }

    let roots = places();
    let dirs: HashSet<String> = things.iter().filter(|t| t.what == What::Dir).map(|t| t.path.to_lowercase()).collect();
    // On a drive without a journal the folder itself says when it was made.
    let fresh = |h: &str| !roots.iter().any(|r| r == h || r.starts_with(&format!("{h}\\")))
        && (dirs.contains(h) || !log.whole(h.chars().next().unwrap_or('?').to_ascii_uppercase(), from) && std::fs::metadata(h).is_ok_and(|m| { use std::os::windows::fs::MetadataExt; m.is_dir() && m.creation_time() >= from }));
    // Through a junction or a short name, the journal knows it by its real one.
    let real = |h: &str| std::fs::canonicalize(h).ok().map(|p| p.to_string_lossy().trim_start_matches(r"\\?\").to_lowercase()).filter(|r| r != h && !r.starts_with(r"unc\"));
    // Something else that looks like a setup may have run for hours before. If its own setup is known, only what came after that start is new.
    let began = |p: &Program| its_setups(p, setups).iter().map(|s| s.since).min().map(|t| t.saturating_sub(60 * SECOND));
    let since = |p: &Program, h: &str| { use std::os::windows::fs::MetadataExt; began(p).is_none_or(|t| std::fs::metadata(h).is_ok_and(|m| m.creation_time() >= t)) };
    // Right on a drive, or anywhere else people make folders themselves, one called "Tools", or nothing like the program, can be
    // theirs and have things in it already. Without its own setup, such a folder has to be about as new as the entry.
    let gathers = |p: &Program, h: &str| { let name = h.rsplit('\\').next().unwrap_or(""); !who::good(&who::product(name)) || !Who::light(p).named(name) };
    let outside = |h: &str| h.contains(r"\temp\") || !roots.iter().any(|r| r.contains('\\') && !(r[1..].starts_with(r":\users\") && r.matches('\\').count() == 2) && !rules::personal(&format!(r"{r}\x")) && h.starts_with(&format!(r"{r}\")));
    let entered = |p: &Program| new.iter().filter(|n| n.what == What::Key && p.keys.iter().any(|k| show(k).eq_ignore_ascii_case(&n.path))).map(|n| n.when).min().or_else(|| entry_time(p));
    // The only one that was seen brought it. Not if it merely lies in Downloads, or belongs to a program that was noted already.
    let only = |p: &Program| setups.first().is_some_and(|f| setups.iter().all(|s| s.file.eq_ignore_ascii_case(&f.file)) && ["setup", "install", ".tmp", ".msi"].iter().any(|w| f.file.rsplit('\\').next().unwrap_or("").to_lowercase().contains(w))) && (told.again.is_empty() || again(p));
    let filled = |p: &Program, h: &str| { use std::os::windows::fs::MetadataExt; outside(h) && gathers(p, h) && began(p).is_none() && !only(p) && entered(p).is_some_and(|e| std::fs::metadata(h).is_ok_and(|m| m.creation_time() + 600 * SECOND < e)) };
    let mut walk: Vec<String> = vec![];
    let mut programs: Vec<Came> = came.iter().zip(&base).map(|(p, base)| {
        let mut all: Vec<&Program> = [*p].into_iter().chain(packed_in.iter().filter(|(k, _)| *k == p.keys).map(|x| x.1)).collect();
        // Windows' installer knows the package by its number. The setup around it can have one, too, that means nothing there.
        if !matches!(p.from, crate::From::Msi(_)) { all.reverse(); }
        let keys: Vec<String> = all.iter().flat_map(|p| &p.keys).map(|k| show(k).to_lowercase()).collect();
        let who = Who::light(p);
        // Only worked out: others may live there, too.
        let mut homes: Vec<String> = all.iter().filter(|p| !Who::light(p).guessed).filter_map(|p| p.home.as_ref()).map(|h| show(h).trim_end_matches('\\').to_lowercase()).collect();
        // A package says where it put its files.
        if all.iter().any(|p| matches!(p.from, crate::From::Msi(_))) {
            for c in keys.iter().filter_map(|k| k.rsplit('\\').next()).filter(|c| c.len() == 38) {
                homes.extend(rules::part_folders(&things, &rules::packed(c), &fresh));
            }
        }
        homes.extend(homes.clone().iter().filter_map(|h| real(h)));
        homes.retain(|h| !h.is_empty() && since(p, h) && real(h).map_or_else(|| fresh(h), |r| fresh(&r)) && !filled(p, h) && !h.contains(r"\start menu\") && !crate::watch::windows_books(h));
        walk.extend(homes.iter().cloned());
        // Its list says which folder was made for it. What an update puts there is its own too.
        if let Some(Some(r)) = base {
            for e in r.entries.iter().filter(|e| e.what == What::Dir && e.new && e.sure == Sure::Certain) {
                let l = e.path.to_lowercase();
                let its = p.home.as_ref().is_some_and(|h| show(h).trim_end_matches('\\').eq_ignore_ascii_case(&l)) || who.named(l.rsplit('\\').next().unwrap_or(""));
                if its && !rules::personal(&l) && !roots.contains(&l) && !crate::watch::windows_books(&l) && Path::new(&e.path).is_dir() { homes.push(l); }
            }
        }
        homes.sort();
        homes.dedup();
        Came::new(who, keys, homes)
    }).collect();
    // Another installed program that lives deeper inside one of these folders: what's there, and what starts it, is that one's,
    // also when it didn't change itself. It only takes part in the sharing, it gets no list.
    for o in list {
        let Some(h) = own_home(o) else { continue };
        let holds = programs.iter().enumerate().flat_map(|(n, c)| c.homes.iter().map(move |q| (q.len(), n))).filter(|&(len, n)| programs[n].homes.iter().any(|q| q.len() == len && h.strip_prefix(q.as_str()).is_some_and(|r| r.starts_with('\\')))).max();
        // One that isn't looked at now, but came since then, too: noted by "Install with Shimatsu" while this setup was open.
        let Some((_, n)) = holds else {
            if dirs.contains(&h) && !came.iter().any(|p| p.keys == o.keys) && !packed_in.iter().any(|(_, i)| i.keys == o.keys) && !programs.iter().any(|c| c.homes.contains(&h)) { programs.push(Came { homes: vec![h], ..Came::default() }); }
            continue;
        };
        // The package inside its own setup is no other program.
        if came.get(n).is_some_and(|p| packed_in.iter().any(|(k, i)| *k == p.keys && i.keys == o.keys)) { continue; }
        if came.get(n).is_none_or(|p| p.keys != o.keys && own_home(p).as_ref() != Some(&h)) && !programs.iter().any(|c| c.homes.contains(&h)) { programs.push(Came { homes: vec![h], ..Came::default() }); }
    }
    // The journal may have forgotten some of what's in its folder. The folder is new, so all in it is.
    let mut older: HashSet<String> = HashSet::new();
    walk.sort();
    walk.dedup();
    for h in &walk {
        let top = things.iter().find(|t| t.what == What::Dir && t.path.eq_ignore_ascii_case(h)).map(|t| t.path.clone())
            .or_else(|| std::fs::canonicalize(h).ok().map(|p| p.to_string_lossy().trim_start_matches(r"\\?\").to_string())).unwrap_or(h.clone());
        put(true, top.clone(), &mut things);
        let mut todo = vec![PathBuf::from(top)];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(photo::long(&d)).into_iter().flatten().flatten() {
                let Ok(t) = e.file_type() else { continue };
                let p = d.join(e.file_name());
                let s = p.to_string_lossy().into_owned();
                // The journal knows everything since then, but not this, and it's older: its folder was only moved or renamed.
                let whole = log.whole(h.chars().next().unwrap_or('?').to_ascii_uppercase(), from);
                let moved = || whole && e.metadata().is_ok_and(|m| { use std::os::windows::fs::MetadataExt; m.creation_time() < from });
                let had = things.len();
                put(t.is_dir(), s.clone(), &mut things);
                if things.len() > had { if moved() { older.insert(s.to_lowercase()); } else if !whole { carried.insert(s.to_lowercase()); } }
                if t.is_dir() && !t.is_symlink() { todo.push(p); }
            }
        }
    }
    {
        let _com = crate::store::Com::new();
        for t in things.iter_mut().filter(|t| t.what == What::File && t.path.to_lowercase().ends_with(".lnk")) { t.text = crate::used::leads(&t.path).map(|l| shimatsu_core::here::expand(&l)).unwrap_or_default(); }
    }
    let says = rules::share(&things, &programs, &roots);
    // Also the drives its folders are on.
    let whole = log.whole('C', from) && walk.iter().all(|h| log.whole(h.chars().next().unwrap_or('C').to_ascii_uppercase(), from));
    let out = came.iter().zip(&base).enumerate().filter_map(|(n, (p, base))| {
        let base = match base { Some(None) => return None, Some(Some(r)) => Some(*r), None => None };
        // What looks like the person's and was made after its setup, or beside an update, isn't certain.
        let late = entry_time(p).unwrap_or(from + 60 * SECOND) + 60 * SECOND;
        let update = base.is_some() || there(p);
        // Another setup can be open for hours. What was there before its own began isn't from that.
        let start = began(p).unwrap_or(from);
        // Only its setup went on: it's no update. What has changed since the first look can be the person's work.
        let same = again(p) && p.keys.iter().all(|k| old.get(show(k).as_str()) == Some(&p.version.as_str()));
        // What its list knew already is its own, also if it was replaced.
        let its: HashSet<String> = base.iter().flat_map(|r| &r.entries).filter(|e| e.new && e.sure == Sure::Certain).map(|e| e.path.to_lowercase()).collect();
        let yours = |t: &Thing| {
            use crate::find::look::{cat, Cat};
            let l = t.path.to_lowercase();
            let top = roots.iter().chain(&programs[n].homes).filter(|r| l.strip_prefix(r.as_str()).is_some_and(|x| x.starts_with('\\'))).map(|r| r.len() + 1).max().unwrap_or(0);
            let born = || std::fs::metadata(photo::long(Path::new(&t.path))).is_ok_and(|m| { use std::os::windows::fs::MetadataExt; let c = m.creation_time(); c > late || c < start && (update || carried.contains(&l)) && !its.contains(&l) });
            t.what == What::File && match cat(l.get(top..).unwrap_or(&l), false) { Cat::Personal => update || born(), Cat::Other => born(), _ => false }
        };
        let mut entries: Vec<Entry> = things.iter().zip(&says).filter_map(|(t, s)| {
            if older.contains(&t.path.to_lowercase()) { return None; }
            let (sure, why) = match s { Says::Certain(m, why) if *m == n => (Sure::Certain, why.clone()), Says::Unsure(why) => (Sure::Probably, why.clone()), _ => return None };
            let (sure, why) = if sure == Sure::Certain && yours(t) { (Sure::Probably, "made later, and it could be yours".to_string()) } else { (sure, why) };
            let mark = if t.what == What::File { photo::mark_of(Path::new(&t.path))? } else { t.mark };
            Some(Entry { what: t.what, path: t.path.clone(), new: true, sure, why, mark })
        }).collect();
        if let Some(r) = base {
            let has: HashMap<(What, String), &Entry> = r.entries.iter().map(|e| ((e.what, e.path.to_lowercase()), e)).collect();
            entries.retain(|e| has.get(&(e.what, e.path.to_lowercase())).is_none_or(|o| !o.new || o.sure > e.sure || e.what == What::File && o.sure == e.sure && o.mark != e.mark && !same));
        }
        // A setup that went on can run for hours beside everything else: only what is certain counts from that.
        if again(p) { entries.retain(|e| e.sure == Sure::Certain); }
        let keys: Vec<String> = p.keys.iter().map(|k| show(k)).collect();
        // Without anything of its own there is nothing to remember. Its entry in Windows' list alone is nothing new.
        let entry = |e: &Entry| { let l = e.path.to_lowercase(); keys.iter().any(|k| l.starts_with(&k.to_lowercase())) };
        if (base.is_some() || there(p)) && !entries.iter().any(|e| e.sure == Sure::Certain && !entry(e)) { return None; }
        let unseen = base.is_none() && !there(p) && setups.is_empty() && entry_time(p).is_some_and(|t| t < told.awake);
        let adds = base.and_then(|r| r.file.file_name()).map_or_else(String::new, |f| f.to_string_lossy().into_owned());
        // With two setups open at once, its own began when it did, not when the other one did: by the setup's name, or else
        // the last that began before its entry was made.
        let own = its_setups(p, setups).iter().map(|s| s.since).min().or_else(|| { let e = entered(p)?; setups.iter().map(|s| s.since).filter(|&t| t <= e).max() });
        let start = own.filter(|&t| t >= from).unwrap_or(from);
        Some(Record { setup: setup_of(p, setups, came.len()), start: seconds(start), end: now(), lost: !whole as u32, keys, entries, name: p.name.clone(), auto: if unseen { Auto::Later } else { Auto::Seen }, adds, ..Record::default() })
    }).collect();
    (out, lost)
}
/// Which other packages have the same parts, as Windows' installer wrote it down before. Then a new file can be as much theirs.
fn others_parts(things: &[Thing]) -> Vec<Thing> {
    let here: HashSet<String> = things.iter().filter(|t| t.what == What::Value).map(|t| t.path.to_lowercase()).collect();
    let mut seen = HashSet::new();
    let mut out = vec![];
    for t in things.iter().filter(|t| t.what == What::Value) {
        let Some((key, _)) = t.path.split_once('|') else { continue };
        let low = key.to_lowercase();
        if !low.contains(r"\installer\userdata\") || !low.contains(r"\components\") || !seen.insert(low) { continue; }
        let Ok(k) = shimatsu_core::reg::Key::open(None, &w(key), shimatsu_core::reg::Rights { admin: false }, false) else { continue };
        for n in k.value_names().unwrap_or_default() { let p = format!("{key}|{}", show(&n)); if !here.contains(&p.to_lowercase()) { out.push(Thing::new(What::Value, &p, &t.text)); } }
    }
    out
}
fn own_home(p: &Program) -> Option<String> { p.home.as_ref().map(|h| show(h).trim_end_matches('\\').to_lowercase()) }
/// Where programs put their folders, in small letters.
fn places() -> Vec<String> {
    let mut v: Vec<String> = photo::places().iter().map(|p| p.0.to_string_lossy().trim_end_matches('\\').to_lowercase()).filter(|r| !r.ends_with(r"\system32") && !r.ends_with(r"\syswow64") && !r.ends_with(r"\windows")).collect();
    let more: Vec<String> = v.iter().filter_map(|r| if r.ends_with(r"\appdata\local") { Some(format!(r"{r}\programs")) } else if r.ends_with(r"\program files") || r.ends_with(r"\program files (x86)") { Some(format!(r"{r}\common files")) } else { None }).collect();
    v.extend(more);
    v
}
/// The setups called like it.
fn its_setups<'a>(p: &Program, setups: &'a [Process]) -> Vec<&'a Process> {
    let who = Who::light(p);
    setups.iter().filter(|s| { let f = who::norm(&Path::new(&s.file).file_stem().unwrap_or_default().to_string_lossy()); who.names.iter().any(|n| f.contains(n.as_str())) }).collect()
}
/// Which setup brought it. With several at once, only if a setup's own name says so.
fn setup_of(p: &Program, setups: &[Process], programs: usize) -> String {
    // The same one started twice is one.
    let one = |v: &[&Process]| v.first().filter(|f| v.iter().all(|s| s.file.eq_ignore_ascii_case(&f.file))).map(|f| f.file.clone());
    if programs == 1 { if let Some(f) = one(&setups.iter().collect::<Vec<_>>()) { return f; } }
    one(&its_setups(p, setups)).unwrap_or_default()
}

// ---- waiting ----

/// Sleeps until Windows' list of programs changes, or the time is up. Windows does the waking, nothing is asked over and over.
/// Every place has its own bell: with one for all, Windows stopped ringing after the first time (found in step 1).
pub struct Bell { places: Vec<Place>, /// Rung by Shimatsu itself, to say something to the one who waits.
    call: HANDLE }
/// Can be rung from another thread.
#[derive(Clone, Copy)]
pub struct Call(isize);
impl Call { pub fn ring(self) { unsafe { windows_sys::Win32::System::Threading::SetEvent(self.0 as HANDLE); } } }
struct Place { root: windows_sys::Win32::System::Registry::HKEY, path: &'static str, key: windows_sys::Win32::System::Registry::HKEY, there: bool, event: HANDLE }
impl Place {
    /// On a fresh Windows an account has no list yet. Then the key above says when one appears.
    fn open(&mut self) {
        use windows_sys::Win32::System::Registry::*;
        if self.there { return; }
        let open = |p: &str| { let mut h = null_mut(); (unsafe { RegOpenKeyExW(self.root, wz(p).as_ptr(), 0, KEY_NOTIFY, &mut h) } == 0).then_some(h) };
        if let Some(h) = open(self.path) {
            if !self.key.is_null() { unsafe { RegCloseKey(self.key); } }
            (self.key, self.there) = (h, true);
        } else if self.key.is_null() { self.key = open(self.path.rsplit_once('\\').unwrap().0).unwrap_or(null_mut()); }
    }
    /// False if Windows refused, or the key itself is gone.
    fn set(&self) -> bool {
        use windows_sys::Win32::System::Registry::*;
        let what = REG_NOTIFY_THREAD_AGNOSTIC | REG_NOTIFY_CHANGE_NAME | if self.there { REG_NOTIFY_CHANGE_LAST_SET } else { 0 };
        unsafe { RegNotifyChangeKeyValue(self.key, self.there as i32, what, self.event, 1) == 0 }
    }
}
impl Bell {
    pub fn new() -> Bell {
        use windows_sys::Win32::System::{Registry::*, Threading::CreateEventW};
        let call = unsafe { CreateEventW(null(), 0, 0, null()) };
        let mut b = Bell { call, places: classic::ROOTS.iter().map(|(r, _)| Place { root: if r.starts_with("HKLM") { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER }, path: &r[5..], key: null_mut(), there: false, event: unsafe { CreateEventW(null(), 0, 0, null()) } }).collect() };
        for i in 0..b.places.len() { b.again(i); }
        b
    }
    fn again(&mut self, i: usize) {
        use windows_sys::Win32::System::Registry::*;
        let p = &mut self.places[i];
        p.open();
        // The whole list was taken away: back to waiting for a new one.
        if !p.set() && p.there { unsafe { RegCloseKey(p.key); } (p.key, p.there) = (null_mut(), false); p.open(); p.set(); }
    }
    pub fn call(&self) -> Call { Call(self.call as isize) }
    /// True if Windows' list changed. A call only ends the waiting.
    pub fn wait(&mut self, ms: u32) -> bool {
        let e: Vec<HANDLE> = self.places.iter().map(|p| p.event).chain([self.call]).collect();
        let r = unsafe { windows_sys::Win32::System::Threading::WaitForMultipleObjects(e.len() as u32, e.as_ptr(), 0, ms) };
        if r == WAIT_FAILED { std::thread::sleep(std::time::Duration::from_secs(1)); }
        let i = r.wrapping_sub(WAIT_OBJECT_0) as usize;
        if i >= self.places.len() { return false; }
        let was = self.places[i].there;
        self.again(i);
        // The key above changes for many reasons. It only counts if the list appeared.
        was || self.places[i].there
    }
}

#[cfg(test)]
#[path = "always_tests.rs"]
mod always_tests;
#[cfg(test)]
#[path = "homes_tests.rs"]
mod homes_tests;
#[cfg(test)]
#[path = "merge_tests.rs"]
mod merge_tests;
