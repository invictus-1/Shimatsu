// SPDX-License-Identifier: GPL-3.0-only

//! Automatic watching. Windows wakes it when its list of programs changes. Then its journal says which files are new,
//! the registry is compared with the last look, and the rules say what came with the program.
//! Only reads, apart from its own lists in Shimatsu's folder. Needs no administrator.
use super::{books::{Books, New}, journal::Log, now, photo::{self, What}, program_keys, rules::{self, Came, Says, Thing}, Entry, Record, Sure};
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

#[derive(Clone, Debug)]
pub struct Process { pub id: usize, pub parent: usize, pub name: String, pub since: u64, pub file: String }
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
            out.push(Process { id: q(80), parent: q(88), name, since: q(32) as u64, file: String::new() });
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
        if h.is_null() { return String::new(); }
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n);
        CloseHandle(h);
        if ok == 0 { String::new() } else { String::from_utf16_lossy(&b[..n as usize]) }
    }
}
/// What looks like a setup among what runs, started after the last look: the first of its chain, which the person started.
pub fn setups(after: u64) -> Vec<Process> {
    let all = processes();
    let by: HashMap<usize, &Process> = all.iter().map(|p| (p.id, p)).collect();
    const NOT: [&str; 15] = ["trustedinstaller.exe", "tiworker.exe", "installagent.exe", "explorer.exe", "services.exe", "svchost.exe", "powershell.exe", "pwsh.exe", "cmd.exe", "wininit.exe", "system", "sihost.exe", "conhost.exe", "consent.exe", "seikatsu.exe"];
    let mut out: Vec<Process> = vec![];
    for p in all.iter().filter(|p| p.since > after && p.id > 4) {
        let name = p.name.to_lowercase();
        if NOT.contains(&name.as_str()) { continue; }
        let file = file_of(p.id);
        let low = file.to_lowercase();
        let like = name == "msiexec.exe" || ["setup", "install", ".tmp"].iter().any(|w| name.contains(w)) || low.contains(r"\appdata\local\temp\") || low.contains(r"\downloads\");
        if !like { continue; }
        // Up to the one the person started. A number can be given out again, so a parent has to be older.
        let mut top = Process { file, ..p.clone() };
        while let Some(q) = by.get(&top.parent).filter(|q| q.since <= top.since && q.since > after && !NOT.contains(&q.name.to_lowercase().as_str())) { top = Process { file: file_of(q.id), ..(*q).clone() }; }
        if !out.iter().any(|o| o.id == top.id) { out.push(top); }
    }
    out
}

/// The lists for the programs that are new or have a new version. `setups`: those that were seen running.
/// Also says how many new files couldn't be found by their number: gone again, or only administrators may ask.
pub fn records(before: &Books, new: &[New], log: &Log, list: &[Program], setups: &[Process]) -> (Vec<(Record, String)>, usize) {
    let old: HashMap<&str, &str> = before.programs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let came: Vec<&Program> = list.iter().filter(|p| p.keys.iter().any(|k| old.get(show(k).as_str()) != Some(&p.version.as_str()))).collect();
    if came.is_empty() { return (vec![], 0); }
    // Without a setup that was seen: from a minute before its entry was made, as the registry tells it, or before its
    // folder was. Many setups make the entry last, and are gone right after.
    let entry = || new.iter().filter(|n| n.what == What::Key && came.iter().any(|p| p.keys.iter().any(|k| show(k).eq_ignore_ascii_case(&n.path)))).map(|n| n.when).min();
    let home = || came.iter().filter_map(|p| p.home.as_ref()).filter_map(|h| { use std::os::windows::fs::MetadataExt; std::fs::metadata(show(h)).ok().map(|m| m.creation_time()) }).filter(|t| *t >= before.time).min();
    let from = setups.iter().map(|s| s.since).min().or_else(|| entry().into_iter().chain(home()).min().map(|t| t.saturating_sub(60 * SECOND))).unwrap_or(before.time);
    let (made, lost) = log.made(from);
    let mine = folder().parent().map(|p| p.to_string_lossy().to_lowercase() + "\\").unwrap_or_default();
    let mut paths: HashSet<(bool, String)> = HashSet::new();
    let mut things: Vec<Thing> = vec![];
    let mut put = |dir: bool, path: String, things: &mut Vec<Thing>| {
        let low = path.to_lowercase();
        if !low.starts_with(&mine) && paths.insert((dir, low)) { things.push(Thing::new(if dir { What::Dir } else { What::File }, &path, "")); }
    };
    for m in made { put(m.folder, m.path, &mut things); }
    for n in new.iter().filter(|n| n.when >= from) { things.push(Thing { what: n.what, path: n.path.clone(), text: n.text.clone(), mark: n.mark }); }
    for (p, runs) in crate::find::scan::tasks() { if !before.tasks.contains(&p) { things.push(Thing { what: What::Task, mark: photo::fnv(runs.as_bytes()), path: p, text: runs }); } }

    let roots = places();
    let dirs: HashSet<String> = things.iter().filter(|t| t.what == What::Dir).map(|t| t.path.to_lowercase()).collect();
    // On a drive without a journal the folder itself says when it was made.
    let fresh = |h: &str| !roots.iter().any(|r| r == h || r.starts_with(&format!("{h}\\")))
        && (dirs.contains(h) || !log.whole(h.chars().next().unwrap_or('?').to_ascii_uppercase(), from) && std::fs::metadata(h).is_ok_and(|m| { use std::os::windows::fs::MetadataExt; m.is_dir() && m.creation_time() >= from }));
    let programs: Vec<Came> = came.iter().map(|p| {
        let keys: Vec<String> = p.keys.iter().map(|k| show(k).to_lowercase()).collect();
        let who = Who::light(p);
        let mut homes: Vec<String> = p.home.iter().map(|h| show(h).trim_end_matches('\\').to_lowercase()).collect();
        // A package says where it put its files.
        if matches!(p.from, crate::From::Msi(_)) {
            for c in keys.iter().filter_map(|k| k.rsplit('\\').next()).filter(|c| c.len() == 38) {
                homes.extend(rules::part_folders(&things, &rules::packed(c), &fresh));
            }
        }
        homes.retain(|h| !h.is_empty() && fresh(h) && !h.contains(r"\start menu\") && !crate::watch::windows_books(h));
        homes.sort();
        homes.dedup();
        Came::new(who, keys, homes)
    }).collect();
    // The journal may have forgotten some of what's in its folder. The folder is new, so all in it is.
    for h in programs.iter().flat_map(|p| &p.homes) {
        let top = things.iter().find(|t| t.what == What::Dir && t.path.eq_ignore_ascii_case(h)).map(|t| t.path.clone())
            .or_else(|| std::fs::canonicalize(h).ok().map(|p| p.to_string_lossy().trim_start_matches(r"\\?\").to_string())).unwrap_or(h.clone());
        put(true, top.clone(), &mut things);
        let mut todo = vec![PathBuf::from(top)];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(photo::long(&d)).into_iter().flatten().flatten() {
                let Ok(t) = e.file_type() else { continue };
                let p = d.join(e.file_name());
                put(t.is_dir(), p.to_string_lossy().into_owned(), &mut things);
                if t.is_dir() && !t.is_symlink() { todo.push(p); }
            }
        }
    }
    {
        let _com = crate::store::Com::new();
        for t in things.iter_mut().filter(|t| t.what == What::File && t.path.to_lowercase().ends_with(".lnk")) { t.text = crate::used::leads(&t.path).map(|l| shimatsu_core::here::expand(&l)).unwrap_or_default(); }
    }
    let says = rules::share(&things, &programs, &roots);
    let whole = log.whole('C', from);
    let out = came.iter().enumerate().map(|(n, p)| {
        let entries: Vec<Entry> = things.iter().zip(&says).filter_map(|(t, s)| {
            let (sure, why) = match s { Says::Certain(m, why) if *m == n => (Sure::Certain, why.clone()), Says::Unsure(why) => (Sure::Probably, why.clone()), _ => return None };
            let mark = if t.what == What::File { photo::mark_of(Path::new(&t.path))? } else { t.mark };
            Some(Entry { what: t.what, path: t.path.clone(), new: true, sure, why, mark })
        }).collect();
        let keys = program_keys(&entries, true).into_iter().filter(|k| p.keys.iter().any(|q| show(q).eq_ignore_ascii_case(k))).collect();
        (Record { setup: setup_of(p, setups, came.len()), start: (from / SECOND).saturating_sub(11_644_473_600), end: now(), traced: false, lost: !whole as u32, keys, busy: vec![], programs: vec![], entries, file: PathBuf::new() }, p.name.clone())
    }).collect();
    (out, lost)
}
/// Where programs put their folders, in small letters.
fn places() -> Vec<String> {
    let mut v: Vec<String> = photo::places().iter().map(|p| p.0.to_string_lossy().trim_end_matches('\\').to_lowercase()).filter(|r| !r.ends_with(r"\system32") && !r.ends_with(r"\syswow64") && !r.ends_with(r"\windows")).collect();
    let more: Vec<String> = v.iter().filter_map(|r| if r.ends_with(r"\appdata\local") { Some(format!(r"{r}\programs")) } else if r.ends_with(r"\program files") || r.ends_with(r"\program files (x86)") { Some(format!(r"{r}\common files")) } else { None }).collect();
    v.extend(more);
    v
}
/// Which setup brought it. With several at once, only if a setup's own name says so.
fn setup_of(p: &Program, setups: &[Process], programs: usize) -> String {
    if let ([s], 1) = (setups, programs) { return s.file.clone(); }
    let who = Who::light(p);
    let fit: Vec<&Process> = setups.iter().filter(|s| { let f = who::norm(&Path::new(&s.file).file_stem().unwrap_or_default().to_string_lossy()); who.names.iter().any(|n| f.contains(n.as_str())) }).collect();
    if let [s] = fit[..] { s.file.clone() } else { String::new() }
}

// ---- waiting ----

/// Sleeps until Windows' list of programs changes, or the time is up. Windows does the waking, nothing is asked over and over.
/// Every place has its own bell: with one for all, Windows stopped ringing after the first time (found in step 1).
pub struct Bell(Vec<Place>);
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
        let mut b = Bell(classic::ROOTS.iter().map(|(r, _)| Place { root: if r.starts_with("HKLM") { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER }, path: &r[5..], key: null_mut(), there: false, event: unsafe { CreateEventW(null(), 0, 0, null()) } }).collect());
        for i in 0..b.0.len() { b.again(i); }
        b
    }
    fn again(&mut self, i: usize) {
        use windows_sys::Win32::System::Registry::*;
        let p = &mut self.0[i];
        p.open();
        // The whole list was taken away: back to waiting for a new one.
        if !p.set() && p.there { unsafe { RegCloseKey(p.key); } (p.key, p.there) = (null_mut(), false); p.open(); p.set(); }
    }
    pub fn wait(&mut self, ms: u32) -> bool {
        let e: Vec<HANDLE> = self.0.iter().map(|p| p.event).collect();
        let r = unsafe { windows_sys::Win32::System::Threading::WaitForMultipleObjects(e.len() as u32, e.as_ptr(), 0, ms) };
        let i = r.wrapping_sub(WAIT_OBJECT_0) as usize;
        if i >= e.len() { return false; }
        let was = self.0[i].there;
        self.again(i);
        // The key above changes for many reasons. It only counts if the list appeared.
        was || self.0[i].there
    }
}
