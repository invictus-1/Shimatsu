// SPDX-License-Identifier: GPL-3.0-only

//! Services and scheduled tasks. Windows keeps these itself, so they can't be moved into the box: what describes
//! them is saved there, and then Windows is asked to remove them. Undo asks Windows to make them again.
use crate::{here::expand, names::*, reg::{self, Node, Rights, Value}, rules::runs_windows, No, Res, World};
use std::ptr::null;
use windows_sys::Win32::{Foundation::*, System::Services::*};

/// Where the last backslash is: what's before it, and the own name. Registry keys and task paths aren't files.
fn cut_last(p: &[u16]) -> (&[u16], &[u16]) { match p.iter().rposition(|&c| c == b'\\' as u16) { Some(i) => (&p[..i], &p[i + 1..]), None => (&[], p) } }
fn text_of(e: u32) -> String { std::io::Error::from_raw_os_error(e as i32).to_string() }
fn why(e: u32) -> No {
    match e {
        ERROR_ACCESS_DENIED => No::NeedsAdmin,
        ERROR_SERVICE_DOES_NOT_EXIST | ERROR_SERVICE_MARKED_FOR_DELETE | ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => No::Gone,
        ERROR_SERVICE_EXISTS | ERROR_DUPLICATE_SERVICE_NAME | ERROR_ALREADY_EXISTS => No::Taken,
        e => No::Failed(text_of(e)),
    }
}
fn last() -> No { why(unsafe { GetLastError() }) }

struct Sc(SC_HANDLE);
impl Drop for Sc { fn drop(&mut self) { unsafe { CloseServiceHandle(self.0); } } }
fn manager(access: u32) -> Res<Sc> { let h = unsafe { OpenSCManagerW(null(), null(), access) }; if h.is_null() { Err(last()) } else { Ok(Sc(h)) } }
fn open(name: &[u16], access: u32) -> Res<Sc> {
    let m = manager(SC_MANAGER_CONNECT)?;
    let n = [name, &[0]].concat();
    let h = unsafe { OpenServiceW(m.0, n.as_ptr(), access) };
    if h.is_null() { Err(last()) } else { Ok(Sc(h)) }
}
fn state(s: &Sc) -> Res<u32> {
    let mut st: SERVICE_STATUS = unsafe { std::mem::zeroed() };
    if unsafe { QueryServiceStatus(s.0, &mut st) } == 0 { return Err(last()); }
    Ok(st.dwCurrentState)
}

/// A service's name may only be a name.
pub fn service_name(name: &[u16]) -> Res<()> {
    if name.is_empty() || name.len() > 256 || name.iter().any(|&c| c == b'\\' as u16 || c == b'/' as u16 || c < 32) { Err(No::OddName) } else { Ok(()) }
}

/// The key Windows keeps a service in, by its real name: the control set Windows started with, not the alias.
pub fn service_key(name: &[u16]) -> Res<Name> {
    let k = reg::open_at(&w(r"\REGISTRY\MACHINE\SYSTEM\Select"), Rights { admin: false }, false)?;
    let v = k.values()?.into_iter().find(|v| show(&v.name).eq_ignore_ascii_case("Current") && v.kind == 4 && v.data.len() == 4).ok_or(No::Gone)?;
    let set = u32::from_le_bytes(v.data[..4].try_into().unwrap());
    Ok([w(&format!(r"\REGISTRY\MACHINE\SYSTEM\ControlSet{set:03}\Services\")), name.to_vec()].concat())
}

pub fn service_there(name: &[u16]) -> Res<bool> {
    match open(name, SERVICE_QUERY_STATUS) { Ok(_) => Ok(true), Err(No::Gone) => Ok(false), Err(e) => Err(e) }
}

fn value<'a>(n: &'a Node, name: &str) -> Option<&'a Value> { n.values.iter().find(|v| show(&v.name).eq_ignore_ascii_case(name)) }
fn dword(n: &Node, name: &str) -> Option<u32> { value(n, name).filter(|v| v.kind == 4 && v.data.len() == 4).map(|v| u32::from_le_bytes(v.data[..4].try_into().unwrap())) }
fn words(n: &Node, name: &str) -> Vec<String> {
    let Some(v) = value(n, name).filter(|v| matches!(v.kind, 1 | 2 | 7)) else { return vec![] };
    reg::u16s(&v.data).split(|&c| c == 0).filter(|s| !s.is_empty()).map(show).collect()
}
fn word(n: &Node, name: &str) -> String { words(n, name).into_iter().next().unwrap_or_default() }

/// The program file a command line starts, with its place written out.
fn program_of(line: &str) -> String {
    let l = expand(line.trim());
    let l = l.strip_prefix(r"\??\").unwrap_or(&l).trim_start();
    if let Some(r) = l.strip_prefix('"') { return r.split('"').next().unwrap_or("").to_string(); }
    let low = l.to_lowercase();
    match low.find(".exe") { Some(i) => l[..i + 4].to_string(), None => l.split(' ').next().unwrap_or("").to_string() }
}
fn absolute(p: &str) -> bool { let b = p.as_bytes(); b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' }

/// May this service go? Returns its key, as it is now, and whether it's running.
pub fn service_ok(t: &World, name: &[u16], program: Option<&[u16]>, r: Rights) -> Res<(Node, bool)> {
    service_name(name)?;
    let running = state(&open(name, SERVICE_QUERY_STATUS)?)? != SERVICE_STOPPED;
    let node = Node::read(None, &service_key(name)?, r)?;
    // Programs only. Drivers, and services Windows makes for each person, are left to their own uninstaller.
    let kind = dword(&node, "Type").ok_or(No::Windows)?;
    if kind & (SERVICE_WIN32_OWN_PROCESS | SERVICE_WIN32_SHARE_PROCESS) == 0 || kind & !(SERVICE_WIN32_OWN_PROCESS | SERVICE_WIN32_SHARE_PROCESS | 0x100) != 0 {
        return Err(No::Failed(crate::KEPT[1].into()));
    }
    // It runs as an account Windows has, never one with a password undo couldn't give back.
    let account = word(&node, "ObjectName").to_uppercase();
    let fine = account.is_empty() || account == "LOCALSYSTEM" || account == r"NT AUTHORITY\LOCALSERVICE" || account == r"NT AUTHORITY\NETWORKSERVICE" || account.starts_with(r"NT SERVICE\") || account.ends_with('$');
    if !fine { return Err(No::Failed(crate::KEPT[2].into())); }
    let file = program_of(&word(&node, "ImagePath"));
    if !absolute(&file) { return Err(No::Windows); }
    // Windows' own programs, svchost too: what runs inside it can't be told apart from Windows.
    if runs_windows(&t.windows, "COMMAND", &file) || within(&up(&w(&file)), &t.windows) { return Err(No::Windows); }
    if t.guard_services.contains(&up(name)) { return Err(No::Guarded); }
    t.starts(&w(&file), program)?;
    crate::vault::windows_free(t, &node)?;
    Ok((node, running))
}

/// Stops it, waits up to half a minute, then asks Windows to remove it.
pub fn stop_and_delete(name: &[u16]) -> Res<()> {
    let s = open(name, SERVICE_STOP | SERVICE_QUERY_STATUS | 0x0001_0000)?;
    if state(&s)? != SERVICE_STOPPED {
        let mut st: SERVICE_STATUS = unsafe { std::mem::zeroed() };
        unsafe { ControlService(s.0, SERVICE_CONTROL_STOP, &mut st); }
        let mut waited = 0;
        while state(&s)? != SERVICE_STOPPED {
            if waited >= 300 { return Err(No::Failed("It wouldn't stop.".into())); }
            std::thread::sleep(std::time::Duration::from_millis(100));
            waited += 1;
        }
    }
    if unsafe { DeleteService(s.0) } == 0 { return Err(last()); }
    Ok(())
}

pub fn start_service(name: &[u16]) { if let Ok(s) = open(name, SERVICE_START) { unsafe { StartServiceW(s.0, 0, null()); } } }

/// Makes it again, the way its saved key describes it. Its key's other values are put back afterwards.
pub fn create_service(node: &Node) -> Res<()> {
    let name = cut_last(&node.name).1.to_vec();
    service_name(&name)?;
    let kind = dword(node, "Type").ok_or(No::Damaged)?;
    let z = |s: &str| wz(s);
    let opt = |s: &str| if s.is_empty() { None } else { Some(wz(s)) };
    let ptr = |o: &Option<Vec<u16>>| o.as_ref().map_or(null(), |v| v.as_ptr());
    let (display, group, account) = (opt(&word(node, "DisplayName")), opt(&word(node, "Group")), opt(&word(node, "ObjectName")));
    let mut deps: Vec<u16> = vec![];
    for d in words(node, "DependOnService") { deps.extend(w(&d)); deps.push(0); }
    for d in words(node, "DependOnGroup") { deps.extend(w(&format!("+{d}"))); deps.push(0); }
    let deps = if deps.is_empty() { None } else { deps.push(0); Some(deps) };
    let image = z(&word(node, "ImagePath"));
    let m = manager(SC_MANAGER_CREATE_SERVICE)?;
    let n = [&name[..], &[0]].concat();
    let h = unsafe {
        CreateServiceW(m.0, n.as_ptr(), ptr(&display), SERVICE_QUERY_STATUS | 0x5_0000, kind, dword(node, "Start").unwrap_or(SERVICE_DEMAND_START), dword(node, "ErrorControl").unwrap_or(SERVICE_ERROR_NORMAL),
            image.as_ptr(), ptr(&group), std::ptr::null_mut(), ptr(&deps), ptr(&account), null())
    };
    if h.is_null() { return Err(last()); }
    let s = Sc(h);
    // Who may start, stop and change it. Windows only reads that from the registry when it starts, so it's told now.
    if let Some(sd) = node.kids.iter().find(|k| show(&k.name).eq_ignore_ascii_case("Security")).and_then(|k| value(k, "Security")) {
        if unsafe { SetServiceObjectSecurity(s.0, 4, sd.data.as_ptr() as _) } == 0 { let e = last(); unsafe { DeleteService(s.0); } return Err(e); }
    }
    Ok(())
}
/// The program file this service starts, if it's one of its own.
pub fn service_file(name: &[u16]) -> Option<Name> { Node::read(None, &service_key(name).ok()?, Rights { admin: false }).ok().and_then(|n| file_in(&n)) }
/// The program file a command line starts, if it says where that is.
pub fn file_of(line: &str) -> Option<Name> { let f = program_of(line); absolute(&f).then(|| w(&f)) }
pub fn file_in(node: &Node) -> Option<Name> { let f = program_of(&word(node, "ImagePath")); absolute(&f).then(|| w(&f)) }
/// The program files a task's own description names.
pub fn files_of(xml: &str) -> Vec<Name> {
    lines_of(xml).iter().map(|l| program_of(l)).filter(|f| absolute(f)).map(|f| w(&f)).collect()
}
/// Each program with what comes after it. Some tasks were made with `C:\Program` as the program and the rest as its arguments.
fn lines_of(xml: &str) -> Vec<String> {
    let plain = |s: &str| s.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
    let tag = |s: &str, t: &str| s.split(&format!("<{t}>")).nth(1).and_then(|s| s.split(&format!("</{t}>")).next()).map(plain).unwrap_or_default();
    xml.split("<Exec").skip(1).filter_map(|s| s.split("</Exec>").next()).map(|s| {
        let (c, a) = (tag(s, "Command"), tag(s, "Arguments"));
        if c.contains(' ') && !c.starts_with('"') { format!("\"{}\" {a}", c.trim()) } else { format!("{c} {a}") }
    }).collect()
}

// Scheduled tasks speak COM.
use windows::{core::BSTR, Win32::System::{Com::*, TaskScheduler::*, Variant::*}};

struct Com(bool);
impl Com { fn new() -> Com { Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok()) } }
impl Drop for Com { fn drop(&mut self) { if self.0 { unsafe { CoUninitialize(); } } } }
fn hr(e: windows::core::Error) -> No { why((e.code().0 as u32) & 0xFFFF) }
fn scheduler() -> Res<ITaskService> {
    unsafe {
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER).map_err(hr)?;
        let none = VARIANT::default();
        s.Connect(&none, &none, &none, &none).map_err(hr)?;
        Ok(s)
    }
}
fn text(s: &str) -> VARIANT {
    let mut v = VARIANT::default();
    unsafe { let a = &mut *v.Anonymous.Anonymous; a.vt = VT_BSTR; a.Anonymous.bstrVal = std::mem::ManuallyDrop::new(BSTR::from(s)); }
    v
}

/// A task's path may only be a path: `\Folder\Name`, never in Windows' own folder.
pub fn task_name(path: &[u16]) -> Res<()> {
    let p = show(path);
    let parts: Vec<&str> = p.split('\\').collect();
    if !p.starts_with('\\') || p.len() > 1000 || p.contains('/') || p.chars().any(|c| (c as u32) < 32) || parts[1..].iter().any(|s| s.is_empty() || *s == "." || *s == "..") { return Err(No::OddName); }
    if parts.len() > 2 && parts[1].eq_ignore_ascii_case("Microsoft") { return Err(No::Windows); }
    Ok(())
}

/// What a task is, as Windows describes it.
pub struct TaskInfo { pub xml: String, /// Who may see and change it.
    pub sd: String, pub logon: i32, pub user: String, pub group: String, pub runs: Vec<String>, pub other: bool }

pub fn task(path: &[u16]) -> Res<TaskInfo> {
    task_name(path)?;
    let _c = Com::new();
    unsafe {
        let t = scheduler()?.GetFolder(&BSTR::from("\\")).map_err(hr)?.GetTask(&BSTR::from_wide(path)).map_err(hr)?;
        let xml = t.Xml().map_err(hr)?.to_string();
        let sd = t.GetSecurityDescriptor(4).map(|s| s.to_string()).unwrap_or_default();
        let d = t.Definition().map_err(hr)?;
        let p = d.Principal().map_err(hr)?;
        let (mut user, mut group, mut logon) = (BSTR::new(), BSTR::new(), TASK_LOGON_TYPE(0));
        let _ = p.UserId(&mut user);
        let _ = p.GroupId(&mut group);
        let _ = p.LogonType(&mut logon);
        let acts = d.Actions().map_err(hr)?;
        let mut n = 0;
        acts.Count(&mut n).map_err(hr)?;
        let (mut runs, mut other) = (vec![], false);
        for i in 1..=n {
            let a = acts.get_Item(i).map_err(hr)?;
            let mut ty = TASK_ACTION_TYPE(-1);
            a.Type(&mut ty).map_err(hr)?;
            if ty != TASK_ACTION_EXEC { other = true; continue; }
            let e: IExecAction = windows::core::Interface::cast(&a).map_err(hr)?;
            let mut f = BSTR::new();
            e.Path(&mut f).map_err(hr)?;
            runs.push(f.to_string());
        }
        // Windows gives only the account's name here, and a PC can have the same name as its person. The task itself says it exactly.
        let user = owner_in(&xml).unwrap_or_else(|| user.to_string());
        Ok(TaskInfo { xml, sd, logon: logon.0, user, group: group.to_string(), runs, other })
    }
}

/// Whose task it is, if it says so with the account's number (`S-1-...`). A start at sign-in can name an account too, so only
/// the part about whose rights it runs with counts.
fn owner_in(xml: &str) -> Option<String> {
    let p = xml.split("<Principals").nth(1)?.split("</Principals>").next()?;
    let u = p.split("<UserId>").nth(1)?.split("</UserId>").next()?.trim();
    u.to_uppercase().starts_with("S-1-").then(|| u.to_uppercase())
}

pub fn task_there(path: &[u16]) -> Res<bool> { match task(path) { Ok(_) => Ok(true), Err(No::Gone) => Ok(false), Err(e) => Err(e) } }

/// May this task go? It starts only programs, none of Windows' own, and runs as this person or as a service account.
pub fn task_ok(t: &World, path: &[u16], program: Option<&[u16]>) -> Res<TaskInfo> {
    let i = task(path)?;
    if i.other { return Err(No::Failed(crate::KEPT[3].into())); }
    // With a stored password: undo couldn't give that back.
    if i.logon == TASK_LOGON_PASSWORD.0 || i.logon == TASK_LOGON_INTERACTIVE_TOKEN_OR_PASSWORD.0 { return Err(No::Failed(crate::KEPT[4].into())); }
    if i.group.is_empty() && !i.user.is_empty() {
        let u = i.user.to_uppercase();
        let service = ["SYSTEM", "S-1-5-18", "LOCAL SERVICE", "S-1-5-19", "NETWORK SERVICE", "S-1-5-20"].iter().any(|s| u == *s || u.ends_with(&format!("\\{s}")));
        if !service && sid_of(&i.user).as_deref() != Some(t.sid.as_str()) { return Err(No::OtherPerson); }
    }
    // Also as something a helper like rundll32 is told to start.
    if lines_of(&i.xml).iter().any(|l| t.guards_text(l)) { return Err(No::Guarded); }
    for r in &i.runs {
        let file = program_of(r);
        if runs_windows(&t.windows, "COMMAND", &file) { return Err(No::Windows); }
        if absolute(&file) && !within(&up(&w(&file)), &t.windows) { t.starts(&w(&file), program)?; }
    }
    Ok(i)
}

fn sid_of(account: &str) -> Option<String> {
    let (sid, kind, domain) = look_up(account)?;
    // 3 and 9: that was the PC or its domain, which has the same name as the person. Asked again for the person in it.
    if matches!(kind, 3 | 9) && !account.contains(['\\', '@']) { return look_up(&format!("{domain}\\{account}")).map(|a| a.0); }
    Some(sid)
}
/// The account's number, what kind of account it is (1: a person), and which PC or domain it's from.
fn look_up(account: &str) -> Option<(String, i32, String)> {
    use windows_sys::Win32::Security::{Authorization::ConvertSidToStringSidW, LookupAccountNameW};
    if account.to_uppercase().starts_with("S-1-") { return Some((account.to_uppercase(), 1, String::new())); }
    let a = wz(account);
    let (mut sid, mut sl, mut dom, mut dl, mut use_) = (vec![0u8; 256], 256u32, vec![0u16; 256], 256u32, 0);
    unsafe {
        if LookupAccountNameW(null(), a.as_ptr(), sid.as_mut_ptr() as _, &mut sl, dom.as_mut_ptr(), &mut dl, &mut use_) == 0 { return None; }
        let mut s: *mut u16 = std::ptr::null_mut();
        if ConvertSidToStringSidW(sid.as_ptr() as _, &mut s) == 0 { return None; }
        let len = (0..).take_while(|&i| *s.add(i) != 0).count();
        let out = String::from_utf16_lossy(std::slice::from_raw_parts(s, len));
        windows_sys::Win32::Foundation::LocalFree(s as _);
        Some((out.to_uppercase(), use_, String::from_utf16_lossy(&dom[..dl as usize])))
    }
}

pub fn delete_task(path: &[u16]) -> Res<()> {
    task_name(path)?;
    let _c = Com::new();
    let (folder, name) = cut_last(path);
    let folder = if folder.is_empty() { w("\\") } else { folder.to_vec() };
    // Held in a name of its own, so it's let go before COM is: Windows' task library mustn't unload under it.
    let f = unsafe { scheduler()?.GetFolder(&BSTR::from_wide(&folder)).map_err(hr)? };
    let r = unsafe { f.DeleteTask(&BSTR::from_wide(name), 0).map_err(hr) };
    drop(f);
    r
}

/// Makes it again from what was saved: its own description, and how it logs on.
pub fn register_task(path: &[u16], xml: &str, logon: i32, user: &str, sd: &str) -> Res<()> {
    task_name(path)?;
    let _c = Com::new();
    unsafe {
        let root = scheduler()?.GetFolder(&BSTR::from("\\")).map_err(hr)?;
        // Its folders first, if they went with it.
        let p = show(path);
        let parts: Vec<&str> = p.split('\\').collect();
        let mut at = String::new();
        for f in &parts[1..parts.len() - 1] {
            at.push('\\');
            at.push_str(f);
            let _ = root.CreateFolder(&BSTR::from(at.as_str()), &VARIANT::default());
        }
        // Windows doesn't say when a task takes no rights from its folder. Without any from there, it doesn't.
        let sd = match sd.strip_prefix("D:(") { Some(r) if !sd.contains(";ID;") => format!("D:P({r}"), _ => sd.to_string() };
        // What went into the box before 13 December 2026 has only the account's name beside it.
        let user = owner_in(xml).unwrap_or_else(|| user.to_string());
        let who = if user.is_empty() { VARIANT::default() } else { text(&user) };
        let make = |how: i32, sd: &VARIANT| root.RegisterTask(&BSTR::from_wide(path), &BSTR::from(xml), how, &who, &VARIANT::default(), TASK_LOGON_TYPE(logon), sd).map_err(hr);
        // Mostly the rights are the usual ones, and then they aren't written into the task, just as they weren't before.
        let t = make(TASK_CREATE.0, &VARIANT::default())?;
        let rights = |s: &str| s.split_once('(').map_or(String::new(), |x| x.1.to_string());
        if !sd.is_empty() && t.GetSecurityDescriptor(4).is_ok_and(|n| rights(&n.to_string()) == rights(&sd)) { return Ok(()); }
        // Changing a task leaves its rights as they are, so it's made once more.
        if !sd.is_empty() { drop(t); delete_task(path)?; make(TASK_CREATE.0, &text(&sd))?; }
    }
    Ok(())
}

/// A task that starts a program by itself.
pub struct Runs { pub path: String, /// The program and what comes after it, as written.
    pub runs: String, /// When, in plain words.
    pub when: &'static str, pub on: bool }

/// The tasks programs made that run by themselves, on or off. Windows' own aren't among them.
pub fn running_tasks() -> Vec<Runs> {
    let _c = Com::new();
    let mut out = vec![];
    let num = |i: i32| { let mut v = VARIANT::default(); unsafe { let a = &mut *v.Anonymous.Anonymous; a.vt = VT_I4; a.Anonymous.lVal = i; } v };
    unsafe {
        let Ok(root) = scheduler().and_then(|s| s.GetFolder(&BSTR::from("\\")).map_err(hr)) else { return out };
        let mut todo = vec![root];
        while let Some(f) = todo.pop() {
            // Windows keeps its own tasks in a folder of its own, at the top.
            if f.Path().is_ok_and(|p| { let p = p.to_string().to_lowercase(); p == r"\microsoft" || p.starts_with(r"\microsoft\") }) { continue; }
            if let Ok(c) = f.GetFolders(0) { for i in 1..=c.Count().unwrap_or(0) { if let Ok(x) = c.get_Item(&num(i)) { todo.push(x); } } }
            let Ok(ts) = f.GetTasks(0) else { continue };
            for i in 1..=ts.Count().unwrap_or(0) {
                let Ok(t) = ts.get_Item(&num(i)) else { continue };
                if let Some(r) = runs_of(&t) { out.push(r); }
            }
        }
    }
    out
}
unsafe fn runs_of(t: &IRegisteredTask) -> Option<Runs> {
    let (path, d) = (t.Path().ok()?.to_string(), t.Definition().ok()?);
    task_name(&w(&path)).ok()?;
    let acts = d.Actions().ok()?;
    let mut e: Option<IExecAction> = None;
    let mut n = 0;
    acts.Count(&mut n).ok()?;
    for i in 1..=n { if let Some(x) = acts.get_Item(i).ok().and_then(|a| windows::core::Interface::cast(&a).ok()) { e = Some(x); break; } }
    let e = e?;
    let (mut p, mut g) = (BSTR::new(), BSTR::new());
    e.Path(&mut p).ok()?;
    let _ = e.Arguments(&mut g);
    // Without anything that starts it, it only runs when someone asks for it.
    let trig = d.Triggers().ok()?;
    trig.Count(&mut n).ok()?;
    let mut kinds = vec![];
    for i in 1..=n {
        let mut k = TASK_TRIGGER_TYPE2(-1);
        if let Ok(x) = trig.get_Item(i) { if x.Type(&mut k).is_ok() { kinds.push(k); } }
    }
    let has = |k: TASK_TRIGGER_TYPE2| kinds.contains(&k);
    let when = if kinds.is_empty() { return None }
        else if has(TASK_TRIGGER_LOGON) { "Runs when you sign in" }
        else if has(TASK_TRIGGER_BOOT) { "Runs when the PC starts" }
        else if has(TASK_TRIGGER_DAILY) { "Runs every day" }
        else if has(TASK_TRIGGER_WEEKLY) { "Runs every week" }
        else if has(TASK_TRIGGER_MONTHLY) || has(TASK_TRIGGER_MONTHLYDOW) { "Runs every month" }
        else if has(TASK_TRIGGER_TIME) { "Runs at set times" }
        else { "Runs when something happens" };
    let p = expand(p.to_string().trim().trim_matches('"'));
    Some(Runs { path, runs: format!("\"{p}\" {g}").trim().into(), when, on: t.Enabled().ok()?.as_bool() })
}
/// Does it start something that protects this PC? Also when that can't be found out.
pub fn guards_task(t: &World, path: &[u16]) -> bool { match task(path) { Ok(i) => lines_of(&i.xml).iter().any(|l| t.guards_text(l)), Err(No::Gone) => false, Err(_) => true } }
/// Pauses a task, or lets it run again. Windows keeps everything about it.
pub fn turn_task(path: &[u16], on: bool) -> Res<()> {
    task_name(path)?;
    let _c = Com::new();
    let t = unsafe { scheduler()?.GetFolder(&BSTR::from("\\")).map_err(hr)?.GetTask(&BSTR::from_wide(path)).map_err(hr)? };
    let r = unsafe { t.SetEnabled(windows::Win32::Foundation::VARIANT_BOOL::from(on)).map_err(hr) };
    let now = unsafe { t.Enabled() }.is_ok_and(|b| b.as_bool());
    drop(t);
    r?;
    if now == on { Ok(()) } else { Err(No::Failed("Windows didn't take the change.".into())) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whose_task_it_is() {
        let x = |p: &str| format!("<Task><Triggers><LogonTrigger><UserId>S-1-5-21-9-9-9-9</UserId></LogonTrigger></Triggers>{p}<Actions/></Task>");
        assert_eq!(owner_in(&x("<Principals><Principal id=\"Author\"><UserId>S-1-5-21-1-2-3-1001</UserId></Principal></Principals>")).as_deref(), Some("S-1-5-21-1-2-3-1001"));
        assert_eq!(owner_in(&x("<Principals><Principal id=\"Author\"><UserId>PC\\someone</UserId></Principal></Principals>")), None, "a name isn't a number");
        assert_eq!(owner_in(&x("<Principals><Principal id=\"Author\"><GroupId>S-1-5-32-545</GroupId></Principal></Principals>")), None, "a group isn't a person");
        assert_eq!(owner_in(&x("")), None, "whoever it starts for isn't whose rights it has");
    }
    /// The PC this was found on has the same name as its person. Elsewhere this only checks the usual way.
    #[test]
    fn a_person_named_like_the_pc() {
        let me = crate::reg::my_sid();
        let name = std::env::var("USERNAME").unwrap();
        assert_eq!(sid_of(&name), Some(me.to_uppercase()));
        assert_eq!(sid_of("nobody by this name 7"), None);
    }
}
