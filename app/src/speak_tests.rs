// SPDX-License-Identifier: GPL-3.0-only

//! What a screen reader is told, and that its press is a click and nothing more: the same questions, the same refusals.
//! No window, nobody behind it: what it would ask for comes out at the end.
use super::words_tests::{known, leftovers};
use super::*;
use crate::access::{self as ax, Node, Tree};
use shimatsu_list::watch::Record;
use std::sync::{atomic::AtomicBool, mpsc, Arc};

fn window() -> (App, mpsc::Receiver<Ask>, mpsc::Sender<News>) {
    let ((ask, asked), (tell, news)) = (mpsc::channel(), mpsc::channel());
    let mut a = App::with_live(1.0, Live { ask, news, quit: Arc::new(AtomicBool::new(false)), stop: Arc::new(AtomicBool::new(false)), hurry: Arc::new(AtomicBool::new(false)) });
    while asked.try_recv().is_ok() {}
    a.loading = false;
    a.cv.resize(1320, 812);
    (a, asked, tell)
}
fn demo() -> App { let mut a = App::new(1.0); a.cv.resize(1320, 812); a }
fn past(job: &str) -> Past { Past { color: 0, name: format!("Lantern {job}"), what: "Leftovers".into(), bytes: 1, left: String::new(), job: Some(job.into()), things: vec![] } }
fn named<'a>(t: &'a Tree, role: Role, name: &str) -> &'a Node { t.nodes.iter().find(|n| n.role == role && n.name == name).unwrap_or_else(|| panic!("no {role:?} {name}: {:#?}", t.nodes.iter().map(|n| (n.role, &n.name)).collect::<Vec<_>>())) }
fn number(a: &mut App, act: Act) -> u64 { a.describe(); a.told_as(act).unwrap_or_else(|| panic!("{act:?} isn't told")) }
/// All that a press could have changed.
fn state(a: &App) -> String {
    let after = |x: &After| match x { After::Command(n) => format!("command {n}"), After::Title => "title".into(), After::Quit => "quit".into(), After::Show(s) => format!("show {s}"), After::PickSetup => "pick".into(), After::RemoveMe => "remove me".into(), After::Copy(s) => format!("copy {s}"), After::SaveList => "list".into(), After::Web => "web".into(), After::Save => "save".into(), After::RunSetup(_) => "setup".into(), After::Release(s) => format!("release {s}"), After::Regedit(s) => format!("regedit {s}") };
    format!("{} {:?} {} {:?} {:?} {:?} {:?} {:?} {} {} {:?} {} {} {:?} {:?} {} {:?} {:?}", known(a), a.page, a.sel, a.item, a.wsel, a.opened, a.stage.as_ref().map(|s| format!("{s:?}")), a.menu.as_ref().map(|m| format!("{:?}", m.items)), a.finding, a.filter, a.queue, a.side, a.theme, a.legal, a.going.as_ref().map(|g| &g.key), a.stopping, a.groups.iter().map(|g| g.open).collect::<Vec<_>>(), a.after.iter().map(after).collect::<Vec<_>>())
}
/// Where the mouse would find it, looked for without the code that is tested.
fn point(a: &App, act: Act) -> Option<(i32, i32)> { a.hits.iter().filter(|h| h.1 == act).flat_map(|h| (h.0.y..h.0.bottom()).step_by(3).flat_map(|y| (h.0.x..h.0.right()).step_by(3).map(move |x| (x, y)))).find(|(x, y)| a.at(*x, *y) == Some(act)) }

const PAGES_ALL: [Page; 6] = [Page::Programs, Page::Leftovers, Page::Watch, Page::History, Page::Startup, Page::Settings];

#[test]
fn a_readers_press_is_a_click() {
    let ready = |p: Page| { let mut a = demo(); a.act(Act::Page(p)); if p == Page::Leftovers { a.groups = leftovers(); } a.render(); a };
    let mut pressed = 0;
    for p in PAGES_ALL {
        let mut first = ready(p);
        first.describe();
        let all: Vec<(u64, Act)> = first.spoken.iter().map(|s| (s.id, s.act)).collect();
        assert!(all.len() > 8, "{p:?}");
        for (id, act) in all {
            let (mut told, mut clicked) = (ready(p), ready(p));
            let Some((x, y)) = point(&clicked, act) else { continue };
            told.told(ax::PRESS, id);
            clicked.mouse_down(x, y);
            clicked.mouse_up(x, y);
            assert_eq!(state(&told), state(&clicked), "{p:?} {act:?}");
            pressed += 1;
        }
    }
    assert!(pressed > 120, "{pressed}");
}
/// Two different things never have one number, or a press could reach the wrong one.
#[test]
fn every_control_has_its_own_number() {
    for p in PAGES_ALL {
        let mut a = demo();
        a.act(Act::Page(p));
        if p == Page::Leftovers { a.groups = leftovers(); }
        a.describe();
        for s in &a.spoken { assert!(a.spoken.iter().all(|o| o.id != s.id || o.act == s.act), "{p:?} {:?}", s.act); }
    }
}
#[test]
fn it_says_what_things_are_and_how_they_stand() {
    let mut a = demo();
    let t = a.describe();
    assert!(t.nodes.iter().any(|n| matches!(n.role, Role::Heading(_)) && n.name == "Programs"));
    assert_eq!(named(&t, Role::Tab, "Programs").chosen, Some(true));
    assert_eq!(named(&t, Role::Tab, "History").chosen, Some(false));
    let list = t.nodes.iter().position(|n| n.role == Role::List).unwrap();
    let rows: Vec<&Node> = t.nodes[list].kids.iter().map(|k| &t.nodes[*k]).collect();
    assert_eq!(rows.len(), a.shown().len());
    assert_eq!(rows.iter().filter(|r| r.chosen == Some(true)).count(), 1);
    assert_eq!((rows[1].place.0, rows[1].place.1), (2, rows.len() as i32));
    assert_eq!(t.nodes[t.focus].id, rows[a.sel].id);
    let ticked = a.progs.iter().find(|p| p.ticked).unwrap().name.clone();
    assert_eq!(named(&t, Role::Switch, &ticked).on, Some(true));
    // Neither ticked nor empty: some of it.
    a.act(Act::Page(Page::Leftovers));
    a.groups = leftovers();
    let id = number(&mut a, Act::GroupTick(0));
    let t = a.describe();
    let group = t.nodes.iter().find(|n| n.id == id).unwrap();
    assert!(group.half && group.on == Some(false));
    let row = a.told_as(Act::Group(0)).unwrap();
    assert_eq!(t.nodes.iter().find(|n| n.id == row).unwrap().open, Some(true));
    // One of several, with the name of what it's a choice of.
    a.act(Act::Page(Page::Settings));
    let t = a.describe();
    for name in ["Theme", "Animations", "Updates"] {
        let g = t.nodes.iter().find(|n| n.role == Role::Panel && n.name == name).unwrap();
        assert_eq!(g.kids.iter().filter(|k| t.nodes[**k].chosen == Some(true)).count(), 1, "{name}");
    }
}
/// The same picture with a reader and without.
#[test]
fn listening_changes_nothing_that_is_seen() {
    for p in PAGES_ALL {
        let mut a = demo();
        a.act(Act::Page(p));
        if p == Page::Leftovers { a.groups = leftovers(); }
        a.page_at = None;
        a.smooth = false;
        a.render();
        let hits = a.hits.clone();
        let before = a.cv.pixels().to_vec();
        a.cv.listen = true;
        a.render();
        assert!(before == a.cv.pixels(), "{p:?}");
        assert_eq!(hits, a.hits, "{p:?}");
    }
}
/// A number is of what the reader was told, not of the place it stood at.
#[test]
fn a_number_never_comes_to_mean_another_thing() {
    let mut a = demo();
    let (tick, first) = (number(&mut a, Act::Tick(0)), a.progs[0].name.clone());
    let gone = a.progs.remove(0);
    let before = state(&a);
    a.told(ax::PRESS, tick);
    assert_eq!(state(&a), before);
    a.progs.push(gone);
    a.told(ax::PRESS, tick);
    assert!(a.progs.last().unwrap().ticked && a.progs.last().unwrap().name == first);
    // The button that removes what is ticked is another one as soon as something else is ticked.
    let all = number(&mut a, Act::Uninstall);
    let i = a.progs.iter().position(|p| !p.ticked && App::tickable(p)).unwrap();
    a.progs[i].ticked = true;
    let before = state(&a);
    a.told(ax::PRESS, all);
    assert_eq!(state(&a), before);
    // And the one in the pane, when another program is picked.
    let one = number(&mut a, Act::UninstallOne);
    a.sel = (a.sel + 1) % a.progs.len();
    let before = state(&a);
    a.told(ax::PRESS, one);
    assert_eq!(state(&a), before);
}
/// What is ticked but not shown is shown first, and wants a second press. For a reader too.
#[test]
fn what_is_hidden_wants_a_second_press() {
    let (mut a, _asked, _t) = window();
    a.progs = demo().progs;
    for p in &mut a.progs { p.ticked = p.name == "Quill PDF" || p.name == "Harbor Chess"; }
    a.find = "quill".into();
    let id = number(&mut a, Act::Uninstall);
    a.told(ax::PRESS, id);
    assert!(!a.busy() && a.find.is_empty() && a.notice.is_some());
    // Nor is the keyboard left on it, where Enter would do it at once.
    assert_eq!(a.keyboard, None);
    assert!(a.describe().news.1.contains("press Uninstall again"));
}
#[test]
fn nothing_goes_for_good_without_the_question() {
    let (mut a, asked, _t) = window();
    a.page = Page::History;
    a.history = vec![past("1"), past("2")];
    a.opened = Some(1);
    a.describe();
    assert_eq!(a.told_as(Act::EraseYes), None);
    let id = number(&mut a, Act::Erase(1));
    a.told(ax::PRESS, id);
    assert!(asked.try_recv().is_err());
    // The question is said, and the keyboard stands on the answer that keeps it.
    let t = a.describe();
    assert!(!t.news.1.is_empty());
    assert_eq!(a.keyboard, Some(Act::EraseNo));
    assert_eq!(Some(t.nodes[t.focus].id), a.told_as(Act::EraseNo));
    // An answer to this question is none to another one.
    let yes = number(&mut a, Act::EraseYes);
    a.sure = Some(vec![0]);
    a.told(ax::PRESS, yes);
    assert!(asked.try_recv().is_err() && a.sure.is_some());
    a.sure = Some(vec![1]);
    a.told(ax::PRESS, yes);
    assert!(matches!(asked.try_recv(), Ok(Ask::Erase(v)) if v == ["2"]));
}
/// While something is removed the other pages and buttons are off, and say so.
#[test]
fn what_is_off_cannot_be_pressed() {
    let (mut a, asked, _t) = window();
    a.page = Page::History;
    a.history = vec![past("1"), past("2")];
    let ids: Vec<(Act, u64)> = [Act::Page(Page::Settings), Act::HRow(0), Act::Undo(0), Act::EraseAll].map(|x| (x, number(&mut a, x))).to_vec();
    a.stage = Some(Stage::Finding("Putting it into the box".into()));
    let before = state(&a);
    let t = a.describe();
    for (act, id) in ids {
        if let Some(n) = t.nodes.iter().find(|n| n.id == id) { assert!(n.dead, "{act:?}"); }
        a.told(ax::PRESS, id);
        assert_eq!(state(&a), before, "{act:?}");
    }
    assert!(asked.try_recv().is_err());
    // What another program still uses can't be ticked.
    let mut a = demo();
    a.act(Act::Page(Page::Leftovers));
    a.groups = leftovers();
    a.describe();
    if let Some(id) = a.told_as(Act::ItemTick(0, 3)) { a.told(ax::PRESS, id); }
    assert!(!a.groups[0].items[3].ticked);
}
/// Behind an open menu nothing can be clicked: there a click only closes it.
#[test]
fn an_open_menu_covers_everything_else() {
    let mut a = demo();
    let (tick, row) = (number(&mut a, Act::Tick(0)), a.place_for(Act::Pick(0)).unwrap());
    a.right_click(row.0, row.1);
    let t = a.describe();
    assert!(t.nodes.iter().skip(1).all(|n| matches!(n.role, Role::Menu | Role::Item)), "{t:#?}");
    assert!(t.nodes.iter().filter(|n| n.role == Role::Item).count() > 2);
    let before = state(&a);
    a.told(ax::PRESS, tick);
    assert_eq!(state(&a), before);
}
/// "Still running" is asked about one program at a time: the answer for one is none for the next.
#[test]
fn an_answer_belongs_to_its_question() {
    let (mut a, asked, _t) = window();
    let hung = |ask, can_stop| Some(Stage::Hung { name: "Kite".into(), waiting: vec![], mins: 3, can_stop, ask });
    a.stage = hung(1, true);
    let (stop, wait) = (number(&mut a, Act::StopIt), number(&mut a, Act::Wait));
    a.stage = hung(2, true);
    a.told(ax::PRESS, stop);
    a.told(ax::PRESS, wait);
    assert!(asked.try_recv().is_err());
    a.stage = hung(1, false);
    a.told(ax::PRESS, stop);
    assert!(asked.try_recv().is_err(), "one with administrator rights can't be stopped");
    a.stage = hung(1, true);
    a.told(ax::PRESS, stop);
    assert!(matches!(asked.try_recv(), Ok(Ask::Hang(false, 1))));
}
/// A window that waits for one of Windows' own boxes takes no clicks.
#[test]
fn a_window_that_waits_takes_nothing() {
    use windows_sys::Win32::UI::{Input::KeyboardAndMouse::EnableWindow, WindowsAndMessaging::{CreateWindowExW, DestroyWindow}};
    unsafe {
        let h = CreateWindowExW(0, windows_sys::w!("STATIC"), std::ptr::null(), 0, 0, 0, 10, 10, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
        assert!(ax::takes_clicks(h));
        EnableWindow(h, 0);
        assert!(!ax::takes_clicks(h));
        DestroyWindow(h);
        assert!(!ax::takes_clicks(h));
    }
}
/// Rows further down are told as well, and a press scrolls there first, as a person would.
#[test]
fn rows_out_of_sight_are_told_and_reached() {
    let mut a = demo();
    a.cv.resize(1320, 420);
    let last = *a.shown().iter().rev().find(|i| App::tickable(&a.progs[**i])).unwrap();
    assert!({ a.render(); a.spot(Act::Tick(last)).is_none() });
    let id = number(&mut a, Act::Tick(last));
    let was = a.progs[last].ticked;
    a.told(ax::PRESS, id);
    assert!(a.progs[last].ticked != was && a.scroll > 0.0);
    // The arrow keys take the list with them.
    let mut a = demo();
    a.cv.resize(1320, 420);
    a.render();
    for _ in 0..a.progs.len() { a.key(0x28, false); a.render(); }
    assert!(a.spot(Act::Pick(a.sel)).is_some());
}
#[test]
fn news_is_said_once_and_whole() {
    let (mut a, _asked, _t) = window();
    let run = |secs| Some(Stage::Running { name: "Kite".into(), quiet: true, raised: false, secs });
    a.stage = run(3);
    let first = a.describe().news;
    assert!(first.1.contains("Kite"), "{first:?}");
    a.stage = run(4);
    assert_eq!(a.describe().news.0, first.0, "the seconds aren't read out");
    a.stage = Some(Stage::Hung { name: "Kite".into(), waiting: vec![], mins: 3, can_stop: true, ask: 1 });
    let next = a.describe().news;
    assert!(next.0 != first.0 && next.1.contains("Kite"));
    // It's over: what went, and what stayed and why.
    a.stage = None;
    a.page = Page::Leftovers;
    a.cleaned = Some((3, 5 << 20));
    a.stays = vec![("Lantern's folder".into(), "Another program has it open.".into())];
    let done = a.describe().news;
    assert!(done.0 != next.0 && done.1.contains("Lantern's folder") && done.1.contains("Another program has it open"), "{done:?}");
    // A fault, on any page.
    a.page = Page::Watch;
    a.notice = Some("That didn't work.".into());
    assert_eq!(a.describe().news.1, "That didn't work.");
}
/// A reader's keyboard stays on a tick after it's pressed, and never on what removes something.
#[test]
fn the_keyboard_stays_only_where_it_does_no_harm() {
    let mut a = demo();
    let id = number(&mut a, Act::Tick(0));
    a.told(ax::PRESS, id);
    assert_eq!(a.keyboard, Some(Act::Tick(0)));
    a.act(Act::Page(Page::Leftovers));
    a.groups = leftovers();
    let id = number(&mut a, Act::CleanUp);
    a.told(ax::PRESS, id);
    assert_eq!(a.keyboard, None);
    // Without a reader all is as it was.
    let mut a = demo();
    a.render();
    a.keyboard = Some(Act::Tick(0));
    a.key(0x0D, false);
    assert_eq!(a.keyboard, None);
}
/// Space ticks the program the keyboard is on, and its row says that it is ticked.
#[test]
fn a_ticked_row_says_so() {
    let mut a = demo();
    let was = a.progs[a.sel].ticked;
    let on = |t: &Tree| t.nodes[t.focus].on;
    assert_eq!(on(&a.describe()), Some(was));
    a.key(0x20, false);
    assert_eq!(on(&a.describe()), Some(!was));
    let row = Act::Pick(a.sel);
    let id = number(&mut a, row);
    a.told(ax::TICK, id);
    assert_eq!(on(&a.describe()), Some(was));
}
/// Another page says which one it is, and an arrow doesn't lose the place of the keyboard there.
#[test]
fn the_keyboard_is_always_somewhere() {
    let mut a = demo();
    for (k, p) in [(0x34, Page::History), (0x35, Page::Startup), (0x36, Page::Settings)] {
        a.key(k, true);
        let t = a.describe();
        assert_eq!(Some(t.nodes[t.focus].id), a.told_as(Act::Page(p)));
        assert_eq!(t.nodes[t.focus].chosen, Some(true));
        for _ in 0..12 { a.tab(false); }
        let at = a.keyboard;
        a.describe();
        a.key(0x28, false);
        assert!(at.is_some() && a.keyboard == at, "{p:?}");
    }
}
#[test]
fn the_lists_of_the_watch_page_are_told() {
    let (mut a, asked, _t) = window();
    a.page = Page::Watch;
    a.records = (1..40).map(|i| Record { name: format!("Kite {i}"), start: i, end: i, file: format!(r"C:\made up\{i}-0.txt").into(), ..Record::default() }).collect();
    let id = number(&mut a, Act::ShowRecord(38));
    let t = a.describe();
    assert!(t.nodes.iter().find(|n| n.id == id).unwrap().name.contains("Kite 39"));
    a.told(ax::PRESS, id);
    assert!(asked.try_iter().any(|x| matches!(x, Ask::ShowWatched(f) if f.ends_with("39-0.txt"))));
}
