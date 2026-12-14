// SPDX-License-Identifier: GPL-3.0-only

//! A photo of the places programs install to: what is there, and a mark that changes when it does. Only reads.
//! Proven in step 1: about 5 seconds for a million registry entries.
use shimatsu_core::{names::*, reg::{Key, Rights}};
use std::{collections::HashMap, os::windows::fs::MetadataExt, path::{Path, PathBuf}, sync::{Condvar, Mutex}};

const READ: Rights = Rights { admin: false };

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum What { Dir, File, Key, Value, Task }
impl What {
    pub fn letter(self) -> char { match self { What::Dir => 'D', What::File => 'F', What::Key => 'K', What::Value => 'V', What::Task => 'T' } }
    pub fn from_letter(c: &str) -> Option<What> { Some(match c { "D" => What::Dir, "F" => What::File, "K" => What::Key, "V" => What::Value, "T" => What::Task, _ => return None }) }
}
/// In small letters -> as written, and its mark.
pub type Photo = HashMap<(What, String), (String, u64)>;

/// Where files are looked for: the folder, and how deep (0 = only what lies directly in it).
pub fn places() -> Vec<(PathBuf, usize)> {
    #[cfg(test)] if let Some(p) = super::stage::places() { return p; }
    let env = |n: &str| std::env::var_os(n).map(PathBuf::from);
    let all = usize::MAX;
    let mut v = vec![];
    for (n, d) in [("ProgramFiles", all), ("ProgramFiles(x86)", all), ("ProgramData", all), ("APPDATA", all), ("LOCALAPPDATA", all)] { v.extend(env(n).map(|p| (p, d))); }
    if let Some(u) = env("USERPROFILE") {
        v.push((u.join(r"AppData\LocalLow"), all));
        v.push((u.clone(), 0));
        for d in ["Documents", "Desktop", "Saved Games"] { v.push((u.join(d), 4)); }
    }
    if let Some(p) = env("PUBLIC") { v.push((p, 4)); }
    if let Some(w) = env("SystemRoot") {
        v.push((w.join("System32"), 0));
        v.push((w.join("SysWOW64"), 0));
        v.push((w.join(r"System32\drivers"), 0));
        v.push((w.join("Fonts"), 0));
        v.push((w.clone(), 0));
    }
    // Programs also go to a folder right on a drive, or one deeper: D:\Games\Something.
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    let there = unsafe { GetLogicalDrives() };
    for i in 0..26u16 {
        let root = [b'A' as u16 + i, b':' as u16, b'\\' as u16, 0];
        if there & 1 << i != 0 && unsafe { GetDriveTypeW(root.as_ptr()) } == 3 { v.push((PathBuf::from(String::from_utf16_lossy(&root[..3])), 1)); }
    }
    v
}
/// Does the photo look into this folder? If not, what a new one holds must be asked for separately.
pub fn looks_into(places: &[(PathBuf, usize)], dir: &str) -> bool {
    let low = |p: &str| p.trim_end_matches('\\').to_lowercase();
    let d = low(dir);
    places.iter().any(|(root, depth)| {
        let r = low(&root.to_string_lossy());
        match d.strip_prefix(&r) { Some("") => true, Some(rest) => rest.starts_with('\\') && rest.matches('\\').count() <= *depth, None => false }
    })
}

/// The registry's parts that programs write to, by Windows' own names. A person's classes live apart from the rest.
pub fn keys(sid: &str) -> Vec<String> {
    let set = control_set();
    vec![r"\REGISTRY\MACHINE\SOFTWARE".into(), format!(r"\REGISTRY\MACHINE\SYSTEM\{set}\Services"), format!(r"\REGISTRY\USER\{sid}\Software"), format!(r"\REGISTRY\USER\{sid}_Classes")]
}
/// The set of services Windows runs with: `ControlSet001` mostly. `CurrentControlSet` is only a link to it.
pub fn control_set() -> String {
    let n = Key::open(None, &w(r"\REGISTRY\MACHINE\SYSTEM\Select"), READ, false).ok()
        .and_then(|k| k.values().ok())
        .and_then(|v| v.into_iter().find(|v| show(&v.name).eq_ignore_ascii_case("Current") && v.kind == 4 && v.data.len() == 4))
        .map_or(1, |v| u32::from_le_bytes(v.data[..4].try_into().unwrap()));
    format!("ControlSet{n:03}")
}

/// Work shared by a few threads, where each piece can bring more work.
fn spread<T: Send>(first: Vec<T>, work: impl Fn(T, &mut Vec<T>, &mut Photo) + Sync) -> Photo {
    let todo = Mutex::new((first, 0usize));
    let more = Condvar::new();
    let n = std::thread::available_parallelism().map_or(4, |n| n.get()).min(12);
    std::thread::scope(|s| {
        let hands: Vec<_> = (0..n).map(|_| s.spawn(|| {
            let (mut found, mut next) = (Photo::new(), vec![]);
            loop {
                let mut g = todo.lock().unwrap();
                let job = loop {
                    if let Some(j) = g.0.pop() { g.1 += 1; break j; }
                    if g.1 == 0 { more.notify_all(); return found; }
                    g = more.wait(g).unwrap();
                };
                drop(g);
                work(job, &mut next, &mut found);
                let mut g = todo.lock().unwrap();
                g.0.append(&mut next);
                g.1 -= 1;
                more.notify_all();
            }
        })).collect();
        let mut all = Photo::new();
        for h in hands { all.extend(h.join().unwrap()); }
        all
    })
}

/// The mark of a file: changes when its size or its time of writing does.
pub fn file_mark(m: &std::fs::Metadata) -> u64 { m.file_size() ^ m.last_write_time().rotate_left(20) }
pub fn mark_of(p: &Path) -> Option<u64> { std::fs::symlink_metadata(long(p)).ok().map(|m| if m.is_dir() { 0 } else { file_mark(&m) }) }

pub fn files(places: Vec<(PathBuf, usize)>) -> Photo {
    spread(places, |(dir, depth), next, out| {
        let Ok(list) = std::fs::read_dir(long(&dir)) else { return };
        for e in list.flatten() {
            let Ok(m) = e.metadata() else { continue };
            let p = dir.join(e.file_name());
            let s = p.to_string_lossy().trim_start_matches(r"\\?\").to_string();
            // Never through a link: what it points to belongs somewhere else.
            let link = m.file_attributes() & 0x400 != 0;
            if m.is_dir() || (link && m.file_attributes() & 0x10 != 0) {
                out.insert((What::Dir, s.to_lowercase()), (s, 0));
                if !link && depth > 0 { next.push((p, depth - 1)); }
            } else {
                out.insert((What::File, s.to_lowercase()), (s, file_mark(&m)));
            }
        }
    })
}
/// Paths longer than 260 letters need this in front.
pub fn long(p: &Path) -> PathBuf { let s = p.as_os_str(); if s.len() > 200 && !s.to_string_lossy().starts_with(r"\\") { let mut o = std::ffi::OsString::from(r"\\?\"); o.push(s); o.into() } else { p.into() } }

pub fn fnv(b: &[u8]) -> u64 { b.iter().fold(0xcbf29ce484222325, |h, &c| (h ^ c as u64).wrapping_mul(0x100000001b3)) }
pub fn value_mark(kind: u32, data: &[u8]) -> u64 { fnv(data) ^ kind as u64 }

pub fn registry(roots: Vec<String>) -> Photo {
    spread(roots, |path: String, next, out| {
        // Links are opened themselves and not followed, so nothing shows up twice.
        let Ok(k) = Key::open(None, &w(&path), READ, false) else { return };
        for v in k.values().unwrap_or_default() {
            let s = format!("{path}|{}", show(&v.name));
            out.insert((What::Value, s.to_lowercase()), (s, value_mark(v.kind, &v.data)));
        }
        for c in k.children().unwrap_or_default() { next.push(format!("{path}\\{}", show(&c))); }
        out.insert((What::Key, path.to_lowercase()), (path, 0));
    })
}

/// Scheduled tasks, with what they start.
pub fn tasks() -> Photo {
    crate::find::scan::tasks().into_iter().map(|(p, runs)| ((What::Task, p.to_lowercase()), (p, fnv(runs.as_bytes())))).collect()
}

/// Everything at once.
pub fn take(sid: &str) -> Photo {
    let (mut a, b, c) = std::thread::scope(|s| {
        let t = s.spawn(tasks);
        let r = s.spawn(|| registry(keys(sid)));
        (files(places()), r.join().unwrap_or_default(), t.join().unwrap_or_default())
    });
    a.extend(b);
    a.extend(c);
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn knows_where_it_looks() {
        let p: Vec<(PathBuf, usize)> = [(r"C:\Program Files", usize::MAX), (r"C:\Users\Mika", 0), (r"C:\Users\Mika\Documents", 4), (r"D:\", 1)].map(|(p, d)| (PathBuf::from(p), d)).into();
        for s in [r"c:\program files\a\b\c", r"C:\Users\Mika", r"C:\Users\Mika\Documents\a\b\c\d", r"d:\games", r"D:\"] { assert!(looks_into(&p, s), "{s}"); }
        for s in [r"C:\Users\Mika\Mini Projects", r"C:\Users\Mika\Documents\a\b\c\d\e", r"D:\Games\Lantern", r"C:\Program Files (x86)", r"C:\Users\Mikado"] { assert!(!looks_into(&p, s), "{s}"); }
    }
}
