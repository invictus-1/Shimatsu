// SPDX-License-Identifier: GPL-3.0-only
//! What must never become certain, with small folders of its own in the target folder.
use super::*;
use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
use std::time::{Duration, SystemTime};

const DAY: u64 = 86_400;
fn room(name: &str) -> PathBuf {
    let d = std::env::temp_dir().canonicalize().unwrap();
    let d = PathBuf::from(d.to_string_lossy().trim_start_matches(r"\\?\")).join(format!("rev1-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
/// As if this was made so many days ago.
fn aged(p: &Path, days: u64) {
    let t = SystemTime::now() - Duration::from_secs(days * DAY);
    std::fs::OpenOptions::new().access_mode(0x100).custom_flags(0x0200_0000).open(p).unwrap().set_times(std::fs::FileTimes::new().set_created(t).set_modified(t)).unwrap();
}
const KEY: &str = r"\REGISTRY\USER\S-1-0-0\Software\Microsoft\Windows\CurrentVersion\Uninstall\Lantern-not-there";
fn lantern(home: &Path) -> Program {
    Program { from: crate::From::Setup, keys: vec![w(KEY)], name: "Lantern".into(), maker: "Akari".into(), version: "2".into(), day: None, about: false, used: None, home: Some(up(&w(&home.to_string_lossy()))), told: true, outside: None, unplugged: false, claims: None, icon: String::new(), only_me: true, remove: String::new(), quiet: String::new(), broken: crate::Broken::None, hidden: None, role: crate::Role::Own, guarded: false }
}
fn entry(when: u64) -> New { New { what: What::Key, path: KEY.into(), when, mark: 0, text: String::new() } }
fn tasks_now() -> Vec<String> { crate::find::scan::tasks().into_iter().map(|t| t.0).collect() }
fn certain(r: &[Record], name: &str) -> bool { r.iter().flat_map(|r| &r.entries).any(|e| e.path.ends_with(name) && e.sure == Sure::Certain) }

/// The person made "Programs" two weeks ago and put things in it. Today a setup nobody saw names that folder as its home.
#[test]
fn a_folder_from_two_weeks_ago_is_not_the_programs() {
    let d = room("weeks");
    let home = d.join("Programs");
    std::fs::create_dir(&home).unwrap();
    std::fs::write(home.join("my-letter.txt"), "mine").unwrap();
    aged(&home.join("my-letter.txt"), 14);
    aged(&home, 14);
    let now = windows_now();
    let before = books(now - 21 * DAY * SECOND, vec![]);
    let (r, _) = records(&before, &[entry(now)], &Log::begin(now), &[lantern(&home)], &Told { awake: now, ..Told::default() }, &[]);
    let bad = certain(&r, "my-letter.txt");
    std::fs::remove_dir_all(&d).unwrap();
    assert!(!bad, "the person's letter is certain");
}
/// The clock was set back, so keep::work put 0 for the time of the last look. An update comes, no setup seen.
#[test]
fn after_the_clock_was_set_back_an_old_home_stays_old() {
    let d = room("clock");
    let home = d.join("Games");
    std::fs::create_dir(&home).unwrap();
    std::fs::write(home.join("my-save.dat"), "mine").unwrap();
    aged(&home.join("my-save.dat"), 400);
    aged(&home, 400);
    let now = windows_now();
    let before = books(0, vec![(KEY.into(), "1".into())]);
    let (r, _) = records(&before, &[], &Log::begin(now), &[lantern(&home)], &Told { awake: now, ..Told::default() }, &[]);
    let bad = certain(&r, "my-save.dat");
    std::fs::remove_dir_all(&d).unwrap();
    assert!(!bad, "an old file in an old home is certain after an update");
}
/// While the setup is open, the person gives their old folder another name and chooses it.
#[test]
fn a_renamed_old_folder_is_not_new() {
    let d = room("renamed");
    let home = d.join("Apps");
    std::fs::create_dir(d.join("Tools")).unwrap();
    std::fs::write(d.join(r"Tools\my-tool.txt"), "mine").unwrap();
    aged(&d.join(r"Tools\my-tool.txt"), 400);
    aged(&d.join("Tools"), 400);
    std::thread::sleep(Duration::from_millis(1100));
    let start = windows_now();
    let mut log = Log::begin(start);
    std::thread::sleep(Duration::from_millis(50));
    std::fs::rename(d.join("Tools"), &home).unwrap();
    log.read(windows_now());
    let setup = Process { id: 9, parent: 1, name: "setup.exe".into(), since: start, file: r"C:\x\setup.exe".into(), wrote: 0 };
    let before = books(start, vec![]);
    let (r, _) = records(&before, &[entry(windows_now())], &log, &[lantern(&home)], &Told { setups: vec![setup], awake: start, ..Told::default() }, &[]);
    let bad = certain(&r, "my-tool.txt");
    std::fs::remove_dir_all(&d).unwrap();
    assert!(!bad, "what was in the renamed folder is certain");
}
/// The program says it lives in a place that leads to another folder (a junction; a short name does the same).
#[test]
fn a_home_behind_a_junction_is_still_its_home() {
    let d = room("junction");
    std::fs::create_dir(d.join("Real")).unwrap();
    assert!(std::os::windows::process::CommandExt::creation_flags(&mut std::process::Command::new("cmd"), 0x0800_0000).args(["/c", "mklink", "/J"]).arg(d.join("Link")).arg(d.join("Real")).output().unwrap().status.success());
    let start = windows_now();
    let mut log = Log::begin(start);
    std::thread::sleep(Duration::from_millis(1100));
    let home = d.join(r"Link\Lantern");
    std::fs::create_dir(&home).unwrap();
    std::fs::write(home.join("lantern.exe"), "x").unwrap();
    log.read(windows_now());
    let setup = Process { id: 9, parent: 1, name: "setup.exe".into(), since: start, file: r"C:\x\setup.exe".into(), wrote: 0 };
    let before = books(start, vec![]);
    let (r, _) = records(&before, &[entry(windows_now())], &log, &[lantern(&home)], &Told { setups: vec![setup], awake: start, ..Told::default() }, &[]);
    let good = certain(&r, "lantern.exe");
    std::fs::remove_dir(d.join("Link")).unwrap();
    std::fs::remove_dir_all(&d).unwrap();
    assert!(good, "its own program file was lost");
}
/// Control: the same without the junction.
#[test]
fn an_ordinary_home_works() {
    let d = room("plain");
    let start = windows_now();
    let mut log = Log::begin(start);
    std::thread::sleep(Duration::from_millis(1100));
    let home = d.join("Lantern");
    std::fs::create_dir(&home).unwrap();
    std::fs::write(home.join("lantern.exe"), "x").unwrap();
    log.read(windows_now());
    let setup = Process { id: 9, parent: 1, name: "setup.exe".into(), since: start, file: r"C:\x\setup.exe".into(), wrote: 0 };
    let before = books(start, vec![]);
    let (r, _) = records(&before, &[entry(windows_now())], &log, &[lantern(&home)], &Told { setups: vec![setup], awake: start, ..Told::default() }, &[]);
    let good = certain(&r, "lantern.exe");
    std::fs::remove_dir_all(&d).unwrap();
    assert!(good);
}
#[test]
fn counts_processes_without_a_file() {
    let all = processes();
    let none: Vec<String> = all.iter().filter(|p| p.id > 4 && file_of(p.id).is_empty()).map(|p| p.name.clone()).collect();
    println!("{} run, {} without a file: {:?}; installer works: {}", all.len(), none.len(), none, installer_works());
    assert!(all.iter().any(|p| p.id == std::process::id() as usize));
}
fn books(time: u64, programs: Vec<(String, String)>) -> Books { let mut b = Books::default().with(programs, tasks_now()); b.time = time; b }
/// Also what runs as another account has a file. Without administrator rights it can't be opened.
#[test]
fn windows_says_the_file_without_opening() {
    let me = std::process::id() as usize;
    assert!(file_said(me).eq_ignore_ascii_case(&file_of(me)), "{} {}", file_said(me), file_of(me));
    let all: Vec<usize> = processes().iter().filter(|p| p.id > 4).map(|p| p.id).collect();
    let said = all.iter().filter(|p| file_of(**p).contains(r":\")).count();
    assert!(said * 10 > all.len() * 9, "{said} of {}", all.len());
    assert_eq!(file_of(3), "");
}
/// A day of waiting in a moment: no handle stays open.
/// Counts the whole process, so the other tests would disturb it: `cargo test --offline --lib no_handles -- --ignored`
#[test] #[ignore]
fn no_handles_are_left() {
    use windows_sys::Win32::System::Threading::*;
    let count = || { let mut n = 0; unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut n); } n };
    let mut log = Log::begin(windows_now());
    let mut bell = Bell::new();
    // The other tests in this process open things, too: one round in which nothing stays is enough.
    let mut round = || {
        let a = count();
        for _ in 0..300 { log.more(windows_now()); log.read(windows_now()); bell.wait(0); installer_works(); file_of(std::process::id() as usize); line_of(std::process::id() as usize); }
        let b = count();
        println!("{a} then {b}");
        b < a + 60
    };
    assert!((0..10).any(|_| round()));
}
#[test]
fn what_lies_where_setups_lie() {
    for (p, yes) in [(r"c:\users\me\downloads\lantern.exe", true), (r"d:\downloads\lantern 2\start.exe", true), (r"c:\users\me\downloads\my project\tools\bin\texconv.exe", false), (r"c:\users\me\appdata\local\temp\is-abc.tmp\lantern.tmp", true), (r"c:\program files\lantern\lantern.exe", false)] { assert_eq!(unpacked(p), yes, "{p}"); }
    for (p, yes) in [(r"c:\users\me\appdata\local\temp\a\debug\build\x\build-script-build.exe", true), (r"c:\me\target\release\my-setup.exe", true), (r"c:\users\me\downloads\lantern-setup.exe", false), (r"c:\users\me\downloads\release\setup.exe", false)] { assert_eq!(built(p), yes, "{p}"); }
}
/// Two setups open at once: the one begun two days ago doesn't give its day to the other's list.
#[test]
fn each_list_begins_with_its_own_setup() {
    let d = room("two");
    let start = windows_now();
    let mut log = Log::begin(start);
    std::thread::sleep(Duration::from_millis(1100));
    let home = d.join("Lantern");
    std::fs::create_dir(&home).unwrap();
    std::fs::write(home.join("lantern.exe"), "x").unwrap();
    log.read(windows_now());
    let two_days = 2 * DAY * 10_000_000;
    let kite = Process { id: 8, parent: 1, name: "kite-setup.exe".into(), since: start - two_days, file: r"C:\x\kite-setup.exe".into(), wrote: 0 };
    let lantern_setup = Process { id: 9, parent: 1, name: "lantern-setup.exe".into(), since: start, file: r"C:\x\lantern-setup.exe".into(), wrote: 0 };
    let nameless = Process { id: 9, parent: 1, name: "setup.exe".into(), since: start, file: r"C:\x\setup.exe".into(), wrote: 0 };
    let before = books(start, vec![]);
    let mut got = vec![];
    for second in [lantern_setup, nameless] {
        let (r, _) = records(&before, &[entry(windows_now())], &log, &[lantern(&home)], &Told { setups: vec![kite.clone(), second], awake: start, ..Told::default() }, &[]);
        got.push(r.iter().find(|r| r.name == "Lantern").map(|r| r.start));
    }
    std::fs::remove_dir_all(&d).unwrap();
    assert_eq!(got, [Some(seconds(start)), Some(seconds(start))]);
}
/// The same version installed over itself: its own setup ran and wrote its entry again, so it's noted. Without its
/// own setup, or with the entry written before that began, nothing happened to it.
#[test]
fn the_same_version_installed_over_itself_is_noted() {
    let d = room("over");
    let home = d.join(r"Program Files\Lantern");
    std::fs::create_dir_all(&home).unwrap();
    let start = windows_now();
    let mut log = Log::begin(start);
    std::thread::sleep(Duration::from_millis(1100));
    std::fs::write(home.join("lantern.exe"), "x").unwrap();
    std::fs::write(home.join("lantern.dll"), "x").unwrap();
    log.read(windows_now());
    let own = Process { id: 9, parent: 1, name: "lantern-setup.exe".into(), since: start, file: r"C:\x\lantern-setup.exe".into(), wrote: 0 };
    let other = Process { id: 8, parent: 1, name: "kite-setup.exe".into(), since: start, file: r"C:\x\kite-setup.exe".into(), wrote: 0 };
    let mut got = vec![];
    for (setup, written) in [(own.clone(), windows_now()), (other, windows_now()), (own, start - 10 * SECOND)] {
        crate::watch::stage::set(Some(crate::watch::stage::Stage { room: d.to_string_lossy().into_owned(), now: seconds(windows_now()), tasks: vec![], entries: [(KEY.to_lowercase(), written)].into() }));
        let before = books(start, vec![(KEY.into(), "2".into())]);
        // Its list from when it was first installed, a week ago.
        let first = Record { keys: vec![KEY.into()], name: "Lantern".into(), start: seconds(start) - 7 * DAY, end: seconds(start) - 7 * DAY, auto: Auto::Seen, file: "1-0.txt".into(), entries: vec![Entry { what: What::Dir, path: home.to_string_lossy().into_owned(), new: true, sure: Sure::Certain, why: "its home".into(), mark: 0 }], ..Record::default() };
        let (r, _) = records(&before, &[], &log, &[lantern(&home)], &Told { setups: vec![setup], awake: start, ..Told::default() }, &[first]);
        crate::watch::stage::set(None);
        got.push(certain(&r, "lantern.exe"));
    }
    std::fs::remove_dir_all(&d).unwrap();
    assert_eq!(got, [true, false, false]);
}
