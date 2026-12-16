// SPDX-License-Identifier: GPL-3.0-only

//! Old leftovers: what programs left behind that went long ago, before Shimatsu was here. Nobody was there to note what
//! they had, so there is less proof, and nothing is ever ticked. Three ways to find them:
//! things that still name a program file that isn't there any more; lists from installations Shimatsu watched, of
//! programs that are gone; and old folders without any program in them that no installed program is called like.
use super::{day, find_with, look::look, who::{self, Who}, Found, Gate, Group, Out, Proof, Scan, Spot};
use crate::{disk::{self, Where}, watch, Day, Program};
use shimatsu_core::{here::folder, names::*, reg::{Key, Rights}, World};
use std::{cell::RefCell, collections::{HashMap, HashSet}, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use windows_sys::Win32::UI::Shell::*;

#[derive(Clone)]
pub struct Old { pub who: Who, pub rec: Option<watch::Record>, pub found: Vec<Found> }

/// Folders that are Windows' own, or where Windows and drivers keep things for everybody.
const WINDOWS: &[&str] = &[
    "microsoft", "microsoft corporation", "packages", "package cache", "temp", "tmp", "crashdumps", "comms", "connecteddevicesplatform", "d3dscache", "diagnostics", "elevateddiagnostics", "publishers", "peerdistrepub", "placeholdertilelogofolder",
    "virtualstore", "programs", "application data", "history", "temporary internet files", "tiledatalayer", "microsoft help", "packagestaging", "regid.1991-06.com.microsoft", "softwaredistribution", "ssh", "usoprivate", "usoshared", "desktop",
    "documents", "start menu", "templates", "favorites", "common files", "internet explorer", "modifiablewindowsapps", "windowsapps", "reference assemblies", "msbuild", "dotnet", "uninstall information", "identities", "speech",
    "whesvc", "applicationframehost", "grouppolicy", "ncsi", "commsservice", "shimatsu", "gamebar", "gamedvr", "graphicscache", "squirreltemp", "nuget", "pip", "npm-cache",
];
fn windows_own(n: &str) -> bool { let n = n.to_lowercase(); WINDOWS.contains(&n.as_str()) || n.starts_with("windows") || n.starts_with("microsoft.") || n.starts_with('{') || n.starts_with('.') }

/// The program files a text names, in capitals: `"C:\P\PAINT.EXE" /X` gives `C:\P\PAINT.EXE`.
fn files_in(text: &str) -> Vec<String> {
    let b = text.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i + 3 < b.len() {
        if b[i].is_ascii_alphabetic() && b[i + 1] == b':' && b[i + 2] == b'\\' && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) {
            let rest = &text[i..];
            let rest = &rest[..rest.find(['"', '|', ';', '<', '>', '\r', '\n']).unwrap_or(rest.len())];
            let end = [".EXE", ".DLL", ".SYS", ".OCX"].iter().filter_map(|e| rest.find(e)).min();
            if let Some(e) = end { out.push(rest[..e + 4].replace("\\\\", "\\")); i += e + 4; continue; }
        }
        i += 1;
    }
    out
}

/// `empty`: folders already looked through, and whether they hold no program.
struct Places { programs: Vec<Name>, temp: Vec<Name>, empty: RefCell<HashMap<Name, bool>> }
impl Places {
    fn new() -> Places {
        let f = |id| folder(&id).map(|p| up(&p));
        let mut p: Vec<Name> = [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_ProgramFilesCommon, FOLDERID_ProgramFilesCommonX86, FOLDERID_UserProgramFiles, FOLDERID_ProgramData, FOLDERID_LocalAppData, FOLDERID_LocalAppDataLow, FOLDERID_RoamingAppData].into_iter().filter_map(f).collect();
        p.sort_by_key(|q| std::cmp::Reverse(q.len()));
        p.dedup();
        let temp = [f(FOLDERID_LocalAppData).map(|l| join(&l, &w("TEMP"))), std::env::var("TEMP").ok().map(|t| up(&w(&t)))].into_iter().flatten().collect();
        Places { programs: p, temp, empty: Default::default() }
    }
}

/// A program that isn't there any more, by the files something still names.
#[derive(Default, Debug)]
struct Ghost { name: String, names: Vec<String>, makers: Vec<String>, homes: Vec<Name>, exes: Vec<String> }

/// Which program a missing file was of. None if its folder still has programs in it, belongs to one that's installed,
/// or says nothing about a program.
fn ghost(path: &str, strong: bool, others: &[Who], p: &Places, t: &World) -> Option<Ghost> {
    let full = w(path);
    let parts = split(&full).ok()?;
    if within(&full, &t.windows) || p.temp.iter().any(|q| within(&full, q)) || t.personal.iter().any(|q| within(&full, q)) || others.iter().any(|o| o.holds(&full)) { return None; }
    if disk::file(path) != Where::Missing { return None; }
    let exe = show(parts.last()?).to_lowercase();
    let exes = if exe.ends_with(".exe") && !exe.starts_with("unins") { vec![exe] } else { vec![] };
    let good = |s: &str| !windows_own(s) && who::good(&who::product(s));
    let Some(place) = p.programs.iter().find(|q| full.len() > q.len() && within(&full, q)) else {
        // Elsewhere on a drive: only what must name a program counts, and the file's own folder.
        if !strong || within(&full, &t.users) && !within(&full, &t.me) { return None; }
        let mut dirs: Vec<String> = parts[1..parts.len() - 1].iter().map(|s| show(s)).collect();
        while dirs.last().is_some_and(|d| !good(d)) { dirs.pop(); }
        let name = dirs.last()?.clone();
        let home = w(&format!("{}\\{}", show(parts[0]), dirs.join("\\")));
        if t.users == home || t.me == home || others.iter().any(|o| o.homes.iter().any(|h| within(h, &home))) || !p.empty_of_programs(&home) { return None; }
        return Some(Ghost { names: vec![], name, makers: vec![], homes: vec![home], exes });
    };
    let rest: Vec<String> = show(&full[place.len() + 1..]).split('\\').map(String::from).collect();
    if rest.len() < 2 || windows_own(&rest[0]) { return None; }
    // The outermost folder that holds no installed program: "Google" holds Chrome, "Google\Old Thing" doesn't.
    let mut home = place.clone();
    for (i, c) in rest[..rest.len() - 1].iter().enumerate() {
        home = join(&home, &w(c));
        if others.iter().any(|o| o.homes.iter().any(|h| within(h, &home))) { continue; }
        // A maker other programs here have too: what went is the folder inside.
        if i == 0 && rest.len() > 2 && others.iter().any(|o| o.maker_named(c)) { continue; }
        if !good(c) || !p.empty_of_programs(&home) { return None; }
        let mut g = Ghost { name: c.clone(), names: vec![who::product(c)], makers: vec![], homes: vec![home], exes };
        if i > 0 { g.makers = vec![who::maker(&rest[i - 1])]; }
        // "Mado Soft\Lantern Paint\paint.exe": either may be what its other folders are called like.
        else if rest.len() == 3 && good(&rest[1]) { g.names.push(who::product(&rest[1])); g.makers.push(who::maker(c)); g.name = rest[1].clone(); }
        return Some(g);
    }
    None
}
impl Places {
    /// Nothing in this folder is a program, or it isn't there at all. Stops at the first program, and at folders
    /// too full to look through: those may hold anything.
    fn empty_of_programs(&self, home: &[u16]) -> bool {
        if let Some(&b) = self.empty.borrow().get(home) { return b; }
        let b = match disk::long(&show(home)) { Ok(p) => Self::none_in(String::from_utf16_lossy(&p[..p.len() - 1]).into()), Err(_) => false };
        self.empty.borrow_mut().insert(home.to_vec(), b);
        b
    }
    fn none_in(top: std::path::PathBuf) -> bool {
        // The outer folders first: that's where programs are.
        let mut todo = std::collections::VecDeque::from([top]);
        let mut n = 0;
        while let Some(d) = todo.pop_front() {
            let rd = match std::fs::read_dir(&d) { Ok(r) => r, Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue, Err(_) => return false };
            for e in rd.flatten() {
                n += 1;
                let Ok(ty) = e.file_type() else { return false };
                if n > 20_000 { return false; }
                if ty.is_dir() && !ty.is_symlink() { todo.push_back(e.path()); }
                else if ty.is_file() && super::look::cat(&e.file_name().to_string_lossy(), false) == super::look::Cat::Program { return false; }
            }
        }
        true
    }
}

/// As it's written on disk, if it's there; names in capitals are hard to read.
fn spelled(g: &Ghost) -> String {
    for h in &g.homes {
        if let Ok(c) = std::fs::canonicalize(show(h)) { if let Some(n) = c.file_name() { let n = n.to_string_lossy().into_owned(); if n.eq_ignore_ascii_case(&g.name) { return n; } } }
    }
    // Every word with a capital: "LANTERN PAINT" is "Lantern Paint".
    let mut start = true;
    g.name.chars().map(|c| { let r = if start { c.to_uppercase().to_string() } else { c.to_lowercase().to_string() }; start = !c.is_alphanumeric(); r }).collect()
}

/// A year: what nobody touched for that long, nobody misses.
pub const QUIET: i64 = 365;
/// `quiet_days`: an old folder nobody claims counts once nothing in it changed for this many days.
pub fn find(all: &[Program], s: &Scan, t: &World, recs: &[watch::Record], quiet_days: i64, stop: &AtomicBool) -> Vec<Old> {
    let t0 = std::time::Instant::now();
    let say = |s: &str| if std::env::var_os("SHIMATSU_TIMES").is_some() { eprintln!("{s}: {:?}", t0.elapsed()); };
    let others: Vec<Who> = all.iter().map(Who::light).collect();
    let places = Places::new();
    let mut out: Vec<Old> = vec![];
    let off = || stop.load(Relaxed);

    // 1. Things that name a program file that isn't there.
    use super::scan::What;
    let texts = s.refs.iter().filter(|r| r.what != What::InstallerFolder).map(|r| (r.text.trim_end_matches(".FRIENDLYAPPNAME").trim_end_matches(".APPLICATIONCOMPANY"), matches!(r.what, What::Run | What::AppPath | What::Open | What::Part | What::Firewall)))
        .chain(s.links.iter().map(|l| (l.1.as_str(), true))).chain(s.services.iter().map(|x| (x.1.as_str(), true))).chain(s.tasks.iter().map(|x| (x.1.as_str(), true)));
    let mut seen: HashSet<String> = HashSet::new();
    let mut ghosts: Vec<Ghost> = vec![];
    let mut by: HashMap<String, usize> = HashMap::new();
    for (text, strong) in texts {
        if off() { return out; }
        for f in files_in(text) {
            // Asked once for each, however often it's named. What only strong things may say is asked again.
            if !seen.insert(format!("{}{f}", strong as u8)) { continue; }
            let Some(g) = ghost(&f, strong, &others, &places, t) else { continue };
            let k = who::norm(&g.name);
            match by.get(&k) {
                Some(&i) => {
                    let o = &mut ghosts[i];
                    for h in g.homes { if !o.homes.contains(&h) { o.homes.push(h); } }
                    for e in g.exes { if !o.exes.contains(&e) { o.exes.push(e); } }
                    for n in g.names { if !o.names.contains(&n) { o.names.push(n); } }
                    for m in g.makers { if !o.makers.contains(&m) { o.makers.push(m); } }
                }
                None => { by.insert(k, ghosts.len()); ghosts.push(g); }
            }
        }
    }
    say("named files looked up");
    let mut taken: HashSet<super::Thing> = HashSet::new();
    // Each thing once, whichever program it's found for first.
    let mut add = |who: Who, rec: Option<watch::Record>, found: Vec<Found>, out: &mut Vec<Old>| {
        let found: Vec<Found> = found.into_iter().filter(|f| f.group != Group::Shared && taken.insert(f.thing.clone())).map(|mut f| { if f.group == Group::Certain { f.group = Group::Probably; } f.ticked = false; f }).collect();
        if !found.is_empty() { out.push(Old { who, rec, found }); }
    };
    let mut known: Vec<Who> = vec![];

    // 2. Programs Shimatsu watched come first: it knows more about those.
    for rec in recs {
        if off() { return out; }
        if rec.keys.is_empty() || rec.keys.iter().any(|k| Key::open(None, &w(k), Rights { admin: false }, false).is_ok()) { continue; }
        // Some of its programs are still there: moved, or installed again another way.
        if rec.entries.iter().any(|e| e.new && e.what == watch::What::File && e.path.to_lowercase().ends_with(".exe") && std::path::Path::new(&e.path).is_file()) { continue; }
        let name = rec.setup_name();
        let who = Who { id: w(&format!("old {}", who::norm(&name))), name, gone: true, ..Default::default() };
        let found = find_with(&who, &others, s, t, Some(rec));
        add(who, Some(rec.clone()), found, &mut out);
    }
    // Each name and text is read once, not once for each program.
    let called = |n: &str| (who::product(n), who::norm(n));
    let dirs: Vec<(String, String)> = s.dirs.iter().map(|d| called(&d.name)).collect();
    let keys: Vec<(String, String)> = s.keys.iter().map(|k| called(&k.1)).collect();
    let flat = |t: &str| t.replace('/', "\\").replace("\\\\", "\\");
    let refs: Vec<String> = s.refs.iter().map(|r| flat(&r.text)).collect();
    for g in &ghosts {
        if off() { return out; }
        // Still installed under this name, only somewhere else: what's named after it is the living one's.
        let alive = others.iter().any(|o| g.names.iter().any(|n| o.names.contains(n)) || o.named(&g.name));
        let mut names: Vec<String> = if alive { vec![] } else { g.names.iter().filter(|n| who::good(n) && !others.iter().any(|o| o.makers.contains(n))).cloned().collect() };
        names.sort(); names.dedup();
        let name = spelled(g);
        let who = Who { id: w(&format!("old {}", who::norm(&name))), name, names, makers: g.makers.iter().filter(|m| who::good(m)).cloned().collect(), homes: g.homes.clone(), exes: if alive { vec![] } else { g.exes.clone() }, gone: true, ..Default::default() };
        // Only what names its folder is looked at closer: there are thousands.
        let homes: Vec<String> = who.homes.iter().map(|h| show(h)).collect();
        let mine: Vec<super::scan::Ref> = s.refs.iter().zip(&refs).filter(|(_, t)| homes.iter().any(|h| t.contains(h.as_str()))).map(|(r, _)| r).filter(|r| who.depth(&r.text) > 0).cloned().collect();
        let is = |n: &(String, String)| who.names.contains(&n.0) || who.names.contains(&n.1);
        let small = Scan { links: s.links.iter().filter(|l| who.depth(&l.1) > 0).cloned().collect(),
            services: s.services.iter().filter(|x| who.depth(&x.1) > 0).cloned().collect(), tasks: s.tasks.iter().filter(|x| who.depth(&x.1) > 0).cloned().collect(),
            dirs: s.dirs.iter().zip(&dirs).filter(|(_, n)| is(n)).map(|(d, _)| d.clone()).collect(), keys: s.keys.iter().zip(&keys).filter(|(_, n)| is(n)).map(|(k, _)| k.clone()).collect(),
            open_with: if mine.iter().any(|r| r.what == What::Open) { s.open_with.clone() } else { vec![] }, refs: mine, approved: s.approved.clone(), start_roots: s.start_roots.clone(), dumps: s.dumps.clone(), packages: s.packages.clone(),
        };
        // Outside the places for programs a folder may hold anything. Only an empty one is offered there.
        let found: Vec<Found> = find_with(&who, &others, &small, t, None).into_iter().filter(|f| !matches!(&f.thing, super::Thing::Path(p) if f.files > 0 && who.homes.contains(&up(p)) && !places.programs.iter().any(|q| within(&up(p), q)))).collect();
        known.push(who.clone());
        add(who, None, found, &mut out);
    }

    say("each looked for");
    // 3. Old folders without a program in them, called like nothing that's installed.
    let today = crate::classic::day(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64 / 100) + 116_444_736_000_000_000);
    let nobody = Who { id: w("old folders"), name: "Folders no program is called like".into(), gone: true, ..Default::default() };
    let mut o = Out { who: &nobody, others: &others, t, v: vec![], seen: HashSet::new(), rec: None, idx: HashMap::new(), several: false, tools: crate::packages::areas() };
    let names: HashSet<&str> = others.iter().flat_map(|x| x.names.iter()).map(|n| n.as_str()).collect();
    let makers: HashSet<&str> = others.iter().flat_map(|x| x.makers.iter()).map(|n| n.as_str()).collect();
    let claimed = |n: &str| names.contains(who::product(n).as_str()) || names.contains(who::norm(n).as_str()) || makers.contains(who::maker(n).as_str());
    for d in s.dirs.iter().filter(|d| d.maker.is_empty() && matches!(d.spot, Spot::Programs | Spot::AppData)) {
        if off() { return out; }
        let u = up(&d.path);
        if windows_own(&d.name) || claimed(&d.name) || others.iter().any(|x| x.holds(&u) || x.homes.iter().any(|h| within(h, &u))) || known.iter().any(|k| k.named(&d.name) || k.holds(&u)) { continue; }
        // Asked first whether it may go at all: that's quicker than looking through it.
        if !matches!(o.gate(&super::Thing::Path(d.path.clone())), Gate::Go | Gate::Personal) { continue; }
        // A folder that can't be looked into may hold anything.
        if std::fs::read_dir(show(&d.path)).is_err() || !places.empty_of_programs(&u) { continue; }
        let Some(l) = look(&d.path, &nobody, false) else { continue };
        // What looks like yours, a game's saves for example, says nothing about being left over.
        if l.count[super::look::Cat::Program as usize] + l.count[super::look::Cat::Personal as usize] > 0 { continue; }
        let Some(last) = l.newest.max(l.made) else { continue };
        if today.is_none_or(|n| days(n) - days(last) < quiet_days) { continue; }
        let why = if l.files == 0 { format!("It's empty, no installed program is called like it, and it's from {}.", day(last)) } else { format!("No installed program is called like it, and nothing in it changed since {}.{}", day(last), if d.spot == Spot::AppData { " Games keep their progress in places like this, too." } else { "" }) };
        o.folder(d.path.clone(), d.spot, &d.place, Proof::Lone(why), &l, None);
    }
    let found = o.v;
    add(nobody.clone(), None, found, &mut out);
    out
}
/// Days since 1970 for a calendar day.
fn days((y, m, d): Day) -> i64 {
    let (y, m) = (y as i64 - (m <= 2) as i64, m as i64);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d as i64 - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_the_files_a_text_names() {
        assert_eq!(files_in(r#""C:\P\PAINT.EXE" /X"#), vec![r"C:\P\PAINT.EXE"]);
        assert_eq!(files_in(r"V2.31|ACTION=ALLOW|APP=C:\PROGRAM FILES\A B\C.EXE|NAME=C"), vec![r"C:\PROGRAM FILES\A B\C.EXE"]);
        assert_eq!(files_in(r"C:\A\B.DLL|C:\D\E.EXE,0"), vec![r"C:\A\B.DLL", r"C:\D\E.EXE"]);
        assert!(files_in(r"C:\ONLY\A\FOLDER").is_empty() && files_in("").is_empty() && files_in("ÄÖ:\\X.EXE").is_empty());
    }
    #[test]
    fn writes_capitals_as_a_name() {
        assert_eq!(spelled(&Ghost { name: "LANTERN PAINT".into(), ..Default::default() }), "Lantern Paint");
    }
    #[test]
    fn counts_days() { assert!(days((2026, 12, 12)) - days((2026, 6, 1)) > 180 && days((2027, 1, 1)) - days((2026, 12, 31)) == 1 && days((1970, 1, 1)) == 0); }
}
