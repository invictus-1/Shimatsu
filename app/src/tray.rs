// SPDX-License-Identifier: GPL-3.0-only

//! Automatic watching: a small icon in the tray, and behind it `keep`, which sleeps until a program comes. Off until the
//! person turns it on. It starts at sign-in by an ordinary entry that Task Manager shows, has no administrator rights,
//! only reads, and writes only Shimatsu's own lists. A picture of its own window is never drawn, so it needs little memory.
use crate::{problem_list::Problem, problems, setup, wide};
use shimatsu_core::reg;
use shimatsu_list::watch::keep::{self, Said};
use std::{path::PathBuf, process::Command, ptr::{null, null_mut}, sync::{atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed}, Mutex}, thread::JoinHandle, time::{Duration, Instant}};
use windows_sys::{core::w, Win32::{Foundation::*, Graphics::Gdi::*, System::{LibraryLoader::GetModuleHandleW, Registry::*, Threading::CreateMutexW}, UI::{Shell::*, WindowsAndMessaging::*}}};

pub const CLASS: *const u16 = w!("ShimatsuTray");
/// Starts the part that stays. Windows does this at sign-in.
pub const ALWAYS: &str = "--always";
/// Starts its short-lived helper.
pub const LOOK: &str = "--look";
const RUN: *const u16 = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Where Task Manager notes what it switched off.
const APPROVED: *const u16 = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const NAME: *const u16 = w!("Shimatsu");
const WM_ICON: u32 = WM_APP + 1;
/// Turn off: from the settings, or from the menu here.
const WM_OFF: u32 = WM_APP + 2;
const RETRY: usize = 1;
const OPEN: usize = 1;
const PAUSE: usize = 2;
const OFF: usize = 3;

// ---- on and off ----

fn line() -> Option<String> { Some(format!("\"{}\" {ALWAYS}", setup::installed()?.to_string_lossy())) }
fn value(key: *const u16, kinds: u32) -> Option<Vec<u8>> {
    let (mut b, mut n) = (vec![0u8; 2048], 2048u32);
    (unsafe { RegGetValueW(HKEY_CURRENT_USER, key, NAME, kinds, null_mut(), b.as_mut_ptr() as _, &mut n) } == 0).then(|| { b.truncate(n as usize); b })
}
fn drop_value(key: *const u16) -> bool { matches!(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME) }, 0 | ERROR_FILE_NOT_FOUND) }
/// Is there an entry at sign-in, and is it ours?
fn entered() -> bool {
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
pub fn turn_off() -> bool {
    let gone = drop_value(RUN) && drop_value(APPROVED);
    let h = window();
    if h.is_null() { keep::forget(); } else { unsafe { PostMessageW(h, WM_OFF, 0, 0); } }
    gone
}
fn window() -> HWND { unsafe { FindWindowW(CLASS, null()) } }

// ---- the trouble it had ----

/// The problem log belongs to the window. What went wrong here waits for it in a file that says only that something did.
fn trouble_file() -> PathBuf { shimatsu_list::watch::always::folder().join("trouble") }
pub fn tell_trouble() { let f = trouble_file(); if f.exists() && std::fs::remove_file(f).is_ok() { problems::note(Problem::AlwaysLook, problems::Detail::None); } }

// ---- the helper ----

pub fn look(what: &str) -> i32 {
    use std::io::{Read, Write};
    let mut told = String::new();
    if reg::raised() || std::io::stdin().read_to_string(&mut told).is_err() { return 1; }
    match keep::work(what, &told) { Some(s) if std::io::stdout().write_all(s.as_bytes()).is_ok() => 0, _ => 1 }
}

// ---- the part that stays ----

static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static ICONS: [AtomicIsize; 2] = [AtomicIsize::new(0), AtomicIsize::new(0)];
static TASKBAR: AtomicU32 = AtomicU32::new(0);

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
    if reg::raised() || !entered() { return; }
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
        if h.is_null() { return; }
        keep::PAUSE.store(keep::paused(), Relaxed);
        put_icon(h, true);
        *THREAD.lock().unwrap() = std::thread::Builder::new().stack_size(512 << 10).spawn(watch).ok();
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 { TranslateMessage(&msg); DispatchMessageW(&msg); }
    }
}
fn watch() {
    let exe = std::env::current_exe().unwrap_or_default();
    keep::run(&keep::Hands {
        help: &|what, told| keep::ask(&exe, &[LOOK, what], told),
        busy: &|| unsafe {
            let (h, mut busy) = (setup::open_window(), 0usize);
            !h.is_null() && SendMessageTimeoutW(h, setup::WM_BUSY, 0, 0, SMTO_ABORTIFHUNG, 2000, &mut busy) != 0 && busy == 1
        },
        say: &|s| match s {
            Said::Failed => { let f = trouble_file(); let _ = f.parent().map(std::fs::create_dir_all); let _ = std::fs::write(f, ""); try_log("failed"); }
            Said::Noted(_) => {}
            Said::Words(w) => try_log(&w),
        },
    });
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
    let paused = keep::PAUSE.load(Relaxed);
    let mut n: NOTIFYICONDATAW = std::mem::zeroed();
    (n.cbSize, n.hWnd, n.uID, n.uFlags, n.uCallbackMessage, n.hIcon) = (size_of::<NOTIFYICONDATAW>() as u32, h, 1, NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP, WM_ICON, ICONS[paused as usize].load(Relaxed) as HICON);
    for (a, b) in n.szTip.iter_mut().zip(wide(if paused { "Shimatsu: paused" } else { "Shimatsu: watching installations" })) { *a = b; }
    if Shell_NotifyIconW(if new { NIM_ADD } else { NIM_MODIFY }, &n) == 0 {
        // At sign-in the taskbar may not be there yet.
        if new { SetTimer(h, RETRY, 5000, None); }
        return;
    }
    KillTimer(h, RETRY);
    if new { n.Anonymous.uVersion = NOTIFYICON_VERSION_4; Shell_NotifyIconW(NIM_SETVERSION, &n); }
}
unsafe fn drop_icon(h: HWND) { let mut n: NOTIFYICONDATAW = std::mem::zeroed(); (n.cbSize, n.hWnd, n.uID) = (size_of::<NOTIFYICONDATAW>() as u32, h, 1); Shell_NotifyIconW(NIM_DELETE, &n); }

unsafe fn menu(h: HWND, x: i32, y: i32) {
    let m = CreatePopupMenu();
    let paused = keep::PAUSE.load(Relaxed);
    AppendMenuW(m, MF_STRING, OPEN, w!("Open Shimatsu"));
    SetMenuDefaultItem(m, OPEN as u32, 0);
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    AppendMenuW(m, MF_STRING, PAUSE, if paused { w!("Go on watching") } else { w!("Pause") });
    AppendMenuW(m, MF_STRING, OFF, w!("Turn off"));
    // Without this, the menu wouldn't close when the person clicks elsewhere.
    SetForegroundWindow(h);
    let c = TrackPopupMenuEx(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, x, y, h, null());
    PostMessageW(h, WM_NULL, 0, 0);
    DestroyMenu(m);
    choose(h, c as usize);
}
unsafe fn choose(h: HWND, c: usize) {
    match c {
        OPEN => { if let Ok(e) = std::env::current_exe() { let _ = Command::new(e).spawn(); } }
        PAUSE => {
            let on = !keep::PAUSE.load(Relaxed);
            // If that can't be written it still counts, until the next sign-in.
            let _ = keep::set_paused(on);
            keep::PAUSE.store(on, Relaxed);
            keep::call();
            put_icon(h, false);
        }
        OFF => { drop_value(RUN); drop_value(APPROVED); PostMessageW(h, WM_OFF, 0, 0); }
        _ => {}
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_ICON => {
            match (lp & 0xffff) as u32 {
                // A click, or Enter on it.
                NIN_SELECT | NIN_KEYSELECT => choose(h, OPEN),
                WM_CONTEXTMENU => menu(h, wp as i16 as i32, (wp >> 16) as i16 as i32),
                _ => {}
            }
            return 0;
        }
        WM_COMMAND if matches!(wp, OPEN | PAUSE | OFF) => { choose(h, wp); return 0; }
        WM_TIMER if wp == RETRY => { put_icon(h, true); return 0; }
        WM_OFF => { stop(); keep::forget(); DestroyWindow(h); return 0; }
        // Windows shuts down or signs out, or Shimatsu is being updated.
        WM_ENDSESSION => { if wp != 0 { stop(); } return 0; }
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
