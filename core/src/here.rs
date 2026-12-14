// SPDX-License-Identifier: GPL-3.0-only

//! This PC: where Windows and its people keep things, and which programs live where. Only reads.
use crate::{names::*, reg::{self, Key, Rights}, No, Res, World};
use std::ptr::null_mut;
use windows_sys::{core::GUID, Win32::{Storage::FileSystem::GetDriveTypeW, System::{Com::CoTaskMemFree, Environment::*, SystemInformation::GetSystemWindowsDirectoryW}, UI::Shell::*}};

/// One of the places Windows knows by number.
pub fn folder(id: &GUID) -> Option<Name> {
    unsafe {
        let mut p = null_mut();
        // 0x4000: the name is enough, the folder doesn't have to be there.
        let ok = SHGetKnownFolderPath(id, 0x4000, null_mut(), &mut p) >= 0 && !p.is_null();
        let n = if ok { (0..).take_while(|&i| *p.add(i) != 0).count() } else { 0 };
        let v = if ok { Some(std::slice::from_raw_parts(p, n).to_vec()) } else { None };
        CoTaskMemFree(p as _);
        v.filter(|v| split(v).is_ok())
    }
}

impl World {
    pub fn here() -> Res<World> {
        let mut t = World::folders()?;
        t.installed = installed(&t.sid, &t.windows);
        crate::guard::add(&mut t);
        Ok(t)
    }
    /// Only where things are, without which programs live there and which of them protect this PC. Enough for reading the
    /// list of programs, and never for deciding what may go. With many programs the rest takes 20 MB and more.
    pub fn folders() -> Res<World> {
        let (win, me) = (folder(&FOLDERID_Windows).ok_or(No::Gone)?, folder(&FOLDERID_Profile).ok_or(No::Gone)?);
        let (users, user) = parent(&me)?;
        let mut t = World::usual(&show(&win[..2]), &show(user), &reg::my_sid());
        // Where Windows says they are counts as well, in case someone moved them.
        t.windows = up(&win);
        t.closed.push(up(&win));
        t.users = up(users);
        if t.me != up(&me) { t.account(&me); }
        for id in [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_ProgramFilesCommon, FOLDERID_ProgramFilesCommonX86, FOLDERID_ProgramData, FOLDERID_LocalAppData, FOLDERID_LocalAppDataLow, FOLDERID_RoamingAppData, FOLDERID_Public, FOLDERID_Programs, FOLDERID_CommonPrograms, FOLDERID_Startup, FOLDERID_CommonStartup, FOLDERID_UserProgramFiles] { t.places.extend(folder(&id).map(|p| up(&p))); }
        for id in [FOLDERID_Documents, FOLDERID_Desktop, FOLDERID_Downloads, FOLDERID_Pictures, FOLDERID_Music, FOLDERID_Videos, FOLDERID_SavedGames, FOLDERID_SkyDrive, FOLDERID_Favorites, FOLDERID_PublicDocuments, FOLDERID_PublicDesktop, FOLDERID_PublicDownloads, FOLDERID_PublicPictures, FOLDERID_PublicMusic, FOLDERID_PublicVideos] { t.personal.extend(folder(&id).map(|p| up(&p))); }
        for id in [FOLDERID_Desktop, FOLDERID_PublicDesktop] { t.desktops.extend(folder(&id).map(|p| up(&p))); }
        // Ourselves. Not in a trial, where the program lies between the things it tests.
        // A portable copy may lie on the desktop or in Downloads: then only its own file is meant, not everything beside it.
        if !cfg!(feature = "cut") {
            if let Ok(e) = std::env::current_exe() {
                let exe = up(&w(&e.to_string_lossy()));
                if let Ok((dir, _)) = parent(&exe) {
                    let own = split(dir).is_ok_and(|p| p.len() > 1) && !t.places.iter().chain(&t.personal).chain(&t.desktops).chain([&t.me, &t.users]).any(|q| within(q, dir) || up(dir) == *q) && !t.personal.iter().any(|q| within(dir, q));
                    t.closed.push(if own { dir.to_vec() } else { exe.clone() });
                }
            }
        }
        for v in [&mut t.places, &mut t.closed, &mut t.personal, &mut t.desktops] { v.sort(); v.dedup(); }
        Ok(t)
    }
}

/// Windows' folder, asked from Windows and not from a variable.
pub fn windows() -> String {
    let mut b = [0u16; 300];
    let n = unsafe { GetSystemWindowsDirectoryW(b.as_mut_ptr(), 300) } as usize;
    if n == 0 || n >= 300 { r"C:\Windows".into() } else { show(&b[..n]) }
}

/// Forgets the variables whoever started us gave us, and takes Windows' own. With administrator rights nothing may
/// come from the account: its variables could send us, or an uninstaller we start, to other folders and other programs.
pub fn clean_env() {
    unsafe {
        let win = windows();
        let mut block = null_mut();
        let mut new: Vec<(String, String)> = vec![];
        if CreateEnvironmentBlock(&mut block, null_mut(), 0) != 0 {
            let mut p = block as *const u16;
            while *p != 0 {
                let n = (0..).take_while(|&i| *p.add(i) != 0).count();
                let s = show(std::slice::from_raw_parts(p, n));
                if let Some((k, v)) = s.get(1..).and_then(|r| r.find('=')).map(|i| (&s[..i + 1], &s[i + 2..])) { if !k.starts_with('=') { new.push((k.into(), v.into())); } }
                p = p.add(n + 1);
            }
            DestroyEnvironmentBlock(block);
        }
        let mut put = |k: &str, v: String| { new.retain(|x| !x.0.eq_ignore_ascii_case(k)); if !v.is_empty() { new.push((k.into(), v)); } };
        let f = |id: &GUID| folder(id).map_or(String::new(), |p| show(&p));
        let me = f(&FOLDERID_Profile);
        put("SystemRoot", win.clone()); put("windir", win.clone()); put("SystemDrive", win[..2].into());
        put("ProgramData", f(&FOLDERID_ProgramData)); put("ALLUSERSPROFILE", f(&FOLDERID_ProgramData));
        put("USERPROFILE", me.clone()); put("APPDATA", f(&FOLDERID_RoamingAppData)); put("LOCALAPPDATA", f(&FOLDERID_LocalAppData));
        put("USERNAME", me.rsplit('\\').next().unwrap_or("").into());
        if me.len() > 2 { put("HOMEDRIVE", me[..2].into()); put("HOMEPATH", me[2..].into()); }
        put("TEMP", format!("{win}\\Temp")); put("TMP", format!("{win}\\Temp"));
        for (k, _) in std::env::vars_os() { if !k.is_empty() && !k.to_string_lossy().starts_with('=') { std::env::remove_var(k); } }
        for (k, v) in new { std::env::set_var(k, v); }
        let _ = std::env::set_current_dir(&win);
    }
}

/// A folder by its one real name: no short names, no links. Only on drives inside this PC, so nothing sleeps or waits.
fn real(p: &Name) -> Option<Name> {
    if unsafe { GetDriveTypeW(wz(&format!("{}\\", show(&p[..2]))).as_ptr()) } != 3 { return None; }
    let c = std::fs::canonicalize(format!(r"\\?\{}", show(p))).ok()?;
    let c = up(&w(c.to_str()?.strip_prefix(r"\\?\")?));
    (c != *p && split(&c).is_ok_and(|s| s.len() > 1)).then_some(c)
}

/// Where Windows' installer put each product's files, by the product's code the way it writes it itself.
fn msi_homes() -> std::sync::Arc<std::collections::HashMap<String, Vec<Name>>> {
    type Kept = (u64, std::sync::Arc<std::collections::HashMap<String, Vec<Name>>>);
    static KEPT: std::sync::Mutex<Option<Kept>> = std::sync::Mutex::new(None);
    let r = Rights { admin: false };
    let Ok(users) = Key::open(None, &w(r"\REGISTRY\MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData"), r, false) else { return Default::default() };
    let lists: Vec<Key> = users.children().unwrap_or_default().iter().filter_map(|s| Key::open(Some(&users), &join(s, &w("Components")), r, false).ok()).collect();
    // Changes whenever a product comes or goes, so it's only read again then.
    let stamp = lists.iter().fold(lists.len() as u64, |h, k| h.wrapping_mul(0x100000001b3) ^ k.written().unwrap_or(0));
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((s, m)) = &*kept { if *s == stamp { return m.clone(); } }
    let mut m: std::collections::HashMap<String, Vec<Name>> = Default::default();
    for list in &lists {
        for c in list.children().unwrap_or_default() {
            for v in Key::open(Some(list), &c, r, false).and_then(|k| k.values()).unwrap_or_default() {
                let p: Name = reg::u16s(&v.data).into_iter().take_while(|&c| c != 0).map(|c| if c == b'?' as u16 { b':' as u16 } else { c }).collect();
                // A folder ends with a backslash. A registry entry starts with a number and isn't meant here.
                let Some(d) = p.strip_suffix(&[b'\\' as u16]).map(|d| d.to_vec()).or_else(|| parent(&p).ok().map(|x| x.0.to_vec())) else { continue };
                if split(&d).is_ok_and(|s| s.len() > 1) { let d = up(&d); let l = m.entry(show(&up(&v.name))).or_default(); if !l.contains(&d) { l.push(d); } }
            }
        }
    }
    let m = std::sync::Arc::new(m);
    *kept = Some((stamp, m.clone()));
    m
}
/// `{12345678-1234-…}` the way Windows' installer turns it around for its own books.
pub fn packed(code: &str) -> Option<String> {
    let h: Vec<char> = code.strip_prefix('{')?.strip_suffix('}')?.chars().filter(|c| *c != '-').collect();
    if h.len() != 32 || !h.iter().all(|c| c.is_ascii_hexdigit()) { return None; }
    let mut p = String::new();
    for (a, n) in [(0, 8), (8, 4), (12, 4)] { p.extend(h[a..a + n].iter().rev()); }
    for i in (16..32).step_by(2) { p.push(h[i + 1]); p.push(h[i]); }
    Some(p.to_uppercase())
}

/// Every installed program with the folder it lives in, as far as it told Windows.
pub fn installed(sid: &str, windows: &[u16]) -> Vec<(Name, Name)> {
    let mut out = vec![];
    let r = Rights { admin: false };
    for root in [r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall", r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"] {
        let Some(list) = reg::native(root, sid).and_then(|p| Key::open(None, &p, r, false).ok()) else { continue };
        let top = reg::native(root, sid).unwrap_or_default();
        for id in list.children().unwrap_or_default() {
            let full = up(&join(&top, &id));
            let Ok(values) = Key::open(Some(&list), &id, r, false).and_then(|k| k.values()) else { continue };
            for v in values.iter().filter(|v| matches!(v.kind, 1 | 2)) {
                let file = match show(&up(&v.name)).as_str() { "INSTALLLOCATION" => false, "DISPLAYICON" | "UNINSTALLSTRING" => true, _ => continue };
                let text = expand(show(&reg::u16s(&v.data)).trim_end_matches('\0'));
                if let Some(p) = home_of(&text, file) { if !within(&p, windows) { out.extend(real(&p).map(|r| (full.clone(), r))); out.push((full.clone(), p)); } }
            }
            // Many packages don't say where they are, but Windows' installer knows.
            if !out.iter().any(|o| o.0 == full) { if let Some(homes) = packed(&show(&id)).and_then(|c| msi_homes().get(&c).cloned()) { out.extend(homes.into_iter().filter(|h| !within(h, windows)).map(|h| (full.clone(), h))); } }
        }
    }
    // Apps from the Store keep everything in a folder with their own name.
    if let Some((list, local)) = reg::native(r"HKCU\SOFTWARE\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Families", sid).and_then(|p| Key::open(None, &p, r, false).ok()).zip(folder(&FOLDERID_LocalAppData)) {
        for f in list.children().unwrap_or_default() { out.push((up(&f), up(&join(&join(&local, &w("Packages")), &f)))); }
    }
    out.sort();
    out.dedup();
    out
}
/// The folder in something like `"C:\Program Files\App\remove.exe" /now` or `C:\App\app.ico,0`.
pub fn home_of(text: &str, file: bool) -> Option<Name> {
    let t = text.trim();
    let t = if let Some(q) = t.strip_prefix('"') { q.split('"').next()? } else if file {
        let low = t.to_ascii_lowercase();
        [".exe", ".ico", ".dll"].iter().filter_map(|e| low.find(e).map(|i| &t[..i + 4])).min_by_key(|s| s.len())?
    } else { t };
    let p = w(&t.replace('/', "\\"));
    let p = p.strip_suffix(&[b'\\' as u16]).unwrap_or(&p);
    split(p).ok()?;
    Some(up(if file { parent(p).ok()?.0 } else { p }))
}
/// `%ProgramFiles%` and the like, filled in.
pub fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut parts = s.split('%');
    out.push_str(parts.next().unwrap_or(""));
    while let Some(name) = parts.next() {
        match (std::env::var(name), parts.next()) { (Ok(v), Some(rest)) => { out.push_str(&v); out.push_str(rest); } (_, rest) => { out.push('%'); out.push_str(name); if let Some(r) = rest { out.push('%'); out.push_str(r); } } }
    }
    out
}

