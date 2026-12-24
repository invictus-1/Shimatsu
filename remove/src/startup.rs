// SPDX-License-Identifier: GPL-3.0-only

//! What starts by itself: the Run keys, the Startup folders and Store apps as Task Manager lists them, and the
//! scheduled tasks programs made. Turning one off writes the same mark Task Manager writes, or asks Windows to
//! pause the task. Nothing is ever deleted, so it can be turned on again. From Saihai, which has had this longer.
use shimatsu_core::{here::expand, names, sched, No, Res, World};
use std::{path::Path, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    Storage::{FileSystem::*, Packaging::Appx::*},
    System::Registry::*,
    UI::Shell::*,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place { Run, RunAll, Run32, Folder, FolderAll, Store, Task }
use Place::*;

#[derive(Clone, Debug)]
pub struct Entry {
    pub place: Place,
    /// The value, file or task Windows knows it by; for a Store app, its key.
    pub name: String,
    pub title: String,
    pub maker: String,
    /// The program it starts.
    pub path: String,
    /// When it starts, in plain words.
    pub when: String,
    pub on: bool,
    /// Set by an administrator's policy, so not ours to change.
    pub locked: bool,
    /// The program it would start isn't there any more.
    pub gone: bool,
}
impl Entry {
    pub fn same(&self, o: &Entry) -> bool { self.place == o.place && self.name == o.name }
    /// Whether it starts for everyone who uses this PC, so only an administrator may change it.
    pub fn shared(&self) -> bool { matches!(self.place, RunAll | Run32 | FolderAll) }
    /// Where Windows keeps it, to look at or to copy.
    pub fn source(&self) -> String {
        match self.place {
            Run => format!("HKCU\\{RUN}, {}", self.name),
            RunAll => format!("HKLM\\{RUN}, {}", self.name),
            Run32 => format!("HKLM\\{RUN32}, {}", self.name),
            Folder | FolderAll => format!("{}\\{}", folder(self.place).unwrap_or_default(), self.name),
            Store => "The app itself, from the Microsoft Store or an app package".into(),
            Task => format!("Scheduled task, {}", self.name),
        }
    }
    /// Is this what the search for leftovers found, too?
    pub fn is(&self, t: &shimatsu_list::find::Thing) -> bool {
        use shimatsu_list::find::Thing;
        let low = |n: &[u16]| names::show(n).to_lowercase();
        let name = self.name.to_lowercase();
        match (t, self.place) {
            (Thing::Value(k, n), Run | RunAll | Run32) => {
                let k = low(k);
                low(n) == name && k.ends_with(r"\currentversion\run") && k.starts_with(r"\registry\machine\") == (self.place != Run) && k.contains(r"\wow6432node\") == (self.place == Run32)
            }
            (Thing::Path(p), Folder | FolderAll) => folder(self.place).is_some_and(|d| format!("{d}\\{}", self.name).to_lowercase() == low(p)),
            (Thing::Task(p), Task) => p.to_lowercase() == name,
            _ => false,
        }
    }
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn split(p: &str) -> (&str, &str) { p.rfind('\\').map_or(("", p), |i| (&p[..i], &p[i + 1..])) }
fn now() -> i64 { let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() / 100); s as i64 + 116_444_736_000_000_000 }

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN32: &str = "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run";
const APPROVED: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved";
const APPS: &str = "Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\SystemAppData";

/// Where Windows keeps the on or off mark for a place.
fn mark(p: Place) -> (HKEY, String) {
    let k = |s| format!("{APPROVED}\\{s}");
    match p {
        Run => (HKEY_CURRENT_USER, k("Run")),
        RunAll => (HKEY_LOCAL_MACHINE, k("Run")),
        Run32 => (HKEY_LOCAL_MACHINE, k("Run32")),
        Folder => (HKEY_CURRENT_USER, k("StartupFolder")),
        FolderAll => (HKEY_LOCAL_MACHINE, k("StartupFolder")),
        Store => (HKEY_CURRENT_USER, APPS.into()),
        // Windows keeps that itself.
        Task => (HKEY_CURRENT_USER, String::new()),
    }
}
fn utf(u: &[u16]) -> String { String::from_utf16_lossy(&u[..u.iter().position(|c| *c == 0).unwrap_or(u.len())]) }

// ---- the registry ----

struct Reg(HKEY);
impl Drop for Reg { fn drop(&mut self) { unsafe { RegCloseKey(self.0); } } }
impl Reg {
    fn open(root: HKEY, path: &str) -> Option<Reg> { let mut k = null_mut(); (unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, KEY_READ, &mut k) } == 0).then(|| Reg(k)) }
    /// Each value's name, type and bytes.
    fn values(&self) -> Vec<(String, u32, Vec<u8>)> {
        let mut out = vec![];
        for i in 0.. {
            let (mut nm, mut n, mut ty, mut b, mut l) = (vec![0u16; 16384], 16384, 0, vec![0u8; 65536], 65536);
            match unsafe { RegEnumValueW(self.0, i, nm.as_mut_ptr(), &mut n, null(), &mut ty, b.as_mut_ptr(), &mut l) } {
                0 => { b.truncate(l as usize); out.push((utf(&nm[..n as usize]), ty, b)); }
                ERROR_MORE_DATA => {}
                _ => break,
            }
        }
        out
    }
    fn keys(&self) -> Vec<String> {
        (0..).map_while(|i| { let (mut b, mut n) = ([0u16; 256], 256); (unsafe { RegEnumKeyExW(self.0, i, b.as_mut_ptr(), &mut n, null(), null_mut(), null_mut(), null_mut()) } == 0).then(|| utf(&b)) }).collect()
    }
    fn number(&self, name: &str) -> Option<u32> {
        let (mut v, mut n) = (0u32, 4);
        (unsafe { RegGetValueW(self.0, null(), wide(name).as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut v as *mut _ as *mut _, &mut n) } == 0).then_some(v)
    }
}
fn words(b: &[u8]) -> Vec<u16> { b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect() }

// ---- what a command starts ----

fn find(name: &str) -> Option<String> {
    let mut b = vec![0u16; 1024];
    let n = unsafe { SearchPathW(null(), wide(name).as_ptr(), windows_sys::w!(".exe"), 1024, b.as_mut_ptr(), null_mut()) };
    (n > 0 && n < 1024).then(|| utf(&b)).filter(|p| Path::new(p).is_file())
}
/// The program a command line starts. Without quotes, spaces may belong to the path or end it, so Windows tries each in turn.
fn program(cmd: &str) -> (String, bool) {
    let cmd = cmd.trim();
    if let Some(q) = cmd.strip_prefix('"') { let p = q.split('"').next().unwrap_or(q); return find(p).map_or((p.into(), true), |f| (f, false)); }
    for (i, _) in cmd.match_indices(' ').chain([(cmd.len(), "")]) { if let Some(f) = find(&cmd[..i]) { return (f, false); } }
    let end = cmd.to_lowercase().find(".exe").map_or(cmd.find(' ').unwrap_or(cmd.len()), |i| i + 4);
    (cmd.get(..end).unwrap_or(cmd).into(), true)
}
/// Some shortcuts only hold their target as the shell's own list of items.
fn shell_path(items: &[u8]) -> Option<String> {
    let mut i = 0;
    loop { match items.get(i..i + 2).map(|c| u16::from_le_bytes([c[0], c[1]]) as usize)? { 0 => break, 1 => return None, n => i += n } }
    let mut held = vec![0u64; items.len() / 8 + 2]; // lined up in memory, and ending in zeros
    let mut b = [0u16; 260];
    unsafe {
        std::ptr::copy_nonoverlapping(items.as_ptr(), held.as_mut_ptr() as *mut u8, items.len());
        (SHGetPathFromIDListW(held.as_ptr() as *const _, b.as_mut_ptr()) != 0).then(|| utf(&b))
    }
}
/// The target and arguments of a shortcut, read from the file itself.
pub fn shortcut(b: &[u8]) -> Option<(String, String)> {
    let u16s = |i: usize| b.get(i..i + 2).map(|c| u16::from_le_bytes([c[0], c[1]]) as usize);
    let u32s = |i: usize| b.get(i..i + 4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as usize);
    if u32s(0)? != 0x4c { return None; }
    let flags = u32s(0x14)?;
    let (mut i, mut target, mut args) = (0x4c, String::new(), String::new());
    let items = if flags & 1 != 0 { let n = u16s(i)?; i += 2 + n; b.get(i - n..i)? } else { &[] };
    if flags & 2 != 0 {
        let (size, head) = (u32s(i)?, u32s(i + 4)?);
        if u32s(i + 8)? & 1 != 0 {
            if head >= 0x24 { target = utf(&words(b.get(i + u32s(i + 0x1c)?..i + size)?)); }
            // The older form is in the PC's own code page, which is only certain for plain letters.
            else { let s: Vec<u8> = b.get(i + u32s(i + 0x10)?..i + size)?.iter().copied().take_while(|c| *c != 0).collect(); if s.is_ascii() { target = String::from_utf8(s).ok()?; } }
        }
        i += size;
    }
    for bit in [4, 8, 16, 32, 64] {
        if flags & bit == 0 { continue; }
        let n = u16s(i)? * if flags & 0x80 != 0 { 2 } else { 1 };
        if bit == 32 { let s = b.get(i + 2..i + 2 + n)?; args = if flags & 0x80 != 0 { String::from_utf16_lossy(&words(s)) } else { String::from_utf8_lossy(s).into() }; }
        i += 2 + n;
    }
    // Extra blocks: one holds the target with %variables% in it.
    while let Some(n) = u32s(i).filter(|n| *n >= 8) {
        if target.is_empty() && u32s(i + 4)? == 0xA000_0001 { target = utf(&words(b.get(i + 268..i + 788)?)); }
        i += n;
    }
    if target.is_empty() { target = shell_path(items).unwrap_or_default(); }
    (!target.is_empty()).then(|| (expand(&target), args))
}

fn folder(p: Place) -> Option<String> {
    let mut b = [0u16; 260];
    (unsafe { SHGetFolderPathW(null_mut(), if p == Folder { CSIDL_STARTUP } else { CSIDL_COMMON_STARTUP } as i32, null_mut(), 0, b.as_mut_ptr()) } >= 0).then(|| utf(&b))
}

// ---- what a file says about itself ----

/// What it's called and who made it, as its maker wrote into it.
pub fn file_info(path: &str) -> (String, String) {
    unsafe {
        let p = wide(path);
        let n = GetFileVersionInfoSizeW(p.as_ptr(), null_mut());
        let mut b = vec![0u64; n as usize / 8 + 1];
        if n == 0 || GetFileVersionInfoW(p.as_ptr(), 0, n, b.as_mut_ptr() as *mut _) == 0 { return Default::default(); }
        let q = |s: &str| -> Option<(*const u16, u32)> {
            let (mut v, mut l) = (null_mut(), 0);
            (VerQueryValueW(b.as_ptr() as *const _, wide(s).as_ptr(), &mut v, &mut l) != 0 && l > 0).then_some((v as *const u16, l))
        };
        let lang = q("\\VarFileInfo\\Translation").filter(|t| t.1 >= 4).map_or(0x0409_04b0, |t| (t.0.read_unaligned() as u32) << 16 | t.0.add(1).read_unaligned() as u32);
        let get = |k: &str| q(&format!("\\StringFileInfo\\{lang:08x}\\{k}")).map_or(String::new(), |(v, l)| utf(std::slice::from_raw_parts(v, (l as usize).min((b.as_ptr() as usize + b.len() * 8).saturating_sub(v as usize) / 2))).trim().to_string());
        (get("FileDescription"), get("CompanyName"))
    }
}

// ---- Store apps ----

fn attr(tag: &str, name: &str) -> Option<String> {
    let i = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    Some(tag[i..].split('"').next()?.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&apos;", "'").replace("&amp;", "&"))
}
fn tag_at(x: &str, i: usize) -> Option<&str> { let s = x[..i].rfind('<')?; Some(&x[s..s + x[s..].find('>')?]) }
/// Names in a manifest may point into the app's own translations.
fn say(s: &str, full: &str, id: &str) -> String {
    let Some(r) = s.strip_prefix("ms-resource:") else { return s.into() };
    let tries = if r.starts_with("//") { vec![format!("ms-resource:{r}")] } else if r.starts_with('/') { vec![format!("ms-resource://{id}{r}")] } else { vec![format!("ms-resource://{id}/resources/{r}"), format!("ms-resource://{id}/{r}")] };
    tries.iter().find_map(|t| {
        let mut b = [0u16; 512];
        (unsafe { SHLoadIndirectString(wide(&format!("@{{{full}?{t}}}")).as_ptr(), b.as_mut_ptr(), 512, null_mut()) } >= 0).then(|| utf(&b)).filter(|s| !s.is_empty())
    }).unwrap_or_default()
}
/// The full name and folder of an installed app.
fn package(family: &str) -> Option<(String, String)> {
    unsafe {
        let (f, mut n, mut l) = (wide(family), 0, 0);
        GetPackagesByPackageFamily(f.as_ptr(), &mut n, null_mut(), &mut l, null_mut());
        if n == 0 { return None; }
        let (mut names, mut b) = (vec![null_mut(); n as usize], vec![0u16; l as usize]);
        if GetPackagesByPackageFamily(f.as_ptr(), &mut n, names.as_mut_ptr(), &mut l, b.as_mut_ptr()) != 0 || n == 0 { return None; }
        let (mut p, mut l) = ([0u16; 1024], 1024);
        (GetPackagePathByFullName(b.as_ptr(), &mut l, p.as_mut_ptr()) == 0).then(|| (utf(&b), utf(&p)))
    }
}
fn store() -> Vec<Entry> {
    let mut out = vec![];
    let Some(root) = Reg::open(HKEY_CURRENT_USER, APPS) else { return out };
    for family in root.keys() {
        let Some(app) = Reg::open(root.0, &family) else { continue };
        let tasks: Vec<(String, u32)> = app.keys().into_iter().filter_map(|t| Some((t.clone(), Reg::open(app.0, &t)?.number("State")?))).collect();
        if tasks.is_empty() { continue; }
        let Some((full, dir)) = package(&family) else { continue };
        let Ok(x) = std::fs::read_to_string(format!("{dir}\\AppxManifest.xml")) else { continue };
        for (task, state) in tasks {
            if let Some(e) = store_entry(&x, &task, &full, &dir) { out.push(Entry { name: format!("{family}\\{task}"), on: matches!(state, 2 | 4), locked: matches!(state, 3 | 4), ..e }); }
        }
    }
    out
}
fn store_entry(x: &str, task: &str, full: &str, dir: &str) -> Option<Entry> {
    let i = x.find(&format!(" TaskId=\"{task}\""))?;
    let id = full.split('_').next().unwrap_or(full);
    let before = &x[..x[..i].rfind('<')?];
    let exe = before.rfind("Extension ").and_then(|i| tag_at(x, i)).and_then(|t| attr(t, "Executable"))
        .or_else(|| before.rfind("<Application ").and_then(|i| tag_at(x, i + 1)).and_then(|t| attr(t, "Executable"))).unwrap_or_default();
    let inner = |t: &str| Some(say(x.split(&format!("<{t}>")).nth(1)?.split('<').next()?, full, id)).filter(|s| !s.is_empty());
    let title = attr(tag_at(x, i)?, "DisplayName").map(|s| say(&s, full, id)).filter(|s| !s.is_empty()).or_else(|| inner("DisplayName")).unwrap_or_else(|| id.into());
    let path = if exe.is_empty() { String::new() } else { format!("{dir}\\{}", exe.replace('/', "\\")) };
    let maker = inner("PublisherDisplayName").unwrap_or_else(|| file_info(&path).1);
    Some(Entry { place: Store, name: String::new(), title, maker, when: SIGN_IN.into(), on: false, locked: false, gone: false, path })
}

// ---- the list ----

/// Programs that only run something else: their own name says nothing about what starts.
const HOSTS: &[&str] = &["rundll32", "cmd", "powershell", "pwsh", "wscript", "cscript", "mshta", "conhost", "update", "java", "javaw", "python", "pythonw"];

fn host(path: &str) -> bool { HOSTS.contains(&split(path).1.to_lowercase().trim_end_matches(".exe")) }

const SIGN_IN: &str = "Starts when you sign in";

/// Everything that can start at sign-in, and the tasks programs made.
pub fn list() -> Vec<Entry> {
    let mut out = vec![];
    let add = |out: &mut Vec<Entry>, place, name: String, label: &str, path: String, gone: bool| {
        let (desc, maker) = file_info(&path);
        let title = if desc.is_empty() || host(&path) { label.to_string() } else { desc };
        let maker = if host(&path) { String::new() } else { maker };
        out.push(Entry { place, name, title, maker, path, when: SIGN_IN.into(), on: true, locked: false, gone });
    };
    for (place, root, path) in [(Run, HKEY_CURRENT_USER, RUN), (RunAll, HKEY_LOCAL_MACHINE, RUN), (Run32, HKEY_LOCAL_MACHINE, RUN32)] {
        for (name, ty, b) in Reg::open(root, path).map_or(vec![], |k| k.values()) {
            if name.is_empty() || !matches!(ty, REG_SZ | REG_EXPAND_SZ) { continue; }
            let cmd = expand(&utf(&words(&b)));
            if cmd.trim().is_empty() { continue; }
            let (path, gone) = program(&cmd);
            add(&mut out, place, name.clone(), &name, path, gone);
        }
    }
    for place in [Folder, FolderAll] {
        let Some(dir) = folder(place).filter(|d| !d.is_empty()) else { continue };
        for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let (name, full) = (f.file_name().to_string_lossy().to_string(), f.path().to_string_lossy().to_string());
            if name.eq_ignore_ascii_case("desktop.ini") || !f.path().is_file() { continue; }
            let label = f.path().file_stem().map_or(name.clone(), |s| s.to_string_lossy().into());
            let link = name.to_lowercase().ends_with(".lnk");
            let (path, _) = if link { std::fs::read(f.path()).ok().and_then(|b| shortcut(&b)).unwrap_or_default() } else { (full, String::new()) };
            let gone = !path.is_empty() && !Path::new(&path).exists();
            add(&mut out, place, name, &label, path, gone);
        }
    }
    for e in &mut out {
        let (root, key) = mark(e.place);
        if let Some(b) = Reg::open(root, &key).and_then(|k| raw(&k, &e.name)) { e.on = read_mark(&b).0; }
    }
    out.extend(store());
    for t in sched::running_tasks() {
        let (path, gone) = program(&t.runs);
        // What starts it through one of Windows' own programs is called by the task's name.
        let (desc, maker) = file_info(&path);
        let label = split(&t.path).1.to_string();
        // Some end their task's name with a long number in braces.
        let label = match label.find('{') { Some(i) if i > 0 && label.ends_with('}') => label[..i].trim_end().to_string(), _ => label };
        let maker = if host(&path) { String::new() } else { maker };
        out.push(Entry { place: Task, title: if label.starts_with('{') && !desc.is_empty() { desc } else { label }, name: t.path, maker, path, when: t.when.into(), on: t.on, locked: false, gone });
    }
    out.sort_by_cached_key(|e| (e.title.to_lowercase(), e.name.to_lowercase()));
    out
}

// ---- on and off ----

fn raw(k: &Reg, name: &str) -> Option<Vec<u8>> {
    let (mut b, mut n) = (vec![0u8; 64], 64);
    (unsafe { RegGetValueW(k.0, null(), wide(name).as_ptr(), RRF_RT_REG_BINARY, null_mut(), b.as_mut_ptr() as *mut _, &mut n) } == 0).then(|| { b.truncate(n as usize); b })
}
/// An odd first byte means off; the time it was turned off follows.
fn read_mark(b: &[u8]) -> (bool, i64) {
    let off = b.first().is_some_and(|f| f & 1 == 1);
    (!off, if off { b.get(4..12).map_or(0, |t| i64::from_le_bytes(t.try_into().unwrap())) } else { 0 })
}
fn write_mark(old: Option<u8>, on: bool, at: i64) -> [u8; 12] {
    let mut b = [0u8; 12];
    b[0] = if matches!(old, Some(6 | 7)) { 6 } else { 2 } + !on as u8;
    if !on { b[4..].copy_from_slice(&at.to_le_bytes()); }
    b
}
fn put(root: HKEY, key: &str, name: &str, ty: u32, b: &[u8]) -> bool { unsafe { RegSetKeyValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), ty, b.as_ptr() as *const _, b.len() as u32) == 0 } }

/// Writes the mark and reads it back. Needs an administrator for entries shared by everyone on the PC, and for most tasks.
pub fn set(place: Place, name: &str, on: bool) -> Res<()> {
    if !on && guarded(place, name)? { return Err(No::Guarded); }
    if place == Task { return sched::turn_task(&names::w(name), on); }
    if write(place, name, on) { Ok(()) } else if matches!(place, RunAll | Run32 | FolderAll) && !shimatsu_core::reg::is_admin() { Err(No::NeedsAdmin) } else { Err(No::Failed("Windows didn't take the change.".into())) }
}
fn write(place: Place, name: &str, on: bool) -> bool {
    let (root, key) = mark(place);
    if place == Store {
        // 1 is "turned off by the person": the app cannot turn itself on again. 3 and 4 are an administrator's policy.
        let key = format!("{key}\\{name}");
        let state = || Reg::open(root, &key).and_then(|k| k.number("State"));
        if !matches!(state(), Some(0..=2)) { return false; }
        let want = if on { 2u32 } else { 1 };
        return put(root, &key, "State", REG_DWORD, &want.to_le_bytes()) && (!on || put(root, &key, "UserEnabledStartupOnce", REG_DWORD, &1u32.to_le_bytes())) && state() == Some(want);
    }
    let old = || Reg::open(root, &key).and_then(|k| raw(&k, name));
    put(root, &key, name, REG_BINARY, &write_mark(old().and_then(|b| b.first().copied()), on, now())) && old().is_some_and(|b| read_mark(&b).0 == on)
}

/// Does this start an antivirus or a backup program? Those are turned off in their own settings, not from here:
/// malware would like that done for it. Their parts that start for everyone are what keeps them running.
fn guarded(place: Place, name: &str) -> Res<bool> {
    let t = World::here()?;
    let line = |root, path| Reg::open(root, path).and_then(|k| k.values().into_iter().find(|v| v.0.eq_ignore_ascii_case(name))).map(|v| utf(&words(&v.2))).unwrap_or_default();
    Ok(match place {
        Run => t.guards_text(&line(HKEY_CURRENT_USER, RUN)),
        RunAll => t.guards_text(&line(HKEY_LOCAL_MACHINE, RUN)),
        Run32 => t.guards_text(&line(HKEY_LOCAL_MACHINE, RUN32)),
        Folder | FolderAll => folder(place).and_then(|d| std::fs::read(Path::new(&d).join(name)).ok()).and_then(|b| shortcut(&b)).is_some_and(|(f, a)| t.guards_text(&format!("\"{f}\" {a}"))),
        Task => sched::guards_task(&t, &names::w(name)),
        Store => false,
    })
}

const SHARED: [(Place, &str); 4] = [(RunAll, "run"), (Run32, "run32"), (FolderAll, "folder"), (Task, "task")];
/// The word for a place when the helper is asked. Only the places an administrator is needed for have one.
pub fn word(p: Place) -> Option<&'static str> { SHARED.iter().find(|s| s.0 == p).map(|s| s.1) }
/// The helper's part: only touches entries that exist, and only their mark.
pub fn set_shared(word: &str, name: &str, on: bool) -> Res<()> {
    let place = SHARED.iter().find(|s| s.1 == word).ok_or(No::OddName)?.0;
    let real = !name.is_empty() && match place {
        Task => sched::running_tasks().iter().any(|t| t.path == name),
        FolderAll => !name.contains(['\\', '/', ':']) && folder(place).is_some_and(|d| Path::new(&d).join(name).is_file()),
        p => Reg::open(HKEY_LOCAL_MACHINE, if p == Run32 { RUN32 } else { RUN }).is_some_and(|k| k.values().iter().any(|v| v.0 == name)),
    };
    if real { set(place, name, on) } else { Err(No::Gone) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_read_and_write_as_task_manager_does() {
        assert_eq!(read_mark(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]), (true, 0));
        assert!(read_mark(&[]).0 && !read_mark(&[1]).0 && !read_mark(&[9, 0, 0]).0);
        for old in [None, Some(1), Some(2), Some(3), Some(6), Some(7)] {
            assert_eq!(read_mark(&write_mark(old, false, 77)), (false, 77));
            assert_eq!(read_mark(&write_mark(old, true, 77)), (true, 0));
        }
        assert_eq!((write_mark(Some(6), false, 1)[0], write_mark(Some(1), true, 1)[0]), (7, 2));
    }
    #[test]
    fn finds_the_program_in_a_command() {
        let sys = std::env::var("SystemRoot").unwrap() + "\\System32";
        assert!(program("rundll32.exe shell32.dll,Something").0.to_lowercase().ends_with("\\rundll32.exe"));
        assert_eq!(program(&format!("\"{sys}\\ping.exe\" -n 1")), (format!("{sys}\\ping.exe"), false));
        assert_eq!(program("C:\\No Such Folder\\a b.exe --tray"), ("C:\\No Such Folder\\a b.exe".into(), true));
    }
    /// A shortcut made by Windows itself.
    #[test]
    fn reads_a_shortcut() {
        let f = std::env::temp_dir().join(format!("shimatsu {}.lnk", std::process::id()));
        let ps = format!("$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath=\"$env:windir\\System32\\PING.EXE\";$s.Arguments='-n 1 localhost';$s.Save()", f.display());
        assert!(std::os::windows::process::CommandExt::creation_flags(&mut std::process::Command::new("powershell"), 0x0800_0000).args(["-NoProfile", "-Command", &ps]).status().unwrap().success());
        let got = shortcut(&std::fs::read(&f).unwrap());
        let _ = std::fs::remove_file(&f);
        let (t, a) = got.unwrap();
        assert!(t.to_lowercase().ends_with("\\system32\\ping.exe"), "{t}");
        assert_eq!(a, "-n 1 localhost");
        assert!(shortcut(&[0x4c, 0, 0, 0, 1]).is_none(), "cut short");
    }
    #[test]
    fn reads_a_store_manifest() {
        let x = "<Package><Properties><DisplayName>Pack</DisplayName><PublisherDisplayName>Example &amp; Co</PublisherDisplayName></Properties><Application Id=\"A\" Executable=\"app\\main.exe\"><Extensions><desktop:Extension Category=\"windows.startupTask\" Executable=\"app/tray.exe\" EntryPoint=\"x\"><desktop:StartupTask TaskId=\"T1\" Enabled=\"true\" DisplayName=\"Tray\"/></desktop:Extension></Extensions></Application></Package>";
        let e = store_entry(x, "T1", "Pack_1.0_x64__abc", "C:\\P").unwrap();
        assert_eq!((e.title.as_str(), e.path.as_str()), ("Tray", "C:\\P\\app\\tray.exe"));
        assert!(store_entry(x, "T2", "Pack_1.0_x64__abc", "C:\\P").is_none());
    }
    /// A mark for an app that does not exist, gone again at the end. Writes in the registry, so only run in the sandbox.
    #[test]
    #[ignore]
    fn turns_a_mark_off_and_on() {
        let name = format!("ShimatsuTest{}", std::process::id());
        let (root, key) = mark(Run);
        let on = || Reg::open(root, &key).and_then(|k| raw(&k, &name)).map(|b| read_mark(&b).0);
        let got = (on(), set(Run, &name, false).is_ok(), on(), set(Run, &name, true).is_ok(), on());
        unsafe { RegDeleteKeyValueW(root, wide(&key).as_ptr(), wide(&name).as_ptr()); }
        assert_eq!(got, (None, true, Some(false), true, Some(true)));
        assert_eq!(on(), None);
    }
    /// Only counts: nothing of this PC is printed.
    #[test]
    fn lists_this_pc() {
        let v = list();
        for p in [Run, RunAll, Run32, Folder, FolderAll, Store, Task] { let of: Vec<_> = v.iter().filter(|e| e.place == p).collect(); println!("{p:?}: {} entries, {} on, {} gone", of.len(), of.iter().filter(|e| e.on).count(), of.iter().filter(|e| e.gone).count()); }
        assert!(v.iter().all(|e| !e.title.is_empty() && !e.title.starts_with("ms-resource")));
    }
    #[test]
    fn the_helper_only_takes_real_entries() {
        for (w, n) in [("run", ""), ("run", "No such entry"), ("run32", "No such entry"), ("folder", r"..\x.lnk"), ("folder", "no such.lnk"), ("task", r"\No such task"), ("task", r"\Microsoft\Windows\Defrag\ScheduledDefrag"), ("store", "x"), ("user", "x")] { assert!(set_shared(w, n, false).is_err(), "{w} {n}"); }
    }
}
