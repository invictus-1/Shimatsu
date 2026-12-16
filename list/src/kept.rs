// SPDX-License-Identifier: GPL-3.0-only

//! The last list of programs with their sizes, kept in Shimatsu's own folder only to show it at once the next time the
//! window opens. **Only for showing.** Nothing is ever removed because of what this file says: removing always waits
//! for a fresh look at the PC. A damaged or missing file means the window opens as it always did, and the file goes
//! when Shimatsu is removed.
use crate::{Broken, From, Hidden, Program, Role};
use shimatsu_core::names::{show, w};
use std::path::{Path, PathBuf};

const HEAD: &str = "Shimatsu's last list of programs\t1";
const END: &str = "end";
/// Nothing this big was written by Shimatsu.
const MOST: u64 = 32 << 20;

/// Its own folder, so it can go on its own: `%LOCALAPPDATA%\Shimatsu\List`.
pub fn folder() -> PathBuf { PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join(r"Shimatsu\List") }
pub const FILE: &str = "programs.txt";
/// All that may lie in its folder.
pub const FILES: [&str; 2] = [FILE, "programs.txt.new"];

fn esc(s: &str) -> String { s.replace('%', "%25").replace('\t', "%09").replace('\n', "%0A").replace('\r', "%0D").replace('\u{1}', "%01") }
fn unesc(s: &str) -> String { s.replace("%01", "\u{1}").replace("%09", "\t").replace("%0A", "\n").replace("%0D", "\r").replace("%25", "%") }
fn opt(s: &str) -> Option<String> { (!s.is_empty()).then(|| unesc(s)) }
fn yes(b: bool) -> &'static str { if b { "1" } else { "0" } }

/// One line for a program and its size (0: not counted).
fn line(p: &Program, size: u64) -> String {
    let (kind, a, b) = match &p.from { From::Managed(..) => unreachable!("managed entries are live only"), From::Setup => ("S", "", ""), From::Msi(c) => ("M", c.as_str(), ""), From::Steam(i) => ("T", i.as_str(), ""), From::Store(n, f) => ("A", n.as_str(), f.as_str()) };
    let keys: Vec<String> = p.keys.iter().map(|k| show(k)).collect();
    let day = p.day.map_or(String::new(), |(y, m, d)| format!("{y}-{m}-{d}"));
    let (broken, why) = match &p.broken { Broken::None => ("", ""), Broken::NoUninstaller => ("u", ""), Broken::Missing(f) => ("m", f.as_str()), Broken::Unknown => ("k", ""), Broken::NoPackage => ("p", "") };
    let hidden = match p.hidden { None => "", Some(Hidden::Asked) => "a", Some(Hidden::Update) => "u", Some(Hidden::Part) => "p", Some(Hidden::NoWay) => "n" };
    let role = match p.role { Role::Own => "o", Role::Shared => "s", Role::Windows => "w", Role::Fixed => "f" };
    let name = |n: &Option<Vec<u16>>| n.as_ref().map_or(String::new(), |n| esc(&show(n)));
    [kind.to_string(), esc(a), esc(b), esc(&keys.join("\u{1}")), esc(&p.name), esc(&p.maker), esc(&p.version), day, yes(p.about).into(), p.used.map_or(String::new(), |u| u.to_string()),
     name(&p.home), yes(p.told).into(), name(&p.outside), yes(p.unplugged).into(), p.claims.map_or(String::new(), |c| c.to_string()), esc(&p.icon), yes(p.only_me).into(),
     esc(&p.remove), esc(&p.quiet), broken.into(), esc(why), hidden.into(), role.into(), yes(p.guarded).into(), size.to_string()].join("\t")
}
fn read(l: &str) -> Option<(Program, u64)> {
    let f: Vec<&str> = l.split('\t').collect();
    let [kind, a, b, keys, name, maker, version, day, about, used, home, told, outside, unplugged, claims, icon, only_me, remove, quiet, broken, why, hidden, role, guarded, size] = f[..] else { return None };
    let flag = |s: &str| match s { "1" => Some(true), "0" => Some(false), _ => None };
    let num = |s: &str| if s.is_empty() { Some(None) } else { s.parse::<u64>().ok().map(Some) };
    let from = match kind { "S" => From::Setup, "M" => From::Msi(unesc(a)), "T" => From::Steam(unesc(a)), "A" => From::Store(unesc(a), unesc(b)), _ => return None };
    let day = if day.is_empty() { None } else { let v: Vec<u16> = day.split('-').map(|n| n.parse().ok()).collect::<Option<_>>()?; let [y, m, d] = v[..] else { return None }; Some((y, m, d)) };
    let keys = unesc(keys);
    Some((Program {
        from, keys: if keys.is_empty() { vec![] } else { keys.split('\u{1}').map(w).collect() }, name: unesc(name), maker: unesc(maker), version: unesc(version), day, about: flag(about)?, used: num(used)?,
        home: opt(home).map(|h| w(&h)), told: flag(told)?, outside: opt(outside).map(|h| w(&h)), unplugged: flag(unplugged)?, claims: num(claims)?, icon: unesc(icon), only_me: flag(only_me)?,
        remove: unesc(remove), quiet: unesc(quiet),
        broken: match broken { "" => Broken::None, "u" => Broken::NoUninstaller, "m" => Broken::Missing(unesc(why)), "k" => Broken::Unknown, "p" => Broken::NoPackage, _ => return None },
        hidden: match hidden { "" => None, "a" => Some(Hidden::Asked), "u" => Some(Hidden::Update), "p" => Some(Hidden::Part), "n" => Some(Hidden::NoWay), _ => return None },
        role: match role { "o" => Role::Own, "s" => Role::Shared, "w" => Role::Windows, "f" => Role::Fixed, _ => return None },
        guarded: flag(guarded)?,
    }, size.parse().ok()?))
}

/// The whole file. It ends with a line of its own, so a list cut short is never mistaken for a whole one.
pub fn text(programs: &[Program], sizes: &[u64]) -> String {
    let mut o = String::from(HEAD) + "\n";
    for (i, p) in programs.iter().enumerate() { if matches!(p.from, From::Managed(..)) { continue; } o += &line(p, sizes.get(i).copied().unwrap_or(0)); o.push('\n'); }
    o + END + "\n"
}
/// `None` unless it's whole and every line can be read: then the window opens as it always did.
pub fn parse(t: &str) -> Option<(Vec<Program>, Vec<u64>)> {
    let body = t.strip_prefix(HEAD)?.strip_prefix('\n')?.strip_suffix(&format!("{END}\n"))?;
    let mut v = (vec![], vec![]);
    for l in body.lines() { let (p, s) = read(l)?; v.0.push(p); v.1.push(s); }
    Some(v)
}
pub fn load_from(dir: &Path) -> Option<(Vec<Program>, Vec<u64>)> {
    let f = dir.join(FILE);
    if std::fs::metadata(&f).ok()?.len() > MOST { return None; }
    parse(&std::fs::read_to_string(f).ok()?)
}
pub fn load() -> Option<(Vec<Program>, Vec<u64>)> { load_from(&folder()) }
/// Written whole beside the old one first, then in its place: a power cut leaves one of the two.
pub fn save_to(dir: &Path, programs: &[Program], sizes: &[u64]) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let (to, new) = (dir.join(FILE), dir.join(FILES[1]));
    let mut f = std::fs::File::create(&new)?;
    f.write_all(text(programs, sizes).as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(new, to)
}
pub fn save(programs: &[Program], sizes: &[u64]) -> std::io::Result<()> { save_to(&folder(), programs, sizes) }

/// The same program in two lists: by its entries and where it comes from.
pub fn same(a: &Program, b: &Program) -> bool { a.keys == b.keys && a.from == b.from }

#[cfg(test)]
#[path = "kept_tests.rs"]
mod tests;
