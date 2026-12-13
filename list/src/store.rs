// SPDX-License-Identifier: GPL-3.0-only

//! Apps from the Store, and parts of Windows that are made the same way. Windows itself is asked, for this account only.
use crate::{classic::day, clean, Broken, From, Hidden, Program, Role};
use shimatsu_core::names::*;
use windows::{core::HSTRING, Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED}, ApplicationModel::{Package, PackageSignatureKind}, Management::Deployment::PackageManager};

pub fn list() -> Vec<Program> {
    let _com = Com::new();
    let Ok(found) = PackageManager::new().and_then(|m| m.FindPackagesByUserSecurityId(&HSTRING::new())) else { return vec![] };
    let found: Vec<Package> = found.into_iter().collect();
    // Asking for names takes a moment each.
    let n = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 8);
    std::thread::scope(|s| {
        let found = &found;
        let work: Vec<_> = (0..n).map(|i| s.spawn(move || { let _com = Com::new(); found.iter().skip(i).step_by(n).filter_map(one).collect::<Vec<_>>() })).collect();
        work.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
    })
}
/// Windows' newer parts need every thread to say how it talks to them.
pub(crate) struct Com(bool);
impl Com { pub(crate) fn new() -> Com { Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok()) } }
impl Drop for Com { fn drop(&mut self) { if self.0 { unsafe { CoUninitialize(); } } } }

fn one(p: &Package) -> Option<Program> {
    let id = p.Id().ok()?;
    let text = |r: windows::core::Result<HSTRING>| r.map(|s| s.to_string()).unwrap_or_default();
    let (full, family, short) = (text(id.FullName()), text(id.FamilyName()), text(id.Name()));
    if full.is_empty() || family.is_empty() { return None; }
    // Parts are shared by several apps, or belong to one of them.
    let part = p.IsFramework().unwrap_or(false) || p.IsResourcePackage().unwrap_or(false) || p.IsOptional().unwrap_or(false);
    // A helper identity for a normal program, which has its own entry. Edge has one.
    let outside = text(p.EffectiveExternalPath());
    let helper = !outside.is_empty() || p.IsStub().unwrap_or(false);
    let apps = if part { None } else { p.GetAppListEntries().ok() };
    let good = |s: String| Some(clean(&s)).filter(|s| !s.is_empty() && !s.starts_with("ms-resource:"));
    let first = || apps.as_ref().and_then(|a| a.GetAt(0).ok()).and_then(|a| a.DisplayInfo().ok()).map(|d| text(d.DisplayName()));
    let name = good(text(p.DisplayName())).or_else(|| first().and_then(good)).unwrap_or(clean(&short));
    let v = id.Version().unwrap_or_default();
    let home = text(p.InstalledPath());
    let windows = p.SignatureKind().is_ok_and(|k| k == PackageSignatureKind::System);
    Some(Program {
        keys: vec![],
        name,
        maker: good(text(p.PublisherDisplayName())).unwrap_or_default(),
        version: format!("{}.{}.{}.{}", v.Major, v.Minor, v.Build, v.Revision),
        day: p.InstalledDate().ok().and_then(|d| day(d.UniversalTime as u64)),
        about: false,
        used: None,
        home: Some(w(home.trim_end_matches('\\'))).filter(|h| split(h).is_ok_and(|p| p.len() > 1)),
        told: true,
        guarded: false,
        outside: Some(w(outside.trim_end_matches('\\'))).filter(|h| split(h).is_ok_and(|p| p.len() > 1)),
        unplugged: false,
        claims: None,
        icon: String::new(),
        only_me: true,
        remove: String::new(),
        quiet: String::new(),
        broken: Broken::None,
        // Settings leaves these out. An app without a place in Start is still listed there.
        hidden: (part || helper || windows).then_some(Hidden::Part),
        role: if windows { Role::Windows } else if part { Role::Shared } else { Role::Own },
        from: From::Store(full, family),
    })
}
