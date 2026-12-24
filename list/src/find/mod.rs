// SPDX-License-Identifier: GPL-3.0-only

//! What a program leaves behind, sorted by kind, with how sure we are and one plain sentence for each.
//! Only reads. Whether something may really go is asked of the core's rules here too, and again right before it goes.
pub mod look;
pub mod old;
pub mod scan;
pub mod who;

pub use scan::{Scan, Spot};
pub use who::Who;
use look::{look, Cat, Look};
use scan::What;
use shimatsu_core::{names::*, reg::{Key, Rights}, No, World};
use std::collections::{HashMap, HashSet};
use crate::watch::{self, Record, Sure};

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Thing {
    Path(Name),
    /// Windows' own name for it: `\REGISTRY\…`.
    Key(Name),
    Value(Name, Name),
    Service(String),
    Task(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind { Program, Settings, Cache, Logs, Background, Notes, Yours, Unsure }
impl Kind {
    pub fn words(self) -> &'static str {
        match self {
            Kind::Program => "The program itself",
            Kind::Settings => "Settings",
            Kind::Cache => "Caches and temp files",
            Kind::Logs => "Logs and crash reports",
            Kind::Background => "Runs in the background",
            Kind::Notes => "Windows' own notes about it",
            Kind::Yours => "Your own things",
            Kind::Unsure => "Not sure",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// There's proof. Ticked, unless it's among your own files.
    Certain,
    /// Hints, no proof. Not ticked; the reason is shown.
    Probably,
    /// Documents, saves, projects. Not ticked, shown apart.
    Yours,
    /// Another program still uses it. Can't be ticked.
    Shared,
}

#[derive(Clone, Debug)]
pub struct Found {
    pub thing: Thing,
    pub kind: Kind,
    pub group: Group,
    pub ticked: bool,
    pub bytes: u64,
    pub files: u64,
    pub says: String,
}

/// How we know it's the program's.
#[derive(Clone, Debug)]
enum Proof {
    Home,
    /// It names the program's folder.
    Points,
    /// Something only this program has, said in a sentence.
    Own(String),
    /// Named after one of the program's own files, which no other program has.
    Exe(String),
    /// Named after it, with these hints.
    Hints { maker: bool, day: bool },
    /// Only the name.
    Name,
    /// Nothing installed is called like this folder. Why, in a sentence.
    Lone(String),
}

const READ: Rights = Rights { admin: false };
#[cfg(not(test))]
fn shown(p: &std::path::Path) -> String { p.to_string_lossy().into_owned() }
#[cfg(test)]
fn shown(p: &std::path::Path) -> String { watch::stage::shown(&p.to_string_lossy()) }
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
pub fn day(d: crate::Day) -> String { format!("{} {} {}", d.2, MONTHS[(d.1 as usize).clamp(1, 12) - 1], d.0) }
pub fn bytes(n: u64) -> String {
    let f = n as f64;
    if n == 1 { "1 byte".into() } else if n < 1024 { format!("{n} bytes") } else if f < 1024.0 * 1024.0 { format!("{:.0} KB", f / 1024.0) } else if f < 1024f64.powi(3) { format!("{:.1} MB", f / 1024f64.powi(2)) } else { format!("{:.1} GB", f / 1024f64.powi(3)) }
}
fn many(n: u64, one: &str, more: &str) -> String { if n == 1 { format!("1 {one}") } else { format!("{n} {more}") } }
/// The file a text names inside one of these folders: `"C:\P\PAINT.EXE" /X` gives `paint.exe`.
fn file_in(text: &str, homes: &[Name]) -> String {
    for h in homes.iter().map(|h| show(h)) {
        if let Some(i) = text.find(&h) {
            let rest = &text[i + h.len()..];
            let end = rest.find(['"', '|', ',', ';']).unwrap_or(rest.len());
            let mut f = rest[..end].trim().rsplit('\\').next().unwrap_or("").to_lowercase();
            if let Some(i) = f.find(".exe") { f.truncate(i + 4); }
            if !f.is_empty() { return f; }
        }
    }
    "its files".into()
}

struct Out<'a> {
    who: &'a Who,
    others: &'a [Who],
    t: &'a World,
    v: Vec<Found>,
    seen: HashSet<Thing>,
    /// What Shimatsu saw its setup do, if it watched: by path in small letters.
    rec: Option<&'a Record>,
    idx: HashMap<String, usize>,
    /// Its setup also brought another program that's still installed, so the list says little about which one a thing is of.
    several: bool,
    /// Scoop's and Chocolatey's roots: what is in them is the tool's, or kept by Scoop for the person.
    tools: Vec<(String, crate::packages::Manager)>,
}

#[cfg(test)]
thread_local! { // For the test that compares: choose the way it was before 2026-12-23.
    static OLD_CHOICE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

fn careful() -> bool {
    #[cfg(test)]
    if OLD_CHOICE.get() { return false; }
    true
}

/// The day of a moment counted in seconds since 1970.
fn day_of(secs: u64) -> String { crate::classic::day(secs.saturating_add(11_644_473_600).saturating_mul(10_000_000)).map_or_else(String::new, day) }

/// The key a service lives in, by its name.
fn service_entry(path: &str) -> Option<String> {
    let l = path.to_lowercase();
    let rest = l.strip_prefix(r"\registry\machine\system\controlset")?;
    let (_, name) = rest.split_once(r"\services\")?;
    (!name.is_empty() && !name.contains('\\')).then(|| name.to_string())
}

enum Gate { Go, Personal, Lives(String), Never }

impl<'a> Out<'a> {
    /// What the setup did to it, if Shimatsu watched.
    fn watched(&self, thing: &Thing) -> Option<&watch::Entry> {
        let rec = self.rec?;
        let key = match thing {
            Thing::Path(p) | Thing::Key(p) => show(p).to_lowercase(),
            Thing::Value(k, n) => format!("{}|{}", show(k), show(n)).to_lowercase(),
            Thing::Task(t) => format!("task:{}", t.to_lowercase()),
            Thing::Service(n) => format!("service:{}", n.to_lowercase()),
        };
        self.idx.get(&key).map(|&i| &rec.entries[i])
    }
    /// One sentence about what the watching saw, and whether it changed since. `None` if it saw nothing to say.
    fn since(&self, thing: &Thing) -> Option<(Sure, String, u64)> {
        let rec = self.rec?;
        let e = self.watched(thing)?;
        if !e.new || !matches!(e.sure, Sure::Certain | Sure::Probably) { return None; }
        // A clock that was wrong gives no day.
        let day = Some(day_of(rec.start)).filter(|d| !d.is_empty()).unwrap_or("a day the clock didn't know".into());
        if self.several { return Some((Sure::Probably, if rec.auto == watch::Auto::No { format!("It came with its setup on {day}, which also brought another program that's still installed.") } else { format!("It came around {day}, and so did another program that's still installed.") }, 0)); }
        if e.sure == Sure::Probably { return Some((Sure::Probably, match rec.auto { watch::Auto::No => format!("It came while its setup ran on {day}, but other programs were busy then too."), _ => format!("It came around the time of its setup on {day}{}, but nothing proves that it's the program's.", if rec.joined { " or of a later update" } else { "" }) }, 0)); }
        // Automatic watching knows when it came and what it belongs to, not who made it.
        let made = match rec.auto {
            watch::Auto::No if rec.joined => format!("Shimatsu saw it come with its setup on {day} or with a later update"),
            watch::Auto::No => format!("Shimatsu watched its setup make it on {day}"),
            watch::Auto::Seen if rec.joined => format!("Shimatsu noticed it come with its setup on {day} or with a later update"),
            watch::Auto::Seen => format!("Shimatsu noticed it come with its setup or an update on {day}"),
            watch::Auto::Later => format!("Shimatsu wasn't watching, but found afterwards that it came around {day}{}", if rec.joined { " or later" } else { "" }),
        };
        if let Thing::Key(k) = thing {
            // A maker's key is made by its first program, and the next one writes its own things into it.
            let Some(came) = self.came(k, 0) else { return Some((Sure::Certain, format!("{made}. Shimatsu could not check every entry, so it isn't ticked."), 2)); };
            if came > 0 && !k.rsplit(|&c| c == b'\\' as u16).next().is_some_and(|n| self.who.named(&show(n))) { return Some((Sure::Certain, format!("{made}. Since then {} came into it, which could be another program's, so it isn't ticked.", many(came, "entry", "entries")), 2)); }
        }
        let Thing::Path(p) = thing else { return Some((Sure::Certain, format!("{made}."), 0)) };
        // In its own folder, or one called like it, what's new is most likely its own too.
        // A program that came into a folder only called like it can be anybody's. In its own, `programs_left` asks about those.
        let home = self.who.holds(&up(p));
        let own = home || parent(p).is_ok_and(|(_, n)| self.who.named(&show(n)));
        let path = std::path::PathBuf::from(show(p));
        if e.what == watch::What::File {
            return Some(match watch::photo::mark_of(&path) { Some(m) if m == e.mark => (Sure::Certain, format!("{made}, and it hasn't changed since."), 0), _ => {
                let cat = look::cat(&shown(&path), false);
                let yours = matches!(cat, Cat::Personal | Cat::Other) || !own && !matches!(cat, Cat::Program | Cat::Cache | Cat::Logs);
                (Sure::Certain, format!("{made}. It has changed since{}", if yours { ", perhaps by you, so it isn't ticked." } else { "." }), if yours { 2 } else { 1 })
            } });
        }
        // A folder: each file in it, against what it looked like then.
        // What can't be looked at, or is too much to look at, may have changed. Then that's said, and nothing is ticked.
        let (mut changed, mut came, mut unclear, mut blind) = (0u64, 0u64, false, false);
        let top = path.clone();
        let mut todo = vec![path];
        let mut n = 0;
        while let Some(d) = todo.pop() {
            if blind { break; }
            let Ok(rd) = std::fs::read_dir(watch::photo::long(&d)) else { blind = true; break };
            for f in rd {
                n += 1;
                let Ok((f, m)) = f.and_then(|f| f.metadata().map(|m| (f, m))) else { blind = true; break };
                if n > 200_000 { blind = true; break; }
                if std::os::windows::fs::MetadataExt::file_attributes(&m) & 0x400 != 0 { blind = true; break; }
                let fp = d.join(f.file_name());
                if m.is_dir() { todo.push(fp); continue; }
                // "Not sure" in the list is no better than not in it.
                let was = self.idx.get(&fp.to_string_lossy().trim_start_matches(r"\\?\").to_lowercase()).map(|&i| &rec.entries[i]).filter(|w| w.new && w.sure == Sure::Certain);
                match was {
                    Some(w) if w.mark == watch::photo::file_mark(&m) => {}
                    _ => {
                        if was.is_some() { changed += 1 } else { came += 1 }
                        // Settings, caches and logs a program writes as it runs are its own; anything else could be yours.
                        let rel = fp.strip_prefix(&top).map_or_else(|_| fp.to_string_lossy().into_owned(), |r| r.to_string_lossy().into_owned());
                        unclear |= matches!(look::cat(&rel, false), Cat::Personal | Cat::Other) || was.is_none() && (!own || !home && rel.to_lowercase().ends_with(".exe"));
                    }
                }
            }
        }
        if blind { return Some((Sure::Certain, format!("{made}. Shimatsu couldn't compare everything in it, so it isn't ticked."), 2)); }
        let since = match (changed, came) {
            (0, 0) => return Some((Sure::Certain, format!("{made}, and nothing in it changed since."), 0)),
            (c, 0) => format!("Since then {} in it changed.", many(c, "file", "files")),
            (0, n) => format!("Since then {} came into it.", many(n, "file", "files")),
            (c, n) => format!("Since then {} in it changed and {n} came.", many(c, "file", "files")),
        };
        // Something new that isn't clearly the program's own: it could be yours, so it isn't ticked.
        Some((Sure::Certain, format!("{made}. {since}{}", if unclear { if came == 0 { " What changed could be yours, so it isn't ticked." } else { " Some of that could be yours, so it isn't ticked." } } else { "" }), if unclear { 2 } else { 1 }))
    }
    /// How many entries in a key the list doesn't have.
    fn came(&self, k: &[u16], depth: usize) -> Option<u64> {
        let key = Key::open(None, k, READ, false).ok()?;
        let (at, mut n) = (show(k).to_lowercase(), 0);
        let known = |k: &str| self.idx.get(k).is_some_and(|&i| self.rec.is_some_and(|r| r.entries[i].sure == Sure::Certain));
        for v in key.values().ok()? { n += !known(&format!("{at}|{}", show(&v.name).to_lowercase())) as u64; }
        for c in key.children().ok()? {
            let c = join(k, &c);
            if !known(&show(&c).to_lowercase()) { n += 1; } else if depth < 8 { n += self.came(&c, depth + 1)?; } else { return None; }
        }
        Some(n)
    }
    fn gate(&self, thing: &Thing) -> Gate {
        let id = Some(self.who.id.as_slice());
        let r = match thing {
            Thing::Path(p) => self.t.path(p, false, id, false),
            Thing::Key(k) => self.t.key(k, false, id),
            Thing::Value(k, n) => self.t.value(k, n, id),
            Thing::Service(_) | Thing::Task(_) => Ok(()),
        };
        match r {
            Ok(()) => Gate::Go,
            Err(No::Personal) => Gate::Personal,
            Err(No::Lives(x)) => Gate::Lives(self.others.iter().find(|o| o.keys.iter().any(|k| show(k).rsplit('\\').next().is_some_and(|n| n.eq_ignore_ascii_case(&x))) || show(&o.id).eq_ignore_ascii_case(&x)).map_or(x, |o| o.name.clone())),
            Err(_) => Gate::Never,
        }
    }

    /// One thing. `what` says what it is, the proof how we know it's the program's.
    fn add(&mut self, thing: Thing, kind: Kind, proof: Proof, what: String, size: (u64, u64), rival: Option<&Who>) {
        // A package tool's own folders are never a leftover. What Scoop keeps for a program between versions may be yours.
        let kind = match &thing {
            Thing::Path(p) => match crate::packages::area(&show(p), &self.tools) {
                Some(crate::packages::Area::Tool) => return,
                Some(crate::packages::Area::Persist) => Kind::Yours,
                None => kind,
            },
            _ => kind,
        };
        // The same thing spelled in other capitals is still the same thing.
        // 32-bit programs' parts have two names; they're one thing.
        let one = |k: &[u16]| w(&show(&up(k)).replacen(r"\SOFTWARE\WOW6432NODE\CLASSES\", r"\SOFTWARE\CLASSES\WOW6432NODE\", 1));
        let same = match &thing { Thing::Path(p) => Thing::Path(up(p)), Thing::Key(k) => Thing::Key(one(k)), Thing::Value(k, n) => Thing::Value(one(k), up(n)), Thing::Service(n) => Thing::Service(n.to_uppercase()), Thing::Task(t) => Thing::Task(t.to_uppercase()) };
        if !self.seen.insert(same) { return; }
        let gate = self.gate(&thing);
        if matches!(gate, Gate::Never) { return; }
        let name = &self.who.name;
        // If Shimatsu watched its setup make it, that is proof. What changed since is said.
        let note = self.since(&thing);
        let (proof, extra) = match (&note, proof) {
            (Some((Sure::Certain, s, _)), Proof::Own(o)) if o.is_empty() => (Proof::Own(s.clone()), String::new()),
            (Some((Sure::Certain, s, _)), p @ (Proof::Home | Proof::Points | Proof::Own(_) | Proof::Exe(_))) => (p, format!(" {s}")),
            // Automatic watching didn't see who made it. Something that starts another program stays that.
            (Some((Sure::Certain, _, _)), p @ Proof::Hints { .. }) if self.rec.is_some_and(|r| r.auto != watch::Auto::No) && !matches!(thing, Thing::Path(_) | Thing::Key(_)) => (p, String::new()),
            (Some((Sure::Certain, s, _)), _) => (Proof::Own(s.clone()), String::new()),
            (Some((_, s, _)), p @ (Proof::Hints { .. } | Proof::Name)) => (p, format!(" {s}")),
            (_, p) => (p, String::new()),
        };
        let changed = note.as_ref().is_some_and(|n| n.2 > 0);
        let unclear = note.as_ref().is_some_and(|n| n.2 == 2);
        let (mut group, kind) = match proof {
            // Worked out, not told: others may live there too.
            Proof::Home if self.who.guessed && note.is_none() => (Group::Probably, Kind::Unsure),
            Proof::Home | Proof::Points | Proof::Own(_) | Proof::Exe(_) => (Group::Certain, kind),
            Proof::Hints { .. } => (Group::Probably, kind),
            Proof::Lone(_) => (Group::Probably, if kind == Kind::Yours { kind } else { Kind::Unsure }),
            // Only the name: we say we aren't sure what it is. But what looks like yours stays yours.
            Proof::Name if kind != Kind::Yours => (Group::Probably, Kind::Unsure),
            Proof::Name => (Group::Probably, kind),
        };
        let mut why = match &proof {
            Proof::Home if self.who.gone => "Programs were started from this folder, and none is in it any more.".to_string(),
            Proof::Points if self.who.gone => "It names a program that isn't there any more.".into(),
            Proof::Lone(s) => s.clone(),
            Proof::Home if self.who.guessed && note.is_none() => "The program didn't say where it lives. Shimatsu worked this folder out, so look at it first; it isn't ticked.".into(),
            Proof::Home => "It's the folder the program was installed in.".to_string(),
            Proof::Points => "It names the program's folder, so it's certainly its own.".into(),
            Proof::Own(s) => s.clone(),
            Proof::Exe(e) => format!("It's about {e}, one of the program's own files."),
            Proof::Hints { .. } if matches!(thing, Thing::Service(_) | Thing::Task(_) | Thing::Value(..)) => "It starts something else and only mentions the program's folder, so it isn't ticked.".into(),
            Proof::Hints { maker, day } => format!("It's named after {name}{}{}, but nothing in it points at the program, so it isn't ticked.",
                if *maker { " and its maker" } else { "" }, if *day { ", and was made the day it was installed" } else { "" }),
            Proof::Name => format!("Only its name matches {name}, so we can't be sure it's the program's."),
        } + &extra;
        if kind == Kind::Yours { group = Group::Yours; }
        let mut ticked = group == Group::Certain && !unclear;
        match gate {
            Gate::Lives(x) => { group = Group::Shared; ticked = false; why = format!("{x} still uses it, so it can't be ticked."); }
            Gate::Personal => {
                ticked = false;
                if group != Group::Yours { why += if note.as_ref().is_some_and(|n| n.0 == Sure::Certain) && self.rec.is_some_and(|r| r.auto == watch::Auto::No) && !changed { " It's among your own files, so it isn't ticked by itself, though it came with the program." } else if changed { " It's among your own files, and what changed could be yours, so it isn't ticked." } else { " It's among your own files, so it isn't ticked by itself." }; }
            }
            _ => {}
        }
        // Seen made by its setup: another program's name being the same proves nothing against that.
        // Automatic watching didn't see who made it: often its name was the proof, and that fits both.
        let saw = note.as_ref().is_some_and(|n| n.0 == Sure::Certain) && self.rec.is_some_and(|r| r.auto == watch::Auto::No);
        if let Some(r) = rival.filter(|_| !saw) { group = Group::Shared; ticked = false; why = format!("{} is called the same and is still installed, so it can't be ticked.", r.name); }
        // It says it lives in a folder like "D:\\Games". A file in there may be any program's.
        if ticked && !saw && matches!(proof, Proof::Home | Proof::Points | Proof::Exe(_)) && careful() {
            if let Some(h) = self.who.homes.iter().find(|h| shimatsu_core::rules::shelf(h)) {
                ticked = false;
                why += &format!(" But {name} said it lives in {}, where other programs may live too, so it isn't ticked.", show(h));
            }
        }
        let says = format!("{}. {what}. {why}", kind.words());
        self.v.push(Found { thing, kind, group, ticked, bytes: size.0, files: size.1, says });
    }

    /// What was found since `from` is in a folder or key called like the maker of `x`, which is still installed: some of it
    /// may be that one's. Shown, but not ticked, unless Shimatsu saw this program's setup make it.
    fn doubt(&mut self, from: usize, x: Option<&Who>) {
        let Some(x) = x.filter(|_| careful()) else { return };
        for i in from..self.v.len() {
            if !self.v[i].ticked || self.rec.is_some_and(|r| r.auto == watch::Auto::No) && self.since(&self.v[i].thing).is_some_and(|n| n.0 == Sure::Certain) { continue; }
            self.v[i].ticked = false;
            self.v[i].says += &format!(" But the maker of {}, which is still installed, is called the same. It may use this too, so it isn't ticked.", x.name);
        }
    }

    /// A folder: what kind it is follows from what's inside.
    fn folder(&mut self, path: Name, spot: Spot, place: &str, proof: Proof, l: &Look, rival: Option<&Who>) {
        // Files that only look like yours, but came with the setup and haven't changed since, aren't yours.
        // Automatic watching may have looked hours later, when yours were there already.
        let came = self.rec.is_some_and(|r| r.auto == watch::Auto::No) && self.since(&Thing::Path(path.clone())).is_some_and(|n| n.0 == Sure::Certain && n.2 == 0);
        let n = |c: Cat| match c { Cat::Personal if came => 0, Cat::Other if came => l.count[Cat::Other as usize] + l.count[Cat::Personal as usize], c => l.count[c as usize] };
        let made = l.made.map(|d| format!(" was made on {}", day(d))).unwrap_or_default();
        let mut parts = vec![];
        for (c, one, more) in [(Cat::Program, "program file", "program files"), (Cat::Settings, "settings file", "settings files"), (Cat::Cache, "cache file", "cache files"), (Cat::Logs, "log", "logs"), (Cat::Personal, "file that looks like yours", "files that look like yours"), (Cat::Other, "other file", "other files")] {
            if n(c) > 0 { parts.push(many(n(c), one, more)); }
        }
        let holds = match parts.len() { 0 => "nothing".to_string(), 1 => parts[0].clone(), k => format!("{} and {}", parts[..k - 1].join(", "), parts[k - 1]) };
        let mine = if !l.incomplete && n(Cat::Personal) == 0 && n(Cat::Other) == 0 && spot == Spot::Personal { ", and nothing that looks like yours" } else { "" };
        let what = format!("{}{made}. It holds {holds}{}{mine}", if place.is_empty() { "This folder".to_string() } else { format!("This folder in {place}") }, if l.files > 0 { format!(" ({})", bytes(l.bytes)) } else { String::new() });
        let personal = n(Cat::Personal) > 0;
        let kind = match &proof {
            Proof::Home => Kind::Program,
            _ if personal => Kind::Yours,
            _ if spot == Spot::Temp => Kind::Cache,
            _ if n(Cat::Program) > 0 && (spot == Spot::Programs || n(Cat::Program) * 2 >= l.files) => Kind::Program,
            _ => {
                let b = |c: Cat| l.by[c as usize] + n(c);
                let (s, c, g) = (b(Cat::Settings), b(Cat::Cache), b(Cat::Logs));
                if c > s && c >= g { Kind::Cache } else if g > s && g > c { Kind::Logs } else if l.files == 0 && spot == Spot::Programs { Kind::Program } else { Kind::Settings }
            }
        };
        // Settings beside your own files: each settings file on its own, so the folder can be called yours.
        if personal && spot == Spot::Personal && !matches!(proof, Proof::Home) {
            for (p, c, b, names) in &l.list {
                if *c != Cat::Settings { continue; }
                // Each file on its own: one beside it naming the program's folder proves nothing about this one.
                let proof = match &proof { Proof::Points if !names => Proof::Hints { maker: false, day: false }, _ if *names => Proof::Points, other => other.clone() };
                let what = format!("A settings file beside {}", many(n(Cat::Personal), "file that looks like yours", "files that look like yours"));
                self.add(Thing::Path(w(p.to_string_lossy().trim_start_matches(r"\\?\"))), Kind::Settings, proof, what, (*b, 1), rival);
            }
        }
        // Your own files inside the program's folder.
        let what = if personal && matches!(proof, Proof::Home) { format!("{what}. Look at them before it goes") } else { what };
        // A drawing or database can be the only copy even next to the program itself.
        let odd = n(Cat::Other) > 0 && !came;
        let before = self.v.len();
        self.add(Thing::Path(path), kind, proof, what, (l.bytes, l.files), rival);
        if let Some(f) = self.v.get_mut(before) {
            if odd && f.ticked { f.says += " Shimatsu can't tell what some of its files are, and they could be yours, so it isn't ticked."; }
            if l.incomplete { f.says += " Some contents could not be checked. The folder stays unticked."; }
            if personal || odd || l.incomplete {
                f.ticked = false;
                if f.group == Group::Certain { f.group = if personal { Group::Yours } else { Group::Probably }; }
            }
        }
    }

    /// Which program a text that names files is about: ours, another, or none. The deepest folder wins: a game inside Steam's folder is the game's.
    fn whose(&self, text: &str) -> Option<Result<(), &'a Who>> {
        // Separate values can have different owners. A longer path in one cannot
        // overrule a second program in another. Retain longest-match within a path.
        if text.contains('|') {
            let mut result = None;
            for part in text.split('|').filter(|p| !p.is_empty()) {
                match self.whose(part) {
                    rival @ Some(Err(_)) => return rival,
                    Some(Ok(())) => result = Some(Ok(())),
                    None => {}
                }
            }
            return result;
        }
        let mine = self.who.depth(text);
        let others: &'a [Who] = self.others;
        let theirs = others.iter().map(|o| (o.depth(text), o)).max_by_key(|x| x.0);
        // Two that share a folder: what names it is the other's as well, and that one is still here.
        match theirs { Some((d, o)) if d >= mine && d > 0 => Some(Err(o)), _ if mine > 0 => Some(Ok(())), _ => None }
    }
    /// Our own folder first: most texts don't name it, and asking every other program about each of them took seconds.
    fn ours(&self, text: &str) -> bool { self.who.depth(text) > 0 && matches!(self.whose(text), Some(Ok(()))) }
    /// Is something that starts a program this program's? `Some(false)`: only what comes after the started file names it,
    /// the way another program is told to open something here.
    fn starts(&self, text: &str) -> Option<bool> {
        if !self.ours(text) { return None; }
        let mut sure = true;
        for line in text.split('|').filter(|l| !l.trim().is_empty()) {
            let f = started(line);
            if self.who.depth(&f) > 0 { continue; }
            // Windows' helpers start what they're told, and belong to nobody.
            let name = f.rsplit('\\').next().unwrap_or("").trim_end_matches(".EXE").to_string();
            let helper = ["RUNDLL32", "REGSVR32", "MSIEXEC", "CMD", "POWERSHELL", "PWSH", "WSCRIPT", "CSCRIPT", "MSHTA", "JAVA", "JAVAW", "PYTHON", "PYTHONW", "CONHOST", "EXPLORER", "SVCHOST"].contains(&name.as_str());
            if self.others.iter().any(|o| o.depth(&f) > 0) { return None; }
            sure &= helper && self.who.depth(line) > 0;
        }
        Some(sure)
    }
}

/// Programs still in its folder that may not be its own. After its own uninstaller ran, that's every one it left; if that
/// doesn't work, only uninstallers deeper inside say that something else lives there, too.
fn programs_left(who: &Who, home: &[u16]) -> Vec<String> {
    // Still installed: nothing was left yet.
    if who.gone || !who.forced && who.keys.iter().any(|k| Key::open(None, k, READ, false).is_ok()) || who.keys.is_empty() { return vec![]; }
    let (mut out, mut seen) = (vec![], 0);
    let mut todo = vec![(std::path::PathBuf::from(show(home)), 0)];
    while let Some((d, depth)) = todo.pop() {
        for e in std::fs::read_dir(watch::photo::long(&d)).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 100_000 || out.len() > 20 { return out; }
            let Ok(t) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            let low = name.to_lowercase();
            if t.is_dir() && !t.is_symlink() { if depth < 8 { todo.push((d.join(&name), depth + 1)); } }
            else if t.is_file() && low.ends_with(".exe") {
                let un = low.starts_with("unins") || low.starts_with("uninst");
                if if who.forced { un && depth > 0 } else { !un } { out.push(name); }
            }
        }
    }
    out
}

/// The file a line starts, in capitals: what's in quotes, or up to the first ending of a program.
fn started(line: &str) -> String {
    let l = line.trim();
    if let Some(q) = l.strip_prefix('"') { return q.split('"').next().unwrap_or("").to_string(); }
    match [".EXE", ".COM", ".BAT", ".CMD", ".DLL", ".SYS"].iter().filter_map(|e| l.find(e).map(|i| i + 4)).min() { Some(i) => l[..i].to_string(), None => l.split(' ').next().unwrap_or("").to_string() }
}

/// What the program leaves behind. `who` was taken while it was installed; `others` are all other installed programs.
pub fn find(who: &Who, others: &[Who], s: &Scan, t: &World) -> Vec<Found> { find_with(who, others, s, t, None) }

/// The same, with what Shimatsu saw its setup do, if it watched.
pub fn find_with(who: &Who, others: &[Who], s: &Scan, t: &World, rec: Option<&Record>) -> Vec<Found> {
    // Visual C++, .NET, WebView2 and Windows' own parts are never leftovers.
    if who.shared { return vec![]; }
    let mut idx = HashMap::new();
    for (i, e) in rec.map(|r| r.entries.as_slice()).unwrap_or_default().iter().enumerate() {
        let k = match e.what { watch::What::Task => format!("task:{}", e.path.to_lowercase()), _ => e.path.to_lowercase() };
        if e.what == watch::What::Key { if let Some(n) = service_entry(&e.path) { idx.insert(format!("service:{n}"), i); } }
        idx.insert(k, i);
    }
    let several = rec.is_some_and(|r| r.keys.iter().any(|k| others.iter().any(|o| o.keys.iter().any(|x| show(x).eq_ignore_ascii_case(k)))));
    // Another program that lives in the same folder: what points there is as much its.
    let twin = others.iter().find(|x| x.homes.iter().any(|h| who.homes.contains(h)));
    let mut o = Out { who, others, t, v: vec![], seen: HashSet::new(), rec, idx, several, tools: crate::packages::areas() };
    let name = who.name.clone();
    // Its own folders.
    for h in &who.homes {
        if let Some(l) = look(h, who, false) {
            let n = o.v.len();
            o.folder(h.clone(), Spot::Programs, "", Proof::Home, &l, None);
            let left = programs_left(who, h);
            if let Some(f) = o.v.get_mut(n).filter(|f| f.ticked && !left.is_empty()) {
                f.ticked = false;
                f.says += &if who.forced { format!(" But {} is another uninstaller inside it, so another program may live there. Look first; it isn't ticked.", left[0]) }
                    else { format!(" But its uninstaller left {} in it. That may be another program, so it isn't ticked.", left[..left.len().min(3)].join(", ")) };
            }
        }
    }
    // Its entry in Windows' list, if the uninstaller left it.
    for k in &who.keys {
        if Key::open(None, k, READ, false).is_ok() { o.add(Thing::Key(k.clone()), Kind::Program, Proof::Own("It's the program's own entry, still there.".into()), "Its entry in Windows' list of programs".into(), (0, 0), None); }
    }
    // A Store app's own data, which Windows made for it alone.
    if let Some(f) = &who.family {
        let p = join(&s.packages, &w(f));
        if let Some(l) = look(&p, who, false) { o.folder(p, Spot::AppData, "Packages", Proof::Own("Windows made this folder for this app alone.".into()), &l, None); }
    }
    // Folders named after it.
    for d in &s.dirs {
        let ud = up(&d.path);
        // Its own folder is looked at above; another program's isn't a leftover at all.
        if who.holds(&ud) || !who.named(&d.name) || others.iter().any(|x| x.holds(&ud)) { continue; }
        let maker = !d.maker.is_empty() && who.maker_named(&d.maker);
        // Inside a folder that isn't its maker's: someone else's.
        if !d.maker.is_empty() && !maker { continue; }
        let rival = others.iter().find(|x| x.named(&d.name) && (d.maker.is_empty() || x.maker_named(&d.maker)));
        let Some(l) = look(&d.path, who, d.spot == Spot::Personal) else { continue };
        let day = who.day.is_some() && l.made == who.day;
        let rival = rival.or(twin.filter(|_| l.mentions));
        let proof = if l.mentions { Proof::Points } else if maker || day { Proof::Hints { maker, day } } else { Proof::Name };
        let before = o.v.len();
        o.folder(d.path.clone(), d.spot, &d.place, proof, &l, rival);
        o.doubt(before, others.iter().find(|x| d.maker.is_empty() && x.maker_named(&d.name)));
    }
    // Registry keys named after it.
    for (k, n, m) in &s.keys {
        if !who.named(n) { continue; }
        let maker = !m.is_empty() && who.maker_named(m);
        if !m.is_empty() && !maker { continue; }
        let rival = others.iter().find(|x| x.named(n) && (m.is_empty() || x.maker_named(m)));
        if Key::open(None, k, READ, false).is_err() { continue; }
        let Some((text, values)) = key_text(k) else { o.unread_key(k.clone(), Kind::Settings, if maker { Proof::Hints { maker, day: false } } else { Proof::Name }, rival); continue };
        // Its values also name another program that is still installed: shown, so the person knows, but never ticked,
        // whatever else says it's this one's (Chris, 2026-12-16; 1.2.0 showed it the same way).
        let mixed = match o.whose(&text) { Some(Err(x)) => Some(x.name.clone()), _ => None };
        let proof = if who.depth(&text) > 0 { Proof::Points } else if maker { Proof::Hints { maker, day: false } } else { Proof::Name };
        let what = format!("A key in the registry with {}", many(values as u64, "value", "values"));
        let before = o.v.len();
        o.add(Thing::Key(k.clone()), Kind::Settings, proof, what.clone(), (0, 0), rival);
        if let (Some(x), Some(f)) = (mixed, o.v.get_mut(before)) {
            f.group = Group::Shared;
            f.ticked = false;
            f.says = format!("{}. {what}. It also names files of {x}, which is still installed, so it can't be ticked.", Kind::Settings.words());
        }
        o.doubt(before, others.iter().find(|x| m.is_empty() && x.maker_named(n)));
    }
    // Entries elsewhere in the registry that name its files.
    let mut progids = HashSet::new();
    let mut runs = vec![];
    let ours = who.references(others);
    for r in &s.refs {
        if !ours(&r.text) || r.text.contains('|') && !o.ours(&r.text) { continue; }
        let proof = if r.what == What::Run { match o.starts(&r.text) { None => continue, Some(true) => Proof::Points, Some(false) => Proof::Hints { maker: false, day: false } } } else { Proof::Points };
        let f = file_in(&r.text, &who.homes);
        let (kind, what) = match r.what {
            What::Run => { if let Thing::Value(_, n) = &r.thing { runs.push(up(n)); } (Kind::Background, format!("Starts {f} when you sign in")) }
            What::AppPath => (Kind::Program, format!("Lets Windows find {f} by its name")),
            What::Open => {
                if let Thing::Key(k) = &r.thing { if let Some(n) = k.rsplit(|&c| c == b'\\' as u16).next() { progids.insert(show(&up(n))); } }
                (Kind::Program, format!("Lets files open with {f}"))
            }
            What::Part => (Kind::Program, format!("A part other programs can call, in {f}")),
            What::Remembers => (Kind::Notes, format!("The name Windows remembers for {f}")),
            What::Compat => (Kind::Notes, format!("Windows' compatibility note about {f}")),
            What::Started => (Kind::Notes, format!("Windows' count of how often you started {f}")),
            What::Firewall => (Kind::Notes, format!("A firewall rule for {f}")),
            What::InstallerFolder => (Kind::Notes, "Windows' installer remembers this folder".into()),
            What::SharedDll => (Kind::Notes, format!("Windows' count of programs using {f}")),
        };
        o.add(r.thing.clone(), kind, proof, what, (0, 0), None);
    }
    // "Open with" lines for its file types.
    for (k, v, id) in &s.open_with {
        if !progids.contains(id) { continue; }
        let ext = show(k).split('\\').find(|p| p.starts_with('.')).unwrap_or("").to_lowercase();
        let what = if v.is_empty() { format!("Makes it the program for {ext} files") } else { format!("Lets {ext} files open with it") };
        o.add(Thing::Value(k.clone(), v.clone()), Kind::Program, Proof::Own(format!("It names {name}'s own file type.")), what, (0, 0), None);
    }
    // Windows' notes whether its startup entries may run.
    for (k, v) in &s.approved {
        if runs.contains(&up(v)) { o.add(Thing::Value(k.clone(), v.clone()), Kind::Notes, Proof::Own("It has the name of the program's startup entry.".into()), "Windows' note whether it may start when you sign in".into(), (0, 0), None); }
    }
    for (n, text, _) in &s.services {
        if let Some(sure) = o.starts(text) { let f = file_in(text, &who.homes); o.add(Thing::Service(n.clone()), Kind::Background, if sure { Proof::Points } else { Proof::Hints { maker: false, day: false } }, format!("A Windows service called {n} that starts {f}"), (0, 0), None); }
    }
    for (n, text) in &s.tasks {
        if let Some(sure) = o.starts(text) { let f = file_in(text, &who.homes); o.add(Thing::Task(n.clone()), Kind::Background, if sure { Proof::Points } else { Proof::Hints { maker: false, day: false } }, format!("A scheduled task called {} that starts {f}", n.trim_start_matches('\\')), (0, 0), None); }
    }
    // Shortcuts. A Start menu folder that holds only its shortcuts goes as a whole.
    let mine: Vec<&(Name, String, Spot)> = s.links.iter().filter(|(_, to, _)| o.ours(to)).collect();
    let mut whole = HashSet::new();
    for (l, _, spot) in &mine {
        if *spot != Spot::Start && *spot != Spot::Startup { continue; }
        let Ok((dir, _)) = parent(l) else { continue };
        let ud = up(dir);
        if s.start_roots.iter().any(|r| within(r, &ud)) || whole.contains(&ud) { continue; }
        let Ok(rd) = std::fs::read_dir(show(dir)) else { continue };
        let all: Vec<_> = rd.flatten().collect();
        let ours = |e: &std::fs::DirEntry| mine.iter().any(|(m, _, _)| up(m) == up(&w(&e.path().to_string_lossy())));
        if !all.is_empty() && all.iter().all(ours) {
            whole.insert(ud);
            o.add(Thing::Path(dir.to_vec()), Kind::Program, Proof::Points, format!("A folder in the Start menu with {}", many(all.len() as u64, "shortcut", "shortcuts")), (0, all.len() as u64), None);
        }
    }
    for (l, to, spot) in mine {
        if parent(l).is_ok_and(|(d, _)| whole.contains(&up(d))) { continue; }
        let f = file_in(to, &who.homes);
        let (kind, what) = match spot {
            Spot::Desktop => (Kind::Program, format!("A shortcut on the desktop to {f}")),
            Spot::Taskbar => (Kind::Program, format!("A shortcut pinned to the taskbar, to {f}")),
            Spot::Startup => (Kind::Background, format!("A shortcut that starts {f} when you sign in")),
            _ => (Kind::Program, format!("A shortcut in the Start menu to {f}")),
        };
        o.add(Thing::Path(l.clone()), kind, Proof::Points, what, (0, 1), None);
        // Windows' note whether a startup shortcut may run.
        if *spot == Spot::Startup { if let Ok((_, n)) = parent(l) { runs.push(up(n)); } }
    }
    for (k, v) in &s.approved {
        if runs.contains(&up(v)) { o.add(Thing::Value(k.clone(), v.clone()), Kind::Notes, Proof::Own("It has the name of the program's startup entry.".into()), "Windows' note whether it may start when you sign in".into(), (0, 0), None); }
    }
    // Crash dumps and reports, and Windows' notes for starting it quicker: by the name of one of its files.
    let theirs = std::cell::OnceCell::new();
    for (p, exe, what) in &s.dumps {
        if !who.exes.contains(exe) { continue; }
        let stem = exe.trim_end_matches(".exe");
        let common = stem.len() < 4 || ["setup", "install", "update", "launch", "helper", "unins", "service", "crash", "report", "server", "client", "main", "app", "run"].iter().any(|g| stem.contains(g));
        let elsewhere = others.iter().any(|x| x.exes.contains(exe) || x.homes.iter().any(|h| std::path::Path::new(&format!("{}\\{exe}", show(h))).exists()));
        // Another program's files further down count too. Where there are too many to look through, it may well have one.
        let elsewhere = elsewhere || !common && careful() && theirs.get_or_init(|| programs_below(who, others)).as_ref().is_none_or(|t| t.contains(exe));
        let proof = if common || elsewhere { Proof::Hints { maker: false, day: false } } else { Proof::Exe(exe.clone()) };
        let (kind, words) = if *what == What::Started { (Kind::Notes, format!("Windows' note for starting {exe} quicker")) } else if show(p).to_lowercase().ends_with(".dmp") { (Kind::Logs, format!("A crash dump of {exe}")) } else { (Kind::Logs, format!("A crash report about {exe}")) };
        let l = look(p, who, false).unwrap_or_default();
        o.add(Thing::Path(p.clone()), kind, proof, words, (l.bytes, l.files), None);
    }
    if let Some(r) = rec { o.rest(r, s); }
    let mut v = o.v;
    // The list's program isn't there under its entry any more: removed, or it went on under another one. Then what the list
    // names may be somebody else's by now.
    if who.keys.is_empty() && rec.is_some_and(|r| !r.keys.is_empty()) { for f in &mut v { f.ticked = false; if f.group == Group::Certain { f.group = Group::Probably; } } }
    v.sort_by(|a, b| (a.kind, a.group, &a.thing).cmp(&(b.kind, b.group, &b.thing)));
    v
}

/// The names of the programs in the folders of `others` and two levels down, in small letters, without what is in `who`'s own.
/// None if there are too many files to look through.
fn programs_below(who: &Who, others: &[Who]) -> Option<HashSet<String>> {
    let (mut names, mut seen, mut left) = (HashSet::new(), HashSet::new(), 200_000);
    let mut todo: Vec<(std::path::PathBuf, u8)> = others.iter().flat_map(|x| &x.homes).filter(|h| seen.insert(*h)).map(|h| (show(h).into(), 0)).collect();
    while let Some((d, depth)) = todo.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            if left == 0 { return None; }
            left -= 1;
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() && depth < 2 {
                let p = e.path();
                if !who.holds(&up(&w(&p.to_string_lossy()))) { todo.push((p, depth + 1)); }
            } else if ft.is_file() {
                let n = e.file_name().to_string_lossy().to_lowercase();
                if n.ends_with(".exe") { names.insert(n); }
            }
        }
    }
    Some(names)
}

/// Everything written in a key and the keys inside it, in capitals, and how many values that was. Not endless.
fn key_text(k: &[u16]) -> Option<(String, usize)> {
    let (mut t, mut n) = (String::new(), 0);
    let mut todo = vec![(k.to_vec(), 0)];
    while let Some((p, depth)) = todo.pop() {
        let key = Key::open(None, &p, READ, false).ok()?;
        for v in key.values().ok()? {
            n += 1;
            if matches!(v.kind, 1 | 2 | 7) { t += &shimatsu_core::here::expand(&String::from_utf16_lossy(&shimatsu_core::reg::u16s(&v.data)).replace('\0', "|")).to_uppercase(); t.push('|'); }
            if n > 3000 { return None; }
        }
        for c in key.children().ok()? {
            if depth >= 6 || todo.len() >= 3000 { return None; }
            todo.push((join(&p, &c), depth + 1));
        }
    }
    Some((t, n))
}

impl<'a> Out<'a> {
    /// A key too large or deep to read through, or partly unreadable: shown, never ticked, so the person knows it's there.
    fn unread_key(&mut self, k: Name, kind: Kind, proof: Proof, rival: Option<&Who>) {
        let before = self.v.len();
        self.add(Thing::Key(k), kind, proof, "A key in the registry too large to check fully".into(), (0, 0), rival);
        if let Some(f) = self.v.get_mut(before) {
            f.says += " Shimatsu couldn't read all of it, so it isn't ticked.";
            f.ticked = false;
            if f.group == Group::Certain { f.group = Group::Probably; }
        }
    }
    /// What the setup made that wasn't found by its name or by what it points to: only the watching knows it.
    /// Only the outermost of each: a folder with everything in it, a key with all it holds.
    fn rest(&mut self, r: &Record, s: &Scan) {
        let mine: HashSet<String> = r.entries.iter().filter(|e| e.new && e.sure == Sure::Certain).map(|e| match e.what { watch::What::Task => format!("task:{}", e.path.to_lowercase()), _ => e.path.to_lowercase() }).collect();
        for e in r.entries.iter().filter(|e| e.new && e.sure == Sure::Certain) {
            let low = e.path.to_lowercase();
            // Windows keeps these for itself, even if the setup caused them.
            if watch::windows_books(&low) { continue; }
            // Brought together with another program that's still here: only what's in this one's own folder is surely this one's.
            if self.several && !self.who.holds(&up(&w(&e.path))) { continue; }
            let up_one = |p: &str, sep: char| p.rfind(sep).map(|i| p[..i].to_string());
            let outer = match e.what {
                watch::What::Value => up_one(&low, '|').is_some_and(|k| mine.contains(&k)),
                watch::What::Task => false,
                _ => std::iter::successors(up_one(&low, '\\'), |p| up_one(p, '\\')).any(|p| mine.contains(&p)),
            };
            if outer { continue; }
            let (thing, kind, what) = match e.what {
                watch::What::Dir | watch::What::File => {
                    let p = w(&e.path);
                    if std::fs::symlink_metadata(&e.path).is_err() { continue; }
                    let Some(l) = look(&p, self.who, false) else { continue };
                    if e.what == watch::What::Dir {
                        let (spot, place) = self.spot_of(&p);
                        self.folder(p, spot, &place, Proof::Own(String::new()), &l, None);
                        continue;
                    }
                    // A shortcut that leads to another program by now, or did from the start.
                    if low.ends_with(".lnk") && { let _com = crate::store::Com::new(); crate::used::leads(&e.path) }.is_some_and(|t| matches!(self.whose(&shimatsu_core::here::expand(&t).to_uppercase()), Some(Err(_)))) { continue; }
                    let n = |c: Cat| l.count[c as usize] > 0;
                    let low = e.path.to_lowercase();
                    let (kind, what) = if low.contains(r"\microsoft\windows\recent\") { (Kind::Notes, "Windows' list of what it opened lately".to_string()) }
                        else if low.ends_with(".lnk") { (Kind::Program, "A shortcut".to_string()) }
                        else if [".ttf", ".otf", ".fon", ".ttc"].iter().any(|x| low.ends_with(x)) { (Kind::Program, "A font".into()) }
                        else if n(Cat::Program) { (Kind::Program, "A program file".into()) }
                        else if n(Cat::Personal) || n(Cat::Other) || l.incomplete { (Kind::Yours, "A file that may be yours".into()) }
                        else if n(Cat::Logs) { (Kind::Logs, "A log".into()) }
                        else if n(Cat::Cache) { (Kind::Cache, "A cache file".into()) }
                        else { (Kind::Settings, "A file".into()) };
                    let (spot, place) = self.spot_of(&p);
                    let what = if place.is_empty() || spot == Spot::Programs { what } else { format!("{what} in {place}") };
                    self.add(Thing::Path(p), kind, Proof::Own(String::new()), what, (l.bytes, 1), None);
                    continue;
                }
                watch::What::Task => {
                    // Another program gave its own the same name since.
                    let Some(t) = s.tasks.iter().find(|t| t.0.to_lowercase() == low) else { continue };
                    if matches!(self.whose(&t.1), Some(Err(_))) || !self.ours(&t.1) && e.mark != watch::photo::fnv(t.1.as_bytes()) { continue; }
                    (Thing::Task(e.path.clone()), Kind::Background, format!("A scheduled task called {}", e.path.trim_start_matches('\\')))
                }
                watch::What::Key => {
                    let k = w(&e.path);
                    if Key::open(None, &k, READ, false).is_err() { continue; }
                    if let Some(n) = service_entry(&e.path) {
                        if s.services.iter().any(|v| v.0.eq_ignore_ascii_case(&n) && matches!(self.whose(&v.1), Some(Err(_)))) { continue; }
                        (Thing::Service(n.clone()), Kind::Background, format!("A Windows service called {n}")) }
                    else if low.contains(r"\currentversion\uninstall\") { (Thing::Key(k), Kind::Program, "Its entry in Windows' list of programs".into()) }
                    // Another program wrote itself in there since.
                    else {
                        let Some((text, n)) = key_text(&k) else { self.unread_key(k, Kind::Settings, Proof::Own(String::new()), None); continue };
                        if matches!(self.whose(&text), Some(Err(_))) { continue; }
                        (Thing::Key(k), Kind::Settings, format!("A key in the registry with {}", many(n as u64, "value", "values")))
                    }
                }
                watch::What::Value => {
                    let Some((k, n)) = e.path.split_once('|') else { continue };
                    let (k, n) = (w(k), w(n));
                    let Some(v) = Key::open(None, &k, READ, false).ok().and_then(|k| k.values().ok()).and_then(|v| v.into_iter().find(|v| up(&v.name) == up(&n))) else { continue };
                    if matches!(v.kind, 1 | 2 | 7) && matches!(self.whose(&shimatsu_core::here::expand(&String::from_utf16_lossy(&shimatsu_core::reg::u16s(&v.data)).replace('\0', "|")).to_uppercase()), Some(Err(_))) { continue; }
                    let what = if low.contains(r"\currentversion\run") { (Kind::Background, format!("Starts {} when you sign in", show(&n))) } else { (Kind::Settings, "A setting in the registry".to_string()) };
                    (Thing::Value(k, n), what.0, what.1)
                }
            };
            self.add(thing, kind, Proof::Own(String::new()), what, (0, 0), None);
        }
    }
    /// Which kind of place a path is in, and the place's name.
    fn spot_of(&self, p: &[u16]) -> (Spot, String) {
        let u = up(p);
        let place = parent(p).ok().and_then(|(d, _)| parent(d).ok().map(|(_, n)| show(n))).unwrap_or_default();
        let env = |n: &str| std::env::var(n).ok().map(|v| up(&w(&v)));
        #[cfg(test)] let env = |n: &str| watch::stage::env(n).unwrap_or_else(|| env(n));
        if self.t.personal.iter().any(|x| within(&u, x)) { return (Spot::Personal, place); }
        if env("TEMP").is_some_and(|t| within(&u, &t)) { return (Spot::Temp, place); }
        if ["APPDATA", "LOCALAPPDATA"].iter().filter_map(|n| env(n)).any(|a| within(&u, &a)) || env("USERPROFILE").is_some_and(|h| within(&u, &join(&h, &w("APPDATA")))) { return (Spot::AppData, place); }
        (Spot::Programs, place)
    }
}

#[cfg(test)]
#[path = "lists_tests.rs"]
mod lists_tests;
