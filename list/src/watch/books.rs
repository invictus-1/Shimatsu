// SPDX-License-Identifier: GPL-3.0-only

//! The registry as it was at the last look: fingerprints of the names, nothing of what they say. Windows tells when a
//! key last changed, so only those are read again. Kept on disk with Windows' list of programs and of tasks.
use super::{always::{calm, folder, SECOND}, esc, photo::{self, What}, put, unesc};
use shimatsu_core::{names::*, reg::{Key, Rights}};
use std::{collections::HashSet, sync::{Condvar, Mutex}};

const READ: Rights = Rights { admin: false };
const PRIME: u64 = 0x100000001b3;
const START: u64 = 0xcbf29ce484222325;

/// Fingerprints go on from the key above, so no name has to be put together for a million of them.
fn on(mut h: u64, name: &[u16]) -> u64 {
    for &c in name {
        if c < 128 { h = (h ^ (c as u8).to_ascii_lowercase() as u64).wrapping_mul(PRIME); }
        // Half of a letter outside the first plane has no capital, but says which one it is.
        else if (0xd800..0xe000).contains(&c) { h = (h ^ c as u64).wrapping_mul(PRIME); }
        else { for b in String::from_utf16_lossy(&[c]).to_lowercase().bytes() { h = (h ^ b as u64).wrapping_mul(PRIME); } }
    }
    h
}
/// A value: half its key's fingerprint, half its own, so all of a key's values lie together.
fn value(key: u64, name: &[u16]) -> u64 { (key >> 32 << 32) | (on(START ^ 0x5a, name) >> 32) }

#[derive(Default, Clone)]
pub struct Books {
    pub time: u64,
    /// Windows' list of programs, with their versions.
    pub programs: Vec<(String, String)>,
    pub tasks: Vec<String>,
    keys: Vec<u64>,
    values: Vec<u64>,
}
/// Something in the registry that wasn't there before, with what it says if that is text.
#[derive(Clone, Debug)]
pub struct New { pub what: What, pub path: String, pub when: u64, pub mark: u64, pub text: String }

const HEAD: &[u8; 8] = b"SHIMALW2";
impl Books {
    pub fn size(&self) -> usize { self.keys.len() + self.values.len() }
    pub fn load() -> Option<Books> {
        Books::from(&std::fs::read(folder().join("before.bin")).ok()?)
    }
    /// Only Windows' list of programs, as it was. `None` if there are no books, or damaged ones.
    pub fn marks() -> Option<Vec<(String, String)>> { Books::load().map(|b| b.programs) }
    /// As it was, with these programs and tasks: when another setup began while looking, its first traces must stay new.
    pub fn with(self, programs: Vec<(String, String)>, tasks: Vec<String>) -> Books { Books { programs, tasks, ..self } }
    pub(super) fn from(b: &[u8]) -> Option<Books> {
        let u = |i: usize| b.get(i..i.checked_add(8)?).map(|b| u64::from_le_bytes(b.try_into().unwrap()));
        let end = b.len().checked_sub(8)?;
        if b.get(..8)? != HEAD || u(end)? != photo::fnv(&b[..end]) { return None; }
        let (text, keys) = (u(16)? as usize, u(24)? as usize);
        let mut r = Books { time: u(8)?, ..Books::default() };
        for l in std::str::from_utf8(b.get(32..32usize.checked_add(text)?)?).ok()?.lines() {
            match l.split_once('\t') { Some(("", t)) => r.tasks.push(unesc(t)), Some((k, v)) => r.programs.push((unesc(k), unesc(v))), None => {} }
        }
        r.keys = b.get(32 + text..end)?.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
        if keys > r.keys.len() { return None; }
        r.values = r.keys.split_off(keys);
        r.keys.shrink_to_fit();
        Some(r)
    }
    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut text: String = self.programs.iter().map(|(k, v)| format!("{}\t{}\n", esc(k), esc(v))).collect();
        for t in &self.tasks { text += &format!("\t{}\n", esc(t)); }
        let mut b = Vec::with_capacity(self.size() * 8 + text.len() + 48);
        b.extend(HEAD);
        for n in [self.time, text.len() as u64, self.keys.len() as u64] { b.extend(n.to_le_bytes()); }
        b.extend(text.as_bytes());
        for p in self.keys.iter().chain(&self.values) { b.extend(p.to_le_bytes()); }
        let sum = photo::fnv(&b);
        b.extend(sum.to_le_bytes());
        b
    }
    pub fn save(&self) -> std::io::Result<u64> { let b = self.bytes(); put(&folder().join("before.bin"), &b)?; Ok(b.len() as u64) }
}

struct Job { path: Name, print: u64, when: u64, kids: bool }
#[derive(Default)]
struct Found { keys: Vec<u64>, values: Vec<u64>, touched: HashSet<u64>, new: Vec<New>, opened: usize, seen: usize }

/// Where programs write to, and what isn't gone into: Windows' own books, which the rules leave out anyway. Of those only
/// the places where a program has its entries. In small letters, by Windows' own names.
pub fn places(sid: &str) -> (Vec<String>, HashSet<Name>) {
    let (lm, cu, cl) = (r"\registry\machine\software".to_string(), format!(r"\registry\user\{}\software", sid.to_lowercase()), format!(r"\registry\user\{}_classes", sid.to_lowercase()));
    let mut roots = photo::keys(sid);
    let mut skip = vec![format!(r"{lm}\classes\installer"), format!(r"{lm}\classes\local settings"), format!(r"{cl}\local settings")];
    for s in [lm.clone(), format!(r"{lm}\wow6432node"), cu.clone()] {
        skip.push(format!(r"{s}\microsoft"));
        for p in ["uninstall", "app paths", "run", "runonce", "shareddlls", "shell extensions", "applicationassociationtoasts", r"explorer\startupapproved", r"explorer\fileexts"] { roots.push(format!(r"{s}\microsoft\windows\currentversion\{p}")); }
    }
    // What Windows' installer wrote down for each part of a package.
    for who in ["s-1-5-18".to_string(), sid.to_lowercase()] { roots.push(format!(r"{lm}\microsoft\windows\currentversion\installer\userdata\{who}\components")); }
    (roots, skip.iter().map(|s| w(s)).collect())
}

/// How much was read, for the tests.
#[derive(Debug, Default)]
pub struct Work { pub keys: usize, pub opened: usize, pub touched: usize }

/// Looks at the registry. With the books from before: opens only what changed or has more keys in it, and says what is new.
/// `time` goes into the new books: take it before looking, so what changes meanwhile is read again the next time.
pub fn look((roots, skip): (Vec<String>, HashSet<Name>), before: Option<&Books>, time: u64, hands: usize) -> (Books, Vec<New>, Work) {
    let first: Vec<Job> = roots.into_iter().map(|r| { let n = w(&r); Job { print: on(START, &n), path: n, when: u64::MAX, kids: true } }).collect();
    let todo = Mutex::new((first, 0usize));
    let more = Condvar::new();
    let mut all = std::thread::scope(|s| {
        let hands: Vec<_> = (0..hands.max(1)).map(|_| s.spawn(|| {
            calm();
            let (mut out, mut mine, mut room) = (Found::default(), Vec::<Job>::new(), vec![0u64; 128]);
            loop {
                let mut g = todo.lock().unwrap();
                let job = loop {
                    if let Some(j) = g.0.pop() { g.1 += 1; break j; }
                    if g.1 == 0 { more.notify_all(); return out; }
                    g = more.wait(g).unwrap();
                };
                drop(g);
                mine.push(job);
                // Goes on with its own, and gives some away when it has many.
                while let Some(j) = mine.pop() {
                    key(j, before, &skip, &mut room, &mut mine, &mut out);
                    if mine.len() > 64 { let mut g = todo.lock().unwrap(); if g.0.len() < 64 { let half = mine.len() / 2; g.0.extend(mine.drain(..half)); more.notify_all(); } }
                }
                todo.lock().unwrap().1 -= 1;
                more.notify_all();
            }
        })).collect();
        let mut all = Found::default();
        for h in hands { let f = h.join().unwrap(); all.keys.extend(f.keys); all.values.extend(f.values); all.touched.extend(f.touched); all.new.extend(f.new); all.opened += f.opened; all.seen += f.seen; }
        all
    });
    all.keys.sort_unstable();
    all.keys.dedup();
    if let Some(b) = before {
        // A key that didn't change still has the values it had. One that is gone takes its values with it.
        let mut i = 0;
        for v in &b.values {
            let k = v >> 32;
            while i < all.keys.len() && all.keys[i] >> 32 < k { i += 1; }
            // Two keys can share this half. Then the one that wasn't read again keeps what it had.
            if all.keys[i..].iter().take_while(|p| *p >> 32 == k).any(|p| !all.touched.contains(p)) { all.values.push(*v); }
        }
    }
    all.values.sort_unstable();
    all.values.dedup();
    all.keys.shrink_to_fit();
    all.values.shrink_to_fit();
    let work = Work { keys: all.seen, opened: all.opened, touched: all.touched.len() };
    (Books { time, keys: all.keys, values: all.values, ..Books::default() }, all.new, work)
}
fn key(j: Job, before: Option<&Books>, skip: &HashSet<Name>, room: &mut Vec<u64>, next: &mut Vec<Job>, out: &mut Found) {
    out.seen += 1;
    out.keys.push(j.print);
    let was = before.is_none_or(|b| b.keys.binary_search(&j.print).is_ok());
    // A minute to spare: what changed while the last look was running counts as changed since.
    let touched = !was || before.is_none_or(|b| j.when >= b.time.saturating_sub(60 * SECOND));
    if !touched && !j.kids { return; }
    out.opened += 1;
    if !was { out.new.push(New { what: What::Key, path: show(&j.path), when: j.when, mark: 0, text: String::new() }); }
    // Some only administrators may read. They still count as there.
    let Ok(k) = Key::open(None, &j.path, READ, false) else { return };
    if touched {
        out.touched.insert(j.print);
        let mut fresh: HashSet<Name> = HashSet::new();
        for n in k.value_names().unwrap_or_default() {
            let p = value(j.print, &n);
            out.values.push(p);
            if before.is_some_and(|b| !was || b.values.binary_search(&p).is_err()) { fresh.insert(n); }
        }
        if !fresh.is_empty() {
            let path = show(&j.path);
            for v in k.values().unwrap_or_default().into_iter().filter(|v| fresh.contains(&v.name)) {
                let text = if matches!(v.kind, 1 | 2 | 7) && v.data.len() < 16384 { show(&shimatsu_core::reg::u16s(&v.data)).trim_end_matches('\0').replace('\0', " ") } else { String::new() };
                out.new.push(New { what: What::Value, path: format!("{path}|{}", show(&v.name)), when: j.when, mark: photo::value_mark(v.kind, &v.data), text: if text.contains('%') { shimatsu_core::here::expand(&text) } else { text } });
            }
        }
    }
    if !j.kids { return; }
    let up = on(j.print, &[b'\\' as u16]);
    // Only near the top is there something to pass by.
    let near = j.path.iter().filter(|&&c| c == b'\\' as u16).count() < 6;
    k.each_child(room, |n, when, kids| {
        let path = join(&j.path, n);
        if near && skip.contains(&w(&show(&path).to_lowercase())) { return; }
        next.push(Job { path, print: on(up, n), when, kids });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_itself_and_notices_damage() {
        let b = Books { time: 7, programs: vec![("k".into(), "1.0".into())], tasks: vec![r"\Lantern".into()], keys: vec![1, 2, 3], values: vec![9, 10] };
        let t = b.bytes();
        let r = Books::from(&t).unwrap();
        assert_eq!((r.time, r.programs, r.tasks, r.keys, r.values), (7, b.programs.clone(), b.tasks.clone(), vec![1, 2, 3], vec![9, 10]));
        for i in 0..t.len() { let mut d = t.clone(); d[i] ^= 4; assert!(Books::from(&d).is_none(), "{i}"); }
        for i in 0..t.len() { assert!(Books::from(&t[..i]).is_none()); }
    }
    #[test]
    fn names_are_the_same_in_small_and_capital_letters() {
        assert_eq!(on(START, &w(r"\REGISTRY\Software\ÄKARI")), on(on(START, &w(r"\registry\software")), &w(r"\äkari")));
        assert_ne!(value(on(START, &w("a")), &w("b")), value(on(START, &w("ab")), &w("")));
    }
    /// a key's name may hold a line end or a tab. Then the books never match Windows' list again.
    #[test]
    fn odd_names_survive() {
        for k in ["a\nb", "a\tb", "a\r"] {
            let b = Books { programs: vec![(k.into(), "1.0".into())], tasks: vec!["\\x\ny".into()], ..Books::default() };
            let r = Books::from(&b.bytes()).unwrap();
            assert_eq!((r.programs, r.tasks), (b.programs, b.tasks));
        }
    }
    #[test]
    fn names_outside_the_first_plane_differ() { assert_ne!(on(START, &w("\u{1F600}")), on(START, &w("\u{1F601}"))); }
}
