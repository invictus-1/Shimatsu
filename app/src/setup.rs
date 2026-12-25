// SPDX-License-Identifier: GPL-3.0-only

//! Installing and removing Shimatsu itself. Setup is Shimatsu's own file: called "Shimatsu-Setup.exe" it opens this
//! window, and installing copies that same file to Program Files. Nothing is packed inside it or unpacked.
//! The window runs as the person; one administrator's start of the same file does the work and reports each step.
use crate::{access::{self, Role}, gfx::{blend, F, R}, icons as ic, live, scene::{self, clamp, ease, Glyph, Show, PANE}, theme::THEMES, tray, ui::{Act, App}, wide, words::{fill, key, tr}};
use shimatsu_core::{names::*, reg, Vault, World};
use std::{
    cell::RefCell,
    ffi::c_void,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::{mpsc, OnceLock},
    time::{Duration, Instant},
};
use windows_sys::{
    core::GUID,
    w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        Security::*,
        Storage::FileSystem::*,
        System::{Com::*, LibraryLoader::GetModuleHandleW, Registry::*, Threading::*},
        UI::{Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const ENTRY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Shimatsu";
/// Beside what belongs to these kinds of files, never in it: nothing about how they open changes.
const MENUS: [(&str, &str, &str); 3] = [
    (r"SOFTWARE\Classes\SystemFileAssociations\.exe\shell\Shimatsu", key("Install with Shimatsu"), "--watch"),
    (r"SOFTWARE\Classes\SystemFileAssociations\.msi\shell\Shimatsu", key("Install with Shimatsu"), "--watch"),
    (r"SOFTWARE\Classes\lnkfile\shell\Shimatsu", key("Remove with Shimatsu"), "--remove-link"),
];
/// Step number, from the administrator's start to the window.
const WM_STEP: u32 = WM_APP + 3;
const WM_END: u32 = WM_APP + 4;
/// Is something being removed or watched right now? Asked of an open Shimatsu before it's closed.
pub const WM_BUSY: u32 = WM_APP + 5;
/// Goes with WM_CLOSE when a setup replaces or removes Shimatsu: then the window closes, whatever came in meanwhile.
pub const REPLACING: usize = 0x5348;

// How the administrator's part can end.
const DONE: u32 = 0;
const COPY: u32 = 3;
const BUSY: u32 = 4;
const BLOCKED: u32 = 5;
const LIST: u32 = 6;
const BOX: u32 = 7;
const UNSAFE_PATH: u32 = 8;

fn plain(dir: &Path) -> bool {
    dir.is_absolute() && matches!(shimatsu_core::files::walk(&w(&dir.to_string_lossy()), false), Ok(_) | Err(shimatsu_core::No::Gone))
}
fn plain_data() -> bool {
    let own = PathBuf::from(show(&live::own_box()));
    plain(&own) && plain(&own.with_file_name("Problems")) && plain(&own.with_file_name("List"))
        && plain(&own.with_file_name("Watched"))
}
fn locations(exe: &Path) -> bool {
    exe.parent().is_some_and(plain) && links().iter().flatten().all(|p| p.parent().is_some_and(plain))
}
fn ours(name: &str) -> bool {
    matches!(name, "shimatsu.exe" | "shimatsu.new.exe") ||
        name.strip_prefix("shimatsu.old").and_then(|s| s.strip_suffix(".exe"))
            .is_some_and(|s| s.parse::<u32>().is_ok_and(|n| n > 0 && n.to_string() == s))
}

#[test]
fn only_exact_setup_names() {
    for s in ["shimatsu.exe", "shimatsu.new.exe", "shimatsu.old5.exe"] { assert!(ours(s)); }
    for s in ["shimatsu-backup.exe", "shimatsunotes.exe", "shimatsu.old.exe", "shimatsu.old5a.exe"] { assert!(!ours(s)); }
    assert!(!plain(Path::new("relative")));
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode { Install, Remove }

/// Whether this start is setup's: asked for by name or by argument.
pub fn mode(args: &[String], exe: &Path) -> Option<Mode> {
    let has = |s: &str| args.iter().any(|a| a == s);
    let named = exe.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase().contains("setup"));
    if has("--uninstall") { Some(Mode::Remove) } else if has("--setup") || named { Some(Mode::Install) } else { None }
}
/// A portable copy says so in its name, or has its settings beside it. The installed one never is.
pub fn portable() -> Option<PathBuf> {
    static P: OnceLock<Option<PathBuf>> = OnceLock::new();
    P.get_or_init(|| {
        let exe = std::env::current_exe().ok()?;
        if installed().is_some_and(|i| same(&i, &exe)) { return None; }
        let file = exe.with_file_name("Shimatsu settings.txt");
        if !file.is_file() && !exe.file_stem()?.to_string_lossy().to_lowercase().contains("portable") { return None; }
        // A disk that can't be written, such as a locked USB stick: the settings go where they always go.
        std::fs::OpenOptions::new().append(true).create(true).open(&file).is_ok().then_some(file)
    }).clone()
}

// ---- what is there already ----

/// Whether `had` (the installed version) is older than this setup's, number by number.
fn older(had: &str) -> bool {
    let n = |v: &str| v.split(['.', '-', '+']).map(|p| p.parse::<u32>().unwrap_or(0)).take(3).collect::<Vec<_>>();
    !had.trim().is_empty() && n(had.trim()) < n(VERSION)
}

fn text(u: &[u16]) -> String { String::from_utf16_lossy(&u[..u.iter().position(|c| *c == 0).unwrap_or(u.len())]) }
fn same(a: &Path, b: &Path) -> bool { up(&w(&a.to_string_lossy())) == up(&w(&b.to_string_lossy())) }
/// Where it's installed. Asked of Windows, not of a setting another program could change.
pub fn installed() -> Option<PathBuf> { Some(folder(CSIDL_PROGRAM_FILES)?.join("Shimatsu").join("shimatsu.exe")) }
/// Is this uninstall command ours? The list doesn't know our folder: what's running is never offered for removal.
pub fn is_me(remove: &str) -> bool { installed().is_some_and(|e| remove.trim_start().trim_start_matches('"').to_lowercase().starts_with(&e.to_string_lossy().to_lowercase())) }
fn folder(id: u32) -> Option<PathBuf> {
    let mut b = [0u16; 260];
    (unsafe { SHGetFolderPathW(null_mut(), id as i32, null_mut(), 0, b.as_mut_ptr()) } >= 0).then(|| PathBuf::from(text(&b)))
}
/// For everyone on the PC, like the program itself.
fn links() -> [Option<PathBuf>; 2] { [CSIDL_COMMON_PROGRAMS, CSIDL_COMMON_DESKTOPDIRECTORY].map(|f| Some(folder(f)?.join("Shimatsu.lnk"))) }
pub fn is_installed() -> bool { installed().is_some_and(|e| e.is_file()) }
fn key_there(k: &str) -> bool {
    let mut h = null_mut();
    unsafe { if RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide(k).as_ptr(), 0, KEY_READ, &mut h) != 0 { return false; } RegCloseKey(h); }
    true
}
/// The version that is installed, to say whether this one is newer.
fn version_there() -> String {
    let (mut b, mut n) = ([0u16; 64], 128u32);
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, wide(ENTRY).as_ptr(), w!("DisplayVersion"), RRF_RT_REG_SZ, null_mut(), b.as_mut_ptr() as _, &mut n); }
    text(&b)
}
/// What became of the installed Shimatsu while an earlier start of it still runs, as the part in the tray may: somebody
/// else at this PC, or a program that installs for everyone, can't close it there.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Now { Same, Gone, /// Another version that has such a part too.
    Other, /// One from before there was such a part. Asked for it, that one would open its window, also at each sign-in.
    Before }
/// `born`: the version that was installed when that start began.
pub fn now(born: &str) -> Now { now_of(born, is_installed() || key_there(ENTRY), &version_there()) }
pub fn version_now() -> String { version_there() }
fn now_of(born: &str, there: bool, v: &str) -> Now {
    if !there { return Now::Gone; }
    let mut n = v.split('.').map(|n| n.parse::<u32>().ok());
    match (n.next().flatten(), n.next().flatten()) { (Some(a), Some(b)) if v != born => if (a, b) < (1, 1) { Now::Before } else { Now::Other }, _ => Now::Same }
}
pub fn open_window() -> HWND { unsafe { FindWindowW(crate::CLASS, null()) } }
fn open_windows() -> Vec<HWND> {
    let (mut v, mut h) = (vec![], null_mut());
    while v.len() < 50 { h = unsafe { FindWindowExW(null_mut(), h, crate::CLASS, null()) }; if h.is_null() { break; } v.push(h); }
    v
}

// ---- the work, as administrator ----

fn step(h: HWND, n: usize) { if !h.is_null() { unsafe { PostMessageW(h, WM_STEP, n, 0); } } }
/// Asks an open Shimatsu to close and waits a moment. No if it's in the middle of something.
fn close_open() -> bool {
    unsafe {
        let mut asked: Vec<HWND> = vec![];
        for _ in 0..80 {
            let all = open_windows();
            if all.is_empty() { return true; }
            // There may be more than one, and any of them may be at work. All are asked before the first is closed.
            let new: Vec<HWND> = all.into_iter().filter(|h| !asked.contains(h)).collect();
            for &h in &new {
                let mut busy = 0usize;
                if SendMessageTimeoutW(h, WM_BUSY, 0, 0, SMTO_ABORTIFHUNG, 2000, &mut busy) != 0 && busy == 1 { return false; }
            }
            for h in new { PostMessageW(h, WM_CLOSE, REPLACING, 0); asked.push(h); }
            std::thread::sleep(Duration::from_millis(50));
        }
        // It doesn't answer. Its file can be put aside all the same.
        true
    }
}
/// A scanner may hold a new file for a moment, so a refused change gets five seconds.
fn patient(mut f: impl FnMut() -> std::io::Result<()>) -> bool {
    for _ in 0..20 { if f().is_ok() { return true; } std::thread::sleep(Duration::from_millis(250)); }
    false
}
fn at_restart(p: &Path) { unsafe { MoveFileExW(wide(&p.to_string_lossy()).as_ptr(), null(), MOVEFILE_DELAY_UNTIL_REBOOT); } }
/// Is the copy the setup's file, to the last byte?
fn same_bytes(a: &Path, b: &Path) -> bool {
    use std::io::{BufReader, Read};
    let open = |p: &Path| std::fs::File::open(p).ok();
    let (Some(a), Some(b)) = (open(a), open(b)) else { return false };
    if a.metadata().map(|m| m.len()).ok() != b.metadata().map(|m| m.len()).ok() { return false; }
    let (mut a, mut b) = (BufReader::with_capacity(1 << 16, a).bytes(), BufReader::with_capacity(1 << 16, b).bytes());
    loop { match (a.next(), b.next()) { (None, None) => return true, (Some(Ok(x)), Some(Ok(y))) if x == y => {} _ => return false } }
}
/// The same, and still there a moment later: an antivirus may take a new file away right after it was written.
fn arrived(a: &Path, b: &Path) -> bool { same_bytes(a, b) && { std::thread::sleep(Duration::from_millis(700)); b.is_file() } }
/// Puts `me` at `to` and checks that it's whole there. If it isn't, the copy that was there before comes back.
/// Only for the one who has the setup's turn: what an interrupted update left is replaced.
fn copy(me: &Path, to: &Path, matches: impl Fn(&Path, &Path) -> bool) -> u32 {
    if same(me, to) { return DONE; }
    let free = |f: &Path| matches!(std::fs::symlink_metadata(f), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
    let new = to.with_file_name("shimatsu.new.exe");
    if !to.parent().is_some_and(plain) { return COPY; }
    // An ordinary file by that name in our own folder is half a copy. Anything else isn't ours.
    if !free(&new) && !(std::fs::symlink_metadata(&new).is_ok_and(|m| m.is_file()) && patient(|| std::fs::remove_file(&new))) { return COPY; }
    let Some(old) = (0..100).map(|n| to.with_file_name(format!("shimatsu.old{}.exe", std::process::id().saturating_add(n)))).find(|f| free(f)) else { return COPY };
    if to.parent().is_none_or(|d| std::fs::create_dir_all(d).is_err()) { return COPY; }
    let stage = || -> std::io::Result<()> {
        let mut input = std::fs::File::open(me)?;
        let mut output = std::fs::File::create_new(&new)?;
        std::io::copy(&mut input, &mut output)?;
        output.sync_all()
    };
    if stage().is_err() { let _ = std::fs::remove_file(&new); return COPY; }
    // A running copy can't be overwritten, but it can be renamed; Windows removes it at the next restart.
    let had = to.exists();
    let moved = !had || patient(|| std::fs::rename(to, &old));
    let placed = moved && patient(|| std::fs::rename(&new, to));
    if placed && matches(me, to) {
        // The copy from before, and what earlier updates put aside.
        for f in to.parent().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().to_lowercase();
            if name.starts_with("shimatsu.old") && ours(&name) && f.file_type().is_ok_and(|t| t.is_file()) && std::fs::remove_file(f.path()).is_err() { at_restart(&f.path()); }
        }
        return DONE;
    }
    if placed { let _ = patient(|| std::fs::rename(to, &new)); }
    if had && moved { let _ = patient(|| std::fs::rename(&old, to)); }
    let _ = std::fs::remove_file(&new);
    if !had { let _ = to.parent().map(std::fs::remove_dir); }
    if placed { BLOCKED } else { COPY }
}

/// Only one setup works at a time, whoever at this PC started it.
fn turn() -> Option<crate::turn::Turn> { crate::turn::wait("Global\\Shimatsu.Setup", 10_000) }

fn install(h: HWND, desktop: bool, menus: bool) -> u32 {
    let Some(exe) = installed() else { return COPY };
    if !locations(&exe) { return UNSAFE_PATH; }
    step(h, 0);
    let Some(_turn) = turn() else { return BUSY };
    if !close_open() { return BUSY; }
    // The part in the tray goes too. `after` starts it again, whatever comes of this.
    tray::close();
    let here = std::env::current_exe().is_ok_and(|e| same(&e, &exe));
    if !here {
        let Some((me, held)) = shimatsu_remove::run::hold() else { return COPY };
        let done = copy(&me, &exe, arrived);
        unsafe { CloseHandle(held); }
        if done != DONE { return done; }
    }
    step(h, 1);
    for (l, want) in links().into_iter().zip([true, desktop]) {
        let Some(l) = l else { continue };
        if want { link(&l, &exe); } else { let _ = std::fs::remove_file(l); }
    }
    step(h, 2);
    for (at, words, ask) in MENUS { if menus { menu(HKEY_LOCAL_MACHINE, at, tr(words), ask, &exe); } else { drop_key(at); } }
    refresh();
    step(h, 3);
    if !entry(HKEY_LOCAL_MACHINE, ENTRY, &exe) { return LIST; }
    // The administrator's box, before anyone else can make a folder by that name. If somebody already did, the helper says so later.
    let _ = shimatsu_core::vault::own_box(&shimatsu_remove::helper::admin_box());
    step(h, 4);
    DONE
}
fn remove(h: HWND, data: bool) -> u32 {
    let Some(exe) = installed() else { return COPY };
    if !locations(&exe) || !plain(&PathBuf::from(show(&shimatsu_remove::helper::admin_box()))) { return UNSAFE_PATH; }
    step(h, 0);
    let Some(_turn) = turn() else { return BUSY };
    if !close_open() { return BUSY; }
    tray::close();
    // The administrator's box first: if it can't be emptied, nothing else has gone yet.
    let home = shimatsu_remove::helper::admin_box();
    if data && !empty(&home, true) { return BOX; }
    bare(&home);
    step(h, 1);
    for l in links().into_iter().flatten() { let _ = std::fs::remove_file(l); }
    for (k, ..) in MENUS { drop_key(k); }
    refresh();
    step(h, 2);
    let aside = folder(CSIDL_WINDOWS).map(|w| w.join("Temp")).unwrap_or_default();
    if !exe.parent().is_some_and(|d| vacate(d, &aside)) { return COPY; }
    tray::clear_everyone();
    step(h, 3);
    drop_key(ENTRY);
    step(h, 4);
    DONE
}
fn drop_key(k: &str) { unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, wide(k).as_ptr()); } }
/// File Explorer reads its right-click menu again.
fn refresh() { unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()); } }

/// Takes away the folder for temporary files, and the box and its folder if there's nothing in them.
fn bare(home: &[u16]) {
    let dir = PathBuf::from(show(home));
    let Some(top) = dir.parent() else { return };
    // Only if it's really ours: anyone may make a folder there before we do.
    if shimatsu_core::vault::own_box(home).is_err() { return; }
    // Leave any temporary contents whose ownership we cannot prove.
    let _ = std::fs::remove_dir(&dir);
    let _ = std::fs::remove_dir(top);
}

/// Deletes for good what a box holds, also on other drives, and then the box. No if something in it stays.
fn empty(home: &[u16], admin: bool) -> bool {
    let dir = PathBuf::from(show(home));
    if !dir.is_dir() { return true; }
    let Ok(mut v) = Vault::open(home, admin, Box::new(World::here)) else { return false };
    if !v.lost.is_empty() { return false; }
    let ids: Vec<String> = v.jobs.iter().map(|j| j.id.clone()).collect();
    if !ids.iter().all(|i| v.erase(i).is_ok()) { return false; }
    // Something without its journal, or something a power cut left halfway: it may be the only copy, so it stays.
    use shimatsu_core::State;
    if !v.lost.is_empty() || v.jobs.iter().flat_map(|j| &j.items).any(|i| !matches!(i.state, State::Returned | State::Erased | State::Stays(_) | State::Waiting)) { return false; }
    drop(v);
    // Only now is there nothing left in it but our own notes.
    let gone = std::fs::remove_dir_all(&dir).is_ok();
    // Never recursively erase the parent. It may hold unrelated files.
    gone
}

/// Removes our own files, and the folder if nothing else is in it. A file that is running, as this one may be, can't be
/// deleted but can be moved: it goes to `aside`, where Windows removes it at the next restart.
fn vacate(dir: &Path, aside: &Path) -> bool {
    if !plain(dir) || !plain(aside) { return false; }
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().to_lowercase();
        if !ours(&name) || !f.file_type().is_ok_and(|t| t.is_file()) { continue; }
        if std::fs::remove_file(f.path()).is_ok() { continue; }
        let to = aside.join(format!("shimatsu-{}-{name}.tmp", std::process::id()));
        if unsafe { MoveFileW(wide(&f.path().to_string_lossy()).as_ptr(), wide(&to.to_string_lossy()).as_ptr()) } != 0 { at_restart(&to); }
    }
    let _ = std::fs::remove_dir(dir);
    !dir.join("shimatsu.exe").exists()
}

fn put(root: HKEY, key: &str, name: &str, s: &str) -> bool { let v = wide(s); unsafe { RegSetKeyValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), REG_SZ, v.as_ptr() as *const _, v.len() as u32 * 2) == 0 } }
fn menu(root: HKEY, key: &str, words: &str, ask: &str, exe: &Path) -> bool {
    let x = exe.to_string_lossy();
    // For one thing at a time: with several chosen, Windows would start Shimatsu for each.
    put(root, key, "MUIVerb", words) && put(root, key, "Icon", &format!("\"{x}\"")) && put(root, key, "MultiSelectModel", "Single") && put(root, &format!("{key}\\command"), "", &format!("\"{x}\" {ask} \"%1\""))
}
/// What Windows lists under Installed apps.
fn entry(root: HKEY, key: &str, exe: &Path) -> bool {
    let x = exe.to_string_lossy();
    let words = |name: &str, s: &str| put(root, key, name, s);
    let number = |name: &str, n: u32| unsafe { RegSetKeyValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), REG_DWORD, &n as *const _ as *const _, 4) == 0 };
    let size = std::fs::metadata(exe).map_or(0, |m| m.len() as u32 / 1024);
    words("DisplayName", "Shimatsu") && words("DisplayVersion", VERSION) && words("Publisher", "invictus-1") && words("DisplayIcon", &x)
        && words("InstallLocation", &exe.parent().map_or("".into(), |d| d.to_string_lossy()))
        && words("UninstallString", &format!("\"{x}\" --uninstall")) && words("QuietUninstallString", &format!("\"{x}\" --uninstall --quiet"))
        && number("NoModify", 1) && number("NoRepair", 1) && number("EstimatedSize", size)
}
/// Makes a shortcut with the shell's own object.
fn link(at: &Path, exe: &Path) -> bool {
    const LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
    const ISHELLLINK: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
    const IPERSISTFILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);
    type Text = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
    /// Function `i` of a COM object.
    unsafe fn f(o: *mut c_void, i: usize) -> *const c_void { *(*(o as *const *const *const c_void)).add(i) }
    unsafe fn release(o: *mut c_void) { std::mem::transmute::<*const c_void, unsafe extern "system" fn(*mut c_void) -> u32>(f(o, 2))(o); }
    unsafe {
        let began = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let (mut l, mut p, mut ok) = (null_mut(), null_mut(), false);
        if CoCreateInstance(&LINK, null_mut(), CLSCTX_INPROC_SERVER, &ISHELLLINK, &mut l) >= 0 {
            let set = |i, s: &str| std::mem::transmute::<*const c_void, Text>(f(l, i))(l, wide(s).as_ptr()) >= 0;
            ok = set(20, &exe.to_string_lossy()) && set(7, tr("Removes programs and what they leave behind")) && set(9, &exe.parent().map_or("".into(), |d| d.to_string_lossy()));
            let query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32 = std::mem::transmute(f(l, 0));
            if ok && query(l, &IPERSISTFILE, &mut p) >= 0 {
                let save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32 = std::mem::transmute(f(p, 6));
                ok = save(p, wide(&at.to_string_lossy()).as_ptr(), 1) >= 0;
                release(p);
            } else { ok = false; }
            release(l);
        }
        if began { CoUninitialize(); }
        ok
    }
}

/// The starts that show no window: the administrator's, `--install <window> <desktop> <menus>` or `--remove <window> <data>`,
/// each choice 0 or 1.
pub fn from_args(a: &[String]) -> Option<u32> {
    if a.get(1).is_some_and(|a| a == LEAVE) { return Some(forget_after(a.get(2).and_then(|s| s.parse::<usize>().ok()).unwrap_or(0) as HWND, leave)); }
    if a.get(1).is_some_and(|a| a == FORGET) { return Some(forget_after(a.get(2).and_then(|s| s.parse::<usize>().ok()).unwrap_or(0) as HWND, forget)); }
    let first = a.get(1).filter(|a| *a == "--install" || *a == "--remove")?;
    let n = |k: usize| a.get(k).and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
    if !reg::is_admin() { return Some(COPY); }
    // Nothing the account's own variables say counts here.
    shimatsu_core::here::clean_env();
    let h = n(2) as HWND;
    Some(if first == "--install" { install(h, n(3) == 1, n(4) == 1) } else { remove(h, n(3) == 1) })
}
/// Starts this same file as administrator, after Windows has asked, and waits. None: the person said no.
fn as_admin(args: &str) -> Option<u32> {
    if reg::is_admin() { return Some(as_same(args)); }
    let exe = wide(&std::env::current_exe().ok()?.to_string_lossy());
    let args = wide(args);
    unsafe {
        let mut s: SHELLEXECUTEINFOW = std::mem::zeroed();
        (s.cbSize, s.fMask, s.lpVerb, s.lpFile, s.lpParameters, s.nShow) = (size_of::<SHELLEXECUTEINFOW>() as u32, SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI, w!("runas"), exe.as_ptr(), args.as_ptr(), SW_SHOWNORMAL);
        if ShellExecuteExW(&mut s) == 0 || s.hProcess.is_null() { return None; }
        let mut c = 0;
        WaitForSingleObject(s.hProcess, INFINITE);
        let ok = GetExitCodeProcess(s.hProcess, &mut c) != 0;
        CloseHandle(s.hProcess);
        ok.then_some(c)
    }
}
/// The same when this window has those rights already: Windows wouldn't ask again. So nothing that the person's other programs
/// can change may decide what starts now: not how their account opens programs, which the shell would look up, and not
/// another file put in the place of this one while the window was open.
fn as_same(args: &str) -> u32 {
    let Ok(exe) = std::env::current_exe() else { return COPY };
    // In Program Files nobody can do that, and held there it couldn't be removed.
    let Some((real, h)) = shimatsu_remove::run::hold() else { return COPY };
    // The name Windows gives: started by a short one ("PROGRA~1") it's the same file.
    let held = if installed().is_some_and(|i| same(&i, &exe) || same(&i, &real)) { unsafe { CloseHandle(h); } None } else { Some((real, h)) };
    let c = std::process::Command::new(held.as_ref().map_or(&exe, |h| &h.0)).args(args.split(' ')).status();
    if let Some((_, h)) = held { unsafe { CloseHandle(h); } }
    c.ok().and_then(|c| c.code()).map_or(99, |c| c as u32)
}
/// Windows' own list of apps starts an uninstaller with administrator rights already. The person's own box is never opened with
/// those, so this same file is started once more with the rights the person usually has: the ones their desktop runs with.
/// Ended when it's let go of.
struct Person(HANDLE);
impl Drop for Person { fn drop(&mut self) { unsafe { TerminateProcess(self.0, BOX); CloseHandle(self.0); } } }
impl Person { fn wait(&self) -> Option<u32> { unsafe { let mut c = 0; (WaitForSingleObject(self.0, 60_000) == 0 && GetExitCodeProcess(self.0, &mut c) != 0).then_some(c) } } }
fn as_person(exe: &Path, args: &str) -> Option<Person> {
    unsafe {
        let mut pid = 0;
        let desk = GetShellWindow();
        if desk.is_null() || GetWindowThreadProcessId(desk, &mut pid) == 0 { return None; }
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() { return None; }
        let (mut theirs, mut own) = (null_mut(), null_mut());
        let ok = OpenProcessToken(p, TOKEN_DUPLICATE | TOKEN_QUERY, &mut theirs) != 0;
        CloseHandle(p);
        if !ok { return None; }
        let ok = DuplicateTokenEx(theirs, TOKEN_ASSIGN_PRIMARY | TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID, null(), SecurityImpersonation, TokenPrimary, &mut own) != 0;
        CloseHandle(theirs);
        if !ok { return None; }
        let x = exe.to_string_lossy();
        let mut line = wide(&format!("\"{x}\" {args}"));
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        // No variables handed on: Windows makes the person's own, so their folders are right even if an administrator's account did the rest.
        let ok = CreateProcessWithTokenW(own, 0, wide(&x).as_ptr(), line.as_mut_ptr(), 0, null(), null(), &si, &mut pi) != 0;
        CloseHandle(own);
        if !ok { return None; }
        CloseHandle(pi.hThread);
        Some(Person(pi.hProcess))
    }
}
const FORGET: &str = "--forget";
/// The same start when the box and the settings stay. Its own word: 1.0.0 only knows the other, and would empty the box.
const LEAVE: &str = "--leave";
/// Waits until Shimatsu is really gone, and only then empties the box, or does `what` else was asked. Not without the window that asked for it: if that goes
/// first, nothing was decided.
fn forget_after(h: HWND, what: fn() -> bool) -> u32 {
    let asked = || unsafe { let mut c = [0u16; 32]; let n = GetClassNameW(h, c.as_mut_ptr(), 32); n > 0 && String::from_utf16_lossy(&c[..n as usize]) == "ShimatsuSetup" };
    loop {
        if !asked() { return BOX; }
        if !is_installed() { return if what() { DONE } else { BOX }; }
        std::thread::sleep(Duration::from_millis(100));
    }
}
/// What to tell the person when it didn't all work.
fn explain(code: Option<u32>, mode: Mode) -> &'static str {
    match (code, mode) {
        (Some(DONE), _) => "",
        (Some(UNSAFE_PATH), _) => tr("Setup stopped. A folder is linked or could not be checked."),
        (None, _) => tr("Nothing changed: Windows didn't get an administrator's OK."),
        (Some(BUSY), _) => tr("Nothing changed: Shimatsu, or another setup of it, is in the middle of something. Let it finish, then try again."),
        (Some(COPY), Mode::Install) => tr("Nothing changed: Shimatsu couldn't be copied to Program Files."),
        (Some(BLOCKED), _) => tr("Nothing changed: the new copy didn't arrive whole in Program Files. An antivirus may have stopped it."),
        (Some(LIST), _) => tr("Shimatsu was copied, but Windows didn't add it to Installed apps. Try again."),
        (Some(_), Mode::Install) => tr("Setup stopped before it was done. An antivirus may have ended it."),
        (Some(BOX), Mode::Remove) => tr("Shimatsu is still here: the box couldn't be emptied. Leave that choice off to remove Shimatsu and keep the box."),
        (Some(_), Mode::Remove) => tr("Some of Shimatsu couldn't be removed. Restart the PC and try again."),
    }
}
/// The problem log's own folder.
pub fn problems_folder() -> Option<PathBuf> { Some(PathBuf::from(show(&live::own_box())).parent()?.join("Problems")) }
/// Takes `what` out of `dir`, and then `dir` and the folder it's in if nothing else is left. Never through a link: each
/// folder is opened from the one above, so nobody can put a link in its place meanwhile. That matters when the setup was
/// started as administrator. Without those rights a person may have moved these folders with links of their own.
fn take_out(dir: &Path, what: &[&str]) -> bool { take_out_as(dir, what, reg::raised() || reg::is_admin()) }
fn take_out_as(dir: &Path, what: &[&str], _admin: bool) -> bool {
    use shimatsu_core::{files, No};
    let path = w(&dir.to_string_lossy());
    let done = match files::walk(&path, false) {
        Err(No::Gone) => return true,
        Err(_) => false,
        Ok(d) => what.iter().all(|f| files::erase(&d, &path, &w(f)).is_ok()),
    };
    if !done { return false; }
    let _ = files::drop_empty(&path);
    if let Some(up) = dir.parent() { let _ = files::drop_empty(&w(&up.to_string_lossy())); }
    !what.iter().any(|f| std::fs::symlink_metadata(dir.join(f)).is_ok())
}
/// It goes with Shimatsu, whatever else is kept. Another program may be reading it, so it's tried for a moment.
/// The list of programs kept only for showing goes too.
fn forget_problems() -> bool {
    if !plain_data() || !take_out(&shimatsu_list::kept::folder(), &shimatsu_list::kept::FILES) { return false; }
    let Some(d) = problems_folder() else { return true };
    (0..8).any(|i| { if i > 0 { std::thread::sleep(Duration::from_millis(250)); } take_out(&d, &["problems.txt", "problems.tmp", "open.txt"]) })
}
/// Did the part in the tray run when this began? An administrator's account can't read the person's own entry.
static RAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Once the administrator's part has ended, however. Still installed: the part in the tray starts again, and ends by itself
/// if it isn't turned on. Gone: what it remembered goes too. The lists of programs stay, unless the person said otherwise.
fn after() {
    let Some(e) = installed() else { return };
    if is_installed() {
        // Only a version that knows this part can have had it on.
        // Windows got no OK, or it doesn't answer: it's still there.
        if tray::runs() || !RAN.load(std::sync::atomic::Ordering::Relaxed) && !tray::entered() { return; }
        if reg::raised() { std::mem::forget(as_person(&e, tray::ALWAYS)); } else { let _ = std::process::Command::new(e).arg(tray::ALWAYS).spawn(); }
        return;
    }
    tray::no_entry();
    take_out(&shimatsu_list::watch::always::folder(), &shimatsu_list::watch::keep::FILES);
}
/// What goes in any case, when another account's administrator did the rest: that account's folders aren't the person's.
fn leave() -> bool { after(); forget_problems() }
/// What's the person's own and needs no administrator: their box, settings and lists.
fn forget() -> bool {
    if !plain_data() { return false; }
    let home = live::own_box();
    if !empty(&home, false) { return false; }
    // Without a box there may still be settings.
    let d = PathBuf::from(show(&home));
    let Some(d) = d.parent() else { return false };
    if !d.is_dir() { return true; }
    // Preserve unverified files. An incomplete cleanup is visible to the user.
    shimatsu_core::files::drop_empty(&w(&d.to_string_lossy())).is_ok() && !d.exists()
}

// ---- the window ----

const W: f32 = 800.0;
const H: f32 = 480.0;
#[derive(Clone, Copy, PartialEq, Debug)]
enum Screen { Ask, Work, Done, Failed }
const GO: u8 = 0;
const OPEN: u8 = 1;
const DESKTOP: u8 = 2;
const MENU: u8 = 3;
const DATA: u8 = 4;

struct Setup {
    a: App,
    glyph: Glyph,
    mode: Mode,
    /// The version that was there before this started, if any.
    had: Option<String>,
    desktop: bool,
    menus: bool,
    data: bool,
    /// Empties the person's own box, when this window has an administrator's rights.
    person: Option<Person>,
    /// How far each tick box's tick has come, as it's turned on and off.
    ticks: [f32; 3],
    screen: Screen,
    step: usize,
    /// How much is drawn as done, 0 to 1. Never ahead of the work, and slow enough to be seen.
    shown: f32,
    /// How the work ended, until what's drawn has caught up.
    end: Option<Option<u32>>,
    said: String,
    /// The control the keyboard is on, shown once Tab has been used.
    at: Option<usize>,
    /// Seconds since the window opened, and when this screen began.
    now: f32,
    from: f32,
    /// Where the mouse is, -1 to 1 from the middle, and where the scene has followed it to.
    mouse: (f32, f32),
    look: (f32, f32),
    /// How lit the main button is, under the mouse.
    warm: f32,
    motion: bool,
}
impl Setup {
    fn new(mode: Mode, scale: f32, theme: usize) -> Setup {
        let mut a = App::new(scale);
        a.theme = theme;
        let (cw, ch) = (a.cv.px(W), a.cv.px(H));
        a.cv.resize(cw, ch);
        Setup { a, glyph: Glyph::default(), mode, had: None, desktop: true, menus: true, data: false, person: None, ticks: [1.0, 1.0, 0.0], screen: Screen::Ask, step: 0, shown: 0.0, end: None, said: String::new(), at: None, now: 0.0, from: 0.0, mouse: (0.0, 0.0), look: (0.0, 0.0), warm: 0.0, motion: true }
    }
    fn go(&mut self, to: Screen) { (self.screen, self.from, self.at) = (to, self.now, None); }
    /// The next moment, `dt` seconds later. Without animations everything is at once where it would end.
    fn tick(&mut self, dt: f32) {
        self.now += dt;
        let quick = if self.motion { 1.0 - (-dt * 14.0).exp() } else { 1.0 };
        for (t, on) in self.ticks.iter_mut().zip([self.desktop, self.menus, self.data]) { *t += ((on as u8 as f32) - *t) * quick; }
        let hot = matches!(self.a.hover, Act::Setup(GO | OPEN));
        self.warm += ((hot as u8 as f32) - self.warm) * quick;
        let slow = if self.motion { 1.0 - (-dt * 4.0).exp() } else { 0.0 };
        self.look.0 += (self.mouse.0 - self.look.0) * slow;
        self.look.1 += (self.mouse.1 - self.look.1) * slow;
        if self.screen != Screen::Work { return; }
        let good = self.end == Some(Some(DONE));
        // The last bit waits for Windows to say it's really done.
        let to = if good { 1.0 } else { (self.step as f32 / 4.0).min(0.94) };
        if self.motion { self.shown += (to - self.shown).max(0.0).min(0.42 * dt); } else { self.shown = to; }
        match self.end {
            Some(_) if good && self.shown < 0.999 => {}
            Some(code) => { self.end = None; self.finish(code); }
            None => {}
        }
    }
    fn finish(&mut self, code: Option<u32>) {
        self.said = explain(code, self.mode).into();
        self.go(if code == Some(DONE) { Screen::Done } else { Screen::Failed });
        let list = code != Some(DONE) || self.mode != Mode::Remove || forget_problems();
        let person = self.person.take();
        if code == Some(DONE) && self.mode == Mode::Remove && !person.map_or_else(|| !self.data || forget(), |p| p.wait() == Some(DONE) || !self.data) { self.said = fill("Shimatsu is gone. Settings, lists or items that could not be cleared remain in {path}.", &[("path", &"%LOCALAPPDATA%\\Shimatsu")]); }
        else if !list { self.said = fill("Shimatsu is gone, but another program is using its list of problems, so that's still there. You can delete it yourself: {path}.", &[("path", &"%LOCALAPPDATA%\\Shimatsu\\Problems")]); }
    }
    /// Comes in from the right, the `n`th a little after the one before: how far it still has to go.
    fn slide(&self, n: i32) -> i32 { if !self.motion { return 0; } let t = (self.now - self.from - 0.06 * n as f32) / 0.5; (26.0 * self.a.cv.scale * (1.0 - ease(t))) as i32 }
    /// A box to tick, with words under it. Returns the height used.
    fn choice(&mut self, x: i32, y: i32, w: i32, n: usize, label: &str, under: &str, act: u8) -> i32 {
        let t = self.a.t();
        let f = self.ticks[n];
        let hot = self.a.hot(Act::Setup(act));
        let a = &mut self.a;
        let (lx, g, pw) = (x + a.p(30.0), a.p(22.0), w - a.p(30.0));
        let s = a.p(18.0);
        let b = R::new(x, y + a.p(2.0), s, s);
        a.cv.boxed(b, a.p(4.0), t.sunken, if hot { t.accent_ink } else { t.line_strong });
        if f > 0.02 {
            // The tick's ground grows from the middle, a little past its size and back.
            let grow = f + (f * std::f32::consts::PI).sin() * 0.16;
            let m = (s as f32 * grow) as i32;
            a.cv.round(R::new(b.x + (s - m) / 2, b.y + (s - m) / 2, m, m), a.p(4.0), t.accent);
            if f > 0.5 { let i = a.p(14.0 * ((f - 0.5) * 2.0)); if i > 2 { a.cv.icon_w(ic::CHECK, b.x + (s - i) / 2, b.y + (s - i) / 2, i, t.on_accent, 2.6 * 18.0 / 14.0); } }
        }
        let names = a.cv.wrap(F::Semi, label, pw, 2);
        a.cv.hush += 1;
        for (i, l) in names.iter().enumerate() { a.cv.text(F::Semi, R::new(lx, y + g * i as i32, pw, g), t.ink, l); }
        let g = g * names.len() as i32;
        let h = g + a.para(lx, y + g, pw, under, F::Body, t.muted, 1.4);
        a.cv.hush -= 1;
        a.boxes.push((Act::Setup(act), [self.desktop, self.menus, self.data][n]));
        a.labels.push((Act::Setup(act), label.to_string()));
        a.hit(R::new(x, y, w, h), Act::Setup(act));
        a.reads(label);
        // What it means comes after it, below: words on the box itself would be its name.
        a.cv.aloud(R::new(x, y + h + 1, w, 1), Role::Text, under);
        h + a.p(13.0)
    }
    /// The one button that goes on: it glows under the mouse, and a light passes over it now and then.
    fn main_button(&mut self, right: i32, y: i32, label: &str, act: Act) -> i32 {
        let t = self.a.t();
        let (h, w) = (self.a.p(40.0), self.a.cv.width(F::Bold, label) + self.a.p(46.0));
        let r = R::new(right - w, y, w, h);
        let (cx, cy) = (r.x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
        let wide = self.a.p(78.0) as f32;
        scene::glow(&mut self.a.cv, cx, cy, wide * 1.15, t.accent, 0.14 + 0.30 * self.warm + if self.motion { 0.05 * (self.now * 2.0).sin() } else { 0.0 });
        let rad = self.a.p(8.0);
        self.a.cv.round(r, rad, blend(0xffffff, t.accent, (self.warm * 34.0) as u32));
        let g = (self.now - self.from) % 4.2 - 1.0;
        if self.motion && (0.0..0.8).contains(&g) {
            let (at, half, edge) = (r.x as f32 - h as f32 + (w as f32 + 2.0 * h as f32) * g / 0.8, self.a.p(16.0) as f32, self.a.p(3.0));
            for x in r.x + edge..r.right() - edge {
                let d = 1.0 - ((x as f32 - at) / half).abs();
                if d > 0.0 { let col = R::new(x, r.y + 1, 1, r.h - 2); let keep = self.a.cv.grab(col); self.a.cv.fill(col, 0xffffff); self.a.cv.veil(keep, (d * 80.0) as u32); }
            }
        }
        self.a.cv.text_c(F::Bold, r, t.on_accent, label);
        self.a.labels.push((act, label.to_string()));
        self.a.hit(r, act);
        self.a.reads(label);
        r.x
    }
    fn render(&mut self) {
        let t = self.a.t();
        self.a.hits.clear();
        self.a.labels.clear();
        self.a.boxes.clear();
        self.a.cv.heard.clear();
        self.a.cv.hush = 0;
        let full = self.a.cv.full();
        let px = self.a.p(PANE);
        let since = if self.motion { self.now - self.from } else { 9.0 };
        let now = if self.motion { self.now } else { 4.0 };
        let show = match (self.screen, self.mode) {
            (Screen::Ask, Mode::Install) => Show::Wait,
            (Screen::Ask, Mode::Remove) => Show::Whole,
            (Screen::Work, Mode::Install) => Show::Write(self.shown),
            // What was written is taken back, the last stroke first.
            (Screen::Work, Mode::Remove) => Show::Write(0.999 * (1.0 - self.shown)),
            (Screen::Done, Mode::Install) => Show::Cut,
            (Screen::Done, Mode::Remove) => Show::Set,
            (Screen::Failed, _) => Show::Haze,
        };
        scene::draw(&mut self.a.cv, t, &mut self.glyph, show, now, since, self.look);
        let main = R::new(px, 0, full.w - px, full.h);
        self.a.cv.fill(main, t.surface);
        // The wind carries some of it over the words' side, faintly.
        scene::petals(&mut self.a.cv, t, main, now, 9, 0.16 * clamp(now - 0.5));
        let line = self.a.p(1.0).max(1);
        self.a.cv.fill(R::new(px, 0, line, full.h), t.line);

        let (bw, bh) = (self.a.p(46.0), self.a.p(36.0));
        for (i, (act, path)) in [(Act::Min, ic::MIN), (Act::Close, ic::CLOSE)].into_iter().enumerate() {
            if act == Act::Close && self.screen == Screen::Work { continue; }
            let r = R::new(full.w - bw * (2 - i as i32), 0, bw, bh);
            let hot = self.a.hot(act);
            if hot { self.a.cv.fill(r, if act == Act::Close { 0xc42b1c } else { blend(t.ink, t.surface, 28) }); }
            let s = self.a.p(15.0);
            self.a.cv.icon_w(path, r.x + (r.w - s) / 2, r.y + (r.h - s) / 2, s, if hot && act == Act::Close { 0xffffff } else { t.ink }, 1.5);
            self.a.hit(r, act);
        }
        let keep = self.a.cv.grab(R::new(px + line, bh, main.w - line, full.h - bh));
        let pad = self.a.p(34.0);
        let (x, w) = (px + pad, main.w - pad * 2);
        let mut y = self.a.p(58.0);
        let newer = self.had.as_ref().is_some_and(|v| v != VERSION && !v.is_empty());
        // Over an older Shimatsu this is an update, and every page says so.
        let update = self.had.as_deref().is_some_and(older);
        let title = match (self.screen, self.mode) {
            (Screen::Ask, Mode::Install) if update => tr("Update Shimatsu").into(),
            (Screen::Ask, Mode::Install) if newer => fill("Shimatsu {old} to {new}||two versions", &[("old", &self.had.clone().unwrap_or_default()), ("new", &VERSION)]),
            (Screen::Ask, Mode::Install) if self.had.is_some() => tr("Install Shimatsu again").into(),
            (Screen::Ask, Mode::Install) => tr("Install Shimatsu").into(),
            (Screen::Ask, Mode::Remove) => tr("Remove Shimatsu").into(),
            (Screen::Work, Mode::Install) if update => tr("Updating Shimatsu").into(),
            (Screen::Work, Mode::Install) => tr("Installing Shimatsu").into(),
            (Screen::Work, Mode::Remove) => tr("Removing Shimatsu").into(),
            (Screen::Done, Mode::Install) if update => tr("Shimatsu is updated").into(),
            (Screen::Done, Mode::Install) => tr("Shimatsu is installed").into(),
            (Screen::Done, Mode::Remove) => tr("Shimatsu is removed").into(),
            (Screen::Failed, _) => tr("That didn't work").into(),
        };
        let th = self.a.p(34.0);
        let dx = self.slide(0);
        self.a.cv.text(F::Title, R::new(x + dx, y, w, th), t.ink, &title);
        // A stroke under the title, drawn as it comes in.
        let uw = (self.a.p(54.0) as f32 * if self.motion { ease((since - 0.12) / 0.6) } else { 1.0 }) as i32;
        let (uy, uh) = (y + self.a.p(37.0), self.a.p(3.0));
        if uw > uh { self.a.cv.round(R::new(x, uy, uw, uh), uh / 2, t.accent); }
        y += self.a.p(58.0);
        let (say, gap) = (self.slide(1), self.a.p(22.0));
        match (self.screen, self.mode) {
            (Screen::Ask, Mode::Install) if update => {
                let s = fill("Shimatsu {old} is installed. This updates it to {new}. Your settings, the box and your watched lists stay as they are. Windows asks once for an administrator's OK.", &[("old", &self.had.clone().unwrap_or_default()), ("new", &VERSION)]);
                y += self.a.para(x + say, y, w, &s, F::Say, t.ink, 1.5) + gap;
                let (d, m) = (self.slide(2), self.slide(3));
                y += self.choice(x + d, y, w, 0, tr("A shortcut on the desktop"), tr("The Start menu always gets one."), DESKTOP);
                self.choice(x + m, y, w, 1, tr("Entries in File Explorer's right-click menu"), tr("“Install with Shimatsu” on setups, “Remove with Shimatsu” on shortcuts. On Windows 11 they're under “Show more options”."), MENU);
            }
            (Screen::Ask, Mode::Install) => {
                y += self.a.para(x + say, y, w, tr("Removes programs and what they leave behind. It goes into Program Files, so Windows asks once for an administrator's OK. Nothing of it runs in the background unless you turn that on."), F::Say, t.ink, 1.5) + gap;
                let (d, m) = (self.slide(2), self.slide(3));
                y += self.choice(x + d, y, w, 0, tr("A shortcut on the desktop"), tr("The Start menu always gets one."), DESKTOP);
                self.choice(x + m, y, w, 1, tr("Entries in File Explorer's right-click menu"), tr("“Install with Shimatsu” on setups, “Remove with Shimatsu” on shortcuts. On Windows 11 they're under “Show more options”."), MENU);
            }
            (Screen::Ask, Mode::Remove) => {
                y += self.a.para(x + say, y, w, tr("The program, its shortcuts and its entries in the right-click menu go. Windows asks for an administrator's OK."), F::Say, t.ink, 1.5) + gap;
                let d = self.slide(2);
                self.choice(x + d, y, w, 2, tr("Also empty the box"), tr("This permanently empties the box, including items others removed on this PC. Settings and watched lists stay. Leave this off to keep Undo available if you install Shimatsu again."), DATA);
            }
            (Screen::Work, m) => {
                let steps = if m == Mode::Install { [tr("Copy the program"), tr("Make the shortcuts"), tr("Add to the right-click menu"), tr("Add to Installed apps")] } else { [if self.data { tr("Empty the box") } else { tr("Close Shimatsu") }, tr("Take away shortcuts and menu entries"), tr("Remove the program"), tr("Take it out of Installed apps")] };
                y += self.a.p(4.0);
                let (bh, br) = (self.a.p(6.0), self.a.p(3.0));
                self.a.cv.round(R::new(x, y, w, bh), br, t.line);
                let part = R::new(x, y, (w as f32 * self.shown) as i32, bh);
                if part.w > bh {
                    let gr = self.a.p(22.0) as f32;
                    scene::glow(&mut self.a.cv, part.right() as f32 - br as f32, y as f32 + br as f32, gr, t.accent, 0.5 + if self.motion { 0.2 * (now * 5.0).sin() } else { 0.0 });
                    self.a.cv.round(part, br, t.accent);
                }
                y += self.a.p(30.0);
                for (i, s) in steps.into_iter().enumerate() {
                    let (s18, g, in32) = (self.a.p(18.0), self.a.p(24.0), self.a.p(32.0) + self.slide(i as i32 + 1));
                    let (cx, cy) = (x + s18 / 2, y + g / 2);
                    let f = self.shown * 4.0 - i as f32;
                    if f >= 1.0 {
                        // The tick pops in, with a ring.
                        let p = if self.motion { clamp((f - 1.0) * 5.0) } else { 1.0 };
                        let p = if i == 3 { 1.0 } else { p };
                        let n = (s18 as f32 * (p + (p * std::f32::consts::PI).sin() * 0.35)) as i32;
                        if n > 2 { self.a.cv.icon_w(ic::CHECK, cx - n / 2, cy - n / 2, n, t.ok, 2.2); }
                    } else {
                        let on = f > 0.0 || i == 0;
                        let pulse = if on && self.motion { 0.5 + 0.5 * (now * 5.0).sin() } else { 0.0 };
                        if on { scene::glow(&mut self.a.cv, cx as f32, cy as f32, s18 as f32, t.accent, 0.25 + 0.4 * pulse); }
                        let n = self.a.p(if on { 7.0 + 2.0 * pulse } else { 5.0 });
                        self.a.cv.round(R::new(cx - n / 2, cy - n / 2, n, n), n / 2, if on { t.accent } else { t.line_strong });
                    }
                    let now_on = f > 0.0 && f < 1.0 || i == 0 && f <= 0.0;
                    self.a.cv.text(if now_on { F::Semi } else { F::Body }, R::new(x + in32, y, w - in32, g), if f > 0.0 || i == 0 { t.ink } else { t.muted }, s);
                    y += self.a.p(34.0);
                }
            }
            (Screen::Done, Mode::Install) => { self.a.para(x + say, y, w, tr("You find it in the Start menu. To remove it later, use Windows' Installed apps or Shimatsu's own list."), F::Say, t.ink, 1.5); }
            (Screen::Done, Mode::Remove) => {
                let s = if !self.said.is_empty() { self.said.clone() } else if self.data { tr("The box is empty. Settings and watched lists are kept. Windows clears away one last file at the next restart.").into() } else { tr("Your settings and the box are still there, in case you install it again. Windows clears away one last file at the next restart.").into() };
                self.a.para(x + say, y, w, &s, F::Say, t.ink, 1.5);
            }
            (Screen::Failed, _) => { let s = self.said.clone(); self.a.para(x + say, y, w, &s, F::Say, t.ink, 1.5); }
        }
        let by = full.h - self.a.p(28.0 + 40.0);
        let go = match (self.mode, self.had.is_some()) { (Mode::Remove, _) => tr("Remove||button, removes Shimatsu itself"), (_, true) if update => tr("Update||button"), (_, true) if newer => tr("Install||button"), (_, true) => tr("Install again"), _ => tr("Install||button") };
        let (plain, main_one) = match (self.screen, self.mode) {
            (Screen::Ask, _) => (Some(tr("Cancel")), Some((go, Act::Setup(GO)))),
            (Screen::Work, _) => (None, None),
            (Screen::Done, Mode::Install) => (Some(tr("Close||button")), Some((tr("Open Shimatsu"), Act::Setup(OPEN)))),
            (Screen::Done, Mode::Remove) => (None, Some((tr("Close||button"), Act::Close))),
            (Screen::Failed, _) => (Some(tr("Close||button")), Some((tr("Try again"), Act::Setup(GO)))),
        };
        let vh = self.a.p(40.0);
        self.a.cv.text(F::Small, R::new(x, by, w / 2, vh), t.muted, &fill("Version {version}", &[("version", &VERSION)]));
        if let Some((label, act)) = main_one {
            let left = self.main_button(x + w, by, label, act);
            if let Some(p) = plain { let pw = self.a.button_w(false, false, false, p); let (gx, up) = (self.a.p(12.0), self.a.p(2.0)); self.a.button(left - gx - pw, by + up, false, false, None, p, Act::Close); }
        }
        // All of it fades in as it comes.
        let f = if self.motion { ease(since / 0.45) } else { 1.0 };
        if f < 0.99 { self.a.cv.veil(keep, (f * 255.0) as u32); }
        // Where the keyboard is.
        if let Some((r, _)) = self.at.and_then(|i| self.a.hits.get(i)).copied() {
            let (o, e) = (self.a.p(4.0), self.a.p(2.0).max(1));
            let r = r.inset(-o);
            for s in [R::new(r.x, r.y, r.w, e), R::new(r.x, r.bottom() - e, r.w, e), R::new(r.x, r.y, e, r.h), R::new(r.right() - e, r.y, e, r.h)] { self.a.cv.fill(s, t.ink); }
        }
    }
}

impl Setup {
    /// The window in words, for screen readers.
    fn describe(&mut self) -> access::Tree {
        self.a.cv.listen = true;
        self.render();
        self.as_drawn()
    }
    /// The same, right after it was drawn.
    fn as_drawn(&mut self) -> access::Tree {
        if !self.a.cv.listen { return self.describe(); }
        let mut t = self.a.compose("Shimatsu");
        if let Some(i) = self.at.and_then(|i| self.a.hits.get(i)).and_then(|h| self.a.told_as(h.1)) { t.focus = t.nodes.iter().position(|n| n.id == i).unwrap_or(0); }
        // Each page once, and each step of the work.
        let words = |deep: bool| t.nodes.iter().filter(|n| matches!(n.role, Role::Heading(_)) || deep && n.role == Role::Text).map(|n| n.name.as_str()).collect::<Vec<_>>().join(". ");
        let step = ((self.shown * 4.0) as usize).min(3);
        t.news = (access::id((format!("{:?}", self.screen), if self.screen == Screen::Work { step } else { 0 })), if self.screen == Screen::Work { let head = words(false); let now = t.nodes.iter().filter(|n| n.role == Role::Text).nth(step).map_or("", |n| n.name.as_str()); if step == 0 { format!("{head}. {now}") } else { now.into() } } else { words(true) });
        t
    }
    /// What a screen reader asked, as a click there: what is to be done, if anything.
    fn told(&mut self, what: usize, id: u64) -> Option<Act> {
        self.describe();
        let (a, _) = self.a.meant(id)?;
        match what {
            access::PRESS | access::TICK => { self.at = None; let (x, y) = self.a.place_for(a)?; let on = self.a.at(x, y); if matches!(a, Act::Setup(DESKTOP | MENU | DATA)) { self.at = self.a.hits.iter().position(|h| h.1 == a); } on.filter(|on| *on == a) }
            access::FOCUS => { self.at = self.a.hits.iter().position(|h| h.1 == a); None }
            _ => None,
        }
    }
}

thread_local! {
    static SETUP: RefCell<Option<Setup>> = const { RefCell::new(None) };
    static RESULT: RefCell<Option<mpsc::Receiver<Option<u32>>>> = const { RefCell::new(None) };
}
fn with<T>(f: impl FnOnce(&mut Setup) -> T) -> Option<T> { SETUP.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f))) }
fn xy(l: LPARAM) -> (i32, i32) { (l as i16 as i32, (l >> 16) as i16 as i32) }

/// Starts the administrator's part on a thread of its own, because Windows' question blocks it.
fn begin(h: HWND, s: &mut Setup) {
    if s.mode == Mode::Remove && !plain_data() { s.finish(Some(UNSAFE_PATH)); return; }
    RAN.fetch_or(tray::runs(), std::sync::atomic::Ordering::Relaxed);
    let to = h as usize;
    let args = match s.mode { Mode::Install => format!("--install {to} {} {}", s.desktop as u8, s.menus as u8), Mode::Remove => format!("--remove {to} {}", s.data as u8) };
    (s.step, s.shown, s.end) = (0, 0.0, None);
    s.go(Screen::Work);
    s.said.clear();
    s.person = if s.mode != Mode::Remove || !reg::raised() { None } else if s.data { installed().and_then(|e| as_person(&e, &format!("{FORGET} {to}"))) } else { std::env::current_exe().ok().and_then(|e| as_person(&e, &format!("{LEAVE} {to}"))) };
    let (tx, rx) = mpsc::channel();
    RESULT.with(|r| *r.borrow_mut() = Some(rx));
    std::thread::spawn(move || { let _ = tx.send(as_admin(&args)); unsafe { PostMessageW(to as HWND, WM_END, 0, 0); } });
}
unsafe fn act(h: HWND, a: Act) {
    match a {
        Act::Min => { ShowWindow(h, SW_MINIMIZE); }
        Act::Close => { PostMessageW(h, WM_CLOSE, 0, 0); }
        Act::Setup(GO) => { with(|s| begin(h, s)); }
        Act::Setup(OPEN) => {
            // Setup may have been started as administrator. Shimatsu itself never is.
            if let Some(e) = installed() { if reg::raised() { std::mem::forget(as_person(&e, "")); } else { let _ = std::process::Command::new(e).spawn(); } }
            PostMessageW(h, WM_CLOSE, 0, 0);
        }
        Act::Setup(n) => { with(|s| match n { DESKTOP => s.desktop ^= true, MENU => s.menus ^= true, _ => s.data ^= true }); }
        _ => {}
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_GETOBJECT => return access::ask(h, wp, lp).unwrap_or_else(|| DefWindowProcW(h, m, wp, lp)),
        access::WM_ACCESS => {
            if wp != access::LOOK && access::takes_clicks(h) {
                if let Some(Some(a)) = with(|s| s.told(wp, lp as u64)) { act(h, a); }
                InvalidateRect(h, null(), 0);
            }
            access::looked(with(|s| s.describe()));
            return 0;
        }
        WM_SETFOCUS => access::front(),
        WM_NCCALCSIZE if wp != 0 => return 0, // no border of Windows' own, but its shadow and corners stay
        WM_NCHITTEST => {
            let mut p = POINT { x: xy(lp).0, y: xy(lp).1 };
            ScreenToClient(h, &mut p);
            return if with(|s| s.a.hits.iter().any(|b| b.0.has(p.x, p.y))) == Some(false) { HTCAPTION } else { HTCLIENT } as isize;
        }
        WM_MOUSEMOVE => {
            let p = xy(lp);
            with(|s| { s.a.mouse_move(p.0, p.1); s.mouse = (p.0 as f32 / s.a.cv.w as f32 * 2.0 - 1.0, p.1 as f32 / s.a.cv.h as f32 * 2.0 - 1.0); });
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
        }
        WM_MOUSELEAVE => { with(|s| { s.a.mouse_move(-1, -1); s.mouse = (0.0, 0.0); }); }
        WM_LBUTTONDOWN => { SetCapture(h); let p = xy(lp); with(|s| { s.at = None; s.a.press = s.a.at(p.0, p.1); }); }
        WM_LBUTTONUP => {
            ReleaseCapture();
            let p = xy(lp);
            if let Some(Some(a)) = with(|s| { let on = s.a.at(p.0, p.1); s.a.press.take().filter(|a| on == Some(*a)) }) { act(h, a); }
        }
        WM_KEYDOWN => {
            let back = GetKeyState(VK_SHIFT as i32) < 0;
            let a = with(|s| {
                let n = s.a.hits.len();
                match wp as u16 {
                    VK_TAB if n > 0 => { s.at = Some(match s.at { None => if back { n - 1 } else { 2.min(n - 1) }, Some(i) => (i + if back { n - 1 } else { 1 }) % n }); None }
                    VK_RETURN | VK_SPACE if s.at.is_some() => s.at.and_then(|i| s.a.hits.get(i)).map(|b| b.1),
                    // Enter takes the main button, except where that removes something.
                    VK_RETURN => match (s.screen, s.mode) { (Screen::Ask, Mode::Install) | (Screen::Failed, _) => Some(Act::Setup(GO)), (Screen::Done, Mode::Install) => Some(Act::Setup(OPEN)), (Screen::Done, _) => Some(Act::Close), _ => None },
                    VK_ESCAPE => Some(Act::Close),
                    _ => None,
                }
            });
            if let Some(Some(a)) = a { act(h, a); }
        }
        WM_STEP => { with(|s| if s.screen == Screen::Work { s.step = wp.min(4).max(s.step); }); }
        WM_END => {
            let code = RESULT.with(|r| r.borrow_mut().take()).and_then(|r| r.try_recv().ok()).flatten();
            after();
            with(|s| {
                // Believe the files, not only the number.
                let code = if code == Some(DONE) && is_installed() != (s.mode == Mode::Install) { Some(99) } else { code };
                s.end = Some(code);
            });
            SetForegroundWindow(h);
        }
        WM_DPICHANGED => {
            let scale = fitting(h, (wp & 0xffff) as f32 / 96.0);
            let size = with(|s| { s.a.cv.set_scale(scale); let (w, t) = (s.a.cv.px(W), s.a.cv.px(H)); s.a.cv.resize(w, t); (w, t) });
            let r = &*(lp as *const RECT);
            if let Some((w, t)) = size { SetWindowPos(h, null_mut(), r.left, r.top, w, t, SWP_NOZORDER | SWP_NOACTIVATE); }
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            with(|s| { s.a.cv.listen = access::on(); s.render(); BitBlt(dc, 0, 0, s.a.cv.w, s.a.cv.h, s.a.cv.dc, 0, 0, SRCCOPY); });
            EndPaint(h, &ps);
            access::drawn(|| with(|s| s.as_drawn()));
            return 0;
        }
        // Not while files are being changed.
        WM_CLOSE if with(|s| s.screen == Screen::Work) == Some(true) => return 0,
        WM_DESTROY => { access::close(h); PostQuitMessage(0); return 0; }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    InvalidateRect(h, null(), 0);
    0
}
/// The scaling to draw at: Windows' own, unless the window wouldn't fit the screen then.
unsafe fn fitting(h: HWND, scale: f32) -> f32 {
    let mut m: MONITORINFO = std::mem::zeroed();
    m.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY), &mut m) == 0 { return scale; }
    let r = m.rcWork;
    scale.min((r.right - r.left) as f32 / W).min((r.bottom - r.top) as f32 / H).max(0.5)
}

/// `still`: the person turned animations off in Shimatsu's settings.
pub fn run(mode: Mode, quiet: bool, theme: usize, still: Option<()>) -> i32 {
    let had = is_installed();
    let (desktop, menus) = (!had || links()[1].as_ref().is_some_and(|l| l.exists()), !had || key_there(MENUS[0].0));
    if quiet {
        if mode == Mode::Remove && !plain_data() { return UNSAFE_PATH as i32; }
        RAN.store(tray::runs(), std::sync::atomic::Ordering::Relaxed);
        let c = as_admin(&if mode == Mode::Install { format!("--install 0 {} {}", desktop as u8, menus as u8) } else { "--remove 0 0".into() });
        after();
        if c == Some(DONE) && mode == Mode::Remove { forget_problems(); }
        return c.map_or(1, |c| c as i32);
    }
    // One setup window is enough: a second start brings the first forward.
    let turn = crate::turn::wait("Local\\Shimatsu.SetupWindow", 2000);
    unsafe { let h = FindWindowW(w!("ShimatsuSetup"), null()); if !h.is_null() { if IsIconic(h) != 0 { ShowWindow(h, SW_RESTORE); } SetForegroundWindow(h); return 0; } }
    unsafe {
        let mut s = Setup::new(mode, fitting(null_mut(), GetDpiForSystem() as f32 / 96.0), theme);
        (s.had, s.desktop, s.menus) = (had.then(version_there), desktop, menus);
        s.ticks = [desktop as u8 as f32, menus as u8 as f32, 0.0];
        let mut anim = 1;
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut anim as *mut _ as *mut _, 0);
        s.motion = anim != 0 && still.is_none();
        let (cw, ch) = (s.a.cv.w, s.a.cv.h);
        let inst = GetModuleHandleW(null());
        let (big, small) = crate::app_icons();
        let wc = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: inst, hIcon: big, hIconSm: small, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: w!("ShimatsuSetup"), ..std::mem::zeroed() };
        RegisterClassExW(&wc);
        let mut work: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut _ as *mut _, 0);
        let (x, y) = ((work.left + work.right - cw) / 2, (work.top + work.bottom - ch) / 2);
        let dark = THEMES[theme].dark as i32;
        SETUP.with(|c| *c.borrow_mut() = Some(s));
        let h = CreateWindowExW(0, w!("ShimatsuSetup"), wide(tr("Shimatsu Setup")).as_ptr(), WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX, x, y, cw, ch, null_mut(), null_mut(), inst, null());
        if h.is_null() { return 1; }
        DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, &dark as *const _ as *const _, 4);
        ChangeWindowMessageFilterEx(h, WM_STEP, MSGFLT_ALLOW, null_mut());
        SetWindowPos(h, null_mut(), x, y, cw, ch, SWP_NOZORDER | SWP_FRAMECHANGED);
        ShowWindow(h, SW_SHOWNORMAL);
        SetForegroundWindow(h);
        drop(turn);
        let mut msg: MSG = std::mem::zeroed();
        let mut last = Instant::now();
        loop {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT { return 0; }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            // Out of sight, or asked not to move things: wait for a message instead of drawing.
            let quiet = with(|s| { if !s.motion { s.tick(0.0); } !s.motion }).unwrap_or(false);
            if IsIconic(h) != 0 || quiet { if quiet { InvalidateRect(h, null(), 0); UpdateWindow(h); } WaitMessage(); last = Instant::now(); continue; }
            // Every refresh of the screen in front, about 30 a second behind other windows.
            let gap = if GetForegroundWindow() == h { 0.0 } else { 0.032 };
            loop { if DwmFlush() != 0 { std::thread::sleep(Duration::from_millis(15)); } if last.elapsed().as_secs_f32() >= gap || PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE) != 0 { break; } }
            let dt = last.elapsed().as_secs_f32().min(0.05);
            last = Instant::now();
            with(|s| s.tick(dt));
            InvalidateRect(h, null(), 0);
            UpdateWindow(h);
        }
    }
}

/// The whole of an installation as pictures, 30 a second, to look at without installing anything.
pub fn film(dir: &Path) {
    let mut s = Setup::new(Mode::Install, 1.25, 0);
    let mut n = 0;
    let mut go = |s: &mut Setup, secs: f32| for _ in 0..(secs * 30.0) as usize { s.tick(1.0 / 30.0); s.render(); s.a.cv.png(&dir.join(format!("{n:04}.png"))); n += 1; };
    s.mouse = (-0.5, 0.3);
    go(&mut s, 2.6);
    let (x, y) = s.a.spot(Act::Setup(GO)).unwrap_or((0, 0));
    s.a.mouse_move(x, y);
    s.mouse = (0.7, 0.8);
    go(&mut s, 0.7);
    s.go(Screen::Work);
    for i in 1..=4 { s.step = i; go(&mut s, 0.55); }
    s.end = Some(Some(DONE));
    s.mouse = (0.0, 0.0);
    go(&mut s, 5.0);
}
/// Every screen at telling moments, for checking by eye. Says how long a picture took to draw.
pub fn shots(dir: &Path) {
    let (mut n, mut spent) = (0, 0.0);
    let mut snap = |s: &mut Setup, name: &str| { let t = Instant::now(); s.render(); spent += t.elapsed().as_secs_f64() * 1000.0; n += 1; s.a.cv.png(&dir.join(format!("setup-{name}.png"))); };
    for i in 0..THEMES.len() {
        let id = THEMES[i].id;
        let mut s = Setup::new(Mode::Install, 1.5, i);
        s.now = 3.2;
        snap(&mut s, &format!("ask-{id}"));
        s.go(Screen::Done);
        s.now += 4.0;
        snap(&mut s, &format!("done-{id}"));
    }
    let mut s = Setup::new(Mode::Install, 1.5, 0);
    for (k, t) in [0.15f32, 0.5, 1.0].into_iter().enumerate() { s.now = t; snap(&mut s, &format!("open-{k}")); }
    s.now = 3.0;
    s.go(Screen::Work);
    for (k, f) in [0.08f32, 0.3, 0.52, 0.74, 0.93].into_iter().enumerate() { s.now += 0.5; (s.shown, s.step) = (f, (f * 4.0) as usize); snap(&mut s, &format!("work-{k}")); }
    s.go(Screen::Done);
    let from = s.now;
    for (k, t) in [0.30f32, 0.38, 0.46, 0.6, 0.85, 1.3, 2.0].into_iter().enumerate() { s.now = from + t; snap(&mut s, &format!("cut-{k}")); }
    let mut s = Setup::new(Mode::Install, 1.5, 0);
    (s.now, s.said) = (3.0, explain(Some(BUSY), Mode::Install).into());
    s.go(Screen::Failed);
    s.now += 2.0;
    snap(&mut s, "failed");
    let mut s = Setup::new(Mode::Remove, 1.5, 0);
    (s.now, s.at) = (3.0, Some(2));
    snap(&mut s, "remove-ask");
    s.go(Screen::Work);
    (s.now, s.shown) = (s.now + 1.0, 0.45);
    snap(&mut s, "remove-work");
    s.go(Screen::Done);
    s.now += 0.9;
    snap(&mut s, "remove-set");
    s.now += 3.0;
    snap(&mut s, "remove-done");
    println!("setup: {n} pictures, {:.1} ms each", spent / n as f64);
}

/// The first page of the setup, or the question before it removes Shimatsu, as a picture.
#[cfg(test)]
pub fn one_shot(remove: bool, file: &std::path::Path) {
    let mut s = Setup::new(if remove { Mode::Remove } else { Mode::Install }, 1.0, 0);
    s.motion = false;
    s.go(Screen::Ask);
    s.render();
    s.a.cv.png(file);
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_an_older_install_is_an_update() {
        use super::{older, VERSION};
        assert!(older("0.9.0") && older("1.2.9"));
        assert!(!older(VERSION) && !older("") && !older("99.0.0"));
    }

    use super::*;
    fn temp(name: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("shimatsu {name} {}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); d }
    fn ping() -> PathBuf { folder(CSIDL_SYSTEM).unwrap().join("PING.EXE") }

    /// The problem log is taken out, and nothing a link points to.
    #[test]
    fn the_problem_log_goes_and_nothing_else() {
        use std::{fs, os::windows::fs::OpenOptionsExt};
        const OURS: [&str; 3] = ["problems.txt", "problems.tmp", "open.txt"];
        let top = std::env::temp_dir().join(format!("shimatsu-log-test-{}", std::process::id()));
        let link = |at: &Path, to: &Path| assert!(std::os::windows::process::CommandExt::creation_flags(&mut std::process::Command::new("cmd"), 0x0800_0000).args(["/c", "mklink", "/J"]).arg(at).arg(to).output().unwrap().status.success());
        let fill = |d: &Path| { fs::create_dir_all(d).unwrap(); for f in OURS { fs::write(d.join(f), "x").unwrap(); } };
        let all = |d: &Path| OURS.iter().all(|f| d.join(f).is_file());
        // The plain case: the folder goes, and the one around it only if it's empty.
        let a = top.join("a");
        fill(&a.join("Problems"));
        fs::write(a.join("settings.txt"), "x").unwrap();
        assert!(take_out(&a.join("Problems"), &OURS) && !a.join("Problems").exists() && a.join("settings.txt").is_file());
        assert!(take_out(&a.join("Problems"), &OURS), "nothing there is fine");
        // Something of someone else's in it stays, with the folder.
        fill(&a.join("Problems"));
        fs::write(a.join("Problems").join("mine.txt"), "x").unwrap();
        assert!(take_out(&a.join("Problems"), &OURS) && a.join("Problems").join("mine.txt").is_file());
        // A held file: said, and it goes once it's free.
        fill(&a.join("Problems"));
        let held = fs::OpenOptions::new().read(true).share_mode(1).open(a.join("Problems").join("problems.txt")).unwrap();
        assert!(!take_out(&a.join("Problems"), &OURS));
        drop(held);
        assert!(take_out(&a.join("Problems"), &OURS));
        // As administrator links are never followed: not as the folder, and not higher up.
        let out = top.join("out");
        fill(&out.join("Problems"));
        link(&top.join("b"), &out);
        fs::create_dir_all(top.join("c")).unwrap();
        link(&top.join("c").join("Problems"), &out.join("Problems"));
        for d in [top.join("b").join("Problems"), top.join("c").join("Problems")] { for admin in [false, true] { assert!(!take_out_as(&d, &OURS, admin) && all(&out.join("Problems")), "{d:?}"); } }
        let _ = fs::remove_dir(top.join("b"));
        let _ = fs::remove_dir(top.join("c").join("Problems"));
        let _ = fs::remove_dir_all(&top);
    }
    #[test]
    fn setup_is_known_by_name_or_argument() {
        let m = |a: &[&str], exe: &str| mode(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>(), Path::new(exe));
        assert_eq!(m(&[], r"C:\x\Shimatsu-Setup (1).exe"), Some(Mode::Install));
        assert_eq!(m(&["--setup"], r"C:\x\shimatsu.exe"), Some(Mode::Install));
        assert_eq!(m(&["--uninstall"], r"C:\x\shimatsu.exe"), Some(Mode::Remove));
        assert_eq!(m(&[], r"C:\setup\shimatsu.exe"), None, "only the file's own name counts");
    }
    /// A screen reader hears the page, its boxes and the steps, and its press is a click: none while the work goes on.
    #[test]
    fn a_reader_is_told_and_presses_like_the_mouse() {
        for mode in [Mode::Install, Mode::Remove] {
            let mut s = Setup::new(mode, 1.0, 0);
            s.motion = false;
            s.go(Screen::Ask);
            let t = s.describe();
            assert!(t.nodes.iter().any(|n| matches!(n.role, Role::Heading(_))) && t.nodes.iter().any(|n| n.role == Role::Text) && !t.news.1.is_empty());
            let boxes: Vec<_> = t.nodes.iter().filter(|n| n.role == Role::Switch).cloned().collect();
            assert!(!boxes.is_empty() && boxes.iter().all(|b| b.on.is_some() && !b.name.is_empty()));
            for b in &boxes { let Some(Act::Setup(n)) = s.told(access::TICK, b.id) else { panic!() }; assert!([DESKTOP, MENU, DATA].contains(&n)); assert_eq!(b.on, Some([s.desktop, s.menus, s.data][(n - DESKTOP) as usize]), "only the click changes it"); }
            let go = s.a.told_as(Act::Setup(GO)).unwrap();
            assert_eq!(s.told(access::PRESS, go), Some(Act::Setup(GO)));
            assert_eq!(s.told(access::PRESS, 12345), None);
            s.go(Screen::Work);
            for id in boxes.iter().map(|b| b.id).chain([go]) { assert_eq!(s.told(access::PRESS, id), None); assert_eq!(s.told(access::TICK, id), None); }
            let first = s.describe().news;
            s.shown = 0.6;
            let later = s.describe().news;
            assert!(first.0 != later.0 && first.1 != later.1 && !later.1.is_empty(), "{first:?} {later:?}");
            s.said = "It couldn't be done.".into();
            s.go(Screen::Failed);
            assert!(s.describe().news.1.contains("It couldn't be done"));
        }
    }
    #[test]
    fn the_drawing_never_runs_ahead_of_the_work() {
        for motion in [true, false] {
            let mut s = Setup::new(Mode::Install, 1.0, 0);
            s.motion = motion;
            s.go(Screen::Work);
            for _ in 0..100 { s.tick(0.05); }
            assert_eq!(s.shown, 0.0, "nothing moves until Windows has said yes");
            s.step = 4;
            for _ in 0..100 { s.tick(0.05); }
            assert!(s.shown < 0.95 && s.screen == Screen::Work, "the cut waits for the end");
            s.end = Some(Some(DONE));
            for _ in 0..100 { s.tick(0.05); }
            assert!(s.screen == Screen::Done && s.said.is_empty());
            for bad in [None, Some(BLOCKED), Some(0xC000_0005)] {
                s.go(Screen::Work);
                (s.step, s.shown, s.end) = (2, 0.4, Some(bad));
                s.tick(0.05);
                assert!(s.screen == Screen::Failed && !s.said.is_empty());
            }
        }
    }
    /// In every language: nothing is cut off, nothing stands on the buttons, and the same can be pressed in the same order.
    #[test]
    fn every_language_has_room_in_the_setup() {
        use crate::words::{set, Lang};
        let codes = [None, Some(COPY), Some(BUSY), Some(BLOCKED), Some(LIST), Some(BOX), Some(UNSAFE_PATH), Some(99)];
        let mut wrong = vec![];
        let mut english: Vec<Vec<Act>> = vec![];
        for l in Lang::ALL.into_iter().chain([Lang::Long]) {
            set(l);
            let mut acts = vec![];
            for (mode, had) in [(Mode::Install, None), (Mode::Install, Some("1.0.0")), (Mode::Install, Some("99.0.0")), (Mode::Install, Some(VERSION)), (Mode::Remove, Some(VERSION))] {
                for screen in [Screen::Ask, Screen::Work, Screen::Done, Screen::Failed] {
                    for (k, code) in codes.iter().enumerate().take(if screen == Screen::Failed { codes.len() } else { 2 }) {
                        let mut s = Setup::new(mode, 1.0, 0);
                        (s.had, s.motion, s.data) = (had.map(String::from), false, k == 1);
                        s.go(screen);
                        if screen == Screen::Failed { s.said = explain(*code, mode).into(); }
                        crate::gfx::drawn();
                        s.render();
                        let low = crate::gfx::DRAWN.with(|c| c.borrow().iter().map(|t| t.0.bottom()).filter(|b| *b < s.a.cv.h - 20).collect::<Vec<_>>());
                        let (cut, on) = crate::gfx::drawn();
                        if !cut.is_empty() || !on.is_empty() { wrong.push(format!("{l:?} {mode:?} {screen:?} {had:?} {k}: cut {cut:?}, on each other {on:?}")); }
                        let by = s.a.cv.h - s.a.p(28.0 + 40.0);
                        // The buttons' own words and the version stand in the middle of their line.
                        if let Some(x) = low.into_iter().find(|b| *b > by && *b < by + 20) { wrong.push(format!("{l:?} {mode:?} {screen:?} {had:?} {k}: {} px over the buttons", x - by)); }
                        let b: Vec<R> = s.a.hits.iter().filter(|h| h.0.y >= by - 4).map(|h| h.0).collect();
                        if b.iter().any(|r| r.x < s.a.p(PANE + 20.0) || r.right() > s.a.cv.w) || b.len() == 2 && b[0].x < b[1].right() && b[1].x < b[0].right() { wrong.push(format!("{l:?} {mode:?} {screen:?}: buttons {:?}", b.iter().map(|r| (r.x, r.w)).collect::<Vec<_>>())); }
                        acts.push(s.a.hits.iter().map(|h| h.1).collect::<Vec<_>>());
                    }
                }
            }
            if l == Lang::En { english = acts; } else { assert_eq!(acts, english, "{l:?}"); }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
    #[test]
    fn knows_its_own_entry() {
        let e = installed().unwrap().to_string_lossy().into_owned();
        assert!(is_me(&format!("\"{e}\" --uninstall")) && is_me(&e.to_uppercase()));
        assert!(!is_me("") && !is_me("\"C:\\Program Files\\Mado\\shimatsu.exe\" --uninstall") && !is_me("msiexec /x {0}"));
    }
    #[test]
    fn makes_a_shortcut() {
        let d = temp("link");
        assert!(link(&d.join("a.lnk"), &ping()));
        let (to, _) = shimatsu_remove::startup::shortcut(&std::fs::read(d.join("a.lnk")).unwrap()).unwrap();
        assert!(to.eq_ignore_ascii_case(&ping().to_string_lossy()), "{to}");
        std::fs::remove_dir_all(d).unwrap();
    }
    /// With a copy of ping.exe standing in for a running Shimatsu.
    #[test]
    fn leaves_the_folder_even_while_running() {
        let (d, aside) = (temp("dir"), temp("aside"));
        let exe = d.join("shimatsu.exe");
        std::fs::copy(ping(), &exe).unwrap();
        std::fs::write(d.join("shimatsu.old5.exe"), "x").unwrap();
        let mut c = std::os::windows::process::CommandExt::creation_flags(&mut std::process::Command::new(&exe), 0x0800_0000).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        assert!(vacate(&d, &aside) && !d.exists());
        c.kill().unwrap();
        c.wait().unwrap();
        std::fs::remove_dir_all(aside).unwrap();
        // Someone else's file keeps the folder.
        let d = temp("dir2");
        std::fs::write(d.join("shimatsu.exe"), "x").unwrap();
        std::fs::write(d.join("notes.txt"), "x").unwrap();
        assert!(vacate(&d, &d) && d.join("notes.txt").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_copy_that_does_not_run_leaves_the_old_one() {
        let d = temp("copy");
        let (me, to) = (d.join("new setup.exe"), d.join("shimatsu.exe"));
        std::fs::write(&me, "new").unwrap();
        std::fs::write(&to, "old").unwrap();
        assert_eq!(copy(&me, &to, |_, _| false), BLOCKED);
        assert_eq!(std::fs::read(&to).unwrap(), b"old");
        assert_eq!(copy(&me, &to, |_, _| true), DONE);
        assert_eq!(std::fs::read(&to).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2, "nothing of it stays behind");
        std::fs::remove_dir_all(d).unwrap();
    }
    /// A power cut or an antivirus stopped an update halfway: the next one works all the same.
    #[test]
    fn what_an_interrupted_update_left_is_no_obstacle() {
        let d = temp("half");
        let (me, to, new) = (d.join("new setup.exe"), d.join("shimatsu.exe"), d.join("shimatsu.new.exe"));
        std::fs::write(&me, "new").unwrap();
        std::fs::write(&new, "ne").unwrap();
        // It stopped between the two names: only the old copy, put aside, is there.
        std::fs::write(d.join("shimatsu.old5.exe"), "old").unwrap();
        assert_eq!(copy(&me, &to, same_bytes), DONE);
        assert_eq!(std::fs::read(&to).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2, "and it's cleaned up");
        // A folder by that name isn't ours: nothing is touched.
        std::fs::create_dir(&new).unwrap();
        std::fs::write(new.join("a.txt"), "x").unwrap();
        std::fs::write(&me, "newer").unwrap();
        assert_eq!(copy(&me, &to, same_bytes), COPY);
        assert!(new.join("a.txt").exists() && std::fs::read(&to).unwrap() == b"new");
        std::fs::remove_dir_all(d).unwrap();
    }
    /// The disk is full, or the setup can't be read to its end.
    #[test]
    fn a_copy_that_stops_halfway_leaves_nothing_behind() {
        let d = temp("stops");
        let (me, to) = (d.join("new setup.exe"), d.join("shimatsu.exe"));
        std::fs::write(&me, "new").unwrap();
        std::fs::write(&to, "old").unwrap();
        let held = std::fs::File::open(&me).unwrap();
        held.lock().unwrap();
        assert_eq!(copy(&me, &to, same_bytes), COPY);
        drop(held);
        assert_eq!(std::fs::read(&to).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_copy_is_compared_to_its_last_byte() {
        let d = temp("bytes");
        let (a, b) = (d.join("a"), d.join("b"));
        let mut v = vec![7u8; 300_000];
        std::fs::write(&a, &v).unwrap();
        std::fs::write(&b, &v).unwrap();
        assert!(same_bytes(&a, &b));
        v[299_999] = 8;
        std::fs::write(&b, &v).unwrap();
        assert!(!same_bytes(&a, &b));
        std::fs::write(&b, &v[..299_999]).unwrap();
        assert!(!same_bytes(&a, &b) && !same_bytes(&a, &d.join("gone")));
        std::fs::remove_dir_all(d).unwrap();
    }
    /// With administrator rights the same file is started again without a question. Nobody may have swapped it.
    #[test]
    fn a_running_setup_can_not_be_swapped_while_it_is_held() {
        let exe = std::env::current_exe().unwrap();
        let aside = exe.with_extension("aside");
        std::fs::rename(&exe, &aside).expect("Windows lets a running file be renamed, so another can take its place");
        std::fs::rename(&aside, &exe).unwrap();
        let (p, h) = shimatsu_remove::run::hold().unwrap();
        assert!(same(&p, &exe) && std::fs::rename(&exe, &aside).is_err());
        assert!(std::os::windows::process::CommandExt::creation_flags(&mut std::process::Command::new(&p), 0x0800_0000).arg("--list").stdout(std::process::Stdio::null()).status().unwrap().success(), "held, it can still be started");
        unsafe { CloseHandle(h); }
    }
    #[test]
    fn the_tray_part_sees_what_became_of_shimatsu() {
        for (born, there, v, want) in [
            ("1.1.0", true, "1.1.0", Now::Same), ("1.1.0", true, "1.0.0", Now::Before), ("1.1.0", true, "1.2.0", Now::Other), ("1.10.0", true, "1.9.3", Now::Other),
            ("1.1.0", false, "", Now::Gone), ("1.1.0", true, "", Now::Same), ("1.1.0", true, "new", Now::Same),
        ] { assert_eq!(now_of(born, there, v), want, "{born} {there} {v}"); }
    }
}
