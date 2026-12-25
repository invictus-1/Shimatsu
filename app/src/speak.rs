// SPDX-License-Identifier: GPL-3.0-only

//! The window in words, for screen readers: what was drawn, in the order it was drawn, with what each thing is and whether
//! it's ticked, chosen or open. And what a reader asks for: always a click, at a place where that thing can be clicked.
use super::*;
use crate::access::{self as ax, id, Node, Role, Tree};

/// What the drawing left for a reader. Kept only while one looks.
#[derive(Clone, Debug)]
pub enum Heard {
    /// Words, where they stand, and as what.
    Text(R, Role, String),
    /// Something to press: where it would be, what of it can be seen, and the words on it if it's a button.
    Hit(Act, R, R, Option<String>),
    /// What follows belongs together, up to its end.
    Open(Role, String),
    End,
}

/// A described thing: its number, what a click on it does, and where it was drawn.
pub struct Spoken { pub id: u64, pub act: Act, r: R }

/// A list says all its rows, also those out of sight. More than this nobody goes through by ear.
const MOST: usize = 2000;

impl App {
    /// Is a reader told of the `n`th row though it's out of sight?
    pub(super) fn tells(&self, n: usize) -> bool { self.cv.listen && n < MOST }
    /// What a click on it is about, so that a number never comes to mean something else when rows change places.
    fn about(&self, a: Act) -> String {
        let prog = |i: usize| self.progs.get(i).map_or(String::new(), |p| [&p.name, &p.version, &p.maker, &p.folder].map(|s| s.as_str()).join("|"));
        let item = |g: usize, i: usize| self.groups.get(g).and_then(|g| g.items.get(i)).map_or(String::new(), |i| format!("{}|{}", i.place, i.name));
        let past = |i: usize| self.history.get(i).map_or(String::new(), |h| format!("{}|{}|{:?}", h.name, h.what, h.job));
        let thing = |i: Option<usize>| i.and_then(|i| self.witems.get(i)).map_or(String::new(), |i| format!("{}|{}", i.place, i.name));
        let start = |i: usize| self.starts.get(i).map_or(String::new(), |s| format!("{}|{}", s.name, s.entry.as_ref().map_or(s.program.clone(), |e| e.source())));
        let list = || self.watched.as_ref().map_or(String::new(), |w| w.rec.file.display().to_string());
        match a {
            Act::Pick(i) | Act::Tick(i) | Act::Visibility(i) => prog(i),
            Act::UninstallOne | Act::Open(0) | Act::Copy(0 | 3) => prog(self.sel),
            Act::Uninstall => self.ticked().into_iter().map(prog).collect::<Vec<_>>().join("\n"),
            Act::Item(g, i) | Act::ItemTick(g, i) => item(g, i),
            Act::Open(1) | Act::Copy(1) | Act::Regedit(1) => item(self.item.0, self.item.1),
            Act::Group(g) | Act::GroupTick(g) => self.groups.get(g).map_or(String::new(), |g| g.kind.to_string()),
            Act::CleanUp => self.groups.iter().flat_map(|g| &g.items).filter(|i| i.ticked).map(|i| format!("{}|{}\n", i.place, i.name)).collect(),
            Act::HRow(i) | Act::Erase(i) => past(i),
            Act::Undo(i) => format!("{}|{}", self.history.get(i).and_then(|h| h.job.as_ref()).is_some_and(|j| self.swaps(j)), past(i)),
            Act::EraseYes => self.sure.iter().flatten().map(|i| past(*i)).collect::<Vec<_>>().join("\n"),
            Act::WRow(i) | Act::TurnItem(i) => thing(Some(i)),
            Act::Open(2) | Act::Copy(2) | Act::Regedit(2) => thing(self.wsel),
            Act::Start(i) => start(i),
            Act::Open(3) | Act::Copy(4) => start(self.start),
            Act::ShowRecord(i) | Act::DropRecord(i) => self.records.get(i).map_or(String::new(), |r| r.file.display().to_string()),
            Act::TakeBack | Act::KeepIt | Act::DropList => list(),
            Act::Menu(k) => self.menu.as_ref().and_then(|m| m.items.get(k)).map_or(String::new(), |(s, a)| format!("{s}|{:?}|{}", kind(*a), self.about(*a))),
            // Whose question it answers.
            Act::Wait | Act::StopIt => match &self.stage { Some(Stage::Hung { name, ask, .. } | Stage::Unsaved { name, ask, .. } | Stage::Steam(name, ask)) => format!("{name}|{ask}"), _ => String::new() },
            Act::CloseRetry => self.busy.join("|"),
            Act::WatchDone | Act::WatchCancel => match &self.watching { Some(Watching::Setup { name, .. }) => name.clone(), _ => String::new() },
            Act::Stop => self.going.as_ref().map_or(String::new(), |g| g.key.clone()),
            Act::Install => match &self.update { Some(live::Up::Newer(r, _)) => r.version.to_string(), _ => String::new() },
            Act::Manage(i) => self.addons.as_ref().and_then(|v| v.get(i)).map_or(String::new(), |e| format!("{}|{}|{:?}", e.name, e.profile, e.browser)),
            _ => String::new(),
        }
    }
    pub(super) fn number(&self, a: Act) -> u64 { id((format!("{:?}", kind(a)), self.about(a))) }
    /// A click on it does nothing now: it's off, as the window has something else to do or an administrator decided it.
    fn off(&self, a: Act) -> bool {
        match a {
            Act::Nothing => true,
            Act::Page(_) | Act::HRow(_) | Act::Erase(_) | Act::EraseAll | Act::PickSetup | Act::ShowRecord(_) | Act::Tick(_) | Act::Visibility(_) => self.busy(),
            Act::Undo(_) | Act::FindOld => self.is_live() && self.busy(),
            Act::Start(i) => self.starts.get(i).is_some_and(|s| s.locked) || self.is_live() && self.busy(),
            _ => false,
        }
    }
    /// What it is, what it's called, and how it stands.
    fn node(&self, a: Act, r: R, words: Option<&str>, cells: &[String]) -> Node {
        let label = || words.map(str::to_string).or_else(|| self.labels.iter().rev().find(|l| l.0 == a).map(|l| l.1.clone())).unwrap_or_default();
        let join = |v: &[&str]| v.iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(", ");
        let n = |role, name: String| Node { press: true, dead: self.off(a), ..Node::new(self.number(a), role, name, r) };
        let choice = |name: &str, on: bool| Node { chosen: Some(on), ..n(Role::Choice, name.into()) };
        match a {
            Act::Min => n(Role::Button, tr("Minimize").into()),
            Act::Max => n(Role::Button, if self.maximized { tr("Restore||the window's size") } else { tr("Maximize") }.into()),
            Act::Close if words.is_none() => n(Role::Button, tr("Close||the window").into()),
            Act::Find => Node { value: Some(self.find.clone()), ..n(Role::Edit, match self.page { Page::Programs => tr("Find a program"), Page::History => tr("Find in History"), _ => tr("Find in Startup") }.into()) },
            Act::Page(p) => Node { chosen: Some(p == self.page), ..n(Role::Tab, PAGES.iter().find(|x| x.0 == p).map_or("", |x| tr(x.1)).into()) },
            Act::Filter(i) if words.is_none() => choice(tr(FILTERS[i]), self.filter == i),
            Act::Theme(i) => choice(tr(THEMES[i].name), self.theme == i),
            // Its row says what it's a choice of.
            Act::Set(r, k) => choice(&label(), match r { 0 => self.prefs.motion == k, 1 => self.prefs.keep == k, 2 => self.prefs.tick == k, 3 => self.prefs.quiet == k, 4 => self.always.on as u8 == k, 5 => self.prefs.tell == k, 9 => self.prefs.updates == k, 10 => self.prefs.point as u8 == k, _ => self.prefs.lang.and_then(|l| Lang::ALL.iter().position(|a| *a == l)).map_or(0, |i| i as u8 + 1) == k }),
            Act::Problems(4 | 5) => choice(&label(), self.problems.as_ref().is_none_or(|p| p.on) == (a == Act::Problems(4))),
            Act::Pick(i) => {
                let p = &self.progs[i];
                let with = |l: &str, s: String| format!("{l} {s}");
                let name = join(&[&p.name, if p.tag == Tag::None { "" } else { tr(p.tag.words()) }, &p.maker, &if p.bytes > 0 { with(tr("Size"), size(p.bytes)) } else { String::new() }, &with(tr("Installed||column: the day"), day_short(p.day)), &with(tr("Last used||column: when"), said(&p.used))]);
                // Space ticks it from here, so it says so itself.
                Node { chosen: Some(self.sel == i), on: Some(p.ticked), ..n(Role::Row, name) }
            }
            Act::Tick(i) => Node { on: Some(self.progs[i].ticked), ..n(Role::Switch, self.progs[i].name.clone()) },
            Act::Item(g, i) => { let it = &self.groups[g].items[i]; Node { chosen: Some(self.item == (g, i)), place: (0, 0, 2), ..n(Role::Row, join(&[&it.name, &place_of(&it.place), &if it.bytes > 0 { size(it.bytes) } else { String::new() }])) } }
            Act::ItemTick(g, i) if words.is_none() => { let it = &self.groups[g].items[i]; Node { on: Some(it.ticked), ..n(Role::Switch, it.name.clone()) } }
            Act::Group(g) => Node { open: Some(self.groups[g].open), place: (0, 0, 1), ..n(Role::Row, cells.join(", ")) },
            Act::GroupTick(g) => {
                let g = &self.groups[g];
                let (some, all) = (g.items.iter().any(|i| i.ticked), g.items.iter().filter(|i| !i.locked).all(|i| i.ticked));
                Node { on: Some(some && all), half: some && !all, ..n(Role::Switch, fill("Select group {name}", &[("name", &tr(KINDS[g.kind]))])) }
            }
            Act::HRow(i) => Node { open: Some(self.opened == Some(i)), ..n(Role::Row, cells.join(", ")) },
            Act::WRow(i) => { let it = &self.witems[i]; Node { chosen: Some(self.wsel == Some(i)), ..n(Role::Row, join(&[cells.first().map_or("", |s| s), &it.name, &place_of(&it.place), &if it.bytes > 0 { size(it.bytes) } else { String::new() }])) } }
            Act::Start(i) => { let s = &self.starts[i]; Node { on: Some(s.on), ..n(Role::Switch, join(&[&s.name, &s.program, &said(&s.how)])) } }
            Act::ShowRecord(_) => n(Role::Row, cells.join(", ")),
            Act::Undo(i) => n(Role::Button, format!("{} {}", label(), self.history.get(i).map_or(String::new(), |h| title_of(&h.name)))),
            Act::Side(true) => n(Role::Button, tr("Show details").into()),
            Act::Setup(_) => match self.boxes.iter().find(|b| b.0 == a) { Some(b) => Node { on: Some(b.1), ..n(Role::Switch, label()) }, None => n(Role::Button, label()) },
            // The labels of these say what they are about.
            Act::Manage(_) => n(Role::Button, self.labels.iter().rev().find(|l| l.0 == a).map(|l| l.1.clone()).unwrap_or_default()),
            _ => n(Role::Button, label()),
        }
    }
    /// Everything that was drawn, as a tree. The first thing in it is the window.
    pub(crate) fn compose(&mut self, title: &str) -> Tree {
        let mut t = Tree::new(title, self.cv.full());
        self.spoken.clear();
        let heard = std::mem::take(&mut self.cv.heard);
        let away = |r: &R| r.right() < -100_000;
        // What belongs together, made when the first of it comes. A list has its row, and what is said in between belongs to that.
        struct Part { role: Role, name: String, at: Option<usize>, row: Option<(Act, usize)> }
        let mut parts: Vec<Part> = vec![];
        let mut last: Option<(usize, R)> = None;
        for (k, h) in heard.iter().enumerate() {
            let (node, act, r) = match h {
                Heard::Open(role, name) => { parts.push(Part { role: *role, name: name.clone(), at: None, row: None }); last = None; continue; }
                Heard::End => { parts.pop(); last = None; continue; }
                Heard::Text(r, ..) | Heard::Hit(_, r, ..) if away(r) => continue,
                Heard::Text(r, role, s) => {
                    // Words on something to press are its name already: it was drawn just before them, or comes right after.
                    let (x, y) = (r.x + r.w.min(self.cv.w) / 2, r.y + r.h / 2);
                    if heard[k.saturating_sub(12)..(k + 5).min(heard.len())].iter().any(|h| matches!(h, Heard::Hit(_, b, ..) if b.has(x, y))) { last = None; continue; }
                    if let Some((i, was)) = last {
                        // Two on one line, such as a name and what it is: one sentence.
                        if *role == Role::Text && t.nodes[i].role == Role::Text && (was.y - r.y).abs() <= 4 && r.x > was.x { t.nodes[i].name = format!("{} {s}", t.nodes[i].name); last = Some((i, *r)); continue; }
                    }
                    (Node::new(0, *role, s.clone(), r.and(self.cv.full())), None, *r)
                }
                Heard::Hit(a, r, seen, words) => {
                    if matches!(a, Act::No | Act::MenuClose | Act::Menu(_)) || *a == Act::Nothing && words.is_none() { continue; }
                    // What stands in a row, without the words on the buttons in it.
                    let rest = &heard[k + 1..];
                    let rest = &rest[..if is_row(*a) { rest.iter().position(|h| matches!(h, Heard::Hit(b, ..) if is_row(*b)) || matches!(h, Heard::End)).unwrap_or(rest.len()) } else { 0 }];
                    let mid = |b: &R| (b.x + b.w / 2, b.y + b.h / 2);
                    let cells: Vec<String> = rest.iter().filter_map(|h| match h { Heard::Text(b, _, s) if { let (x, y) = mid(b); r.has(x, y) && !rest.iter().any(|h| matches!(h, Heard::Hit(_, b, ..) if b.has(x, y))) } => Some(s.clone()), _ => None }).collect();
                    (self.node(*a, *seen, words.as_deref(), &cells), Some(*a), *r)
                }
            };
            let mut up = 0;
            for p in parts.iter_mut() {
                let i = *p.at.get_or_insert_with(|| t.add(up, Node::new(id((format!("{:?}", p.role), &p.name)), p.role, p.name.clone(), R::default())));
                up = p.row.filter(|row| !act.is_some_and(is_row) && Some(row.0) != act).map_or(i, |r| r.1);
            }
            if act.is_none() { let n = t.nodes[up].kids.len(); let i = t.add(up, Node { id: id((t.nodes[up].id, "words", n)), ..node }); last = Some((i, r)); continue; }
            let a = act.unwrap_or(Act::No);
            let i = t.add(up, node);
            last = None;
            if is_row(a) { if let Some(p) = parts.last_mut() { p.row = Some((a, i)); } }
            self.spoken.push(Spoken { id: t.nodes[i].id, act: a, r });
        }
        self.cv.heard = heard;
        for i in 0..t.nodes.len() {
            // Which one of how many. Filters are drawn from the right.
            if t.nodes[i].role == Role::Panel && t.nodes[i].picks { let mut k = std::mem::take(&mut t.nodes[i].kids); k.sort_by_key(|k| (t.nodes[*k].r.y / 8, t.nodes[*k].r.x)); t.nodes[i].kids = k; }
            if matches!(t.nodes[i].role, Role::List | Role::Tabs) || t.nodes[i].picks {
                let k: Vec<usize> = t.nodes[i].kids.iter().copied().filter(|k| t.nodes[*k].press).collect();
                for (n, j) in k.iter().enumerate() { (t.nodes[*j].place.0, t.nodes[*j].place.1) = (n as i32 + 1, k.len() as i32); }
            }
        }
        t
    }
    /// The number of what this does, if it's told.
    pub(crate) fn told_as(&self, a: Act) -> Option<u64> { self.spoken.iter().find(|s| s.act == a).map(|s| s.id) }
    pub(crate) fn meant(&self, id: u64) -> Option<(Act, R)> { self.spoken.iter().find(|s| s.id == id).map(|s| (s.act, s.r)) }
    /// Drawn anew first: what was drawn before may speak of rows that are gone.
    pub fn describe(&mut self) -> Tree {
        self.cv.listen = true;
        self.render();
        self.as_drawn()
    }
    /// The same, right after it was drawn.
    pub fn as_drawn(&mut self) -> Tree {
        if !self.cv.listen { return self.describe(); }
        // The menu hides everything else, for the mouse too.
        if let Some(m) = self.menu.clone() {
            let mut t = Tree::new("Shimatsu", self.cv.full());
            self.spoken.clear();
            let up = t.add(0, Node::new(id("menu"), Role::Menu, "Shimatsu", R::default()));
            t.focus = up;
            for (k, (name, _)) in m.items.iter().enumerate() {
                let a = Act::Menu(k);
                let r = self.hits.iter().rev().find(|h| h.1 == a).map_or(R::default(), |h| h.0);
                let i = t.add(up, Node { press: true, place: (k as i32 + 1, m.items.len() as i32, 0), ..Node::new(self.number(a), Role::Item, name, r) });
                self.spoken.push(Spoken { id: t.nodes[i].id, act: a, r });
                if m.sel == Some(k) { t.focus = i; }
            }
            return t;
        }
        let mut t = self.compose("Shimatsu");
        let at = if self.finding { Some(Act::Find) } else { self.keyboard }.or(match self.page { Page::Programs if !self.side => Some(Act::Pick(self.sel)), p => Some(Act::Page(p)) });
        if let Some(i) = at.and_then(|a| self.told_as(a)) { t.focus = t.nodes.iter().position(|n| n.id == i).unwrap_or(0); }
        t.news = self.news_said();
        t
    }
    /// What to say aloud, and what it is about: said again only when that changes, not with every second that is counted.
    fn news_said(&self) -> (u64, String) {
        let all = |s: String| (id(&s), s);
        if self.sure.is_some() { return all(self.foot_said.clone()); }
        if let Some(s) = &self.stage {
            let of = match s { Stage::Hung { name, ask, .. } => format!("hung {name} {ask}"), Stage::Running { name, quiet, raised, .. } => format!("running {name} {quiet} {raised}"), s => format!("{s:?}") };
            return (id((of, self.stopping)), if self.foot_said.is_empty() { self.head_said.clone() } else { self.foot_said.clone() });
        }
        if let Some(w) = &self.watching { return (id(match w { Watching::Setup { name, .. } => format!("setup {name}"), w => format!("{w:?}") }), self.head_said.clone()); }
        if let Some(g) = &self.going { return (id(("going", &g.key)), self.foot_said.clone()); }
        if self.copied.is_some_and(|c| c.1.elapsed().as_secs_f32() < 1.5) { return (id(("copied", self.copied.map(|c| c.0))), tr("Copied").into()); }
        let notice = self.notice.as_deref().map(said).unwrap_or_default();
        match self.page {
            Page::Leftovers if self.cleaned.is_some() || !self.done.is_empty() => {
                let mut v = vec![self.head_said.clone()];
                for d in &self.done { if let Outcome::Still(w) | Outcome::Not(w) = &d.outcome { v.push(fill("{name}: {why}", &[("name", &d.program.name), ("why", &said(w))])); } }
                if !self.stays.is_empty() { v.push(count("{n} things stayed where they were:", self.stays.len() as u64, &[])); }
                for (what, why) in self.stays.iter().take(3) { v.push(fill("{what}. {why}||a file or key, and why it stayed", &[("what", &said(what)), ("why", &said(why))])); }
                v.push(notice);
                all(v.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" "))
            }
            Page::Watch if self.watched.is_some() => all(format!("{} {notice}", self.head_said).trim().to_string()),
            Page::Settings if self.problems.as_ref().is_some_and(|p| p.stuck) => all(tr("That didn't work, so nothing has changed. Another program may be using the list. Wait a moment and try again.").into()),
            Page::Settings if self.addons.is_some() && !self.addon_status.is_empty() => all(said(&self.addon_status)),
            Page::Settings if notice.is_empty() && self.always.failed => all(self.always.words().to_string()),
            Page::Settings if notice.is_empty() && self.update.is_some() => all(self.update_words()),
            Page::Programs if notice.is_empty() && self.loading => all(tr("Reading the list of programs…").into()),
            Page::Programs if notice.is_empty() && !self.find.is_empty() => { let n = self.shown().len(); all(if n == 0 { tr("No program matches.").into() } else { count("{n} programs", n as u64, &[]) }) }
            _ => all(notice),
        }
    }

    // ---- what a reader asks for ----

    /// Does what a screen reader asked, to the thing with this number. The window is drawn first: a number that means nothing
    /// any more, or something that is off, is left alone.
    pub fn told(&mut self, what: usize, id: u64) {
        let t = self.describe();
        let Some((a, r)) = self.meant(id) else { return };
        if t.nodes.iter().any(|n| n.id == id && n.dead) { return; }
        if self.place_for(a).is_none() { self.bring(r); self.render(); }
        match what {
            ax::PRESS => { self.click(a); }
            ax::TICK => { self.click(if let Act::Pick(i) = a { Act::Tick(i) } else { a }); }
            ax::FOCUS => match a {
                Act::Menu(k) => if let Some(m) = &mut self.menu { m.sel = Some(k); },
                Act::Find => { self.click(a); }
                a => { self.finding = false; self.keyboard = Some(a); }
            },
            ax::WRITE if a == Act::Find => {
                let s = ax::text();
                self.click(a);
                if !self.finding { return; }
                self.find.clear();
                self.typed('\u{8}');
                for c in s.chars() { self.typed(c); }
            }
            _ => {}
        }
    }
    /// A point where the mouse would press this, and nothing that lies over it.
    pub(crate) fn place_for(&self, a: Act) -> Option<(i32, i32)> {
        self.hits.iter().filter(|h| h.1 == a).find_map(|(r, _)| [(4, 4), (6, 4), (2, 4), (7, 4), (1, 4), (4, 1), (4, 7)].iter().map(|(x, y)| (r.x + r.w * x / 8, r.y + r.h * y / 8)).find(|(x, y)| self.at(*x, *y) == Some(a)))
    }
    /// The mouse goes down there and up again.
    fn click(&mut self, a: Act) -> bool {
        let Some((x, y)) = self.place_for(a) else { return false };
        let (was, asked) = (self.number(a), self.sure.is_some());
        self.mouse_down(x, y);
        self.mouse_up(x, y);
        self.hold(a, was, asked);
        true
    }
    /// A reader's keyboard stays where it was after a press, as in any other program. Never on what removes something: pressed
    /// twice by mistake it would be done twice. A question puts it on the answer that keeps everything.
    pub(super) fn hold(&mut self, a: Act, was: u64, asked: bool) {
        if !self.cv.listen || self.menu.is_some() || self.finding { return; }
        if self.sure.is_some() && !asked { self.keyboard = Some(Act::EraseNo); return; }
        let harmless = matches!(a, Act::Tick(_) | Act::ItemTick(..) | Act::GroupTick(_) | Act::Group(_) | Act::Item(..) | Act::HRow(_) | Act::WRow(_) | Act::Theme(_) | Act::Set(..) | Act::Filter(_) | Act::Page(_) | Act::Start(_) | Act::Copy(_) | Act::Open(_));
        if harmless && self.number(a) == was { self.keyboard = Some(a); }
    }
    /// Scrolls until what was drawn there is in the middle of the page, or of the pane.
    fn bring(&mut self, r: R) {
        let (at, scale) = ((r.y + r.h / 2) as f32, self.cv.scale);
        if let Some(d) = self.details.filter(|d| r.x >= d.x && r.x < d.right()) { self.detail_by((at - (d.y + d.h / 2) as f32) / scale); return; }
        self.scroll = (self.scroll + (at - ((self.p(TOP) + self.cv.h) / 2) as f32) / scale).clamp(0.0, self.room);
    }
    /// The program picked with the arrow keys stays in sight.
    pub(super) fn follow_keys(&mut self) {
        let (Some(at), h) = (self.shown().iter().position(|&i| i == self.sel), self.list_h) else { return };
        if h <= 0.0 { return; }
        let y = at as f32 * 43.0;
        self.scroll = self.scroll.min(y).max(y + 43.0 - h).max(0.0);
    }
}
/// The same act without its place in the list.
fn kind(a: Act) -> Act {
    match a {
        Act::Pick(_) => Act::Pick(0), Act::Tick(_) => Act::Tick(0), Act::Visibility(_) => Act::Visibility(0), Act::Item(..) => Act::Item(0, 0), Act::ItemTick(..) => Act::ItemTick(0, 0), Act::Group(_) => Act::Group(0), Act::GroupTick(_) => Act::GroupTick(0),
        Act::HRow(_) => Act::HRow(0), Act::Undo(_) => Act::Undo(0), Act::Erase(_) => Act::Erase(0), Act::WRow(_) => Act::WRow(0), Act::TurnItem(_) => Act::TurnItem(0), Act::Start(_) => Act::Start(0), Act::ShowRecord(_) => Act::ShowRecord(0), Act::DropRecord(_) => Act::DropRecord(0), Act::Manage(_) => Act::Manage(0), Act::Menu(_) => Act::Menu(0),
        a => a,
    }
}
fn is_row(a: Act) -> bool { matches!(a, Act::Pick(_) | Act::Item(..) | Act::Group(_) | Act::HRow(_) | Act::WRow(_) | Act::ShowRecord(_) | Act::Start(_)) }
