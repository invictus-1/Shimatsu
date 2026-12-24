// SPDX-License-Identifier: GPL-3.0-only

//! Made-up cases for lists that were kept: what they say later, when the PC has gone on.
use super::*;
use crate::watch::{photo::mark_of, Auto, Entry, What as W};
use shimatsu_core::reg::{self, Node};
use std::path::{Path, PathBuf};

struct Room(PathBuf);
impl Room {
    fn new(n: &str) -> Room {
        let exe = std::env::current_exe().unwrap();
        let p = exe.parent().unwrap().join(format!("made-up-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Room(p)
    }
    fn put(&self, rel: &str, text: &str) -> PathBuf { let p = self.0.join(rel); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, text).unwrap(); p }
}
impl Drop for Room { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
fn world() -> World { World::usual("Q:", "Mika", "S-1-5-21-1-2-3-1001") }
fn n(p: &Path) -> Name { w(&p.to_string_lossy()) }
fn key(k: &str) -> Name { w(&format!(r"\REGISTRY\MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{k}")) }
fn who(name: &str, k: &str, home: Option<&Path>) -> Who { Who { id: key(k), keys: vec![key(k)], name: name.into(), names: vec![who::product(name)], homes: home.map(|h| up(&n(h))).into_iter().collect(), ..Who::default() } }
fn e(p: &Path, sure: Sure) -> Entry { Entry { what: if p.is_dir() { W::Dir } else { W::File }, path: p.to_string_lossy().into_owned(), new: true, sure, why: String::new(), mark: mark_of(p).unwrap() } }
fn rec(auto: Auto, k: &str, entries: Vec<Entry>) -> Record { Record { start: 1_780_000_000, end: 1_780_000_100, keys: vec![show(&key(k))], auto, entries, ..Record::default() } }
fn at<'a>(v: &'a [Found], p: &Path) -> &'a Found { v.iter().find(|f| matches!(&f.thing, Thing::Path(q) if up(q) == up(&n(p)))).unwrap_or_else(|| panic!("{v:?}")) }

/// Installed, then played for hours before Shimatsu looked (a full screen puts the look off up to 4 hours; with the
/// tray part off it can be days). The saved games are in the game's new folder, so in its list, too.
#[test]
fn saved_games_in_its_own_folder_stay_yours() {
    let r = Room::new("saves");
    let home = r.0.join("Lantern");
    let all = [r.put(r"Lantern\lantern.exe", "x"), r.put(r"Lantern\saves\slot1.sav", "mine"), home.join("saves"), home.clone()];
    let me = who("Lantern", "Lantern", Some(&home));
    let noted: Vec<Entry> = all.iter().map(|p| e(p, Sure::Certain)).collect();
    // Its own uninstaller took the program and left these.
    std::fs::remove_file(&all[0]).unwrap();
    assert!(!at(&find(&me, &[], &Scan::default(), &world()), &home).ticked, "without a list");
    for a in [Auto::Seen, Auto::Later] {
        let l = rec(a, "Lantern", noted.clone());
        let f = find_with(&me, &[], &Scan::default(), &world(), Some(&l));
        assert!(!at(&f, &home).ticked, "{}", at(&f, &home).says);
    }
}
/// The maker's folder was the program's alone. During an update another program put something in it: "not sure" in the list.
#[test]
fn not_sure_inside_a_certain_folder_is_not_made_certain() {
    let r = Room::new("unsure");
    let top = r.0.join("Mado");
    let a = r.put(r"Mado\Lantern\a.json", "x");
    let b = r.put(r"Mado\Kite\kite.json", "y");
    let sure = vec![e(&top, Sure::Certain), e(a.parent().unwrap(), Sure::Certain), e(&a, Sure::Certain)];
    let me = who("Lantern", "Lantern", None);
    let t = world();
    let tell = |l: &Record| {
        let idx = l.entries.iter().enumerate().map(|(i, e)| (e.path.to_lowercase(), i)).collect();
        Out { who: &me, others: &[], t: &t, v: vec![], seen: HashSet::new(), rec: Some(l), idx, several: false, tools: vec![] }.since(&Thing::Path(n(&top))).unwrap()
    };
    let not_noted = tell(&rec(Auto::Seen, "Lantern", sure.clone()));
    assert_eq!(not_noted.2, 2, "{not_noted:?}");
    for s in [Sure::Probably, Sure::Other] {
        let noted = tell(&rec(Auto::Seen, "Lantern", sure.iter().cloned().chain([e(b.parent().unwrap(), s), e(&b, s)]).collect()));
        assert_eq!(noted.2, 2, "{noted:?}");
    }
}
/// The same in the registry. Only reads a key every Windows has.
#[test]
fn not_sure_inside_a_certain_key_counts_as_come_since() {
    let k = w(r"\REGISTRY\MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts");
    let values = Key::open(None, &k, READ, false).unwrap().values().unwrap();
    let mut l = rec(Auto::Seen, "Lantern", vec![Entry { what: W::Key, path: show(&k), new: true, sure: Sure::Certain, why: String::new(), mark: 0 }]);
    l.entries.extend(values.iter().map(|v| Entry { what: W::Value, path: format!("{}|{}", show(&k), show(&v.name)), new: true, sure: Sure::Probably, why: String::new(), mark: 0 }));
    let (me, t) = (who("Lantern", "Lantern", None), world());
    let idx = l.entries.iter().enumerate().map(|(i, e)| (e.path.to_lowercase(), i)).collect();
    let o = Out { who: &me, others: &[], t: &t, v: vec![], seen: HashSet::new(), rec: Some(&l), idx, several: false, tools: vec![] };
    assert!(o.came(&k, 0).is_some_and(|n| n > 0));
}
/// "Python 3.12" and "Python 3.13": both are called "python", and both use the folder that the first one made.
/// Automatic watching only knew it by its name, and the name fits both.
#[test]
fn a_folder_called_like_another_installed_program_stays() {
    let r = Room::new("rival");
    let d = r.0.join("Python");
    let f = r.put(r"Python\settings.json", "x");
    let (me, other) = (who("Python 3.12", "P312", None), who("Python 3.13", "P313", None));
    let s = Scan { dirs: vec![scan::Dir { path: n(&d), name: "Python".into(), maker: String::new(), spot: Spot::AppData, place: "Roaming".into() }], ..Scan::default() };
    let no_list = find(&me, &[other.clone()], &s, &world());
    assert_eq!(at(&no_list, &d).group, Group::Shared);
    let l = rec(Auto::Seen, "P312", vec![e(&d, Sure::Certain), e(&f, Sure::Certain)]);
    let v = find_with(&me, &[other], &s, &world(), Some(&l));
    assert_eq!((at(&v, &d).group, at(&v, &d).ticked), (Group::Shared, false), "{}", at(&v, &d).says);
}
fn dir(p: &Path, name: &str, maker: &str) -> scan::Dir { scan::Dir { path: n(p), name: name.into(), maker: maker.into(), spot: Spot::AppData, place: "Roaming".into() } }
/// "Kite" by Kite is removed, "Kite Notes" by Kite stays. The folder "Kite" may be the maker's, with both programs' settings.
#[test]
fn a_folder_or_key_called_like_another_ones_maker_is_not_ticked() {
    let r = Room::new("makers");
    let home = r.0.join("Programs").join("Kite");
    let d = r.0.join("Roaming").join("Kite");
    r.put(r"Roaming\Kite\settings.json", &format!("path={}", home.display()));
    let root = w(&format!(r"\REGISTRY\USER\{}\Software\Shimatsu made-up maker {}", reg::my_sid(), std::process::id()));
    struct Gone(Name);
    impl Drop for Gone { fn drop(&mut self) { if let Ok(k) = Node::read(None, &self.0, READ) { let _ = k.remove(None, READ); } } }
    let _gone = Gone(root.clone());
    let k = join(&root, &w("Kite"));
    Key::create(None, &root, &[], 0, READ).unwrap();
    Key::create(None, &k, &[], 0, READ).unwrap().0.set(&w("Path"), 1, &reg::bytes(&w(&format!("{}\0", home.display())))).unwrap();
    let s = Scan { dirs: vec![dir(&d, "Kite", "")], keys: vec![(k.clone(), "Kite".into(), String::new())], ..Scan::default() };
    let t = World::usual("Q:", "Mika", &reg::my_sid());
    let me = Who { makers: vec!["kite".into()], ..who("Kite", "Kite", Some(&home)) };
    let notes = Who { makers: vec!["kite".into()], ..who("Kite Notes", "KiteNotes", None) };
    let alone = find(&me, &[], &s, &t);
    assert_eq!(alone.iter().filter(|f| f.ticked).count(), 2, "{alone:?}");
    let both = find(&me, &[notes], &s, &t);
    assert_eq!(both.len(), 2, "still shown");
    assert!(both.iter().all(|f| !f.ticked && f.says.contains("Kite Notes")), "{both:?}");
}
/// A setup that wrote "D:\\Games" as its folder: what names a file in there may be any other game's.
#[test]
fn what_names_a_folder_of_many_programs_is_not_ticked() {
    let me = who("Lantern", "Lantern", Some(Path::new(r"Q:\Games")));
    let thing = |n: &str| Thing::Value(w(&format!(r"\REGISTRY\USER\{}\Software\Microsoft\Windows\CurrentVersion\Run", "S-1-5-21-1-2-3-1001")), w(n));
    let s = Scan { refs: vec![scan::Ref { thing: thing("Kite"), text: r"Q:\GAMES\KITE\KITE.EXE".into(), what: scan::What::Run }], ..Scan::default() };
    let v = find(&me, &[], &s, &world());
    assert_eq!(v.len(), 1, "still shown");
    assert!(!v[0].ticked, "{}", v[0].says);
    let v = find(&who("Kite", "Kite", Some(Path::new(r"Q:\Games\Kite"))), &[], &s, &world());
    assert!(v[0].ticked, "its own folder is proof");
}
/// A crash dump of "lantern.exe", and another program has a file by that name further down in its folder.
#[test]
fn a_dump_of_a_file_another_program_has_too_is_not_ticked() {
    let r = Room::new("dumps");
    let home = r.0.join("Lantern");
    r.put(r"Lantern\lantern.exe", "x");
    r.put(r"Kite\kite.exe", "x");
    let dump = r.put(r"Dumps\lantern.exe.5.dmp", "x");
    let me = Who { exes: vec!["lantern.exe".into()], ..who("Lantern", "Lantern", Some(&home)) };
    // The second lives around both, and what it finds there is Lantern's own.
    let others = [who("Kite", "Kite", Some(&r.0.join("Kite"))), who("Shelf", "Shelf", Some(&r.0))];
    let s = Scan { dumps: vec![(n(&dump), "lantern.exe".into(), scan::What::Started)], ..Scan::default() };
    assert!(at(&find(&me, &others, &s, &world()), &dump).ticked);
    r.put(r"Kite\tools\x64\Lantern.exe", "x");
    assert!(!at(&find(&me, &others, &s, &world()), &dump).ticked);
}
/// Many made-up programs, each looked at with the choice before 2026-12-23 and with the one since: the same things are
/// shown, and nothing that wasn't ticked before is ticked now.
#[test]
fn nothing_is_ticked_that_was_not_ticked_before() {
    let r = Room::new("compare");
    let (names, makers) = (["Kite", "Kite Notes", "Lantern"], ["", "kite", "lantern"]);
    let homes = [r.0.join(r"Programs\Kite"), PathBuf::from(r"Q:\Games"), PathBuf::from(r"Q:\Games\Kite")];
    let mut dirs = vec![];
    for (i, h) in homes.iter().enumerate() {
        for n in ["Kite", "Lantern"] { for m in ["", "Kite"] {
            let f = r.put(&format!(r"Roaming{i}\{m}\{n}\settings.json"), &format!("path={}", h.display()));
            dirs.push(dir(f.parent().unwrap(), n, m));
        } }
    }
    let refs = homes.iter().enumerate().map(|(i, h)| scan::Ref { thing: Thing::Value(w(r"\REGISTRY\USER\S-1-5-21-1-2-3-1001\Software\Microsoft\Windows\CurrentVersion\Run"), w(&format!("R{i}"))), text: format!(r"{}\KITE.EXE", h.display()).to_uppercase(), what: scan::What::Run }).collect();
    let listed: Vec<Entry> = dirs.iter().step_by(2).map(|d| e(Path::new(&show(&d.path)), Sure::Certain)).collect();
    let s = Scan { dirs, refs, ..Scan::default() };
    let all: Vec<Who> = names.iter().flat_map(|n| makers.iter().map(move |m| (n, m))).flat_map(|(n, m)| homes.iter().map(|h| Some(h.as_path())).chain([None]).map(move |h| Who { makers: Some(m.to_string()).filter(|m| !m.is_empty()).into_iter().collect(), ..who(n, &format!("{n}{m}"), h) })).collect();
    let (mut looks, mut fewer) = (0, 0);
    for me in &all { for other in &all { for list in [None, Some(Auto::No), Some(Auto::Seen)] {
        if me.name == other.name && me.homes == other.homes { continue; }
        let l = list.map(|a| rec(a, "Lantern", listed.clone()));
        let look = |old: bool| { OLD_CHOICE.set(old); let v = find_with(me, std::slice::from_ref(other), &s, &world(), l.as_ref()); OLD_CHOICE.set(false); v };
        let (was, now) = (look(true), look(false));
        assert_eq!(was.len(), now.len());
        for f in &now {
            let w = was.iter().find(|w| w.thing == f.thing).unwrap();
            assert!(w.ticked || !f.ticked, "{} beside {}: {f:?}", me.name, other.name);
            fewer += (w.ticked && !f.ticked) as usize;
        }
        looks += 1;
    } } }
    assert!(looks > 1000 && fewer > 100, "{looks} looks, {fewer} no longer ticked");
}
/// Lantern 1 is in the list as {A}. Windows' installer updated it to Lantern 2, {B}. On the Watch page the old list has no
/// program any more, and "Take it all back" offers everything it names, as `live::show_watched` asks for it.
#[test]
fn a_list_whose_program_went_on_under_another_key() {
    let r = Room::new("stale");
    let d = r.0.join("Lantern");
    let f = r.put(r"Lantern\settings.json", "x");
    let now = who("Lantern", "{B}", None);
    let l = rec(Auto::Seen, "{A}", vec![e(&d, Sure::Certain), e(&f, Sure::Certain)]);
    let nobody = Who { name: "Lantern".into(), ..Who::default() };
    let v = find_with(&nobody, &[now], &Scan::default(), &world(), Some(&l));
    assert!(v.iter().all(|f| !f.ticked), "{v:?}");
}
#[test]
fn words_claim_no_more_than_is_known() {
    let r = Room::new("words");
    let f = r.put("a.dll", "x");
    let (me, t) = (who("Lantern", "Lantern", None), world());
    let say = |l: &Record| { let idx = l.entries.iter().enumerate().map(|(i, e)| (e.path.to_lowercase(), i)).collect(); Out { who: &me, others: &[], t: &t, v: vec![], seen: HashSet::new(), rec: Some(l), idx, several: false, tools: vec![] }.since(&Thing::Path(n(&f))).unwrap().1 };
    let mut bad = vec![];
    // Nobody watched, so nobody knows that others were busy, or that its setup was running.
    for a in [Auto::Seen, Auto::Later] { let s = say(&rec(a, "Lantern", vec![e(&f, Sure::Probably)])); if s.contains("were busy") { bad.push(format!("{a:?}: {s}")); } }
    // Came with an update noticed by itself, months after "Install with Shimatsu".
    let mut base = rec(Auto::No, "Lantern", vec![]);
    base.file = "1-0.txt".into();
    let mut add = rec(Auto::Seen, "Lantern", vec![e(&f, Sure::Certain)]);
    (add.adds, add.start, add.end) = ("1-0.txt".into(), 1_785_000_000, 1_785_000_100);
    let s = say(&watch::together(vec![base, add])[0]);
    if s.starts_with("Shimatsu watched its setup make it") { bad.push(format!("joined: {s}")); }
    // The clock was wrong then, or is now.
    let mut l = rec(Auto::Seen, "Lantern", vec![e(&f, Sure::Certain)]);
    l.start = 7_000_000_000;
    let s = say(&l);
    if s.contains(" on ,") || s.contains(" on .") { bad.push(format!("no day: {s}")); }
    assert!(bad.is_empty(), "{bad:#?}");
}
/// In Documents, "not sure" never says it came with the program after all. Nor does automatic watching: it didn't see who made it.
#[test]
fn nothing_in_documents_is_said_to_come_with_it_without_proof() {
    let d = Path::new(r"Q:\Users\Mika\Documents\Lantern");
    let (me, t) = (who("Lantern", "Lantern", None), world());
    for (a, sure, proof) in [(Auto::Seen, Sure::Probably, Proof::Name), (Auto::No, Sure::Probably, Proof::Name)] {
        let l = rec(a, "Lantern", vec![Entry { what: W::Dir, path: d.to_string_lossy().into_owned(), new: true, sure, why: String::new(), mark: 0 }]);
        let idx = l.entries.iter().enumerate().map(|(i, e)| (e.path.to_lowercase(), i)).collect();
        let mut o = Out { who: &me, others: &[], t: &t, v: vec![], seen: HashSet::new(), rec: Some(&l), idx, several: false, tools: vec![] };
        o.add(Thing::Path(n(d)), Kind::Settings, proof, "A folder".into(), (0, 0), None);
        assert!(o.v[0].says.contains("among your own files") && !o.v[0].says.contains("came with the program"), "{}", o.v[0].says);
    }
}
#[test]
fn labels_are_not_proof_for_documents() {
    for name in [r"Templates\rent.pdf", r"Catalogue\diary.txt", "options.xlsx", "config-photo.png", "archive.bak", r"Cache\novel.docx"] {
        assert!(matches!(look::cat(name, false), Cat::Personal | Cat::Other), "{name}");
    }
}

#[test]
fn a_picture_or_unknown_file_in_the_home_is_not_automatic() {
    let (me, t) = (who("Lantern", "Lantern", None), world());
    for name in ["portrait.png", "only-copy.dat", "novel.md", "sheets.csv", "diary.txt", "budget.xlsx"] {
        let mut o = Out { who: &me, others: &[], t: &t, v: vec![], seen: HashSet::new(), rec: None, idx: HashMap::new(), several: false, tools: vec![] };
        let mut l = Look { files: 2, ..Look::default() };
        l.count[Cat::Program as usize] = 1;
        l.count[look::cat(name, false) as usize] += 1;
        o.folder(w(r"Q:\Tools\Lantern"), Spot::Programs, "", Proof::Home, &l, None);
        assert!(!o.v[0].ticked, "{name} {:?}", o.v[0]);
    }
}

#[test]
fn a_second_owner_in_a_different_value_matters_even_with_a_short_home() {
    let me = who("Lantern", "Lantern", Some(Path::new(r"Q:\TOOLS\LANTERN")));
    let others = [who("Kite", "Kite", Some(Path::new(r"Q:\KITE")))];
    let t = world();
    let o = Out { who: &me, others: &others, t: &t, v: vec![], seen: HashSet::new(), rec: None, idx: HashMap::new(), several: false, tools: vec![] };
    assert!(!o.ours(r"Q:\TOOLS\LANTERN\A.EXE|Q:\KITE\B.EXE|"));
    assert!(o.ours(r"Q:\TOOLS\LANTERN\A.EXE|Q:\TOOLS\LANTERN\B.EXE|"));
}

/// A file Shimatsu can't place isn't said to be none of yours in the same breath.
#[test]
fn nothing_of_yours_is_only_said_when_every_file_is_known() {
    let (me, t) = (who("Lantern", "Lantern", None), world());
    for (other, said) in [(0, true), (2, false)] {
        let mut o = Out { who: &me, others: &[], t: &t, v: vec![], seen: HashSet::new(), rec: None, idx: HashMap::new(), several: false, tools: vec![] };
        let l = Look { files: 1 + other, count: [0, 1, 0, 0, 0, other], ..Look::default() };
        o.folder(n(Path::new(r"Q:\Users\Mika\Documents\Lantern")), Spot::Personal, "Documents", Proof::Points, &l, None);
        let f = o.v.iter().find(|f| f.says.contains("It holds")).unwrap();
        assert_eq!(f.says.contains("yours, ") || f.says.contains("and nothing "), said, "{}", f.says);
    }
}

#[test]
fn a_key_that_also_names_another_program_is_shown_shared_and_never_ticked() {
    use shimatsu_core::reg::{self, Key, Rights};
    let user = Rights { admin: false };
    let root = w(&format!(r"\REGISTRY\USER\{}\Software\Shimatsu made-up {}", reg::my_sid(), std::process::id()));
    let (me, others, t) = (who("Lantern", "Lantern", Some(Path::new(r"Q:\TOOLS\LANTERN"))), [who("Kite", "Kite", Some(Path::new(r"Q:\KITE")))], World::usual("Q:", "Mika", &reg::my_sid()));
    let put = |name: &str, values: &[&str]| {
        let k = join(&root, &w(name));
        let (key, _) = Key::create(None, &k, &[], 0, user).unwrap();
        for (i, v) in values.iter().enumerate() { let d: Vec<u8> = w(v).iter().chain([&0]).flat_map(|c| c.to_le_bytes()).collect(); key.set(&w(&format!("v{i}")), 1, &d).unwrap(); }
        k
    };
    Key::create(None, &root, &[], 0, user).unwrap();
    let mixed = put("Lantern", &[r"Q:\TOOLS\LANTERN\A.EXE", r"Q:\KITE\B.EXE"]);
    let s = Scan { keys: vec![(mixed.clone(), "Lantern".into(), String::new())], ..Scan::default() };
    let v = find(&me, &others, &s, &t);
    let own = join(&root, &w("Own"));
    let own_key = put("Own", &[r"Q:\TOOLS\LANTERN\A.EXE"]);
    let v2 = find(&me, &others, &Scan { keys: vec![(own_key, "Lantern".into(), String::new())], ..Scan::default() }, &t);
    for k in [&mixed, &own] { Key::open(None, k, user, true).unwrap().delete().unwrap(); }
    Key::open(None, &root, user, true).unwrap().delete().unwrap();
    let f = v.iter().find(|f| matches!(&f.thing, Thing::Key(k) if *k == mixed)).expect("the mixed key is shown");
    assert_eq!((f.group, f.ticked), (Group::Shared, false), "{}", f.says);
    assert!(f.says.contains("Kite"), "{}", f.says);
    // A key that names only this program's files stays certain.
    assert!(v2.iter().any(|f| matches!(&f.thing, Thing::Key(k) if *k == own) && f.group == Group::Certain && f.ticked), "{v2:?}");
}
