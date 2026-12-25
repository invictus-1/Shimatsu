// SPDX-License-Identifier: GPL-3.0-only

//! Automatic watching: a small icon in the tray, and behind it `keep`, which sleeps until a program comes. Off until the
//! person turns it on. It starts at sign-in by an ordinary entry that Task Manager shows, has no administrator rights,
//! only reads, and writes only Shimatsu's own lists. A picture of its own window is never drawn, so it needs little memory.
use crate::{problem_list::Problem, problems, setup, wide, words::{count, fill, tr}};
use shimatsu_core::reg;
use shimatsu_list::watch::keep::{self, Said};
use std::{path::PathBuf, process::Command, ptr::{null, null_mut}, sync::{atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed}, Mutex, OnceLock}, thread::JoinHandle, time::{Duration, Instant}};
use windows_sys::{core::w, Win32::{Foundation::*, Graphics::Gdi::*, System::{LibraryLoader::GetModuleHandleW, Registry::*, Threading::CreateMutexW}, UI::{Shell::*, WindowsAndMessaging::*}}};

pub const CLASS: *const u16 = w!("ShimatsuTray");
/// Starts the part that stays. Windows does this at sign-in.
pub const ALWAYS: &str = "--always";
/// Starts its short-lived helper.
pub const LOOK: &str = "--look";
/// Opens the window with a list it made.
pub const NOTED: &str = "--noted";
const RUN: *const u16 = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Where Task Manager notes what it switched off.
const APPROVED: *const u16 = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const NAME: *const u16 = w!("Shimatsu");
const WM_ICON: u32 = WM_APP + 1;
/// Turn off: from the settings, or from the menu here.
const WM_OFF: u32 = WM_APP + 2;
/// The worker has noted something.
const WM_TELL: u32 = WM_APP + 3;
const RETRY: usize = 1;
/// Is the installed Shimatsu still the one this belongs to? Asked once a minute, and before its file is started.
const CHECK: usize = 2;
const OPEN: usize = 1;
const PAUSE: usize = 2;
const OFF: usize = 3;
/// From the settings: go on, if it's paused. Asked twice, it still goes on.
const GO: usize = 4;

// ---- on and off ----

fn line() -> Option<String> { Some(format!("\"{}\" {ALWAYS}", setup::installed()?.to_string_lossy())) }
fn value(key: *const u16, kinds: u32) -> Option<Vec<u8>> {
    let (mut b, mut n) = (vec![0u8; 2048], 2048u32);
    (unsafe { RegGetValueW(HKEY_CURRENT_USER, key, NAME, kinds, null_mut(), b.as_mut_ptr() as _, &mut n) } == 0).then(|| { b.truncate(n as usize); b })
}
fn drop_value(key: *const u16) -> bool { matches!(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME) }, 0 | ERROR_FILE_NOT_FOUND) }
/// Is there an entry at sign-in, and is it ours?
pub fn entered() -> bool {
    let has = value(RUN, RRF_RT_REG_SZ).map(|b| String::from_utf16_lossy(&reg::u16s(&b)).trim_end_matches('\0').to_string());
    has.is_some() && has.map(|h| h.to_lowercase()) == line().map(|l| l.to_lowercase())
}
/// On, and not switched off in Task Manager.
pub fn is_on() -> bool { entered() && value(APPROVED, RRF_RT_REG_BINARY).is_none_or(|b| b.first().is_none_or(|f| f & 1 == 0)) }
/// Only the installed Shimatsu: a portable copy may be gone at the next sign-in.
pub fn possible() -> bool { !reg::raised() && std::env::current_exe().is_ok_and(|e| setup::installed().is_some_and(|i| i.to_string_lossy().eq_ignore_ascii_case(&e.to_string_lossy()))) }
pub fn turn_on() -> bool {
    if !possible() { return false; }
    let Some(l) = line() else { return false };
    let v = wide(&l);
    if unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ, v.as_ptr() as _, v.len() as u32 * 2) } != 0 { return false; }
    drop_value(APPROVED);
    let _ = keep::set_paused(false);
    std::env::current_exe().is_ok_and(|e| Command::new(e).arg(ALWAYS).spawn().is_ok())
}
/// How things stand, for the Settings and Watch pages.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct State { /// This Shimatsu is the installed one.
    pub can: bool, /// It isn't possible because this window has administrator rights.
    pub admin: bool, pub on: bool, /// Windows' own list of what starts has it turned off.
    pub barred: bool, pub paused: bool, pub runs: bool, /// Turning it on or off didn't work just now.
    pub failed: bool }
impl State {
    /// Looked at again: "that didn't work" is said until something changed.
    pub fn after(self, before: State) -> State { State { failed: before.failed && State { failed: true, ..self } == before, ..self } }
    pub fn words(&self) -> &'static str {
        // The installed one watches, but this one can't change that.
        if self.on && !self.can {
            if self.admin { tr("It's on. This Shimatsu was started as administrator, so it can't change that.") } else { tr("It's on, in the installed Shimatsu. Only that one can change it.") }
        }
        else if self.admin { tr("Only when you start one. To choose Always, open Shimatsu without administrator rights.") }
        else if !self.can { tr("Only when you start one. Always needs the installed Shimatsu: a portable one may not be there at the next sign-in.") }
        else if self.failed { tr("Windows didn't let Shimatsu change that. Try again, or look under Startup apps in Windows' Settings.") }
        else if !self.on { if self.barred { tr("Windows' list of startup apps has it turned off. Press Always to turn it on again.") } else { tr("Only when you start one with Shimatsu.") } }
        else if self.paused { tr("Paused from the icon beside the clock. Press Always to go on.") }
        else if !self.runs { tr("It's on, but it isn't running right now. Press Always to start it again.") }
        else { tr("A small part of Shimatsu starts when you sign in, with an icon beside the clock. It notes what comes with new programs, so less stays behind when you remove them. It changes nothing but its own notes, has no administrator rights, and sends nothing anywhere.") }
    }
}
pub fn state() -> State {
    let (can, on) = (possible(), is_on());
    State { can, admin: reg::raised(), on, barred: !on && entered(), paused: keep::paused(), runs: runs(), failed: false }
}
/// Turned on, but something ended it: the window starts it again.
pub fn revive() { if possible() && is_on() && !runs() { if let Ok(e) = std::env::current_exe() { let _ = Command::new(e).arg(ALWAYS).spawn(); } } }
/// After a pause.
pub fn go_on() -> bool {
    let h = window();
    if h.is_null() { return turn_on(); }
    unsafe { PostMessageW(h, WM_COMMAND, GO, 0) != 0 }
}
/// Asks it to end and waits a moment, for an update or the removal. It stays turned on.
pub fn close() {
    let h = window();
    if h.is_null() { return; }
    unsafe { PostMessageW(h, WM_CLOSE, 0, 0); }
    for _ in 0..140 { if window().is_null() { return; } std::thread::sleep(Duration::from_millis(50)); }
}
/// Shimatsu is gone: nobody on this PC should start it any more. Only as administrator, and only entries that are ours.
/// Who isn't signed in right now keeps one that leads nowhere; Windows passes over those.
pub fn clear_everyone() {
    let Some(l) = line() else { return };
    let text = |k: *const u16| unsafe { String::from_utf16_lossy(std::slice::from_raw_parts(k, (0..).take_while(|i| *k.add(*i) != 0).count())) };
    for i in 0.. {
        let (mut b, mut n) = ([0u16; 256], 256u32);
        match unsafe { RegEnumKeyExW(HKEY_USERS, i, b.as_mut_ptr(), &mut n, null(), null_mut(), null_mut(), null_mut()) } { 0 => {} ERROR_MORE_DATA => continue, _ => return }
        let who = String::from_utf16_lossy(&b[..n as usize]);
        let (run, approved) = (wide(&format!("{who}\\{}", text(RUN))), wide(&format!("{who}\\{}", text(APPROVED))));
        let (mut v, mut n) = ([0u16; 1024], 2048u32);
        if unsafe { RegGetValueW(HKEY_USERS, run.as_ptr(), NAME, RRF_RT_REG_SZ, null_mut(), v.as_mut_ptr() as _, &mut n) } != 0 { continue; }
        if !String::from_utf16_lossy(&v[..n as usize / 2]).trim_end_matches('\0').eq_ignore_ascii_case(&l) { continue; }
        unsafe { RegDeleteKeyValueW(HKEY_USERS, run.as_ptr(), NAME); RegDeleteKeyValueW(HKEY_USERS, approved.as_ptr(), NAME); }
    }
}
/// Takes this person's entry away, whatever runs.
pub fn no_entry() -> bool { drop_value(RUN) && drop_value(APPROVED) }
pub fn turn_off() -> bool {
    let gone = no_entry();
    let h = window();
    if h.is_null() { keep::forget(); } else { unsafe { PostMessageW(h, WM_OFF, 0, 0); } }
    gone
}
pub fn runs() -> bool { !window().is_null() }
fn window() -> HWND { unsafe { FindWindowW(CLASS, null()) } }

// ---- the trouble it had ----

/// The problem log belongs to the window. What went wrong here waits for it in a file that says only that something did.
fn trouble_file() -> PathBuf { shimatsu_list::watch::always::folder().join("trouble") }
pub fn tell_trouble() { let f = trouble_file(); if f.exists() && std::fs::remove_file(f).is_ok() { problems::note(Problem::AlwaysLook, problems::Detail::None); } }

// ---- the helper ----

pub fn look(what: &str) -> i32 {
    use std::io::{Read, Write};
    shimatsu_remove::run::no_boxes_ever();
    let mut told = String::new();
    if reg::raised() || std::io::stdin().read_to_string(&mut told).is_err() { return 1; }
    match keep::work(what, &told) { Some(s) if std::io::stdout().write_all(s.as_bytes()).is_ok() => 0, _ => 1 }
}

// ---- the part that stays ----

/// What it noted since the last message.
static FRESH: Mutex<Vec<keep::Noted>> = Mutex::new(vec![]);
/// The lists its messages told of since the last click. Windows doesn't say which message was clicked: with two
/// quickly, a click on the older would otherwise open the newer.
static SAID: Mutex<Vec<String>> = Mutex::new(vec![]);
static OPENED: Mutex<Option<Instant>> = Mutex::new(None);
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static ICONS: [AtomicIsize; 2] = [AtomicIsize::new(0), AtomicIsize::new(0)];
static TASKBAR: AtomicU32 = AtomicU32::new(0);
/// The version that was installed when this began.
static BORN: OnceLock<String> = OnceLock::new();
fn now() -> setup::Now { setup::now(BORN.get_or_init(setup::version_now)) }
/// Removed, or replaced, by somebody who couldn't close this: another person at this PC, or a program that installs for
/// everyone. Without this the icon would stay, and the new file be started with words it may not know.
unsafe fn check(h: HWND) {
    let to = match now() {
        setup::Now::Same => return,
        setup::Now::Gone | setup::Now::Before => { no_entry(); WM_OFF }
        // The new one waits until this one is gone.
        setup::Now::Other => { if let Ok(e) = std::env::current_exe() { let _ = Command::new(e).arg(ALWAYS).spawn(); } WM_CLOSE }
    };
    KillTimer(h, CHECK);
    PostMessageW(h, to, 0, 0);
}

/// One for each signed-in person, until it ends. Turned off and on again at once, the old one may need a moment to go.
unsafe fn alone() -> bool {
    for _ in 0..20 {
        SetLastError(0);
        let m = CreateMutexW(null(), 0, w!("Local\\Shimatsu.Always"));
        if m.is_null() { return false; }
        if GetLastError() == 0 { return true; }
        CloseHandle(m);
        std::thread::sleep(Duration::from_millis(500));
    }
    false
}
pub fn stay() {
    // Windows doesn't start what the person switched off in its list. An update doesn't either.
    if reg::raised() || !is_on() { return; }
    now();
    shimatsu_remove::run::no_boxes_ever();
    // Not in the folder it was started from: that may be on a stick somebody wants to take out.
    if let Some(w) = std::env::var_os("SystemRoot") { let _ = std::env::set_current_dir(w); }
    unsafe {
        if !alone() { return; }
        let icon = crate::app_icons().1;
        ICONS[0].store(icon as isize, Relaxed);
        ICONS[1].store(gray(icon).unwrap_or(icon) as isize, Relaxed);
        TASKBAR.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
        let inst = GetModuleHandleW(null());
        let wc = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: CLASS, ..std::mem::zeroed() };
        RegisterClassExW(&wc);
        // Never shown. An ordinary window all the same: only those are told when the taskbar starts anew or Windows shuts down.
        let h = CreateWindowExW(0, CLASS, w!("Shimatsu"), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), inst, null());
        // Turned off while this waited for the one before it to go.
        if h.is_null() || !is_on() { return; }
        WINDOW.store(h as isize, Relaxed);
        keep::PAUSE.store(keep::paused(), Relaxed);
        put_icon(h, true);
        SetTimer(h, CHECK, 60_000, None);
        *THREAD.lock().unwrap() = std::thread::Builder::new().stack_size(512 << 10).spawn(watch).ok();
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 { TranslateMessage(&msg); DispatchMessageW(&msg); }
    }
}
fn watch() {
    let exe = std::env::current_exe().unwrap_or_default();
    keep::run(&keep::Hands {
        help: &|what, told| {
            if now() != setup::Now::Same { unsafe { PostMessageW(WINDOW.load(Relaxed) as HWND, WM_TIMER, CHECK, 0); } return None; }
            keep::ask(&exe, &[LOOK, what], told)
        },
        busy: &|| unsafe {
            let (h, mut busy) = (setup::open_window(), 0usize);
            !h.is_null() && SendMessageTimeoutW(h, setup::WM_BUSY, 0, 0, SMTO_ABORTIFHUNG, 2000, &mut busy) != 0 && busy == 1
        },
        say: &|s| match s {
            Said::Failed => { let f = trouble_file(); let _ = f.parent().map(std::fs::create_dir_all); let _ = std::fs::write(f, ""); try_log("failed"); }
            Said::Noted(n) => {
                if let Ok(mut f) = FRESH.lock() { f.extend(n.iter().filter(|n| n.first).cloned()); }
                unsafe { PostMessageW(WINDOW.load(Relaxed) as HWND, WM_TELL, 0, 0); }
            }
            Said::Words(w) => try_log(&w),
        },
    });
    // It can't watch here. Then no icon should say that it does.
    if !keep::STOP.load(Relaxed) { unsafe { PostMessageW(WINDOW.load(Relaxed) as HWND, WM_CLOSE, 0, 0); } }
}
/// Only in the trial build, and only where it's told to: what it does, for the tests in the sandbox.
#[cfg(feature = "try")]
fn try_log(s: &str) {
    use std::io::Write;
    if let Some(f) = std::env::var_os("SHIMATSU_TRY_LOG") { let _ = std::fs::OpenOptions::new().append(true).create(true).open(f).and_then(|mut f| writeln!(f, "{s}")); }
}
#[cfg(not(feature = "try"))]
fn try_log(_: &str) {}

/// Lets the waiting part write down where it is, and gives it a moment for that.
fn stop() {
    keep::STOP.store(true, Relaxed);
    keep::call();
    let Some(t) = THREAD.lock().ok().and_then(|mut t| t.take()) else { return };
    let from = Instant::now();
    while !t.is_finished() && from.elapsed() < Duration::from_secs(4) { std::thread::sleep(Duration::from_millis(20)); }
}

unsafe fn put_icon(h: HWND, new: bool) {
    crate::speak_as_chosen();
    let paused = keep::PAUSE.load(Relaxed);
    let mut n: NOTIFYICONDATAW = std::mem::zeroed();
    (n.cbSize, n.hWnd, n.uID, n.uFlags, n.uCallbackMessage, n.hIcon) = (size_of::<NOTIFYICONDATAW>() as u32, h, 1, NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP, WM_ICON, ICONS[paused as usize].load(Relaxed) as HICON);
    for (a, b) in n.szTip.iter_mut().zip(wide(if paused { tr("Shimatsu: paused") } else { tr("Shimatsu: watching installations") })) { *a = b; }
    // It can be there already: Windows was slow and said no, or only the taskbar's size changed.
    if Shell_NotifyIconW(if new { NIM_ADD } else { NIM_MODIFY }, &n) == 0 && (!new || Shell_NotifyIconW(NIM_MODIFY, &n) == 0) {
        // At sign-in the taskbar may not be there yet.
        if new { SetTimer(h, RETRY, 5000, None); }
        return;
    }
    KillTimer(h, RETRY);
    if new { n.Anonymous.uVersion = NOTIFYICON_VERSION_4; Shell_NotifyIconW(NIM_SETVERSION, &n); }
}
/// A name somebody else chose, short enough for a message and in one line.
fn neat(s: &str, most: usize) -> String {
    // Nor signs that turn the rest of the line around.
    let s: String = s.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).map(|c| if c.is_control() { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.encode_utf16().count() <= most { return s; }
    let (mut out, mut n) = (String::new(), 1);
    for c in s.chars() { n += c.len_utf16(); if n > most { break; } out.push(c); }
    out.trim_end().to_string() + "…"
}
/// The message's two lines.
fn message(v: &[keep::Noted]) -> Option<(String, String)> {
    let n: usize = v.iter().fold(0usize, |sum, n| sum.saturating_add(n.certain));
    // As much of the name as the line above has room for beside the words of this language.
    let above = |name: &str| { let words = fill("{name} was installed", &[("name", &"")]).encode_utf16().count(); fill("{name} was installed", &[("name", &neat(name, 62usize.saturating_sub(words).min(45)))]) };
    Some(match v {
        [] => return None,
        [a] if n == 0 => (above(&a.name), tr("Shimatsu isn't sure what came with it.").into()),
        [a] => (above(&a.name), count("Shimatsu noted {n} things that came with it.", n as u64, &[])),
        _ => (count("{n} programs were installed", v.len() as u64, &[]), count("{names}. Shimatsu noted {n} things that came with them.", n as u64, &[("names", &neat(&v.iter().map(|a| neat(&a.name, 40)).collect::<Vec<_>>().join(", "), 150))])),
    })
}
unsafe fn tell(h: HWND) {
    let v = FRESH.lock().map(|mut f| std::mem::take(&mut *f)).unwrap_or_default();
    if !crate::tells() { return; }
    crate::speak_as_chosen();
    let Some((title, text)) = message(&v) else { return };
    if let Ok(mut s) = SAID.lock() { told(&mut s, &v); }
    // The log stays English, whatever the message is written in.
    try_log(&format!("said: {} installed, {} things came with them: {}", v.len(), v.iter().fold(0usize, |sum, n| sum.saturating_add(n.certain)), v.iter().take(5).map(|a| neat(&a.name, 45)).collect::<Vec<_>>().join(", ")));
    let mut n: NOTIFYICONDATAW = std::mem::zeroed();
    // Windows keeps it back while the person doesn't want to be disturbed. No sound.
    (n.cbSize, n.hWnd, n.uID, n.uFlags, n.dwInfoFlags, n.hBalloonIcon) = (size_of::<NOTIFYICONDATAW>() as u32, h, 1, NIF_INFO, NIIF_USER | NIIF_LARGE_ICON | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME, crate::app_icons().0);
    let put = |to: &mut [u16], s: &str| { let last = to.len() - 1; for (a, b) in to[..last].iter_mut().zip(s.encode_utf16()) { *a = b; } };
    put(&mut n.szInfoTitle, &title);
    put(&mut n.szInfo, &text);
    Shell_NotifyIconW(NIM_MODIFY, &n);
}
/// Adds what a message tells of. The last twenty are enough.
pub fn told(said: &mut Vec<String>, v: &[keep::Noted]) {
    for n in v { if !said.contains(&n.file) { said.push(n.file.clone()); } }
    if said.len() > 20 { said.drain(..said.len() - 20); }
}
/// What a click on a message opens: one list, or the page with all of them marked. Then it begins anew.
pub fn clicked(said: &mut Vec<String>) -> String { std::mem::take(said).join("|") }
unsafe fn drop_icon(h: HWND) { let mut n: NOTIFYICONDATAW = std::mem::zeroed(); (n.cbSize, n.hWnd, n.uID) = (size_of::<NOTIFYICONDATAW>() as u32, h, 1); Shell_NotifyIconW(NIM_DELETE, &n); }

unsafe fn menu(h: HWND, x: i32, y: i32) {
    crate::speak_as_chosen();
    let m = CreatePopupMenu();
    let paused = keep::PAUSE.load(Relaxed);
    AppendMenuW(m, MF_STRING, OPEN, wide(tr("Open Shimatsu")).as_ptr());
    SetMenuDefaultItem(m, OPEN as u32, 0);
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    AppendMenuW(m, MF_STRING, PAUSE, wide(if paused { tr("Go on watching") } else { tr("Pause||watching, in the menu of the icon beside the clock") }).as_ptr());
    AppendMenuW(m, MF_STRING, OFF, wide(tr("Turn off")).as_ptr());
    // Without this, the menu wouldn't close when the person clicks elsewhere.
    SetForegroundWindow(h);
    let c = TrackPopupMenuEx(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, x, y, h, null());
    PostMessageW(h, WM_NULL, 0, 0);
    DestroyMenu(m);
    choose(h, c as usize);
}
/// Opens the window. Without this part's own error mode: the window would hand it on to every uninstaller and setup it starts.
fn open(args: &[&str]) {
    use std::os::windows::process::CommandExt;
    if let Ok(e) = std::env::current_exe() { let _ = Command::new(e).args(args).creation_flags(windows_sys::Win32::System::Threading::CREATE_DEFAULT_ERROR_MODE).spawn(); }
}
unsafe fn choose(h: HWND, c: usize) {
    match c {
        // A double click, or Enter, can say it twice.
        OPEN if OPENED.lock().is_ok_and(|mut o| { let again = o.is_some_and(|o| o.elapsed() < Duration::from_secs(2)); *o = Some(Instant::now()); again }) => {}
        OPEN => open(&[]),
        PAUSE => {
            let on = !keep::PAUSE.load(Relaxed);
            // If that can't be written it still counts, until the next sign-in.
            let _ = keep::set_paused(on);
            keep::PAUSE.store(on, Relaxed);
            keep::call();
            put_icon(h, false);
        }
        OFF => { no_entry(); PostMessageW(h, WM_OFF, 0, 0); }
        _ => {}
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_ICON => {
            match (lp & 0xffff) as u32 {
                // A click, or Enter on it.
                NIN_SELECT | NIN_KEYSELECT => choose(h, OPEN),
                NIN_BALLOONUSERCLICK => { let f = SAID.lock().map(|mut s| clicked(&mut s)).unwrap_or_default(); open(&[NOTED, &f]); }
                WM_CONTEXTMENU => menu(h, wp as i16 as i32, (wp >> 16) as i16 as i32),
                _ => {}
            }
            return 0;
        }
        WM_COMMAND if wp == GO => { if keep::PAUSE.load(Relaxed) { choose(h, PAUSE); } else { let _ = keep::set_paused(false); } return 0; }
        WM_COMMAND if matches!(wp, OPEN | PAUSE | OFF) => { choose(h, wp); return 0; }
        WM_TIMER if wp == RETRY => { put_icon(h, true); return 0; }
        WM_TIMER if wp == CHECK => { check(h); return 0; }
        WM_TELL => { tell(h); return 0; }
        // Shimatsu's folder only goes if nothing else is in it.
        WM_OFF => { stop(); keep::forget(); let _ = shimatsu_list::watch::always::folder().parent().map(std::fs::remove_dir); DestroyWindow(h); return 0; }
        // Windows shuts down or signs out, or Shimatsu is being updated.
        WM_ENDSESSION => { if wp != 0 { stop(); DestroyWindow(h); } return 0; }
        WM_DESTROY => { stop(); drop_icon(h); PostQuitMessage(0); return 0; }
        _ if m != 0 && m == TASKBAR.load(Relaxed) => { put_icon(h, true); return 0; }
        _ => {}
    }
    DefWindowProcW(h, m, wp, lp)
}
const NIN_SELECT: u32 = WM_USER;
const NIN_KEYSELECT: u32 = WM_USER + 1;

/// The same picture without its colours and half see-through, for while it's paused.
unsafe fn gray(icon: HICON) -> Option<HICON> {
    let mut i: ICONINFO = std::mem::zeroed();
    if GetIconInfo(icon, &mut i) == 0 { return None; }
    let mut b: BITMAP = std::mem::zeroed();
    GetObjectW(i.hbmColor as _, size_of::<BITMAP>() as i32, &mut b as *mut _ as _);
    let (w, hh) = (b.bmWidth, b.bmHeight);
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -hh, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
    let mut px = vec![0u32; (w.max(0) * hh.max(0)) as usize];
    let dc = GetDC(null_mut());
    let got = GetDIBits(dc, i.hbmColor, 0, hh as u32, px.as_mut_ptr() as _, &mut bi, DIB_RGB_COLORS);
    let mut out = None;
    if got == hh && px.iter().any(|p| p >> 24 != 0) {
        for p in &mut px {
            let (a, r, g, b) = (*p >> 24, *p >> 16 & 255, *p >> 8 & 255, *p & 255);
            let y = (r * 54 + g * 183 + b * 19) >> 8;
            *p = (a * 5 / 8) << 24 | y << 16 | y << 8 | y;
        }
        SetDIBits(dc, i.hbmColor, 0, hh as u32, px.as_ptr() as _, &bi, DIB_RGB_COLORS);
        let n = CreateIconIndirect(&i);
        if !n.is_null() { out = Some(n); }
    }
    ReleaseDC(null_mut(), dc);
    DeleteObject(i.hbmColor as _);
    DeleteObject(i.hbmMask as _);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn messages_fit_and_hold_one_line() {
        let one = |name: &str, certain| keep::Noted { key: "K".into(), certain, unsure: 0, name: name.into(), first: true, file: "1-0.txt".into() };
        assert_eq!(message(&[]), None);
        assert_eq!(message(&[one("Lantern", 42)]).unwrap(), ("Lantern was installed".to_string(), "Shimatsu noted 42 things that came with it.".to_string()));
        assert_eq!([0, 999, 1000, 1234567].map(crate::words::number), ["0", "999", "1,000", "1,234,567"]);
        assert_eq!(message(&[one("Lantern", 1)]).unwrap().1, "Shimatsu noted 1 thing that came with it.");
        let long: Vec<_> = (0..40).map(|i| one(&format!("{}\r\n\u{202e}{i}", "𠮷".repeat(90)), usize::MAX)).collect();
        for v in [&long[..1], &long[..2], &long[..]] {
            let (a, b) = message(v).unwrap();
            assert!(a.encode_utf16().count() < 64 && b.encode_utf16().count() < 256, "{} {}", a.encode_utf16().count(), b.encode_utf16().count());
            assert!(!a.contains('\n') && !b.contains('\n'));
        }
    }
    /// Windows cuts a message off without a word: 63 letters above, 255 below, 127 beside the icon.
    #[test]
    fn messages_fit_in_every_language() {
        use crate::words::{set, Lang};
        let one = |i: usize, certain| keep::Noted { key: "K".into(), certain, unsure: 0, name: format!("{i} {}", "Made-up name ".repeat(12)), first: true, file: "1-0.txt".into() };
        for l in Lang::ALL {
            set(l);
            for v in [vec![one(1, 0)], vec![one(1, 1)], vec![one(1, 22_000)], (0..5000).map(|i| one(i, 4000)).collect()] {
                let (a, b) = message(&v).unwrap();
                assert!(a.encode_utf16().count() < 64 && b.encode_utf16().count() < 256, "{l:?}: {a} | {b}");
            }
            for s in [tr("Shimatsu: paused"), tr("Shimatsu: watching installations")] { assert!(s.encode_utf16().count() < 128); }
        }
    }
    #[test]
    fn every_state_has_its_own_words() {
        let on = State { can: true, on: true, runs: true, ..State::default() };
        let all = [on, State { paused: true, ..on }, State { runs: false, ..on }, State { can: true, ..State::default() }, State { can: true, barred: true, ..State::default() }, State { failed: true, ..on }, State { admin: true, ..State::default() }, State::default()].map(|s| s.words());
        for (i, a) in all.iter().enumerate() { assert!(!all[i + 1..].contains(a), "{a}"); }
    }
}
