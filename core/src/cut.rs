// SPDX-License-Identifier: GPL-3.0-only

//! Marks every place where the power could go. Does nothing in the real program.
//! The trial program sets a number, and at that mark the process ends on the spot, with nothing tidied up.
#[cfg(feature = "cut")]
pub static LEFT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(i64::MAX);

/// Lets the trial program change something at exactly one mark, as if another program did it at that moment.
#[cfg(feature = "cut")]
pub static MEANWHILE: std::sync::Mutex<Option<(i64, fn())>> = std::sync::Mutex::new(None);

#[inline(always)]
pub fn here() {
    #[cfg(feature = "cut")]
    {
        let mut m = MEANWHILE.lock().unwrap();
        if let Some((n, f)) = m.as_mut() { *n -= 1; if *n == 0 { f(); } }
    }
    #[cfg(feature = "cut")]
    if LEFT.fetch_sub(1, std::sync::atomic::Ordering::SeqCst) <= 1 {
        unsafe { windows_sys::Win32::System::Threading::TerminateProcess(windows_sys::Win32::System::Threading::GetCurrentProcess(), 77) };
        loop { std::thread::park(); }
    }
}
