// SPDX-License-Identifier: GPL-3.0-only

//! Holding the running file, as a start that already has administrator rights does before it starts itself again.
use shimatsu_remove::run::{hold, no_boxes_ever};
use std::{path::Path, process::Command};
use windows_sys::Win32::{Foundation::*, System::{Diagnostics::Debug::GetErrorMode, Threading::*}};

fn child(exe: &Path, what: &str, flags: u32) -> String {
    use std::os::windows::process::CommandExt;
    let o = Command::new(exe).args(["--exact", "the_other_side", "--nocapture"]).env("HOLD_TEST", what).creation_flags(flags | CREATE_NO_WINDOW).output().unwrap();
    let s = String::from_utf8_lossy(&o.stdout).to_string();
    s.lines().find_map(|l| l.split_once("said: ").map(|l| l.1.to_string())).unwrap_or(format!("nothing: {s}"))
}
/// What the started one finds. Does nothing on its own.
#[test]
fn the_other_side() {
    match std::env::var("HOLD_TEST").as_deref() {
        Ok("hold") => {
            let Some((p, h)) = hold() else { println!("\nsaid: none"); return };
            let to = std::env::temp_dir().join(format!("shimatsu-hold-{}.exe", std::process::id()));
            let ok = std::fs::copy(&p, &to).is_ok();
            let _ = std::fs::remove_file(to);
            unsafe { CloseHandle(h); }
            println!("\nsaid: copied {ok}");
        }
        // The helper's own check: is the one that started it the same program? Here of itself.
        Ok("name") => unsafe {
            let (mut b, mut n) = ([0u16; 1024], 1024u32);
            QueryFullProcessImageNameW(GetCurrentProcess(), 0, b.as_mut_ptr(), &mut n);
            println!("\nsaid: {}|{}", std::env::current_exe().unwrap().display(), String::from_utf16_lossy(&b[..n as usize]));
        },
        Ok("mode") => println!("\nsaid: {}", unsafe { GetErrorMode() }),
        _ => {}
    }
}
#[test]
fn both_sides_may_hold_it_at_once() {
    let (p, h) = hold().unwrap();
    assert_eq!(child(&p, "hold", 0), "copied true");
    unsafe { CloseHandle(h); }
}
/// The helper compares its own path with Windows' name of the window.
#[test]
fn the_held_path_is_the_one_windows_gives() {
    let (p, h) = hold().unwrap();
    let said = child(&p, "name", 0);
    let (a, b) = said.split_once('|').unwrap();
    assert_eq!(a.to_lowercase(), b.to_lowercase());
    unsafe { CloseHandle(h); }
}
/// What the tray part sets for itself goes on to the window it opens, and from there to every uninstaller.
#[test]
fn the_quiet_mode_is_not_handed_on() {
    let exe = std::env::current_exe().unwrap();
    no_boxes_ever();
    assert_ne!(child(&exe, "mode", 0), "0", "this is what is handed on");
    assert_eq!(child(&exe, "mode", CREATE_DEFAULT_ERROR_MODE), "0");
}
