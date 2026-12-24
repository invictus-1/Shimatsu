// SPDX-License-Identifier: GPL-3.0-only

//! The box. Removing is moving something in here, undo is moving it back.
use crate::{cut, files::{self, Open, Size, Tag, ADMINS}, journal::{replay, Entry, Journal}, names::*, reg::{self, Node, Rights, Value}, rules::runs_windows, sched, Item, No, Res, State, What, World};
use std::{fs, os::windows::{ffi::OsStringExt, fs::OpenOptionsExt}, path::PathBuf};

/// What to do if something new is where the old thing should go back.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Clash {
    /// Leave both as they are and say so.
    Ask,
    /// The new thing goes into the box, the old one back. Nothing is lost either way.
    Swap,
}

pub struct Job {
    pub id: String,
    pub title: String,
    /// The program's entry in Windows' list of programs.
    pub program: Option<Name>,
    /// Seconds since 1970.
    pub time: u64,
    /// Not thrown out after 30 days.
    pub keep: bool,
    /// The account that had this done, and when its time was first seen to be nearly up.
    pub by: String,
    soon: Option<u64>,
    pub items: Vec<Item>,
    journal: Journal,
}
impl Job {
    pub fn boxed(&self) -> impl Iterator<Item = (usize, &Item)> { self.items.iter().enumerate().filter(|(_, i)| i.state == State::Boxed) }
    pub fn size(&self) -> u64 { self.boxed().map(|(_, i)| i.size.bytes).sum() }
    /// Written down first, then done. If it can't be written, it isn't done.
    fn note(&mut self, e: Entry) -> Res<()> { self.journal.add(&e)?; replay(&mut self.items, &[e]); Ok(()) }
    /// The same for several, written in one go.
    fn note_all(&mut self, es: Vec<Entry>) -> Res<()> { self.journal.add_all(&es)?; replay(&mut self.items, &es); Ok(()) }
    /// Something that has happened. If there's no room to write it down, it's still true, and the next start finds out by looking.
    fn done(&mut self, e: Entry) { let _ = self.journal.add(&e); replay(&mut self.items, &[e]); }
}

pub struct Vault {
    home: Name,
    r: Rights,
    look: Box<dyn Fn() -> Res<World>>,
    pub jobs: Vec<Job>,
    /// Jobs a power cut interrupted, put right when the box was opened.
    pub interrupted: Vec<String>,
    /// Folders in the box without a journal. Never deleted, so nothing in them is lost.
    pub lost: Vec<String>,
    /// Whose things go in here: in the helper, the person at the window, whoever lent the rights.
    pub who: String,
    _lock: fs::File,
}

/// Beside a startup entry, service or task: the program it starts was already missing when it went into the box.
const DEAD: u32 = 2;
pub(crate) fn disk(p: &[u16]) -> PathBuf { let mut v = w(r"\\?\"); v.extend(p); std::ffi::OsString::from_wide(&v).into() }
/// How a job that only saved things begins its title.
/// What a job is called that holds something newer, which had to go when undo put the older one back.
pub const MADE_WAY: &str = "Made way for ";
pub const SAVED: &str = "SAVED ";
fn num(n: usize) -> Name { w(&n.to_string()) }
const MAGIC: &[u8] = b"Shimatsu registry 1\n";

/// Writes a file and comes back only when it's on the disk.
fn put(p: PathBuf, b: &[u8]) -> Res<()> { let f = put_open(p, b)?; f.sync_all()?; Ok(()) }
/// Written, but not yet forced onto the disk: the caller does that, for many at once.
fn put_open(p: PathBuf, b: &[u8]) -> Res<fs::File> { use std::io::Write; let mut f = fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(p)?; f.write_all(b)?; Ok(f) }
/// Forces all of these onto the disk. Waiting for one after the other is what takes the time; Windows can write many at once.
fn sync_together(files: &[&fs::File]) -> Vec<Res<()>> {
    let chunk = files.len().div_ceil(8).max(1);
    std::thread::scope(|s| {
        let hs: Vec<_> = files.chunks(chunk).map(|c| s.spawn(move || c.iter().map(|f| f.sync_all().map_err(No::from)).collect::<Vec<_>>())).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    })
}
fn read_node(path: &[u16], value: Option<&[u16]>, r: Rights) -> Res<Node> {
    match value { None => Node::read(None, path, r), Some(v) => value_node(path, v, r) }
}
/// The same thing as a normal `.reg` file, for whoever has to do without Shimatsu.
fn reg_file(node: &Node) -> Vec<u8> {
    let mut s = String::from("\u{feff}Windows Registry Editor Version 5.00\r\n");
    let mut lost = vec![];
    node.reg_file(&reg::known(&node.name), &mut s, &mut lost);
    // Notes must not be able to end their line and become something else.
    for l in lost { s.push_str(&format!("; Only in Shimatsu's own backup: {}\r\n", l.replace(|c: char| c.is_control(), "?"))); }
    reg::bytes(&w(&s))
}
fn store_node(node: &Node) -> Vec<u8> {
    let mut body = vec![];
    node.pack(&mut body);
    let mut b = MAGIC.to_vec();
    b.extend((body.len() as u64).to_le_bytes());
    b.extend(reg::fnv(&body).to_le_bytes());
    b.extend(body);
    b
}
fn load_node(p: PathBuf) -> Res<Node> { node_from(&fs::read(p)?) }
fn node_from(b: &[u8]) -> Res<Node> {
    let b = b.strip_prefix(MAGIC).ok_or(No::Damaged)?;
    let (head, mut body) = b.split_at_checked(16).ok_or(No::Damaged)?;
    if head[..8] != (body.len() as u64).to_le_bytes() || head[8..] != reg::fnv(body).to_le_bytes() { return Err(No::Damaged); }
    Node::unpack(&mut body).map_err(|_| No::Damaged)
}

impl Vault {
    /// Opens the box in `home` and puts right what a power cut left open.
    /// `look` finds out what may be touched. It's asked again before every removal, since programs come and go.
    pub fn open(home: &[u16], admin: bool, look: Box<dyn Fn() -> Res<World>>) -> Res<Vault> {
        // Started as administrator, what the account's own programs may have left in its box would get those rights too.
        if !admin && reg::raised() && !cfg!(feature = "cut") { return Err(No::Raised); }
        if admin {
            reg::take_privileges();
            // Only administrators may change this box. Otherwise any program could leave something in it for us to put somewhere.
            // Nobody else may look either: settings can hold passwords.
            own_box(home)?;
        } else { files::walk(home, true)?; }
        let lock = fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(disk(&join(home, &w("lock")))).map_err(|e| match e.raw_os_error() { Some(32) => No::OtherWindow, Some(5) => No::Denied, e => No::Failed(format!("Windows error {}", e.unwrap_or(0))) })?;
        let mut v = Vault { home: home.to_vec(), r: Rights { admin }, look, jobs: vec![], interrupted: vec![], lost: vec![], who: reg::my_sid(), _lock: lock };
        let mut ids: Vec<Name> = files::walk_own(home, false)?.list()?.into_iter().filter(|(_, a, _)| a.dir() && !a.link()).map(|e| e.0).collect();
        ids.sort();
        for id in ids {
            match v.load(&id) {
                Ok(Some((job, ended))) => {
                    v.jobs.push(job);
                    let open = v.jobs.len() - 1;
                    if !ended || v.jobs[open].items.iter().any(|i| matches!(i.state, State::Waiting | State::Going | State::Returning | State::Erasing)) { v.recover(open, ended); }
                }
                // Something is wrong with this one, or it's from a newer version. It stays as it is, and the others still open.
                Err(_) => v.lost.push(show(&id)),
                Ok(None) => {
                    // A job that never got going has nothing in it. Anything else is kept and shown.
                    let full = files::walk_own(&join(home, &id), false)?.list()?.iter().any(|(n, a, _)| a.dir() || show(n).ends_with(".key"));
                    if full { v.lost.push(show(&id)); } else { files::erase(&files::walk_own(home, false)?, home, &id)?; }
                }
            }
        }
        Ok(v)
    }

    fn load(&self, id: &[u16]) -> Res<Option<(Job, bool)>> {
        let path = disk(&join(&join(&self.home, id), &w("journal")));
        if !path.try_exists()? { return Ok(None); }
        let (journal, entries) = Journal::open(&path)?;
        if self.r.admin { files::still_own(&join(&self.home, id), &ADMINS)?; }
        let Some(Entry::Begin { title, program, time, by, items }) = entries.first().cloned() else { return Err(No::Damaged) };
        let mut job = Job { id: show(id), title, program, time, keep: false, by, soon: None, items, journal };
        let told = replay(&mut job.items, &entries);
        (job.keep, job.soon) = (told.keep, told.soon);
        Ok(Some((job, told.ended)))
    }

    fn recover(&mut self, j: usize, ended: bool) {
        self.interrupted.push(self.jobs[j].id.clone());
        let mut all = true;
        let world = (self.look)();
        let program = self.jobs[j].program.clone();
        for n in 0..self.jobs[j].items.len() {
            let item = self.jobs[j].items[n].clone();
            // A journal is only a file. Whatever it says, nothing goes where the rules wouldn't let it go.
            if matches!(item.state, State::Going | State::Returning | State::Erasing) {
                let fine = world.as_ref().map_err(|e| e.clone()).and_then(|t| self.allowed(t, &item.what, true, program.as_deref(), true)).and_then(|_| if matches!(item.what, What::File(_)) { self.job_folder(j, n).map(|_| ()) } else { Ok(()) });
                if fine.is_err() { all = false; continue; }
            }
            let next = match (&item.state, &item.what) {
                (State::Waiting, _) if self.found(j, n) => Ok(Entry::Boxed { n }),
                (State::Waiting, _) => Ok(Entry::Stays { n, why: "The PC went off before this was done.".into() }),
                (State::Going | State::Returning, What::File(p)) if !same_drive(p, item.tag) => Err(No::Unplugged),
                // In neither place: perhaps another USB stick has that letter now. It stays open.
                (State::Going | State::Returning, What::File(p)) if !files::there(&item.place).unwrap_or(true) && !files::there(p).unwrap_or(true) => Err(No::Gone),
                (State::Going, What::File(_)) => files::there(&item.place).map(|t| if t { if let Ok(h) = files::open_to_move(&item.place) { h.mark(item.marks); } Entry::Boxed { n } } else { Entry::Stays { n, why: "The PC went off before this was done.".into() } }),
                (State::Returning, What::File(p)) => files::there(&item.place).map(|t| if t { Entry::Boxed { n } } else { if let Ok(h) = files::open_to_move(p) { h.mark(item.marks); } Entry::Returned { n } }),
                // Windows removes these in one step: either it happened or it didn't.
                (State::Going, What::Service(s)) => sched::service_there(s).map(|t| if t { Entry::Stays { n, why: "The PC went off before this was done.".into() } } else { Entry::Boxed { n } }),
                (State::Going, What::Task(p)) => sched::task_there(p).map(|t| if t { Entry::Stays { n, why: "The PC went off before this was done.".into() } } else { Entry::Boxed { n } }),
                // Half a key is no use to anyone. The backup was complete before the first entry went, so all of it goes back.
                (State::Going, _) => self.give_back(j, n).map(|_| Entry::Stays { n, why: "The PC went off before this was done.".into() }),
                // Something else was written there since. Then it isn't mixed with that: it waits in the box.
                (State::Returning, What::Key(k)) if matches!(Node::read(None, k, self.r), Ok(now) if !load_node(self.saved(j, n, "key")).is_ok_and(|node| now.part_of(&node, true))) => Ok(Entry::Boxed { n }),
                (State::Returning, _) => match self.give_back(j, n) { Err(No::Denied | No::NeedsAdmin) => Ok(Entry::Boxed { n }), r => r.map(|_| Entry::Returned { n }) },
                (State::Erasing, _) => self.throw(j, n).map(|_| Entry::Erased { n }),
                _ => continue,
            };
            // What can't be put right now stays open, and is tried again next time.
            all &= next.and_then(|e| self.jobs[j].note(e)).is_ok();
        }
        if all && !ended { let _ = self.jobs[j].note(Entry::End); }
    }

    /// The journal says nothing about this one, perhaps because it was damaged. Is it in the box all the same?
    fn found(&mut self, j: usize, n: usize) -> bool {
        let item = self.jobs[j].items[n].clone();
        let (place, size, marks, tag) = match &item.what {
            What::File(p) => {
                let Ok((shelf, name)) = self.shelf(&p[..2], &self.jobs[j].id).and_then(|s| Ok((s.1, parent(p)?.1))) else { return false };
                let place = join(&join(&shelf, &num(n)), name);
                let Ok(h) = files::open_to_move(&place) else { return false };
                { let tag = h.tag(); (place, h.measure().unwrap_or_default(), h.about().map_or(0, |a| a.attrs), tag) }
            }
            // Only if it's gone from the registry. Saved and not yet removed means it never left.
            What::Key(k) => if load_node(self.saved(j, n, "key")).is_ok() && matches!(reg::open_at(k, self.r, false), Err(No::Gone)) { (vec![], Size::default(), 0, Tag::default()) } else { return false },
            What::Service(s) => if load_node(self.saved(j, n, "key")).is_ok() && matches!(sched::service_there(s), Ok(false)) { (vec![], Size::default(), 0, Tag::default()) } else { return false },
            What::Task(p) => if load_node(self.saved(j, n, "key")).is_ok() && matches!(sched::task_there(p), Ok(false)) { (vec![], Size::default(), 0, Tag::default()) } else { return false },
            What::Value(k, v) => {
                let gone = match reg::open_at(k, self.r, false) { Err(No::Gone) => true, k => k.and_then(|k| k.values()).is_ok_and(|l| !l.iter().any(|x| x.name == *v)) };
                if load_node(self.saved(j, n, "key")).is_ok() && gone { (vec![], Size::default(), 0, Tag::default()) } else { return false }
            }
        };
        self.jobs[j].note(Entry::Going { n, place, size, marks, tag }).is_ok()
    }

    fn folder(&self, id: &str) -> Name { join(&self.home, &w(id)) }
    fn saved(&self, j: usize, n: usize, ext: &str) -> PathBuf { disk(&join(&self.folder(&self.jobs[j].id), &w(&format!("{n}.{ext}")))) }

    /// Where things from this drive go. Always the same drive, so moving is one step and nothing is ever copied.
    fn shelf(&self, drive: &[u16], id: &str) -> Res<(Name, Name)> {
        if up(drive) == up(&self.home[..2]) { return Ok((self.home.clone(), self.folder(id))); }
        let sid = reg::my_sid();
        let (top, owner) = if self.r.admin { ("Shimatsu box (administrator)", "BA") } else { ("Shimatsu box", sid.as_str()) };
        let top = join(drive, &w(top));
        let mine = join(&top, &w(&sid));
        if self.r.admin { for p in [&top, &mine] { files::own_folder(p, CLOSED, &ADMINS)?; } } else {
            files::walk(&top, true)?;
            files::own_folder(&mine, &format!("O:{owner}D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;{sid})"), &[&sid, ADMINS[0], ADMINS[1]])?;
        }
        let folder = join(&mine, &w(id));
        Ok((mine, folder))
    }

    /// The folder a job has for its things on the drive one of them is on, from where that one is. Anything that isn't
    /// where a box of ours puts it is refused.
    fn job_folder(&self, j: usize, n: usize) -> Res<Name> {
        let (item, id) = (&self.jobs[j].items[n], &self.jobs[j].id);
        let What::File(p) = &item.what else { return Err(No::Damaged) };
        let (shelf, name) = parent(&item.place)?;
        let (folder, number) = parent(shelf)?;
        let (top, own) = parent(folder)?;
        let here = up(top) == up(&self.home) || {
            let t = split(top)?;
            t.len() == 3 && up(t[1]) == up(&w(if self.r.admin { "Shimatsu box (administrator)" } else { "Shimatsu box" })) && t[2].starts_with(&w("S-1-"))
        };
        if here && own == w(id) && number == num(n) && up(name) == up(parent(p)?.1) && up(&item.place[..2]) == up(&p[..2]) { Ok(folder.to_vec()) } else { Err(No::Damaged) }
    }

    /// Would this be allowed? Asked again, the same way, right before it happens.
    pub fn check(&self, what: &What, by_hand: bool, program: Option<&[u16]>) -> Res<()> { self.check_in(&(self.look)()?, what, by_hand, program) }
    /// The same for many things at once, with the PC looked at only once.
    pub fn check_in(&self, t: &World, what: &What, by_hand: bool, program: Option<&[u16]>) -> Res<()> {
        self.allowed(t, what, by_hand, program, false)?;
        match what {
            What::File(p) => files::open_to_move(p)?.measure().map(|_| ()),
            What::Key(k) => { let n = Node::read(None, k, self.r)?; unguarded(t, &n)?; windows_free(t, &n) }
            What::Value(k, v) => unguarded(t, &value_node(k, v, self.r)?),
            What::Service(s) => { if !self.r.admin { return Err(No::NeedsAdmin); } sched::service_ok(t, s, program, self.r).map(|_| ()) }
            What::Task(p) => sched::task_ok(t, p, program).map(|_| ()),
        }
    }
    fn allowed(&self, t: &World, what: &What, by_hand: bool, program: Option<&[u16]>, back: bool) -> Res<()> {
        match what {
            What::File(p) => {
                let (p, home) = (up(p), up(&self.home));
                if within(&p, &home) || within(&home, &p) || split(&p)?.get(1).is_some_and(|s| s.starts_with(&w("SHIMATSU BOX"))) { return Err(No::Ours); }
                t.path(&p, by_hand, program, back)
            }
            What::Key(k) => t.key(k, false, program),
            What::Value(k, v) => t.value(k, v, program),
            // Only the name here. What it runs is asked right before it goes, since afterwards there's nothing to ask.
            What::Service(s) => sched::service_name(s),
            What::Task(p) => sched::task_name(p),
        }
    }

    /// Moves all this into the box. What can't go stays, and its state says why. The rest goes anyway.
    /// Returns the job's number in `jobs`.
    pub fn remove(&mut self, title: &str, program: Option<&[u16]>, items: Vec<Item>, now: u64) -> Res<usize> { self.go(title, program, items, now, false, false) }
    /// Copies registry entries into the box and leaves them where they are: a program's settings, before its own
    /// uninstaller deletes them. Undo then puts back whatever is missing. Files can't be saved this way: they'd be copied.
    /// The title starts with `SAVED`, so the history can tell these apart.
    pub fn save(&mut self, title: &str, program: Option<&[u16]>, items: Vec<Item>, now: u64) -> Res<usize> {
        if !items.iter().all(|i| matches!(i.what, What::Key(_) | What::Value(..))) { return Err(No::Failed("Only registry entries can be saved.".into())); }
        self.go(&format!("{SAVED}{title}"), program, items, now, false, true)
    }
    fn go(&mut self, title: &str, program: Option<&[u16]>, mut items: Vec<Item>, now: u64, back: bool, copy: bool) -> Res<usize> {
        let world = (self.look)()?;
        for i in &mut items {
            // Spelled as on disk, so it comes back as "Lantern" and not as "LANTERN".
            let what = match &i.what { What::File(p) => What::File(files::open_to_move(p).and_then(|h| h.real()).unwrap_or_else(|_| p.clone())), w => w.clone() };
            *i = Item::new(what, i.by_hand, &i.note);
        }
        let mut id = now;
        while self.jobs.iter().any(|j| j.id == format!("{id:012}")) || disk(&self.folder(&format!("{id:012}"))).exists() { id += 1; }
        let id = format!("{id:012}");
        cut::here();
        files::walk_own(&self.folder(&id), true)?;
        cut::here();
        let list: String = items.iter().map(|i| format!("{}\r\n    {}\r\n", i.what, i.note.replace(|c: char| c.is_control(), " "))).collect();
        put(disk(&join(&self.folder(&id), &w("what is in here.txt"))), format!("\u{feff}{title}\r\n\r\n{list}").as_bytes())?;
        // It gets its name once the list is safely in it. So a journal without a list is a damaged one, never one that just began.
        let [new, path] = ["journal.new", "journal"].map(|n| disk(&join(&self.folder(&id), &w(n))));
        Journal::open(&new)?.0.add(&Entry::Begin { title: title.into(), program: program.map(|p| p.to_vec()), time: now, by: self.who.clone(), items: items.clone() })?;
        cut::here();
        fs::rename(&new, &path)?;
        cut::here();
        let (journal, _) = Journal::open(&path)?;
        files::walk_own(&self.folder(&id), false)?.flush()?;
        self.jobs.push(Job { id, title: title.into(), program: program.map(|p| p.to_vec()), time: now, keep: false, by: self.who.clone(), soon: None, items, journal });
        let j = self.jobs.len() - 1;
        if copy {
            self.copy_in(&world, j);
            self.jobs[j].done(Entry::End);
            return Ok(j);
        }
        // Services and tasks first: a running service holds its files. And what one that stays still starts has to stay too.
        let mut held: Vec<Name> = vec![];
        for n in self.order(j) {
            let what = self.jobs[j].items[n].what.clone();
            let other = self.jobs[j].items.iter().enumerate().any(|(m, i)| m != n && covers(&i.what, &what) && (m < n || !covers(&what, &i.what)));
            let done = if other { Err(No::WithOther) } else {
                match &what {
                    What::File(p) if held.iter().any(|f| within(&up(f), &up(p))) => Err(No::Needed),
                    What::File(p) => self.take_file(&world, j, n, p, back),
                    What::Key(k) => self.take_key(&world, j, n, k, None, copy),
                    What::Value(k, v) => self.take_key(&world, j, n, k, Some(v), copy),
                    What::Service(s) => self.take_service(&world, j, n, s),
                    What::Task(p) => self.take_task(&world, j, n, p),
                }
            };
            if !matches!(done, Ok(()) | Err(No::Gone)) {
                match &what { What::Service(s) => held.extend(sched::service_file(s)), What::Task(p) => held.extend(sched::task(p).map(|t| sched::files_of(&t.xml)).unwrap_or_default()), _ => {} }
            }
            // Half done and it couldn't be put back: that isn't written down as "it stays", so the next start tries again.
            if done == Err(No::Half) { continue; }
            match done {
                Ok(()) => self.jobs[j].done(Entry::Boxed { n }),
                // Its backup isn't needed: the thing is where it was. The backup only goes once that stands on the disk, or the
                // next start would look for it.
                Err(e) => {
                    let stays = Entry::Stays { n, why: e.to_string() };
                    if !matches!(what, What::File(_)) && self.still_there(&what) && self.jobs[j].note(stays.clone()).is_ok() { let _ = self.throw(j, n); } else { self.jobs[j].done(stays); }
                }
            }
        }
        self.jobs[j].done(Entry::End);
        Ok(j)
    }

    /// A registry thing, service or task that surely wasn't taken.
    fn still_there(&self, what: &What) -> bool {
        match what {
            What::Key(k) => reg::open_at(k, self.r, false).is_ok(),
            What::Value(k, v) => reg::open_at(k, self.r, false).and_then(|k| k.values()).is_ok_and(|l| l.iter().any(|x| x.name == *v)),
            What::Service(s) => matches!(sched::service_there(s), Ok(true)),
            What::Task(p) => matches!(sched::task_there(p), Ok(true)),
            What::File(_) => false,
        }
    }
    fn order(&self, j: usize) -> Vec<usize> { let mut v: Vec<usize> = (0..self.jobs[j].items.len()).collect(); v.sort_by_key(|&n| !matches!(self.jobs[j].items[n].what, What::Service(_) | What::Task(_))); v }

    fn take_file(&mut self, t: &World, j: usize, n: usize, path: &[u16], back: bool) -> Res<()> {
        let (by_hand, program) = (self.jobs[j].items[n].by_hand, self.jobs[j].program.clone());
        // Asked twice: about the name, so nothing forbidden is even opened, and about what that name really opened.
        self.allowed(t, &What::File(path.to_vec()), by_hand, program.as_deref(), back)?;
        cut::here();
        if t.guards_file(path) { return Err(No::Guarded); }
        let thing = files::open_to_move(path)?;
        cut::here();
        let size = thing.measure()?;
        // What undo couldn't put back here isn't taken. With administrator rights it can.
        files::can_return(path, thing.about()?.dir())?;
        let (_, folder) = self.shelf(&path[..2], &self.jobs[j].id)?;
        let shelf = join(&folder, &num(n));
        let dir = files::walk_own(&shelf, true)?;
        let name = parent(path)?.1;
        let marks = thing.about()?.attrs;
        self.jobs[j].note(Entry::Going { n, place: join(&shelf, name), size, marks, tag: thing.tag() })?;
        cut::here();
        let real = thing.real()?;
        if up(&real) != up(path) { return Err(No::Changed); }
        self.allowed(t, &What::File(real), by_hand, program.as_deref(), back)?;
        cut::here();
        thing.move_to(&dir, name)?;
        cut::here();
        // Also because the same file can have a second name elsewhere, which would show the change.
        drop(thing);
        if let Ok(h) = files::open_to_move(&join(&shelf, name)) { h.mark(marks); }
        cut::here();
        // If this can't be confirmed it still happened. The journal then says "going", and the next start looks.
        let _ = dir.flush();
        Ok(())
    }

    /// Saving copies takes nothing away, so one copy needn't be on the disk before the next is made. Each is written; then
    /// all of them are forced onto the disk together, read back, and compared with the registry once more; and only then
    /// written down, in one go. So a journal entry still never names a copy that isn't on the disk, and whoever saves
    /// starts the uninstaller only once this has come back. LibreOffice has 1,431 of them: five waits for the disk each
    /// were half a minute on a real PC.
    fn copy_in(&mut self, t: &World, j: usize) {
        let order = self.order(j);
        let mut made: Vec<(usize, Node, Vec<fs::File>)> = vec![];
        let mut outcome: std::collections::HashMap<usize, Res<Entry>> = Default::default();
        for &n in &order {
            cut::here();
            let what = self.jobs[j].items[n].what.clone();
            let other = self.jobs[j].items.iter().enumerate().any(|(m, i)| m != n && covers(&i.what, &what) && (m < n || !covers(&what, &i.what)));
            match if other { Err(No::WithOther) } else { self.copy_one(t, j, n, &what) } {
                Ok((node, files)) => made.push((n, node, files)),
                Err(e) => { outcome.insert(n, Err(e)); }
            }
        }
        cut::here();
        let handles: Vec<&fs::File> = made.iter().flat_map(|m| m.2.iter()).collect();
        let synced = sync_together(&handles);
        drop(handles);
        let folder = files::walk_own(&self.folder(&self.jobs[j].id), false).and_then(|d| d.flush());
        cut::here();
        let mut shut: Vec<fs::File> = vec![];
        for (i, (n, node, files)) in made.into_iter().enumerate() {
            let check = || -> Res<Entry> {
                use std::io::{Read, Seek};
                folder.clone()?;
                for r in synced.get(2 * i..2 * i + 2).ok_or(No::Damaged)? { r.clone()?; }
                let (path, value) = match &self.jobs[j].items[n].what { What::Key(k) => (k.clone(), None), What::Value(k, v) => (k.clone(), Some(v.clone())), _ => return Err(No::Damaged) };
                // Read back from the file itself, still open: what's in it is what the disk now has.
                let mut back = vec![];
                let mut f = files.get(1).ok_or(No::Damaged)?;
                f.seek(std::io::SeekFrom::Start(0))?;
                f.read_to_end(&mut back)?;
                if node_from(&back)? != node { return Err(No::Damaged); }
                if read_node(&path, value.as_deref(), self.r)? != node { return Err(No::Changed); }
                let (keys, values) = node.count();
                let bytes = back.len() as u64;
                Ok(Entry::Going { n, place: vec![], size: Size { things: if value.is_some() { 1 } else { (keys + values) as u64 }, bytes }, marks: self.dead(j, n), tag: Tag::default() })
            };
            outcome.insert(n, check());
            shut.extend(files);
        }
        // Closing is checked by whatever guards the PC, one file at a time: these too go together.
        let chunk = shut.len().div_ceil(8).max(1);
        std::thread::scope(|s| { while !shut.is_empty() { let rest = shut.split_off(shut.len().saturating_sub(chunk)); s.spawn(move || drop(rest)); } });
        // Written down in the order they'd have been one by one: saved, or why it stays.
        let mut entries = vec![];
        for &n in &order {
            match outcome.remove(&n) {
                Some(Ok(going)) => { entries.push(going); entries.push(Entry::Boxed { n }); }
                Some(Err(e)) => entries.push(Entry::Stays { n, why: e.to_string() }),
                None => {}
            }
        }
        let wrote = self.jobs[j].note_all(entries.clone());
        for e in &entries {
            match (e, &wrote) {
                // A copy of something still there isn't needed; one of something gone was never made.
                (Entry::Stays { n, .. }, Ok(())) => { if self.still_there(&self.jobs[j].items[*n].what.clone()) { let _ = self.throw(j, *n); } }
                (Entry::Going { n, .. } | Entry::Stays { n, .. }, Err(why)) => { self.jobs[j].done(Entry::Stays { n: *n, why: why.to_string() }); let _ = self.throw(j, *n); }
                _ => {}
            }
        }
    }
    /// One copy, written but not yet on the disk, after the same checks as `take_key`.
    fn copy_one(&self, t: &World, j: usize, n: usize, what: &What) -> Res<(Node, Vec<fs::File>)> {
        let (path, value) = match what { What::Key(k) => (k, None), What::Value(k, v) => (k, Some(v.as_slice())), _ => return Err(No::Failed("Only registry entries can be saved.".into())) };
        self.allowed(t, what, self.jobs[j].items[n].by_hand, self.jobs[j].program.clone().as_deref(), false)?;
        let node = read_node(path, value, self.r)?;
        unguarded(t, &node)?;
        windows_free(t, &node)?;
        let files = vec![put_open(self.saved(j, n, "reg"), &reg_file(&node))?, put_open(self.saved(j, n, "key"), &store_node(&node))?];
        Ok((node, files))
    }

    fn take_key(&mut self, t: &World, j: usize, n: usize, path: &[u16], value: Option<&[u16]>, copy: bool) -> Res<()> {
        self.allowed(t, &self.jobs[j].items[n].what.clone(), self.jobs[j].items[n].by_hand, self.jobs[j].program.clone().as_deref(), false)?;
        let read = |r: Rights| -> Res<Node> {
            match value {
                None => Node::read(None, path, r),
                Some(v) => value_node(path, v, r),
            }
        };
        let node = read(self.r)?;
        unguarded(t, &node)?;
        if copy {
            windows_free(t, &node)?;
        } else if value.is_none() {
            windows_free(t, &node)?;
            if !self.r.admin {
                let me = reg::my_sid();
                let short = reg::sddl(&reg::from_sddl(&format!("O:{me}")));
                if node.needs_admin(&me, short.trim_start_matches("O:")) { return Err(No::NeedsAdmin); }
            }
            node.can_go(None, self.r)?;
        } else { reg::open_at(path, self.r, true)?; }
        // Saved, read back from the disk, and compared with the registry once more. Only then does anything go.
        put(self.saved(j, n, "reg"), &reg_file(&node))?;
        put(self.saved(j, n, "key"), &store_node(&node))?;
        files::walk_own(&self.folder(&self.jobs[j].id), false)?.flush()?;
        if load_node(self.saved(j, n, "key"))? != node { return Err(No::Damaged); }
        if read(self.r)? != node { return Err(No::Changed); }
        let (keys, values) = node.count();
        let bytes = fs::metadata(self.saved(j, n, "key"))?.len();
        let dead = self.dead(j, n);
        self.jobs[j].note(Entry::Going { n, place: vec![], size: Size { things: if value.is_some() { 1 } else { (keys + values) as u64 }, bytes }, marks: dead, tag: Tag::default() })?;
        if copy { return Ok(()); }
        let gone = match value {
            None => node.remove(None, self.r),
            Some(v) => reg::open_at(path, self.r, true).and_then(|k| { cut::here(); k.unset(v)?; k.flush() }),
        };
        if let Err(e) = gone {
            // Some of it may be gone already. All of it goes back.
            self.give_back(j, n).map_err(|_| No::Half)?;
            return Err(e);
        }
        if value.is_none() { if let Some(i) = path.iter().rposition(|&c| c == b'\\' as u16) { let _ = reg::open_at(&path[..i], self.r, false).and_then(|k| k.flush()); } }
        cut::here();
        Ok(())
    }

    /// Saves what describes it, then has Windows stop and remove it. If that fails, it's started again if it was running.
    fn take_service(&mut self, t: &World, j: usize, n: usize, name: &[u16]) -> Res<()> {
        sched::service_name(name)?;
        // Only administrators may remove services. Asked first, so the helper gets it, not an error.
        if !self.r.admin { return Err(No::NeedsAdmin); }
        let program = self.jobs[j].program.clone();
        let (node, running) = sched::service_ok(t, name, program.as_deref(), self.r)?;
        self.keep_node(j, n, &node, &reg_file(&node))?;
        if Node::read(None, &node.name, self.r)? != node { return Err(No::Changed); }
        let (keys, values) = node.count();
        let bytes = fs::metadata(self.saved(j, n, "key"))?.len();
        let dead = self.dead(j, n);
        self.jobs[j].note(Entry::Going { n, place: vec![], size: Size { things: (keys + values) as u64, bytes }, marks: running as u32 | dead, tag: Tag::default() })?;
        cut::here();
        if let Err(e) = sched::stop_and_delete(name) { if running { sched::start_service(name); } return Err(e); }
        Ok(())
    }
    /// Saves its own description, then has Windows remove it.
    fn take_task(&mut self, t: &World, j: usize, n: usize, path: &[u16]) -> Res<()> {
        let program = self.jobs[j].program.clone();
        let i = sched::task_ok(t, path, program.as_deref())?;
        let user = if i.user.is_empty() { i.group.clone() } else { i.user.clone() };
        let sz = |s: &str| reg::bytes(&wz(s));
        let node = Node { name: path.to_vec(), values: vec![
            Value { name: w("Xml"), kind: 1, data: sz(&i.xml) }, Value { name: w("Logon"), kind: 4, data: (i.logon as u32).to_le_bytes().to_vec() }, Value { name: w("User"), kind: 1, data: sz(&user) }, Value { name: w("Sd"), kind: 1, data: sz(&i.sd) },
        ], ..Default::default() };
        // The task's own description, the way Task Scheduler can import it, for whoever has to do without Shimatsu.
        let mut xml = vec![0xFF, 0xFE];
        xml.extend(reg::bytes(&w(&i.xml)));
        self.keep_node(j, n, &node, &xml)?;
        if sched::task(path)?.xml != i.xml { return Err(No::Changed); }
        let bytes = fs::metadata(self.saved(j, n, "key"))?.len();
        let dead = self.dead(j, n);
        self.jobs[j].note(Entry::Going { n, place: vec![], size: Size { things: 1, bytes }, marks: dead, tag: Tag::default() })?;
        cut::here();
        sched::delete_task(path)
    }
    /// Saves it, reads it back from the disk, and checks it's the same. The second file is for people: `.reg` or `.xml`.
    fn keep_node(&self, j: usize, n: usize, node: &Node, readable: &[u8]) -> Res<()> {
        let ext = if matches!(self.jobs[j].items[n].what, What::Task(_)) { "xml" } else { "reg" };
        put(self.saved(j, n, ext), readable)?;
        put(self.saved(j, n, "key"), &store_node(node))?;
        files::walk_own(&self.folder(&self.jobs[j].id), false)?.flush()?;
        if load_node(self.saved(j, n, "key"))? != *node { return Err(No::Damaged); }
        Ok(())
    }

    /// Puts back whatever is missing of a registry thing.
    fn give_back(&self, j: usize, n: usize) -> Res<()> {
        let mut node = load_node(self.saved(j, n, "key"))?;
        // The backup says itself what it's of. It has to be this.
        let same = match &self.jobs[j].items[n].what {
            What::Key(k) | What::Value(k, _) => up(&node.name) == up(k),
            // The control set Windows starts with may be another one by now.
            What::Service(s) => { let was = node.name.rsplit(|&c| c == b'\\' as u16).next().unwrap_or(&[]); let same = up(was) == up(s); node.name = sched::service_key(s)?; same }
            What::Task(p) => node.name == *p,
            What::File(_) => false,
        };
        if !same { return Err(No::Damaged); }
        match &self.jobs[j].items[n].what {
            What::Key(_) => node.merge(None, self.r),
            What::Value(k, v) => {
                let v = node.values.iter().find(|x| x.name == *v).ok_or(No::Damaged)?;
                let key = match reg::open_at(k, self.r, true) { Err(No::Gone) => { Node { values: vec![], ..node.clone() }.merge(None, self.r)?; reg::open_at(k, self.r, true)? } k => k? };
                if !key.values()?.iter().any(|x| x.name == v.name) { cut::here(); key.set(&v.name, v.kind, &v.data)?; }
                key.flush()
            }
            What::Service(s) => {
                if !sched::service_there(s)? { cut::here(); sched::create_service(&node)?; }
                node.merge(None, self.r)?;
                if self.jobs[j].items[n].marks & 1 != 0 { sched::start_service(s); }
                Ok(())
            }
            What::Task(p) => {
                if sched::task_there(p)? { return Ok(()); }
                let text = |name: &str| node.values.iter().find(|v| show(&v.name) == name).map(|v| show(&reg::u16s(&v.data)).trim_end_matches('\0').to_string()).ok_or(No::Damaged);
                let logon = node.values.iter().find(|v| show(&v.name) == "Logon" && v.data.len() == 4).map(|v| u32::from_le_bytes(v.data[..4].try_into().unwrap()) as i32).ok_or(No::Damaged)?;
                cut::here();
                sched::register_task(p, &text("Xml")?, logon, &text("User")?, &text("Sd")?)
            }
            What::File(_) => Err(No::Damaged),
        }
    }

    /// Puts a whole job back, or only some of it. Last in, first out. Says for each thing how it went.
    pub fn undo(&mut self, id: &str, which: Option<&[usize]>, clash: Clash, now: u64) -> Res<Vec<(usize, Res<()>)>> {
        let j = self.jobs.iter().position(|j| j.id == id).ok_or(No::Gone)?;
        let world = (self.look)()?;
        let mut out = vec![];
        for n in self.order(j).into_iter().rev() {
            if self.jobs[j].items[n].state != State::Boxed || which.is_some_and(|w| !w.contains(&n)) { continue; }
            let mut r = self.put_back(&world, j, n);
            if r == Err(No::Taken) && clash == Clash::Swap {
                let item = &self.jobs[j].items[n];
                let new = Item::new(item.what.clone(), true, "Made way when something older was put back.");
                let (title, program) = (format!("{MADE_WAY}{}", self.jobs[j].title.trim_start_matches(MADE_WAY)), self.jobs[j].program.clone());
                r = self.go(&title, program.as_deref(), vec![new], now, true, false).and_then(|k| match &self.jobs[k].items[0].state {
                    State::Boxed => {
                        let r = self.put_back(&world, j, n);
                        // The old one can't come after all: the newer one goes back to its place. If that fails too, both are in the box.
                        if r.is_err() && self.jobs[j].items[n].state == State::Boxed { let _ = self.put_back(&world, k, 0); }
                        r
                    }
                    State::Stays(why) => Err(No::Failed(why.clone())),
                    _ => Err(No::Taken),
                });
            }
            out.push((n, r));
        }
        Ok(out)
    }

    /// Would this start a program that isn't there?
    /// One that was already dead when it went in comes back just as dead.
    fn without(&self, j: usize, n: usize) -> bool { self.jobs[j].items[n].marks & DEAD == 0 && !self.missing(j, n).is_empty() }
    /// Is the program it starts missing already, and not just because it went into the box with this?
    fn dead(&self, j: usize, n: usize) -> u32 {
        let with = |f: &Name| self.jobs[j].items.iter().any(|i| matches!(&i.what, What::File(p) if !i.place.is_empty() && within(&up(f), &up(p)) && files::there(&[&i.place[..], &f[p.len()..]].concat()) != Ok(false)));
        let m = self.missing(j, n);
        if m.is_empty() || m.iter().any(with) { 0 } else { DEAD }
    }
    fn missing(&self, j: usize, n: usize) -> Vec<Name> {
        // Only these can name a program file that's gone; for the rest the saved copy needn't be opened.
        let what = &self.jobs[j].items[n].what;
        if !matches!(what, What::Service(_) | What::Task(_)) && !matches!(what, What::Value(k, _) if show(&up(k)).contains(r"\CURRENTVERSION\RUN")) { return vec![]; }
        let Ok(node) = load_node(self.saved(j, n, "key")) else { return vec![] };
        let files: Vec<Name> = match &self.jobs[j].items[n].what {
            What::Service(_) => sched::file_in(&node).into_iter().collect(),
            What::Task(_) => node.values.iter().find(|v| show(&v.name) == "Xml").map_or(vec![], |v| sched::files_of(&show(&reg::u16s(&v.data)))),
            What::Value(k, _) if show(&up(k)).contains(r"\CURRENTVERSION\RUN") => node.values.iter().filter(|v| matches!(v.kind, 1 | 2)).filter_map(|v| sched::file_of(show(&reg::u16s(&v.data)).trim_end_matches('\0'))).collect(),
            _ => return vec![],
        };
        files.into_iter().filter(|f| split(f).is_ok() && files::there(f) == Ok(false)).collect()
    }
    fn put_back(&mut self, t: &World, j: usize, n: usize) -> Res<()> {
        let item = self.jobs[j].items[n].clone();
        self.allowed(t, &item.what, true, self.jobs[j].program.clone().as_deref(), true)?;
        if let What::File(path) = &item.what {
            self.job_folder(j, n)?;
            if !same_drive(path, item.tag) { return Err(No::Unplugged); }
            let thing = match files::open_to_move(&item.place) {
                // It never left. Only if what's there really is it, and not something new with its name.
                Err(No::Gone) if files::open_to_move(path).is_ok_and(|h| h.tag() == item.tag) => return self.jobs[j].note(Entry::Returned { n }),
                h => h?,
            };
            if files::there(path)? { return Err(No::Taken); }
            let (dir, name) = parent(path)?;
            self.jobs[j].note(Entry::Returning { n })?;
            let moved = files::walk(dir, true).and_then(|d| {
                if up(&d.real()?) != up(dir) { return Err(No::Link); }
                files::can_return(path, thing.about()?.dir())?;
                cut::here();
                thing.move_to(&d, name)
            });
            if let Err(e) = moved { self.jobs[j].done(Entry::Boxed { n }); return Err(e); }
            cut::here();
            drop(thing);
            if let Ok(h) = files::open_to_move(path) { h.mark(item.marks); }
            cut::here();
            let _ = flush_shelf(&item.place);
            self.jobs[j].done(Entry::Returned { n });
            self.sweep(&item.place);
            return Ok(());
        }
        let node = load_node(self.saved(j, n, "key"))?;
        unguarded(t, &node)?;
        let mut before = None;
        let now = match &item.what {
            // What's there now may be a part of it: an uninstaller emptied a key, and the settings saved before have all of it.
            // Then the rest is added, and nothing that's there changes.
            What::Key(k) => match Node::read(None, k, self.r) { Err(No::Gone) => None, r => { let now = r?; if now == node { Some(true) } else if now.part_of(&node, false) { before = Some(now); None } else { Some(false) } } },
            What::Value(k, v) => match reg::open_at(k, self.r, false) { Err(No::Gone) => None, k => k?.values()?.iter().find(|x| x.name == *v).map(|x| Some(x) == node.values.first()) },
            What::Service(s) => if sched::service_there(s)? { Some(false) } else { None },
            What::Task(p) => match sched::task(p) {
                Err(No::Gone) => None,
                t => { let now = t?.xml; Some(node.values.iter().find(|v| show(&v.name) == "Xml").is_some_and(|v| show(&reg::u16s(&v.data)).trim_end_matches('\0') == now)) }
            },
            What::File(_) => unreachable!(),
        };
        match now {
            // Another backup of it may have brought it back already, dead or not.
            Some(true) => return self.jobs[j].note(Entry::Returned { n }),
            // Files are back first. Something that would start a program that isn't there would start whatever turns up there.
            _ if self.without(j, n) => return Err(No::Without),
            Some(false) => return Err(No::Taken),
            None => {}
        }
        if let What::Key(k) | What::Value(k, _) = &item.what { reg::may_make(k, self.r)?; }
        self.jobs[j].note(Entry::Returning { n })?;
        if let Err(e) = self.give_back(j, n) {
            // Some of it may be back. That goes out again, and all of it is still in the box.
            let out = match &item.what {
                What::Key(k) => match &before { Some(b) => node.unmerge(b, None, self.r), None => match Node::read(None, k, self.r) { Err(No::Gone) => Ok(()), n => n.and_then(|n| n.remove(None, self.r)) } },
                What::Service(s) => match sched::stop_and_delete(s) { Err(No::Gone) => Ok(()), r => r },
                _ => Ok(()),
            };
            if out.is_err() { return Err(No::Half); }
            self.jobs[j].done(Entry::Boxed { n });
            return Err(e);
        }
        cut::here();
        self.jobs[j].done(Entry::Returned { n });
        Ok(())
    }

    pub fn keep(&mut self, id: &str, yes: bool) -> Res<()> { let j = self.jobs.iter_mut().find(|j| j.id == id).ok_or(No::Gone)?; j.note(Entry::Keep { yes })?; j.keep = yes; j.soon = None; Ok(()) }

    /// Throws out what has been in here for `days`. Returns how many jobs that was.
    /// A PC's clock can jump years ahead and back. So nothing goes because of one look at it: first it's written down that
    /// the time is nearly up, and only days after that, by the clock again, it goes. Other accounts' things are left alone.
    pub fn tidy(&mut self, now: u64, days: u64) -> usize {
        const WAIT: u64 = 3 * 86400;
        let mut gone = 0;
        for j in 0..self.jobs.len() {
            let job = &mut self.jobs[j];
            if job.keep || job.by != self.who || job.boxed().next().is_none() || job.time.saturating_add(days.saturating_mul(86400).saturating_sub(WAIT)) > now { continue; }
            match job.soon {
                Some(t) if t <= now && now - t >= WAIT && job.time.saturating_add(days.saturating_mul(86400)) < now => { let id = job.id.clone(); gone += self.erase(&id).is_ok() as usize; }
                Some(t) if t <= now => {}
                _ => { if job.note(Entry::Soon { time: now }).is_ok() { job.soon = Some(now); } }
            }
        }
        gone
    }
    /// Deletes what a job has in the box, for good. The history keeps the list. What is on a drive that isn't connected stays
    /// as it was, and can still come back; the rest goes all the same.
    pub fn erase(&mut self, id: &str) -> Res<()> {
        let j = self.jobs.iter().position(|j| j.id == id).ok_or(No::Gone)?;
        let all: Vec<usize> = self.jobs[j].boxed().map(|b| b.0).collect();
        let mut out = Ok(());
        for n in all {
            let item = &self.jobs[j].items[n];
            if matches!(&item.what, What::File(p) if !same_drive(p, item.tag)) { out = Err(No::Unplugged); continue; }
            self.jobs[j].note(Entry::Erasing { n })?;
            self.throw(j, n)?;
            self.jobs[j].done(Entry::Erased { n });
        }
        out
    }
    /// Takes away the empty folders around `place`. On another drive nothing of us stays behind.
    fn sweep(&self, place: &[u16]) {
        let mut at = place;
        // <box>\<person>\<job>\<number>. In the box on the home drive the job's folder stays, for the history.
        let levels = if place.get(..2).is_some_and(|d| up(d) == up(&self.home[..2])) { 1 } else { 4 };
        for i in 0..levels {
            let Ok((dir, _)) = parent(at) else { return };
            if files::drop_empty(dir).is_err() && i > 0 { return; }
            at = dir;
        }
    }
    fn throw(&self, j: usize, n: usize) -> Res<()> {
        let item = &self.jobs[j].items[n];
        if let What::File(p) = &item.what {
            let folder = self.job_folder(j, n)?;
            if !same_drive(p, item.tag) { return Err(No::Unplugged); }
            match files::walk_own(&folder, false) { Err(No::Gone) => {} d => files::erase(&d?, &folder, &num(n))? }
            self.sweep(&item.place);
            return Ok(());
        }
        for ext in ["reg", "xml", "key"] { cut::here(); match fs::remove_file(self.saved(j, n, ext)) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()), _ => {} } }
        Ok(())
    }
}

/// Only administrators may do anything here.
const CLOSED: &str = "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";
/// Makes the administrator's box, so nobody else can be there first. Setup does this, and opening it.
pub fn own_box(home: &[u16]) -> Res<()> { files::own_folder(parent(home)?.0, CLOSED, &ADMINS)?; files::own_folder(home, CLOSED, &ADMINS) }
/// Is this path's drive there, and the one the thing was on? Without a number from back then it's only asked whether it's there.
fn same_drive(p: &[u16], tag: Tag) -> bool { files::drive_tag(p).is_ok_and(|d| tag.drive == 0 || d == tag.drive) }
/// One value, with the key around it.
fn value_node(path: &[u16], v: &[u16], r: Rights) -> Res<Node> {
    let k = reg::open_at(path, r, false)?;
    let (class, flags) = k.about()?;
    Ok(Node { name: k.real()?, class, flags: flags & 3, sd: k.security(r)?, values: vec![k.values()?.into_iter().find(|x| x.name == v).ok_or(No::Gone)?], kids: vec![] })
}
/// Nothing in here may name a program that protects this PC. A firewall rule that keeps something out stays as long as
/// that something is there.
fn unguarded(t: &World, node: &Node) -> Res<()> {
    let rules = show(&up(&node.name)).ends_with(r"\FIREWALLPOLICY\FIREWALLRULES");
    for v in &node.values {
        let text = if matches!(v.kind, 1 | 2 | 7) { show(&reg::u16s(&v.data)).replace('\0', "|") } else { String::new() };
        if t.guards_text(&show(&v.name)) || t.guards_text(&text) { return Err(No::Guarded); }
        let low = text.to_lowercase();
        if rules && low.contains("|action=block|") {
            let app = low.split('|').find_map(|p| p.strip_prefix("app=")).map(crate::here::expand).unwrap_or_default();
            if !split(&w(&app)).is_ok_and(|_| files::there(&w(&app)) == Ok(false)) { return Err(No::Failed(crate::KEPT[0].into())); }
        }
    }
    node.kids.iter().try_for_each(|k| unguarded(t, k))
}

/// Nothing in here may belong to Windows or start a part of it.
pub(crate) fn windows_free(t: &World, node: &Node) -> Res<()> { if node.windows() || node.any(&show(&node.name), &|k, d| runs_windows(&t.windows, k, d)) { Err(No::Windows) } else { Ok(()) } }
fn flush_shelf(place: &[u16]) -> Res<()> { let d: Open = files::walk_own(parent(place)?.0, false)?; d.flush() }

/// Does removing `a` take `b` along?
fn covers(a: &What, b: &What) -> bool {
    match (a, b) {
        (What::File(a), What::File(b)) | (What::Key(a), What::Key(b) | What::Value(b, _)) => within(&up(b), &up(a)),
        (What::Value(a, x), What::Value(b, y)) => up(a) == up(b) && up(x) == up(y),
        _ => false,
    }
}
