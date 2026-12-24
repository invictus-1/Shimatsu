// SPDX-License-Identifier: GPL-3.0-only

//! One at a time: a named lock between the starts of Shimatsu, and between its setups.
use std::ptr::null;
use windows_sys::Win32::{Foundation::*, System::Threading::*};

/// Held by the thread that got it, until it's dropped. Windows lets go of it if the program ends.
pub struct Turn(HANDLE);
impl Drop for Turn { fn drop(&mut self) { unsafe { ReleaseMutex(self.0); CloseHandle(self.0); } } }

/// Waits for its turn, `ms` at most. None if another still has it then, or if Windows doesn't give it.
pub fn wait(name: &str, ms: u32) -> Option<Turn> {
    unsafe {
        let m = CreateMutexW(null(), 0, crate::wide(name).as_ptr());
        if m.is_null() { return None; }
        // Left behind by one that ended in the middle: its turn is over just the same.
        if matches!(WaitForSingleObject(m, ms), WAIT_OBJECT_0 | WAIT_ABANDONED) { return Some(Turn(m)); }
        CloseHandle(m);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::{atomic::{AtomicUsize, Ordering::SeqCst}, Barrier}, time::{Duration, Instant}};
    fn name(n: &str) -> String { format!("Local\\Shimatsu made-up {n} {}", std::process::id()) }

    /// Two starts at the same moment: each looks for a window, finds none, and makes its own a little later.
    #[test]
    fn of_two_starts_at_once_only_one_makes_a_window() {
        let starts = |turns: bool| {
            let (windows, go) = (AtomicUsize::new(0), Barrier::new(3));
            std::thread::scope(|s| for _ in 0..3 { s.spawn(|| {
                go.wait();
                let _turn = turns.then(|| wait(&name("two"), 2000));
                if windows.load(SeqCst) > 0 { return; }
                std::thread::sleep(Duration::from_millis(100));
                windows.fetch_add(1, SeqCst);
            }); });
            windows.into_inner()
        };
        assert_eq!(starts(false), 3, "what happens without");
        assert_eq!(starts(true), 1);
    }
    #[test]
    fn a_start_is_never_held_up_for_long_and_a_dead_one_holds_nothing() {
        let held = wait(&name("long"), 0).unwrap();
        let t = Instant::now();
        std::thread::scope(|s| s.spawn(|| assert!(wait(&name("long"), 200).is_none())).join().unwrap());
        assert!(t.elapsed() < Duration::from_secs(2));
        drop(held);
        std::thread::spawn(|| std::mem::forget(wait(&name("long"), 0).unwrap())).join().unwrap();
        assert!(wait(&name("long"), 200).is_some(), "the one that had it ended without a word");
    }
}
