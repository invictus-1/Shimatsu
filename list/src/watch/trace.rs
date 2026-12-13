// SPDX-License-Identifier: GPL-3.0-only

//! Windows' own reporting: which program made or changed which file or registry entry. Needs administrator
//! rights, so only the helper runs it; but no driver. Proven in step 1 against a busy program beside the setup.
use std::{collections::{BTreeSet, HashMap, HashSet}, sync::Mutex, time::Instant};
use windows_sys::{core::GUID, Win32::{Foundation::*, Storage::FileSystem::QueryDosDeviceW, System::Diagnostics::{Etw::*, ToolHelp::*}}};

const FILE: GUID = GUID::from_u128(0xEDD08927_9CC4_4E65_B970_C2560FB5C289);
const REG: GUID = GUID::from_u128(0x70EB4F03_C1DE_4F73_A051_33D13D5413BD);
const PROC: GUID = GUID::from_u128(0x22FB2CD6_0E7B_422B_A0C7_2FAD1FD0E716);
const NAME: &str = "Shimatsu watch";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Act { NewFile, Rename, Delete, Link, NewKey, SetValue, DelValue, DelKey }
struct Event { act: Act, path: String, by: usize }
struct Program { parent: Option<usize>, image: String, ended: bool, ours: bool }

#[derive(Default)]
struct Log {
    programs: Vec<Program>,
    now: HashMap<u32, usize>,
    keys: HashMap<u64, String>,
    events: Vec<Event>,
    /// Values written to a key whose name was never reported: key -> who, value names.
    nameless: HashMap<u64, (usize, BTreeSet<String>)>,
    nameless_done: Vec<(usize, BTreeSet<String>)>,
    /// The window: what it starts is the setup.
    root: u32,
    /// The window and the helper look at every key there is for their photos; that says nothing.
    quiet: Vec<u32>,
    last: Option<Instant>,
    odd: u64,
}
static LOG: Mutex<Option<Log>> = Mutex::new(None);
fn with<T>(f: impl FnOnce(&mut Log) -> T) -> T { f(LOG.lock().unwrap().get_or_insert_default()) }

struct Read<'a>(&'a [u8]);
impl Read<'_> {
    fn n(&mut self, n: usize) -> Option<u64> { let (a, b) = self.0.split_at_checked(n)?; self.0 = b; let mut v = [0; 8]; v[..n].copy_from_slice(a); Some(u64::from_le_bytes(v)) }
    fn s(&mut self) -> Option<String> {
        let w: Vec<u16> = self.0.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
        self.0 = self.0.get(w.len() * 2 + 2..).unwrap_or(&[]);
        Some(String::from_utf16_lossy(&w))
    }
}

/// Windows writes it as REGISTRY and as Registry.
fn full(p: &str) -> bool { p.get(..9).is_some_and(|s| s.eq_ignore_ascii_case(r"\REGISTRY")) }

impl Log {
    fn who(&mut self, pid: u32) -> usize {
        if let Some(&i) = self.now.get(&pid) { return i; }
        self.programs.push(Program { parent: None, image: format!("pid {pid}"), ended: false, ours: false });
        self.now.insert(pid, self.programs.len() - 1);
        self.programs.len() - 1
    }
    fn note(&mut self, act: Act, path: String, pid: u32) {
        let by = self.who(pid);
        if self.programs[by].ours { self.last = Some(Instant::now()); }
        self.events.push(Event { act, path, by });
    }
    fn take(&mut self, which: u8, id: u16, ver: u8, pid: u32, data: &[u8]) -> Option<()> {
        if which == b'r' && self.quiet.contains(&pid) { return Some(()); }
        let mut r = Read(data);
        match (which, id) {
            (b'p', 1) => {
                let child = r.n(4)? as u32;
                if ver >= 3 { r.n(8)?; }
                r.n(8)?;
                let parent = r.n(4)? as u32;
                if ver >= 3 { r.n(8)?; }
                r.n(4)?;
                if ver >= 1 { r.n(4)?; }
                if ver >= 3 { r.n(8)?; let subs = *r.0.get(1)? as usize; r.0 = r.0.get(8 + 4 * subs..)?; }
                let image = r.s()?;
                let p = self.who(parent);
                let ours = self.programs[p].ours || parent == self.root;
                self.programs.push(Program { parent: Some(p), image, ended: false, ours });
                self.now.insert(child, self.programs.len() - 1);
                if ours { self.last = Some(Instant::now()); }
            }
            (b'p', 2) => { let c = r.n(4)? as u32; if let Some(i) = self.now.remove(&c) { self.programs[i].ended = true; } }
            (b'f', 30) if ver >= 1 => { r.0 = r.0.get(32..)?; let p = r.s()?; self.note(Act::NewFile, p, pid); }
            (b'f', 26..=28) if ver >= 1 => {
                r.n(8)?; r.n(8)?; r.n(8)?; r.n(8)?; r.n(8)?;
                let p = r.s()?;
                self.note(match id { 26 => Act::Delete, 27 => Act::Rename, _ => Act::Link }, p, pid);
            }
            (b'r', 1 | 2) => {
                let (base, key, status, disp) = (r.n(8)?, r.n(8)?, r.n(4)?, r.n(4)?);
                let (bn, rn) = (r.s()?, r.s()?);
                if status as i32 != 0 { return Some(()); }
                let path = if full(&rn) { rn } else {
                    let b = if full(&bn) { bn } else { match self.keys.get(&base) { Some(b) => b.clone(), None => return Some(()) } };
                    if rn.is_empty() { b } else { format!("{b}\\{}", rn.trim_start_matches('\\')) }
                };
                if id == 1 && disp == 1 { self.note(Act::NewKey, path.clone(), pid); }
                self.keys.insert(key, path);
            }
            (b'r', 13) => { let k = r.n(8)?; self.keys.remove(&k); if let Some(n) = self.nameless.remove(&k) { self.nameless_done.push(n); } }
            (b'r', 3) => { let (k, st) = (r.n(8)?, r.n(4)?); if st as i32 == 0 { if let Some(p) = self.keys.get(&k).cloned() { self.note(Act::DelKey, p, pid); } } }
            (b'r', 5 | 6) => {
                let (k, st) = (r.n(8)?, r.n(4)?);
                if id == 5 { r.n(8)?; }
                let (kn, vn) = (r.s()?, r.s()?);
                if st as i32 != 0 { return Some(()); }
                let p = if full(&kn) { kn } else { match self.keys.get(&k) { Some(p) => p.clone(), None => { if id == 5 { let w = self.who(pid); self.nameless.entry(k).or_insert((w, Default::default())).1.insert(vn.to_lowercase()); } return Some(()); } } };
                self.note(if id == 5 { Act::SetValue } else { Act::DelValue }, format!("{p}|{vn}"), pid);
            }
            _ => {}
        }
        Some(())
    }
}

unsafe extern "system" fn arrived(e: *mut EVENT_RECORD) {
    let e = unsafe { &*e };
    let h = &e.EventHeader;
    let which = match h.ProviderId.data1 { 0xEDD08927 => b'f', 0x70EB4F03 => b'r', 0x22FB2CD6 => b'p', _ => return };
    let data = if e.UserData.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(e.UserData as *const u8, e.UserDataLength as usize) } };
    with(|l| if l.take(which, h.EventDescriptor.Id, h.EventDescriptor.Version, h.ProcessId, data).is_none() { l.odd += 1; });
}

#[repr(C)]
struct Props { p: EVENT_TRACE_PROPERTIES, name: [u16; 128] }
fn props() -> Props {
    let mut p: Props = unsafe { std::mem::zeroed() };
    p.p.Wnode.BufferSize = size_of::<Props>() as u32;
    p.p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    p.p.Wnode.ClientContext = 1;
    p.p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    p.p.BufferSize = 1024;
    p.p.MinimumBuffers = 32;
    p.p.MaximumBuffers = 256;
    p.p.FlushTimer = 1;
    p.p.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    p
}
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// Ends a reporting session left over from a helper that didn't get to end it.
pub fn stop_old() {
    let name = wide(NAME);
    let mut p = props();
    unsafe { ControlTraceW(CONTROLTRACE_HANDLE { Value: 0 }, name.as_ptr(), &mut p.p, EVENT_TRACE_CONTROL_STOP); }
}

pub struct Session { h: CONTROLTRACE_HANDLE, reader: std::thread::JoinHandle<u32> }

/// Starts the reporting. `root`: the window, whose new programs are the setup. `quiet`: processes whose registry reading means nothing.
pub fn start(root: u32, quiet: Vec<u32>) -> Result<Session, u32> {
    unsafe {
        stop_old();
        *LOG.lock().unwrap() = Some(Log { root, quiet, ..Default::default() });
        // Programs that run already, so they can be named.
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(s, &mut e);
        while more != 0 {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            let image = String::from_utf16_lossy(&e.szExeFile[..n]);
            with(|l| { let i = l.who(e.th32ProcessID); l.programs[i].image = image; });
            more = Process32NextW(s, &mut e);
        }
        CloseHandle(s);
        let name = wide(NAME);
        let (mut p, mut h) = (props(), std::mem::zeroed());
        let r = StartTraceW(&mut h, name.as_ptr(), &mut p.p);
        if r != 0 { return Err(r); }
        // Processes first, so a child is known before its files are.
        for (g, k) in [(PROC, 0x10u64), (FILE, 0x1C00), (REG, 0x1 | 0x100 | 0x200 | 0x1000 | 0x2000 | 0x4000)] {
            let r = EnableTraceEx2(h, &g, EVENT_CONTROL_CODE_ENABLE_PROVIDER, 5, k, 0, 5000, std::ptr::null());
            if r != 0 { let mut p = props(); ControlTraceW(h, std::ptr::null(), &mut p.p, EVENT_TRACE_CONTROL_STOP); return Err(r); }
        }
        let reader = std::thread::spawn(|| {
            let name = wide(NAME);
            let mut l: EVENT_TRACE_LOGFILEW = std::mem::zeroed();
            l.LoggerName = name.as_ptr() as _;
            l.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            l.Anonymous2.EventRecordCallback = Some(arrived);
            let t = OpenTraceW(&mut l);
            let r = ProcessTrace(&t, 1, std::ptr::null(), std::ptr::null());
            CloseTrace(t);
            r
        });
        Ok(Session { h, reader })
    }
}

/// What Windows reported, about the things asked for.
#[derive(Default, Debug)]
pub struct Seen {
    /// Small letters -> the setup's (or Windows' installer working for it), and by which program.
    pub by: HashMap<String, (bool, String)>,
    /// Value names the setup wrote together into a key whose name wasn't reported, with who wrote them.
    pub nameless: Vec<(String, BTreeSet<String>)>,
    /// The setup used Windows' installer.
    pub msi: bool,
    /// The setup's own programs.
    pub programs: Vec<String>,
    /// Lost reports: then the list may miss something.
    pub lost: u32,
}

fn base(i: &str) -> String { i.rsplit('\\').next().unwrap_or(i).to_lowercase() }

impl Session {
    /// Seconds since the setup last did something, and whether any of its programs still run.
    pub fn quiet(&self) -> (f32, bool) { with(|l| (l.last.map_or(f32::MAX, |t| t.elapsed().as_secs_f32()), l.programs.iter().any(|p| p.ours && !p.ended))) }

    /// Ends the reporting. `wanted`: the things that are new or changed, in small letters; `sid`: the window's account.
    pub fn stop(self, wanted: &HashSet<String>) -> Seen {
        let lost = unsafe {
            let mut p = props();
            ControlTraceW(self.h, std::ptr::null(), &mut p.p, EVENT_TRACE_CONTROL_FLUSH);
            std::thread::sleep(std::time::Duration::from_millis(300));
            let mut p = props();
            ControlTraceW(self.h, std::ptr::null(), &mut p.p, EVENT_TRACE_CONTROL_STOP);
            let _ = self.reader.join();
            p.p.EventsLost + p.p.RealTimeBuffersLost + p.p.LogBuffersLost
        };
        let log = LOG.lock().unwrap().take().unwrap_or_default();
        let names = Names::new();
        // An installer package is written by Windows' installer service, asked by the setup's own msiexec.
        let msi = log.programs.iter().any(|p| p.ours && base(&p.image) == "msiexec.exe");
        let ours = |i: usize| -> bool {
            let (mut i, mut ok) = (Some(i), false);
            while let Some(n) = i { let p = &log.programs[n]; ok |= p.ours || (msi && base(&p.image) == "msiexec.exe"); i = p.parent; }
            ok
        };
        let mut by: HashMap<String, (bool, String)> = HashMap::new();
        for e in &log.events {
            if matches!(e.act, Act::Delete | Act::DelKey | Act::DelValue) { continue; }
            let p = names.plain(&e.path).to_lowercase();
            if !wanted.contains(&p) { continue; }
            let (o, who) = (ours(e.by), base(&log.programs[e.by].image));
            // The setup's wins: a virus scanner touching a file later doesn't make it someone else's.
            let k = by.entry(p).or_insert((o, who.clone()));
            if o && !k.0 { *k = (true, who); }
        }
        let nameless = log.nameless_done.iter().chain(log.nameless.values()).filter(|(w, _)| ours(*w)).map(|(w, s)| (base(&log.programs[*w].image), s.clone())).collect();
        let mut programs: Vec<String> = log.programs.iter().filter(|p| p.ours).map(|p| base(&p.image)).collect();
        programs.sort();
        programs.dedup();
        Seen { by, nameless, msi, programs, lost }
    }
}

/// `\Device\HarddiskVolume3\x` as `C:\x`. Registry names stay Windows' own.
struct Names { drives: Vec<(String, String)> }
impl Names {
    fn new() -> Names {
        let drives = (b'A'..=b'Z').filter_map(|c| unsafe {
            let d = format!("{}:", c as char);
            let mut b = [0u16; 512];
            let n = QueryDosDeviceW(wide(&d).as_ptr(), b.as_mut_ptr(), 512);
            (n > 0).then(|| (String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(0)]).to_lowercase() + "\\", d + "\\"))
        }).collect();
        Names { drives }
    }
    fn plain(&self, p: &str) -> String {
        let low = p.to_lowercase();
        for (d, l) in &self.drives { if low.starts_with(d.as_str()) { return format!("{l}{}", &p[d.len()..]); } }
        if full(p) { return format!(r"\REGISTRY{}", &p[9..]); }
        p.strip_prefix(r"\??\").unwrap_or(p).into()
    }
}
