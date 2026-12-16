// SPDX-License-Identifier: GPL-3.0-only

//! Watching an installation. A photo before the setup and one after; with administrator rights, Windows' own
//! reporting says which program did what. What the setup brought is written down, with what each thing looked
//! like, so that removing the program later knows it for certain and can tell what changed since.
//! Only reads, apart from its own list in Shimatsu's folder.
pub mod always;
pub mod books;
pub mod journal;
pub mod keep;
pub mod photo;
pub mod rules;
pub mod trace;
#[cfg(test)]
#[path = "stage_tests.rs"]
pub(crate) mod stage;
#[cfg(test)]
#[path = "weeks_tests.rs"]
mod weeks;
#[cfg(test)]
#[path = "garbage_tests.rs"]
mod garbage;
#[cfg(test)]
#[path = "minimal_tests.rs"]
mod minimal;

pub use photo::{Photo, What};
pub use trace::Seen;
use shimatsu_core::{names::*, reg::{Key, Rights}};
use std::{collections::{BTreeMap, HashMap, HashSet}, path::{Path, PathBuf}};

const READ: Rights = Rights { admin: false };

/// How sure we are that the setup brought it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Sure {
    /// Windows said the setup made it, or it's inside something that did, or points to it.
    Certain,
    /// New while the setup ran, but other programs may have made it.
    Probably,
    /// It was there before the setup came. Never counted as the program's because of the watching.
    Changed,
    /// Another program made it meanwhile.
    Other,
}
impl Sure {
    fn letter(self) -> char { match self { Sure::Certain => 'C', Sure::Probably => 'P', Sure::Changed => 'X', Sure::Other => 'O' } }
    fn from(c: &str) -> Option<Sure> { Some(match c { "C" => Sure::Certain, "P" => Sure::Probably, "X" => Sure::Changed, "O" => Sure::Other, _ => return None }) }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub what: What,
    /// Files with their drive, registry entries by Windows' own name (`\REGISTRY\…`, a value after `|`), tasks as `\Folder\Name`.
    pub path: String,
    /// It's new, not only changed.
    pub new: bool,
    pub sure: Sure,
    pub why: String,
    /// What it looked like right after the setup.
    pub mark: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Record {
    /// The setup's file.
    pub setup: String,
    pub start: u64,
    pub end: u64,
    /// Windows reported who did what. Without it, more is only "Probably".
    pub traced: bool,
    pub lost: u32,
    /// The entries in Windows' list of programs that the setup made: that's how the program is known later.
    pub keys: Vec<String>,
    /// Other programs that were busy meanwhile, with how many of their changes were left out.
    pub busy: Vec<(String, usize)>,
    pub programs: Vec<String>,
    pub entries: Vec<Entry>,
    /// Where it was read from or written to.
    pub file: PathBuf,
    /// The program's name, if the list was written by itself. Otherwise the setup's file says it.
    pub name: String,
    pub auto: Auto,
    /// What an update brought, or a setup that went on: the file name of the list it belongs to.
    pub adds: String,
    /// Such additions are in it.
    pub joined: bool,
    /// The files it was put together from: its own, then its additions. Only for lists read with [`all`].
    pub parts: Vec<PathBuf>,
}
/// Did automatic watching write it?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Auto {
    #[default]
    No,
    Seen,
    /// The program came while nobody watched. Only its own folder and the registry could still say something.
    Later,
}

/// Programs that write for others: what they write while the setup runs is probably the setup's.
const BROKERS: [&str; 6] = ["services.exe", "svchost.exe", "msiexec.exe", "system", "dllhost.exe", "trustedinstaller.exe"];

/// What changed between the photos: new (`true`) or changed, as written, with its mark now.
pub type Changes = BTreeMap<(What, String), (String, bool, u64)>;
pub fn changes(before: &Photo, after: &Photo) -> Changes {
    let mut out = Changes::new();
    for (k, (s, mark)) in after {
        match before.get(k) {
            None => { out.insert(k.clone(), (s.clone(), true, *mark)); }
            Some((_, m)) if m != mark => { out.insert(k.clone(), (s.clone(), false, *mark)); }
            _ => {}
        }
    }
    out
}
/// The things to ask Windows' reporting about, in small letters. A task is a file in Windows' folder.
pub fn wanted(c: &Changes) -> HashSet<String> {
    let tasks = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase() + r"\system32\tasks";
    c.keys().map(|(w, p)| if *w == What::Task { format!("{tasks}{p}") } else { p.clone() }).collect()
}

/// What a text value says now. Empty if it isn't text.
fn text(value: &str) -> String {
    let Some((key, name)) = value.split_once('|') else { return String::new() };
    let Ok(k) = Key::open(None, &w(key), READ, false) else { return String::new() };
    let Some(v) = k.values().ok().and_then(|v| v.into_iter().find(|v| show(&v.name).eq_ignore_ascii_case(name))) else { return String::new() };
    if !matches!(v.kind, 1 | 2 | 7) { return String::new(); }
    shimatsu_core::here::expand(&String::from_utf16_lossy(&shimatsu_core::reg::u16s(&v.data)).replace('\0', " "))
}

/// Decides for each change whether the setup made it. Step 1's rules, proven against a busy program beside the setup.
pub fn judge(fresh: &Changes, seen: Option<&Seen>) -> (Vec<Entry>, Vec<(String, usize)>) {
    let known = seen.is_some_and(|s| !s.by.is_empty());
    let empty = HashMap::new();
    let by = seen.map_or(&empty, |s| &s.by);
    let msi = seen.is_some_and(|s| s.msi);
    let tasks_dir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase() + r"\system32\tasks";
    let look = |k: &(What, String)| if k.0 == What::Task { by.get(&format!("{tasks_dir}{}", k.1)) } else { by.get(&k.1) };
    let mut group: HashMap<(What, String), (Sure, String)> = HashMap::new();
    let mut homes: HashSet<String> = HashSet::new();
    let books = |p: &str| p.starts_with(r"\registry\machine\software\microsoft\") || (p.starts_with(r"\registry\user\") && p.contains(r"\software\microsoft\")) || p.starts_with(r"c:\windows\");
    for (k, (_, new, _)) in fresh {
        // There before the setup came: never counted as its own because of the watching, whoever changed it.
        if !*new { group.insert(k.clone(), (Sure::Changed, look(k).map_or(String::new(), |w| format!("changed by {}", w.1)))); continue; }
        let g = match look(k) {
            // Windows' installer also keeps its own books. Those aren't the program's unless they carry its code.
            Some((true, who)) if who == "msiexec.exe" && books(&k.1) => (Sure::Probably, "Windows' installer wrote it".into()),
            Some((true, who)) => { if k.0 == What::Dir { homes.insert(k.1.clone()); } (Sure::Certain, format!("made by {who}")) }
            Some((false, who)) if BROKERS.contains(&who.as_str()) => (Sure::Probably, format!("written by Windows ({who}) at that time")),
            Some((false, who)) => (Sure::Other, format!("made by {who}")),
            None if known => (Sure::Probably, "new, but not reported".into()),
            None => (Sure::Probably, "new since the setup started".into()),
        };
        group.insert(k.clone(), g);
    }
    // Without reporting: new folders right inside a program place are the best clue.
    if !known {
        let roots: Vec<String> = photo::places().iter().map(|p| p.0.to_string_lossy().to_lowercase().trim_end_matches('\\').to_string()).collect();
        for (k, (_, new, _)) in fresh { if k.0 == What::Dir && *new && Path::new(&k.1).parent().is_some_and(|p| roots.contains(&p.to_string_lossy().trim_end_matches('\\').to_string())) { homes.insert(k.1.clone()); } }
    }
    let is = |g: &HashMap<(What, String), (Sure, String)>, k: &(What, String), s: Sure| g.get(k).is_some_and(|x| x.0 == s);
    // Values reported without their key: the names written together tell which new key it was, if only one fits.
    let mut sets: HashMap<String, HashSet<String>> = HashMap::new();
    for (k, v) in fresh { if k.0 == What::Value && v.1 && is(&group, k, Sure::Probably) { if let Some((key, name)) = k.1.split_once('|') { sets.entry(key.into()).or_default().insert(name.into()); } } }
    for (who, set) in seen.map(|s| s.nameless.as_slice()).unwrap_or_default() {
        let fit: Vec<&String> = sets.iter().filter(|(_, s)| set.iter().all(|n| s.contains(n))).map(|(k, _)| k).collect();
        let [key] = fit[..] else { continue };
        if key.starts_with(r"\registry\machine\software\microsoft\") || key.starts_with(r"\registry\machine\software\classes\installer") { continue; }
        for k in fresh.keys().filter(|k| k.1 == *key || k.1.starts_with(&format!("{key}|"))) { if is(&group, k, Sure::Probably) { group.insert(k.clone(), (Sure::Certain, format!("made by {who}, named by its values"))); } }
    }
    // The codes Windows gave an installer package, as {…} and the way its own books write them.
    let codes: Vec<String> = fresh.iter().filter(|(k, v)| msi && k.0 == What::Key && v.1 && k.1.contains(r"\currentversion\uninstall\{")).filter_map(|(k, _)| k.1.rsplit('\\').next().map(str::to_string)).filter(|c| c.len() == 38).flat_map(|c| {
        let h: Vec<char> = c.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        let mut p = String::new();
        for (a, n) in [(0, 8), (8, 4), (12, 4)] { p.extend(h[a..a + n].iter().rev()); }
        for i in (16..32).step_by(2) { p.push(h[i + 1]); p.push(h[i]); }
        [c, p]
    }).collect();
    for (k, (_, new, _)) in fresh {
        if *new && is(&group, k, Sure::Probably) { if let Some(c) = codes.iter().find(|c| k.1.contains(c.as_str())) { group.insert(k.clone(), (Sure::Certain, format!("carries the package's code {c}"))); } }
    }
    // Proof by content: a service, task or setting that names one of the new folders.
    let points = |t: &str| { let t = t.to_lowercase(); homes.iter().find(|h| t.contains(&format!("{h}\\"))).cloned() };
    let task_text: HashMap<String, String> = if fresh.keys().any(|k| k.0 == What::Task) { crate::find::scan::tasks().into_iter().map(|(p, r)| (p.to_lowercase(), r)).collect() } else { HashMap::new() };
    let mut owners: HashSet<String> = HashSet::new();
    for (k, (s, new, _)) in fresh {
        if !*new || !is(&group, k, Sure::Probably) || !known { continue; }
        let t = match k.0 { What::Value => format!("{} {}", text(s), s), What::Task => task_text.get(&k.1).cloned().unwrap_or_default(), _ => continue };
        if let Some(h) = points(&t) {
            group.insert(k.clone(), (Sure::Certain, format!("points to {h}")));
            if k.0 == What::Value { owners.insert(k.1.split('|').next().unwrap_or("").to_string()); }
        }
    }
    // A new key whose own value points to the program is the program's, with all that is in it.
    for (k, (_, new, _)) in fresh {
        if !*new || !is(&group, k, Sure::Probably) || !matches!(k.0, What::Key | What::Value) { continue; }
        let key = k.1.split('|').next().unwrap_or("");
        if owners.iter().any(|o| fresh.get(&(What::Key, o.clone())).is_some_and(|f| f.1) && (key == o || key.starts_with(&format!("{o}\\")))) {
            group.insert(k.clone(), (Sure::Certain, "in a new entry that points to it".into()));
        }
    }
    // Inside a folder the setup made, and nobody else says it's theirs (a folder moved into place only reports itself).
    if known {
        for (k, (_, new, _)) in fresh {
            if !*new || !is(&group, k, Sure::Probably) || !matches!(k.0, What::File | What::Dir) { continue; }
            if let Some(h) = Path::new(&k.1).ancestors().skip(1).map(|a| a.to_string_lossy().into_owned()).find(|a| homes.contains(a)) { group.insert(k.clone(), (Sure::Certain, format!("inside {h}, which the setup made"))); }
        }
    }
    // A new folder that holds nothing but the program's things, deepest first.
    let dirs: Vec<_> = fresh.iter().filter(|(k, v)| k.0 == What::Dir && v.1 && is(&group, k, Sure::Probably)).map(|(k, _)| k.clone()).collect();
    for d in dirs.iter().rev() {
        let inside: Vec<Sure> = fresh.iter().filter(|(k, v)| v.1 && matches!(k.0, What::File | What::Dir) && k.1.starts_with(&format!("{}\\", d.1))).map(|(k, _)| group[k].0).collect();
        if !inside.is_empty() && inside.iter().all(|g| *g == Sure::Certain) { group.insert(d.clone(), (Sure::Certain, "holds only its things".into())); }
    }
    let mut busy: BTreeMap<String, usize> = BTreeMap::new();
    let entries = fresh.iter().map(|(k, (s, new, mark))| {
        let (sure, why) = group.get(k).cloned().unwrap_or((Sure::Probably, String::new()));
        // Windows keeps it for itself, whoever caused it. Never counted as the program's.
        let (sure, why) = if sure == Sure::Certain && windows_books(&k.1) { (Sure::Probably, format!("{why}, but Windows keeps it for itself")) } else { (sure, why) };
        if sure == Sure::Other { *busy.entry(why.trim_start_matches("made by ").to_string()).or_default() += 1; }
        Entry { what: k.0, path: s.clone(), new: *new, sure, why, mark: *mark }
    }).collect();
    let mut busy: Vec<(String, usize)> = busy.into_iter().collect();
    busy.sort_by(|a, b| b.1.cmp(&a.1));
    (entries, busy)
}

/// Windows' own books: what a setup causes there belongs to Windows, even when the setup's own program wrote it.
/// The places where Windows keeps a program's own entries for it are the exception.
pub fn windows_books(low: &str) -> bool {
    const PROGRAMS: [&str; 10] = [r"\microsoft\windows\sendto\", r"\currentversion\uninstall\", r"\currentversion\app paths\", r"\currentversion\run", r"\currentversion\shell extensions\approved", r"\windows\start menu\", r"\currentversion\explorer\startupapproved\", r"\currentversion\explorer\fileexts\", r"\currentversion\applicationassociationtoasts", r"\registeredapplications"];
    // Windows' installer needs its own books whole, or it can't repair or remove anything any more.
    if low.contains(r"\programdata\package cache\") || low.contains(r"\classes\installer\") || low.contains(r"\currentversion\installer\") { return true; }
    if PROGRAMS.iter().any(|p| low.contains(p)) { return false; }
    let reg = low.starts_with(r"\registry\");
    (reg && (low.contains(r"\software\microsoft\") || low.contains(r"\software\wow6432node\microsoft\") || low.contains(r"\local settings\software\microsoft\")))
        || (!reg && (low.contains(r"\appdata\local\microsoft\") || low.contains(r"\appdata\roaming\microsoft\") || low.contains(r"\appdata\locallow\microsoft\") || low.contains(r"\programdata\microsoft\") || low.starts_with(&(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase() + "\\"))))
}

/// Its entries in Windows' list of programs that the setup made or changed.
fn program_keys(entries: &[Entry], known: bool) -> Vec<String> {
    entries.iter().filter(|e| e.what == What::Key && e.sure != Sure::Other && (!known || e.sure != Sure::Probably)).filter(|e| {
        let l = e.path.to_lowercase();
        let Some(i) = l.find(r"\microsoft\windows\currentversion\uninstall\") else { return false };
        let rest = &l[i + r"\microsoft\windows\currentversion\uninstall\".len()..];
        !rest.is_empty() && !rest.contains('\\') && (l.starts_with(r"\registry\machine\software\") || l.starts_with(r"\registry\user\"))
    }).map(|e| e.path.clone()).collect()
}

// ---- watching, start to end ----

pub struct Watching { before: Photo, sid: String, pub setup: String, pub start: u64 }
pub fn now() -> u64 {
    #[cfg(test)] if let Some(t) = stage::now() { return t; }
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
impl Watching {
    /// Takes the photo before. Call it before the setup starts, after the reporting did.
    pub fn begin(sid: &str, setup: &str) -> Watching { Watching { before: photo::take(sid), sid: sid.into(), setup: setup.into(), start: now() } }
    /// Takes the photo after. What changed, to ask the reporting about.
    pub fn after(&self) -> Changes {
        let mut now = photo::take(&self.sid);
        // A new folder where the photo doesn't look deeper: all it holds is new too, and is remembered like the rest.
        let places = photo::places();
        let new: Vec<(PathBuf, usize)> = now.iter().filter(|(k, _)| k.0 == What::Dir && !self.before.contains_key(k) && !photo::looks_into(&places, &k.1)).map(|(_, v)| (PathBuf::from(&v.0), usize::MAX)).collect();
        if !new.is_empty() { now.extend(photo::files(new)); }
        changes(&self.before, &now)
    }
    /// The list, with what Windows reported if it did.
    pub fn record(&self, fresh: &Changes, seen: Option<&Seen>) -> Record {
        let (entries, busy) = judge(fresh, seen);
        let keys = program_keys(&entries, seen.is_some_and(|s| !s.by.is_empty()));
        Record { setup: self.setup.clone(), start: self.start, end: now(), traced: seen.is_some(), lost: seen.map_or(0, |s| s.lost), keys, busy, programs: seen.map(|s| s.programs.clone()).unwrap_or_default(), entries, ..Record::default() }
    }
}

// ---- kept on disk ----

/// Shimatsu's own folder for these lists.
pub fn folder() -> PathBuf { PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join(r"Shimatsu\Watched") }

/// Writes a file whole or not at all: beside the old one first, then in its place. A power cut leaves one of the two.
fn put(to: &Path, b: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(d) = to.parent() { std::fs::create_dir_all(d)?; }
    let mut new = to.as_os_str().to_owned();
    new.push(".new");
    let mut f = std::fs::File::create(&new)?;
    f.write_all(b)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(new, to)
}
fn esc(s: &str) -> String { s.replace('%', "%25").replace('\t', "%09").replace('\n', "%0A").replace('\r', "%0D") }
fn unesc(s: &str) -> String { s.replace("%09", "\t").replace("%0A", "\n").replace("%0D", "\r").replace("%25", "%") }
const HEAD: &str = "Shimatsu watched an installation\t1";

impl Record {
    pub fn text(&self) -> String {
        let mut o = vec![HEAD.to_string(), format!("setup\t{}", esc(&self.setup)), format!("start\t{}", self.start), format!("end\t{}", self.end), format!("traced\t{}", self.traced as u8), format!("lost\t{}", self.lost)];
        if self.auto != Auto::No { o.push(format!("auto\t{}", self.auto as u8)); }
        if !self.name.is_empty() { o.push(format!("name\t{}", esc(&self.name))); }
        if !self.adds.is_empty() { o.push(format!("adds\t{}", esc(&self.adds))); }
        for k in &self.keys { o.push(format!("program\t{}", esc(k))); }
        for (b, n) in &self.busy { o.push(format!("busy\t{}\t{n}", esc(b))); }
        for p in &self.programs { o.push(format!("ran\t{}", esc(p))); }
        for e in &self.entries { o.push(format!("{}\t{}\t{}\t{}\t{}\t{}", e.sure.letter(), if e.new { '+' } else { '~' }, e.what.letter(), e.mark, esc(&e.path), esc(&e.why))); }
        o.join("\n") + "\n"
    }
    /// `None` if it was cut off in the middle of a line: a name cut short can be another program's.
    pub fn parse(t: &str) -> Option<Record> {
        if !t.ends_with('\n') { return None; }
        let mut l = t.lines();
        if l.next()? != HEAD { return None; }
        let mut r = Record::default();
        for line in l {
            let f: Vec<&str> = line.split('\t').collect();
            match f.as_slice() {
                ["setup", s] => r.setup = unesc(s),
                ["start", n] => r.start = n.parse().ok()?,
                ["end", n] => r.end = n.parse().ok()?,
                ["traced", n] => r.traced = *n == "1",
                ["lost", n] => r.lost = n.parse().ok()?,
                ["auto", n] => r.auto = match *n { "1" => Auto::Seen, "2" => Auto::Later, "0" => Auto::No, _ => return None },
                ["name", n] => r.name = unesc(n),
                ["adds", f] => r.adds = unesc(f),
                ["program", k] => r.keys.push(unesc(k)),
                ["busy", b, n] => r.busy.push((unesc(b), n.parse().ok()?)),
                ["ran", p] => r.programs.push(unesc(p)),
                [g, s, w, m, p, why] => r.entries.push(Entry { sure: Sure::from(g)?, new: *s == "+", what: What::from_letter(w)?, mark: m.parse().ok()?, path: unesc(p), why: unesc(why) }),
                _ => {}
            }
        }
        Some(r)
    }
    /// Into Shimatsu's own folder, as a new file. Never over another. Written whole under another name first, so a power
    /// cut can't leave half a list.
    pub fn save(&mut self) -> std::io::Result<()> {
        use std::io::Write;
        let dir = folder();
        let _guard = shimatsu_core::files::walk(&shimatsu_core::names::w(&dir.to_string_lossy()), true)
            .map_err(|_| std::io::ErrorKind::PermissionDenied)?;
        let part = dir.join(format!("{}-{}.part", self.start, std::process::id()));
        let mut f = std::fs::File::create_new(&part)?;
        let written = f.write_all(self.text().as_bytes()).and_then(|_| f.sync_all());
        drop(f);
        let wide = |p: &Path| { use std::os::windows::ffi::OsStrExt; p.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>() };
        let placed = written.and_then(|_| {
            for n in 0.. {
                let p = dir.join(format!("{}-{n}.txt", self.start));
                // Unlike Rust's own renaming, this one refuses if there is a file by that name.
                if unsafe { windows_sys::Win32::Storage::FileSystem::MoveFileExW(wide(&part).as_ptr(), wide(&p).as_ptr(), windows_sys::Win32::Storage::FileSystem::MOVEFILE_WRITE_THROUGH) } != 0 { return Ok(p); }
                let e = std::io::Error::last_os_error();
                if e.kind() != std::io::ErrorKind::AlreadyExists || n >= 100 { return Err(e); }
            }
            unreachable!()
        });
        match placed { Ok(p) => { self.file = p; Ok(()) } Err(e) => { let _ = std::fs::remove_file(&part); Err(e) } }
    }
    /// Takes in what came later. Where both know a thing, what it looked like last counts, and the better proof.
    /// `at`: where each thing is in this list, kept from one joining to the next. Empty at the first.
    fn join(&mut self, more: Record, at: &mut HashMap<(What, String), usize>) {
        let key = |e: &Entry| (e.what, e.path.to_lowercase());
        if at.is_empty() { at.extend(self.entries.iter().enumerate().map(|(i, e)| (key(e), i))); }
        for e in more.entries {
            match at.get(&key(&e)).copied() {
                Some(i) => { let old = &mut self.entries[i]; old.mark = e.mark; if e.sure < old.sure && e.new { (old.sure, old.new, old.why) = (e.sure, true, e.why); } }
                None => { at.insert(key(&e), self.entries.len()); self.entries.push(e); }
            }
        }
        for k in more.keys { if !self.keys.iter().any(|o| o.eq_ignore_ascii_case(&k)) { self.keys.push(k); } }
        (self.end, self.lost, self.joined) = (self.end.max(more.end), self.lost.max(more.lost), true);
        self.parts.push(more.file);
        if self.name.is_empty() { self.name = more.name; }
    }
    /// The program's name, or as its setup's file says it, for a setup that made no entry.
    pub fn setup_name(&self) -> String { if !self.name.is_empty() { return self.name.clone(); } Path::new(&self.setup).file_stem().map_or("The setup".into(), |s| s.to_string_lossy().into_owned()) }
    pub fn certain(&self) -> usize { self.entries.iter().filter(|e| e.new && e.sure == Sure::Certain).count() }
}

fn our_list(name: &str) -> bool {
    let number = |s: &str| !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit());
    name.strip_suffix(".txt").and_then(|s| s.split_once('-')).is_some_and(|(a,b)| number(a) && number(b))
}

#[test]
fn unrelated_text_and_bad_capture_modes_are_not_lists() {
    assert!(our_list("1234-0.txt"));
    for name in ["diary.txt", "3-.txt", "1-2.txt.txt", "../3-1.txt"] { assert!(!our_list(name)); }
    assert!(Record::parse(&format!("{HEAD}\nauto\t99\n")).is_none());
}

/// Every list kept, newest first, each with what came later.
pub fn all() -> Vec<Record> {
    use std::os::windows::fs::MetadataExt;
    let dir = folder();
    let Ok(_guard) = shimatsu_core::files::walk(&shimatsu_core::names::w(&dir.to_string_lossy()), false) else { return vec![]; };
    together(std::fs::read_dir(&dir).into_iter().flatten().flatten()
        .filter(|e| e.file_name().to_str().is_some_and(our_list))
        // Nothing this big was written by Shimatsu.
        .filter(|e| e.metadata().is_ok_and(|m| m.is_file() && m.file_attributes() & 0x400 == 0 && m.len() < 64 << 20))
        .filter_map(|e| { let t = std::fs::read_to_string(e.path()).ok()?; let mut r = Record::parse(&t)?; r.file = e.path(); Some(r) })
        .collect())
}
/// One list, with what came later. `None` if it can't be read.
pub fn one(file: &Path) -> Option<Record> {
    if file.parent()? != folder() || !our_list(file.file_name()?.to_str()?) { return None; }
    all().into_iter().find(|a| a.parts.iter().any(|p| p == file))
}
pub(crate) fn together(mut v: Vec<Record>) -> Vec<Record> {
    let name = |r: &Record| r.file.file_name().map_or_else(String::new, |n| n.to_string_lossy().to_lowercase());
    v.sort_by(|a, b| a.end.cmp(&b.end).then_with(|| a.file.cmp(&b.file)));
    let written: HashMap<String, (u64, usize)> = v.iter().enumerate().map(|(i, r)| (name(r), (r.end, i))).collect();
    for r in &mut v { r.parts = vec![r.file.clone()]; }
    let (more, mut out): (Vec<Record>, Vec<Record>) = v.into_iter().partition(|r| !r.adds.is_empty());
    let mut place: HashMap<String, usize> = out.iter().enumerate().map(|(i, r)| (name(r), i)).collect();
    let mut at: HashMap<usize, HashMap<(What, String), usize>> = HashMap::new();
    for m in more {
        let (own, to) = (name(&m), m.adds.to_lowercase());
        // The first one whose list is gone stands for it.
        let i = match place.get(&to) { Some(&i) => { out[i].join(m, at.entry(i).or_default()); i } None => { out.push(m); place.insert(to, out.len() - 1); out.len() - 1 } };
        place.insert(own, i);
    }
    // By when they were written: with another setup open for hours, the beginning says nothing about which is newer.
    out.sort_by_key(|r| std::cmp::Reverse(written.get(&name(r)).copied()));
    out
}
/// The newest list for a program, by its entries in Windows' list.
pub fn of(keys: &[Name], all: &[Record]) -> Option<Record> {
    let mine: Vec<String> = keys.iter().map(|k| show(k).to_lowercase()).collect();
    all.iter().find(|r| r.keys.iter().any(|k| mine.contains(&k.to_lowercase()))).cloned()
}

#[cfg(test)]
#[path = "lists_tests.rs"]
mod lists_tests;
