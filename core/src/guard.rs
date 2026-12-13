// SPDX-License-Identifier: GPL-3.0-only

//! What protects this PC: antivirus and backup programs. Malware would love to borrow an uninstaller's rights to get
//! rid of those, so nothing of theirs ever goes through Shimatsu while they're installed, whoever asks. Only their own
//! uninstaller removes them, in the open, after Windows itself has asked.
//! Which programs these are is only believed from places an administrator has to write: Windows Security's own list,
//! services Windows itself shields, and entries for everyone. So malware can't hide behind this either.
use crate::{here::{expand, home_of}, names::*, reg::{self, Key, Rights, Value}, World};

const SECURITY: [&str; 37] = ["bitdefender", "norton", "nortonlifelock", "symantec", "mcafee", "kaspersky", "eset", "avast", "avg technologies", "avg antivirus", "avira", "sophos", "trend micro", "malwarebytes", "webroot", "f-secure", "withsecure", "g data", "panda security", "comodo", "bullguard", "emsisoft", "zonealarm", "check point", "total av", "totalav", "k7 computing", "crowdstrike", "sentinelone", "cylance", "dr.web", "ahnlab", "360 total security", "hitmanpro", "gen digital", "elastic endpoint", "cybereason"];
const BACKUP: [&str; 18] = ["backblaze", "acronis", "macrium", "veeam", "carbonite", "crashplan", "easeus todo backup", "aomei backupper", "paragon backup", "duplicati", "urbackup", "arq backup", "idrive", "novabackup", "cobian", "hasleo backup", "restic", "kopiaui"];
const KINDS: [&str; 5] = ["antivirus", "anti-virus", "internet security", "total security", "endpoint security"];

/// Does a name or maker say it's one of them? Only a hint: anyone can write any name.
pub fn named(name: &str, maker: &str) -> bool {
    let (n, m) = (name.to_lowercase(), maker.to_lowercase());
    let starts = |t: &str, a: &str| t.strip_prefix(a).is_some_and(|r| !r.starts_with(char::is_alphanumeric));
    SECURITY.iter().chain(&BACKUP).any(|a| starts(&n, a) || starts(&m, a)) || KINDS.iter().any(|k| n.contains(k))
}

const READ: Rights = Rights { admin: false };
fn text(values: &[Value], name: &str) -> String {
    values.iter().find(|v| show(&v.name).eq_ignore_ascii_case(name) && matches!(v.kind, 1 | 2)).map_or(String::new(), |v| expand(show(&reg::u16s(&v.data)).trim_end_matches('\0')))
}
fn number(values: &[Value], name: &str) -> u32 { values.iter().find(|v| show(&v.name).eq_ignore_ascii_case(name) && v.kind == 4 && v.data.len() == 4).map_or(0, |v| u32::from_le_bytes(v.data[..4].try_into().unwrap())) }
fn each(path: &str, mut f: impl FnMut(&[u16], Vec<Value>)) {
    let Ok(k) = Key::open(None, &w(path), READ, false) else { return };
    for c in k.children().unwrap_or_default() { if let Ok(v) = Key::open(Some(&k), &c, READ, false).and_then(|k| k.values()) { f(&c, v); } }
}

/// The outermost folder that is only theirs: `C:\Program Files\Bitdefender` for anything inside it.
fn root(t: &World, home: &[u16]) -> Option<Name> {
    if within(home, &t.windows) { return None; }
    let Some(top) = t.places.iter().filter(|q| within(home, q)).map(|q| q.len()).max() else { return split(home).is_ok_and(|p| p.len() > 1).then(|| home.to_vec()) };
    let rest = home.get(top + 1..)?;
    let first = rest.split(|&c| c == b'\\' as u16).next().filter(|f| !f.is_empty())?;
    // Microsoft has many programs, and only some of them protect anything.
    let len = if first == w("MICROSOFT") { rest.len() } else { first.len() };
    Some(home[..top + 1 + len].to_vec())
}

/// Finds them and puts them on the list of what's never touched. Called when the rest of the list is made.
pub fn add(t: &mut World) {
    let mut homes: Vec<Name> = vec![];
    let mut exe = |line: &str| if let Some(h) = home_of(line.trim_start_matches(r"\??\"), true) { if std::path::Path::new(&show(&h)).is_dir() { homes.push(h); } };
    // Windows Security's own list. What's on it and gone from the disk was removed already.
    for kind in ["Av", "Fw", "As"] {
        each(&format!(r"\REGISTRY\MACHINE\SOFTWARE\Microsoft\Security Center\Provider\{kind}"), |_, v| for n in ["PRODUCTEXE", "REPORTINGEXE"] {
            let line = text(&v, n);
            if home_of(&line, true).is_some() && std::path::Path::new(line.trim_matches('"')).is_file() { exe(&line); }
        });
    }
    // Services Windows shields from being stopped, which it only does for antivirus programs, and drivers that check files for them or copy them for a backup.
    if let Some(set) = crate::sched::service_key(&[]).ok().map(|k| show(&k).trim_end_matches('\\').to_string()) {
        each(&set, |name, v| {
            let group = text(&v, "Group").to_uppercase();
            if number(&v, "LaunchProtected") == 0 && !["FSFILTER ANTI-VIRUS", "EARLY-LAUNCH", "FSFILTER CONTINUOUS BACKUP"].contains(&group.as_str()) { return; }
            t.guard_services.push(up(name));
            exe(&text(&v, "ImagePath"));
        });
    }
    for list in [r"\REGISTRY\MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", r"\REGISTRY\MACHINE\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"] {
        each(list, |id, v| {
            let of: Vec<Name> = ["InstallLocation", "DisplayIcon", "UninstallString"].iter().filter_map(|n| home_of(&text(&v, n), *n != "InstallLocation")).collect();
            if named(&text(&v, "DisplayName"), &text(&v, "Publisher")) { homes.extend(of); t.guard_keys.push(up(&join(&w(list), id))); }
        });
    }
    let mut roots: Vec<Name> = homes.iter().filter_map(|h| root(t, h)).collect();
    roots.sort(); roots.dedup();
    // The same name in the other places programs use, and as their own key.
    let mut names: Vec<Name> = roots.iter().filter_map(|r| parent(r).ok().filter(|(d, _)| t.places.iter().any(|q| q == d)).map(|(_, n)| n.to_vec())).filter(|n| !["MICROSOFT", "WINDOWS DEFENDER", "COMMON FILES", "BACKUP", "SECURITY", "PROGRAMS", "TEMP", "PACKAGE CACHE"].iter().any(|s| *n == w(s))).collect();
    names.sort(); names.dedup();
    for q in t.places.iter().filter(|q| ["PROGRAM FILES", "PROGRAM FILES (X86)", "COMMON FILES", "PROGRAMDATA", "LOCAL", "LOCALLOW", "ROAMING"].iter().any(|s| parent(q).is_ok_and(|p| p.1 == w(s)))) { for n in &names { roots.push(join(q, n)); } }
    roots.sort(); roots.dedup();
    t.guard = roots;
    t.guard_names = names;
}

impl World {
    /// Is this in a protecting program's folder, or is one of those in it?
    pub fn guards(&self, path: &[u16]) -> bool { let p = up(path); self.guard.iter().any(|g| within(&p, g) || within(g, &p)) }
    /// Does a text name something in a protecting program's folder?
    pub fn guards_text(&self, text: &str) -> bool {
        if self.guard.is_empty() { return false; }
        let t = expand(text).to_uppercase().replace('/', "\\");
        self.guard.iter().any(|g| { let g = show(g); t.match_indices(&g).any(|(i, _)| !t[i + g.len()..].starts_with(|c: char| c.is_alphanumeric() || c == ' ' && t[i + g.len()..].trim_start().starts_with(char::is_alphanumeric) && !t[i + g.len()..].trim_start().starts_with(['/', '-', '%']))) })
    }
    /// Is this a shortcut or a small script that names something in there? One in the Startup folder is what starts it.
    /// Looked for as plain text, in both ways Windows writes names, so nothing has to be made sense of. One that can't be read counts too.
    pub fn guards_file(&self, path: &[u16]) -> bool {
        let name = show(&up(path));
        if self.guard.is_empty() || ![".LNK", ".URL", ".CMD", ".BAT", ".VBS", ".JS", ".PS1"].iter().any(|e| name.ends_with(e)) { return false; }
        let b = match std::fs::File::open(crate::vault::disk(path)) { Ok(f) => { use std::io::Read; let mut b = vec![]; let _ = f.take(1 << 20).read_to_end(&mut b); b } Err(e) => return e.kind() != std::io::ErrorKind::NotFound };
        let wide = |from: usize| String::from_utf16_lossy(&b[from.min(b.len())..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
        [String::from_utf8_lossy(&b).into_owned(), wide(0), wide(1)].iter().any(|t| self.guards_text(t))
    }
    /// Is this whole program one of them, by its entries and where it lives?
    pub fn protects(&self, keys: &[Name], home: &[u16]) -> bool { keys.iter().any(|k| self.guard_keys.contains(&up(k))) || !home.is_empty() && self.guards(home) && split(home).is_ok_and(|p| p.len() > 1) && !self.places.contains(&up(home)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_that_protect() {
        for (n, m) in [("Bitdefender Total Security", "Bitdefender"), ("ESET Security", "ESET, spol. s r.o."), ("Anything", "Malwarebytes"), ("Some Antivirus", ""), ("Backblaze", "Backblaze, Inc."), ("AVG AntiVirus FREE", "")] { assert!(named(n, m), "{n}"); }
        for (n, m) in [("Esetera Notes", "Esetera"), ("Nortonia", ""), ("Lantern Paint", "Mado Soft"), ("Comodore 64 Player", ""), ("Security Camera Viewer", "Kite")] { assert!(!named(n, m), "{n}"); }
    }
    #[test]
    fn a_shortcut_to_it_is_its_own() {
        let mut t = World::usual("C:", "Mika", "S-1-5-21-1");
        t.guard = vec![up(&w(r"C:\Program Files\Kite AV"))];
        let p = std::env::temp_dir().join(format!("shimatsu guard {}.lnk", std::process::id()));
        let name = w(&p.to_string_lossy());
        let wide = |s: &str| s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>();
        for (b, yes) in [(wide(r"xx C:\Program Files\Kite AV\tray.exe"), true), ([vec![7], wide(r"C:\Program Files\Kite AV\tray.exe")].concat(), true), (br"C:\Program Files\Kite AV\tray.exe".to_vec(), true), (wide(r"C:\Program Files\Kite\k.exe"), false), (vec![], false)] {
            std::fs::write(&p, &b).unwrap();
            assert_eq!(t.guards_file(&name), yes, "{b:?}");
        }
        std::fs::remove_file(&p).unwrap();
    }
    #[test]
    fn only_their_own_folder_is_theirs() {
        let t = World::usual("C:", "Mika", "S-1-5-21-1");
        let r = |p: &str| root(&t, &w(p)).map(|n| show(&n));
        assert_eq!(r(r"C:\PROGRAM FILES\BITDEFENDER\BITDEFENDER SECURITY").as_deref(), Some(r"C:\PROGRAM FILES\BITDEFENDER"));
        assert_eq!(r(r"C:\PROGRAM FILES\COMMON FILES\AV\X").as_deref(), Some(r"C:\PROGRAM FILES\COMMON FILES\AV"));
        assert_eq!(r(r"C:\PROGRAM FILES\MICROSOFT\SHIELD").as_deref(), Some(r"C:\PROGRAM FILES\MICROSOFT\SHIELD"));
        assert_eq!(r(r"D:\AV\BIN").as_deref(), Some(r"D:\AV\BIN"));
        for p in [r"C:\PROGRAM FILES", r"C:\WINDOWS\SYSTEM32", "C:"] { assert_eq!(r(p), None, "{p}"); }
    }
    #[test]
    fn texts_that_name_them() {
        let mut t = World::usual("C:", "Mika", "S-1-5-21-1");
        t.guard = vec![w(r"C:\PROGRAM FILES\KITE AV")];
        for s in [r#""C:\Program Files\Kite AV\tray.exe" /start"#, r"C:\Program Files\Kite AV", r"c:\program files\kite av\x.dll,0", r"App=C:/Program Files/Kite AV/a.exe|"] { assert!(t.guards_text(s), "{s}"); }
        for s in [r"C:\Program Files\Kite AV2\tray.exe", r"C:\Program Files\Kite", r"C:\Program Files\Kite AV Notes\n.exe", ""] { assert!(!t.guards_text(s), "{s}"); }
        assert!(t.guards(&w(r"C:\Program Files\Kite AV\x")) && t.guards(&w(r"C:\Program Files")) && !t.guards(&w(r"C:\Program Files\Kite")));
    }
}
