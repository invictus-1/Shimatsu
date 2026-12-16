// SPDX-License-Identifier: GPL-3.0-only

//! Who a program is: its names, its maker, its folders and files. Taken while it is still installed,
//! so it can be asked again after its own uninstaller took the folder away.
use crate::{From, Program, Day};
use shimatsu_core::names::*;
use std::path::Path;

/// Words that name nothing in particular. A folder called like this is never anyone's by its name.
const GENERIC: &[&str] = &[
    "app", "apps", "application", "applications", "data", "appdata", "common", "commonfiles", "shared", "update", "updates", "updater", "temp", "tmp", "cache", "caches",
    "log", "logs", "config", "configs", "settings", "program", "programs", "programfiles", "programdata", "software", "setup", "install", "installer", "installers", "bin",
    "tool", "tools", "file", "files", "microsoft", "windows", "google", "intel", "nvidia", "amd", "realtek", "packages", "package", "local", "locallow", "roaming", "user", "users",
    "default", "service", "services", "helper", "plugin", "plugins", "system", "driver", "drivers", "game", "games", "mygames", "documents", "downloads", "backup", "backups",
    "crashdumps", "crashreports", "crashpad", "support", "help", "docs", "new", "test", "steamapps", "lib", "library", "resources", "assets", "runtime", "runtimes", "x64", "x86",
    "uninstall", "uninstaller", "launcher", "client", "server", "desktop", "studio", "manager", "player", "editor", "viewer", "browser", "free", "pro", "lite", "beta",
];
const ARCH: &[&str] = &["x64", "x86", "x32", "64-bit", "32-bit", "64bit", "32bit", "amd64", "arm64", "win64", "win32", "version", "build", "edition", "portable"];
const FIRM: &[&str] = &["inc", "incorporated", "ltd", "limited", "llc", "gmbh", "corp", "corporation", "co", "company", "sa", "ag", "bv", "srl", "sas", "plc", "pty", "kk", "oy", "ab", "as"];

/// Letters and digits only, in small letters: "Lantern Paint" is "lanternpaint".
pub fn norm(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect() }
fn version(t: &str) -> bool { let t = t.trim_start_matches(['v', 'V']); t.chars().any(|c| c.is_ascii_digit()) && t.chars().all(|c| c.is_ascii_digit() || ".,_-".contains(c)) }
fn words(s: &str) -> Vec<String> {
    let mut t = String::new();
    let mut deep = 0usize;
    for c in s.chars() {
        match c { '(' | '[' | '{' => deep += 1, ')' | ']' | '}' => deep = deep.saturating_sub(1), c if deep == 0 => t.push(c), _ => {} }
    }
    t.split(|c: char| c.is_whitespace() || c == ',' || c == '_').map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string()).filter(|w| !w.is_empty()).collect()
}
/// A product's name without its version and kind of processor.
pub fn product(s: &str) -> String { norm(&words(s).into_iter().filter(|w| !version(w) && !ARCH.contains(&w.to_lowercase().as_str())).collect::<Vec<_>>().join(" ")) }
/// A maker's name without "Inc." and the like.
pub fn maker(s: &str) -> String { norm(&words(s).into_iter().filter(|w| !FIRM.contains(&w.to_lowercase().as_str())).collect::<Vec<_>>().join(" ")) }
pub fn good(n: &str) -> bool { n.chars().count() >= 3 && !GENERIC.contains(&n) && !n.chars().all(|c| c.is_ascii_digit()) }

#[derive(Clone, Debug, Default)]
pub struct Who {
    /// The full names of its entries in Windows' list with a zero between them, or its family for a Store app. The core knows programs by this.
    pub id: Name,
    pub keys: Vec<Name>,
    pub name: String,
    pub names: Vec<String>,
    pub makers: Vec<String>,
    /// In capitals.
    pub homes: Vec<Name>,
    /// Its programs, by file name in small letters.
    pub exes: Vec<String>,
    pub day: Option<Day>,
    pub family: Option<String>,
    /// Other programs need it, or it's part of Windows: it never has leftovers.
    pub shared: bool,
    /// It went long ago: only what still names it is known.
    pub gone: bool,
    /// Its folder was only worked out from where its uninstaller or picture is, and nothing about that folder backs it up.
    pub guessed: bool,
    /// Its own uninstaller doesn't work, so all of it is still there.
    pub forced: bool,
}

#[test]
fn cached_paths_keep_the_same_owner() {
    let home = |s: &str| Who { homes: vec![w(s)], ..Who::default() };
    let me = home(r"Q:\ÉTOILE");
    for other in [r"Q:\ÉTOILE", r"Q:\ÉTOILE\A", r"Q:\É", r"Q:\STAR"] {
        let others = [home(other)];
        let ours = me.references(&others);
        for s in [r"Q:\ÉTOILE\A\T.EXE", r"Q:/ÉTOILE/B", r"Q:\ÉTOILE PRO", r"Q:\\ÉTOILE", r"Q:\ÉTOILE|Q:\STAR", ""] {
            assert_eq!(ours(s), me.depth(s) > others[0].depth(s), "{s} / {other}");
        }
    }
}

impl Who {
    /// Only what's needed to recognise another program.
    pub fn light(p: &Program) -> Who {
        let mut names = vec![product(&p.name)];
        let mut makers = vec![maker(&p.maker)];
        let m = makers[0].clone();
        if !m.is_empty() { if let Some(r) = names[0].strip_prefix(&m) { names.push(r.into()); } }
        for h in p.home.iter() {
            let Ok((up_dir, last)) = parent(h) else { continue };
            names.push(product(&show(last)));
            if let Ok((_, n)) = parent(up_dir) { makers.push(maker(&show(n))); }
        }
        let id = p.keys.first().and_then(|k| k.rsplit(|&c| c == b'\\' as u16).next()).map(|k| k.to_vec()).unwrap_or_else(|| match &p.from { From::Store(_, f) => w(f), _ => vec![] });
        let idt = show(&id);
        if crate::command::guid(&idt).is_none() && !idt.starts_with("Steam App ") && !matches!(p.from, From::Store(..)) { names.push(product(&idt)); }
        let full = if p.keys.is_empty() { id.clone() } else { p.keys.join(&[0u16][..]) };
        // "C:\\Program Files\\X" is X's own, and so is a folder called like the program. Any other folder may hold more than this one.
        let guessed = !p.told && p.home.as_ref().is_some_and(|h| parent(h).is_ok_and(|(d, n)| {
            let n = product(&show(n));
            let top = show(&up(d));
            let place = [r"\PROGRAM FILES", r"\PROGRAM FILES (X86)", r"\PROGRAMDATA", r"\APPDATA\LOCAL\PROGRAMS", r"\APPDATA\LOCAL", r"\APPDATA\ROAMING"].iter().any(|p| top.ends_with(p));
            !place && !(good(&n) && (product(&p.name).contains(&n) || n.contains(&product(&p.name)) && good(&product(&p.name))))
        }));
        names.retain(|n| good(n));
        makers.retain(|n| good(n));
        names.sort(); names.dedup(); makers.sort(); makers.dedup();
        Who { id: full, guessed, forced: p.broken != crate::Broken::None, keys: p.keys.clone(), name: p.name.clone(), names, makers, homes: p.home.iter().map(|h| up(h)).collect(), exes: vec![], day: if p.about { None } else { p.day }, family: match &p.from { From::Store(_, f) => Some(f.clone()), _ => None }, gone: false, shared: matches!(p.role, crate::Role::Shared | crate::Role::Windows) }
    }
    /// Everything, taken while it is installed.
    pub fn of(p: &Program) -> Who {
        let mut who = Who::light(p);
        for h in p.home.iter() {
            let Ok(top) = crate::disk::long(&show(h)) else { continue };
            let top = String::from_utf16_lossy(&top[..top.len() - 1]);
            let mut todo = vec![(std::path::PathBuf::from(top), 0)];
            while let Some((d, depth)) = todo.pop() {
                let Ok(rd) = std::fs::read_dir(&d) else { continue };
                for e in rd.flatten().take(5000) {
                    let Ok(ft) = e.file_type() else { continue };
                    let name = e.file_name().to_string_lossy().to_lowercase();
                    if ft.is_dir() && !ft.is_symlink() && depth < 3 { todo.push((e.path(), depth + 1)); }
                    else if ft.is_file() && name.ends_with(".exe") && !name.starts_with("unins") { who.exes.push(name); }
                }
                if who.exes.len() > 300 { break; }
            }
        }
        who.exes.sort(); who.exes.dedup();
        who
    }
    /// Is a folder or key with this name called like the program?
    pub fn named(&self, n: &str) -> bool { let (a, b) = (product(n), norm(n)); self.names.iter().any(|x| *x == a || *x == b) }
    /// Called like its maker?
    pub fn maker_named(&self, n: &str) -> bool { let m = maker(n); !m.is_empty() && self.makers.contains(&m) }
    /// How long the longest of its folders is that this text, in capitals, mentions. 0: none.
    /// "C:\\LANTERN PAINT" isn't mentioned by "C:\\LANTERN PAINT PRO".
    pub fn depth(&self, text: &str) -> usize {
        let t = text.replace('/', "\\").replace("\\\\", "\\");
        self.homes.iter().map(|h| show(h)).filter(|h| Self::mentions(&t, h)).map(|h| h.len()).max().unwrap_or(0)
    }
    fn mentions(t: &str, h: &str) -> bool { t.match_indices(h).any(|(i, _)| t[i + h.len()..].chars().next().is_none_or(|c| "\\\"';|,<>)]}\r\n\t\0=".contains(c))) }

    /// Compare many references from one scan. Convert each home once and each reference once.
    pub(super) fn references(&self, others: &[Who]) -> impl Fn(&str) -> bool {
        let mine: Vec<_> = self.homes.iter().map(|h| show(h)).collect();
        let theirs: Vec<_> = others.iter().flat_map(|o| &o.homes).map(|h| show(h)).collect();
        move |text| {
            let fixed;
            let t = if text.contains('/') || text.contains(r"\\") {
                fixed = text.replace('/', "\\").replace("\\\\", "\\");
                &fixed
            } else { text };
            let depth = mine.iter().filter(|h| Self::mentions(t, h)).map(|h| h.len()).max().unwrap_or(0);
            depth != 0 && !theirs.iter().any(|h| h.len() >= depth && Self::mentions(t, h))
        }
    }
    /// Is this path, in capitals, in one of its folders?
    pub fn holds(&self, path: &[u16]) -> bool { self.homes.iter().any(|h| within(path, h)) }
    pub fn file_name(p: &str) -> String { Path::new(p).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default() }
}
