// SPDX-License-Identifier: GPL-3.0-only

//! Starts a program's own uninstaller and follows it until it's really finished. Many uninstallers start a copy of
//! themselves from Temp and end at once, or ask Windows for administrator rights in a second process; those count too.
use std::{collections::HashMap, ptr::null_mut, time::Instant};
use windows_sys::Win32::{
    Foundation::*,
    System::{Diagnostics::ToolHelp::*, JobObjects::*, Threading::*},
};

/// Programs an uninstaller may open on its way out that have nothing to do with it, like a page saying goodbye.
const NOT_IT: [&str; 10] = ["msedge.exe", "chrome.exe", "firefox.exe", "iexplore.exe", "opera.exe", "brave.exe", "vivaldi.exe", "explorer.exe", "notepad.exe", "werfault.exe"];

// JOBOBJECT_BASIC_PROCESS_ID_LIST begins with two DWORDs, even on 64-bit Windows.
#[repr(C)]
struct JobIds { assigned: u32, returned: u32, ids: [usize; 256] }

#[test]
fn what_a_goodbye_page_or_explorer_starts_is_left_alone() {
    let mut r = Running { job: null_mut(), raised: false, root: (1, null_mut()), seen: HashMap::new(), began: Instant::now(), removing: true, incomplete: false, left: HashMap::new() };
    r.seen.insert(1, (100, null_mut(), "unins000.exe".into()));
    r.seen.insert(2, (200, null_mut(), "explorer.exe".into()));
    r.seen.insert(3, (300, null_mut(), "msedge.exe".into()));
    r.left.insert(4, 400);
    assert!(r.counts("unins000.exe") && r.counts("libreoffice.exe") && !r.counts("explorer.exe") && !r.counts("msedge.exe") && !r.counts("notepad.exe"));
    assert_eq!((r.left_parent(1), r.left_parent(2), r.left_parent(3), r.left_parent(4), r.left_parent(5)), (None, Some(200), Some(300), Some(400), None));
    r.seen.clear();
}

#[test]
fn first_job_child_follows_two_counts() {
    assert_eq!(std::mem::offset_of!(JobIds, ids), 8);
    let sample = JobIds { assigned: 1, returned: 1, ids: [47; 256] };
    assert_eq!(&sample.ids[..sample.returned as usize], &[47]);
}

pub struct Running {
    /// Null when Windows started it for us with administrator rights: such a process can't be put in our job.
    job: HANDLE,
    /// Started with administrator rights, so we can follow it but not end it.
    pub raised: bool,
    root: (u32, HANDLE),
    /// Every process that belongs to it, by number, with when it began (numbers are used again) and a handle.
    seen: HashMap<u32, (u64, HANDLE, String)>,
    pub began: Instant,
    /// Registration names cannot prove that a child has finished doing removal work.
    removing: bool,
    incomplete: bool,
    /// What a goodbye page or a new Explorer started, by number, with when it began: the person's, never waited for or ended.
    left: HashMap<u32, u64>,
}
unsafe impl Send for Running {}

pub enum Start { Ok(Running), NeedsAdmin, Missing, Failed(String) }

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
unsafe fn born(h: HANDLE) -> u64 {
    let (mut c, mut e, mut k, mut u) = std::mem::zeroed::<(FILETIME, FILETIME, FILETIME, FILETIME)>();
    GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u);
    (c.dwHighDateTime as u64) << 32 | c.dwLowDateTime as u64
}
unsafe fn exe_name(h: HANDLE) -> String {
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    if QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n) == 0 { return String::new(); }
    String::from_utf16_lossy(&b[..n as usize]).rsplit('\\').next().unwrap_or("").to_lowercase()
}

/// Windows' own message boxes ("Unsupported 16-Bit Application" for a damaged uninstaller, "There is no disk in the
/// drive") would keep this thread waiting until someone finds them and presses OK. Off, only for this thread: the programs
/// it starts don't inherit that. What went wrong comes back as a number either way.
pub fn no_boxes() {
    use windows_sys::Win32::System::Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX};
    unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX, null_mut()); }
}

/// The file that is running, held so that nobody can put another in its place before it is copied or
/// started again. With administrator rights that matters: it lies in a folder any program may write to. None if somebody already has.
pub fn hold() -> Option<(std::path::PathBuf, HANDLE)> {
    use std::{ffi::c_void, path::PathBuf, ptr::null};
    use windows_sys::Win32::{Storage::FileSystem::*, System::Threading::GetCurrentProcess};
    #[link(name = "ntdll")]
    extern "system" { fn NtQueryInformationProcess(p: HANDLE, class: i32, out: *mut c_void, len: u32, used: *mut u32) -> i32; }
    let exe = std::env::current_exe().ok()?;
    unsafe {
        let h = CreateFileW(wide(&exe.to_string_lossy()).as_ptr(), GENERIC_READ | GENERIC_EXECUTE, FILE_SHARE_READ, null(), OPEN_EXISTING, 0, null_mut());
        if h == INVALID_HANDLE_VALUE { return None; }
        const IMAGE_FILE_MAPPING: i32 = 44;
        if NtQueryInformationProcess(GetCurrentProcess(), IMAGE_FILE_MAPPING, &h as *const _ as *mut _, size_of::<HANDLE>() as u32, null_mut()) != 0 { CloseHandle(h); return None; }
        let mut b = [0u16; 1024];
        let n = GetFinalPathNameByHandleW(h, b.as_mut_ptr(), 1024, 0) as usize;
        if n == 0 || n >= 1024 { CloseHandle(h); return None; }
        let p = String::from_utf16_lossy(&b[..n]);
        let plain = p.strip_prefix(r"\\?\UNC\").map(|p| format!(r"\\{p}")).or_else(|| p.strip_prefix(r"\\?\").map(str::to_string)).unwrap_or_else(|| p.clone());
        Some((PathBuf::from(plain), h))
    }
}
/// The same for everything this start does and starts, for the parts nobody sees.
pub fn no_boxes_ever() {
    use windows_sys::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SEM_NOOPENFILEERRORBOX};
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX); }
}

/// Runs `line` the way Windows would, in a job of its own so everything it starts can be followed.
pub fn start(line: &str) -> Start { begin(None, line) }
/// Runs exactly this file and nothing Windows might find instead, with `rest` after it.
pub fn start_file(file: &str, rest: &str) -> Start { begin(Some(file), &format!("\"{file}\" {rest}")) }
fn begin(file: Option<&str>, line: &str) -> Start {
    no_boxes();
    unsafe {
        let exact = file.map(wide);
        let job = CreateJobObjectW(null_mut(), null_mut());
        if job.is_null() { return Start::Failed("Windows wouldn't make room to follow it.".into()); }
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let mut cmd = wide(line);
        if CreateProcessW(exact.as_ref().map_or(std::ptr::null(), |f| f.as_ptr()), cmd.as_mut_ptr(), null_mut(), null_mut(), 0, CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT, null_mut(), null_mut(), &si, &mut pi) == 0 {
            let e = GetLastError();
            CloseHandle(job);
            return match e { ERROR_ELEVATION_REQUIRED => Start::NeedsAdmin, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Start::Missing, e => Start::Failed(format!("Windows couldn't start it (error {e}).")) };
        }
        let assigned = AssignProcessToJobObject(job, pi.hProcess) != 0;
        ResumeThread(pi.hThread);
        CloseHandle(pi.hThread);
        let mut seen = HashMap::new();
        seen.insert(pi.dwProcessId, (born(pi.hProcess), pi.hProcess, exe_name(pi.hProcess)));
        Start::Ok(Running { job, raised: false, root: (pi.dwProcessId, pi.hProcess), seen, began: Instant::now(), removing: false, incomplete: !assigned, left: HashMap::new() })
    }
}

/// For an uninstaller that needs administrator rights: Windows asks the person first, as it does in Control Panel.
/// Only the uninstaller gets the rights, never Shimatsu. `file` and `rest`: the program and what follows it.
pub fn start_raised(file: &str, rest: &str) -> Start {
    no_boxes();
    use windows_sys::Win32::UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL};
    unsafe {
        let (f, a) = (wide(file), wide(rest));
        let mut i: SHELLEXECUTEINFOW = std::mem::zeroed();
        i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        i.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        i.lpFile = f.as_ptr();
        i.lpParameters = a.as_ptr();
        i.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut i) == 0 || i.hProcess.is_null() {
            return match GetLastError() { ERROR_CANCELLED => Start::Failed("You said no when Windows asked.".into()), ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Start::Missing, e => Start::Failed(format!("Windows couldn't start it (error {e}).")) };
        }
        let id = GetProcessId(i.hProcess);
        let mut seen = HashMap::new();
        seen.insert(id, (born(i.hProcess), i.hProcess, exe_name(i.hProcess)));
        Start::Ok(Running { job: null_mut(), raised: true, root: (id, i.hProcess), seen, began: Instant::now(), removing: false, incomplete: id == 0, left: HashMap::new() })
    }
}

impl Running {
    pub fn own(&mut self, _exes: &[String]) { self.removing = true; }
    /// A browser with a goodbye page, a restarted Explorer, Notepad with a readme, the crash reporter: they may run for
    /// hours and are the person's, so they never keep a removal waiting. Everything else counts, the program's own files too.
    fn counts(&self, name: &str) -> bool { !NOT_IT.contains(&name) }
    /// When `p` began, if it is one of those or something they started: then its children are the person's too.
    fn left_parent(&self, p: u32) -> Option<u64> {
        match self.seen.get(&p) { Some((t, _, n)) => (!self.counts(n)).then_some(*t), None => self.left.get(&p).copied() }
    }
    /// Notes `id` as the person's when it really is younger than that parent. False when it can't be told: then it is followed.
    unsafe fn leave(&mut self, id: u32, after: u64) -> bool {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if h.is_null() { return GetLastError() == ERROR_INVALID_PARAMETER; }
        let t = born(h);
        CloseHandle(h);
        if t == 0 || t < after { return false; }
        self.left.insert(id, t);
        true
    }
    /// Looks again. True while anything of it still runs.
    pub fn busy(&mut self) -> bool {
        unsafe {
            // Everything in its job, then who started whom: what a new Explorer starts lands in the job too, and is the person's.
            let mut ids: JobIds = std::mem::zeroed();
            let mut members = vec![];
            if !self.job.is_null() && QueryInformationJobObject(self.job, JobObjectBasicProcessIdList, std::ptr::addr_of_mut!(ids).cast(), size_of_val(&ids) as u32, null_mut()) != 0 {
                let n = (ids.returned as usize).min(ids.ids.len());
                if ids.assigned as usize > n { self.incomplete = true; }
                members.extend(ids.ids[..n].iter().map(|&id| id as u32));
            } else if !self.job.is_null() { self.incomplete = true; }
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            let mut kids = vec![];
            if snap != INVALID_HANDLE_VALUE {
                let mut e: PROCESSENTRY32W = std::mem::zeroed();
                e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
                let mut ok = Process32FirstW(snap, &mut e) != 0;
                while ok { kids.push((e.th32ProcessID, e.th32ParentProcessID)); ok = Process32NextW(snap, &mut e) != 0; }
                if kids.is_empty() || GetLastError() != ERROR_NO_MORE_FILES { self.incomplete = true; }
                CloseHandle(snap);
            } else { self.incomplete = true; }
            let parent: HashMap<u32, u32> = kids.iter().copied().collect();
            // Several rounds, so grandchildren are found in the same look, and a job member after the one that started it.
            loop {
                let before = self.seen.len() + self.left.len();
                for &id in &members {
                    if self.seen.contains_key(&id) || self.left.contains_key(&id) { continue; }
                    match parent.get(&id).and_then(|&p| self.left_parent(p)) { Some(t) if self.leave(id, t) => {} _ => self.follow(id, None) }
                }
                for &(id, p) in &kids {
                    if self.seen.contains_key(&id) || self.left.contains_key(&id) { continue; }
                    if let Some(t) = self.left_parent(p) { if !self.leave(id, t) && self.seen.contains_key(&p) { self.follow(id, Some(t)); } }
                    else if let Some(&(t, ..)) = self.seen.get(&p) { self.follow(id, Some(t)); }
                }
                if self.seen.len() + self.left.len() == before { break; }
            }
            let mut failed = false;
            let busy = self.seen.values().any(|(_, h, name)| self.counts(name) && match WaitForSingleObject(*h, 0) {
                WAIT_TIMEOUT => true, WAIT_OBJECT_0 => false, _ => { failed = true; false }
            });
            self.incomplete |= failed;
            busy
        }
    }
    /// `after`: its parent's start. A process can't be younger than the one that started it, so an older one only has a reused number.
    unsafe fn follow(&mut self, id: u32, after: Option<u64>) {
        if self.seen.contains_key(&id) { return; }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, id);
        let h = if h.is_null() { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, id) } else { h };
        if h.is_null() {
            if GetLastError() != ERROR_INVALID_PARAMETER { self.incomplete = true; }
            return;
        }
        let t = born(h);
        if t == 0 { self.incomplete = true; }
        if after.is_some_and(|a| t < a) { CloseHandle(h); return; }
        self.seen.insert(id, (t, h, exe_name(h)));
    }
    /// The names of what still runs, to say what is being waited for.
    pub fn running(&self) -> Vec<String> {
        let mut v: Vec<String> = self.seen.values().filter(|(_, h, n)| self.counts(n) && unsafe { WaitForSingleObject(*h, 0) } == WAIT_TIMEOUT).map(|v| v.2.clone()).collect();
        v.sort(); v.dedup(); v
    }
    /// What the first process said when it ended. For Windows' installer this tells cancelled from done.
    pub fn code(&self) -> Option<u32> {
        if self.removing && self.incomplete { return None; }
        let mut c = 0;
        unsafe { (GetExitCodeProcess(self.root.1, &mut c) != 0 && c != STILL_ACTIVE as u32).then_some(c) }
    }
    /// Ends everything of it. Only ever after the person said so. False if Windows wouldn't let us
    /// (it runs with administrator rights): then the person closes it.
    /// Ending the whole job at once only when everything in it is the uninstaller's: a new Explorer or a browser in it,
    /// and what they started, stay running. Otherwise one by one.
    pub fn stop(&mut self) -> bool {
        self.busy();
        unsafe {
            if !self.job.is_null() && self.all_ours() { TerminateJobObject(self.job, 1); }
            for (_, h, n) in self.seen.values() { if self.counts(n) { TerminateProcess(*h, 1); } }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        !self.busy()
    }
    /// True only when Windows gave the whole job list and each one in it is followed and counts.
    unsafe fn all_ours(&self) -> bool {
        let mut ids: JobIds = std::mem::zeroed();
        if QueryInformationJobObject(self.job, JobObjectBasicProcessIdList, std::ptr::addr_of_mut!(ids).cast(), size_of_val(&ids) as u32, null_mut()) == 0 { return false; }
        let n = ids.returned as usize;
        n <= ids.ids.len() && ids.assigned as usize == n && ids.ids[..n].iter().all(|&id| self.seen.get(&(id as u32)).is_some_and(|(_, _, name)| self.counts(name)))
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        // Closing these doesn't end anything: the job wasn't told to.
        unsafe { for (_, h, _) in self.seen.values() { CloseHandle(*h); } if !self.job.is_null() { CloseHandle(self.job); } }
        let _ = self.root;
    }
}
