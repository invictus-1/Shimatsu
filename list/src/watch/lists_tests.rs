// SPDX-License-Identifier: GPL-3.0-only

//! Made-up cases for the lists themselves: damaged, in circles, and very many.
use super::*;
use std::time::Instant;

fn entry(p: String, sure: Sure, mark: u64) -> Entry { Entry { what: What::File, path: p, new: true, sure, why: "in its own folder".into(), mark } }
fn list(file: &str, adds: &str, end: u64, entries: Vec<Entry>) -> Record { Record { file: file.into(), adds: adds.into(), start: end - 10, end, auto: Auto::Seen, keys: vec!["k".into()], entries, ..Record::default() } }

#[test]
fn circles_and_lost_ones_end() {
    let v = together(vec![list("a.txt", "a.txt", 20, vec![])]);
    assert_eq!(v.len(), 1);
    let v = together(vec![list("a.txt", "b.txt", 20, vec![entry("1".into(), Sure::Certain, 1)]), list("b.txt", "a.txt", 30, vec![entry("2".into(), Sure::Certain, 1)]), list("c.txt", "b.txt", 40, vec![entry("3".into(), Sure::Certain, 1)])]);
    assert!(!v.is_empty() && v.iter().map(|r| r.entries.len()).sum::<usize>() == 3);
}
/// The first list can't be read any more. What its updates brought is still one program's.
#[test]
fn additions_of_a_lost_list_stay_together() {
    let v = together((1..=3).map(|i| list(&format!("{i}.txt"), "gone.txt", i * 100, vec![entry(format!("f{i}"), Sure::Certain, 1)])).collect());
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].entries.len(), 3);
}
#[test]
fn damaged_text_does_no_harm() {
    let whole = list("a.txt", "b%09\t.txt", 20, vec![entry("C:\\a%0A\n\tb%".into(), Sure::Certain, 7), entry("x".into(), Sure::Probably, 8)]).text();
    let r = Record::parse(&whole).unwrap();
    assert_eq!((r.entries[0].path.as_str(), r.adds.as_str(), r.auto), ("C:\\a%0A\n\tb%", "b%09\t.txt", Auto::Seen));
    for i in 0..whole.len() { if let Some(r) = whole.get(..i).and_then(Record::parse) { assert!(r.entries.len() <= 2 && r.entries.iter().all(|e| e.path == "C:\\a%0A\n\tb%" || e.path == "x")); } }
    // 1.0.0 wrote neither "auto", "name" nor "adds".
    let old = "Shimatsu watched an installation\t1\nsetup\tC:\\l.exe\nstart\t1\nend\t2\ntraced\t1\nlost\t0\nprogram\tk\nC\t+\tF\t7\tC:\\a\twhy\n";
    let r = Record::parse(old).unwrap();
    assert!(r.auto == Auto::No && r.traced && r.adds.is_empty() && r.entries.len() == 1);
}
/// A list cut anywhere, say by a damaged disk, never gives what's in it to another program, nor makes anything more
/// certain than it was. "Lantern 2" cut short is "Lantern", another program's entry.
#[test]
fn a_cut_list_gives_nothing_to_another_program() {
    use shimatsu_core::names::w;
    let key = |n: &str| format!(r"\REGISTRY\MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{n}");
    let mut base = list("a.txt", "", 20, vec![entry("C:\\Lantern 2\\a.exe".into(), Sure::Certain, 1), entry("C:\\x".into(), Sure::Probably, 2)]);
    base.keys = vec![key("Lantern 2")];
    let mut update = list("b.txt", "a.txt", 40, vec![entry("C:\\Lantern 2\\b.dll".into(), Sure::Certain, 3), entry("C:\\x".into(), Sure::Probably, 4)]);
    update.keys = vec![key("Lantern 2")];
    let sure = |r: &Record, p: &str| r.entries.iter().find(|e| e.path == p).map(|e| e.sure);
    for (cut_one, keep) in [(base.clone(), update.clone()), (update.clone(), base.clone())] {
        let whole = cut_one.text();
        for i in 0..whole.len() {
            let Some(mut r) = whole.get(..i).and_then(Record::parse) else { continue };
            r.file = cut_one.file.clone();
            for e in &r.entries { assert_eq!(Some(e.sure), sure(&cut_one, &e.path), "cut at {i}: {e:?}"); }
            let out = together(vec![r, keep.clone()]);
            assert!(out.iter().flat_map(|r| &r.keys).all(|k| *k == key("Lantern 2")), "cut at {i}: {:?}", out.iter().map(|r| &r.keys).collect::<Vec<_>>());
            assert!(of(&[w(&key("Lantern"))], &out).is_none(), "cut at {i}");
            for r in &out { for e in &r.entries { assert!(e.sure != Sure::Certain || e.path.starts_with("C:\\Lantern 2\\"), "cut at {i}: {e:?}"); } }
        }
    }
}
/// A year of a program that updates itself every other day, with a new folder each time.
#[test]
fn a_year_of_updates_is_quick() {
    let mut v = vec![list("0.txt", "", 100, vec![])];
    for u in 1..=180u64 { v.push(list(&format!("{u}.txt"), "0.txt", 100 + u * 100, (0..1000).map(|i| entry(format!(r"C:\Users\Mika\AppData\Local\Lantern\app-1.0.{u}\resources\part{i}.dll"), Sure::Certain, i)).collect())); }
    let text: Vec<String> = v.iter().map(Record::text).collect();
    let t = Instant::now();
    for x in &text { Record::parse(x).unwrap(); }
    let read = t.elapsed();
    let t = Instant::now();
    let out = together(v);
    let joined = t.elapsed();
    let t = Instant::now();
    let c = out.clone();
    eprintln!("{} bytes, read {read:?}, joined {joined:?}, cloned as the Watch page does for each picture {:?}", text.iter().map(String::len).sum::<usize>(), t.elapsed());
    assert_eq!(c[0].entries.len(), 180_000);
    assert!(joined < read * 4, "joined {joined:?}, read {read:?}");
}
/// "Install with Shimatsu" made the first list. Its update was noted by itself, and nothing else happened before the next.
#[test]
fn the_second_update_after_install_with_shimatsu_is_noted() {
    use super::{always::{records, Told, SECOND}, books::{Books, New}, journal::Log};
    use shimatsu_core::names::w;
    let exe = std::env::current_exe().unwrap();
    let home = exe.parent().unwrap().join(format!("made-up-second-{}", std::process::id())).join("Lantern");
    std::fs::create_dir_all(&home).unwrap();
    let k = r"\REGISTRY\USER\S-1-5-21-1-2-3-1001\Software\Microsoft\Windows\CurrentVersion\Uninstall\Lantern";
    let p = crate::Program { from: crate::From::Setup, keys: vec![w(k)], name: "Lantern".into(), maker: String::new(), version: "3".into(), day: None, about: false, used: None, home: Some(w(&home.to_string_lossy())), told: true, outside: None, unplugged: false, claims: None, icon: String::new(), only_me: true, remove: String::new(), quiet: String::new(), broken: crate::Broken::None, hidden: None, role: crate::Role::Own, guarded: false };
    let at = |secs: u64| (secs + 11_644_473_600) * SECOND;
    // The look for update 2 began at 5000 and its list was written at 5003.
    let books = |n: u64| { let mut b = Books::default().with(vec![(k.into(), "2".into())], vec![]); b.time = at(n); b };
    let mut base = Record { keys: vec![k.into()], start: 1000, end: 1100, file: "1000-0.txt".into(), ..Record::default() };
    base.entries.push(Entry { what: What::Dir, path: home.to_string_lossy().into_owned(), new: true, sure: Sure::Certain, why: String::new(), mark: 0 });
    let mut add = list("4900-0.txt", "1000-0.txt", 5003, vec![entry("x".into(), Sure::Certain, 1)]);
    add.keys = vec![k.into()];
    let known = together(vec![base, add]);
    let new = [New { what: What::Key, path: r"\REGISTRY\USER\S-1-5-21-1-2-3-1001\Software\Lantern".into(), when: at(6000), mark: 0, text: String::new() }];
    let told = Told { setups: vec![always::Process { id: 1, parent: 0, name: "up.exe".into(), since: at(5900), file: "up.exe".into(), wrote: 0 }], ..Told::default() };
    let (v, _) = records(&books(5000), &new, &Log::default(), &[p], &told, &known);
    let _ = std::fs::remove_dir_all(home.parent().unwrap());
    assert_eq!(v.len(), 1, "update 3 was left out");
}
/// Deleting a list takes its updates' lists with it, and nothing of another program's.
#[test]
fn a_list_knows_the_files_it_came_from() {
    let v = together(vec![list("a.txt", "", 10, vec![]), list("b.txt", "a.txt", 20, vec![]), list("c.txt", "b.txt", 30, vec![]), list("d.txt", "", 25, vec![]), list("e.txt", "gone.txt", 40, vec![]), list("f.txt", "e.txt", 50, vec![])]);
    let parts = |f: &str| v.iter().find(|r| r.file == Path::new(f)).map(|r| r.parts.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>()).unwrap();
    assert_eq!(parts("a.txt"), ["a.txt", "b.txt", "c.txt"]);
    assert_eq!(parts("d.txt"), ["d.txt"]);
    assert_eq!(parts("e.txt"), ["e.txt", "f.txt"]);
}
