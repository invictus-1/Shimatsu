// SPDX-License-Identifier: GPL-3.0-only

//! What was planned and what was done, written down before and after every step. Each entry has its length and a
//! checksum, so an entry the power cut in half is seen and left out.
use crate::{cut, files::{Size, Tag}, names::*, reg::{bytes, fnv, u16s}, Item, No, Res, State, What};
use std::{fs::OpenOptions, io::{Read, Seek, SeekFrom, Write}, os::windows::fs::OpenOptionsExt, path::Path};

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    /// `by`: the account that had this done.
    Begin { title: String, program: Option<Name>, time: u64, by: String, items: Vec<Item> },
    Going { n: usize, place: Name, size: Size, marks: u32, tag: Tag },
    Boxed { n: usize },
    Stays { n: usize, why: String },
    Returning { n: usize },
    Returned { n: usize },
    Erasing { n: usize },
    Erased { n: usize },
    Keep { yes: bool },
    /// Its time is nearly up, as seen at this moment.
    Soon { time: u64 },
    End,
}
use Entry::*;

struct Out(Vec<u8>);
impl Out {
    fn n(&mut self, v: u64) -> &mut Self { self.0.extend(v.to_le_bytes()); self }
    fn b(&mut self, v: &[u8]) -> &mut Self { self.n(v.len() as u64); self.0.extend(v); self }
    fn w(&mut self, v: &[u16]) -> &mut Self { self.b(&bytes(v)) }
}
struct In<'a>(&'a [u8]);
impl<'a> In<'a> {
    fn n(&mut self) -> Option<u64> { let (a, r) = self.0.split_at_checked(8)?; self.0 = r; Some(u64::from_le_bytes(a.try_into().ok()?)) }
    fn i(&mut self) -> Option<usize> { usize::try_from(self.n()?).ok() }
    fn b(&mut self) -> Option<&'a [u8]> { let l = self.i()?; let (a, r) = self.0.split_at_checked(l)?; self.0 = r; Some(a) }
    fn w(&mut self) -> Option<Name> { Some(u16s(self.b()?)) }
    fn s(&mut self) -> Option<String> { String::from_utf8(self.b()?.to_vec()).ok() }
}

impl Entry {
    fn pack(&self) -> Vec<u8> {
        let mut o = Out(vec![]);
        match self {
            Begin { title, program, time, by, items } => {
                o.n(1).b(title.as_bytes()).n(program.is_some() as u64).w(program.as_deref().unwrap_or(&[])).n(*time).b(by.as_bytes()).n(items.len() as u64);
                for i in items {
                    let (kind, a, b): (u64, &[u16], &[u16]) = match &i.what { What::File(p) => (0, p, &[]), What::Key(k) => (1, k, &[]), What::Value(k, v) => (2, k, v), What::Service(n) => (3, n, &[]), What::Task(p) => (4, p, &[]) };
                    o.n(kind).w(a).w(b).n(i.by_hand as u64).b(i.note.as_bytes());
                }
            }
            Going { n, place, size, marks, tag } => { o.n(2).n(*n as u64).w(place).n(size.things).n(size.bytes).n(*marks as u64).n(tag.drive as u64).n(tag.id); }
            Boxed { n } => { o.n(3).n(*n as u64); }
            Stays { n, why } => { o.n(4).n(*n as u64).b(why.as_bytes()); }
            Returning { n } => { o.n(5).n(*n as u64); }
            Returned { n } => { o.n(6).n(*n as u64); }
            Erasing { n } => { o.n(7).n(*n as u64); }
            Erased { n } => { o.n(8).n(*n as u64); }
            Keep { yes } => { o.n(9).n(*yes as u64); }
            End => { o.n(10); }
            Soon { time } => { o.n(11).n(*time); }
        }
        o.0
    }
    fn unpack(b: &[u8]) -> Option<Entry> {
        let mut i = In(b);
        Some(match i.n()? {
            1 => {
                let title = i.s()?;
                let has = i.n()? == 1;
                let program = Some(i.w()?).filter(|_| has);
                let (time, by, count) = (i.n()?, i.s()?, i.n()?);
                let mut items = vec![];
                for _ in 0..count {
                    let (kind, a, b) = (i.n()?, i.w()?, i.w()?);
                    items.push(Item::new(match kind { 0 => What::File(a), 1 => What::Key(a), 2 => What::Value(a, b), 3 => What::Service(a), 4 => What::Task(a), _ => return None }, i.n()? == 1, &i.s()?));
                }
                Begin { title, program, time, by, items }
            }
            2 => Going { n: i.i()?, place: i.w()?, size: Size { things: i.n()?, bytes: i.n()? }, marks: i.n()? as u32, tag: Tag { drive: i.n()? as u32, id: i.n()? } },
            3 => Boxed { n: i.i()? },
            4 => Stays { n: i.i()?, why: i.s()? },
            5 => Returning { n: i.i()? },
            6 => Returned { n: i.i()? },
            7 => Erasing { n: i.i()? },
            8 => Erased { n: i.i()? },
            9 => Keep { yes: i.n()? == 1 },
            10 => End,
            11 => Soon { time: i.n()? },
            _ => return None,
        })
    }
}

pub struct Journal {
    file: std::fs::File,
    /// How much of it is whole.
    len: u64,
    /// Something half-written is at the end and wouldn't go away.
    broken: bool,
}
impl Journal {
    /// Opens it, reads what is whole, and cuts off what isn't.
    pub fn open(path: &Path) -> Res<(Journal, Vec<Entry>)> {
        const WRITE_THROUGH: u32 = 0x8000_0000;
        let mut f = OpenOptions::new().read(true).write(true).create(true).truncate(false).custom_flags(WRITE_THROUGH).open(path)?;
        let (mut b, mut good, mut out) = (vec![], 0usize, vec![]);
        f.read_to_end(&mut b)?;
        loop {
            let Some(head) = b.get(good..good + 16) else { break };
            let (len, sum) = (u64::from_le_bytes(head[..8].try_into().unwrap()), u64::from_le_bytes(head[8..].try_into().unwrap()));
            let Some(end) = usize::try_from(len).ok().and_then(|l| (good + 16).checked_add(l)) else { break };
            let Some(body) = b.get(good + 16..end) else { break };
            if fnv(body) != sum { break; }
            // Whole, but not something we know: a newer Shimatsu wrote it. Then nothing here is touched.
            let Some(e) = Entry::unpack(body) else { return Err(No::Newer) };
            out.push(e);
            good = end;
        }
        if good < b.len() {
            // Usually half an entry from a power cut. In case it's more than that, the whole of it is kept beside it.
            let copy = path.with_extension("damaged");
            if !copy.exists() { std::fs::write(copy, &b)?; }
            f.set_len(good as u64)?; f.sync_all()?; }
        f.seek(SeekFrom::Start(good as u64))?;
        Ok((Journal { file: f, len: good as u64, broken: false }, out))
    }
    /// Writes one entry, and comes back only when it's really on the disk.
    pub fn add(&mut self, e: &Entry) -> Res<()> { self.add_all(std::slice::from_ref(e)) }
    /// Several entries in one write, and back only when all of them are on the disk. A power cut in between leaves
    /// whole entries and half of one, and the half is cut off when it's opened again, as with one.
    pub fn add_all(&mut self, es: &[Entry]) -> Res<()> {
        if es.is_empty() { return Ok(()); }
        let mut b = vec![];
        for e in es {
            let body = e.pack();
            b.extend((body.len() as u64).to_le_bytes());
            b.extend(fnv(&body).to_le_bytes());
            b.extend(body);
        }
        cut::here();
        if self.broken { self.back()?; }
        if let Err(e) = self.write(&b) {
            // A full drive, usually. Whatever came after half an entry would never be read, so the half has to go.
            self.broken = true;
            let _ = self.back();
            return Err(e.into());
        }
        self.len += b.len() as u64;
        cut::here();
        Ok(())
    }
    fn write(&mut self, b: &[u8]) -> std::io::Result<()> {
        let half = if cfg!(feature = "cut") { b.len() / 2 } else { 0 };
        self.file.write_all(&b[..half])?;
        cut::here();
        self.file.write_all(&b[half..])?;
        self.file.sync_all()
    }
    fn back(&mut self) -> std::io::Result<()> {
        self.file.set_len(self.len)?;
        self.file.seek(SeekFrom::Start(self.len))?;
        self.file.sync_all()?;
        self.broken = false;
        Ok(())
    }
}

/// What a journal says about the job itself.
#[derive(Default)]
pub struct Told { pub keep: bool, pub ended: bool, pub soon: Option<u64> }
/// Where every thing stands after these entries.
pub fn replay(items: &mut [Item], entries: &[Entry]) -> Told {
    let mut told = Told::default();
    for e in entries {
        let (n, s) = match e {
            Begin { .. } => continue,
            Keep { yes } => { told.keep = *yes; told.soon = None; continue }
            End => { told.ended = true; continue }
            Soon { time } => { told.soon = Some(*time); continue }
            Going { n, place, size, marks, tag } => { if let Some(i) = items.get_mut(*n) { i.place = place.clone(); i.size = *size; i.marks = *marks; i.tag = *tag; } (n, State::Going) }
            Boxed { n } => (n, State::Boxed),
            Stays { n, why } => (n, State::Stays(why.clone())),
            Returning { n } => (n, State::Returning),
            Returned { n } => (n, State::Returned),
            Erasing { n } => (n, State::Erasing),
            Erased { n } => (n, State::Erased),
        };
        if let Some(i) = items.get_mut(*n) { i.state = s; }
    }
    told
}

impl From<std::io::Error> for No { fn from(e: std::io::Error) -> No { match e.kind() { std::io::ErrorKind::PermissionDenied => No::Denied, std::io::ErrorKind::StorageFull => No::Full, _ => No::Failed(e.to_string()) } } }
