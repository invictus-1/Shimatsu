// SPDX-License-Identifier: GPL-3.0-only
//! Scoop and Chocolatey packages: found in their roots (the usual place, or the one set in Windows' own
//! environment), removed only by their own tool with nothing but the package's name. Never run a manifest.
use crate::{Broken, From, Program, Role};
use shimatsu_core::{files, here::folder, names::*};
use std::path::{Path, PathBuf};
use windows_sys::Win32::UI::Shell::{FOLDERID_Profile, FOLDERID_ProgramData};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Manager { Scoop, Chocolatey }
impl Manager {
    pub fn label(self) -> &'static str { match self { Self::Scoop => "Scoop", Self::Chocolatey => "Chocolatey" } }
    /// Where its packages are, below its root.
    fn sub(self) -> &'static str { match self { Self::Scoop => "apps", Self::Chocolatey => "lib" } }
    /// This package as it is now, read again from its root: nothing a caller kept is trusted.
    pub fn find(self, id: &str) -> Option<Program> {
        if !valid(id) { return None; }
        roots().into_iter().filter(|r| r.0 == self && r.2).find_map(|(m, root, _)| m.package(&root.join(m.sub()), id))
    }
    fn package(self, root: &Path, id: &str) -> Option<Program> {
        use std::os::windows::fs::MetadataExt;
        if !valid(id) { return None; }
        let dir = root.join(id);
        if !plain(&dir) { return None; }
        let manifest = match self {
            // Scoop 0.6 writes scoop-manifest.json; earlier ones manifest.json. Scoop reads them in that order too.
            Self::Scoop => { let v = version(&dir)?; ["scoop-manifest.json", "manifest.json"].iter().map(|n| v.join(n)).find(|p| p.exists())? }
            Self::Chocolatey => dir.join(format!("{id}.nuspec")),
        };
        let meta = std::fs::symlink_metadata(&manifest).ok()?;
        if !meta.is_file() || meta.file_attributes() & 0x400 != 0 || meta.len() > 2_097_152 { return None; }
        let data = std::fs::read_to_string(&manifest).ok()?;
        if !matches_manifest(self, id, &data) { return None; }
        Some(Program {
            from: From::Managed(self, id.to_string()), name: id.to_string(), maker: self.label().into(),
            home: Some(w(&dir.to_string_lossy())), only_me: self == Self::Scoop, told: true, keys: vec![],
            icon: String::new(), version: String::new(), day: None, about: false, used: None, outside: None,
            unplugged: false, claims: None, remove: String::new(), quiet: String::new(), broken: Broken::None,
            hidden: None, role: Role::Own, guarded: false,
        })
    }
}
fn plain(p: &Path) -> bool { p.is_absolute() && files::walk(&w(&p.to_string_lossy()), false).is_ok() }
// Only a direct sibling version may stand behind Scoop's current junction.
fn version(dir: &Path) -> Option<PathBuf> {
    let current = dir.join("current");
    if plain(&current) { return Some(current); }
    let link = std::fs::read_link(&current).ok()?;
    let dest = Path::new(link.to_str()?.strip_prefix(r"\\?\").unwrap_or(link.to_str()?));
    if !dest.parent()?.to_str()?.eq_ignore_ascii_case(dir.to_str()?) || !plain(dest) { return None; }
    Some(dest.to_owned())
}
pub fn valid(id: &str) -> bool {
    let bytes = id.as_bytes();
    (1..=100).contains(&id.len()) && bytes[0].is_ascii_alphanumeric()
        && !id.contains("..") && !id.ends_with('.') && bytes.iter().all(|c| c.is_ascii_alphanumeric() || b"-._".contains(c))
        && !["all", "scoop", "chocolatey"].contains(&id.to_ascii_lowercase().as_str())
}
fn matches_manifest(m: Manager, id: &str, text: &str) -> bool {
    let s = text.trim_start_matches('\u{feff}').trim();
    match m {
        Manager::Scoop => s.starts_with('{') && s.ends_with('}') && s.contains("\"version\""),
        Manager::Chocolatey => s.split_once("<id>").and_then(|(_, r)| r.split_once("</id>"))
            .is_some_and(|(v, rest)| v.trim().eq_ignore_ascii_case(id) && !rest.contains("<id>")),
    }
}
/// A value of Windows' own environment, for this account or for everyone: never this program's, which whoever
/// started it could have changed.
fn setting(everyone: bool, name: &str) -> Option<PathBuf> {
    use shimatsu_core::reg::{u16s, Key, Rights};
    let at = if everyone { r"\REGISTRY\MACHINE\SYSTEM\CurrentControlSet\Control\Session Manager\Environment".to_string() } else { format!(r"\REGISTRY\USER\{}\Environment", shimatsu_core::reg::my_sid()) };
    let k = Key::open(None, &w(&at), Rights { admin: false }, false).ok()?;
    let v = k.values().ok()?.into_iter().find(|v| show(&v.name).eq_ignore_ascii_case(name) && matches!(v.kind, 1 | 2))?;
    let t = shimatsu_core::here::expand(show(&u16s(&v.data)).trim_end_matches('\0').trim());
    let p = PathBuf::from(t.trim_end_matches('\\'));
    (p.is_absolute() && p.to_str().is_some_and(|s| s.len() > 3)).then_some(p)
}
/// Every root: its tool, the folder, and whether its packages are listed (global Scoop is only protected).
pub fn roots() -> Vec<(Manager, PathBuf, bool)> {
    let mut v = vec![];
    if let Some(me) = folder(&FOLDERID_Profile) { v.push((Manager::Scoop, PathBuf::from(show(&me)).join("scoop"), true)); }
    if let Some(p) = setting(false, "SCOOP") { v.push((Manager::Scoop, p, true)); }
    if let Some(data) = folder(&FOLDERID_ProgramData) {
        v.push((Manager::Scoop, PathBuf::from(show(&data)).join("scoop"), false));
        v.push((Manager::Chocolatey, PathBuf::from(show(&data)).join("chocolatey"), true));
    }
    if let Some(p) = setting(true, "SCOOP_GLOBAL") { v.push((Manager::Scoop, p, false)); }
    if let Some(p) = setting(true, "ChocolateyInstall") { v.push((Manager::Chocolatey, p, true)); }
    let mut seen = vec![];
    v.retain(|r| { let k = r.1.to_string_lossy().to_lowercase(); if seen.contains(&k) { false } else { seen.push(k); true } });
    v
}

/// What a place inside a package tool's root is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Area {
    /// Scoop keeps a program's data here between versions: it may be the person's.
    Persist,
    /// The tool's own: its packages, records, links and downloads. Never a leftover.
    Tool,
}
#[cfg(test)]
thread_local! {
    /// Made-up roots for a test, so nothing is looked for in a real Scoop or Chocolatey.
    pub static TEST_ROOTS: std::cell::RefCell<Option<Vec<(String, Manager)>>> = const { std::cell::RefCell::new(None) };
}
/// The roots, in small letters with a backslash at the end, for `area`.
pub fn areas() -> Vec<(String, Manager)> {
    #[cfg(test)]
    if let Some(r) = TEST_ROOTS.with(|t| t.borrow().clone()) { return r; }
    roots().into_iter().map(|(m, p, _)| (format!("{}\\", p.to_string_lossy().to_lowercase().trim_end_matches('\\')), m)).collect() }
pub fn area(path: &str, roots: &[(String, Manager)]) -> Option<Area> {
    let low = format!("{}\\", path.to_lowercase().replace('/', "\\").trim_start_matches(r"\\?\").trim_end_matches('\\'));
    let (root, m) = roots.iter().find(|(r, _)| low.starts_with(r.as_str()))?;
    Some(if *m == Manager::Scoop && low[root.len()..].starts_with("persist\\") { Area::Persist } else { Area::Tool })
}

/// The entries in Windows' list of programs that Chocolatey noted for this package when it was installed
/// (`.chocolatey\<id>.<version>\.registry`): only the last part of each key's name, compared, never run.
pub fn chocolatey_entries(id: &str) -> Vec<String> {
    if !valid(id) { return vec![]; }
    let mut out = vec![];
    for (_, root, _) in roots().into_iter().filter(|r| r.0 == Manager::Chocolatey && r.2) {
        let records = root.join(".chocolatey");
        if !plain(&records) { continue; }
        let Ok(rd) = std::fs::read_dir(&records) else { continue };
        let lead = format!("{}.", id.to_lowercase());
        for e in rd.flatten().take(4096) {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if !n.strip_prefix(&lead).is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit())) { continue; }
            out.extend(registry_keys(&e.path().join(".registry")));
        }
    }
    out.sort(); out.dedup(); out
}
fn registry_keys(file: &Path) -> Vec<String> {
    use std::os::windows::fs::MetadataExt;
    let Ok(m) = std::fs::symlink_metadata(file) else { return vec![] };
    if !m.is_file() || m.file_attributes() & 0x400 != 0 || m.len() > 4_194_304 { return vec![]; }
    let Ok(t) = std::fs::read_to_string(file) else { return vec![] };
    keys_in(&t)
}
fn keys_in(text: &str) -> Vec<String> {
    text.split("<KeyPath>").skip(1).filter_map(|r| r.split_once("</KeyPath>")).map(|(k, _)| k.trim()).filter(|k| k.to_lowercase().contains(r"\currentversion\uninstall\"))
        .filter_map(|k| k.rsplit('\\').next()).filter(|n| !n.is_empty() && n.len() <= 255).map(str::to_lowercase).collect()
}

/// The path of Scoop's own script for this account, after the same checks as a package: not linked, its current
/// version a direct sibling.
pub fn scoop_script() -> Option<PathBuf> {
    for (_, root, _) in roots().into_iter().filter(|r| r.0 == Manager::Scoop && r.2) {
        let dir = root.join(r"apps\scoop");
        if !plain(&dir) { continue; }
        let Some(cur) = version(&dir) else { continue };
        let f = cur.join(r"bin\scoop.ps1");
        let Ok(m) = std::fs::symlink_metadata(&f) else { continue };
        use std::os::windows::fs::MetadataExt;
        if m.is_file() && m.file_attributes() & 0x400 == 0 && plain(f.parent()?) { return Some(f); }
    }
    None
}

pub fn installed() -> Vec<Program> {
    let mut programs = vec![];
    for (m, root, listed) in roots() {
        if !listed { continue; }
        let root = root.join(m.sub());
        if !plain(&root) { continue; }
        let Ok(rd) = std::fs::read_dir(&root) else { continue };
        for e in rd.flatten() {
            if let Some(p) = e.file_name().to_str().and_then(|id| m.package(&root, id)) {
                if !programs.iter().any(|o: &Program| o.from == p.from) { programs.push(p); }
            }
        }
    }
    programs
}

#[test]
fn only_matching_packages_are_shown() {
    for id in ["", "-x", "all", "All", "a/b", "x..y", "two words", "a|b", "a\"b", "a:b", "a.", "scoop", "chocolatey"] { assert!(!valid(id)); }
    assert!(valid("night-ink.install"));
    assert!(!matches_manifest(Manager::Chocolatey, "ink", "<id>paint</id>"));
    assert!(matches_manifest(Manager::Chocolatey, "ink", "<id>Ink</id>"));
    assert!(matches_manifest(Manager::Scoop, "ink", r#"{"version":"4"}"#));
}

#[test]
fn a_package_is_found_by_its_manifest() {
    use std::io::Write;
    let root = std::env::temp_dir().join(format!("sample-managers-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let pkg = root.join("night-ink");
    std::fs::create_dir_all(pkg.join("current")).unwrap();
    std::fs::File::create_new(pkg.join("night-ink.nuspec")).unwrap().write_all(b"<id>Night-Ink</id>").unwrap();
    std::fs::File::create_new(pkg.join("current/manifest.json")).unwrap().write_all(br#"{"version":"2"}"#).unwrap();
    for m in [Manager::Scoop, Manager::Chocolatey] {
        let p = m.package(&root, "night-ink").unwrap();
        assert!(p.role == Role::Own && p.remove.is_empty() && p.keys.is_empty());
        assert_eq!(p.maker, m.label());
    }
    // Scoop 0.6's name for it, behind a version the way Scoop links it.
    let tea = root.join("morning-tea");
    std::fs::create_dir_all(tea.join("current")).unwrap();
    std::fs::File::create_new(tea.join("current/scoop-manifest.json")).unwrap().write_all(br#"{"version":"1.0.0"}"#).unwrap();
    assert!(Manager::Scoop.package(&root, "morning-tea").is_some());
    assert!(Manager::Scoop.package(&root, "night-ink-two").is_none());
}

#[test]
fn package_tools_keep_their_own_folders() {
    let roots = vec![(r"c:\users\sample\scoop\".to_string(), Manager::Scoop), (r"c:\programdata\chocolatey\".to_string(), Manager::Chocolatey)];
    assert_eq!(area(r"C:\Users\Sample\scoop\persist\night-ink\settings.json", &roots), Some(Area::Persist));
    assert_eq!(area(r"C:\Users\Sample\scoop\apps\night-ink", &roots), Some(Area::Tool));
    assert_eq!(area(r"C:\Users\Sample\scoop", &roots), Some(Area::Tool));
    assert_eq!(area(r"\\?\C:\ProgramData\chocolatey\lib-bkp\night-ink", &roots), Some(Area::Tool));
    assert_eq!(area(r"C:\ProgramData\chocolatey\.chocolatey\night-ink.2.0", &roots), Some(Area::Tool));
    assert_eq!(area(r"C:\ProgramData\chocolateys", &roots), None);
    assert_eq!(area(r"C:\Users\Sample\scoopy\persist", &roots), None);
    assert_eq!(area(r"C:\Program Files\Night Ink", &roots), None);
}
#[test]
fn chocolatey_records_name_only_uninstall_keys() {
    let t = "<registry><keys><key><KeyPath>HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{11111111-2222-3333-4444-555555555555}</KeyPath></key>\
        <key><KeyPath>HKEY_LOCAL_MACHINE\\SOFTWARE\\Night Ink</KeyPath></key><key><KeyPath> HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Night Ink </KeyPath></key><KeyPath>unclosed";
    assert_eq!(keys_in(t), ["{11111111-2222-3333-4444-555555555555}", "night ink"]);
}
