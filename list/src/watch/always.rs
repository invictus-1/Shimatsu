// SPDX-License-Identifier: GPL-3.0-only

//! Automatic watching, step 1: a trial. A list of what is on the PC is kept as fingerprints. When Windows' list of
//! programs changes, a second look finds what is new, and the times say what came with the program.
//! Only reads, apart from its own list in Shimatsu's folder. Needs no administrator.
use super::{judge, now, photo::{self, What}, program_keys, Changes, Entry, Record, Seen, Sure};
use crate::{classic, Program};
use shimatsu_core::{names::*, reg::{Key, Rights}, World};
use std::{collections::{HashMap, HashSet}, io::{Read, Write}, path::{Path, PathBuf}, ptr::{null, null_mut}, sync::{Condvar, Mutex}};
use windows_sys::Win32::{Foundation::*, Storage::FileSystem::*};

const READ: Rights = Rights { admin: false };
/// Windows counts time in ten-millionths of a second.
pub const SECOND: u64 = 10_000_000;
pub fn windows_now() -> u64 { (now() + 11_644_473_600) * SECOND }

/// Something that wasn't there before, with when it was made and when it last changed. The registry only knows the second.
#[derive(Clone, Debug)]
pub struct New { pub what: What, pub path: String, pub made: u64, pub changed: u64, pub mark: u64 }

/// What was there at some time: fingerprints of the names, sorted, and Windows' list of programs.
#[derive(Default)]
pub struct Base { pub time: u64, pub programs: Vec<(String, String)>, pub prints: Vec<u64> }

/// The fingerprint of a name: FNV-1a, with the kind in front.
fn print_of(what: What, low: &str) -> u64 { low.bytes().fold((0xcbf29ce484222325 ^ what.letter() as u64).wrapping_mul(0x100000001b3), |h, c| (h ^ c as u64).wrapping_mul(0x100000001b3)) }

pub fn folder() -> PathBuf { PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join(r"Shimatsu\Always") }
const HEAD: &[u8; 8] = b"SHIMALW1";
impl Base {
    pub fn load() -> Option<Base> {
        let mut b = vec![];
        std::fs::File::open(folder().join("base.bin")).ok()?.read_to_end(&mut b).ok()?;
        let u = |i: usize| b.get(i..i + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap()));
        if b.get(..8)? != HEAD || u(b.len().checked_sub(8)?)? != photo::fnv(&b[..b.len() - 8]) { return None; }
        let text = u(16)? as usize;
        let programs = String::from_utf8(b.get(24..24 + text)?.to_vec()).ok()?.lines().filter_map(|l| l.split_once('\t').map(|(a, b)| (a.into(), b.into()))).collect();
        Some(Base { time: u(8)?, programs, prints: b[24 + text..b.len() - 8].chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect() })
    }
    /// Written beside the old one and swapped in, so a power cut leaves one of the two.
    pub fn save(&self) -> std::io::Result<u64> {
        std::fs::create_dir_all(folder())?;
        let text: String = self.programs.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect();
        let mut b = Vec::with_capacity(self.prints.len() * 8 + text.len() + 64);
        b.extend(HEAD);
        b.extend(self.time.to_le_bytes());
        b.extend((text.len() as u64).to_le_bytes());
        b.extend(text.as_bytes());
        for p in &self.prints { b.extend(p.to_le_bytes()); }
        let sum = photo::fnv(&b);
        b.extend(sum.to_le_bytes());
        let (new, old) = (folder().join("base.new"), folder().join("base.bin"));
        let mut f = std::fs::File::create(&new)?;
        f.write_all(&b)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(new, old)?;
        Ok(b.len() as u64)
    }
    fn has(&self, p: u64) -> bool { self.prints.binary_search(&p).is_ok() }
}

/// What one look found: every fingerprint, and what is new compared with the list before.
#[derive(Default)]
pub struct Look { pub prints: Vec<u64>, pub new: Vec<New> }

enum Job { Dir(PathBuf, usize), Key(String, u64) }

/// Looking steps aside for everything else, also at the disk. Set for each thread: for a whole process Windows would
/// also keep its memory so small that it has to fetch it back all the time.
pub static CALM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn calm() { use windows_sys::Win32::System::Threading::*; if CALM.load(std::sync::atomic::Ordering::Relaxed) { unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN); } } }

/// Only the registry, without the files.
pub fn registry_only(sid: &str, base: Option<&Base>, hands: usize) -> Look { walk(photo::keys(sid).into_iter().map(|k| Job::Key(k, 0)).collect(), base, hands) }
/// Looks at the same places as a photo, but keeps only fingerprints, and names only of what is new.
pub fn look(sid: &str, base: Option<&Base>, hands: usize) -> Look {
    let mut first: Vec<Job> = photo::places().into_iter().map(|(p, d)| Job::Dir(p, d)).collect();
    first.extend(photo::keys(sid).into_iter().map(|k| Job::Key(k, 0)));
    let mut l = walk(first, base, hands);
    let put = |what: What, s: String, mark: u64, l: &mut Look| {
        let p = print_of(what, &s.to_lowercase());
        l.prints.push(p);
        if base.is_some_and(|b| !b.has(p)) { l.new.push(New { what, path: s, made: 0, changed: u64::MAX, mark }); }
    };
    for (p, runs) in crate::find::scan::tasks() { put(What::Task, p, photo::fnv(runs.as_bytes()), &mut l); }
    // A new folder where nobody looks deeper: all it holds is new too.
    let places = photo::places();
    let deeper: Vec<Job> = l.new.iter().filter(|n| n.what == What::Dir && !photo::looks_into(&places, &n.path)).map(|n| Job::Dir(PathBuf::from(&n.path), usize::MAX)).collect();
    if !deeper.is_empty() { l.new.extend(walk(deeper, base, hands).new); }
    l.prints.sort_unstable();
    l.prints.dedup();
    l.prints.shrink_to_fit();
    l
}

fn walk(first: Vec<Job>, base: Option<&Base>, hands: usize) -> Look {
    let todo = Mutex::new((first, 0usize));
    let more = Condvar::new();
    std::thread::scope(|s| {
        let hands: Vec<_> = (0..hands.max(1)).map(|_| s.spawn(|| {
            calm();
            let (mut out, mut next, mut room) = (Look::default(), vec![], vec![0u64; 8192]);
            loop {
                let mut g = todo.lock().unwrap();
                let job = loop {
                    if let Some(j) = g.0.pop() { g.1 += 1; break j; }
                    if g.1 == 0 { more.notify_all(); return out; }
                    g = more.wait(g).unwrap();
                };
                drop(g);
                match job { Job::Dir(d, n) => dir(&d, n, base, &mut room, &mut next, &mut out), Job::Key(k, t) => key(&k, t, base, &mut next, &mut out) }
                let mut g = todo.lock().unwrap();
                g.0.append(&mut next);
                g.1 -= 1;
                more.notify_all();
            }
        })).collect();
        let mut all = Look::default();
        for h in hands { let l = h.join().unwrap(); all.prints.extend(l.prints); all.new.extend(l.new); }
        all
    })
}

/// One folder. Windows hands over names and times together, also the time of the last change of any kind,
/// which setups can't set back as they do with the others.
fn dir(d: &Path, depth: usize, base: Option<&Base>, room: &mut [u64], next: &mut Vec<Job>, out: &mut Look) {
    use std::os::windows::ffi::OsStrExt;
    let name: Vec<u16> = photo::long(d).as_os_str().encode_wide().chain([0]).collect();
    let h = unsafe { CreateFileW(name.as_ptr(), FILE_LIST_DIRECTORY, 7, null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, null_mut()) };
    if h == INVALID_HANDLE_VALUE { return; }
    let top = d.to_string_lossy().trim_end_matches('\\').to_string();
    while unsafe { GetFileInformationByHandleEx(h, FileFullDirectoryInfo, room.as_mut_ptr() as _, (room.len() * 8) as u32) } != 0 {
        let mut at = room.as_ptr() as *const u8;
        loop {
            let i = unsafe { &*(at as *const FILE_FULL_DIR_INFO) };
            let n = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(i.FileName.as_ptr(), i.FileNameLength as usize / 2) });
            if n != "." && n != ".." {
                let s = format!("{top}\\{n}");
                let folder = i.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
                let what = if folder { What::Dir } else { What::File };
                let p = print_of(what, &s.to_lowercase());
                out.prints.push(p);
                // Never through a link: what it points to belongs somewhere else.
                if folder && depth > 0 && i.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0 { next.push(Job::Dir(PathBuf::from(&s), depth - 1)); }
                if base.is_some_and(|b| !b.has(p)) { out.new.push(New { what, path: s, made: i.CreationTime as u64, changed: i.ChangeTime as u64, mark: if folder { 0 } else { i.EndOfFile as u64 ^ (i.LastWriteTime as u64).rotate_left(20) } }); }
            }
            if i.NextEntryOffset == 0 { break; }
            at = unsafe { at.add(i.NextEntryOffset as usize) };
        }
    }
    unsafe { CloseHandle(h); }
}

/// One registry key: the names in it, and when it last changed.
fn key(path: &str, written: u64, base: Option<&Base>, next: &mut Vec<Job>, out: &mut Look) {
    let Ok(k) = Key::open(None, &w(path), READ, false) else { return };
    let p = print_of(What::Key, &path.to_lowercase());
    out.prints.push(p);
    if base.is_some_and(|b| !b.has(p)) { out.new.push(New { what: What::Key, path: path.into(), made: 0, changed: written, mark: 0 }); }
    let mut fresh: HashSet<Name> = HashSet::new();
    for n in k.value_names().unwrap_or_default() {
        let p = print_of(What::Value, &format!("{path}|{}", show(&n)).to_lowercase());
        out.prints.push(p);
        if base.is_some_and(|b| !b.has(p)) { fresh.insert(n); }
    }
    if !fresh.is_empty() { for v in k.values().unwrap_or_default().into_iter().filter(|v| fresh.contains(&v.name)) { out.new.push(New { what: What::Value, path: format!("{path}|{}", show(&v.name)), made: 0, changed: written, mark: photo::value_mark(v.kind, &v.data) }); } }
    for (c, t) in k.children_at().unwrap_or_default() { next.push(Job::Key(format!("{path}\\{}", show(&c)), t)); }
}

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

/// The lists for the programs that are new or have a new version. `start`: when the setup started, if it was seen.
pub fn records(base: &Base, l: &Look, list: &[Program], start: Option<u64>, setup: &str) -> Vec<(Record, String)> {
    let old: HashMap<&str, &str> = base.programs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let came: Vec<&Program> = list.iter().filter(|p| p.keys.iter().any(|k| old.get(show(k).as_str()) != Some(&p.version.as_str()))).collect();
    let made: HashMap<String, u64> = l.new.iter().filter(|n| n.what == What::Dir).map(|n| (n.path.to_lowercase(), n.made)).collect();
    let mine = folder().parent().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
    came.iter().map(|p| {
        let home = p.home.as_ref().map(|h| show(h).trim_end_matches('\\').to_lowercase()).filter(|h| made.contains_key(h));
        // A minute earlier than the folder, if the setup wasn't seen. With neither, everything since the last look.
        let from = start.or(home.as_ref().map(|h| made[h].saturating_sub(60 * SECOND))).unwrap_or(base.time);
        let in_time = |n: &&New| n.changed >= from && !(n.made >= base.time && n.made < from) && !n.path.to_lowercase().starts_with(&mine);
        let fresh: Changes = l.new.iter().filter(in_time).map(|n| ((n.what, n.path.to_lowercase()), (n.path.clone(), true, n.mark))).collect();
        let who = if setup.is_empty() { "its setup".to_string() } else { Path::new(setup).file_name().map_or("its setup".into(), |f| f.to_string_lossy().to_lowercase()) };
        // The program says itself where it lives. A folder that's new is its own, and the rest follows as when watching.
        let mut seen = Seen::default();
        if let Some(h) = &home { seen.by.insert(h.clone(), (true, who.clone())); }
        for k in &p.keys { seen.by.insert(show(k).to_lowercase(), (true, who.clone())); }
        seen.msi = matches!(p.from, crate::From::Msi(_));
        let (mut entries, busy) = judge(&fresh, Some(&seen));
        // Entries of other programs that came at the same time.
        let others: Vec<String> = came.iter().filter(|o| o.keys != p.keys).flat_map(|o| o.keys.iter().map(|k| show(k).to_lowercase()).chain(o.home.iter().map(|h| show(h).to_lowercase()))).collect();
        entries.retain(|e: &Entry| { let l = e.path.to_lowercase(); e.sure == Sure::Certain || !others.iter().any(|o| l == *o || l.starts_with(&format!("{o}\\")) || l.starts_with(&format!("{o}|"))) });
        let keys = program_keys(&entries, true).into_iter().filter(|k| p.keys.iter().any(|q| show(q).eq_ignore_ascii_case(k))).collect();
        (Record { setup: setup.into(), start: (from / SECOND).saturating_sub(11_644_473_600), end: now(), traced: false, lost: 0, keys, busy, programs: vec![], entries, file: PathBuf::new() }, p.name.clone())
    }).collect()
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
