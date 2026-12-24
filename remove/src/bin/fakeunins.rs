// SPDX-License-Identifier: GPL-3.0-only

//! A made-up uninstaller for the trial, only inside Windows Sandbox. It acts like the real kinds do:
//! `fakeunins.exe <mode> <home> <key> [settings key] [flags…]`
//! - hop: starts a copy of itself from Temp and ends at once, like Inno Setup and NSIS. The copy does the work.
//! - plain: does the work itself.  - cancel: ends with "cancelled" and does nothing.  - lie: says done, does nothing.
//! - hang: never ends.  - goodbye: opens Notepad (a goodbye page), then does the work.
//! - browser: opens a goodbye page in the browser, which isn't running yet, then does the work.
//! - explorer: ends Explorer and starts it again, as some uninstallers do to free a shell extension, then does the work.
//! - late: hands over to a copy in Temp and ends; that one starts another and ends too, and the last one does the work
//!   seconds later, long after the first has gone.
//! The work: deletes its folder and its entry, and the settings key if one is given. Everything else stays behind.
//! - service: runs as a made-up Windows service until it's asked to stop.
//! - hold <file>: keeps the file open, with a window, until it's asked to close, like a program with a document open.
#![windows_subsystem = "windows"]
use std::{os::windows::process::CommandExt, process::Command, time::Duration};
/// A console command it starts gets no window: this program has no console, so Windows would open one for each.
const NO_WINDOW: u32 = 0x0800_0000;

fn main() {
    // A service runs as SYSTEM, so it can't ask who's logged on. The sandbox's own folders say where it is.
    if std::env::args().nth(1).is_some_and(|a| a == "service") {
        if std::path::Path::new(r"C:\in\agent.ps1").exists() && std::path::Path::new(r"C:\Users\WDAGUtilityAccount").exists() { service::run(); }
        return;
    }
    let sandbox = std::env::var("USERNAME").is_ok_and(|u| u == "WDAGUtilityAccount") && std::path::Path::new(r"C:\in\agent.ps1").exists();
    if !sandbox { std::process::exit(9); }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let second = args.iter().any(|a| a == "--second");
    let get = |i: usize| args.get(i).cloned().unwrap_or_default();
    let (mode, home, key, settings) = (get(0), get(1), get(2), get(3));
    let name = home.rsplit('\\').next().unwrap_or("x").to_string();
    let _ = std::fs::create_dir_all(r"C:\fakelog");
    let _ = std::fs::write(format!(r"C:\fakelog\{name}-{}.txt", std::process::id()), args.join(" | "));
    match mode.as_str() {
        "hop" if !second => {
            let copy = std::env::temp_dir().join(format!("_iu{}.tmp.exe", std::process::id()));
            std::fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
            let mut a = args.clone();
            a.push("--second".into());
            Command::new(&copy).args(&a).spawn().unwrap();
            return;
        }
        "hop" => { std::thread::sleep(Duration::from_millis(2500)); work(&home, &key, &settings); let _ = std::fs::remove_file(std::env::current_exe().unwrap()); }
        "plain" => { std::thread::sleep(Duration::from_millis(800)); work(&home, &key, &settings); }
        "cancel" => { std::thread::sleep(Duration::from_millis(500)); std::process::exit(1602); }
        "lie" => {}
        "hold" => hold(&home),
        "hang" => loop { std::thread::sleep(Duration::from_secs(60)); },
        "browser" => {
            let page = format!(r"C:\fakelog\bye-{}.html", std::process::id());
            let _ = std::fs::write(&page, "<title>Sorry to see you go</title><h1>Sorry to see you go</h1>");
            let _ = Command::new(r"C:\Windows\System32\cmd.exe").creation_flags(NO_WINDOW).args(["/c", "start", "", &page]).spawn();
            std::thread::sleep(Duration::from_millis(500));
            work(&home, &key, &settings);
        }
        "explorer" => {
            let _ = Command::new(r"C:\Windows\System32\taskkill.exe").creation_flags(NO_WINDOW).args(["/f", "/im", "explorer.exe"]).output();
            std::thread::sleep(Duration::from_millis(1000));
            let _ = Command::new(r"C:\Windows\explorer.exe").spawn();
            std::thread::sleep(Duration::from_millis(500));
            work(&home, &key, &settings);
        }
        "late" if !args.iter().any(|a| a == "--second" || a == "--third") => {
            let copy = std::env::temp_dir().join(format!("_late{}.tmp.exe", std::process::id()));
            std::fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
            let mut a = args.clone();
            a.push("--second".into());
            Command::new(&copy).args(&a).spawn().unwrap();
        }
        "late" if second => {
            std::thread::sleep(Duration::from_millis(1500));
            let mut a: Vec<String> = args.iter().filter(|a| *a != "--second").cloned().collect();
            a.push("--third".into());
            Command::new(std::env::current_exe().unwrap()).args(&a).spawn().unwrap();
        }
        "late" => { std::thread::sleep(Duration::from_millis(3000)); work(&home, &key, &settings); }
        "goodbye" => { let _ = Command::new(r"C:\Windows\System32\notepad.exe").spawn(); std::thread::sleep(Duration::from_millis(500)); work(&home, &key, &settings); }
        _ => std::process::exit(2),
    }
}

fn work(home: &str, key: &str, settings: &str) {
    // Its own file may still be running from here; everything else goes.
    if let Ok(rd) = std::fs::read_dir(home) {
        for e in rd.flatten() { let p = e.path(); if p.is_dir() { let _ = std::fs::remove_dir_all(&p); } else { let _ = std::fs::remove_file(&p); } }
    }
    let _ = std::fs::remove_dir(home);
    for k in [key, settings] { if !k.is_empty() { let _ = Command::new(r"C:\Windows\System32\reg.exe").creation_flags(NO_WINDOW).args(["delete", k, "/f"]).output(); } }
}

mod service {
    use std::{ptr::null_mut, sync::atomic::{AtomicBool, AtomicPtr, Ordering::SeqCst}, time::Duration};
    use windows_sys::Win32::System::Services::*;
    static STOP: AtomicBool = AtomicBool::new(false);
    static HANDLE: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(null_mut());
    fn set(state: u32) {
        let st = SERVICE_STATUS { dwServiceType: SERVICE_WIN32_OWN_PROCESS, dwCurrentState: state, dwControlsAccepted: if state == SERVICE_RUNNING { SERVICE_ACCEPT_STOP } else { 0 }, dwWin32ExitCode: 0, dwServiceSpecificExitCode: 0, dwCheckPoint: 0, dwWaitHint: 2000 };
        unsafe { SetServiceStatus(HANDLE.load(SeqCst), &st); }
    }
    unsafe extern "system" fn handler(c: u32, _: u32, _: *mut core::ffi::c_void, _: *mut core::ffi::c_void) -> u32 {
        if c == SERVICE_CONTROL_STOP { set(SERVICE_STOP_PENDING); STOP.store(true, SeqCst); }
        0
    }
    unsafe extern "system" fn main(_: u32, _: *mut windows_sys::core::PWSTR) {
        let name: Vec<u16> = "Made up".encode_utf16().chain([0]).collect();
        HANDLE.store(unsafe { RegisterServiceCtrlHandlerExW(name.as_ptr(), Some(handler), null_mut()) }, SeqCst);
        set(SERVICE_RUNNING);
        while !STOP.load(SeqCst) { std::thread::sleep(Duration::from_millis(100)); }
        set(SERVICE_STOPPED);
    }
    pub fn run() {
        let mut name: Vec<u16> = "Made up".encode_utf16().chain([0]).collect();
        let table = [SERVICE_TABLE_ENTRYW { lpServiceName: name.as_mut_ptr(), lpServiceProc: Some(main) }, SERVICE_TABLE_ENTRYW { lpServiceName: null_mut(), lpServiceProc: None }];
        unsafe { StartServiceCtrlDispatcherW(table.as_ptr()); }
    }
}

/// Keeps the file open, and the folder it's in with it, until Windows asks the program to close.
fn hold(file: &str) {
    use windows_sys::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
    use std::os::windows::fs::OpenOptionsExt;
    let _f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).share_mode(1).open(file).unwrap();
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match m {
            WM_QUERYENDSESSION => 1,
            WM_ENDSESSION if w != 0 => std::process::exit(0),
            WM_CLOSE => std::process::exit(0),
            _ => unsafe { DefWindowProcW(h, m, w, l) },
        }
    }
    let class: Vec<u16> = "ShimatsuHold".encode_utf16().chain([0]).collect();
    let title: Vec<u16> = "Made-up program with a file open".encode_utf16().chain([0]).collect();
    unsafe {
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&wc);
        let h = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), WS_OVERLAPPEDWINDOW, 100, 100, 400, 200, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
        ShowWindow(h, SW_SHOWNOACTIVATE);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 { TranslateMessage(&msg); DispatchMessageW(&msg); }
    }
}
