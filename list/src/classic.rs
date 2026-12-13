// SPDX-License-Identifier: GPL-3.0-only

//! Ordinary programs: what their setups wrote into the part of the registry Windows makes its own list from.
use crate::{clean, command::{self, packed, Starts}, disk::{self, Where}, Broken, Day, From, Hidden, Program, Role};
use shimatsu_core::{here::{expand, home_of}, names::*, reg::{self, Key, Rights, Value}, World};
use std::collections::HashMap;
use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::{SystemInformation::GetLocalTime, Time::*}, UI::Shell::SHLoadIndirectString};

const READ: Rights = Rights { admin: false };
/// Where the entries are, and whether only this account has them.
pub const ROOTS: [(&str, bool); 3] = [
    (r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", false),
    (r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall", false),
    (r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", true),
];

struct Entry(HashMap<String, Value>);
impl Entry {
    fn of(k: &Key) -> Option<Entry> { Some(Entry(k.values().ok()?.into_iter().map(|v| (show(&up(&v.name)), v)).collect())) }
    fn text(&self, name: &str) -> String {
        let Some(v) = self.0.get(name).filter(|v| matches!(v.kind, 1 | 2)) else { return String::new() };
        show(reg::u16s(&v.data).split(|&c| c == 0).next().unwrap_or(&[]))
    }
    fn path(&self, name: &str) -> String { expand(self.text(name).trim()).trim().to_string() }
    fn number(&self, name: &str) -> Option<u64> {
        let v = self.0.get(name)?;
        match (v.kind, v.data.len()) { (4, 4) => Some(u32::from_le_bytes(v.data[..].try_into().ok()?) as u64), (11, 8) => Some(u64::from_le_bytes(v.data[..].try_into().ok()?)), _ => None }
    }
    fn on(&self, name: &str) -> bool { self.number(name).is_some_and(|n| n != 0) }
    /// Exactly a 1 of the usual kind: that's what Windows looks for.
    fn one(&self, name: &str) -> bool { self.0.get(name).is_some_and(|v| v.kind == 4 && v.data == [1, 0, 0, 0]) }
}

pub fn list(t: &World) -> Vec<Program> {
    let windows = show(&t.windows);
    let mut out: Vec<Program> = vec![];
    let mut guesses = vec![];
    for (root, only_me) in ROOTS {
        let Some(top) = reg::native(root, &t.sid) else { continue };
        let Ok(list) = Key::open(None, &top, READ, false) else { continue };
        for id in list.children().unwrap_or_default() {
            let Ok(k) = Key::open(Some(&list), &id, READ, false) else { continue };
            let Some(e) = Entry::of(&k) else { continue };
            let Some((p, g)) = one(t, &windows, join(&top, &id), &show(&id), &e, only_me, k.written().unwrap_or(0)) else { continue };
            // Some setups write the same entry twice, for both kinds of programs.
            let last = |p: &Program| p.keys[0].rsplit(|&c| c == b'\\' as u16).next().map(up);
            let same = |o: &&mut Program| o.only_me == p.only_me && o.name == p.name && o.version == p.version && o.maker == p.maker && o.remove == p.remove && o.hidden == p.hidden && last(o) == last(&p);
            if let Some(o) = out.iter_mut().find(same) { o.keys.extend(p.keys); continue; }
            out.push(p);
            guesses.push(g);
        }
    }
    // A folder we only worked out can't be in one another program says is its own, nor one several programs point to.
    // It may hold another program: Steam holds its games. Those aren't counted twice.
    let told: Vec<Name> = out.iter().filter_map(|p| p.home.as_ref()).map(|h| up(h)).collect();
    let mut many: HashMap<Name, usize> = HashMap::new();
    for (_, g) in out.iter().zip(&guesses).filter(|(p, _)| p.home.is_none()) { for f in g.iter().map(|g| up(g)).collect::<std::collections::HashSet<_>>() { *many.entry(f).or_default() += 1; } }
    for (p, g) in out.iter_mut().zip(guesses) {
        if p.home.is_none() { p.home = g.into_iter().find(|g| many[&up(g)] == 1 && !told.iter().any(|t| within(&up(g), t)) && disk::folder(&show(g)) == Where::There); }
    }
    out
}

/// One entry, and the folders it may live in if it doesn't say.
fn one(t: &World, windows: &str, key: Name, id: &str, e: &Entry, only_me: bool, written: u64) -> Option<(Program, Vec<Name>)> {
    // Windows' own programs give their name in the language of the PC, from inside a file.
    let plain = e.text("DISPLAYNAME");
    let plain = if e.0.get("DISPLAYNAME").is_some_and(|v| v.kind == 2) { expand(&plain) } else { plain };
    let shown = Some(e.path("DISPLAYNAME_LOCALIZED")).filter(|s| !s.is_empty()).or(Some(plain).filter(|s| !s.is_empty()))?;
    let shown = if shown.starts_with('@') { indirect(&expand(&shown)).unwrap_or(shown) } else { shown };
    let name = Some(clean(&shown)).filter(|n| !n.is_empty()).unwrap_or(clean(id));
    let maker = clean(&e.text("PUBLISHER"));
    let remove = e.path("UNINSTALLSTRING");
    let starts = command::read(&remove, windows);
    let number = command::guid(id).filter(|g| g.len() == id.len());
    let msi = match &starts { Starts::Msi(g) => Some(g.clone()), _ if e.one("WINDOWSINSTALLER") => number, _ => None };
    let steam = id.strip_prefix("Steam App ").filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && remove.to_lowercase().contains("steam://uninstall/"));
    let mut unplugged = false;
    let broken = match (&msi, &starts) {
        (Some(g), _) => installer(g, &t.sid),
        // Windows' installer, by its own words, but without the number it would need.
        _ if e.one("WINDOWSINSTALLER") => Broken::Unknown,
        (_, Starts::Nothing) if !e.on("NOREMOVE") => Broken::NoUninstaller,
        (_, Starts::File(f, Where::Missing, _)) => Broken::Missing(clean(f)),
        (_, Starts::File(_, Where::Unplugged, _)) => { unplugged = true; Broken::None }
        _ => Broken::None,
    };
    // Where it lives. Only a folder of its own counts: "C:\Program Files" is what some setups write by mistake.
    let own = |p: &Name| split(p).is_ok_and(|s| s.len() > 1) && !within(p, &t.windows) && !t.places.iter().chain(&t.personal).chain(&t.closed).any(|q| within(q, p)) && !store_room(p);
    let said = home_of(&e.path("INSTALLLOCATION"), false).filter(own);
    let spot = said.as_ref().map(|h| disk::folder(&show(h)));
    unplugged |= spot == Some(Where::Unplugged);
    let home = said.filter(|_| matches!(spot, Some(Where::There | Where::Unplugged)));
    // The picture is better than the uninstaller: several programs can share one uninstaller.
    let exe = match &starts { Starts::File(f, Where::There, _) => home_of(f, true), _ => None };
    let guesses: Vec<Name> = [home_of(&e.path("DISPLAYICON"), true), exe].into_iter().flatten().map(|p| higher(p, &own)).filter(own).collect();
    let (said_day, written) = (date(&e.text("INSTALLDATE")), day(written));
    // Shown is what at least one of Windows' two lists shows: the old one in the Control Panel, or the one in Settings.
    // Windows sorts updates by the program they belong to. What they call themselves doesn't count.
    // Settings already counts an empty mark, the Control Panel only together with no uninstaller.
    let update = !e.text("PARENTKEYNAME").is_empty() || e.0.contains_key("PARENTKEYNAME") && starts == Starts::Nothing;
    // For Windows' installer, Windows asks the installer, and leaves out what it doesn't know.
    let forgotten = e.one("WINDOWSINSTALLER") && broken == Broken::Unknown;
    Some((Program {
        from: match (steam, msi) { (Some(n), _) => From::Steam(n.into()), (_, Some(g)) => From::Msi(g), _ => From::Setup },
        keys: vec![key],
        version: clean(&e.text("DISPLAYVERSION")),
        about: said_day.is_none(),
        day: said_day.or(written),
        used: None,
        told: home.is_some(),
        home,
        outside: None,
        unplugged,
        // In thousands. Some write the bytes there, which gives a program bigger than any drive.
        claims: e.number("ESTIMATEDSIZE").filter(|&n| n > 0 && n < 4 << 30).map(|n| n * 1024),
        icon: e.path("DISPLAYICON"),
        only_me,
        quiet: e.path("QUIETUNINSTALLSTRING"),
        remove,
        broken,
        hidden: if e.one("SYSTEMCOMPONENT") { Some(Hidden::Asked) } else if update { Some(Hidden::Update) } else if forgotten { Some(Hidden::NoWay) } else { None },
        guarded: false,
        role: if shared(&name, &maker) { Role::Shared } else if e.on("NOREMOVE") { Role::Fixed } else { Role::Own },
        name,
        maker,
    }, guesses))
}

/// `@C:\Windows\System32\mstsc.exe,-4000`: text kept inside a file. Only read, never started, and only from this PC's own drives.
fn indirect(s: &str) -> Option<String> {
    let file = s.get(1..)?.rsplit_once(',').map_or(s.get(1..)?, |(f, _)| f);
    if disk::file(file) != Where::There { return None; }
    let mut out = vec![0u16; 1024];
    if unsafe { SHLoadIndirectString(wz(s).as_ptr(), out.as_mut_ptr(), 1024, std::ptr::null_mut()) } < 0 { return None; }
    Some(show(&out[..out.iter().position(|&c| c == 0)?]))
}
/// Folders where Windows and setups keep uninstallers and pictures of many programs.
fn store_room(p: &[u16]) -> bool {
    let p = format!("{}\\", show(&up(p)));
    [r"\PACKAGE CACHE\", r"\INSTALLSHIELD INSTALLATION INFORMATION\", r"\COMMON FILES\", r"\WINDOWSAPPS\", r"\TEMP\"].iter().any(|s| p.contains(s))
}
/// `C:\App\uninstall\remove.exe` lives in `C:\App`. `C:\Drivers\Setup` stays what it is: that could be anyone's setup.
fn higher(p: Name, own: &dyn Fn(&Name) -> bool) -> Name {
    const SUB: [&str; 20] = ["BIN", "BIN32", "BIN64", "X64", "X86", "64BIT", "32BIT", "WIN64", "WIN32", "UNINST", "_UNINST", "UNINSTALL", "_UNINSTALL", "UNINSTALLER", "UNINSTALL INFORMATION", "RES", "RESOURCES", "ICONS", "IMAGES", "ASSETS"];
    let Ok((a, n)) = parent(&p).map(|(a, n)| (a.to_vec(), show(&up(n)))) else { return p };
    if SUB.contains(&n.as_str()) && own(&a) { higher(a, own) } else { p }
}
/// Parts several programs use. They can go, but not without a warning, and they're never leftovers.
pub fn shared(name: &str, maker: &str) -> bool {
    let n = name.to_lowercase();
    const MS: [&[&str]; 14] = [&["visual c++", "redist"], &["visual c++", "runtime"], &["visual basic", "runtime"], &[".net", "runtime"], &[".net", "framework"], &[".net", "host"], &["asp.net core"], &["desktop runtime"], &["webview2"], &["directx"], &["xna framework"], &["windows app runtime"], &["edge update"], &["msxml"]];
    // Some of Microsoft's leave out the maker.
    (maker.is_empty() || maker.to_lowercase().starts_with("microsoft")) && MS.iter().any(|w| w.iter().all(|w| n.contains(w)))
        || ["openal", "vulkan run time", "vulkan runtime", "nvidia physx"].iter().any(|w| n.starts_with(w))
        || n.contains("java") && n.contains("runtime environment")
}

/// Does Windows' own installer still know this product, and does it still have the file it needs?
fn installer(number: &str, sid: &str) -> Broken {
    let mut known = false;
    for who in ["S-1-5-18", sid] {
        let at = format!(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\{who}\Products\{}", packed(number));
        let Some(k) = reg::native(&at, sid).and_then(|p| Key::open(None, &p, READ, false).ok()) else { continue };
        known = true;
        let Some(e) = Key::open(Some(&k), &w("InstallProperties"), READ, false).ok().and_then(|k| Entry::of(&k)) else { continue };
        let file = e.path("LOCALPACKAGE");
        if !file.is_empty() && disk::file(&file) != Where::Missing { return Broken::None; }
    }
    if known { Broken::NoPackage } else { Broken::Unknown }
}

fn today() -> Day {
    let mut s: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut s); }
    (s.wYear, s.wMonth, s.wDay)
}
fn real(d: Day) -> Option<Day> {
    let last = match d.1 { 2 if d.0 % 4 == 0 && (d.0 % 100 != 0 || d.0 % 400 == 0) => 29, 2 => 28, 4 | 6 | 9 | 11 => 30, _ => 31 };
    ((1995..=today().0).contains(&d.0) && (1..=12).contains(&d.1) && (1..=last).contains(&d.2) && d <= today()).then_some(d)
}
/// `20261203`, as Windows wants it, or `2026-12-03`. Others can be read two ways, so they don't count.
pub fn date(s: &str) -> Option<Day> {
    let s = s.trim();
    let n = |a: usize, b: usize| s.get(a..b).filter(|t| t.bytes().all(|b| b.is_ascii_digit()))?.parse().ok();
    match s.len() {
        8 => real((n(0, 4)?, n(4, 6)?, n(6, 8)?)),
        10 if b"-/.".contains(&s.as_bytes()[4]) && s.as_bytes()[7] == s.as_bytes()[4] => real((n(0, 4)?, n(5, 7)?, n(8, 10)?)),
        _ => None,
    }
}
/// The day here, for a moment in Windows' own count.
pub fn day(at: u64) -> Option<Day> {
    let f = FILETIME { dwLowDateTime: at as u32, dwHighDateTime: (at >> 32) as u32 };
    let (mut u, mut l): (SYSTEMTIME, SYSTEMTIME) = unsafe { std::mem::zeroed() };
    if at == 0 || unsafe { FileTimeToSystemTime(&f, &mut u) == 0 || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &u, &mut l) == 0 } { return None; }
    real((l.wYear, l.wMonth, l.wDay))
}
