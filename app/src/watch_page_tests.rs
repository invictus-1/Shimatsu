// SPDX-License-Identifier: GPL-3.0-only

//! The Watch page and the Settings rows about watching, pressed and drawn the way a person might. No window, nobody
//! behind it: what it would ask for comes out at the end. `Act::Set` is never pressed for real here, it would turn it on.
use super::*;
use crate::tray::State;
use shimatsu_list::watch::{Auto, Record};
use std::sync::{atomic::AtomicBool, mpsc, Arc};

fn window(w: i32, h: i32, scale: f32) -> (App, mpsc::Receiver<Ask>, mpsc::Sender<News>) {
    let ((ask, asked), (tell, news)) = (mpsc::channel(), mpsc::channel());
    let mut a = App::with_live(scale, Live { ask, news, quit: Arc::new(AtomicBool::new(false)), stop: Arc::new(AtomicBool::new(false)), hurry: Arc::new(AtomicBool::new(false)) });
    while asked.try_recv().is_ok() {}
    a.loading = false;
    a.cv.resize(w, h);
    (a, asked, tell)
}
const ON: State = State { can: true, admin: false, on: true, barred: false, paused: false, runs: true, failed: false };
fn list(name: &str, start: u64) -> Record { Record { name: name.into(), start, end: start, auto: Auto::Seen, file: format!(r"C:\made up\{start}-0.txt").into(), ..Record::default() } }
fn program(name: &str) -> shimatsu_list::Program {
    use shimatsu_list::{Broken, From, Role};
    let key = shimatsu_core::names::w(&format!(r"\REGISTRY\USER\S\SOFTWARE\MICROSOFT\WINDOWS\CURRENTVERSION\UNINSTALL\{name}"));
    shimatsu_list::Program { from: From::Setup, keys: vec![key], name: name.into(), maker: String::new(), version: String::new(), day: None, about: false, used: None, home: None, told: false, outside: None, unplugged: false, claims: None, icon: String::new(), only_me: true, remove: "x.exe".into(), quiet: String::new(), broken: Broken::None, hidden: None, role: Role::Own, guarded: false }
}
fn shown(name: &str, p: Option<shimatsu_list::Program>) -> live::Watched { live::Watched { rec: Record { file: shimatsu_list::watch::folder().join("5-0.txt"), ..list(name, 5) }, program: p, found: vec![], bytes: 0 } }
fn opened(asked: &mpsc::Receiver<Ask>) -> Vec<String> { asked.try_iter().filter_map(|a| match a { Ask::ShowWatched(f) => Some(f.file_name().unwrap().to_string_lossy().into_owned()), _ => None }).collect() }

/// A click on the window brings it to the front, and that reads the lists again. The new one comes on top while the
/// button is still down, or while the menu is open.
#[test]
fn a_new_list_never_takes_the_place_of_the_one_clicked() {
    for menu in [false, true] {
        let (mut a, asked, tell) = window(1320, 812, 1.0);
        a.page = Page::Watch;
        a.records = vec![list("Lantern", 20), list("Kite", 10)];
        a.render();
        let (x, y) = a.spot(Act::ShowRecord(0)).unwrap();
        a.mouse_move(x, y);
        if menu { a.right_click(x, y); a.render(); } else { a.mouse_down(x, y); }
        tell.send(News::Records(vec![list("Maple", 30), list("Lantern", 20), list("Kite", 10)])).unwrap();
        a.news();
        // Either before or after it's drawn again.
        for drawn in [false, true] {
            if drawn { a.render(); }
            if menu { a.key(0x28, false); a.key(0x0D, false); } else { if drawn { a.mouse_down(x, y + 400); } a.mouse_up(x, y); }
            assert!(opened(&asked).iter().all(|f| f == "20-0.txt"), "menu {menu}, drawn {drawn}");
        }
    }
}
/// Reading them again without anything new takes nothing out of the person's hand.
#[test]
fn the_same_lists_again_change_nothing() {
    let (mut a, asked, tell) = window(1320, 812, 1.0);
    a.page = Page::Watch;
    a.records = vec![list("Lantern", 20), list("Kite", 10)];
    a.render();
    let (x, y) = a.spot(Act::ShowRecord(1)).unwrap();
    a.mouse_down(x, y);
    tell.send(News::Records(a.records.clone())).unwrap();
    a.news();
    a.mouse_up(x, y);
    assert_eq!(opened(&asked), ["10-0.txt"]);
}
/// The list took its time, and the person has begun to remove something. The questions about that are on the other pages,
/// and the pages can't be changed meanwhile.
#[test]
fn a_list_that_comes_late_does_not_cover_a_removal() {
    let (mut a, _asked, tell) = window(1320, 812, 1.0);
    a.records = vec![list("Lantern", 20)];
    a.page = Page::Watch;
    a.act(Act::ShowRecord(0));
    a.act(Act::Page(Page::Programs));
    a.real = vec![program("Kite")];
    a.progs = vec![prog_of(0, &a.real[0])];
    a.act(Act::UninstallOne);
    assert!(a.stage.is_some());
    tell.send(News::Watched(shown("Lantern", None))).unwrap();
    a.news();
    assert_eq!(a.page, Page::Programs);
}
/// Its message was clicked while Shimatsu was open: the program isn't in the window's list yet. "Uninstall it" must never
/// become "take it all back", which skips its own uninstaller.
#[test]
fn an_installed_program_is_never_taken_back_by_force() {
    let (mut a, asked, tell) = window(1320, 812, 1.0);
    a.page = Page::Watch;
    a.show_noted("5-0.txt");
    tell.send(News::Watched(shown("Lantern", Some(program("Lantern"))))).unwrap();
    a.news();
    assert!(a.watched.is_some());
    a.act(Act::TakeBack);
    assert!(!asked.try_iter().any(|x| matches!(x, Ask::TakeBack(_))));
    // Once it's read, the button works.
    a.stage = None;
    if a.watched.is_none() { return; }
    tell.send(News::Listed(vec![program("Lantern")])).unwrap();
    a.news();
    a.act(Act::TakeBack);
    assert!(asked.try_iter().any(|x| matches!(x, Ask::Remove(p, _, false) if p[0].name == "Lantern")));
}
/// A double click asks once. What comes late is only shown while the person still waits for it.
#[test]
fn a_list_is_asked_for_once_and_shown_while_waited_for() {
    let (mut a, asked, tell) = window(1320, 812, 1.0);
    a.page = Page::Watch;
    a.show_noted("5-0.txt");
    a.show_noted("5-0.txt");
    a.show_noted(r"..\5-0.txt");
    a.show_noted("5-0.txt\u{0}");
    assert_eq!(opened(&asked), ["5-0.txt", "5-0.txt"]); // Each click on a message asks anew; only a row doesn't.
    a.records = vec![Record { file: shimatsu_list::watch::folder().join("5-0.txt"), ..list("Lantern", 5) }];
    a.act(Act::ShowRecord(0));
    a.act(Act::ShowRecord(0));
    assert_eq!(opened(&asked), ["5-0.txt"]);
    tell.send(News::Watched(shown("Lantern", None))).unwrap();
    a.news();
    assert!(a.watched.is_some());
    a.act(Act::KeepIt);
    tell.send(News::Watched(shown("Lantern", None))).unwrap();
    a.news();
    assert!(a.watched.is_none());
    // Gone meanwhile: said, and it can be asked for again.
    a.act(Act::ShowRecord(0));
    tell.send(News::Failed("That list isn't there any more.".into())).unwrap();
    a.news();
    assert!(a.notice.is_some());
    a.act(Act::ShowRecord(0));
    assert_eq!(opened(&asked).len(), 2);
}
#[test]
fn that_it_failed_is_said_until_something_changed() {
    let off = State { can: true, ..State::default() };
    let before = State { failed: true, ..off };
    assert!(off.after(before).failed && !ON.after(before).failed && !off.after(off).failed);
}
/// What scrolled under the title bar can't be pressed there, on any page.
#[test]
fn the_title_bar_stays_the_title_bar() {
    for (w, h, s) in [(1040, 600, 1.0), (1320, 620, 1.0), (1980, 1000, 1.5)] {
        let (mut a, _, _) = window(w, h, s);
        a.records = (0..60).map(|i| list("Kite", i)).collect();
        a.always = ON;
        a.starts = App::new(1.0).starts;
        a.history = App::new(1.0).history;
        for p in [Page::Settings, Page::Watch, Page::History, Page::Startup] {
            a.page = p;
            a.scroll = 0.0;
            a.render();
            let end = a.room;
            let mut at = 0.0;
            while at <= end {
                a.scroll = at;
                a.render();
                for x in (0..w).step_by(7) { for y in (0..a.p(TOP)).step_by(5) {
                    let hit = a.at(x, y);
                    assert!(matches!(hit, None | Some(Act::Min | Act::Max | Act::Close | Act::Find)), "{p:?} scrolled {at}, at {x} {y}: {hit:?}");
                } }
                at += 13.0;
            }
        }
    }
}
#[test]
fn a_reason_on_the_result_page_can_be_seen() {
    let (mut a, _, _) = window(1320, 812, 1.0);
    a.page = Page::Watch;
    a.watched = Some(shown("Lantern", None));
    a.render();
    let before = a.cv.pixels().to_vec();
    a.notice = Some("Lantern Tray stayed as it was. Windows said no.".into());
    a.render();
    assert!(a.cv.pixels() != &before[..]);
}
/// A portable one, or one started as administrator, beside the installed one that watches by itself.
#[test]
fn what_is_on_is_never_said_to_be_off() {
    for admin in [false, true] {
        let s = State { can: false, admin, ..ON };
        assert!(!s.words().starts_with("Only when"), "{}", s.words());
    }
}
/// Pictures of the Watch page and Settings at the edges, to be looked at: into the folder SHIMATSU_PICTURES names.
#[test]
fn every_size_and_every_name_can_be_drawn() {
    let dir = std::env::var_os("SHIMATSU_PICTURES").map(std::path::PathBuf::from);
    let odd = ["", " ", "\u{202e}gnp.exe", "A\r\nname on\ttwo lines", "𠮷𠮷𠮷 煤払い 掃除の道具 とても長い名前のプログラム 日本語版", "An extraordinarily long name for a program that somebody thought was a good idea, 2026 Professional Edition (64-bit) version 12.4.1187.0", "Kite"];
    for (w, h, s, what) in [(1040, 600, 1.0, "small"), (3120, 1800, 3.0, "300"), (1920, 1040, 3.0, "300-full-hd"), (1320, 812, 1.0, "plain")] {
        for (i, th) in [(0usize, "shinobi"), (1, "susuharai"), (5, "contrast")] {
            for n in [0usize, 1, 500] {
                if n != 500 && i != 1 { continue; }
                let (mut a, _, _) = window(w, h, s);
                a.theme = i;
                a.always = ON;
                a.records = (0..n).map(|k| Record { auto: [Auto::Seen, Auto::Later, Auto::No][k % 3], joined: k % 2 == 0, ..list(odd[(n + k - 1) % odd.len()], 1_797_200_000 - k as u64 * 7000) }).collect();
                a.page = Page::Watch;
                let mut snap = |a: &mut App, name: &str| { a.render(); if let Some(d) = &dir { let _ = std::fs::create_dir_all(d); a.cv.png(&d.join(format!("{what}-{th}-{name}.png"))); } };
                snap(&mut a, &format!("watch-{n}"));
                a.notice = Some("That list couldn't be read. It may have been deleted, or another program is using it.".into());
                a.scroll = 1e6;
                snap(&mut a, &format!("watch-{n}-end"));
                let foot = a.cv.h - a.p(FOOT);
                for x in (a.p(RAIL) + 4..w).step_by(9) { for y in (foot + 2..a.cv.h).step_by(5) { assert!(a.at(x, y).is_none(), "{what} {n}: {:?} under the line at the bottom", a.at(x, y)); } }
                if n > 0 { assert!(a.spot(Act::ShowRecord(n - 1)).is_some()); }
                a.notice = None;
                a.page = Page::Settings;
                a.scroll = 1e6;
                snap(&mut a, &format!("settings-{n}"));
                if n == 500 {
                    (a.page, a.scroll) = (Page::Watch, 0.0);
                    let long = Record { name: odd[5].into(), ..list("", 1_797_200_000) };
                    a.watched = Some(live::Watched { rec: long, program: None, found: vec![], bytes: 0 });
                    a.notice = Some("Kite Update stayed as it was. Windows doesn't let Shimatsu change it.".into());
                    snap(&mut a, "result");
                }
            }
        }
    }
}
/// The list of a setup just watched couldn't be kept: the worker says so right before it shows the result.
#[test]
fn that_the_list_could_not_be_kept_is_still_said() {
    let (mut a, _asked, tell) = window(1320, 812, 1.0);
    a.page = Page::Watch;
    a.watching = Some(Watching::Photo(false));
    tell.send(News::Failed("The list couldn't be kept: no room".into())).unwrap();
    tell.send(News::Watched(shown("Lantern", None))).unwrap();
    a.news();
    assert!(a.watched.is_some() && a.notice.is_some());
}
/// A list was asked for, and before it came a setup was dropped on the window. The old list isn't that setup's result.
#[test]
fn a_late_list_is_not_the_result_of_a_new_watch() {
    let (mut a, _asked, tell) = window(1320, 812, 1.0);
    a.page = Page::Watch;
    a.show_noted("5-0.txt");
    a.watch_setup(r"C:\made up\setup.exe".into(), String::new());
    tell.send(News::Watched(shown("Lantern", None))).unwrap();
    a.news();
    assert!(a.watched.is_none() && a.busy());
    a.watching = Some(Watching::Photo(false));
    tell.send(News::Watched(shown("Kite", None))).unwrap();
    a.news();
    assert!(a.watched.is_some() && !a.busy());
}
/// The program went some other way while its page was open. "Wait a moment" must not be all that ever comes.
#[test]
fn a_program_that_is_gone_meanwhile_does_not_wait_for_ever() {
    let (mut a, asked, tell) = window(1320, 812, 1.0);
    a.page = Page::Watch;
    a.show_noted("5-0.txt");
    tell.send(News::Watched(shown("Lantern", Some(program("Lantern"))))).unwrap();
    tell.send(News::Listed(vec![])).unwrap();
    a.news();
    let _ = opened(&asked);
    a.act(Act::TakeBack);
    assert_eq!(opened(&asked), ["5-0.txt"]);
    // Back, before it came: then it isn't shown any more.
    a.act(Act::KeepIt);
    tell.send(News::Watched(shown("Lantern", None))).unwrap();
    a.news();
    assert!(a.watched.is_none());
}

/// The list kept from last time is only shown. Nothing is removed by it, and nothing ticked on it stays ticked.
#[test]
fn the_kept_list_is_only_for_showing() {
    let (mut a, asked, tell) = window(1320, 812, 1.0);
    a.page = Page::Programs;
    tell.send(News::Kept(vec![program("Lantern"), program("Maple")])).unwrap();
    a.news();
    assert!(a.kept && a.progs.len() == 2);
    a.progs[0].ticked = true;
    a.begin(vec!["#0".into()]);
    assert!(!asked.try_iter().any(|x| matches!(x, Ask::Remove(..))), "removed by the kept list");
    assert!(a.notice.as_deref().is_some_and(|n| n.contains("checking the list")));
    // The fresh list: another program is in the same place, and nothing is ticked.
    tell.send(News::Listed(vec![program("Birch"), program("Lantern")])).unwrap();
    a.news();
    assert!(!a.kept && a.progs.iter().all(|p| !p.ticked));
    // Ticked on the fresh list, it stays ticked when the list is read again.
    a.progs[1].ticked = true;
    tell.send(News::Listed(vec![program("Lantern"), program("Birch")])).unwrap();
    a.news();
    assert_eq!(a.progs.iter().map(|p| (p.name.as_str(), p.ticked)).collect::<Vec<_>>(), [("Lantern", true), ("Birch", false)]);
    a.notice = None;
    a.begin(vec!["#0".into()]);
    assert!(asked.try_iter().any(|x| matches!(x, Ask::Remove(p, _, false) if p.len() == 1 && p[0].name == "Lantern")));
}
/// Windows' list changed: read again on the Programs page when nothing is going on, never in the middle of something.
#[test]
fn a_changed_list_is_read_again_when_nothing_goes_on() {
    let (mut a, asked, tell) = window(1320, 812, 1.0);
    a.page = Page::Programs;
    tell.send(News::Changed).unwrap();
    a.news();
    assert!(asked.try_iter().any(|x| matches!(x, Ask::List)));
    a.stage = Some(live::Stage::Looking("Lantern".into()));
    tell.send(News::Changed).unwrap();
    a.news();
    assert!(!asked.try_iter().any(|x| matches!(x, Ask::List)));
    a.stage = None;
    a.page = Page::History;
    tell.send(News::Changed).unwrap();
    a.news();
    assert!(!asked.try_iter().any(|x| matches!(x, Ask::List)));
}

/// The daily look asks once a day, and says something only if there's a newer Shimatsu. Nothing is downloaded by itself.
#[test]
fn updates_are_only_told() {
    use crate::{live::Up, update::Release};
    let (mut a, asked, tell) = window(1320, 812, 1.0);
    a.prefs.checked = 0;
    a.daily();
    assert!(matches!(asked.try_iter().collect::<Vec<_>>()[..], [Ask::Check(true)]));
    assert!(a.prefs.checked > 0 && a.after.iter().any(|x| matches!(x, After::Save)));
    a.daily();
    assert!(asked.try_recv().is_err(), "asked twice in a day");
    a.prefs = Prefs { updates: 1, checked: 0, ..Prefs::default() };
    a.daily();
    assert!(asked.try_recv().is_err(), "asked though Settings says only when asked");
    // Nothing new, or offline: the daily look says nothing.
    for u in [Up::Fresh(true), Up::Failed("Couldn't reach GitHub.".into(), true)] { tell.send(News::Update(u)).unwrap(); a.news(); assert!(a.notice.is_none() && a.update.is_none()); }
    let r = Release { version: "9.0.0".into(), notes: "## What's new\n- **Faster**".into(), page: "https://github.com/invictus-1/Shimatsu/releases/tag/v9.0.0".into(), setup: Some(("Shimatsu-Setup-9.0.0.exe".into(), "https://github.com/invictus-1/Shimatsu/releases/download/v9.0.0/Shimatsu-Setup-9.0.0.exe".into())), sig: Some("https://github.com/invictus-1/Shimatsu/releases/download/v9.0.0/Shimatsu-Setup-9.0.0.exe.sig".into()) };
    tell.send(News::Update(Up::Newer(r.clone(), true))).unwrap();
    a.news();
    assert!(a.notice.as_deref().is_some_and(|n| n.contains("9.0.0 is out")));
    assert!(!asked.try_iter().any(|x| matches!(x, Ask::Fetch(_))), "downloaded without a click");
    a.page = Page::Settings;
    a.render();
    a.act(Act::Install);
    let fetched = asked.try_iter().any(|x| matches!(x, Ask::Fetch(_)));
    let page = a.after.iter().any(|x| matches!(x, After::Release(_)));
    // Installed: downloaded and checked by the worker. Portable (as this test may run): its page opens instead.
    assert!(fetched != page);
    tell.send(News::Update(Up::Ready(crate::update::Receipt::sample()))).unwrap();
    a.news();
    assert!(a.after.iter().any(|x| matches!(x, After::RunSetup(_))));
    // Check now, once while it asks.
    a.update = None;
    a.act(Act::Check);
    a.act(Act::Check);
    assert_eq!(asked.try_iter().filter(|x| matches!(x, Ask::Check(false))).count(), 1);
}
/// Two messages quickly: Windows doesn't say which was clicked, so both lists are marked, and neither is opened for
/// the other. One message opens its own list.
#[test]
fn two_messages_quickly_mark_both_lists() {
    use shimatsu_list::watch::keep::Noted;
    let noted = |f: &str| Noted { key: String::new(), certain: 1, unsure: 0, name: "Lantern".into(), first: true, file: f.into() };
    let mut said = vec![];
    crate::tray::told(&mut said, &[noted("5-0.txt")]);
    crate::tray::told(&mut said, &[noted("6-0.txt"), noted("5-0.txt")]);
    let f = crate::tray::clicked(&mut said);
    assert_eq!(f, "5-0.txt|6-0.txt");
    assert!(said.is_empty());
    let (mut a, asked, _tell) = window(1320, 812, 1.0);
    a.page = Page::Programs;
    let at = |n: &str| shimatsu_list::watch::folder().join(n);
    a.records = vec![Record { file: at("6-0.txt"), ..list("Kite", 6) }, Record { file: at("5-0.txt"), ..list("Lantern", 5) }, Record { file: at("4-0.txt"), ..list("Bell", 4) }];
    a.show_noted(&f);
    assert_eq!(a.page, Page::Watch);
    assert!(opened(&asked).is_empty());
    assert_eq!(a.fresh, [at("5-0.txt"), at("6-0.txt")]);
    assert!(a.notice.as_deref().is_some_and(|n| n.contains('2')));
    a.render();
    // Leaving the page forgets the marks.
    a.act(Act::Page(Page::Programs));
    assert!(a.fresh.is_empty());
    // One message, one list; a name Shimatsu doesn't give is left out.
    crate::tray::told(&mut said, &[noted("7-0.txt")]);
    a.show_noted(&(crate::tray::clicked(&mut said) + r"|..\x.txt"));
    assert_eq!(opened(&asked), ["7-0.txt"]);
    assert!(a.fresh.is_empty());
}
/// A list can go on its own, from its row or from its page, and only into the box.
#[test]
fn one_list_can_be_deleted_into_the_box() {
    let (mut a, asked, tell) = window(1320, 812, 1.0);
    a.page = Page::Watch;
    a.records = vec![list("Kite", 6), list("Lantern", 5)];
    a.right_click(0, 0);
    a.menu = None;
    a.act(Act::DropRecord(1));
    assert!(asked.try_iter().any(|x| matches!(x, Ask::DropList(f) if f == a.records[1].file)));
    tell.send(News::Dropped("The list is in Shimatsu's box. History can bring it back.".into())).unwrap();
    a.news();
    assert!(a.notice.as_deref().is_some_and(|n| n.contains("box")));
    // From the list's own page: back to the lists.
    a.show_noted("5-0.txt");
    tell.send(News::Watched(shown("Lantern", None))).unwrap();
    a.news();
    a.render();
    assert!(a.hits.iter().any(|h| h.1 == Act::DropList));
    a.act(Act::DropList);
    assert!(a.watched.is_none());
    assert!(asked.try_iter().any(|x| matches!(x, Ask::DropList(f) if f.ends_with("5-0.txt"))));
}
/// At 300 % on a Full HD screen the list and its pane take turns; every button stays inside the window, and the
/// names in the list are there. At the usual size nothing of this happens.
#[test]
fn at_300_percent_nothing_runs_off_or_onto_something() {
    // Buttons keep the page's margins. One cut by the window's edge would reach it.
    let inside = |a: &App| a.hits.iter().filter(|h| h.0.w > 0 && h.0.h > 0 && matches!(h.1, Act::Set(..) | Act::Undo(_) | Act::Clear | Act::Uninstall | Act::UninstallOne | Act::CleanUp | Act::KeepAll | Act::EraseAll | Act::Filter(_) | Act::SaveList))
        .all(|h| h.0.x >= a.p(RAIL + PAD / 2.0) && h.0.right() <= a.cv.w - a.p(PAD / 2.0) && h.0.bottom() <= a.cv.h);
    for h in [1040, 1080] {
        let mut a = App::new(3.0);
        a.cv.resize(1920, h);
        a.render();
        assert!(a.narrow && !a.side && inside(&a));
        // A row is wide enough for a name: half the page and more.
        let (r, i) = a.hits.iter().find_map(|x| match x.1 { Act::Pick(i) if x.0.w > 0 => Some((x.0, i)), _ => None }).unwrap();
        assert!(r.w > a.cv.w / 2);
        // The filters are on the title's line, not over the title.
        let f = a.hits.iter().filter(|x| matches!(x.1, Act::Filter(_))).map(|x| x.0).collect::<Vec<_>>();
        assert!(f.len() == FILTERS.len() && f.iter().all(|r| r.x > a.p(PAD + 80.0) + a.p(RAIL)), "{:?}", f.iter().map(|r| r.x).collect::<Vec<_>>());
        a.act(Act::Pick(i));
        a.render();
        assert!(a.side && inside(&a) && a.spot(Act::Side(false)).is_some() && a.spot(Act::UninstallOne).is_some());
        assert!(!a.hits.iter().any(|x| matches!(x.1, Act::Pick(_)) && x.0.w > 0));
        a.key(0x1B, false);
        a.render();
        assert!(!a.side && a.spot(Act::Pick(i)).is_some());
        for p in [Page::Leftovers, Page::History, Page::Startup] {
            a.act(Act::Page(p));
            a.render();
            assert!(inside(&a), "{p:?}");
        }
        a.act(Act::Page(Page::Settings));
        a.render();
        let room = a.room;
        for k in 0..=8 { a.scroll = room * k as f32 / 8.0; a.render(); assert!(inside(&a), "Settings {k}"); }
    }
    let mut a = App::new(1.0);
    a.cv.resize(1320, 812);
    a.render();
    a.act(Act::Pick(1));
    a.render();
    assert!(!a.narrow && !a.side && a.spot(Act::Side(false)).is_none() && a.spot(Act::Find).is_some());
}
/// Registry Editor only at a whole key under one of the registry's roots, and only for a real leftover.
#[test]
fn registry_editor_opens_only_at_a_key() {
    use super::regkey;
    assert_eq!(regkey(r"Registry, HKEY_CURRENT_USER\Software\Made-up Lantern").as_deref(), Some(r"HKEY_CURRENT_USER\Software\Made-up Lantern"));
    assert_eq!(regkey(r"Registry, hkey_local_machine\SOFTWARE\Kite\").as_deref(), Some(r"hkey_local_machine\SOFTWARE\Kite"));
    for bad in [r"C:\Program Files\Lantern", "Registry, 1 entry", r"Registry, HKEY_CURRENT_USERX\Software", "Registry, HKEY_CURRENT_USER\\Soft\nware", r"Scheduled task, \Lantern"] { assert_eq!(regkey(bad), None, "{bad}"); }
    let (mut a, _asked, _tell) = window(1320, 812, 1.0);
    a.groups = App::new(1.0).groups;
    a.page = Page::Leftovers;
    a.item = (0, 0);
    a.groups[0].items[0].place = r"Registry, HKEY_CURRENT_USER\Software\Made-up Lantern".into();
    a.groups[0].items[0].folder = false;
    a.act(Act::Regedit(1));
    assert!(a.after.iter().any(|x| matches!(x, After::Regedit(k) if k == r"HKEY_CURRENT_USER\Software\Made-up Lantern")));
    // A folder has no such line.
    a.after.clear();
    a.groups[0].items[0].place = r"C:\made up\Lantern".into();
    a.act(Act::Regedit(1));
    assert!(a.after.is_empty());
}
