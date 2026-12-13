// SPDX-License-Identifier: GPL-3.0-only

//! Who has a file open. Windows' Restart Manager knows: the same thing Windows asks before an update.
//! Closing goes the same polite way: the program is asked, and one with unsaved work may ask the person or say no.
//! Nothing is ever forced, and services and Windows' own programs are never asked.
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::RestartManager::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Holder {
    pub name: String,
    pub pid: u32,
    /// A program with a window or a console, which can be asked to close. Not a service, not part of Windows.
    pub closable: bool,
}

/// The files to ask about: the file itself, or what's in a folder (up to a few thousand, links not followed).
fn files(path: &str) -> Vec<Vec<u16>> {
    let wide = |p: &std::path::Path| p.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect::<Vec<u16>>();
    let root = std::path::Path::new(path);
    let mut out = vec![];
    if !root.is_dir() { return vec![wide(root)]; }
    let mut todo = vec![root.to_path_buf()];
    while let Some(d) = todo.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_symlink() { continue; }
            if t.is_dir() { todo.push(e.path()); } else { out.push(wide(&e.path())); }
            if out.len() >= 5000 { return out; }
        }
    }
    out
}

struct Session(u32);
impl Drop for Session { fn drop(&mut self) { unsafe { RmEndSession(self.0); } } }
fn session(path: &str) -> Option<Session> {
    let list = files(path);
    if list.is_empty() { return None; }
    let mut h = 0;
    let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
    if unsafe { RmStartSession(&mut h, 0, key.as_mut_ptr()) } != 0 { return None; }
    let s = Session(h);
    let ptrs: Vec<*const u16> = list.iter().map(|f| f.as_ptr()).collect();
    if unsafe { RmRegisterResources(s.0, ptrs.len() as u32, ptrs.as_ptr(), 0, null(), 0, null()) } != 0 { return None; }
    Some(s)
}
fn list(s: &Session) -> Vec<Holder> {
    let (mut need, mut n, mut why) = (0u32, 0u32, 0u32);
    let mut buf: Vec<RM_PROCESS_INFO> = vec![];
    for _ in 0..4 {
        n = buf.len() as u32;
        let r = unsafe { RmGetList(s.0, &mut need, &mut n, if buf.is_empty() { null_mut() } else { buf.as_mut_ptr() }, &mut why) };
        if r == 0 { break; }
        if r != 234 { return vec![]; } // More data: grow and ask again.
        buf = vec![unsafe { std::mem::zeroed() }; need as usize + 4];
    }
    buf.truncate(n as usize);
    let me = std::process::id();
    buf.iter().filter(|p| p.Process.dwProcessId != me).map(|p| {
        let len = p.strAppName.iter().position(|&c| c == 0).unwrap_or(p.strAppName.len());
        let name = String::from_utf16_lossy(&p.strAppName[..len]);
        Holder { name, pid: p.Process.dwProcessId, closable: [RmMainWindow, RmOtherWindow, RmConsole].contains(&p.ApplicationType) }
    }).collect()
}

/// Which programs have something in here open.
pub fn holders(path: &str) -> Vec<Holder> { session(path).map(|s| list(&s)).unwrap_or_default() }

/// Asks the programs that have something in here open to close. Only if every one of them may be asked:
/// a service or a part of Windows among them, and none is. True if none has it open afterwards.
pub fn close(path: &str) -> bool {
    let Some(s) = session(path) else { return false };
    let who = list(&s);
    if who.is_empty() { return true; }
    if who.iter().any(|h| !h.closable) { return false; }
    // 0: asked, never forced.
    unsafe { RmShutdown(s.0, 0, None); }
    drop(s);
    // A program takes a moment to end. Asked again, afresh, for up to five seconds.
    for _ in 0..25 { if holders(path).is_empty() { return true; } std::thread::sleep(std::time::Duration::from_millis(200)); }
    false
}

/// "Notepad++ has it open." with every name once.
pub fn say(who: &[Holder]) -> String {
    let mut names: Vec<&str> = vec![];
    for h in who { if !names.contains(&h.name.as_str()) { names.push(&h.name); } }
    match names.as_slice() {
        [] => "A program is using it.".into(),
        [one] => format!("{one} has it open."),
        [a @ .., last] => format!("{} and {last} have it open.", a.join(", ")),
    }
}
