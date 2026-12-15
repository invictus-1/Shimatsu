// SPDX-License-Identifier: GPL-3.0-only

//! Automatic watching can't see who made a thing, only that it came in those minutes. So a thing is certain only with a
//! reason of its own: it's in the program's new folder, Windows' list or installer says so, or it's one of the entries
//! by which Windows starts the program. That something merely mentions the program is no reason: other programs keep
//! lists of what they saw. Everything else is "not sure" or left out. Pure thinking, nothing is read here.
use super::{windows_books, What};
use crate::find::who::{self, Who};
use std::{collections::{BTreeMap, HashMap, HashSet}, ops::Bound};

#[derive(Clone, Debug)]
pub struct Thing {
    pub what: What,
    pub path: String,
    /// What a value says, what a task starts, where a shortcut leads.
    pub text: String,
    pub mark: u64,
}
impl Thing { pub fn new(what: What, path: &str, text: &str) -> Thing { Thing { what, path: path.into(), text: text.into(), mark: 0 } } }

/// A program that came in these minutes. Paths and keys in small letters.
#[derive(Clone, Debug, Default)]
pub struct Came {
    pub who: Who,
    /// Its entries in Windows' list, by their full names.
    pub keys: Vec<String>,
    /// The folders it lives in, if they are new. An older folder proves nothing about what's in it.
    pub homes: Vec<String>,
    /// Its number with Windows' installer, as {…} and as Windows' own books write it.
    pub code: Option<(String, String)>,
}
impl Came {
    pub fn new(mut who: Who, keys: Vec<String>, homes: Vec<String>) -> Came {
        let code = keys.iter().filter_map(|k| k.rsplit('\\').next()).find(|c| c.len() == 38 && c.starts_with('{')).map(|c| (c.to_string(), packed(c)));
        for h in &homes { if let Some(n) = h.rsplit('\\').next() { let n = who::product(n); if who::good(&n) && !who.names.contains(&n) { who.names.push(n); } } }
        Came { who, keys, homes, code }
    }
}
/// {00112233-4455-6677-8899-aabbccddeeff} as Windows' installer writes it in its books.
pub fn packed(code: &str) -> String {
    let h: Vec<char> = code.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if h.len() != 32 { return String::new(); }
    let mut p = String::new();
    for (a, n) in [(0, 8), (8, 4), (12, 4)] { p.extend(h[a..a + n].iter().rev()); }
    for i in (16..32).step_by(2) { p.push(h[i + 1]); p.push(h[i]); }
    p.to_lowercase()
}

/// What is said about one thing: whose it is and why, or that nobody can say. `Out`: nothing to do with any of them.
#[derive(Clone, Debug, PartialEq)]
pub enum Says { Certain(usize, String), Unsure(String), Out }

fn parent(p: &str) -> &str { p.rfind(['\\', '|']).map_or("", |i| &p[..i]) }
fn last(p: &str) -> &str { p.rsplit('\\').next().unwrap_or("") }
fn guids(t: &str) -> Vec<&str> { t.match_indices('{').filter_map(|(i, _)| t.get(i..i + 38)).filter(|g| g.ends_with('}') && g[1..37].chars().all(|c| c.is_ascii_hexdigit() || c == '-')).collect() }

/// Where in the registry one key with all in it stands for one thing, so one proof counts for the whole.
#[derive(Debug, PartialEq, Clone, Copy)]
enum Spot {
    /// A kind of file, a part, a menu entry: proven by what it starts.
    Part,
    /// A key under Software that a program names after itself: proven by its name.
    Named,
    No,
}
/// The key's place below the classes (true) or below Software, split up.
fn below(k: &str) -> Option<(bool, Vec<&str>)> {
    let wow = |r| str::strip_prefix(r, r"wow6432node\").unwrap_or(r);
    if let Some(r) = k.strip_prefix(r"\registry\user\") {
        if let Some((sid, r)) = r.split_once('\\') { if sid.ends_with("_classes") { return Some((true, wow(r).split('\\').collect())); } }
    }
    if !k.starts_with(r"\registry\") { return None; }
    let i = k.find(r"\software\")?;
    let r = wow(&k[i + 10..]);
    Some(match r.strip_prefix(r"classes\") { Some(c) => (true, wow(c).split('\\').collect()), None => (false, r.split('\\').collect()) })
}
const NOT_ONE: [&str; 25] = ["*", "directory", "folder", "drive", "allfilesystemobjects", "desktopbackground", "systemfileassociations", "local settings", "software", "virtualstore", "clsid", "typelib", "interface", "appid", "applications", "wow6432node", "installer", "activatableclasses", "extensions", "mime", "protocols", "record", "component categories", "packagedcom", "appx"];
fn spot(k: &str) -> Spot {
    if k.starts_with(r"\registry\machine\system\") { return match k.find(r"\services\") { Some(i) if !k[i + 10..].contains('\\') => Spot::Part, _ => Spot::No }; }
    let Some((classes, s)) = below(k) else { return Spot::No };
    if classes {
        return match s[..] {
            ["clsid" | "typelib" | "appid" | "interface" | "applications", _] => Spot::Part,
            ["systemfileassociations", _, "shell", _] | ["systemfileassociations", _, "shellex", _, _] => Spot::Part,
            ["local settings", ..] => Spot::No,
            [_, "shell", _] | [_, "shellex", _, _] => Spot::Part,
            [x] if !x.starts_with('.') && !NOT_ONE.contains(&x) => Spot::Part,
            _ => Spot::No,
        };
    }
    match s[..] {
        ["clients", _, _] => Spot::Part,
        ["microsoft", "windows", "currentversion", "app paths", _] => Spot::Part,
        ["microsoft", "windows", "currentversion", "explorer", "shelliconoverlayidentifiers" | "browser helper objects", _] => Spot::Part,
        ["microsoft", "windows", "currentversion", "explorer", "autoplayhandlers", "handlers", _] => Spot::Part,
        ["microsoft" | "classes" | "clients" | "policies" | "registeredapplications" | "wow6432node" | "windows", ..] => Spot::No,
        [_] | [_, _] => Spot::Named,
        _ => Spot::No,
    }
}

struct Mind<'a> {
    things: &'a [Thing],
    came: &'a [Came],
    low: &'a [String],
    text: Vec<String>,
    /// By name, tasks apart: "\Lantern" could be both.
    at: BTreeMap<(bool, &'a str), usize>,
    own: Vec<Option<(usize, String)>>,
    win: String,
    /// Folders that more than one program calls home. They take part when the deepest home is sought, but belong to
    /// nobody: a shared folder inside another program's folder mustn't make what's in it the outer program's.
    shared: Vec<String>,
}

/// Sorts out what came. `places`: the folders programs go to, in small letters.
pub fn share(things: &[Thing], came: &[Came], places: &[String]) -> Vec<Says> {
    #[cfg(test)] let (things, came, places) = &super::stage::as_if(things, came, places);
    // Two that name the same folder as theirs: nobody can say whose the things in it are.
    let mut homes: HashMap<&String, usize> = HashMap::new();
    for h in came.iter().flat_map(|c| &c.homes) { *homes.entry(h).or_default() += 1; }
    let alone: Vec<Came> = came.iter().map(|c| Came { homes: c.homes.iter().filter(|h| homes[h] == 1).cloned().collect(), ..c.clone() }).collect();
    let shared: Vec<String> = homes.iter().filter(|(_, n)| **n > 1).map(|(h, _)| (*h).clone()).collect();
    let came = &alone[..];
    let low: Vec<String> = things.iter().map(|t| t.path.to_lowercase()).collect();
    let text = things.iter().map(|t| t.text.to_lowercase().replace('/', "\\").replace(r"\\", r"\")).collect();
    let at = low.iter().enumerate().map(|(i, p)| ((things[i].what == What::Task, p.as_str()), i)).collect();
    let win = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase() + "\\";
    let mut m = Mind { things, came, low: &low, text, at, own: vec![None; things.len()], win, shared };
    m.folders(places);
    m.installer();
    m.registry();
    m.shortcuts();
    m.loose();
    m.only_its_things();
    // A folder that is shared, or holds a shared one, would take others' things with it.
    (0..things.len()).map(|i| {
        let answer = m.says(i, places);
        let inside = |p: &str, h: &str| p == h || p.strip_prefix(h).is_some_and(|tail| tail.starts_with('\\'));
        if matches!(answer, Says::Certain(..)) && things[i].what == What::Dir && m.shared.iter().any(|h| inside(h, &low[i])) {
            Says::Unsure(if m.shared.contains(&low[i]) { "more than one program uses this folder" } else { "more than one program uses a folder in it" }.into())
        } else { answer }
    }).collect()
}
/// Does `t` name the folder `h` at `i` as a whole, not as part of a longer name?
fn whole(t: &str, i: usize, h: &str) -> bool {
    (!t[..i].ends_with(|c: char| c.is_alphanumeric() || c == '\\') || t[..i].ends_with(r"\??\") || t[..i].ends_with(r"\?\")) && t[i + h.len()..].chars().next().is_none_or(|c| "\\\"'|;,<>)]}\t".contains(c))
}
impl Mind<'_> {
    /// A new folder or key of this name.
    fn dir(&self, p: &str) -> Option<usize> { self.at.get(&(false, p)).copied().filter(|&i| matches!(self.things[i].what, What::Dir | What::Key)) }
    /// Everything new under this folder or key, itself included.
    fn under(&self, p: &str) -> Vec<usize> {
        let mut v: Vec<usize> = self.at.get(&(false, p)).copied().into_iter().collect();
        for sign in ['\\', '|'] {
            let q = format!("{p}{sign}");
            v.extend(self.at.range::<(bool, &str), _>((Bound::Included((false, q.as_str())), Bound::Unbounded)).take_while(|((t, k), _)| !t && k.starts_with(&q)).map(|(_, i)| *i));
        }
        v
    }
    fn give(&mut self, i: usize, n: usize, why: &str) -> bool { let free = self.own[i].is_none(); if free { self.own[i] = Some((n, why.into())); } free }
    fn owner(&self, i: usize) -> Option<usize> { self.own[i].as_ref().map(|o| o.0) }
    /// The program whose folder or number this text names: the one with the longest folder, if two fit.
    fn names(&self, t: &str) -> Option<usize> {
        let mut best: Option<(usize, usize)> = None;
        for (n, c) in self.came.iter().enumerate() {
            for h in &c.homes {
                if best.is_none_or(|b| h.len() > b.0) && t.match_indices(h.as_str()).any(|(i, _)| whole(t, i, h)) { best = Some((h.len(), n)); }
            }
            if let Some((code, _)) = &c.code { if best.is_none() && t.contains(code.as_str()) { best = Some((0, n)); } }
        }
        // The deepest folder named is one that several programs share: nobody's.
        if self.shared.iter().any(|h| best.is_none_or(|b| h.len() > b.0) && t.match_indices(h.as_str()).any(|(i, _)| whole(t, i, h))) { return None; }
        best.map(|b| b.1)
    }
    /// Does this text name a folder that several programs share?
    fn names_shared(&self, t: &str) -> bool { self.shared.iter().any(|h| t.match_indices(h.as_str()).any(|(i, _)| whole(t, i, h))) }
    /// Does this text start or load something that is neither these programs' nor Windows'?
    fn foreign(&self, t: &str) -> bool {
        t.match_indices(r":\").any(|(i, _)| i > 0 && t.is_char_boundary(i - 1) && {
            let p = &t[i - 1..];
            let p = &p[..p.find(['"', '|', ';', ',', '<', '>']).unwrap_or(p.len())];
            [".exe", ".dll", ".ocx", ".com", ".bat", ".cmd"].iter().any(|e| p.contains(e)) && !p.starts_with(&self.win) && self.names(p).is_none()
        })
    }
    /// The program that is started here. That another program is told about its folder is no reason.
    fn starts(&self, t: &str) -> Option<usize> {
        const HELPERS: [&str; 13] = ["rundll32", "regsvr32", "msiexec", "cmd", "powershell", "pwsh", "wscript", "cscript", "mshta", "java", "javaw", "python", "pythonw"];
        let mut who = None;
        for l in t.split('|').map(str::trim).filter(|l| !l.is_empty()) {
            let end = match l.strip_prefix('"') { Some(q) => q.find('"').map_or(l.len(), |i| i + 2), None => [".exe", ".com", ".bat", ".cmd"].iter().filter_map(|e| l.find(e)).min().map_or_else(|| l.find(' ').unwrap_or(l.len()), |i| i + 4) };
            let (f, rest) = l.split_at(end);
            let n = self.names(f).or_else(|| {
                let name = last(f.trim_matches('"'));
                if !HELPERS.contains(&name.strip_suffix(".exe").unwrap_or(name)) { return None; }
                // A helper is told what to start by the first path after it.
                let i = rest.find(r":\").filter(|&i| i > 0 && rest.is_char_boundary(i - 1));
                let first = i.map_or(rest, |i| { let p = &rest[i - 1..]; &p[..p.find(['"', ',', ';']).unwrap_or(p.len())] });
                self.names(first)
            })?;
            if who.is_some_and(|w| w != n) { return None; }
            who = Some(n);
        }
        who
    }
    /// The one program all this speaks of, and whether nothing in it speaks of another.
    fn speaks_of(&self, unit: &[usize]) -> (Option<usize>, bool) {
        let (mut who, mut clean) = (None, true);
        for &i in unit.iter().filter(|&&i| self.things[i].what == What::Value) {
            if let Some(n) = self.names(&self.text[i]) { clean &= who.is_none_or(|w| w == n); who = Some(n); }
            clean &= !self.foreign(&self.text[i]);
        }
        (who, clean)
    }

    /// The program's own new folder with all in it, and another new one called exactly like it.
    ///
    /// When one program's folder lies inside another's (`one_program_inside_anothers_folder`), the deepest home wins for
    /// what is in it, but the outer folder itself stays certain for the outer program, the inner one inside it. Here
    /// nothing keeps the inner program safe: only the last check before removal does (`path` in core's rules.rs refuses
    /// a folder that holds another installed program's folder), as long as the inner program is in Windows' list with
    /// its folder.
    fn folders(&mut self, places: &[String]) {
        for i in 0..self.things.len() {
            if !matches!(self.things[i].what, What::Dir | What::File) { continue; }
            let p = &self.low[i];
            let mut best: Option<(usize, usize)> = None;
            let at = |h: &str| p.strip_prefix(h).is_some_and(|r| r.is_empty() || r.starts_with('\\'));
            for (n, c) in self.came.iter().enumerate() { for h in &c.homes { if at(h) && best.is_none_or(|b| h.len() > b.0) { best = Some((h.len(), n)); } } }
            // In a shared folder deeper than any one program's own, it's nobody's.
            let nobody = self.shared.iter().any(|h| at(h) && best.is_none_or(|b| h.len() > b.0));
            if let Some((_, n)) = best.filter(|_| !nobody) { self.give(i, n, HOME); }
        }
        for i in 0..self.things.len() {
            if self.things[i].what != What::Dir || self.own[i].is_some() { continue; }
            let p = self.low[i].clone();
            let up = parent(&p);
            if personal(&p) || p.contains(r"\temp\") || windows_books(&p) { continue; }
            // Right on a drive or in the person's own folder, anybody makes folders, and a name can be a word like "Photos".
            let places: Vec<&String> = places.iter().filter(|q| q.contains('\\') && !(q.starts_with(r"c:\users\") || q[1..].starts_with(r":\users\")) || q.matches('\\').count() > 2).collect();
            let at = |c: &Came| places.iter().any(|q| *q == up) || places.iter().any(|q| *q == parent(up)) && c.who.maker_named(last(up));
            let fit: Vec<usize> = (0..self.came.len()).filter(|&n| self.came[n].who.named(last(&p)) && at(&self.came[n])).collect();
            let [n] = fit[..] else { continue };
            for j in self.under(&p) { self.give(j, n, "a new folder called like it"); }
        }
    }
    /// Windows' list, and Windows' installer, which wrote down for each part where it went.
    fn installer(&mut self) {
        const ITS: &str = "Windows' installer says it's its part";
        // Which packages name the same part: then it's no single one's.
        let mut users: HashMap<String, HashSet<&str>> = HashMap::new();
        for i in 0..self.things.len() { if let Some((k, v)) = self.low[i].split_once('|') { if v.len() == 32 && notes(&self.low[i], v) && !k.is_empty() { for p in part(&self.text[i], &self.low[i]) { users.entry(p).or_default().insert(v); } } } }
        let users: HashMap<String, usize> = users.into_iter().map(|(p, v)| (p, v.len())).collect();
        for (n, c) in self.came.iter().enumerate() {
            for k in &c.keys { for j in self.under(k) { self.give(j, n, "its entry in Windows' list of programs"); } }
            let Some((_, code)) = &c.code else { continue };
            let parts: Vec<String> = (0..self.things.len()).filter(|&i| notes(&self.low[i], code)).flat_map(|i| part(&self.text[i], &self.low[i])).collect();
            for p in parts {
                if users.get(&p).is_some_and(|u| *u > 1) { continue; }
                if let Some(&i) = self.at.get(&(false, p.as_str())) { self.give(i, n, ITS); }
                // A name with a "\" at its end is a whole key.
                let key = p.trim_end_matches('\\');
                if p.starts_with(r"\registry\") && key.len() < p.len() { if let Some(k) = self.dir(key) { self.give(k, n, ITS); for j in self.under(key) { if self.things[j].what == What::Value && parent_key(&self.low[j]) == key { self.give(j, n, ITS); } } } }
            }
        }
    }
    fn registry(&mut self) {
        let keys: Vec<usize> = (0..self.things.len()).filter(|&i| self.things[i].what == What::Key).collect();
        let spots: Vec<(usize, Spot, Vec<usize>)> = keys.iter().map(|&i| (i, spot(&self.low[i]))).filter(|s| s.1 != Spot::No).map(|(i, s)| (i, s, self.under(&self.low[i]))).collect();
        for (i, s, unit) in &spots {
            let (who, clean) = self.speaks_of(unit);
            if !clean { continue; }
            let n = if *s == Spot::Part { who } else {
                let (name, up) = (last(&self.low[*i]), last(parent(&self.low[*i])));
                let top = below(&self.low[*i]).is_some_and(|b| b.1.len() == 1);
                // Called like it. Or it speaks of it and lies in its maker's key. A maker's own key can hold several programs' things.
                let fit: Vec<usize> = (0..self.came.len()).filter(|&n| { let c = &self.came[n]; let maker = top && c.who.maker_named(name) && self.came.len() > 1; c.who.named(name) && !maker && (top || c.who.maker_named(up) || c.who.named(up) || self.dir(parent(&self.low[*i])).is_some() && !self.came.iter().any(|o| o.who.named(up))) || !top && who == Some(n) && c.who.maker_named(up) }).collect();
                if let [n] = fit[..] { Some(n).filter(|_| who.is_none_or(|w| w == n)) } else { None }
            };
            if let Some(n) = n { for &j in unit { self.give(j, n, if *s == Spot::Part { "Windows starts it by this" } else { "a key called like it" }); } }
        }
        // What's proven proves what refers to it: a kind of file by its name, a part by its number.
        for _ in 0..6 {
            let (mut kinds, mut ids) = (HashMap::<String, usize>::new(), HashMap::<String, usize>::new());
            for &i in &keys {
                let (Some(n), Some((true, s))) = (self.owner(i), below(&self.low[i])) else { continue };
                match s[..] {
                    ["clsid" | "typelib" | "appid" | "interface", g] => { ids.insert(g.into(), n); }
                    ["applications", k] => { kinds.insert(format!(r"applications\{k}"), n); }
                    [k] if !k.starts_with('.') && !NOT_ONE.contains(&k) => { kinds.insert(k.into(), n); }
                    _ => {}
                }
            }
            let id = |t: &str| guids(t).iter().find_map(|g| ids.get(*g).copied());
            let mut more = false;
            for (i, s, unit) in &spots {
                if *s != Spot::Part || self.own[*i].is_some() { continue; }
                let (who, clean) = self.speaks_of(unit);
                if !clean || who.is_some() { continue; }
                let says = unit.iter().filter(|&&j| self.things[j].what == What::Value).filter_map(|&j| kinds.get(self.text[j].trim()).copied().or_else(|| id(&self.text[j])));
                let by: HashSet<usize> = says.chain(id(last(&self.low[*i]))).collect();
                if let (1, Some(&n)) = (by.len(), by.iter().next()) { for &j in unit { more |= self.give(j, n, "belongs to a part of it"); } }
            }
            for i in 0..self.things.len() {
                if self.things[i].what != What::Value || self.own[i].is_some() { continue; }
                let (key, name) = self.low[i].split_once('|').unwrap_or((&self.low[i], ""));
                let ext = key.rsplit('\\').take(3).any(|s| s.starts_with('.'));
                let n = match last(key) {
                    "openwithprogids" if ext => kinds.get(name).copied(),
                    "openwithlist" if ext => kinds.get(&format!(r"applications\{name}")).copied(),
                    e if e.starts_with('.') && name.is_empty() => kinds.get(self.text[i].trim()).copied(),
                    "approved" if key.contains(r"\shell extensions") => ids.get(name).copied(),
                    "applicationassociationtoasts" => name.rsplit_once('_').and_then(|(k, _)| kinds.get(k).copied()),
                    "registeredapplications" => {
                        let root = if key.starts_with(r"\registry\machine") { r"\registry\machine".to_string() } else { key.split('\\').take(4).collect::<Vec<_>>().join("\\") };
                        let to = format!("{root}\\{}", self.text[i].trim().trim_matches('\\'));
                        self.dir(&to).or_else(|| self.dir(&to.replacen(r"\software\", r"\software\wow6432node\", 1))).and_then(|k| self.owner(k))
                    }
                    _ => None,
                };
                if let Some(n) = n { more |= self.give(i, n, "names a part of it"); }
            }
            if !more { break; }
        }
    }
    /// Shortcuts lead to one program. A new folder for them in the Start menu is its own if none leads elsewhere.
    fn shortcuts(&mut self) {
        let links: HashSet<usize> = (0..self.things.len()).filter(|&i| self.things[i].what == What::File && self.low[i].ends_with(".lnk") && !self.low[i].contains(r"\recent\")).collect();
        for &i in &links { if let Some(n) = self.names(&self.text[i]) { self.give(i, n, "a shortcut to it"); } }
        for i in 0..self.things.len() {
            if self.things[i].what != What::Dir || self.own[i].is_some() || !self.low[i].contains(r"\start menu\programs\") || self.dir(parent(&self.low[i])).is_some() { continue; }
            let unit = self.under(&self.low[i]);
            let inside: Vec<usize> = unit.iter().copied().filter(|j| links.contains(j)).collect();
            let who: HashSet<usize> = inside.iter().filter_map(|&j| self.owner(j)).collect();
            let elsewhere = inside.iter().any(|&j| self.own[j].is_none() && !self.text[j].starts_with(&self.win));
            if let (1, false, Some(&n)) = (who.len(), elsewhere, who.iter().next()) { for j in unit { self.give(j, n, "in its folder in the Start menu"); } }
        }
    }
    /// Single entries in keys that were there before, and tasks: only those by which Windows starts something.
    fn loose(&mut self) {
        for i in 0..self.things.len() {
            if self.own[i].is_some() { continue; }
            let t = &self.text[i];
            let n = match self.things[i].what {
                What::Task => self.starts(t).filter(|_| !self.foreign(t)),
                What::Value => {
                    let (key, name) = self.low[i].split_once('|').unwrap_or((&self.low[i], ""));
                    let end = |e: &str| key.ends_with(e);
                    if end(r"\currentversion\run") || end(r"\currentversion\runonce") { self.starts(t).filter(|_| !self.foreign(t)) }
                    else if end(r"\firewallpolicy\firewallrules") { self.names(t).filter(|_| !self.foreign(t)) }
                    else if end(r"\currentversion\shareddlls") { self.names(name) }
                    // A key with its name that an earlier installation left.
                    else if self.dir(key).is_none() && spot(key) == Spot::Named && !self.foreign(t) {
                        let fit: Vec<usize> = (0..self.came.len()).filter(|&n| { let (c, up) = (&self.came[n].who, last(parent(key))); c.named(last(key)) && if below(key).is_some_and(|b| b.1.len() == 1) { !c.maker_named(last(key)) } else { c.maker_named(up) || c.named(up) } } && self.names(t).is_none_or(|w| w == n)).collect();
                        if let [n] = fit[..] { Some(n) } else { None }
                    }
                    else { None }
                }
                _ => None,
            };
            if let Some(n) = n { self.give(i, n, "Windows starts it by this"); }
        }
        let mut starts: HashMap<String, usize> = HashMap::new();
        for i in 0..self.things.len() {
            let Some(n) = self.owner(i) else { continue };
            if self.low[i].contains(r"\currentversion\run|") { starts.insert(self.low[i].rsplit('|').next().unwrap_or("").into(), n); }
            if self.low[i].ends_with(".lnk") && parent(&self.low[i]).ends_with(r"\startup") { starts.insert(last(&self.low[i]).into(), n); }
        }
        for i in 0..self.things.len() {
            if self.things[i].what == What::Value && self.low[i].contains(r"\explorer\startupapproved\") { if let Some(&n) = self.low[i].rsplit('|').next().and_then(|v| starts.get(v)) { self.give(i, n, "Windows' note about its start"); } }
        }
    }
    /// A new folder or key that holds nothing but one program's things, deepest first.
    fn only_its_things(&mut self) {
        let mut groups: Vec<usize> = (0..self.things.len()).filter(|&i| matches!(self.things[i].what, What::Dir | What::Key) && self.own[i].is_none()).collect();
        groups.sort_by_key(|&i| std::cmp::Reverse(self.low[i].len()));
        for i in groups {
            if personal(&self.low[i]) || windows_books(&self.low[i]) { continue; }
            let unit = self.under(&self.low[i]);
            // A new ending of files is described in a word or two, which name nobody.
            let ending = below(&self.low[i]).is_some_and(|(c, s)| c && s.len() == 1 && s[0].starts_with('.'));
            let described = |j: usize| ending && self.own[j].is_none() && ["content type", "perceivedtype"].iter().any(|v| self.low[j].strip_prefix(self.low[i].as_str()).is_some_and(|r| r.strip_prefix('|') == Some(v)));
            let inside: HashSet<Option<usize>> = unit.iter().filter(|&&j| j != i && !described(j)).map(|&j| self.owner(j)).collect();
            if let (1, Some(Some(n))) = (inside.len(), inside.iter().next().copied()) { for j in unit { self.give(j, n, "holds only its things"); } }
        }
    }
    fn says(&self, i: usize, places: &[String]) -> Says {
        let p = &self.low[i];
        let books = windows_books(p);
        if let Some((n, why)) = &self.own[i] {
            // Windows keeps it for itself, whoever caused it. Only the program's own folder can't be Windows'.
            return if books && why != HOME { Says::Unsure(format!("{why}, but Windows keeps it for itself")) } else { Says::Certain(*n, why.clone()) };
        }
        // Store packages are taken away by Windows itself, also one that a program brought along.
        if books || [r"\appdata\local\temp\", r"\program files\windowsapps\", r"\appdata\local\packages\", r"\programdata\packages\"].iter().any(|d| p.contains(d)) { return Says::Out; }
        match self.things[i].what {
            What::Task => Says::Out,
            What::Value if self.names(&self.text[i]).or_else(|| self.names(p)).is_some() => Says::Unsure("mentions it".into()),
            What::Value if self.names_shared(&self.text[i]) => Says::Unsure("mentions a folder more than one program uses".into()),
            What::Value if self.dir(parent_key(p)).is_none() => Says::Out,
            What::Value => self.outer(parent_key(p), places),
            _ => self.outer(p, places),
        }
    }
    /// New things nobody can place are only worth a word where programs put theirs, not deep inside another program's.
    fn outer(&self, p: &str, places: &[String]) -> Says {
        let mut top = p;
        while self.dir(parent(top)).is_some() { top = parent(top); }
        let up = parent(top);
        // In a folder or key that was there, only if that one is called like a program that came, or its maker.
        let kin = self.came.iter().any(|c| c.who.named(last(up)) || c.who.maker_named(last(up)));
        let near = match below(top) {
            Some((true, s)) => spot(top) != Spot::No || s.len() == 1,
            Some((false, s)) => spot(top) == Spot::Part || spot(top) == Spot::Named && (s.len() == 1 || kin),
            None if top.starts_with(r"\registry\") => spot(top) != Spot::No,
            // A single file in another program's folder is how that one saves what it had open.
            None => places.iter().any(|q| q == up) || kin && self.dir(top).is_some() && places.iter().any(|q| q == parent(up)),
        };
        if near { Says::Unsure("new in those minutes".into()) } else { Says::Out }
    }
}
const HOME: &str = "in its own folder";
fn parent_key(p: &str) -> &str { p.split('|').next().unwrap_or("") }
/// Where people keep their own things. Nothing there is ever certain by its name.
pub(super) fn personal(p: &str) -> bool {
    #[cfg(test)] let p = &super::stage::shown(p);
    let s: Vec<&str> = p.splitn(5, '\\').collect();
    s.len() >= 4 && s[1] == "users" && ["documents", "desktop", "saved games", "downloads", "pictures", "music", "videos"].contains(&s[3])
}

/// Is this a note of Windows' installer about a part of the package with this number?
fn notes(low: &str, code: &str) -> bool { low.contains(r"\installer\userdata\") && low.contains(r"\components\") && low.split_once('|').is_some_and(|(_, v)| v == code) }
/// Where Windows' installer says a part is: a file, or a key or value by Windows' own names. `note`: the note's own name.
fn part(t: &str, note: &str) -> Vec<String> {
    let b = t.as_bytes();
    if b.len() > 3 && b[0].is_ascii_digit() && b[1].is_ascii_digit() && b[2] == b':' {
        let r = t[3..].trim_start_matches('\\');
        // The account it was installed for stands in the note's name. For everyone it's Windows' own, S-1-5-18.
        let sid = note.split_once(r"\userdata\").and_then(|r| r.1.split('\\').next()).filter(|s| *s != "s-1-5-18");
        let roots: Vec<String> = match b[1] {
            b'0' => [Some(r"\registry\machine\software\classes\".to_string()), sid.map(|s| format!(r"\registry\user\{s}_classes\"))].into_iter().flatten().map(|x| x + r).collect(),
            b'1' => sid.map(|s| format!(r"\registry\user\{s}\{r}")).into_iter().collect(),
            b'2' => { let p = format!(r"\registry\machine\{r}"); vec![p.replacen(r"\software\", r"\software\wow6432node\", 1), p] }
            _ => vec![],
        };
        return roots.into_iter().flat_map(|r| match r.rfind('\\') { Some(i) if i + 1 < r.len() => vec![format!("{}|{}", &r[..i], &r[i + 1..])], _ => vec![r] }).collect();
    }
    // "C?" instead of "C:": Windows counts who else uses that file.
    if b.len() > 3 && b[0].is_ascii_alphabetic() && (b[1] == b':' || b[1] == b'?') && b[2] == b'\\' { return vec![format!("{}:{}", &t[..1], &t[2..]).trim_end_matches('\\').to_string()]; }
    vec![]
}
/// The folders a package put its files in, to know where it lives when it doesn't say. Only those that are `fine`, and
/// of those the outermost: a part can also lie right in "Program Files".
pub fn part_folders(things: &[Thing], code: &str, fine: impl Fn(&str) -> bool) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for t in things.iter().filter(|t| t.what == What::Value && !t.text.is_empty()) {
        let l = t.path.to_lowercase();
        // With a "\" at its end it's a folder itself.
        let itself = t.text.ends_with('\\');
        if notes(&l, code) { v.extend(part(&t.text.to_lowercase(), &l).iter().filter(|p| !p.starts_with(r"\registry\")).map(|p| if itself { p.as_str() } else { parent(p) }.to_string())); }
    }
    v.sort();
    v.dedup();
    v.retain(|d| fine(d));
    let all: HashSet<String> = v.iter().cloned().collect();
    v.retain(|d| { let mut p = parent(d); while !p.is_empty() { if all.contains(p) { return false; } p = parent(p); } true });
    v
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "rules_nasty.rs"]
mod nasty;
#[cfg(test)]
#[path = "rules_merge.rs"]
mod merge;
