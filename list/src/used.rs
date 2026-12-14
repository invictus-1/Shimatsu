// SPDX-License-Identifier: GPL-3.0-only

//! When a program was last started. Windows notes that for the Start menu, for what is started from the desktop,
//! the taskbar or a folder. What something else starts isn't noted, so nothing here means "not known", never "never".
use crate::{disk::{self, Where}, From, Program};
use shimatsu_core::{here::{expand, folder}, names::*, reg::{self, Key, Rights}, World};
use windows::{core::{Interface, HSTRING, PCWSTR}, Win32::{Storage::FileSystem::WIN32_FIND_DATAW, System::Com::*, UI::Shell::{IShellLinkW, ShellLink}}};
use windows_sys::core::GUID;

const NOTES: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist";

/// What was started, and when last.
pub fn notes(sid: &str) -> Vec<(String, u64)> {
    let r = Rights { admin: false };
    let mut out = vec![];
    let Some(top) = reg::native(NOTES, sid).and_then(|p| Key::open(None, &p, r, false).ok()) else { return out };
    for k in top.children().unwrap_or_default() {
        let Ok(values) = Key::open(Some(&top), &join(&k, &w("Count")), r, false).and_then(|k| k.values()) else { continue };
        for v in values.iter().filter(|v| v.data.len() >= 68) {
            let at = u64::from_le_bytes(v.data[60..68].try_into().unwrap());
            if at != 0 { out.push((place(&turn(&show(&v.name))), at)); }
        }
    }
    out
}
/// Windows writes these names with every letter moved by 13.
pub fn turn(s: &str) -> String { s.chars().map(|c| match c { 'a'..='m' | 'A'..='M' => (c as u8 + 13) as char, 'n'..='z' | 'N'..='Z' => (c as u8 - 13) as char, c => c }).collect() }
/// `{6D809377-...}\App\app.exe` with the folder's number filled in.
pub fn place(s: &str) -> String {
    let Some(g) = s.get(..38).and_then(crate::command::guid) else { return s.into() };
    let n = u128::from_str_radix(&g.replace(['{', '}', '-'], ""), 16).unwrap_or(0);
    folder(&GUID::from_u128(n)).map_or(s.into(), |f| show(&f) + &s[38..])
}
/// Where a shortcut leads. Only what's written in it: nothing is searched for, no network is asked.
pub fn leads(link: &str) -> Option<String> {
    #[cfg(test)] if let Some(t) = crate::watch::stage::leads(link) { return t; }
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(PCWSTR(HSTRING::from(link).as_ptr()), STGM_READ).ok()?;
        let (mut b, mut f) = ([0u16; 1024], WIN32_FIND_DATAW::default());
        l.GetPath(&mut b, &mut f, 4).ok()?; // 4: as it was written
        let n = b.iter().position(|&c| c == 0)?;
        (n > 0).then(|| expand(&show(&b[..n])))
    }
}
/// `unins000.exe`, `Uninstall.exe`, `setup.exe`: names of files that only install or remove.
fn remover(file: &[u16]) -> bool {
    let name = show(file.rsplit(|&c| c == b'\\' as u16).next().unwrap_or(&[])).to_lowercase();
    ["unins", "uninst", "setup", "remove", "install"].iter().any(|w| name.contains(w))
}
pub fn fill(all: &mut [Program], t: &World) {
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let homes: Vec<Option<Name>> = all.iter().map(|p| p.home.as_ref().map(|h| up(h))).collect();
    for (what, at) in notes(&t.sid) {
        if let Some((family, _)) = what.split_once('!').filter(|(f, _)| !f.contains('\\')) {
            for p in all.iter_mut() { if matches!(&p.from, From::Store(_, f) if f.eq_ignore_ascii_case(family)) { p.used = p.used.max(Some(at)); } }
            continue;
        }
        let file = if what.to_lowercase().ends_with(".lnk") { if disk::file(&what) == Where::There { leads(&what) } else { None } } else { Some(what) };
        let Some(file) = file.map(|f| up(&w(&f))) else { continue };
        // The innermost folder wins. Starting its uninstaller isn't using it, but some programs remove themselves.
        let Some(near) = homes.iter().flatten().filter(|h| file.len() > h.len() && within(&file, h)).max_by_key(|h| h.len()) else { continue };
        for (p, _) in all.iter_mut().zip(&homes).filter(|(_, h)| h.as_ref() == Some(near)) {
            if !(remover(&file) && up(&w(&p.remove)).windows(file.len()).any(|x| x == file)) { p.used = p.used.max(Some(at)); }
        }
    }
    if com.is_ok() { unsafe { CoUninitialize(); } }
}
