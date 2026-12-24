// SPDX-License-Identifier: GPL-3.0-only

//! Removing a program. Its own uninstaller goes first, and is followed until it's really done; Store apps are removed
//! by Windows, Steam games by Steam. Then we look for ourselves: is it gone, and what stayed? What stayed goes into
//! the box through the core, which decides again about every single thing.
pub mod held;
pub mod helper;
pub mod run;
pub mod startup;

use shimatsu_core::{names::*, reg::{Key, Rights}, Item, No, Res, Vault, What, World};
use shimatsu_list::{self as list, command, find::{self, Found, Group, Kind, Scan, Thing, Who}, Broken, From, Program};

const READ: Rights = Rights { admin: false };

/// Which kind of uninstaller it is. Each takes its own word for "no questions".
#[derive(Clone, Debug, PartialEq)]
pub enum Family { Inno, Nsis, Msi(String), Other }

/// How a program will go.
#[derive(Clone, Debug, PartialEq)]
pub enum Way {
    /// Its own uninstaller, with this line. Quiet if it can be.
    Own { line: String, quiet: bool, family: Family },
    /// Windows removes it, for this account.
    Store(String),
    /// Steam removes it; we only ask Steam to.
    Steam(String),
    /// There is no uninstaller that works, so everything goes through us, with the reason.
    Forced(String),
    /// We won't, with the reason: a program that protects this PC is only ever removed by its own uninstaller.
    Refused(String),
    /// Its package tool removes it, given nothing but the package's name: Scoop from this account, Chocolatey
    /// through the administrator helper.
    Managed(list::packages::Manager, String),
}

/// What kind of uninstaller this is: from its entry, or from the file itself.
pub fn family(p: &Program) -> Family {
    if let From::Msi(g) = &p.from { return Family::Msi(g.clone()); }
    let inno = p.keys.iter().any(|k| Key::open(None, k, READ, false).and_then(|k| k.values()).is_ok_and(|v| v.iter().any(|v| show(&v.name).starts_with("Inno Setup:"))));
    if inno { return Family::Inno; }
    if let command::Starts::File(f, list::disk::Where::There, _) = command::read(&p.remove, &windows()) {
        // NSIS keeps its name in the data at the end of the file.
        if let Ok(b) = std::fs::read(&f) { if b.len() < 64 << 20 && b.windows(12).any(|x| x == b"NullsoftInst") { return Family::Nsis; } }
    }
    Family::Other
}
/// From Windows itself, not from a variable: whoever started us could have changed that.
pub fn windows() -> String { shimatsu_core::here::windows() }

/// How to remove it. `quiet`: without its questions, where the program allows that (for several at once).
pub fn way(p: &Program, quiet: bool) -> Way {
    match &p.from {
        From::Store(full, _) => return Way::Store(full.clone()),
        From::Steam(id) => return Way::Steam(id.clone()),
        From::Managed(_, _) if p.guarded => return Way::Refused(format!("It protects this PC, so only {} should remove it, as you do there.", p.maker)),
        From::Managed(m, id) => return Way::Managed(*m, id.clone()),
        _ => {}
    }
    if p.broken != Broken::None {
        if p.guarded { return Way::Refused(format!("{} It protects this PC, so only its own uninstaller or its maker's removal tool should remove it.", p.broken)); }
        return Way::Forced(p.broken.to_string());
    }
    let fam = family(p);
    // An antivirus or backup program never goes without its own questions, so nobody can have it removed behind your back.
    let quiet = quiet && !p.guarded;
    // Its own quiet line only for kinds we don't know: Inno Setup's own is often /SILENT, which still stops to ask.
    if quiet && fam == Family::Other && !p.quiet.trim().is_empty() { return Way::Own { line: p.quiet.clone(), quiet: true, family: fam }; }
    let line = match &fam {
        // Always the same program, from Windows' own folder, whatever the entry says.
        Family::Msi(g) => format!("\"{}\\System32\\msiexec.exe\" /x {g}{}", windows(), if quiet { " /qn /norestart" } else { "" }),
        Family::Inno if quiet => format!("{} /VERYSILENT /SUPPRESSMSGBOXES /NORESTART", p.remove),
        Family::Nsis if quiet => format!("{} /S", p.remove),
        _ => p.remove.clone(),
    };
    let quiet = quiet && matches!(fam, Family::Msi(_) | Family::Inno | Family::Nsis);
    Way::Own { line, quiet, family: fam }
}

/// What we know before anything happens. Taken while it's still installed, because its uninstaller takes the proof away.
pub struct Before {
    pub who: Who,
    /// Its settings in the registry, saved before its uninstaller runs.
    pub settings: Vec<Item>,
    /// What Shimatsu saw its setup do, if it watched.
    pub rec: Option<list::watch::Record>,
}
pub fn before(p: &Program, t: &World) -> Before {
    let who = Who::of(p);
    let (s, others) = inventory(p, t);
    let rec = list::watch::of(&p.keys, &list::watch::all());
    let uninstall = |n: &[u16]| show(&up(n)).contains("\\CURRENTVERSION\\UNINSTALL\\");
    let settings = find::find_with(&who, &others, &s, t, rec.as_ref()).into_iter().filter(|f| matches!(f.group, Group::Certain | Group::Probably)).filter_map(|f| match f.thing {
        Thing::Key(k) if !uninstall(&k) => Some(Item::new(What::Key(k), false, &f.says)),
        Thing::Value(k, v) if !uninstall(&k) => Some(Item::new(What::Value(k, v), false, &f.says)),
        _ => None,
    }).collect();
    Before { who, settings, rec }
}
/// Every other program, to tell its things apart.
/// Scoop's and Chocolatey's packages count too: their folders are theirs, whatever names them.
fn others(p: &Program, t: &World) -> Vec<Who> {
    list::all(t).iter().chain(&list::packages::installed()).filter(|o| (o.keys != p.keys || o.from != p.from) && !o.helps(p)).map(Who::light).collect()
}

/// Saves its settings into the box, so undo can give them back after its own uninstaller deleted them. Returns the job.
pub fn save(v: &mut Vault, p: &Program, b: &Before, now: u64) -> Res<Option<String>> {
    save_these(v, p, b, b.settings.clone(), now)
}
pub fn save_these(v: &mut Vault, p: &Program, b: &Before, items: Vec<Item>, now: u64) -> Res<Option<String>> {
    if items.is_empty() { return Ok(None); }
    let j = v.save(&p.name, Some(&b.who.id), items, now)?;
    Ok(Some(v.jobs[j].id.clone()))
}
/// Its settings for this account, and those for everyone: what's saved of the second must be out of other programs' reach,
/// and can only come back with administrator rights.
pub fn settings_by_place(b: &Before) -> (Vec<Item>, Vec<Item>) {
    b.settings.iter().cloned().partition(|i| !matches!(&i.what, What::Key(k) | What::Value(k, _) if show(&up(k)).starts_with(r"\REGISTRY\MACHINE\")))
}
/// Was this left out because the rules say so, or because it's gone? Anything else means it couldn't be saved.
pub fn by_rule(why: &str) -> bool {
    [No::Gone, No::WithOther, No::Windows, No::Guarded, No::Personal, No::Place, No::OtherPerson, No::Ours, No::OddName, No::Link].iter().any(|n| n.to_string() == why) || why.starts_with("Another program lives there")
}

/// Is it still installed? Looked at again, never taken from the uninstaller's word.
pub fn still_there(p: &Program) -> bool {
    match &p.from {
        From::Store(full, _) => list::store::list().iter().any(|o| matches!(&o.from, From::Store(f, _) if f == full)),
        From::Managed(m, id) => m.find(id).is_some(),
        _ => p.keys.iter().any(|k| Key::open(None, k, READ, false).is_ok()),
    }
}

/// What stayed behind, sorted by kind. Call once it's gone, with what was known before.
// Two independent readers of the same World. Always join before matching, saving or removing.
// Never reuse the inventory taken before the uninstaller for the look afterwards.
fn inventory(p: &Program, t: &World) -> (Scan, Vec<Who>) {
    std::thread::scope(|scope| {
        let other = std::thread::Builder::new().spawn_scoped(scope, || others(p, t));
        let scan = Scan::new(t);
        let owners = match other { Ok(h) => h.join().expect("program inventory"), Err(_) => others(p, t) };
        (scan, owners)
    })
}

/// Adds what a second look found (a package's entry in Windows' list, say) to what the first found. The same thing,
/// however it's spelled, is shown once: with the careful verdict if either look has one (another program uses it,
/// or it's yours), otherwise with the one that has proof. Where both have the same and one wasn't sure enough to tick it, it isn't.
pub fn merge(found: &mut Vec<Found>, more: Vec<Found>) {
    fn same(a: &Thing, b: &Thing) -> bool {
        match (a, b) {
            (Thing::Path(x), Thing::Path(y)) | (Thing::Key(x), Thing::Key(y)) => up(x) == up(y),
            (Thing::Value(k, v), Thing::Value(l, u)) => up(k) == up(l) && up(v) == up(u),
            (Thing::Service(x), Thing::Service(y)) | (Thing::Task(x), Thing::Task(y)) => x.eq_ignore_ascii_case(y),
            _ => false,
        }
    }
    let rank = |f: &Found| match f.group { Group::Shared => 0, Group::Yours => 1, Group::Certain => 2, Group::Probably => 3 };
    for m in more {
        match found.iter_mut().find(|f| same(&f.thing, &m.thing)) {
            Some(f) => if (rank(&m), m.ticked) < (rank(f), f.ticked) { *f = m; },
            None => found.push(m),
        }
    }
}

pub fn leftovers(p: &Program, b: &Before, t: &World) -> Vec<Found> {
    let (s, others) = inventory(p, t);
    find::find_with(&b.who, &others, &s, t, b.rec.as_ref())
}

/// What the core is asked to take for something found.
pub fn what_of(t: &Thing) -> What {
    match t {
        Thing::Path(p) => What::File(p.clone()),
        Thing::Key(k) => What::Key(k.clone()),
        Thing::Value(k, n) => What::Value(k.clone(), n.clone()),
        Thing::Service(s) => What::Service(w(s)),
        Thing::Task(t) => What::Task(w(t)),
    }
}

/// Puts the ticked things into the box. Things the core can't take yet stay, with the reason.
pub fn clean(v: &mut Vault, p: &Program, b: &Before, found: &[Found], now: u64) -> Res<(usize, Vec<(Found, String)>)> {
    let mut items = vec![];
    let mut skipped = vec![];
    for f in found.iter().filter(|f| f.ticked) {
        // Never, however it came to be ticked.
        if f.group == Group::Shared { skipped.push((f.clone(), "Another program still uses it.".into())); continue; }
        let what = what_of(&f.thing);
        // Ticked by the person if we wouldn't have ticked it ourselves.
        let by_hand = !matches!(f.group, Group::Certain) || f.kind == Kind::Yours;
        items.push(Item::new(what, by_hand, &f.says));
    }
    if items.is_empty() { return Err(if skipped.is_empty() { No::Gone } else { No::Failed("Another program still uses it.".into()) }); }
    // Services and tasks first: a running service holds its program's files, so its folder couldn't move yet.
    items.sort_by_key(|i| !matches!(i.what, What::Service(_) | What::Task(_)));
    let title = if p.broken != Broken::None { format!("{}, removed by force", p.name) } else { format!("{}, what stayed behind", p.name) };
    let j = v.remove(&title, Some(&b.who.id), items, now)?;
    Ok((j, skipped))
}

/// Asks Windows to remove a Store app for this account.
pub fn remove_store(full: &str) -> Result<(), String> {
    use windows::{core::HSTRING, Management::Deployment::PackageManager, Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED}};
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let m = PackageManager::new().map_err(|e| e.message().to_string())?;
    let r = m.RemovePackageAsync(&HSTRING::from(full)).and_then(|op| op.join()).map_err(|e| e.message().to_string())?;
    match r.ExtendedErrorCode() { Ok(c) if c.is_err() => Err(r.ErrorText().map(|t| t.to_string()).unwrap_or_else(|_| c.message().to_string())), _ => Ok(()) }
}

/// Scoop's own uninstall for this package, from this account and never with more rights, followed like any
/// uninstaller. The package is read again first, and only its name goes to Scoop.
pub fn start_scoop(id: &str) -> run::Start {
    use list::packages::Manager;
    if Manager::Scoop.find(id).is_none() { return run::Start::Failed("It isn't a Scoop package any more.".into()); }
    let Some(script) = list::packages::scoop_script() else { return run::Start::Failed("Scoop's own script wasn't found where Scoop keeps it.".into()) };
    let ps = format!(r"{}\System32\WindowsPowerShell\v1.0\powershell.exe", windows());
    run::start_file(&ps, &format!("-NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"{}\" uninstall {id}", script.display()))
}
/// How a package tool's run ended: these mean it did what it was asked (1605: it wasn't there; 3010, 1641: a restart
/// finishes it). Anything else, and the package counts as still there.
pub fn managed_ended(code: Option<u32>) -> bool { matches!(code, Some(0 | 1605 | 3010 | 1641)) }

/// Chocolatey's own program, for the helper: in its root as Windows' environment for everyone says, not linked,
/// changeable only by administrators, and signed by Chocolatey Software.
pub fn choco() -> Result<String, String> {
    use list::packages::Manager;
    for (_, root, _) in list::packages::roots().into_iter().filter(|r| r.0 == Manager::Chocolatey && r.2) {
        let f = root.join("choco.exe");
        if !shimatsu_core::files::only_admins(&w(&f.to_string_lossy())).unwrap_or(false) { continue; }
        return match signer(&f.to_string_lossy()) {
            Some(s) if s.starts_with("Chocolatey Software") => Ok(f.to_string_lossy().into()),
            _ => Err("Chocolatey's program isn't signed by Chocolatey Software, so Shimatsu won't start it.".into()),
        };
    }
    Err("Chocolatey's own program wasn't found where only administrators can change it.".into())
}
/// Who signed this file, as Windows checks it, without going online. None if it isn't validly signed in the file itself.
pub fn signer(file: &str) -> Option<String> {
    use std::{ffi::c_void, ptr::null_mut};
    use windows_sys::Win32::Security::{Cryptography::{CertGetNameStringW, CERT_NAME_SIMPLE_DISPLAY_TYPE}, WinTrust::*};
    let path: Vec<u16> = file.encode_utf16().chain([0]).collect();
    unsafe {
        let mut fi: WINTRUST_FILE_INFO = std::mem::zeroed();
        fi.cbStruct = size_of::<WINTRUST_FILE_INFO>() as u32;
        fi.pcwszFilePath = path.as_ptr();
        let mut d: WINTRUST_DATA = std::mem::zeroed();
        d.cbStruct = size_of::<WINTRUST_DATA>() as u32;
        d.dwUIChoice = WTD_UI_NONE;
        d.fdwRevocationChecks = WTD_REVOKE_NONE;
        d.dwUnionChoice = WTD_CHOICE_FILE;
        d.Anonymous.pFile = &mut fi;
        d.dwStateAction = WTD_STATEACTION_VERIFY;
        d.dwProvFlags = WTD_CACHE_ONLY_URL_RETRIEVAL;
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let ok = WinVerifyTrust(null_mut(), &mut action, &mut d as *mut _ as *mut c_void) == 0;
        let mut name = None;
        if ok {
            let data = WTHelperProvDataFromStateData(d.hWVTStateData);
            let s = if data.is_null() { null_mut() } else { WTHelperGetProvSignerFromChain(data, 0, 0, 0) };
            if !s.is_null() && (*s).csCertChain > 0 && !(*s).pasCertChain.is_null() {
                let cert = (*(*s).pasCertChain).pCert;
                let mut b = [0u16; 256];
                let n = CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, null_mut(), b.as_mut_ptr(), 256) as usize;
                if n > 1 { name = Some(String::from_utf16_lossy(&b[..n - 1])); }
            }
        }
        d.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(null_mut(), &mut action, &mut d as *mut _ as *mut c_void);
        name
    }
}

/// Opens Steam's own question for this game. Steam decides, and we look afterwards.
pub fn hand_to_steam(id: &str) -> bool {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    if !id.bytes().all(|b| b.is_ascii_digit()) { return false; }
    let url: Vec<u16> = format!("steam://uninstall/{id}").encode_utf16().chain([0]).collect();
    let open: Vec<u16> = "open".encode_utf16().chain([0]).collect();
    unsafe { ShellExecuteW(std::ptr::null_mut(), open.as_ptr(), url.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) as isize > 32 }
}

/// Starts an uninstaller line. If it needs administrator rights, Windows asks the person, and only it gets them.
pub fn start(line: &str) -> run::Start {
    match run::start(line) {
        run::Start::NeedsAdmin => { let (f, rest) = split(line); run::start_raised(&f, &rest) }
        s => s,
    }
}
/// What the helper may start with its rights: one exact file that only administrators can have put there or changed,
/// with what comes after it. Anything else is started by the window, and Windows asks about that file itself.
pub fn exact(line: &str) -> Option<(String, String)> {
    let (f, rest) = split(line);
    let f = f.trim().replace('/', "\\");
    let low = f.to_lowercase();
    // Programs that only start what they're told: what that is can't be checked well enough. Windows' installer only with a product's number.
    let name = low.rsplit('\\').next().unwrap_or("");
    let name = name.strip_suffix(".exe").unwrap_or(name);
    const HOSTS: [&str; 18] = ["cmd", "powershell", "pwsh", "wscript", "cscript", "mshta", "regsvr32", "java", "javaw", "python", "pythonw", "conhost", "explorer", "wmic", "forfiles", "msbuild", "installutil", "schtasks"];
    if HOSTS.contains(&name) { return None; }
    let file = if f.contains('\\') { if name != "msiexec" { f.clone() } else { format!("{}\\System32\\msiexec.exe", windows()) } } else { format!("{}\\System32\\{name}.exe", windows()) };
    if name == "msiexec" {
        let g = command::guid(&rest)?;
        let sure = rest.split_whitespace().all(|w| { let l = w.to_lowercase(); l == g.to_lowercase() || ["/x", "/i", "/qn", "/qb", "/passive", "/norestart"].contains(&l.as_str()) || l.strip_prefix("/x").or(l.strip_prefix("/i")) == Some(&g.to_lowercase()) });
        if !sure { return None; }
    }
    if !file.to_lowercase().ends_with(".exe") || !shimatsu_core::files::only_admins(&w(&file)).unwrap_or(false) { return None; }
    if name == "rundll32" {
        let command::Starts::File(dll, list::disk::Where::There, _) = command::read(line, &windows()) else { return None };
        if !shimatsu_core::files::only_admins(&w(&dll)).unwrap_or(false) { return None; }
    }
    Some((file, rest))
}
/// The program and what comes after it, the way Windows reads a command line.
pub fn split(line: &str) -> (String, String) {
    let l = line.trim_start();
    if let Some(r) = l.strip_prefix('"') { if let Some(e) = r.find('"') { return (r[..e].to_string(), r[e + 1..].trim_start().to_string()); } }
    let low = l.to_lowercase();
    match low.find(".exe") { Some(e) if l[e + 4..].is_empty() || l[e + 4..].starts_with(' ') => (l[..e + 4].to_string(), l[e + 4..].trim_start().to_string()), _ => match l.split_once(' ') { Some((a, b)) => (a.into(), b.into()), None => (l.into(), String::new()) } }
}
/// The program's own files that aren't its uninstaller: what may run on after the uninstaller ends.
pub fn own_files(b: &Before, line: &str) -> Vec<String> {
    let (f, _) = split(line);
    let me = f.rsplit('\\').next().unwrap_or("").to_lowercase();
    b.who.exes.iter().filter(|e| **e != me).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Only reads, and only Windows' own files.
    #[test]
    fn what_the_helper_may_start() {
        let win = windows();
        let g = "{11111111-2222-3333-4444-555555555555}";
        for l in [format!("\"{win}\\System32\\msiexec.exe\" /x {g} /qn /norestart"), format!("MsiExec.exe /X{g}"), format!("{win}\\System32\\PING.EXE -n 1")] {
            let e = exact(&l);
            assert!(e.as_ref().is_some_and(|e| e.0.to_lowercase().starts_with(&win.to_lowercase())), "{l}: {e:?}");
        }
        let own = std::env::current_exe().unwrap().display().to_string();
        for l in [format!("\"{own}\" /x"), format!("rundll32.exe \"{own}\",Now"), "cmd /c del x".into(), format!("{win}\\System32\\cmd.exe /c x"), "powershell -File x.ps1".into(), format!("msiexec /i C:\\x\\a.msi {g}"), format!("msiexec /x {g} TRANSFORMS=C:\\x.mst"), "\\\\server\\x\\u.exe".into(), "C:\\No Such\\u.exe".into(), String::new()] {
            assert_eq!(exact(&l), None, "{l}");
        }
    }
    /// A package goes through its own tool, by its name alone, unless it protects this PC.
    #[test]
    fn the_same_thing_is_shown_once_with_the_careful_verdict() {
        let f = |p: &str, group: Group, ticked: bool| Found { thing: Thing::Path(w(p)), kind: Kind::Program, group, ticked, bytes: 0, files: 1, says: String::new() };
        let mut found = vec![f(r"C:\Program Files\Night Ink", Group::Probably, false), f(r"C:\Users\x\Docs", Group::Certain, true)];
        merge(&mut found, vec![f(r"C:\PROGRAM FILES\NIGHT INK", Group::Certain, true), f(r"C:\users\X\docs", Group::Yours, false), f(r"C:\Temp\ink", Group::Probably, false)]);
        assert_eq!(found.len(), 3);
        assert!(found[0].ticked && found[0].group == Group::Certain, "proof beats a hint");
        assert!(!found[1].ticked && found[1].group == Group::Yours, "yours beats proof");
        let mut kept = vec![f(r"C:\x", Group::Shared, false)];
        merge(&mut kept, vec![f(r"c:\X", Group::Certain, true)]);
        assert!(!kept[0].ticked, "another program's stays unticked");
        // Its folder, with another program left in it: one look saw that, the other didn't.
        for (first, second) in [(true, false), (false, true)] {
            let mut v = vec![f(r"C:\x", Group::Certain, first)];
            merge(&mut v, vec![f(r"C:\X", Group::Certain, second)]);
            assert!(!v[0].ticked, "left unticked on purpose by one of the two looks");
        }
    }
    #[test]
    fn a_package_goes_through_its_tool() {
        use list::packages::Manager;
        let mut p = Program { from: From::Managed(Manager::Chocolatey, "night-ink".into()), name: "night-ink".into(), maker: "Chocolatey".into(), keys: vec![], home: None, told: true, only_me: false, icon: String::new(), version: String::new(), day: None, about: false, used: None, outside: None, unplugged: false, claims: None, remove: "C:\\x\\u.exe".into(), quiet: String::new(), broken: Broken::None, hidden: None, role: list::Role::Own, guarded: false };
        assert_eq!(way(&p, true), Way::Managed(Manager::Chocolatey, "night-ink".into()));
        assert!(!still_there(&p), "no made-up package is in a real root");
        p.guarded = true;
        assert!(matches!(way(&p, true), Way::Refused(_)));
    }
    /// An unsigned file has no signer; a signed one names its maker.
    #[test]
    fn signers_are_read_from_the_file() {
        assert_eq!(signer(&std::env::current_exe().unwrap().display().to_string()), None);
        let pwsh = r"C:\Program Files\PowerShell\7\pwsh.exe";
        if std::path::Path::new(pwsh).exists() { assert_eq!(signer(pwsh).as_deref(), Some("Microsoft Corporation")); }
        assert!(managed_ended(Some(0)) && managed_ended(Some(3010)) && !managed_ended(Some(1)) && !managed_ended(None));
    }
}
