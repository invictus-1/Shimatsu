// SPDX-License-Identifier: GPL-3.0-only

//! What another language must never change: what is found, ticked, asked for and kept, and what a key does. And that
//! everything has room in each of them.
use super::*;
use crate::gfx::drawn;
use std::sync::{atomic::AtomicBool, mpsc, Arc};

const ALL: [Lang; 8] = [Lang::En, Lang::De, Lang::Es, Lang::Ru, Lang::Zh, Lang::Ja, Lang::Ko, Lang::Long];

fn window(w: i32, h: i32) -> (App, mpsc::Receiver<Ask>, mpsc::Sender<News>) {
    let ((ask, asked), (tell, news)) = (mpsc::channel(), mpsc::channel());
    let mut a = App::with_live(1.0, Live { ask, news, quit: Arc::new(AtomicBool::new(false)), stop: Arc::new(AtomicBool::new(false)), hurry: Arc::new(AtomicBool::new(false)) });
    while asked.try_recv().is_ok() {}
    a.loading = false;
    a.cv.resize(w, h);
    (a, asked, tell)
}
fn item(i: usize, place: &str, warn: &str, ticked: bool, locked: bool) -> Item {
    Item { name: format!("Lantern {i}"), place: place.into(), bytes: 5 << i, ticked, says: "Settings. This folder was made on 3 December 2026. It holds 2 settings files (12.3 MB). It's the folder the program was installed in.".into(), how: vec![], guess: String::new(), files: vec![], warn: warn.into(), folder: false, real: Some((0, i)), locked }
}
pub(super) fn leftovers() -> Vec<Group> {
    vec![Group { kind: 1, words: String::new(), open: true, items: vec![
        item(0, r"C:\Made up\Lantern", "", true, false),
        item(1, r"Registry, HKEY_CURRENT_USER\Software\Made-up Lantern", "", true, false),
        item(2, r"Scheduled task, \Lantern", "Not ticked, because it's yours. Tick it only if you want it gone.", false, false),
        item(3, "A service", "Another program still uses it, so it stays.", false, true),
    ] }]
}
/// Everything the window knows, without a word of it drawn.
pub(super) fn known(a: &App) -> String {
    let mut s = String::new();
    for p in &a.progs { s += &format!("{} {} {} {:?} {} {} {} {}\n", p.key, p.name, p.used, p.day, p.bytes, p.ticked, p.folder, p.tag as u8); }
    for g in &a.groups { for i in &g.items { s += &format!("{} {} {} {} {} {} {}\n", g.kind, i.name, i.place, i.says, i.warn, i.ticked, i.locked); } }
    for h in &a.history { s += &format!("{} {} {} {:?}\n", h.name, h.what, h.left, h.things); }
    for x in &a.starts { s += &format!("{} {} {} {}\n", x.name, x.program, x.how, x.on); }
    s + &format!("{:?} {:?} {} {}", a.notice, a.sure, a.hidden_text(), a.prefs.text())
}

/// The same presses in every language: the same is found, ticked, asked for and written down.
#[test]
fn another_language_changes_nothing_but_the_words() {
    let run = |l: Lang| {
        words::set(l);
        let mut out = vec![];
        // The made-up list, through every filter, a search and the removal of all that can be ticked.
        let mut a = App::new(1.0);
        a.cv.resize(1320, 812);
        for f in 0..FILTERS.len() { a.act(Act::Filter(f)); a.render(); out.push(format!("{f} {:?}", a.shown())); }
        a.act(Act::Filter(0));
        a.act(Act::Find);
        for c in "ma".chars() { a.typed(c); }
        out.push(format!("{:?}", a.shown()));
        a.find.clear();
        a.act(Act::Visibility(2));
        out.push(known(&a));
        for p in [Page::Leftovers, Page::Watch, Page::History, Page::Startup, Page::Settings] { a.act(Act::Page(p)); a.render(); out.push(format!("{:?}", a.stops().map(|s| s.1).collect::<Vec<_>>())); }
        a.act(Act::Page(Page::Leftovers));
        a.act(Act::GroupTick(0));
        a.act(Act::CleanUp);
        a.render();
        out.push(known(&a));
        // What the worker is really asked for.
        let (mut a, asked, _tell) = window(1320, 812);
        a.groups = leftovers();
        a.act(Act::Page(Page::Leftovers));
        a.render();
        a.act(Act::ItemTick(0, 3));
        a.act(Act::ItemTick(0, 2));
        a.render();
        out.push(known(&a));
        out.push(a.groups[0].items.iter().map(|i| format!("{:?} {}", regkey(&i.place), location(&i.place))).collect());
        a.act(Act::CleanUp);
        let sent: Vec<String> = asked.try_iter().map(|q| match q { Ask::Clean(v) => format!("clean {v:?}"), _ => "something else".into() }).collect();
        assert!(sent.iter().any(|s| s == "clean [(0, [0, 1, 2])]"), "{l:?}: {sent:?}");
        out.push(sent.concat());
        out
    };
    let english = run(Lang::En);
    for l in ALL {
        for (i, (got, want)) in run(l).iter().zip(&english).enumerate() { assert_eq!(got, want, "{l:?}, step {i}"); }
    }
}

/// The question before anything goes for good: Enter alone never says yes, and the way back stays the main button.
#[test]
fn enter_means_the_same_in_every_language() {
    for l in ALL {
        words::set(l);
        for one in [true, false] {
            let mut a = App::new(1.0);
            a.cv.resize(1320, 812);
            a.act(Act::Page(Page::History));
            a.render();
            let had = a.history.len();
            a.act(if one { Act::Erase(1) } else { Act::EraseAll });
            a.render();
            let asks: Vec<Act> = a.stops().map(|s| s.1).filter(|x| matches!(x, Act::EraseYes | Act::EraseNo)).collect();
            assert_eq!(asks, [Act::EraseYes, Act::EraseNo], "{l:?}");
            // Its words say that it can't be brought back, and name what goes.
            let said: String = crate::gfx::DRAWN.with(|d| d.borrow().iter().map(|t| t.1.clone() + "\n").collect());
            assert!(said.replace('\n', " ").contains(tr("Delete for good")), "{l:?}");
            if one { assert!(said.contains(&a.history[1].name), "{l:?}: {said}"); }
            a.key(0x0D, false);
            a.render();
            assert!(a.history.len() == had && a.spot(Act::EraseYes).is_some(), "{l:?}: Enter alone deleted");
            a.key(0x1B, false);
            a.render();
            assert!(a.history.len() == had, "{l:?}");
        }
    }
}

#[test]
fn the_language_is_kept_and_a_damaged_one_is_windows_own() {
    let mut a = App::new(1.0);
    assert!(a.prefs.lang.is_none() && !a.prefs.text().contains("lang=d"));
    for (k, l) in Lang::ALL.into_iter().enumerate() {
        a.act(Act::Set(11, k as u8 + 1));
        assert_eq!((a.prefs.lang, words::lang()), (Some(l), l));
        let mut p = Prefs::default();
        for (k, v) in a.prefs.text().lines().filter_map(|x| x.split_once('=')) { p.read(k, v); }
        assert_eq!(p.lang, Some(l));
    }
    a.act(Act::Set(11, 0));
    assert_eq!(a.prefs.lang, None);
    let mut p = Prefs::default();
    for bad in ["", "xx", "\u{0}", "Deutsch!", "pt-BR"] { p.read("lang", bad); assert_eq!(p.lang, None, "{bad:?}"); }
}

/// Every page in every language, and in one that is 40 % longer: nothing is cut off, nothing stands on something else,
/// and no button leaves the window. Only names, places and what is long in English too may be cut.
#[test]
fn everything_has_room_in_every_language() {
    let mut wrong = std::collections::BTreeSet::new();
    let mut english = std::collections::BTreeSet::new();
    for l in ALL {
        words::set(l);
        for (w, h) in [(1320, 812), (1040, 600)] {
            let mut look = |a: &mut App, page: &str| {
                a.render();
                let (cut, on) = drawn();
                let out: Vec<Act> = a.hits.iter().filter(|x| x.0.w > 0 && x.0.right() > w || x.0.x < 0).map(|x| x.1).collect();
                let all = cut.into_iter().map(|c| format!("cut: {c}")).chain(on.into_iter().map(|o| format!("on each other: {} / {}", o.0, o.1))).chain(out.into_iter().map(|a| format!("outside: {a:?}")));
                for s in all { if l == Lang::En && !s.starts_with("outside") { english.insert(s); } else if !english.contains(&s) { wrong.insert(format!("{l:?} {w} {page}: {s}")); } }
            };
            let fresh = || { let mut a = App::new(1.0); a.cv.resize(w, h); a };
            for i in 0..fresh().progs.len() { let mut a = fresh(); a.act(Act::Pick(i)); look(&mut a, "program"); }
            let mut a = fresh();
            for f in 0..FILTERS.len() { a.act(Act::Filter(f)); look(&mut a, "filter"); }
            let mut a = fresh();
            for i in 0..4 { a.act(Act::Tick(i)); }
            look(&mut a, "ticked");
            a.act(Act::Uninstall);
            for _ in 0..6 { a.step(0.15); look(&mut a, "going"); }
            let mut a = fresh();
            a.act(Act::Page(Page::Leftovers));
            look(&mut a, "leftovers");
            for g in 0..a.groups.len() { for i in 0..a.groups[g].items.len() { a.act(Act::Item(g, i)); look(&mut a, "leftover"); } }
            a.act(Act::CleanUp);
            look(&mut a, "cleaned");
            let (mut a, _asked, _tell) = window(w, h);
            a.groups = leftovers();
            a.act(Act::Page(Page::Leftovers));
            look(&mut a, "real leftovers");
            for i in 0..4 { a.act(Act::Item(0, i)); look(&mut a, "real leftover"); }
            let mut a = fresh();
            a.act(Act::Page(Page::Watch));
            look(&mut a, "watch");
            for i in 0..12 { a.act(Act::WRow(i)); look(&mut a, "watched"); }
            a.act(Act::Page(Page::Startup));
            look(&mut a, "startup");
            a.act(Act::Page(Page::History));
            look(&mut a, "history");
            for i in 0..a.history.len() { a.act(Act::HRow(i)); look(&mut a, "history"); }
            a.act(Act::Erase(1));
            look(&mut a, "erase one");
            a.act(Act::EraseNo);
            a.act(Act::EraseAll);
            look(&mut a, "erase all");
            for on in [true, false] {
                let mut a = fresh();
                (a.records, a.always, a.page) = (crate::demo::lists(), crate::tray::State { can: true, on, runs: on, ..Default::default() }, Page::Watch);
                look(&mut a, "lists");
                a.page = Page::Settings;
                a.render();
                for k in 0..=8 { a.scroll = a.room * k as f32 / 8.0; look(&mut a, "settings"); }
            }
            let mut a = fresh();
            a.act(Act::Page(Page::Settings));
            a.act(Act::Extensions);
            look(&mut a, "extensions");
            a.act(Act::Extensions);
            a.act(Act::Legal(true));
            look(&mut a, "licences");
            for n in [0, 2] {
                use crate::problem_list::Problem::{SettingsSave, UninstallerStart};
                let mut a = fresh();
                a.act(Act::Page(Page::Settings));
                let list = [UninstallerStart, SettingsSave].into_iter().take(n).map(|p| { let (place, what, fix) = p.words(); crate::problems::Shown { when: "2026-12-24 21:09".into(), place, what, fix, times: 3, code: 1, spot: "live.rs 501".into(), version: "1.0.0".into(), detail: String::new() } }).collect();
                a.problems = Some(Problems { list, report: "Shimatsu 1.0.0".into(), on: n > 0, here: true, stuck: n == 0 });
                look(&mut a, "problems");
            }
            // The stages of a removal, as the worker tells them.
            for st in [Stage::Looking("Lantern Paint".into()), Stage::Unsaved { name: "Lantern Paint".into(), why: "The administrator part wasn't allowed.".into(), ask: 0 }, Stage::Steam("Lantern Paint".into(), 0)] {
                let mut a = fresh();
                a.stage = Some(st);
                look(&mut a, "stage");
            }
        }
    }
    assert!(wrong.is_empty(), "{} places\n{}", wrong.len(), wrong.into_iter().collect::<Vec<_>>().join("\n"));
}

/// What stands in the library's code and is never shown to anyone in the window: logs, the helper's answers, trials.
const NOT_SHOWN: &[&str] = &[
    "Steam App ",
    "UNINSTALL INFORMATION",
    "Lantern Tabs",
    "Sample tabs",
    "Shimatsu before removal",
    // Only compared: the whole sentence is known.
    "Another program lives there",
    "Chocolatey Software",
    "Inno Setup:",
    "Stop after this one",
    "You said no",
    // Kept in a list's file, never shown.
    "Windows' installer wrote it",
    "My Games",
    "LOCAL SERVICE",
    "NETWORK SERVICE",
    "Shimatsu watch",
    "SHIMATSU BOX",
    "Shimatsu box",
    "Shimatsu box (administrator)",
    "PROGRAM FILES",
    "PROGRAM FILES (X86)",
    "VAL {p} | {} | {:x} | {} bytes {:016x}",
];
/// The search, the box, the helper and the worker speak English. Every sentence in their code is known here, or on the
/// list above: a new one can't be forgotten.
#[test]
fn every_sentence_of_the_libraries_is_known() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = vec![];
    for d in ["core/src", "list/src", "list/src/find", "list/src/watch", "remove/src"] {
        files.extend(std::fs::read_dir(root.join(d)).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "rs") && !p.to_string_lossy().ends_with("_tests.rs") && !["rules.rs", "rules_merge.rs", "rules_nasty.rs", "guard.rs", "photo.rs"].iter().any(|n| p.ends_with(n))));
    }
    for f in ["live.rs", "update.rs", "extensions.rs"] { files.push(root.join("app/src").join(f)); }
    words::set(Lang::De);
    let (mut unknown, mut known) = (std::collections::BTreeSet::new(), 0);
    for f in files {
        let Ok(code) = std::fs::read_to_string(&f) else { continue };
        let code = code.split("#[cfg(test)]\nmod ").next().unwrap();
        for line in code.lines() {
            // `tr`, `fill` and `count` are checked by the list of texts.
            if line.trim_start().starts_with("//") { continue; }
            let mut at = 0;
            while let Some(k) = line[at..].find('"') {
                let Some((text, n)) = crate::words_list::quoted(&line[at + k..]) else { break };
                let before = &line[..at + k];
                at += k + n;
                let words = text.split(' ').filter(|w| w.len() > 1 && w.chars().all(|c| c.is_alphabetic() || ",.'’:".contains(c))).count();
                if words < 2 || !text.starts_with(|c: char| c.is_uppercase() || c == '{') || line[at - n..at].contains('\\') || ["tr(", "fill(", "count(", "key(", "counted(", "log(", "println!("].iter().any(|c| before.ends_with(c)) { continue; }
                // A place may hold a name, a number, a size or a day.
                let mut parts = vec![];
                let mut rest = text.as_str();
                while let Some(a) = rest.find('{') { let Some(b) = rest[a..].find('}') else { break }; parts.push(&rest[..a]); rest = &rest[a + b + 1..]; }
                parts.push(rest);
                let samples = ["Kite", "3", "", "4 KB", "3 December 2026", "2 settings files", "This folder in Kite", "3 values", "3 shortcuts", "3 files that look like yours", "3 files", "The drive is full."];
                let good = (0..samples.len().pow((parts.len() as u32 - 1).min(3))).any(|mut n| {
                    let mut s = parts[0].to_string();
                    for p in &parts[1..] { s += samples[n % samples.len()]; n /= samples.len(); s += p; }
                    // Some are put together from parts, and get their full stop then.
                    [crate::words_said::said(&s), crate::words_said::said(&format!("{s}.")).trim_end_matches('.').to_string(), crate::words_said::title(&s), crate::words_said::place(&s)].iter().any(|x| *x != s) || crate::words_said::KINDS.contains(&s.as_str())
                });
                if good { known += 1; } else if !NOT_SHOWN.contains(&text.as_str()) { unknown.insert(format!("{}: {text}", f.file_name().unwrap().to_string_lossy())); }
            }
        }
    }
    // The one that has too many places to try.
    unknown.remove("mod.rs: {}{made}. It holds {holds}{}{mine}");
    for s in ["This folder in Kite was made on 3 December 2026. It holds 2 settings files, 1 log and 4 other files (3.2 MB).", "This folder. It holds nothing.", "This folder was made on 3 December 2026. It holds 1 program file (4 KB), and nothing that looks like yours."] {
        let g = crate::words_said::said(s);
        assert!(!["folder", "made", "holds", "file", "nothing", "December"].iter().any(|w| g.contains(w)), "{g}");
    }
    assert!(unknown.is_empty() && known > 100, "{known} known, {} unknown:\n{}", unknown.len(), unknown.into_iter().collect::<Vec<_>>().join("\n"));
}

/// The one question before something goes that Undo can't fully bring back: all of it is there to read, in every
/// language, in the smallest window too, and with a long name.
#[test]
fn the_question_without_undo_can_be_read_whole() {
    for l in ALL {
        words::set(l);
        for (scale, w, h) in [(1.0, 1040, 600), (1.0, 1320, 812), (1.5, 1560, 900), (3.0, 1920, 1080)] {
            for name in ["Kite", "Lantern Paint and Drawing Studio 2026"] {
                let mut a = App::new(scale);
                a.cv.resize(w, h);
                a.stage = Some(Stage::Unsaved { name: name.into(), why: "The drive is full.".into(), ask: 0 });
                a.render();
                let flat = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
                let there: String = crate::gfx::DRAWN.with(|d| d.borrow().iter().map(|t| flat(&t.1)).collect());
                let ask = fill("<b>{name}</b>'s settings couldn't be saved", &[("name", &name)]).replace("<b>", "").replace("</b>", "");
                for s in [ask, said("The drive is full."), tr("Undo couldn't bring its settings back.").to_string(), tr("Uninstall anyway").to_string(), tr("Leave it installed").to_string()] {
                    assert!(there.contains(&flat(&s)), "{l:?} {w} {scale}: {s}\n{there}");
                }
                let (cut, on) = drawn();
                assert!(on.is_empty() && !cut.iter().any(|c| c.contains(name)) || l == Lang::Long, "{l:?} {w} {scale}: {cut:?} {on:?}");
                // Enter alone decides nothing here.
                a.key(0x0D, false);
                assert!(a.stage.is_some(), "{l:?}");
            }
        }
    }
}

/// Pictures to look at: `SHIMATSU_PICTURES=<folder> cargo test -- --ignored draw_the_languages`.
#[test]
#[ignore]
fn draw_the_languages() {
    let Some(to) = std::env::var_os("SHIMATSU_PICTURES").map(std::path::PathBuf::from) else { return };
    for (l, name, pages) in [(Lang::De, "German", &["question", "history", "settings", "setup"][..]), (Lang::Ru, "Russian", &["question", "programs"]), (Lang::Ja, "Japanese", &["erase", "leftovers", "remove"]), (Lang::Es, "Spanish", &["programs"]), (Lang::Zh, "Chinese", &["history"]), (Lang::Ko, "Korean", &["leftovers"])] {
        words::set(l);
        for page in pages {
            let file = to.join(format!("Shimatsu {name} {page}.png"));
            if matches!(*page, "setup" | "remove") { crate::setup::one_shot(*page == "remove", &file); continue; }
            let mut a = App::new(1.0);
            a.cv.resize(if *page == "question" { 1040 } else { 1320 }, if *page == "question" { 600 } else { 812 });
            match *page {
                "question" => a.stage = Some(Stage::Unsaved { name: "Lantern Paint".into(), why: "The drive is full.".into(), ask: 0 }),
                "history" => a.act(Act::Page(Page::History)),
                "erase" => { a.act(Act::Page(Page::History)); a.act(Act::EraseAll); }
                "settings" => a.act(Act::Page(Page::Settings)),
                "leftovers" => { a.act(Act::Page(Page::Leftovers)); a.act(Act::Item(0, 0)); }
                _ => {}
            }
            a.render();
            a.cv.png(&file);
        }
    }
}
