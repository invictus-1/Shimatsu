// SPDX-License-Identifier: GPL-3.0-only
//! Read-only discovery in the default package roots. Never run a manifest.
use crate::{Broken, From, Program, Role};
use shimatsu_core::{files, here::folder, names::*};
use std::path::{Path, PathBuf};
use windows_sys::Win32::UI::Shell::{FOLDERID_Profile, FOLDERID_ProgramData};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Manager { Scoop, Chocolatey }
impl Manager {
    pub fn label(self) -> &'static str { match self { Self::Scoop => "Scoop", Self::Chocolatey => "Chocolatey" } }
    fn package(self, root: &Path, id: &str) -> Option<Program> {
        use std::os::windows::fs::MetadataExt;
        if !valid(id) { return None; }
        let dir = root.join(id);
        if !plain(&dir) { return None; }
        let manifest = match self {
            Self::Scoop => version(&dir)?.join("manifest.json"),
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
            hidden: None, role: Role::Fixed, guarded: false,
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
pub fn installed() -> Vec<Program> {
    let mut programs = vec![];
    for (m, id, sub) in [(Manager::Scoop, FOLDERID_Profile, r"scoop\apps"), (Manager::Chocolatey, FOLDERID_ProgramData, r"chocolatey\lib")] {
        let Some(home) = folder(&id) else { continue };
        let root = PathBuf::from(show(&home)).join(sub);
        if !plain(&root) { continue; }
        let Ok(rd) = std::fs::read_dir(&root) else { continue };
        for e in rd.flatten() {
            if let Some(p) = e.file_name().to_str().and_then(|id| m.package(&root, id)) { programs.push(p); }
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
fn managed_programs_are_read_only() {
    use std::io::Write;
    let root = std::env::temp_dir().join(format!("sample-managers-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let pkg = root.join("night-ink");
    std::fs::create_dir_all(pkg.join("current")).unwrap();
    std::fs::File::create_new(pkg.join("night-ink.nuspec")).unwrap().write_all(b"<id>Night-Ink</id>").unwrap();
    std::fs::File::create_new(pkg.join("current/manifest.json")).unwrap().write_all(br#"{"version":"2"}"#).unwrap();
    for m in [Manager::Scoop, Manager::Chocolatey] {
        let p = m.package(&root, "night-ink").unwrap();
        assert!(p.role == Role::Fixed && p.remove.is_empty() && p.keys.is_empty());
        assert_eq!(p.maker, m.label());
    }
}
