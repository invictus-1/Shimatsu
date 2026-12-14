// SPDX-License-Identifier: GPL-3.0-only

//! Everything on this PC where a program can leave something behind, read once. Then every program is
//! looked for in it. Only reads.
use super::Thing;
use crate::store::Com;
use shimatsu_core::{here::{expand, folder}, names::*, reg::{Key, Rights, Value}, rules::runs_windows, World};
use windows_sys::Win32::UI::Shell::*;

const READ: Rights = Rights { admin: false };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot { Programs, AppData, Temp, Personal, Desktop, Start, Taskbar, Startup }

/// A folder that may be named after a program.
#[derive(Clone, Debug)]
pub struct Dir { pub path: Name, pub name: String, /// The folder it's in, if that isn't a place itself: often its maker.
    pub maker: String, pub spot: Spot, /// The place, for saying where it is.
    pub place: String }

/// What a registry entry that names a file is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What { Run, AppPath, Open, Part, Remembers, Compat, Started, Firewall, InstallerFolder, SharedDll }

#[derive(Clone, Debug)]
pub struct Ref { pub thing: Thing, /// In capitals, with %…% filled in.
    pub text: String, pub what: What }

#[derive(Default)]
pub struct Scan {
    pub dirs: Vec<Dir>,
    /// Registry keys that may be named after a program, with the key they're in when that may be its maker's.
    pub keys: Vec<(Name, String, String)>,
    pub refs: Vec<Ref>,
    /// "Open with": the key, the value, and the kind of file it names, in capitals.
    pub open_with: Vec<(Name, Name, String)>,
    /// Windows' notes whether something may start with you: key, value name.
    pub approved: Vec<(Name, Name)>,
    pub links: Vec<(Name, String, Spot)>,
    pub start_roots: Vec<Name>,
    /// Crash dumps, crash reports and Windows' notes for quicker starts, with the program file they're about.
    pub dumps: Vec<(Name, String, What)>,
    pub tasks: Vec<(String, String)>,
    /// Service name, what it starts, and its key.
    pub services: Vec<(String, String, Name)>,
    pub packages: Name,
}

fn text(v: &Value) -> Option<String> {
    if !matches!(v.kind, 1 | 2 | 7) { return None; }
    let s = String::from_utf16_lossy(&shimatsu_core::reg::u16s(&v.data)).replace('\0', "|");
    Some(expand(s.trim_end_matches('|')).to_uppercase())
}
fn open(p: &str) -> Option<Key> { Key::open(None, &w(p), READ, false).ok() }
fn kids(k: &Key) -> Vec<String> { k.children().unwrap_or_default().iter().map(|n| show(n)).collect() }
fn default(k: &Key, sub: &str) -> Option<String> {
    let s = Key::open(Some(k), &w(sub), READ, false).ok()?;
    s.values().ok()?.iter().find(|v| v.name.is_empty()).and_then(text)
}
fn value(k: &Key, name: &str) -> Option<String> { k.values().ok()?.iter().find(|v| show(&v.name).eq_ignore_ascii_case(name)).and_then(text) }
fn subdirs(p: &[u16]) -> Vec<(Name, String)> {
    let Ok(rd) = std::fs::read_dir(show(p)) else { return vec![] };
    rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink())).map(|e| { let n = e.file_name().to_string_lossy().into_owned(); (join(p, &w(&n)), n) }).collect()
}
fn files(p: &[u16], deep: bool, out: &mut Vec<Name>) {
    let Ok(rd) = std::fs::read_dir(show(p)) else { return };
    for e in rd.flatten() {
        let Ok(t) = e.file_type() else { continue };
        let n = join(p, &w(&e.file_name().to_string_lossy()));
        if t.is_dir() && !t.is_symlink() { if deep { files(&n, true, out); } } else if t.is_file() { out.push(n); }
    }
}
/// The program file a crash report is about: "AppCrash_paint.exe_…" gives "paint.exe".
fn exe_in(s: &str) -> Option<String> { let l = s.to_lowercase(); let i = l.find(".exe")?; let a = l[..i].rfind(['_', '\\']).map_or(0, |j| j + 1); Some(l[a..i + 4].to_string()) }

impl Scan {
    pub fn new(t: &World) -> Scan {
        let _com = Com::new();
        let mut s = Scan::default();
        let (lm, cu, cl) = (r"\REGISTRY\MACHINE".to_string(), format!(r"\REGISTRY\USER\{}", t.sid), format!(r"\REGISTRY\USER\{}_Classes", t.sid));
        let tasks = std::thread::spawn(tasks);
        let f = |id| folder(&id);
        let local = f(FOLDERID_LocalAppData).unwrap_or_default();
        s.packages = join(&local, &w("Packages"));
        // Folders.
        let mut places: Vec<(Name, Spot)> = vec![];
        for (id, spot) in [(FOLDERID_ProgramFiles, Spot::Programs), (FOLDERID_ProgramFilesX86, Spot::Programs), (FOLDERID_ProgramData, Spot::Programs), (FOLDERID_UserProgramFiles, Spot::Programs),
            (FOLDERID_RoamingAppData, Spot::AppData), (FOLDERID_LocalAppData, Spot::AppData), (FOLDERID_LocalAppDataLow, Spot::AppData),
            (FOLDERID_Documents, Spot::Personal), (FOLDERID_SavedGames, Spot::Personal), (FOLDERID_PublicDocuments, Spot::Personal)] {
            if let Some(p) = f(id) { places.push((p, spot)); }
        }
        if let Some(d) = f(FOLDERID_Documents) { places.push((join(&d, &w("My Games")), Spot::Personal)); }
        places.push((join(&local, &w("Temp")), Spot::Temp));
        places.dedup_by(|a, b| up(&a.0) == up(&b.0));
        for (p, spot) in &places {
            let place = parent(p).map(|(_, n)| show(n)).unwrap_or_default();
            for (c, n) in subdirs(p) {
                // A folder that is a place itself, like Programs inside Local, is gone through on its own.
                if places.iter().any(|(q, _)| up(q) == up(&c)) { continue; }
                for (g, gn) in subdirs(&c) { s.dirs.push(Dir { path: g, name: gn, maker: n.clone(), spot: *spot, place: place.clone() }); }
                s.dirs.push(Dir { path: c, name: n, maker: String::new(), spot: *spot, place: place.clone() });
            }
        }
        // Shortcuts.
        let start: Vec<Name> = [FOLDERID_Programs, FOLDERID_CommonPrograms].into_iter().filter_map(f).collect();
        let startup: Vec<Name> = [FOLDERID_Startup, FOLDERID_CommonStartup].into_iter().filter_map(f).map(|p| up(&p)).collect();
        let mut links = |p: Option<Name>, deep: bool, spot: Spot| {
            let Some(p) = p else { return };
            let mut v = vec![];
            files(&p, deep, &mut v);
            for l in v.into_iter().filter(|l| show(l).to_lowercase().ends_with(".lnk")) {
                let Some(to) = crate::used::leads(&show(&l)) else { continue };
                let spot = if startup.iter().any(|q| within(&up(&l), q)) { Spot::Startup } else { spot };
                s.links.push((l, expand(&to).to_uppercase(), spot));
            }
        };
        links(f(FOLDERID_Desktop), false, Spot::Desktop);
        links(f(FOLDERID_PublicDesktop), false, Spot::Desktop);
        for p in &start { links(Some(p.clone()), true, Spot::Start); }
        links(f(FOLDERID_UserPinned).map(|p| join(&p, &w("TaskBar"))), false, Spot::Taskbar);
        s.start_roots = start.iter().map(|p| up(p)).collect();
        // Crash dumps and reports, and Windows' notes for starting programs quicker.
        let mut v = vec![];
        files(&join(&local, &w("CrashDumps")), false, &mut v);
        for p in v { if let Some(e) = exe_in(&show(&p)) { s.dumps.push((p, e, What::Remembers)); } }
        let data = f(FOLDERID_ProgramData).unwrap_or_default();
        for top in [join(&local, &w(r"Microsoft\Windows\WER")), join(&data, &w(r"Microsoft\Windows\WER"))] {
            for q in ["ReportArchive", "ReportQueue"] {
                for (d, n) in subdirs(&join(&top, &w(q))) { if let Some(e) = exe_in(&n) { s.dumps.push((d, e, What::Remembers)); } }
            }
        }
        let mut v = vec![];
        files(&join(&t.windows, &w("PREFETCH")), false, &mut v);
        for p in v { if let Some(e) = exe_in(&show(&p)) { s.dumps.push((p, e, What::Started)); } }

        // The registry: keys that may be a program's own.
        for root in [format!(r"{cu}\SOFTWARE"), format!(r"{lm}\SOFTWARE"), format!(r"{lm}\SOFTWARE\WOW6432Node")] {
            let Some(k) = open(&root) else { continue };
            for c in kids(&k) {
                if matches!(c.to_uppercase().as_str(), "MICROSOFT" | "CLASSES" | "POLICIES" | "WOW6432NODE" | "WINDOWS" | "SYSTEM") { continue; }
                let cp = format!(r"{root}\{c}");
                if let Some(ck) = open(&cp) { for g in kids(&ck) { s.keys.push((w(&format!(r"{cp}\{g}")), g, c.clone())); } }
                s.keys.push((w(&cp), c, String::new()));
            }
        }
        let cv = r"SOFTWARE\Microsoft\Windows\CurrentVersion";
        fn vals(refs: &mut Vec<Ref>, key: String, what: What, by_name: bool) {
            let Some(k) = open(&key) else { return };
            for v in k.values().unwrap_or_default() {
                let t = if by_name { Some(expand(&show(&v.name)).to_uppercase()) } else { text(&v) };
                if let Some(t) = t { refs.push(Ref { thing: Thing::Value(w(&key), v.name.clone()), text: t, what }); }
            }
        }
        for root in [cu.clone(), lm.clone(), format!(r"{lm}\SOFTWARE\WOW6432Node")] {
            let cv = if root.ends_with("Node") { r"Microsoft\Windows\CurrentVersion" } else { cv };
            for r in ["Run", "RunOnce"] { vals(&mut s.refs, format!(r"{root}\{cv}\{r}"), What::Run, false); }
        }
        vals(&mut s.refs, format!(r"{cl}\Local Settings\Software\Microsoft\Windows\Shell\MuiCache"), What::Remembers, true);
        vals(&mut s.refs, format!(r"{cu}\SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Compatibility Assistant\Store"), What::Compat, true);
        vals(&mut s.refs, format!(r"{cu}\SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers"), What::Compat, true);
        vals(&mut s.refs, format!(r"{lm}\SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers"), What::Compat, true);
        vals(&mut s.refs, format!(r"{lm}\{cv}\Installer\Folders"), What::InstallerFolder, true);
        vals(&mut s.refs, format!(r"{lm}\{cv}\SharedDLLs"), What::SharedDll, true);
        vals(&mut s.refs, format!(r"{lm}\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\SharedDLLs"), What::SharedDll, true);
        // Windows' count of what you started: the names are written in ROT13, and start with a folder's number.
        if let Some(k) = open(&format!(r"{cu}\{cv}\Explorer\UserAssist")) {
            for g in kids(&k) {
                let key = format!(r"{cu}\{cv}\Explorer\UserAssist\{g}\Count");
                let Some(c) = open(&key) else { continue };
                for v in c.values().unwrap_or_default() {
                    let t = crate::used::place(&crate::used::turn(&show(&v.name))).to_uppercase();
                    s.refs.push(Ref { thing: Thing::Value(w(&key), v.name), text: t, what: What::Started });
                }
            }
        }
        // For this account, and for programs that start with everyone.
        for root in [&cu, &lm] {
            for r in ["Run", "Run32", "StartupFolder"] {
                let key = format!(r"{root}\{cv}\Explorer\StartupApproved\{r}");
                if let Some(k) = open(&key) { for v in k.values().unwrap_or_default() { s.approved.push((w(&key), v.name)); } }
            }
        }
        for root in [cu.clone(), lm.clone(), format!(r"{lm}\SOFTWARE\WOW6432Node")] {
            let cv = if root.ends_with("Node") { r"Microsoft\Windows\CurrentVersion" } else { cv };
            let ap = format!(r"{root}\{cv}\App Paths");
            let Some(k) = open(&ap) else { continue };
            for c in kids(&k) {
                let Some(ck) = Key::open(Some(&k), &w(&c), READ, false).ok() else { continue };
                let t = [default(&ck, ""), value(&ck, "Path")].into_iter().flatten().collect::<Vec<_>>().join("|");
                s.refs.push(Ref { thing: Thing::Key(w(&format!(r"{ap}\{c}"))), text: t, what: What::AppPath });
            }
        }
        // File types and parts that start a program.
        let win = t.windows.clone();
        for root in [cl.clone(), format!(r"{lm}\SOFTWARE\Classes")] {
            let Some(k) = open(&root) else { continue };
            for c in kids(&k) {
                let u = c.to_uppercase();
                if u.starts_with('.') {
                    for (sub, by_name) in [("OpenWithProgids", true), ("", false)] {
                        let key = if sub.is_empty() { format!(r"{root}\{c}") } else { format!(r"{root}\{c}\{sub}") };
                        let Some(o) = open(&key) else { continue };
                        for v in o.values().unwrap_or_default() {
                            if by_name { s.open_with.push((w(&key), v.name.clone(), show(&v.name).to_uppercase())); }
                            else if v.name.is_empty() { if let Some(t) = text(&v) { s.open_with.push((w(&key), vec![], t)); } }
                        }
                    }
                    continue;
                }
                if u == "CLSID" { continue; }
                let found: Vec<(String, String)> = if u == "APPLICATIONS" {
                    let Some(ck) = Key::open(Some(&k), &w(&c), READ, false).ok() else { continue };
                    kids(&ck).into_iter().filter_map(|a| default(&ck, &format!(r"{a}\shell\open\command")).map(|d| (format!(r"{c}\{a}"), d))).collect()
                } else { default(&k, &format!(r"{c}\shell\open\command")).map(|d| (c.clone(), d)).into_iter().collect() };
                for (name, d) in found {
                    if runs_windows(&win, "COMMAND", &d) { continue; }
                    s.refs.push(Ref { thing: Thing::Key(w(&format!(r"{root}\{name}"))), text: d, what: What::Open });
                }
            }
        }
        for root in [format!(r"{cl}\CLSID"), format!(r"{lm}\SOFTWARE\Classes\CLSID"), format!(r"{lm}\SOFTWARE\WOW6432Node\Classes\CLSID")] {
            let Some(k) = open(&root) else { continue };
            for c in kids(&k) {
                for sub in ["InprocServer32", "LocalServer32"] {
                    let Some(d) = default(&k, &format!(r"{c}\{sub}")) else { continue };
                    if runs_windows(&win, sub, &d) { continue; }
                    s.refs.push(Ref { thing: Thing::Key(w(&format!(r"{root}\{c}"))), text: d, what: What::Part });
                }
            }
        }
        // Firewall rules and services live under the control set Windows started with.
        // Its real name: the core knows "ControlSet001", not the alias that points there.
        let set = open(&format!(r"{lm}\SYSTEM\Select")).and_then(|k| k.values().ok()).and_then(|v| v.into_iter().find(|v| show(&v.name).eq_ignore_ascii_case("Current") && v.kind == 4 && v.data.len() == 4))
            .map(|v| format!(r"{lm}\SYSTEM\ControlSet{:03}", u32::from_le_bytes(v.data[..4].try_into().unwrap())));
        if let Some(set) = set {
            vals(&mut s.refs, format!(r"{set}\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules"), What::Firewall, false);
            if let Some(k) = open(&format!(r"{set}\Services")) {
                for c in kids(&k) {
                    let Some(ck) = Key::open(Some(&k), &w(&c), READ, false).ok() else { continue };
                    let t = [value(&ck, "ImagePath"), Key::open(Some(&ck), &w("Parameters"), READ, false).ok().and_then(|p| value(&p, "ServiceDll"))].into_iter().flatten().collect::<Vec<_>>().join("|");
                    if !t.is_empty() { s.services.push((c.clone(), t, w(&format!(r"{set}\Services\{c}")))); }
                }
            }
        }
        s.tasks = tasks.join().unwrap_or_default();
        s
    }
}

/// Every scheduled task this account may see, with what it starts.
pub fn tasks() -> Vec<(String, String)> {
    #[cfg(test)] if let Some(t) = crate::watch::stage::tasks() { return t; }
    use windows::{core::{Interface, BSTR}, Win32::System::{Com::*, TaskScheduler::*, Variant::*}};
    let _com = Com::new();
    let num = |i: i32| { let mut v = VARIANT::default(); unsafe { let a = &mut *v.Anonymous.Anonymous; a.vt = VT_I4; a.Anonymous.lVal = i; } v };
    let mut out = vec![];
    unsafe {
        let Ok(s) = CoCreateInstance::<_, ITaskService>(&TaskScheduler, None, CLSCTX_INPROC_SERVER) else { return out };
        let none = VARIANT::default();
        if s.Connect(&none, &none, &none, &none).is_err() { return out; }
        let Ok(root) = s.GetFolder(&BSTR::from("\\")) else { return out };
        let mut todo = vec![root];
        while let Some(f) = todo.pop() {
            if let Ok(c) = f.GetFolders(0) { for i in 1..=c.Count().unwrap_or(0) { if let Ok(x) = c.get_Item(&num(i)) { todo.push(x); } } }
            let Ok(ts) = f.GetTasks(1) else { continue };
            for i in 1..=ts.Count().unwrap_or(0) {
                let Ok(t) = ts.get_Item(&num(i)) else { continue };
                let (Ok(path), Ok(d)) = (t.Path(), t.Definition()) else { continue };
                let Ok(acts) = d.Actions() else { continue };
                let mut n = 0;
                let _ = acts.Count(&mut n);
                let mut runs = vec![];
                for j in 1..=n {
                    let Ok(a) = acts.get_Item(j) else { continue };
                    let mut ty = TASK_ACTION_TYPE(-1);
                    if a.Type(&mut ty).is_err() || ty != TASK_ACTION_EXEC { continue; }
                    let Ok(e) = a.cast::<IExecAction>() else { continue };
                    let (mut p, mut g) = (BSTR::new(), BSTR::new());
                    let _ = e.Path(&mut p);
                    let _ = e.Arguments(&mut g);
                    runs.push(format!("{p} {g}"));
                }
                if !runs.is_empty() { out.push((path.to_string(), expand(&runs.join("|")).to_uppercase())); }
            }
        }
    }
    out
}
