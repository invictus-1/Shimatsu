// SPDX-License-Identifier: GPL-3.0-only

//! The smallest cases of what the weeks of a made-up PC brought to light.
use super::{always::{records, Process, Told, SECOND}, books::Books, journal::Log, keep::*, *};
use crate::{find::{self, Scan, Who}, Broken, From, Program, Role};
use shimatsu_core::World;

fn program(name: &str, key: &str, home: &str) -> Program {
    Program { from: From::Setup, keys: vec![w(&format!(r"\REGISTRY\USER\S-1-0-0\Software\Microsoft\Windows\CurrentVersion\Uninstall\{key}"))], name: name.into(), maker: "Tako Foundation".into(), version: "2".into(), day: None, about: false, used: None, home: Some(w(home)), told: true, outside: None, unplugged: false, claims: None, icon: String::new(), only_me: true, remove: String::new(), quiet: String::new(), broken: Broken::None, hidden: None, role: Role::Own, guarded: false }
}
fn entry(what: What, path: &str) -> Entry { Entry { what, path: path.into(), new: true, sure: Sure::Certain, why: String::new(), mark: 0 } }
struct Room(PathBuf);
impl Room {
    fn new(n: &str) -> Room {
        let p = std::env::temp_dir().canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_string();
        let p = PathBuf::from(p).join(format!("small-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Room(p)
    }
    fn file(&self, rel: &str, text: &str) -> String { let p = self.0.join(rel); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, text).unwrap(); p.to_string_lossy().into_owned() }
    fn at(&self, rel: &str) -> String { self.0.join(rel).to_string_lossy().into_owned() }
}
impl Drop for Room { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

/// As Python does it: "Programs\Tako" came with 3.12, called like it, so its list has it. 3.13 went in beside it. Both are
/// updated in the same minutes, and 3.13 has no list (it was there before Shimatsu watched).
#[test]
fn a_folder_called_like_it_that_another_installed_program_lives_in() {
    let r = Room::new("beside");
    let new = [r.file(r"Tako\Tako312\tako.dll", "x"), r.file(r"Tako\Tako313\tako.dll", "x")];
    let now = always::windows_now();
    let log = Log::parse(&format!("{}{}", crate::watch::journal::line(&new[0], 0), new.iter().map(|f| format!("{:x} {now:x} 2\n", weeks::number(f))).collect::<String>()));
    let (a, b) = (program("Tako 3.12 (64-bit)", "Tako312", &r.at(r"Tako\Tako312")), program("Tako 3.13 (64-bit)", "Tako313", &r.at(r"Tako\Tako313")));
    let old = Record { start: 1, end: 2, auto: Auto::Seen, keys: vec![show(&a.keys[0])], file: "1-0.txt".into(), entries: vec![entry(What::Dir, &r.at("Tako")), entry(What::Dir, &r.at(r"Tako\Tako312"))], ..Record::default() };
    let mut before = Books::default().with([&a, &b].map(|p| (show(&p.keys[0]), "1".to_string())).into(), crate::find::scan::tasks().into_iter().map(|t| t.0).collect());
    before.time = now - SECOND;
    let told = Told { setups: vec![Process { id: 1, parent: 0, name: "setup.exe".into(), since: now, file: "setup.exe".into(), wrote: 0 }], ..Told::default() };
    for list in [vec![a.clone(), b.clone()], vec![b, a]] {
        let (v, _) = records(&before, &[], &log, &list, &told, &[old.clone()]);
        let it = v.iter().find(|r| r.name.contains("3.12")).expect("its own file is noted");
        let sure: Vec<&str> = it.entries.iter().filter(|e| e.sure == Sure::Certain).map(|e| e.path.as_str()).collect();
        assert_eq!(sure, [new[0].as_str()], "another program's file is certain for it");
    }
}

/// What a list names, when another program that's still installed has it now.
fn still(thing: Entry, scan: &Scan) -> Vec<find::Found> {
    let (me, other) = (program("Tako 3.13", "Tako313", r"C:\Nowhere\Tako313"), program("Tako 3.12", "Tako312", r"C:\Nowhere\Tako312"));
    let l = Record { auto: Auto::Seen, start: 1_780_000_000, keys: vec![show(&me.keys[0])], entries: vec![thing], ..Record::default() };
    find::find_with(&Who::light(&me), &[Who::light(&other)], scan, &World::usual("C:", "Mika", "S-1-5-21-1-2-3-1001"), Some(&l))
}
/// Both call their task "Tako Update". 3.13 made it, then 3.12 made it its own. 3.13 is removed.
#[test]
fn a_task_that_another_program_took_over() {
    let tasks = |to: &str| Scan { tasks: vec![(r"\Tako Update".into(), format!(r#""C:\NOWHERE\{to}\TAKO.EXE" /UPDATE"#))], ..Scan::default() };
    assert!(still(entry(What::Task, r"\Tako Update"), &tasks("TAKO313")).iter().any(|f| f.ticked), "its own is ticked");
    let v = still(entry(What::Task, r"\Tako Update"), &tasks("TAKO312"));
    assert!(v.iter().all(|f| !f.ticked), "{v:?}");
}
/// The same with a service. Only a service that every Windows has is read; that it's another's is made up.
#[test]
fn a_service_that_another_program_took_over() {
    let k = format!(r"\REGISTRY\MACHINE\SYSTEM\{}\Services\Spooler", photo::control_set());
    let s = Scan { services: vec![("Spooler".into(), r"C:\NOWHERE\TAKO312\TAKO.EXE".into(), w(&k))], ..Scan::default() };
    let v = still(entry(What::Key, &k), &s);
    assert!(v.iter().all(|f| !f.ticked), "{v:?}");
}
/// A launcher and its game were installed at once, and the game wasn't in Windows' list yet when Shimatsu looked: its
/// shortcut stands in the launcher's list. Now the launcher goes and the game stays.
#[test]
fn a_shortcut_to_a_program_that_stays() {
    let r = Room::new("link");
    stage::set(Some(stage::Stage { room: r.0.to_string_lossy().into_owned(), ..Default::default() }));
    let (me, other) = (program("Harbor", "Harbor", &r.at("Harbor")), program("Chess", "Chess", &r.at(r"Harbor\games\Chess")));
    let l = r.file(r"links\Chess.lnk", &format!("LNK:{}", r.at(r"Harbor\games\Chess\chess.exe")));
    let mark = photo::mark_of(Path::new(&l)).unwrap();
    let list = Record { auto: Auto::Seen, start: 1_780_000_000, keys: vec![show(&me.keys[0])], entries: vec![Entry { mark, ..entry(What::File, &l) }], ..Record::default() };
    let v = find::find_with(&Who::light(&me), &[Who::light(&other)], &Scan::default(), &World::usual(&r.at(""), "Mika", "S-1-5-21-1-2-3-1001"), Some(&list));
    stage::set(None);
    assert!(v.iter().all(|f| !f.ticked), "{v:?}");
}
/// On the battery all day, and once an hour something runs a minute that looks like a setup: a browser's update from Temp.
#[test]
fn the_battery_and_small_updates_put_it_off_only_so_long() {
    let mut w = Waiter::default();
    let look = (0..3 * 86_400u64).find(|&t| {
        let running = if t % 3600 < 60 { vec![Process { id: t as usize / 3600, parent: 0, name: "setup.exe".into(), since: t / 3600, file: format!("{}.exe", t / 3600), wrote: 0 }] } else { vec![] };
        w.see(t, &Sight { rang: t == 10, running, hold: true, ..Sight::default() }) == Do::Look
    });
    assert!(look.is_some_and(|t| t < 5 * 3600), "looked at {look:?}");
}
