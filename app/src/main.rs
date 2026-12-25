// SPDX-License-Identifier: GPL-3.0-only

//! Shimatsu 始末, the App Uninstaller. `--demo` shows made-up programs only and changes nothing.
//! The window is drawn the way Saihai's is: one bitmap, our own title bar, Windows' own borders.
// Not the tests: without a console, Windows opens a Terminal for every small command they start.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod access;
mod art;
mod demo;
mod extensions;
mod gfx;
mod icons;
mod live;
mod problem_list;
mod problems;
mod save;
mod scene;
mod settings;
mod setup;
mod theme;
mod tray;
mod turn;
mod ui;
mod update;
mod words;
mod words_said;
#[cfg(test)]
mod words_list;

use gfx::R;
use std::{cell::{Cell, RefCell}, path::PathBuf, ptr::{null, null_mut}, time::Instant};
use theme::THEMES;
use ui::{Act, After, App, Page};
use words::tr;
use windows_sys::{
    w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::*, SystemInformation::GetTickCount},
        UI::{Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

pub const CLASS: *const u16 = w!("ShimatsuWindow");
/// The worker has news.
const WM_NEWS: u32 = WM_APP + 1;
/// What a second start passes on to the window that's already open: nothing, a setup to watch, a shortcut to look up, the settings.
const FRONT: usize = 0;
const WATCH: usize = 1;
const LINK: usize = 2;
/// The hub opens every app's settings this way.
const SETTINGS: usize = 3;
/// A click on the tray part's message: which list.
const NOTED: usize = 4;

/// Shimatsu's picture from its own file, large and small.
pub fn app_icons() -> (HICON, HICON) {
    unsafe {
        let inst = GetModuleHandleW(null());
        let icon = |w, h| LoadImageW(inst, 1 as *const u16, IMAGE_ICON, GetSystemMetrics(w), GetSystemMetrics(h), LR_SHARED) as HICON;
        (icon(SM_CXICON, SM_CYICON), icon(SM_CXSMICON, SM_CYSMICON))
    }
}
/// How a window comes back that is only a button on the taskbar, or that something hid.
fn forward(small: bool, seen: bool) -> Option<SHOW_WINDOW_CMD> { if small { Some(SW_RESTORE) } else if !seen { Some(SW_SHOW) } else { None } }
#[test]
fn a_second_start_brings_back_a_hidden_window() {
    assert_eq!([forward(false, false), forward(true, true), forward(true, false), forward(false, true)], [Some(SW_SHOW), Some(SW_RESTORE), Some(SW_RESTORE), None]);
}
/// Two windows would want the same box. The open one comes forward and does what was asked. No if there is none.
unsafe fn pass_on(what: usize, path: &str) -> bool {
    use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
    let h = setup::open_window();
    if h.is_null() { return false; }
    let p = wide(path);
    let d = COPYDATASTRUCT { dwData: what, cbData: p.len() as u32 * 2, lpData: p.as_ptr() as *mut _ };
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    AllowSetForegroundWindow(pid);
    let mut got = 0;
    SendMessageTimeoutW(h, WM_COPYDATA, 0, &d as *const _ as LPARAM, SMTO_ABORTIFHUNG, 5000, &mut got) != 0 && got == 1
}
/// Does this window keep the problem log?
pub static KEEPS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The problem log, kept by one window only: the first. Not by one started as administrator, whose rights don't belong
/// in a folder any program can change. True if the last run ended without closing.
fn keep_log() -> bool {
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let Some(d) = setup::problems_folder() else { return false };
    if shimatsu_core::reg::raised() { return false; }
    // Held until the window is gone; Windows lets go of it then.
    let mine = || unsafe {
        SetLastError(0);
        let m = CreateMutexW(null(), 0, w!("Shimatsu.Problems"));
        let first = !m.is_null() && GetLastError() == 0;
        if !first && !m.is_null() { CloseHandle(m); }
        first
    };
    let go = move |d: &std::path::Path| { let ended = problems::start(d); KEEPS.store(true, std::sync::atomic::Ordering::Relaxed); ended };
    if mine() { return go(&d); }
    // After a crash Windows may keep the old one for a few seconds. The window doesn't wait for that.
    std::thread::spawn(move || for _ in 0..40 { std::thread::sleep(std::time::Duration::from_millis(500)); if mine() { go(&d); return; } });
    false
}
/// Only a program or an installer package can be a setup.
fn is_setup(p: &str) -> bool { let l = p.to_lowercase(); l.ends_with(".exe") || l.ends_with(".msi") }
fn asked(h: HWND, what: usize, path: String) {
    match what {
        WATCH if is_setup(&path) => start_watch(h, path),
        LINK if path.to_lowercase().ends_with(".lnk") => { APP.with(|a| if let Ok(mut a) = a.try_borrow_mut() { if let Some(a) = a.as_mut() { a.show_link(&path); } }); redraw(h); }
        NOTED => { with(h, |a| a.show_noted(&path)); redraw(h); }
        SETTINGS => { with(h, |a| a.act(Act::Page(Page::Settings))); redraw(h); }
        _ => {}
    }
}
/// Asks where, and saves the list of programs there.
fn save_list(h: HWND) {
    let Some(f) = save::pick(h) else { return };
    APP.with(|a| if let Ok(mut a) = a.try_borrow_mut() { if let Some(a) = a.as_mut() { a.save_list(&f); } });
    redraw(h);
}
thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

// What another start sends overtakes a close that still waits in line, so a busy window would come forward for it and then
// close. So: when the last start was taken in, when the person asked to close, and whether the window is going already.
thread_local! { static TAKEN: Cell<Option<u32>> = const { Cell::new(None) }; }
thread_local! { static ASKED: Cell<Option<u32>> = const { Cell::new(None) }; }
thread_local! { static GOING: Cell<bool> = const { Cell::new(false) }; }
/// Whether the start came with the close or after it. Counted back from now, as Windows' clock starts over after 49 days.
fn overtook(taken: Option<u32>, asked: u32, now: u32) -> bool { taken.is_some_and(|t| now.wrapping_sub(t) <= now.wrapping_sub(asked)) }
/// When what is handled right now was asked for. What another program sends, and waits for, carries no time of its own.
fn asked_at() -> u32 { unsafe { if InSendMessage() != 0 { GetTickCount() } else { GetMessageTime() as u32 } } }
#[test]
fn a_start_that_overtakes_the_close_keeps_the_window() {
    assert!(!overtook(None, 1000, 1310) && !overtook(Some(1000), 1300, 1310));
    assert!(overtook(Some(1300), 1000, 1310) && overtook(Some(1000), 1000, 1310));
    // Over the clock's end.
    assert!(!overtook(Some(u32::MAX - 5), 20, 30) && overtook(Some(20), u32::MAX - 5, 30));
}

/// Runs `f` on the app, then does whatever it asked of the window. Window calls wait until the app
/// is released, because Windows answers them by calling `proc` again.
fn with<T>(h: HWND, f: impl FnOnce(&mut App) -> T) -> Option<T> {
    let (out, after) = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(|a| { let o = f(a); (o, std::mem::take(&mut a.after)) })))?;
    for a in after {
        unsafe {
            match a {
                After::Command(c) => { PostMessageW(h, WM_SYSCOMMAND, c as usize, 0); }
                After::Title => { frame_colors(h); save(h); }
                After::Quit => { ASKED.set(Some(asked_at())); PostMessageW(h, WM_CLOSE, 0, 0); }
                After::Show(p) => show_in_explorer(&p),
                After::PickSetup => { if let Some(p) = pick_setup(h) { start_watch(h, p); } }
                After::Copy(s) => if !copy_text(h, &s) { APP.with(|a| if let Ok(mut a) = a.try_borrow_mut() { if let Some(a) = a.as_mut() { a.not_copied(); } }); redraw(h); },
                After::SaveList => save_list(h),
                After::Web => {
                    let (open, to) = (wide("open"), wide("https://github.com/invictus-1/Shimatsu"));
                    windows_sys::Win32::UI::Shell::ShellExecuteW(h, open.as_ptr(), to.as_ptr(), null(), null(), SW_SHOWNORMAL);
                }
                After::Save => save(h),
                After::RunSetup(f) => {
                    if let Err(reason) = f.launch() {
                        APP.with(|a| if let Ok(mut a) = a.try_borrow_mut() {
                            if let Some(a) = a.as_mut() { a.update = Some(live::Up::Failed(reason, false)); }
                        });
                        redraw(h);
                    } else { PostMessageW(h, WM_CLOSE, setup::REPLACING, 0); }
                }
                After::Release(page) => {
                    // Only Shimatsu's own releases: what GitHub sent says where.
                    if page.starts_with("https://github.com/invictus-1/Shimatsu/releases/") {
                        let (open, to) = (wide("open"), wide(&page));
                        windows_sys::Win32::UI::Shell::ShellExecuteW(h, open.as_ptr(), to.as_ptr(), null(), null(), SW_SHOWNORMAL);
                    }
                }
                After::Regedit(k) => open_regedit(h, &k),
                After::RemoveMe => { if let Some(e) = setup::installed() { let _ = std::process::Command::new(e).arg("--uninstall").spawn(); } }
            }
        }
    }
    Some(out)
}
/// Watching starts asks nothing of the window, so the app is borrowed plainly here.
fn start_watch(h: HWND, p: String) {
    APP.with(|a| if let Ok(mut a) = a.try_borrow_mut() { if let Some(a) = a.as_mut() { a.watch_setup(p, String::new()); } });
    redraw(h);
}
fn redraw(h: HWND) { unsafe { InvalidateRect(h, null(), 0); } }

/// The window border follows the theme, and so does Windows' own dark or light for its menus.
fn frame_colors(h: HWND) {
    let (c, dark) = APP.with(|a| a.try_borrow().ok().and_then(|a| a.as_ref().map(|a| (THEMES[a.theme].line, THEMES[a.theme].dark as i32)))).unwrap_or((0, 1));
    let c = (c >> 16 & 255) | (c & 0xff00) | (c & 255) << 16;
    unsafe {
        DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR as u32, &c as *const _ as *const _, 4);
        DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, &dark as *const _ as *const _, 4);
    }
}

unsafe fn work_area(h: HWND) -> RECT {
    let mut m: MONITORINFO = std::mem::zeroed();
    m.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
    m.rcWork
}
/// A window that fits stays where it is, if most of it can be seen.
fn fit(r: R, work: RECT, scale: f32) -> R {
    let (ww, wh) = (work.right - work.left, work.bottom - work.top);
    let (w, h) = (r.w.max((MIN.0 * scale) as i32).min(ww), r.h.max((MIN.1 * scale) as i32).min(wh));
    R::new(r.x.clamp(work.left, work.right - w), r.y.clamp(work.top, work.bottom - h), w, h)
}
#[test]
fn a_damaged_placement_still_fits() {
    let area = RECT { left: -1600, top: 40, right: 0, bottom: 1000 };
    let r = fit(R::new(-200, 900, 4, 6), area, 1.25);
    assert_eq!((r.x, r.y, r.w, r.h), (-1300, 250, 1300, 750));
    let mut rect = None;
    load_text(&mut App::new(1.0), "rect=2147483647,0,2,2", &mut rect, &mut false);
    assert!(rect.is_none());
}
/// The smallest window, in points: the list, its side pane and the rail still fit.
const MIN: (f32, f32) = (1040.0, 600.0);
const SIZE: (f32, f32) = (1320.0, 812.0);

/// Beside a portable copy, otherwise where Windows keeps settings.
fn settings_file(demo: bool) -> Option<PathBuf> {
    if demo { return None; }
    if let Some(f) = setup::portable() { return Some(f); }
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Shimatsu").join("settings.txt"))
}
#[test]
fn demo_has_no_settings_file() {
    assert!(settings_file(true).is_none());
}
/// The settings are there but couldn't be read, so what this window has isn't what the person chose. It never saves that.
static UNREAD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Should the tray part say what it noted? The window writes that, and only the window.
pub fn tells() -> bool { settings_file(false).is_none_or(|p| settings::read(&p).is_some_and(|s| !s.lines().any(|l| l.trim() == "tell=1"))) }
/// The tray part speaks what the window's settings say, each time it says something.
pub fn speak_as_chosen() { words::speak(settings_file(false).and_then(|p| settings::read(&p)).and_then(|s| chosen(&s))); }
/// The language in the settings. None: as Windows, also if it's damaged or unknown.
fn chosen(settings: &str) -> Option<words::Lang> { settings.lines().filter_map(|l| l.trim().strip_prefix("lang=")).next_back().and_then(words::Lang::from_tag) }
/// Returns the saved window rectangle and whether it was maximized.
fn load(a: &mut App, demo: bool) -> (Option<R>, bool) {
    let (mut rect, mut max) = (None, false);
    let text = settings_file(demo).map_or(Some(String::new()), |p| settings::read(&p));
    UNREAD.store(text.is_none(), std::sync::atomic::Ordering::Relaxed);
    let text = text.unwrap_or_default();
    load_text(a, &text, &mut rect, &mut max);
    (rect, max)
}

fn load_text(a: &mut App, text: &str, rect: &mut Option<R>, max: &mut bool) {
    for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
        match k {
            "theme" => a.theme = THEMES.iter().position(|t| t.id == v).unwrap_or(0),
            "hidden" if v.len() == 16 => if let Ok(id) = u64::from_str_radix(v, 16) { a.hidden.insert(id); },
            "max" => *max = v == "1",
            "rect" => { if let Some(n) = v.split(',').map(|n| n.parse::<i32>().ok()).collect::<Option<Vec<_>>>() {
                    if n.len() == 4 && n[2] > 0 && n[3] > 0 && n[0].checked_add(n[2]).is_some() && n[1].checked_add(n[3]).is_some() {
                        *rect = Some(R::new(n[0], n[1], n[2], n[3]));
                    }
                } }
            _ => a.prefs.read(k, v),
        }
    }
}
#[test]
fn manual_updates_survive_reopening() {
    let mut a = App::new(1.0);
    load_text(&mut a, "updates=1\nchecked=87654\n", &mut None, &mut false);
    assert_eq!((a.prefs.updates, a.prefs.checked), (1, 87654));
}
unsafe fn save(h: HWND) {
    let mut p: WINDOWPLACEMENT = std::mem::zeroed();
    p.length = size_of::<WINDOWPLACEMENT>() as u32;
    if GetWindowPlacement(h, &mut p) == 0 { return; }
    let r = p.rcNormalPosition;
    let mut m: MONITORINFO = std::mem::zeroed();
    m.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut m);
    let (dx, dy) = (m.rcWork.left - m.rcMonitor.left, m.rcWork.top - m.rcMonitor.top);
    let max = (p.showCmd == SW_SHOWMAXIMIZED as u32 || p.flags & WPF_RESTORETOMAXIMIZED != 0) as u8;
    let theme = APP.with(|a| a.try_borrow().ok().and_then(|a| a.as_ref().map(|a| (!a.is_live(), THEMES[a.theme].id, a.prefs.text() + &a.hidden_text()))));
    if let Some((demo, theme, prefs)) = theme {
        let Some(f) = settings_file(demo) else { return };
        if UNREAD.load(std::sync::atomic::Ordering::Relaxed) { return; }
        if let Err(e) = settings::write(&f, &format!("theme={theme}\nmax={max}\nrect={},{},{},{}\n{prefs}", r.left + dx, r.top + dy, r.right - r.left, r.bottom - r.top)) { problems::note(problem_list::Problem::SettingsSave, &e); }
    }
}

unsafe fn frame(h: HWND) -> i32 { let d = GetDpiForWindow(h); GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d) }
fn xy(l: LPARAM) -> (i32, i32) { (l as i16 as i32, (l >> 16) as i16 as i32) }
unsafe fn client(h: HWND, l: LPARAM) -> (i32, i32) { let (x, y) = xy(l); let mut p = POINT { x, y }; ScreenToClient(h, &mut p); (p.x, p.y) }

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let down = |k: u16| GetKeyState(k as i32) < 0;
    match m {
        // Keep Windows' own side and bottom borders (resizing, shadow, snapping); take over the top.
        WM_GETOBJECT => if let Some(r) = access::ask(h, wp, lp) { return r; },
        access::WM_ACCESS => {
            if wp != access::LOOK && access::takes_clicks(h) { with(h, |a| a.told(wp, lp as u64)); redraw(h); }
            access::looked(with(h, |a| a.describe()));
            return 0;
        }
        WM_SETFOCUS => access::front(),
        WM_NCCALCSIZE => {
            let r = lp as *mut RECT;
            let top = (*r).top;
            DefWindowProcW(h, m, wp, lp);
            (*r).top = top + if IsZoomed(h) != 0 { frame(h) } else { 0 };
            return 0;
        }
        WM_NCHITTEST => {
            let d = DefWindowProcW(h, m, wp, lp);
            if d != HTCLIENT as isize { return d; }
            let (x, y) = client(h, lp);
            let mut c: RECT = std::mem::zeroed();
            GetClientRect(h, &mut c);
            let f = frame(h);
            if IsZoomed(h) == 0 && y < f { return if x < f { HTTOPLEFT } else if x >= c.right - f { HTTOPRIGHT } else { HTTOP } as isize; }
            let hit = with(h, |a| (a.at(x, y), y < a.cv.px(ui::TOP)));
            return match hit { Some((Some(Act::Max), _)) => HTMAXBUTTON, Some((None, true)) => HTCAPTION, _ => HTCLIENT } as isize;
        }
        WM_NCMOUSEMOVE => {
            let (x, y) = client(h, lp);
            if with(h, |a| a.mouse_move(x, y)) == Some(true) { redraw(h); }
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
        }
        // Windows 11 shows its snap menu over the maximize button, so clicks on it arrive here.
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if wp == HTMAXBUTTON as usize => { with(h, |a| a.press = Some(Act::Max)); return 0; }
        WM_NCLBUTTONUP if wp == HTMAXBUTTON as usize => { with(h, |a| if a.press.take() == Some(Act::Max) { a.act(Act::Max) }); return 0; }
        WM_NCMOUSELEAVE | WM_MOUSELEAVE => { if with(h, |a| a.mouse_move(-1, -1)) == Some(true) { redraw(h); } return 0; }
        WM_MOUSEMOVE => {
            let (x, y) = xy(lp);
            if with(h, |a| a.mouse_move(x, y)) == Some(true) { redraw(h); }
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => { SetCapture(h); let (x, y) = xy(lp); with(h, |a| a.mouse_down(x, y)); redraw(h); return 0; }
        WM_LBUTTONUP => { let (x, y) = xy(lp); with(h, |a| a.mouse_up(x, y)); ReleaseCapture(); redraw(h); return 0; }
        // Right-click, the menu key and Shift+F10.
        WM_CONTEXTMENU => {
            if lp == -1 { with(h, |a| a.menu_key()); } else { let (x, y) = client(h, lp); with(h, |a| a.right_click(x, y)); }
            redraw(h);
            return 0;
        }
        WM_MOUSEWHEEL => { with(h, |a| a.wheel((wp >> 16) as i16 as f32 / 120.0)); redraw(h); return 0; }
        WM_KEYDOWN => { with(h, |a| if wp == VK_TAB as usize { a.tab(down(VK_SHIFT)); } else { a.key(wp as u32, down(VK_CONTROL)); }); redraw(h); return 0; }
        WM_CHAR => { if let Some(c) = char::from_u32(wp as u32) { with(h, |a| a.typed(c)); redraw(h); } return 0; }
        WM_ACTIVATE => { with(h, |a| { a.focused = wp & 0xffff != 0; if a.focused { a.refresh(); } }); redraw(h); }
        WM_SIZE => {
            if wp == SIZE_MINIMIZED as usize { return 0; }
            with(h, |a| { a.maximized = wp == SIZE_MAXIMIZED as usize; a.cv.resize(lp as i32 & 0xffff, (lp >> 16) as i32 & 0xffff); });
            redraw(h);
            return 0;
        }
        WM_DPICHANGED => {
            let dpi = (wp & 0xffff) as f32 / 96.0;
            with(h, |a| a.cv.set_scale(dpi));
            let r = &*(lp as *const RECT);
            SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            return 0;
        }
        WM_GETMINMAXINFO => {
            let s = GetDpiForWindow(h) as f32 / 96.0;
            let work = work_area(h);
            (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: ((MIN.0 * s) as i32).min(work.right - work.left), y: ((MIN.1 * s) as i32).min(work.bottom - work.top) };
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let strip = ps.rcPaint.bottom;
            // Only the title bar asked to be drawn: the rest is still there.
            with(h, |a| { a.cv.listen = access::on(); if strip <= a.cv.px(ui::TOP) && a.ready { a.breathe(); } else { a.render(); a.ready = true; } BitBlt(dc, 0, 0, a.cv.w, strip.clamp(0, a.cv.h), a.cv.dc, 0, 0, SRCCOPY); });
            EndPaint(h, &ps);
            if with(h, |a| strip > a.cv.px(ui::TOP)) == Some(true) { access::drawn(|| with(h, |a| a.as_drawn())); }
            return 0;
        }
        WM_DROPFILES => {
            use windows_sys::Win32::UI::Shell::{DragFinish, DragQueryFileW, HDROP};
            let d = wp as HDROP;
            let mut b = [0u16; 1024];
            let n = DragQueryFileW(d, 0, b.as_mut_ptr(), b.len() as u32) as usize;
            DragFinish(d);
            let p = String::from_utf16_lossy(&b[..n.min(b.len())]);
            // Anything else is left alone.
            if is_setup(&p) { start_watch(h, p); }
            return 0;
        }
        WM_COPYDATA => {
            use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
            let d = &*(lp as *const COPYDATASTRUCT);
            // Going already: the one that asks opens a window of its own.
            if GOING.get() { return 0; }
            if d.cbData > 65536 || d.lpData.is_null() && d.cbData > 0 { return 0; }
            let b = if d.cbData == 0 { &[][..] } else { std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize) };
            let p: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
            // A demo can't do any of it. Then the one that asks opens a window of its own.
            if with(h, |a| a.is_live()) == Some(false) { return 0; }
            if let Some(how) = forward(IsIconic(h) != 0, IsWindowVisible(h) != 0) { ShowWindow(h, how); }
            SetForegroundWindow(h);
            TAKEN.set(Some(GetTickCount()));
            asked(h, d.dwData, String::from_utf16_lossy(&p));
            return 1;
        }
        setup::WM_BUSY => return with(h, |a| a.busy()).unwrap_or(true) as isize,
        WM_NEWS => { if with(h, |a| a.news()) == Some(true) { redraw(h); } return 0; }
        // Started again since the person asked to close: the window stays, with the setup to watch or whatever else that start
        // brought. Not when a setup is about to replace or remove Shimatsu.
        WM_CLOSE => {
            let asked = ASKED.take().unwrap_or_else(asked_at);
            if wp != setup::REPLACING && overtook(TAKEN.get(), asked, GetTickCount()) { return 0; }
            GOING.set(true);
        }
        WM_ENDSESSION => { if wp != 0 { GOING.set(true); save(h); problems::finish(); } return 0; }
        WM_DESTROY => { GOING.set(true); access::close(h); save(h); with(h, |a| if let Some(l) = &a.live { l.close(); }); problems::finish(); PostQuitMessage(0); return 0; }
        _ => {}
    }
    DefWindowProcW(h, m, wp, lp)
}

fn main() {
    // From System32 only, never beside the exe.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32); }
    let args: Vec<String> = std::env::args().collect();
    // The administrator helper: no window, it only serves the window that started it.
    if args.get(1).is_some_and(|a| a == "--helper") {
        let pid = args.get(2).and_then(|p| p.parse().ok()).unwrap_or(0);
        std::process::exit(shimatsu_remove::helper::serve_for(pid, args.get(3).map_or("", |s| s), args.get(4).map_or("", |s| s)));
    }
    // Automatic watching, if it's turned on: the icon in the tray, and its helper.
    if args.get(1).is_some_and(|a| a == tray::ALWAYS) { return tray::stay(); }
    if args.get(1).is_some_and(|a| a == tray::LOOK) { std::process::exit(tray::look(args.get(2).map_or("", |s| s))); }
    #[cfg(feature = "try")]
    if args.get(1).is_some_and(|a| a == "--always-try") && std::env::var("USERNAME").is_ok_and(|u| u == "WDAGUtilityAccount") { println!("{} {}", match args.get(2).map_or("", |s| s) { "on" => tray::turn_on(), "off" => tray::turn_off(), _ => true }, tray::is_on()); return; }
    // Shimatsu's own setup and uninstaller.
    words::speak(None);
    if let Some(c) = setup::from_args(&args) { std::process::exit(c as i32); }
    let exe = std::env::current_exe().unwrap_or_default();
    if let Some(m) = setup::mode(&args, &exe) {
        let mut a = App::new(1.0);
        load(&mut a, false);
        words::speak(None);
        std::process::exit(setup::run(m, args.iter().any(|a| a == "--quiet"), a.theme, (a.prefs.motion != 0).then_some(())));
    }
    if let Some(i) = args.iter().position(|a| a == "--film") { let d = PathBuf::from(args.get(i + 1).map_or("film", |s| s)); let _ = std::fs::create_dir_all(&d); return setup::film(&d); }
    if let Some(i) = args.iter().position(|a| a == "--shots") { return shots(PathBuf::from(args.get(i + 1).map_or("shots", |s| s))); }
    // The trials keep the problem log too, so it can be searched for names afterwards.
    #[cfg(feature = "try")]
    if args.iter().any(|a| a.ends_with("-try") || a == "--try") && std::env::var("USERNAME").is_ok_and(|u| u == "WDAGUtilityAccount") { keep_log(); if args.iter().any(|a| a == "--fall") { let s = args.join(" "); panic!("fell over {s}"); } }
    #[cfg(feature = "try")]
    if let Some(i) = args.iter().position(|a| a == "--watch-try") { return try_watch(PathBuf::from(args.get(i + 1).map_or("try", |s| s)), args.get(i + 2).cloned().unwrap_or_default(), args.get(i + 3).cloned().unwrap_or_default()); }
    #[cfg(feature = "try")]
    if let Some(i) = args.iter().position(|a| a == "--page-try") { return try_pages(PathBuf::from(args.get(i + 1).map_or("try", |s| s)), &args[(i + 2).min(args.len())..]); }
    #[cfg(feature = "try")]
    if let Some(i) = args.iter().position(|a| a == "--try") { return try_live(PathBuf::from(args.get(i + 1).map_or("try", |s| s)), args.get(i + 2).cloned().unwrap_or_default()); }
    let demo = args.iter().any(|a| a == "--demo");
    let after = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let (what, path) = if let Some(p) = after("--watch") { (WATCH, p) } else if let Some(p) = after("--remove-link") { (LINK, p) } else if args.get(1).is_some_and(|a| a == tray::NOTED) { (NOTED, args.get(2).cloned().unwrap_or_default()) } else if args.iter().any(|a| a == "--settings") { (SETTINGS, String::new()) } else { (FRONT, String::new()) };
    // From before the look until the window is there, no other start looks. A window that takes long holds nobody up.
    let turn = if demo { None } else { turn::wait("Local\\Shimatsu.Open", 2000) };
    if !demo && unsafe { pass_on(what, &path) } { return; }
    let ended = !demo && keep_log();
    if !demo { tray::tell_trouble(); tray::revive(); std::thread::spawn(|| update::sweep(&std::env::temp_dir(), std::time::Duration::from_secs(86_400))); }
    unsafe {
        let mut app = App::new(GetDpiForSystem() as f32 / 96.0);
        let (rect, max) = load(&mut app, demo);
        app.speak();
        if let Some(t) = args.iter().position(|a| a == "--theme").and_then(|i| args.get(i + 1)).and_then(|id| THEMES.iter().position(|t| t.id == id)) { app.theme = t; }
        let mut anim = 1;
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut anim as *mut _ as *mut _, 0);
        app.sys_smooth = anim != 0;
        app.smooth = app.sys_smooth && app.prefs.motion == 0;

        let inst = GetModuleHandleW(null());
        let wc = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: inst, hIcon: app_icons().0, hIconSm: app_icons().1, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: CLASS, ..std::mem::zeroed() };
        RegisterClassExW(&wc);
        let s = app.cv.scale;
        let mut work: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut _ as *mut _, 0);
        let (ww, wh) = (work.right - work.left, work.bottom - work.top);
        let (dw, dh) = (((SIZE.0 * s) as i32).min(ww), ((SIZE.1 * s) as i32).min(wh));
        let r = rect.and_then(|r| {
            let m = MonitorFromRect(&RECT { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() }, MONITOR_DEFAULTTONULL);
            let mut i: MONITORINFO = std::mem::zeroed();
            i.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(m, &mut i) == 0 { return None; }
            let (mut dx, mut dy) = (0, 0);
            let scale = if GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) >= 0 && dx > 0 { dx as f32 / 96.0 } else { s };
            Some(fit(r, i.rcWork, scale))
        }).unwrap_or(R::new(work.left + (ww - dw) / 2, work.top + (wh - dh) / 2, dw, dh));
        let h = CreateWindowExW(0, CLASS, w!("Shimatsu"), WS_OVERLAPPEDWINDOW | if max { WS_MAXIMIZE } else { 0 }, r.x, r.y, r.w, r.h, null_mut(), null_mut(), inst, null());
        if h.is_null() { return; }
        // Also when this window has administrator rights and the one who asks has none.
        ChangeWindowMessageFilterEx(h, setup::WM_BUSY, MSGFLT_ALLOW, null_mut());
        let scale = GetDpiForWindow(h) as f32 / 96.0;
        if scale != app.cv.scale { app.cv.set_scale(scale); }
        let mut c: RECT = std::mem::zeroed();
        GetClientRect(h, &mut c);
        app.cv.resize(c.right, c.bottom);
        if !demo {
            let hv = h as isize;
            let live = live::start(move || { PostMessageW(hv as HWND, WM_NEWS, 0, 0); });
            // A setup can be dropped on the window, to watch it install.
            windows_sys::Win32::UI::Shell::DragAcceptFiles(h, 1);
            let mut real = App::with_live(app.cv.scale, live);
            (real.theme, real.smooth, real.sys_smooth, real.prefs) = (app.theme, app.smooth, app.sys_smooth, app.prefs);
            real.hidden = app.hidden;
            real.tidy();
            real.daily();
            if ended { real.notice = Some("Last time, Shimatsu ended without closing. Settings has more, under Problems.".into()); }
            if UNREAD.load(std::sync::atomic::Ordering::Relaxed) { real.notice = Some("Shimatsu couldn't read its settings this time. They stay as they are; what you change now isn't kept.".into()); }
            real.cv.resize(c.right, c.bottom);
            app = real;
        }
        if what == SETTINGS { app.act(Act::Page(Page::Settings)); }
        APP.with(|a| *a.borrow_mut() = Some(app));
        frame_colors(h);
        // Opened by the person, so never as only a button on the taskbar, even if it was closed minimized.
        ShowWindow(h, if max { SW_SHOWMAXIMIZED } else { SW_SHOW });
        UpdateWindow(h);
        drop(turn);
        if !demo { asked(h, what, path); }
        let mut msg: MSG = std::mem::zeroed();
        let mut last = Instant::now();
        let born = Instant::now();
        loop {
            with(h, |a| a.life = Some(born.elapsed().as_secs_f32()));
            // In front, the title bar lives: 25 times a second, and only its own strip is drawn.
            if with(h, |a| !a.moving() && a.breathing()) == Some(true) && IsIconic(h) == 0 && PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE) == 0 {
                MsgWaitForMultipleObjects(0, null(), 0, 40, QS_ALLINPUT);
                if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE) == 0 {
                    let mut r: RECT = std::mem::zeroed();
                    GetClientRect(h, &mut r);
                    r.bottom = with(h, |a| a.cv.px(ui::TOP)).unwrap_or(0);
                    InvalidateRect(h, &r, 0);
                    UpdateWindow(h);
                    continue;
                }
            }
            // Idle: sleep until a message. Something moving: one frame per screen refresh.
            if with(h, |a| a.moving()) == Some(true) && IsIconic(h) == 0 {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if msg.message == WM_QUIT { return; }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let dt = last.elapsed().as_secs_f32().min(0.05);
                last = Instant::now();
                with(h, |a| a.step(dt));
                redraw(h);
                UpdateWindow(h);
                DwmFlush();
                continue;
            }
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 { return; }
            last = Instant::now();
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// `--shots <folder>`: pictures of every theme and page, drawn without a window, as the plan's test for step 6.
fn shots(dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    setup::shots(&dir);
    let (w, h) = (1980, 1218);
    let snap = |a: &mut App, name: &str| { let t0 = Instant::now(); a.render(); let ms = t0.elapsed().as_secs_f64() * 1000.0; a.cv.png(&dir.join(format!("{name}.png"))); println!("{name}: drawn in {ms:.1} ms"); };
    let fresh = |theme: usize| { let mut a = App::new(1.5); a.cv.resize(w, h); a.theme = theme; a };
    for (i, t) in THEMES.iter().enumerate() {
        let mut a = fresh(i);
        snap(&mut a, &format!("main-{}", t.id));
        if i < 2 { if let Some((x, y)) = a.spot(Act::Pick(3)) { a.right_click(x, y); snap(&mut a, &format!("menu-{}", t.id)); a.act(Act::MenuClose); } }
        if i < 2 {
            let mut hidden = fresh(i);
            hidden.act(Act::Visibility(hidden.sel));
            hidden.act(Act::Filter(5));
            snap(&mut hidden, &format!("hidden-{}", t.id));
        }
        if i == 0 {
            let mut keys = fresh(i);
            keys.render();
            keys.tab(false);
            snap(&mut keys, "keyboard");
            keys.progs[keys.sel].folder = "Sample folder ".repeat(90);
            keys.render();
            keys.key(0x22, true);
            snap(&mut keys, "details");
        }
        // Every page in the first two themes, and the leftovers in all, because they use every kind's colour.
        a.act(Act::Page(Page::Leftovers));
        snap(&mut a, &format!("left-{}", t.id));
        if i < 2 {
            for (p, n) in [(Page::Watch, "watch"), (Page::History, "hist"), (Page::Startup, "startup"), (Page::Settings, "settings")] { a.act(Act::Page(p)); snap(&mut a, &format!("{n}-{}", t.id)); }
            // The removal, frame by frame.
            let mut a = fresh(i);
            a.act(Act::Uninstall);
            let mut tt = 0.0;
            for (k, at) in [0.08f32, 0.2, 0.4, 0.6, 0.85, 1.0].into_iter().enumerate() {
                a.step(at - tt);
                tt = at;
                snap(&mut a, &format!("going-{}-{k}", t.id));
            }
            // A finished clean-up.
            let mut a = fresh(i);
            a.act(Act::Page(Page::Leftovers));
            a.act(Act::CleanUp);
            snap(&mut a, &format!("cleaned-{}", t.id));
        }
    }
    // The problem log, with entries as it would write them.
    for (i, n) in [(0usize, 2), (1, 0)] {
        use problem_list::Problem::{SettingsSave, UninstallerStart};
        let mut a = fresh(i);
        a.act(Act::Page(Page::Settings));
        let list: Vec<problems::Shown> = [(UninstallerStart, "live.rs 501", 1, ""), (SettingsSave, "main.rs 158", 3, "Windows error 112")].into_iter().take(n).map(|(p, spot, times, detail)| { let (place, what, fix) = p.words(); problems::Shown { when: "2026-12-12 16:40".into(), version: "1.0.0".into(), place, what, fix, code: p as u16, detail: detail.into(), spot: spot.into(), times } }).collect();
        let report = list.iter().map(|e| format!("\n{}  Shimatsu {}\n{}: {}\ncode {}, {}\n", e.when, e.version, e.place, e.what, e.code, e.spot)).collect::<String>();
        a.problems = Some(ui::Problems { list, report: format!("Shimatsu 1.0.0, Windows 10.0.26300\n{report}"), on: true, here: true, stuck: n == 0 });
        snap(&mut a, &format!("problems-{n}"));
    }
    // Automatic watching: the page with lists it made, the switch, and what it says when something is off.
    for (i, th) in THEMES.iter().enumerate() {
        let on = tray::State { can: true, on: true, runs: true, ..Default::default() };
        let mut a = fresh(i);
        (a.records, a.always, a.page) = (demo::lists(), on, Page::Watch);
        snap(&mut a, &format!("always-watch-{}", th.id));
        a.page = Page::Settings;
        a.scroll = 9000.0;
        a.render();
        a.scroll = a.room;
        snap(&mut a, &format!("always-set-{}", th.id));
        if i > 0 { continue; }
        for (n, s) in [("off", tray::State { can: true, ..Default::default() }), ("paused", tray::State { paused: true, ..on }), ("ended", tray::State { runs: false, ..on }), ("barred", tray::State { can: true, barred: true, ..Default::default() }), ("failed", tray::State { can: true, failed: true, ..Default::default() }), ("admin", tray::State { admin: true, ..Default::default() }), ("portable", tray::State::default())] {
            a.always = s;
            a.page = Page::Settings;
            a.scroll = 9000.0;
            a.render();
            a.scroll = a.room;
            snap(&mut a, &format!("always-{n}"));
        }
        (a.page, a.scroll, a.always) = (Page::Watch, 0.0, tray::State { can: true, ..Default::default() });
        snap(&mut a, "always-watch-off");
    }
    for i in 0..2 {
        let mut a = fresh(i);
        a.act(Act::Page(Page::Settings));
        a.scroll = 9000.0;
        a.render();
        a.scroll = a.room;
        snap(&mut a, &format!("about-{i}"));
        a.act(Act::Extensions);
        snap(&mut a, &format!("extensions-{i}"));
        a.act(Act::Extensions);
        a.act(Act::Legal(true));
        snap(&mut a, &format!("licences-{i}"));
    }
    // What's in the box, and the question before anything of it goes for good.
    for i in 0..2 {
        let mut a = fresh(i);
        a.act(Act::Page(Page::History));
        a.act(Act::HRow(1));
        snap(&mut a, &format!("box-open-{i}"));
        a.act(Act::Erase(1));
        snap(&mut a, &format!("box-one-{i}"));
        a.act(Act::EraseNo);
        a.act(Act::EraseAll);
        snap(&mut a, &format!("box-all-{i}"));
        a.act(Act::EraseYes);
        snap(&mut a, &format!("box-empty-{i}"));
        let mut a = fresh(i);
        a.act(Act::Clear);
        snap(&mut a, &format!("list-save-{i}"));
    }
    // What moves: the title bar, and the petals after a clean-up.
    for (i, at) in [(0usize, 11.45f32), (1, 5.0), (2, 22.4), (8, 7.0)] {
        let mut a = fresh(i);
        (a.life, a.smooth) = (Some(at), true);
        snap(&mut a, &format!("life-{}", THEMES[i].id));
        a.act(Act::Page(Page::Leftovers));
        a.act(Act::CleanUp);
        a.party = Some(Instant::now() - std::time::Duration::from_millis(550));
        std::thread::sleep(std::time::Duration::from_millis(400));
        snap(&mut a, &format!("party-{}", THEMES[i].id));
        let t0 = Instant::now();
        for _ in 0..50 { a.breathe(); }
        println!("the title bar alone: {:.2} ms", t0.elapsed().as_secs_f64() * 20.0);
    }
    // Small window and Windows' plain 100% scale.
    let mut a = App::new(1.0);
    a.cv.resize(MIN.0 as i32, MIN.1 as i32);
    snap(&mut a, "small-shinobi");
    a.act(Act::Page(Page::Leftovers));
    snap(&mut a, "small-left-shinobi");
    // Looking for something.
    let mut a = fresh(0);
    a.act(Act::Find);
    for c in "ma".chars() { a.typed(c); }
    snap(&mut a, "find-shinobi");
    let mut a = fresh(1);
    a.act(Act::Filter(1));
    a.act(Act::Pick(7));
    snap(&mut a, "filter-susuharai");
    // The settings couldn't be saved: the window asks before anything is uninstalled.
    let mut a = fresh(0);
    a.stage = Some(live::Stage::Unsaved { name: a.progs[4].name.clone(), why: "The administrator part wasn't allowed.".into(), ask: 0 });
    snap(&mut a, "unsaved-shinobi");
}

/// `--try <folder> <names>`: the real window without a screen, only inside Windows Sandbox. Ticks the programs
/// whose names contain one of the comma-separated words, removes them, cleans up, undoes, and draws each stage.
#[cfg(feature = "try")]
fn try_live(dir: PathBuf, names: String) {
    let sandbox = std::env::var("USERNAME").is_ok_and(|u| u == "WDAGUtilityAccount") && std::path::Path::new(r"C:\in\agent.ps1").exists();
    if !sandbox { eprintln!("This only runs inside Windows Sandbox."); std::process::exit(9); }
    let _ = std::fs::create_dir_all(&dir);
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let live = live::start(move || { let _ = tx.send(()); });
    let mut a = App::with_live(1.5, live);
    a.cv.resize(1980, 1218);
    // Other choices than Settings' own, such as "tick=1 quiet=2".
    for (k, v) in std::env::var("SHIMATSU_TRY_SET").unwrap_or_default().split_whitespace().filter_map(|p| p.split_once('=')) { a.prefs.read(k, v); }
    let mut n = 0;
    let mut snap = |a: &mut App, name: &str| { n += 1; a.render(); a.cv.png(&dir.join(format!("{n:02}-{name}.png"))); println!("picture {n:02}-{name}"); };
    // Each new stage once, so the log shows what happened: who ran it, with which rights.
    let seen = std::cell::RefCell::new(String::new());
    let log = |a: &App| {
        let k = match &a.stage { Some(live::Stage::Running { name, quiet, raised, .. }) => format!("running {name}, quiet {quiet}, administrator rights {raised}"), Some(s) => format!("{s:?}"), None => return };
        if *seen.borrow() != k { println!("  stage: {k}"); *seen.borrow_mut() = k; }
    };
    let pump = |a: &mut App, rx: &std::sync::mpsc::Receiver<()>, until: &dyn Fn(&App) -> bool, secs: u64| {
        let t0 = Instant::now();
        while !until(a) && t0.elapsed().as_secs() < secs { let _ = rx.recv_timeout(std::time::Duration::from_millis(300)); a.news(); log(a); }
        a.news();
    };
    pump(&mut a, &rx, &|a| !a.loading, 180);
    pump(&mut a, &rx, &|_| false, 8);
    println!("{} programs listed", a.progs.len());
    snap(&mut a, "list");
    let words: Vec<String> = names.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect();
    for i in 0..a.progs.len() { if words.iter().any(|w| a.progs[i].name.to_lowercase().contains(w)) && a.progs[i].tag != demo::Tag::Shared { a.progs[i].ticked = true; } }
    println!("ticked: {:?}", a.progs.iter().filter(|p| p.ticked).map(|p| p.name.clone()).collect::<Vec<_>>());
    if let Some(i) = a.progs.iter().position(|p| p.ticked) { a.act(Act::Pick(i)); }
    snap(&mut a, "ticked");
    a.act(Act::Uninstall);
    let mut k = 0;
    let t0 = Instant::now();
    while a.stage.is_some() && t0.elapsed().as_secs() < 1800 {
        pump(&mut a, &rx, &|a| a.stage.is_none(), 4);
        if a.stage.is_some() && k < 6 { k += 1; snap(&mut a, "removing"); }
        if let Some(live::Stage::Hung { .. }) = a.stage { println!("still running: answering stop"); a.act(Act::StopIt); }
        if let Some(live::Stage::Unsaved { why, .. }) = &a.stage { println!("settings couldn't be saved: {why} Answering leave it"); a.act(Act::StopIt); }
    }
    while a.going.is_some() || !a.queue.is_empty() { a.step(0.05); }
    for d in &a.done { println!("{}: {:?}, {} found", d.program.name, d.outcome, d.found.len()); }
    snap(&mut a, "leftovers");
    for (g, grp) in a.groups.clone().iter().enumerate() { a.groups[g].open = true; for it in &grp.items { println!("  [{}] {} | {} | {}", if it.ticked { "x" } else { " " }, KINDS_NAME(grp.kind), it.place, it.says); } }
    snap(&mut a, "leftovers-open");
    if let Some((x, y)) = a.spot(Act::Item(0, 0)) { a.rest(x, y); snap(&mut a, "leftovers-tip"); a.right_click(x, y); snap(&mut a, "leftovers-menu"); a.act(Act::MenuClose); }
    // As a person might: tick what was only probably theirs too.
    for g in a.groups.iter_mut() { for it in g.items.iter_mut() { if !it.locked { it.ticked = true; } } }
    if std::env::args().any(|a| a == "--pause") { std::thread::sleep(std::time::Duration::from_secs(6)); }
    a.act(Act::CleanUp);
    pump(&mut a, &rx, &|a| a.stage.is_none(), 300);
    println!("cleaned: {:?}; stayed: {:?}", a.cleaned, a.stays);
    snap(&mut a, "cleaned");
    if !a.busy.is_empty() {
        // Something was open in a program: as a person might, have it closed and try again.
        println!("open in: {:?}", a.busy);
        a.act(Act::CloseRetry);
        pump(&mut a, &rx, &|a| a.stage.is_none(), 120);
        println!("after closing: cleaned {:?}; stayed: {:?}; still open in {:?}", a.cleaned, a.stays, a.busy);
        snap(&mut a, "closed-and-cleaned");
    }
    pump(&mut a, &rx, &|_| false, 3);
    a.act(Act::Page(Page::Programs));
    snap(&mut a, "list-after");
    a.act(Act::Page(Page::History));
    snap(&mut a, "history");
    for (i, h) in a.history.iter().enumerate() { println!("history {i}: {} | {} | {}", h.name, h.what, h.left); }
    if !a.history.is_empty() && std::env::var_os("SHIMATSU_TRY_NOUNDO").is_none() {
        // As if it was installed again meanwhile: a newer file where the old one was.
        let newer = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(r"Mado Swap\a.ini")).filter(|_| words.iter().any(|w| w == "mado swap"));
        if let Some(f) = &newer { let _ = std::fs::create_dir_all(f.parent().unwrap()); let _ = std::fs::write(f, "new=1"); }
        for _ in 0..2 {
            a.act(Act::Undo(0));
            pump(&mut a, &rx, &|a| a.stage.is_none(), 300);
            pump(&mut a, &rx, &|_| false, 4);
            println!("undo: {:?}", a.notice);
            snap(&mut a, "undone");
            let Some(f) = &newer else { break };
            println!("undo: now in its place: {:?}", std::fs::read_to_string(f).ok());
        }
    }
}
/// `--page-try <folder> <what> …`: the real window's other pages without a screen, only inside Windows Sandbox. Each `what`:
/// `startup`, `turn:<name>`, `old`, `old-clean:<word>` (ticks what has the word in it, into the box), `history`, `undo:<number>`, `link:<shortcut>`, `settings`.
#[cfg(feature = "try")]
fn try_pages(dir: PathBuf, what: &[String]) {
    let sandbox = std::env::var("USERNAME").is_ok_and(|u| u == "WDAGUtilityAccount") && std::path::Path::new(r"C:\in\agent.ps1").exists();
    if !sandbox { eprintln!("This only runs inside Windows Sandbox."); std::process::exit(9); }
    let _ = std::fs::create_dir_all(&dir);
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let live = live::start(move || { let _ = tx.send(()); });
    let mut a = App::with_live(1.5, live);
    a.cv.resize(1980, 1218);
    let pump = |a: &mut App, until: &dyn Fn(&App) -> bool, secs: u64| {
        let t0 = Instant::now();
        let mut last = String::new();
        while !until(a) && t0.elapsed().as_secs() < secs {
            let _ = rx.recv_timeout(std::time::Duration::from_millis(200));
            a.news();
            if let Some(s) = &a.stage { let s = format!("{s:?}"); if s != last { println!("  stage: {s}"); last = s; } }
        }
        a.news();
    };
    pump(&mut a, &|a| !a.loading, 180);
    pump(&mut a, &|_| false, 3);
    for (n, w) in what.iter().enumerate() {
        let (k, v) = w.split_once(':').unwrap_or((w, ""));
        println!("## {w}");
        let t0 = Instant::now();
        match k {
            "startup" | "turn" => {
                a.starts.clear();
                a.act(Act::Page(Page::Startup));
                pump(&mut a, &|a| !a.starts.is_empty(), 60);
                if k == "turn" {
                    if let Some(i) = a.starts.iter().position(|s| s.name.eq_ignore_ascii_case(v)) {
                        a.act(Act::Start(i));
                        pump(&mut a, &|a| a.stage.is_none(), 200);
                        pump(&mut a, &|_| false, 1);
                    } else { println!("not there"); }
                    println!("notice: {:?}", a.notice);
                }
                for s in &a.starts { println!("  [{}]{} {} | {} | {}", if s.on { "on" } else { "off" }, if s.locked { " locked" } else { "" }, s.name, s.program, s.how); }
            }
            "old" | "old-clean" => {
                if k == "old" {
                    a.act(Act::Page(Page::Leftovers));
                    a.act(Act::FindOld);
                    a.render();
                    a.cv.png(&dir.join(format!("{n:02}-looking.png")));
                    pump(&mut a, &|a| a.stage.is_none(), 300);
                    println!("took {:.1} s", t0.elapsed().as_secs_f32());
                } else {
                    for it in a.groups.iter_mut().flat_map(|g| g.items.iter_mut()) { it.ticked = !it.locked && (it.place.contains(v) || it.name.contains(v)); }
                    a.act(Act::CleanUp);
                    pump(&mut a, &|a| a.stage.is_none(), 200);
                    println!("cleaned: {:?}; stayed: {:?}; notice: {:?}", a.cleaned, a.stays, a.notice);
                }
                for g in a.groups.iter_mut() { g.open = true; }
                for g in &a.groups { for it in &g.items { println!("  [{}] {} | {} | {}", if it.ticked { "x" } else { " " }, KINDS_NAME(g.kind), it.place, it.says); } }
            }
            // Deletes one line of History for good, or with `all` everything.
            "erase" => {
                a.act(Act::Page(Page::History));
                pump(&mut a, &|_| false, 1);
                for h in &a.history { println!("  in it: {} | {:?} | {:?}", h.name, h.job, h.things); }
                a.act(if v == "all" { Act::EraseAll } else { Act::Erase(v.parse().unwrap_or(0)) });
                a.render();
                a.cv.png(&dir.join("erase-asks.png"));
                a.act(Act::EraseYes);
                pump(&mut a, &|a| a.stage.is_none(), 200);
                pump(&mut a, &|_| false, 1);
                println!("notice: {:?}", a.notice);
                for (i, h) in a.history.iter().enumerate() { println!("  {i}: {} | {} | {:?}", h.name, h.what, h.job); }
            }
            "save" => { a.save_list(v); println!("notice: {:?}", a.notice); }
            "history" | "undo" => {
                a.act(Act::Page(Page::History));
                pump(&mut a, &|_| false, 1);
                if k == "undo" { a.act(Act::Undo(v.parse().unwrap_or(0))); pump(&mut a, &|a| a.stage.is_none(), 200); pump(&mut a, &|_| false, 1); println!("notice: {:?}", a.notice); }
                for (i, h) in a.history.iter().enumerate() { println!("  {i}: {} | {} | {} | {:?}", h.name, h.what, h.left, h.job); }
            }
            "link" => { a.show_link(v); println!("picked {:?}, find {:?}, notice {:?}", a.progs.get(a.sel).map(|p| p.name.clone()), a.find, a.notice); }
            _ => a.act(Act::Page(Page::Settings)),
        }
        a.render();
        a.cv.png(&dir.join(format!("{n:02}-{k}.png")));
    }
}

/// `--watch-try <folder> <setup> <its words>`: watches a setup install, without a screen, only inside Windows Sandbox.
#[cfg(feature = "try")]
fn try_watch(dir: PathBuf, setup: String, words: String) {
    let sandbox = std::env::var("USERNAME").is_ok_and(|u| u == "WDAGUtilityAccount") && std::path::Path::new(r"C:\in\agent.ps1").exists();
    if !sandbox { eprintln!("This only runs inside Windows Sandbox."); std::process::exit(9); }
    let _ = std::fs::create_dir_all(&dir);
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let live = live::start(move || { let _ = tx.send(()); });
    let mut a = App::with_live(1.5, live);
    a.cv.resize(1980, 1218);
    let t0 = Instant::now();
    let mut n = 0;
    let mut snap = |a: &mut App, name: &str| { n += 1; a.render(); a.cv.png(&dir.join(format!("{n:02}-{name}.png"))); };
    let mut last = String::new();
    let mut pump = |a: &mut App, until: &dyn Fn(&App) -> bool, secs: u64| {
        let t1 = Instant::now();
        while !until(a) && t1.elapsed().as_secs() < secs {
            let _ = rx.recv_timeout(std::time::Duration::from_millis(300));
            a.news();
            let k = match &a.watching { Some(live::Watching::Setup { still, traced, .. }) => format!("setup runs, reported {traced}, running {still:?}"), Some(w) => format!("{w:?}"), None => String::new() };
            if !k.is_empty() && k != last { println!("  {:.1} s: {k}", t0.elapsed().as_secs_f32()); last = k; }
        }
        a.news();
    };
    pump(&mut a, &|a| !a.loading, 180);
    a.act(Act::Page(Page::Watch));
    snap(&mut a, "watch-start");
    a.watch_setup(setup, words);
    pump(&mut a, &|a| matches!(a.watching, Some(live::Watching::Setup { .. })), 120);
    snap(&mut a, "watching");
    pump(&mut a, &|a| a.watching.is_none(), 1800);
    println!("  {:.1} s: done; {:?}", t0.elapsed().as_secs_f32(), a.notice);
    let Some(w) = a.watched.clone() else { println!("nothing watched"); return };
    let r = &w.rec;
    println!("list: {}", r.file.display());
    println!("reported: {}, lost {}, program {:?}, entries {}, certain {}, busy {:?}, its programs {:?}", r.traced, r.lost, w.program.as_ref().map(|p| p.name.clone()), r.entries.len(), r.certain(), r.busy, r.programs);
    let mut by: std::collections::BTreeMap<String, usize> = Default::default();
    for e in &r.entries { *by.entry(format!("{:?} {}", e.sure, if e.new { "new" } else { "changed" })).or_default() += 1; }
    println!("by how sure: {by:?}");
    for f in &w.found { println!("  [{:?}{}] {} | {}", f.group, if f.ticked { ", ticked" } else { "" }, thing_name(&f.thing), f.says); }
    snap(&mut a, "watched");
    // Where each thing is: picked, the tip over a row, and the right-click menu.
    if a.witems.len() > 9 {
        a.act(Act::WRow(8));
        snap(&mut a, "watched-picked");
        if let Some((x, y)) = a.spot(Act::WRow(9)) { a.rest(x, y); snap(&mut a, "watched-tip"); a.right_click(x, y); snap(&mut a, "watched-menu"); a.act(Act::MenuClose); }
    }
    a.scroll = 2000.0;
    snap(&mut a, "watched-end");
    if std::env::var_os("SHIMATSU_TRY_BACK").is_some() {
        // "Take it all back", for a setup that put nothing in Windows' list: the ticked things go into the box.
        // As a person might: write in a file that came with it first.
        if let Some(f) = std::env::var_os("SHIMATSU_TRY_WRITE") { let _ = std::fs::write(f, "my own words"); }
        a.act(Act::TakeBack);
        pump(&mut a, &|a| a.stage.is_none() && !a.done.is_empty(), 120);
        while a.going.is_some() || !a.queue.is_empty() { a.step(0.05); }
        a.act(Act::Page(Page::Leftovers));
        for g in a.groups.iter_mut() { g.open = true; }
        snap(&mut a, "take-back");
        for g in &a.groups { for it in &g.items { println!("  back [{}] {} | {} | {}", if it.ticked { "x" } else { " " }, KINDS_NAME(g.kind), it.place, it.says); } }
        a.act(Act::CleanUp);
        pump(&mut a, &|a| a.stage.is_none() && a.cleaned.is_some(), 120);
        println!("cleaned: {:?}; stayed: {:?}", a.cleaned, a.stays);
        snap(&mut a, "taken-back");
        if std::env::var_os("SHIMATSU_TRY_UNDO").is_some() {
            pump(&mut a, &|_| false, 2);
            println!("history: {} | {}", a.history[0].name, a.history[0].what);
            a.act(Act::Undo(0));
            pump(&mut a, &|a| a.stage.is_none(), 120);
            println!("undo: {:?}", a.notice);
        }
        return;
    }
    a.act(Act::KeepIt);
    snap(&mut a, "watch-after");
}

#[cfg(feature = "try")]
fn thing_name(t: &shimatsu_list::find::Thing) -> String {
    use shimatsu_core::{names::show, reg::known};
    use shimatsu_list::find::Thing;
    match t { Thing::Path(p) => show(p), Thing::Key(k) => known(k), Thing::Value(k, v) => format!("{}|{}", known(k), show(v)), Thing::Service(s) => format!("service {s}"), Thing::Task(t) => format!("task {t}") }
}
#[cfg(feature = "try")]
#[allow(non_snake_case)]
fn KINDS_NAME(k: usize) -> &'static str { demo::KINDS.get(k).copied().unwrap_or("?") }

/// Windows' own box for picking a file: a setup to watch.
fn pick_setup(h: HWND) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut b = vec![0u16; 4096];
    let filter: Vec<u16> = format!("{}\0*.exe;*.msi\0", tr("Setups (*.exe, *.msi)")).encode_utf16().chain([0]).collect();
    let title = wide(tr("Pick a setup to watch"));
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = h;
        o.lpstrFilter = filter.as_ptr();
        o.lpstrFile = b.as_mut_ptr();
        o.nMaxFile = b.len() as u32;
        o.lpstrTitle = title.as_ptr();
        o.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT;
        if GetOpenFileNameW(&mut o) == 0 { return None; }
    }
    let n = b.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&b[..n]))
}

/// Opens File Explorer at a folder, or at the folder of a file with the file picked out. Nothing else is started.
/// Puts text on the clipboard.
fn copy_text(h: HWND, s: &str) -> bool {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows_sys::Win32::Foundation::GlobalFree;
    const CF_UNICODETEXT: u32 = 13;
    let u: Vec<u16> = s.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(h) == 0 { return false; }
        let mut done = false;
        EmptyClipboard();
        let g = GlobalAlloc(GMEM_MOVEABLE, u.len() * 2);
        if !g.is_null() {
            let p = GlobalLock(g) as *mut u16;
            if p.is_null() { GlobalFree(g); } else {
                std::ptr::copy_nonoverlapping(u.as_ptr(), p, u.len());
                GlobalUnlock(g);
                done = !SetClipboardData(CF_UNICODETEXT, g as _).is_null();
                if !done { GlobalFree(g); }
            }
        }
        CloseClipboard();
        done
    }
}
/// Registry Editor opens where it was last, so that is set first: the way Sysinternals' RegJump does it. A new
/// window of it, as one already open wouldn't move. Windows asks for administrator rights as it always does.
fn open_regedit(h: HWND, key: &str) {
    use windows_sys::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    let last = wide(&format!(r"Computer\{key}"));
    let (open, exe, args) = (wide("open"), wide(&format!(r"{}\regedit.exe", shimatsu_core::here::windows())), wide("-m"));
    unsafe {
        if RegSetKeyValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Applets\Regedit"), w!("LastKey"), REG_SZ, last.as_ptr() as *const _, last.len() as u32 * 2) != 0 { return; }
        windows_sys::Win32::UI::Shell::ShellExecuteW(h, open.as_ptr(), exe.as_ptr(), args.as_ptr(), null(), SW_SHOWNORMAL);
    }
}
fn show_in_explorer(p: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let path = std::path::Path::new(p);
    let (file, args) = if path.is_dir() { (p.to_string(), String::new()) } else if path.exists() { ("explorer.exe".to_string(), format!("/select,\"{p}\"")) } else { match path.parent() { Some(d) if d.is_dir() => (d.to_string_lossy().to_string(), String::new()), _ => return } };
    let (f, a, open) = (wide(&file), wide(&args), wide("open"));
    unsafe { ShellExecuteW(null_mut(), open.as_ptr(), f.as_ptr(), if args.is_empty() { null() } else { a.as_ptr() }, null(), SW_SHOWNORMAL); }
}
