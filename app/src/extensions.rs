// SPDX-License-Identifier: GPL-3.0-only
//! Read only public add-on metadata, on request. The browser manages its own extensions.
use crate::update::{json, J};
use shimatsu_core::{files, here::folder, names::{w, show}};
use std::{path::{Path, PathBuf}, os::windows::fs::MetadataExt};
use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, FOLDERID_RoamingAppData, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Browser { Edge, Chrome, Firefox }
#[derive(Clone)]
pub struct Extension { pub browser: Browser, pub profile: String, pub name: String, pub bytes: Option<u64>, id: String }
impl Browser {
    pub fn page(self) -> &'static str {
        match self { Self::Edge => "edge://extensions/", Self::Chrome => "chrome://extensions/", Self::Firefox => "about:addons" }
    }
    fn exe(self) -> &'static str {
        match self { Self::Edge => r"Microsoft\Edge\Application\msedge.exe", Self::Chrome => r"Google\Chrome\Application\chrome.exe", Self::Firefox => r"Mozilla Firefox\firefox.exe" }
    }
}
fn chromium(profile: &str, id: &str) -> bool {
    (profile == "Default" || profile.strip_prefix("Profile ").is_some_and(|n| !n.is_empty() && n.len() <= 8 && n.bytes().all(|c| c.is_ascii_digit())))
        && id.len() == 32 && id.bytes().all(|c| (b'a'..=b'p').contains(&c))
}
impl Extension {
    fn args(&self) -> Option<Vec<String>> {
        let page = self.browser.page();
        if self.browser == Browser::Firefox { return Some(vec![page.into()]); }
        chromium(&self.profile, &self.id).then(|| vec![format!("--profile-directory={}", self.profile), format!("{page}?id={}",self.id)])
    }
    pub fn open(&self) -> bool {
        if shimatsu_core::reg::is_admin() { return false; }
        let Some(args) = self.args() else { return false };
        for id in [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86] {
            let Some(root) = folder(&id) else { continue };
            let p = PathBuf::from(show(&root)).join(self.browser.exe());
            if files::only_admins(&w(&p.to_string_lossy())).unwrap_or(false) {
                return std::process::Command::new(p).args(args).spawn().is_ok();
            }
        }
        false
    }
}
fn plain(dir: &Path) -> bool { files::walk(&w(&dir.to_string_lossy()), false).is_ok() }
fn children(dir: &Path) -> Vec<PathBuf> {
    if !plain(dir) { return vec![]; }
    std::fs::read_dir(dir).into_iter().flatten().flatten().take(4096).filter_map(|e| {
        let m = e.metadata().ok()?;
        (m.is_dir() && m.file_attributes() & 0x400 == 0).then(|| e.path())
    }).collect()
}
fn length(p: &Path) -> Option<u64> {
    let m = std::fs::symlink_metadata(p).ok()?;
    (m.is_file() && m.file_attributes() & 0x400 == 0).then_some(m.len())
}
fn metadata(p: &Path) -> Option<J> {
    use std::io::Read;
    if length(p)? > 4_194_304 { return None; }
    let mut data = vec![];
    std::fs::File::open(p).ok()?.take(4_194_305).read_to_end(&mut data).ok()?;
    json(&data)
}
fn size(dir: &Path) -> Option<u64> {
    let mut todo = vec![dir.to_owned()];
    let mut total = 0u64;
    let mut left = 10000usize;
    while let Some(d) = todo.pop() {
        if !plain(&d) { return None; }
        for e in std::fs::read_dir(d).ok()? {
            left = left.checked_sub(1)?;
            let e = e.ok()?;
            let m = e.metadata().ok()?;
            if m.file_attributes() & 0x400 != 0 { return None; }
            if m.is_dir() { todo.push(e.path()); } else { total = total.checked_add(m.len())?; }
        }
    }
    Some(total)
}
fn inventory(browser: Browser, root: &Path, rows: &mut Vec<Extension>) {
    for profile in children(root) {
        let Some(label) = profile.file_name().and_then(|n| n.to_str()) else { continue };
        if browser == Browser::Firefox {
            let Some(j) = metadata(&profile.join("extensions.json")) else { continue };
            let Some(J::List(items)) = j.get("addons") else { continue };
            let dir = profile.join("extensions");
            if !plain(&dir) { continue; }
            for item in items {
                if item.str("type") != Some("extension") || item.str("location") != Some("app-profile") { continue; }
                let Some(id) = item.str("id").filter(|s| !s.is_empty() && s.len() <= 255 && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"{}@-._".contains(&c))) else { continue };
                let name = item.get("defaultLocale").and_then(|l| l.str("name")).unwrap_or(id);
                rows.push(Extension { browser, profile: shimatsu_list::clean(label), name: shimatsu_list::clean(name), bytes: length(&dir.join(format!("{id}.xpi"))), id: id.into() });
            }
        } else {
            if !chromium(label, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa") { continue; }
            for addon in children(&profile.join("Extensions")) {
                let Some(id) = addon.file_name().and_then(|n| n.to_str()).filter(|id| chromium(label, id)) else { continue };
                let mut versions = children(&addon);
                versions.sort();
                let Some(j) = versions.iter().rev().find_map(|v| metadata(&v.join("manifest.json"))) else { continue };
                let name = j.str("name").filter(|s| !s.starts_with("__MSG_")).unwrap_or(id);
                rows.push(Extension { browser, profile: label.into(), name: shimatsu_list::clean(name), bytes: size(&addon), id: id.into() });
            }
        }
    }
}
pub fn list() -> Vec<Extension> {
    let mut rows = vec![];
    for (b, dir, sub) in [(Browser::Edge, FOLDERID_LocalAppData, r"Microsoft\Edge\User Data"),
        (Browser::Chrome, FOLDERID_LocalAppData, r"Google\Chrome\User Data"),
        (Browser::Firefox, FOLDERID_RoamingAppData, r"Mozilla\Firefox\Profiles")] {
        if let Some(d) = folder(&dir) { inventory(b, &PathBuf::from(show(&d)).join(sub), &mut rows); }
    }
    rows.sort_by_cached_key(|e| (e.browser.page(), e.profile.clone(), e.name.to_lowercase()));
    rows
}
pub fn sample() -> Extension { Extension { browser: Browser::Edge, name: "Lantern Tabs".into(), profile: "Default".into(), bytes: Some(2400000), id: "abcdefghabcdefghabcdefghabcdefgh".into() } }

#[test]
fn only_fixed_extension_pages_leave_the_app() {
    let mut e = sample();
    assert!(e.args().unwrap()[1].starts_with("edge://extensions/?id="));
    e.id.push('&');
    assert!(e.args().is_none());
    e = sample();
    e.profile = "Profile 2 --other".into();
    assert!(e.args().is_none());
    e.browser = Browser::Firefox;
    assert_eq!(e.args().unwrap(), ["about:addons"]);
}
#[test]
fn fake_profiles_only() {
    use std::io::Write;
    let root = std::env::temp_dir().join(format!("made-up-browser-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let version = root.join("Default/Extensions").join(sample().id).join("1.0");
    std::fs::create_dir_all(&version).unwrap();
    std::fs::File::create_new(version.join("manifest.json")).unwrap().write_all(br#"{"name":"Sample tabs"}"#).unwrap();
    let mut rows = vec![];
    inventory(Browser::Chrome, &root, &mut rows);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "Sample tabs");
    assert!(rows[0].bytes.unwrap() > 0);
}
