// SPDX-License-Identifier: GPL-3.0-only

//! How much room a program takes on the drive. Counted, not believed: many programs tell Windows a wrong number or none.
use crate::{disk::{self, Dir}, From, Program};
use shimatsu_core::{here::folder, names::*};
use std::{collections::HashSet, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use windows_sys::Win32::UI::Shell::FOLDERID_LocalAppData;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub bytes: u64,
    pub files: u64,
    /// Folders Windows didn't let us look into. With any, it's "at least".
    pub shut: u64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Takes {
    /// The program's folder, and for a Store app also what it keeps.
    Counted(Size, Size),
    /// What the program told Windows. We don't know its folder.
    Says(u64),
    Unknown,
}
impl Takes { pub fn bytes(&self) -> u64 { match self { Takes::Counted(a, b) => a.bytes + b.bytes, Takes::Says(n) => *n, Takes::Unknown => 0 } } }

/// Everything in a folder, except the folders in `not` (in capitals). Links aren't followed, a file with two names counts once.
pub fn count(path: &[u16], not: &[Name], stop: &AtomicBool) -> Option<Size> {
    let top = disk::long(&show(path)).ok()?;
    let mut s = Size::default();
    let (mut seen, mut buf) = (HashSet::new(), vec![]);
    let mut todo = vec![(top[..top.len() - 1].to_vec(), true)];
    while let Some((p, first)) = todo.pop() {
        if stop.load(Relaxed) { return None; }
        let z: Name = p.iter().copied().chain([0]).collect();
        let Some(d) = Dir::open(&z, first) else { if first { return None; } s.shut += 1; continue };
        let Some(things) = d.list(&mut buf) else { s.shut += 1; continue };
        for t in things {
            if t.dir {
                let q = join(&p, &t.name);
                if !t.link && !not.contains(&up(&q[4..])) { todo.push((q, false)); }
            } else if !(d.1 && t.id != 0) || seen.insert(t.id) { s.bytes += t.takes; s.files += 1; }
        }
    }
    Some(s)
}

/// One program. `all` is the whole list: another program's folder inside this one isn't counted.
pub fn of(p: &Program, all: &[Program], stop: &AtomicBool) -> Takes {
    let says = p.claims.map_or(Takes::Unknown, Takes::Says);
    let Some(home) = p.home.as_ref() else { return says };
    let me = up(home);
    let not: Vec<Name> = all.iter().filter_map(|o| o.home.as_ref()).map(|h| up(h)).filter(|h| *h != me && within(h, &me)).collect();
    let Some(a) = count(home, &not, stop) else { return says };
    let b = match &p.from { From::Store(_, family) => folder(&FOLDERID_LocalAppData).and_then(|l| count(&join(&join(&l, &w("Packages")), &w(family)), &[], stop)), _ => None }.unwrap_or_default();
    // An empty folder says nothing: the program is somewhere else, or gone.
    if a.files == 0 && b.files == 0 && a.shut == 0 { return says; }
    Takes::Counted(a, b)
}
/// For a line like "13 programs, 19.6 GB": two entries for the same folder count once.
pub fn total<'a>(it: impl Iterator<Item = (&'a Program, &'a Takes)>) -> u64 {
    let mut seen = HashSet::new();
    it.filter(|(p, t)| !matches!(t, Takes::Counted(..)) || p.home.as_ref().is_none_or(|h| seen.insert(up(h)))).map(|(_, t)| t.bytes()).sum()
}
