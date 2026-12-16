// SPDX-License-Identifier: GPL-3.0-only

//! The helper with administrator rights. The window never has them: the first time something needs them, it starts
//! this helper with Windows' own question, and the helper stays until the window closes. They talk through a pipe
//! that only these two can use. Each checks that the other end is who it should be: the helper that the pipe's
//! other end is the window that started it, the window that the pipe belongs to the helper it started.
//! The helper only fills its own box. Every single thing passes the core's rules again in there, so a window
//! that was tricked can't make it do more than the rules allow.
//! It also starts uninstallers of programs installed for everyone, so Windows asks once, not once for each.
//! It never runs a command line it is sent: only the uninstaller a program's entry names, read by the helper
//! itself from the part of the registry only administrators can change. And only if that's a file nobody else could
//! have swapped: with its rights it would be the perfect way in. Programs that protect this PC, like an antivirus,
//! it never starts an uninstaller for, nor takes anything of: Windows asks about those itself, by their own name.
//! Nothing of the account it was started from is believed: not its variables, not its folder for temporary files.
//! While an installation is watched, it runs Windows' own reporting (which needs administrator rights) and says,
//! for the things the window asks about, which program made them. The setup itself is started by the window.
use shimatsu_core::{names::*, Clash, Item, State, Vault, What, World};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    Storage::FileSystem::*,
    System::{Pipes::*, Threading::*},
};

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn pipe_name(token: &str) -> Vec<u16> { wide(&format!(r"\\.\pipe\Shimatsu-{token}")) }

/// Text and names travel as hexadecimal, so nothing in a name can break a line.
pub fn hex(s: &[u16]) -> String { s.iter().map(|c| format!("{c:04x}")).collect() }
pub fn unhex(s: &str) -> Option<Vec<u16>> {
    if s.len() % 4 != 0 || s.len() > 4 * 32768 { return None; }
    (0..s.len() / 4).map(|i| u16::from_str_radix(s.get(i * 4..i * 4 + 4)?, 16).ok()).collect()
}
fn hs(s: &str) -> String { hex(&s.encode_utf16().collect::<Vec<_>>()) }
fn uhs(s: &str) -> Option<String> { unhex(s).map(|v| String::from_utf16_lossy(&v)) }

struct Pipe(HANDLE);
impl Drop for Pipe { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }
impl Pipe {
    fn send(&self, line: &str) -> bool {
        let b = format!("{line}\n");
        let mut n = 0;
        unsafe { WriteFile(self.0, b.as_ptr(), b.len() as u32, &mut n, null_mut()) != 0 && n as usize == b.len() }
    }
    /// One line, at most 8 MB.
    fn line(&self, buf: &mut Vec<u8>) -> Option<String> {
        loop {
            if let Some(i) = buf.iter().position(|&b| b == b'\n') { let l: Vec<u8> = buf.drain(..=i).collect(); return String::from_utf8(l[..l.len() - 1].to_vec()).ok(); }
            if buf.len() > 8 << 20 { return None; }
            let mut chunk = [0u8; 65536];
            let mut n = 0;
            if unsafe { ReadFile(self.0, chunk.as_mut_ptr(), chunk.len() as u32, &mut n, null_mut()) } == 0 && unsafe { GetLastError() } != ERROR_MORE_DATA { return None; }
            if n == 0 { return None; }
            buf.extend_from_slice(&chunk[..n as usize]);
        }
    }
}

// ---- the window's side ----

pub struct Helper { pipe: Pipe, process: HANDLE, buf: Vec<u8> }
unsafe impl Send for Helper {}
impl Drop for Helper { fn drop(&mut self) { unsafe { CloseHandle(self.process); } } }

/// What bringing something back came to: how many things are back, what isn't and why, and how many of those
/// aren't because something newer is in their place.
#[derive(Clone, Debug, Default)]
pub struct Back { pub done: usize, pub wrong: Vec<String>, pub taken: usize }

/// The helper's answer for an uninstaller other programs could have changed: the window starts it, and Windows asks about it.
pub const ASK: &str = "ask";

/// What the helper's box holds, for History.
#[derive(Clone, Debug)]
pub struct Job { pub id: String, pub title: String, pub time: u64, pub bytes: u64, pub things: usize, pub keep: bool, pub program: Vec<u16>,
    /// Each thing in it, and how big it is.
    pub what: Vec<(String, u64)> }
impl Job { pub fn of(j: &shimatsu_core::vault::Job) -> Job { Job { id: j.id.clone(), title: j.title.clone(), time: j.time, bytes: j.size(), things: j.boxed().count(), keep: j.keep, program: j.program.clone().unwrap_or_default(), what: what_in(j) } } }
/// What a job still has in the box.
pub fn what_in(j: &shimatsu_core::vault::Job) -> Vec<(String, u64)> { j.boxed().map(|(_, i)| (i.what.to_string(), i.size.bytes)).collect() }

impl Helper {
    /// Starts the helper. Windows asks the person first; `Err` if they said no or it didn't start.
    pub fn start() -> Result<Helper, String> { Self::start_for(&[]) }
    /// Starts one that may also delete these for good from its box, and nothing else. A helper that already runs can't be told
    /// to: a window that was tricked could take away the way back. So each time Windows asks the person again.
    pub fn start_to_erase(ids: &[String]) -> Result<Helper, String> { Self::start_for(ids) }
    fn start_for(erase: &[String]) -> Result<Helper, String> {
        use windows_sys::Win32::UI::{Shell::*, WindowsAndMessaging::SW_HIDE};
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut t = [0u8; 16];
        if getrandom(&mut t).is_err() { return Err("No random number for the pipe.".into()); }
        let token: String = t.iter().map(|b| format!("{b:02x}")).collect();
        let line = format!("--helper {} {token} {}", std::process::id(), erase.iter().filter(|i| is_id(i)).take(MOST).cloned().collect::<Vec<_>>().join(","));
        let args = wide(&line);
        let (file, verb) = (wide(&exe.to_string_lossy()), wide("runas"));
        unsafe {
            let mut s: SHELLEXECUTEINFOW = std::mem::zeroed();
            (s.cbSize, s.fMask, s.lpVerb, s.lpFile, s.lpParameters, s.nShow) = (size_of::<SHELLEXECUTEINFOW>() as u32, SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI, verb.as_ptr(), file.as_ptr(), args.as_ptr(), SW_HIDE);
            // A window that has those rights already: Windows wouldn't ask. So nothing that other programs can change may decide
            // what starts: not how the account opens programs, and not another file put in this one's place meanwhile.
            if shimatsu_core::reg::is_admin() {
                use std::os::windows::io::IntoRawHandle;
                let Some((exe, held)) = crate::run::hold() else { return Err("The helper didn't start.".into()) };
                let child = std::process::Command::new(exe).args(line.split(' ')).spawn();
                CloseHandle(held);
                s.hProcess = child.map_err(|_| "The helper didn't start.".to_string())?.into_raw_handle() as HANDLE;
            } else if ShellExecuteExW(&mut s) == 0 || s.hProcess.is_null() {
                return Err(if GetLastError() == ERROR_CANCELLED { "You said no when Windows asked.".into() } else { "The helper didn't start.".into() });
            }
            let id = GetProcessId(s.hProcess);
            let name = pipe_name(&token);
            // It needs a moment to open its pipe.
            for _ in 0..200 {
                if WaitForSingleObject(s.hProcess, 0) == WAIT_OBJECT_0 { break; }
                let h = CreateFileW(name.as_ptr(), GENERIC_READ | GENERIC_WRITE, 0, null(), OPEN_EXISTING, SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, null_mut());
                if h != INVALID_HANDLE_VALUE {
                    let p = Pipe(h);
                    let mut server = 0;
                    // The pipe must be the helper's own, not one something else made under its name.
                    if GetNamedPipeServerProcessId(h, &mut server) == 0 || server != id { CloseHandle(s.hProcess); return Err("Something else answered in the helper's place, so Shimatsu stopped.".into()); }
                    let mut me = Helper { pipe: p, process: s.hProcess, buf: vec![] };
                    return match me.ask("HELLO") { Ok(r) if r.first().is_some_and(|l| l == "HELLO") => Ok(me), _ => Err("The helper didn't answer.".into()) };
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            CloseHandle(s.hProcess);
            Err("The helper didn't answer.".into())
        }
    }
    pub fn alive(&self) -> bool { unsafe { WaitForSingleObject(self.process, 0) == WAIT_TIMEOUT } }
    /// One question; the answer's lines, up to END.
    fn ask(&mut self, q: &str) -> Result<Vec<String>, String> {
        if !self.pipe.send(q) { return Err("The helper is gone.".into()); }
        let mut out = vec![];
        loop {
            match self.pipe.line(&mut self.buf) { Some(l) if l == "END" => return Ok(out), Some(l) => out.push(l), None => return Err("The helper is gone.".into()) }
        }
    }
    /// Into the helper's box. Returns the job, how many things went in and how big, and what stayed with why.
    pub fn clean(&mut self, title: &str, program: &[u16], items: &[Item]) -> Result<(String, usize, u64, Vec<(String, String)>), String> { self.take("CLEAN", title, program, items) }
    /// Saves registry entries for everyone into the helper's box, before an uninstaller that may delete them.
    pub fn save(&mut self, title: &str, program: &[u16], items: &[Item]) -> Result<(String, usize, u64, Vec<(String, String)>), String> { self.take("SAVE", title, program, items) }
    fn take(&mut self, word: &str, title: &str, program: &[u16], items: &[Item]) -> Result<(String, usize, u64, Vec<(String, String)>), String> {
        let mut q = format!("{word}\t{}\t{}", hs(title), hex(program));
        for i in items {
            let (k, a, b) = match &i.what { What::File(p) => ("F", hex(p), String::new()), What::Key(k) => ("K", hex(k), String::new()), What::Value(k, v) => ("V", hex(k), hex(v)), What::Service(n) => ("S", hex(n), String::new()), What::Task(p) => ("T", hex(p), String::new()) };
            q += &format!("\t{k},{},{},{a},{b}", i.by_hand as u8, hs(&i.note));
        }
        let r = self.ask(&q)?;
        let mut job = (String::new(), 0, 0, vec![]);
        for l in r {
            let f: Vec<&str> = l.split('\t').collect();
            match f.as_slice() {
                ["JOB", id, n, b] => { job.0 = id.to_string(); job.1 = n.parse().unwrap_or(0); job.2 = b.parse().unwrap_or(0); }
                ["STAYS", w, why] => job.3.push((uhs(w).unwrap_or_default(), uhs(why).unwrap_or_default())),
                ["NO", why] => return Err(uhs(why).unwrap_or_default()),
                _ => {}
            }
        }
        Ok(job)
    }
    /// Deletes for good what has been in the helper's box longer than this.
    pub fn tidy(&mut self, days: u64) { let _ = self.ask(&format!("TIDY\t{days}")); }
    /// Turns on or off what starts by itself for everyone, or a task.
    pub fn startup(&mut self, place: &str, name: &str, on: bool) -> Result<(), String> {
        let r = self.ask(&format!("START\t{place}\t{}\t{}", hs(name), on as u8))?;
        if r.iter().any(|l| l == "OK") { return Ok(()); }
        Err(r.iter().find_map(|l| l.strip_prefix("NO\t").and_then(uhs)).unwrap_or_else(|| "The helper didn't answer.".into()))
    }
    /// Deletes for good what it was started for. What couldn't go, with why; and how much in its box can't be read.
    pub fn erase(&mut self) -> Result<(Vec<String>, usize), String> {
        let (mut wrong, mut lost) = (vec![], 0);
        for l in self.ask("ERASE")? {
            let f: Vec<&str> = l.split('\t').collect();
            match f.as_slice() { ["ERR", e] => wrong.extend(uhs(e)), ["LOST", n] => lost = n.parse().unwrap_or(0), _ => {} }
        }
        Ok((wrong, lost))
    }
    /// Ends the helper now and lets go of its box, so another one can open it.
    pub fn end(self) { self.pipe.send("BYE"); unsafe { WaitForSingleObject(self.process, 10_000); } }
    /// `swap`: what's in the way goes into the box.
    pub fn undo(&mut self, id: &str, swap: bool) -> Result<Back, String> {
        let mut b = Back::default();
        for l in self.ask(&format!("UNDO\t{}\t{}", hs(id), swap as u8))? {
            let f: Vec<&str> = l.split('\t').collect();
            match f.as_slice() { ["BACK", n, t] => { b.done = n.parse().unwrap_or(0); b.taken = t.parse().unwrap_or(0); } ["ERR", e] => b.wrong.extend(uhs(e)), _ => {} }
        }
        Ok(b)
    }
    /// Starts the uninstaller of a program installed for everyone, by its entry. `own`: its own programs, which
    /// don't count as its uninstaller still running. Returns a number to follow it by.
    pub fn run(&mut self, key: &[u16], quiet: bool, own: &[String]) -> Result<u32, String> {
        let mut q = format!("RUN\t{}\t{}", hex(key), quiet as u8);
        for o in own { q += &format!("\t{}", hs(o)); }
        let r = self.ask(&q)?;
        for l in r {
            let f: Vec<&str> = l.split('\t').collect();
            match f.as_slice() { ["RUN", id] => return id.parse().map_err(|_| "bad answer".into()), ["ASK"] => return Err(ASK.into()), ["NO", why] => return Err(uhs(why).unwrap_or_default()), _ => {} }
        }
        Err("The helper didn't answer.".into())
    }
    /// Has Chocolatey remove this package: the helper checks the package and Chocolatey's program itself, and passes
    /// on only the package's name. Returns a number to follow it by.
    pub fn choco(&mut self, id: &str) -> Result<u32, String> {
        for l in self.ask(&format!("CHOCO\t{}", hs(id)))? {
            let f: Vec<&str> = l.split('\t').collect();
            match f.as_slice() { ["RUN", id] => return id.parse().map_err(|_| "bad answer".into()), ["NO", why] => return Err(uhs(why).unwrap_or_default()), _ => {} }
        }
        Err("The helper didn't answer.".into())
    }
    /// Is it still running; how it ended; and what of it still runs.
    pub fn state(&mut self, id: u32) -> Result<(bool, Option<u32>, Vec<String>), String> {
        for l in self.ask(&format!("STATE\t{id}"))? {
            let f: Vec<&str> = l.split('\t').collect();
            if let ["STATE", busy, code, running] = f.as_slice() {
                if !matches!(*busy, "0" | "1") { return Err("Incomplete status.".into()); }
                return Ok((*busy == "1", code.parse().ok(), uhs(running).ok_or("Incomplete status.")?.split('\n').filter(|s| !s.is_empty()).map(String::from).collect()));
            }
        }
        Err("The helper didn't answer.".into())
    }
    pub fn stop(&mut self, id: u32) -> bool { self.ask(&format!("STOP\t{id}")).is_ok_and(|r| r.iter().any(|l| l == "STOP\t1")) }
    pub fn done(&mut self, id: u32) { let _ = self.ask(&format!("DONE\t{id}")); }
    /// Starts Windows' reporting: from now on, what the window starts is the setup.
    pub fn watch(&mut self) -> Result<(), String> {
        let r = self.ask("WATCH")?;
        if r.iter().any(|l| l == "WATCH") { return Ok(()); }
        Err(r.iter().find_map(|l| l.strip_prefix("NO\t").and_then(uhs)).unwrap_or_else(|| "The helper didn't answer.".into()))
    }
    /// Seconds since the setup last did something, and whether any of it still runs.
    pub fn quiet(&mut self) -> Option<(f32, bool)> {
        self.ask("QUIET").ok()?.iter().find_map(|l| { let f: Vec<&str> = l.split('\t').collect(); match f.as_slice() { ["QUIET", s, a] => Some((s.parse().ok()?, *a == "1")), _ => None } })
    }
    /// Ends the reporting, and asks about these things (in small letters).
    pub fn seen(&mut self, wanted: &std::collections::HashSet<String>) -> Result<shimatsu_list::watch::Seen, String> {
        // In pieces, so no line gets too long.
        let all: Vec<&String> = wanted.iter().collect();
        for part in all.chunks(2000) {
            let mut q = "WANT".to_string();
            for p in part { q += &format!("\t{}", hs(p)); }
            self.ask(&q)?;
        }
        let mut s = shimatsu_list::watch::Seen::default();
        for l in self.ask("SEEN")? {
            let f: Vec<&str> = l.split('\t').collect();
            match f.as_slice() {
                ["BY", p, o, who] => { s.by.insert(uhs(p).unwrap_or_default(), (*o == "1", uhs(who).unwrap_or_default())); }
                ["NAMELESS", who, names] => s.nameless.push((uhs(who).unwrap_or_default(), uhs(names).unwrap_or_default().split('\n').filter(|n| !n.is_empty()).map(String::from).collect())),
                ["MSI"] => s.msi = true,
                ["RAN", p] => s.programs.push(uhs(p).unwrap_or_default()),
                ["LOST", n] => s.lost = n.parse().unwrap_or(0),
                ["NO", why] => return Err(uhs(why).unwrap_or_default()),
                _ => {}
            }
        }
        Ok(s)
    }
    pub fn restore_point(&mut self) -> bool {
        self.ask("RESTOREPOINT").is_ok_and(|r| r == ["READY"])
    }
    pub fn jobs(&mut self) -> Result<Vec<Job>, String> {
        let lines = self.ask("JOBS")?;
        let (last, jobs) = lines.split_last().ok_or("Missing history.")?;
        if last != "COMPLETE" { return Err("Incomplete history.".into()); }
        jobs.iter().map(|l| Job::read(l).ok_or_else(|| "Unreadable history.".into())).collect()
    }
}
impl Job {
    /// As one line: how the helper says it, and how the window remembers it.
    pub fn line(&self) -> String {
        let what: String = self.what.iter().map(|(w, b)| format!("\t{},{b}", hs(w))).collect();
        format!("JOB\t{}\t{}\t{}\t{}\t{}\t{}\t{}{what}", hs(&self.id), hs(&self.title), self.time, self.bytes, self.things, self.keep as u8, hex(&self.program))
    }
    pub fn read(l: &str) -> Option<Job> {
        let f: Vec<&str> = l.split('\t').collect();
        if !is_id(&uhs(f.get(1)?)?) { return None; }
        match f.as_slice() { ["JOB", id, t, time, b, n, k, p, what @ ..] => Some(Job { what: what.iter().filter_map(|w| { let (w, b) = w.split_once(',')?; Some((uhs(w)?, b.parse().ok()?)) }).collect(), id: uhs(id)?, title: uhs(t)?, time: time.parse().ok()?, bytes: b.parse().ok()?, things: n.parse().ok()?, keep: *k == "1", program: unhex(p)? }), _ => None }
    }
}

// An append-only log under the administrator's protected folder, held shut while Windows is asked, so a second
// window waits its turn. A point made in the last 24 hours is used again: at most one a day. Anything else (none
// yet, refused, a try a crash cut short, a clock that went back) means asking Windows again right away, so a refused
// try never keeps the next removal waiting for a day. Chris's choice, round 2.
fn ready_today(log: &str, now: u64) -> bool {
    let Some((at, result)) = log.lines().last().and_then(|l| l.split_once(' ')) else { return false };
    let Ok(at) = at.parse::<u64>() else { return false };
    result.trim() == "ready" && at <= now && now - at < 86400
}

fn request_point() -> Option<bool> {
    use std::{io::{Read, Write}, os::windows::fs::{MetadataExt, OpenOptionsExt}, time::{SystemTime, UNIX_EPOCH}};
    use windows_sys::Win32::System::Restore::*;
    let base = admin_box();
    let dir = join(parent(&base).ok()?.0, &w("Restore"));
    shimatsu_core::vault::own_box(&dir).ok()?;
    let path = std::path::PathBuf::from(show(&dir)).join("requests.txt");
    let mut file = std::fs::OpenOptions::new().read(true).append(true).create(true)
        .share_mode(0).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || meta.len() > 1024 * 1024 { return None; }
    let mut log = String::new();
    file.read_to_string(&mut log).ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    if ready_today(&log, now) { return Some(true); }
    // A line cut short stays a line of its own.
    if !log.is_empty() && !log.ends_with('\n') { writeln!(file).ok()?; }
    writeln!(file, "{now} pending").ok()?;
    file.sync_all().ok()?;
    let mut info = RESTOREPOINTINFOW { dwEventType: BEGIN_SYSTEM_CHANGE, dwRestorePtType: APPLICATION_UNINSTALL, ..Default::default() };
    let description = wide("Shimatsu before removal");
    let mut label = [0u16; 256];
    label[..description.len()].copy_from_slice(&description);
    info.szDescription = label;
    let mut status = STATEMGRSTATUS::default();
    if unsafe { SRSetRestorePointW(&info, &mut status) } == 0 || status.nStatus != ERROR_SUCCESS {
        let code = { status.nStatus };
        let _ = writeln!(file, "{now} refused {code}");
        let _ = file.sync_all();
        return None;
    }
    info.dwEventType = END_SYSTEM_CHANGE;
    info.llSequenceNumber = status.llSequenceNumber;
    if unsafe { SRSetRestorePointW(&info, &mut status) } == 0 || status.nStatus != ERROR_SUCCESS || info.llSequenceNumber <= 0 { return None; }
    writeln!(file, "{now} ready").ok()?;
    file.sync_all().ok()?;
    Some(true)
}

#[test]
fn point_limit_survives_restart_failure_and_clock_change() {
    assert!(!ready_today("", 10));
    // A point today is used again: one a day.
    assert!(ready_today("10 pending\n10 ready\n", 86409));
    assert!(!ready_today("10 ready\n", 86410));
    // Refused (System Protection was off), then turned on: the next removal asks again at once and goes ahead.
    assert!(!ready_today("10 pending\n10 refused 1058\n", 11));
    assert!(ready_today("10 pending\n10 refused 1058\n20 pending\n20 ready\n", 21));
    // A try a crash cut short, a clock that went back, a damaged line: ask again.
    assert!(!ready_today("10 pending\n", 12));
    assert!(!ready_today("10 ready\n", 2));
    assert!(!ready_today("partial", 100000));
}

fn getrandom(b: &mut [u8]) -> Result<(), ()> {
    #[link(name = "advapi32")]
    unsafe extern "system" { fn SystemFunction036(buf: *mut u8, len: u32) -> u8; }
    if unsafe { SystemFunction036(b.as_mut_ptr(), b.len() as u32) } != 0 { Ok(()) } else { Err(()) }
}

// ---- the helper's side ----

/// The account the window runs as: the only one that may use the pipe.
unsafe fn sid_of(pid: u32) -> Option<String> {
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if p.is_null() { return None; }
    let mut t = null_mut();
    let ok = OpenProcessToken(p, TOKEN_QUERY, &mut t) != 0;
    CloseHandle(p);
    if !ok { return None; }
    let mut b = vec![0u64; 64];
    let mut n = 0;
    let got = GetTokenInformation(t, TokenUser, b.as_mut_ptr() as *mut _, 512, &mut n) != 0;
    CloseHandle(t);
    if !got { return None; }
    let user = &*(b.as_ptr() as *const TOKEN_USER);
    let mut s = null_mut();
    if ConvertSidToStringSidW(user.User.Sid, &mut s) == 0 { return None; }
    let mut len = 0;
    while *s.add(len) != 0 { len += 1; }
    let out = String::from_utf16_lossy(std::slice::from_raw_parts(s, len));
    windows_sys::Win32::Foundation::LocalFree(s as _);
    Some(out)
}

/// The helper's box. Only administrators can look inside.
pub fn admin_box() -> Name { let p = shimatsu_core::here::folder(&windows_sys::Win32::UI::Shell::FOLDERID_ProgramData).unwrap_or_else(|| w(r"C:\ProgramData")); join(&p, &w(r"Shimatsu\Box")) }

/// What undo came to, from the box's own answer.
pub fn back_of(v: &Vault, id: &str, r: Vec<(usize, shimatsu_core::Res<()>)>) -> Back {
    let job = v.jobs.iter().find(|j| j.id == id);
    let mut b = Back::default();
    for (n, r) in r { match r { Ok(()) => b.done += 1, Err(e) => { b.taken += (e == shimatsu_core::No::Taken) as usize; b.wrong.push(format!("{}: {e}", job.map(|j| j.items[n].what.to_string()).unwrap_or_default())); } } }
    b
}

/// Ends the helper when nothing was asked of it for this long. Rights nobody uses are only a risk.
const IDLE: u64 = 15 * 60;

/// A job's name: only figures, so it can stand in a command line.
fn is_id(s: &str) -> bool { !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit()) }
/// No more than fit in a command line.
const MOST: usize = 1000;
/// `--helper <window's process> <token>`. Serves the one window that started it, then ends with it.
pub fn serve(parent: u32, token: &str) -> i32 { serve_for(parent, token, "") }
/// The same, with the jobs after it that this helper may delete for good, by commas.
pub fn serve_for(parent: u32, token: &str, erase: &str) -> i32 {
    let mut erase: Vec<String> = erase.split(',').filter(|i| is_id(i)).map(String::from).collect();
    if token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) { return 2; }
    shimatsu_core::here::clean_env();
    crate::run::no_boxes();
    // Uninstallers copy themselves to the folder for temporary files and go on from there. One that nobody else can write to.
    let temp = shimatsu_core::names::parent(&admin_box()).map(|(d, _)| join(d, &w("Temp"))).unwrap_or_default();
    if shimatsu_core::vault::own_box(&temp).is_ok() { for k in ["TEMP", "TMP"] { std::env::set_var(k, show(&temp)); } }
    unsafe {
        // The window that started it must be this same program; when it ends, so does the helper, whatever happens.
        let w = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, parent);
        if w.is_null() { return 3; }
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let me = std::env::current_exe().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
        if QueryFullProcessImageNameW(w, 0, b.as_mut_ptr(), &mut n) == 0 || String::from_utf16_lossy(&b[..n as usize]).to_lowercase() != me { CloseHandle(w); return 3; }
        let wv = w as isize;
        // Windows' reporting would go on without anyone reading it, so it's ended too.
        // Held while something is being done, so it never ends in the middle. Inside: when it was last asked something, and whether it's needed still.
        let work = std::sync::Arc::new(std::sync::Mutex::new((std::time::Instant::now(), false)));
        let held = work.clone();
        std::thread::spawn(move || loop {
            let over = WaitForSingleObject(wv as HANDLE, 10_000) != WAIT_TIMEOUT;
            let g = held.lock().unwrap_or_else(|e| e.into_inner());
            if over || !g.1 && g.0.elapsed().as_secs() > IDLE { shimatsu_list::watch::trace::stop_old(); std::process::exit(0); }
        });
        let Some(sid) = sid_of(parent) else { return 3 };
        // Only the window's account may read and write; administrators and Windows as usual; medium integrity may write.
        let sddl = wide(&format!("D:P(A;;GRGW;;;{sid})(A;;GA;;;SY)(A;;GA;;;BA)S:(ML;;NW;;;ME)"));
        let mut sd = null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, null_mut()) == 0 { return 4; }
        let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd, bInheritHandle: 0 };
        let name = pipe_name(token);
        // The first and only one with this name: if something got there first, stop.
        let h = CreateNamedPipeW(name.as_ptr(), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 1 << 16, 1 << 16, 0, &sa);
        windows_sys::Win32::Foundation::LocalFree(sd as _);
        if h == INVALID_HANDLE_VALUE { return 5; }
        let pipe = Pipe(h);
        // Someone else who knocks is sent away, and can't keep the window out.
        loop {
            if ConnectNamedPipe(h, null_mut()) == 0 && GetLastError() != ERROR_PIPE_CONNECTED { return 6; }
            let mut client = 0;
            if GetNamedPipeClientProcessId(h, &mut client) != 0 && client == parent { break; }
            DisconnectNamedPipe(h);
        }
        let mut vault: Option<Vault> = None;
        let mut runs: std::collections::HashMap<u32, crate::run::Running> = Default::default();
        let mut next = 1u32;
        let mut watching: Option<shimatsu_list::watch::trace::Session> = None;
        let mut wanted: std::collections::HashSet<String> = Default::default();
        let mut buf = vec![];
        let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        while let Some(q) = pipe.line(&mut buf) {
            let mut busy = work.lock().unwrap_or_else(|e| e.into_inner());
            let f: Vec<&str> = q.split('\t').collect();
            let open = |v: &mut Option<Vault>| -> Result<(), String> { if v.is_none() { let mut b = Vault::open(&admin_box(), true, Box::new(World::here)).map_err(|e| e.to_string())?; b.who = sid.clone(); *v = Some(b); } Ok(()) };
            match f.as_slice() {
                ["HELLO"] => { pipe.send("HELLO"); }
                [word @ ("CLEAN" | "SAVE"), title, program, items @ ..] => {
                    let r = (|| -> Result<Vec<String>, String> {
                        open(&mut vault)?;
                        let v = vault.as_mut().unwrap();
                        let (title, program) = (uhs(title).ok_or("bad title")?, unhex(program).ok_or("bad program")?);
                        let mut list = vec![];
                        for it in items {
                            let p: Vec<&str> = it.split(',').collect();
                            let [k, by, note, a, b] = p.as_slice() else { return Err("bad item".into()) };
                            let (a, note) = (unhex(a).ok_or("bad name")?, uhs(note).ok_or("bad note")?);
                            let what = match *k { "F" => What::File(a), "K" => What::Key(a), "V" => What::Value(a, unhex(b).ok_or("bad value")?), "S" => What::Service(a), "T" => What::Task(a), _ => return Err("bad kind".into()) };
                            list.push(Item::new(what, *by == "1", &note));
                        }
                        let of = (!program.is_empty()).then_some(&program[..]);
                        let j = if *word == "SAVE" { v.save(&title, of, list, now()) } else { v.remove(&title, of, list, now()) }.map_err(|e| e.to_string())?;
                        let job = &v.jobs[j];
                        let mut out = vec![format!("JOB\t{}\t{}\t{}", job.id, job.boxed().count(), job.size())];
                        for i in &job.items {
                            let why = match &i.state { State::Stays(why) => why.clone(), State::Going | State::Waiting => shimatsu_core::No::Half.to_string(), _ => continue };
                            out.push(format!("STAYS\t{}\t{}", hs(&i.what.to_string()), hs(&why)));
                        }
                        Ok(out)
                    })();
                    match r { Ok(lines) => { for l in lines { pipe.send(&l); } } Err(e) => { pipe.send(&format!("NO\t{}", hs(&e))); } }
                }
                ["UNDO", id, swap @ ("0" | "1")] => {
                    let r = (|| -> Result<Back, String> {
                        open(&mut vault)?;
                        let v = vault.as_mut().unwrap();
                        let id = uhs(id).ok_or("bad job")?;
                        let back = v.undo(&id, None, if *swap == "1" { Clash::Swap } else { Clash::Ask }, now()).map_err(|e| e.to_string())?;
                        Ok(back_of(v, &id, back))
                    })();
                    match r { Ok(b) => { pipe.send(&format!("BACK\t{}\t{}", b.done, b.taken)); for e in b.wrong { pipe.send(&format!("ERR\t{}", hs(&e))); } } Err(e) => { pipe.send(&format!("ERR\t{}", hs(&e))); } }
                }
                // Only the choices Settings has, so a window that was tricked can't have it emptied right away.
                ["TIDY", days @ ("7" | "30" | "90")] => { if open(&mut vault).is_ok() { vault.as_mut().unwrap().tidy(now(), days.parse().unwrap_or(90)); } }
                // Only what Windows asked the person about when this helper started, once, and only the person's own.
                ["ERASE"] => {
                    match open(&mut vault) {
                        Ok(()) => {
                            let v = vault.as_mut().unwrap();
                            for id in std::mem::take(&mut erase) {
                                // Gone already is as good.
                                let Some(j) = v.jobs.iter().find(|j| j.id == id && j.boxed().count() > 0) else { continue };
                                let title = j.title.clone();
                                let r = if j.by == sid { v.erase(&id) } else { Err(shimatsu_core::No::OtherPerson) };
                                if let Err(e) = r { pipe.send(&format!("ERR\t{}", hs(&format!("{title}: {e}")))); }
                            }
                            pipe.send(&format!("LOST\t{}", v.lost.len()));
                        }
                        Err(e) => { pipe.send(&format!("ERR\t{}", hs(&e))); }
                    }
                }
                ["BYE"] => break,
                // On or off for what starts by itself for everyone, or a task. Only entries that are there, only their mark.
                ["START", place, name, on @ ("0" | "1")] => { if let Err(e) = uhs(name).ok_or(shimatsu_core::No::OddName).and_then(|n| crate::startup::set_shared(place, &n, *on == "1")) { pipe.send(&format!("NO\t{}", hs(&e.to_string()))); } else { pipe.send("OK"); } }
                ["RUN", key, quiet, own @ ..] => {
                    let r = (|| -> Result<crate::run::Running, String> {
                        let key = unhex(key).ok_or("bad key")?;
                        // Only an entry in the part of the registry only administrators can change.
                        let k = show(&up(&key));
                        if !k.starts_with(r"\REGISTRY\MACHINE\SOFTWARE\") || !k.contains(r"\CURRENTVERSION\UNINSTALL\") { return Err("Only programs installed for everyone go through the helper.".into()); }
                        let t = World::here().map_err(|e| e.to_string())?;
                        let p = shimatsu_list::all(&t).into_iter().find(|p| p.keys.iter().any(|x| up(x) == up(&key))).ok_or("It isn't in the list of programs any more.")?;
                        // Only its own uninstaller removes a program that protects this PC, and never through this door.
                        if p.guarded || t.protects(&p.keys, p.home.as_deref().unwrap_or_default()) { return Err(shimatsu_core::No::Guarded.to_string()); }
                        let crate::Way::Own { line, .. } = crate::way(&p, *quiet == "1") else { return Err("It has no uninstaller to start.".into()) };
                        if t.guards_text(&line) { return Err(shimatsu_core::No::Guarded.to_string()); }
                        let Some((file, rest)) = crate::exact(&line) else { return Err(ASK.into()) };
                        match crate::run::start_file(&file, &rest) {
                            crate::run::Start::Ok(mut r) => { r.own(&own.iter().filter_map(|o| uhs(o)).collect::<Vec<_>>()); Ok(r) }
                            crate::run::Start::Missing => Err("Its uninstaller is missing.".into()),
                            crate::run::Start::NeedsAdmin => Err("It needs administrator rights.".into()),
                            crate::run::Start::Failed(e) => Err(e),
                        }
                    })();
                    match r { Ok(r) => { runs.insert(next, r); pipe.send(&format!("RUN\t{next}")); next += 1; } Err(e) if e == ASK => { pipe.send("ASK"); } Err(e) => { pipe.send(&format!("NO\t{}", hs(&e))); } }
                }
                ["CHOCO", id] => {
                    let r = (|| -> Result<crate::run::Running, String> {
                        // The name again, and the package read again from Chocolatey's root: nothing the window says is taken as it is.
                        let id = uhs(id).ok_or("bad name")?;
                        if shimatsu_list::packages::Manager::Chocolatey.find(&id).is_none() { return Err("It isn't a Chocolatey package any more.".into()); }
                        let choco = crate::choco()?;
                        // No --force, and what it depends on stays.
                        match crate::run::start_file(&choco, &format!("uninstall {id} -y --no-progress --limit-output")) {
                            crate::run::Start::Ok(mut r) => { r.own(&[]); Ok(r) }
                            crate::run::Start::Missing => Err("Chocolatey's program is missing.".into()),
                            crate::run::Start::NeedsAdmin => Err("It needs administrator rights.".into()),
                            crate::run::Start::Failed(e) => Err(e),
                        }
                    })();
                    match r { Ok(r) => { runs.insert(next, r); pipe.send(&format!("RUN\t{next}")); next += 1; } Err(e) => { pipe.send(&format!("NO\t{}", hs(&e))); } }
                }
                ["STATE", id] => {
                    if let Some(r) = id.parse().ok().and_then(|id: u32| runs.get_mut(&id)) {
                        let busy = r.busy();
                        pipe.send(&format!("STATE\t{}\t{}\t{}", busy as u8, r.code().map_or(String::new(), |c| c.to_string()), hs(&r.running().join("\n"))));
                    }
                }
                ["STOP", id] => { if let Some(r) = id.parse().ok().and_then(|id: u32| runs.get_mut(&id)) { pipe.send(&format!("STOP\t{}", r.stop() as u8)); } }
                ["DONE", id] => { if let Ok(id) = id.parse::<u32>() { runs.remove(&id); } }
                ["WATCH"] => {
                    // What the window starts from now on is the setup. The window's and our own looking around says nothing.
                    if let Some(s) = watching.take() { s.stop(&Default::default()); }
                    wanted.clear();
                    match shimatsu_list::watch::trace::start(parent, vec![parent, std::process::id()]) {
                        Ok(s) => { watching = Some(s); pipe.send("WATCH"); }
                        Err(e) => { pipe.send(&format!("NO\t{}", hs(&format!("Windows didn't start its reporting (error {e})."))));  }
                    }
                }
                ["QUIET"] => { if let Some(s) = &watching { let (q, a) = s.quiet(); pipe.send(&format!("QUIET\t{}\t{}", q.min(1e6), a as u8)); } }
                ["WANT", paths @ ..] => { for p in paths { if wanted.len() < 2_000_000 { if let Some(p) = uhs(p) { wanted.insert(p.to_lowercase()); } } } }
                ["SEEN"] => {
                    match watching.take() {
                        Some(s) => {
                            let seen = s.stop(&wanted);
                            wanted.clear();
                            for (p, (o, who)) in &seen.by { pipe.send(&format!("BY\t{}\t{}\t{}", hs(p), *o as u8, hs(who))); }
                            for (who, names) in &seen.nameless { pipe.send(&format!("NAMELESS\t{}\t{}", hs(who), hs(&names.iter().cloned().collect::<Vec<_>>().join("\n")))); }
                            if seen.msi { pipe.send("MSI"); }
                            for p in &seen.programs { pipe.send(&format!("RAN\t{}", hs(p))); }
                            pipe.send(&format!("LOST\t{}", seen.lost));
                        }
                        None => { pipe.send(&format!("NO\t{}", hs("Nothing was being watched."))); }
                    }
                }
                ["RESTOREPOINT"] if runs.is_empty() && watching.is_none() => {
                    pipe.send(if request_point().unwrap_or(false) { "READY" } else { "UNAVAILABLE" });
                }
                ["JOBS"] => {
                    if open(&mut vault).is_ok() {
                        for j in vault.as_ref().unwrap().jobs.iter().filter(|j| j.boxed().count() > 0) { pipe.send(&Job::of(j).line()); }
                        pipe.send("COMPLETE");
                    }
                }
                _ => {}
            }
            *busy = (std::time::Instant::now(), !runs.is_empty() || watching.is_some());
            drop(busy);
            if !pipe.send("END") { break; }
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_job_reads_as_it_was_said() {
        let j = Job { id: "000000000012".into(), title: "SAVED K\tite, \"2\"".into(), time: 5, bytes: 7, things: 2, keep: true, program: w("k"), what: vec![("C:\\a, b\t\n".into(), 7), (String::new(), 0)] };
        assert!(!j.line().contains('\n'));
        let r = Job::read(&j.line()).unwrap();
        assert!(Job::read(&j.line().replacen(&hs(&j.id), &hs("1|A:2"), 1)).is_none());
        assert_eq!((r.id, r.title, r.time, r.bytes, r.things, r.keep, r.program, r.what), (j.id.clone(), j.title.clone(), 5, 7, 2, true, j.program.clone(), j.what.clone()));
    }
    #[test]
    fn only_figures_go_into_the_command_line() { assert!(is_id("001797176032") && !is_id("") && !is_id("1,2") && !is_id("1 --x") && !is_id("A1")); }
}
