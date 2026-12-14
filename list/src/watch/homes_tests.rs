//! From the look to the ticks, with real small folders of its own.
use super::*;
use crate::{find::{self, Scan}, Broken, From, Role};
use std::os::windows::fs::MetadataExt;

fn program(name: &str, key: &str, home: &str, told: bool) -> Program {
    Program { from: From::Setup, keys: vec![w(&format!(r"\REGISTRY\MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{key}"))], name: name.into(), maker: "Akari".into(), version: "2".into(), day: None, about: false, used: None, home: Some(w(home)), told, outside: None, unplugged: false, claims: None, icon: String::new(), only_me: false, remove: String::new(), quiet: String::new(), broken: Broken::None, hidden: None, role: Role::Own, guarded: false }
}
struct Place(PathBuf);
impl Drop for Place { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
fn place(name: &str) -> Place {
    let p = std::env::temp_dir().join(format!("try-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    Place(PathBuf::from(std::fs::canonicalize(&p).unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_string()))
}
fn file(p: PathBuf, text: &str) { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, text).unwrap(); }
fn number(p: &Path) -> u64 {
    use windows_sys::Win32::Storage::FileSystem::*;
    unsafe {
        let z: Vec<u16> = p.to_string_lossy().encode_utf16().chain([0]).collect();
        let h = CreateFileW(z.as_ptr(), 0x80, 7, null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, null_mut());
        let mut i: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        assert!(GetFileInformationByHandle(h, &mut i) != 0);
        CloseHandle(h);
        (i.nFileIndexHigh as u64) << 32 | i.nFileIndexLow as u64
    }
}
fn books(time: u64, programs: Vec<(String, String)>) -> Books { let mut b = Books::default(); (b.time, b.programs) = (time, programs); b }
fn at(p: &str) -> Sure { if p == "Certain" { Sure::Certain } else { Sure::Probably } }
fn sure(r: &Record, end: &str) -> Option<Sure> { r.entries.iter().find(|e| e.path.to_lowercase().ends_with(&end.to_lowercase())).map(|e| e.sure) }
/// What find says of this folder: ticked, and the sentence.
fn says(p: &Program, rec: Option<&Record>, scan: &Scan, what: &Path) -> Option<(bool, String)> {
    let me = std::env::var("USERPROFILE").unwrap();
    let t = World::usual(&me[..2], me.rsplit('\\').next().unwrap(), "S-1-5-21-1-2-3-1001");
    let mut who = Who::light(p);
    who.keys.clear(); // its own uninstaller ran
    find::find_with(&who, &[], scan, &t, rec).into_iter().find(|f| matches!(&f.thing, find::Thing::Path(q) if show(q).eq_ignore_ascii_case(&what.to_string_lossy()))).map(|f| (f.ticked, f.says))
}
fn once(before: Books, log: &Log, p: &Program, told: Told, known: &[Record]) -> Record { records(&before, &[], log, std::slice::from_ref(p), &told, known).0.remove(0) }

/// It came while nobody watched. Days later the person signs in; meanwhile they played.
#[test]
fn saves_made_before_the_look_are_not_the_programs() {
    let d = place("saves");
    let home = d.0.join("Lantern");
    let before = books(windows_now() - SECOND, vec![]);
    file(home.join("lantern.exe"), "x");
    file(home.join(r"saves\slot1.sav"), "hours of play");
    { use std::os::windows::fs::FileTimesExt; std::fs::File::options().write(true).open(home.join(r"saves\slot1.sav")).unwrap().set_times(std::fs::FileTimes::new().set_created(std::time::SystemTime::now() + std::time::Duration::from_secs(3600))).unwrap(); }
    let p = program("Lantern", "T1", &home.to_string_lossy(), true);
    let r = once(before, &Log::default(), &p, Told { awake: u64::MAX, ..Told::default() }, &[]);
    println!("{:?}", says(&p, None, &Scan::default(), &home));
    let s = says(&p, Some(&r), &Scan::default(), &home).unwrap();
    println!("{s:?}");
    assert!(!says(&p, None, &Scan::default(), &home).unwrap().0, "without a list it isn't ticked");
    assert!(!s.0, "ticked with a list: {}", s.1);
}
/// The folder was only worked out from its picture: D:\Stuff, with the person's own things put there in the same minutes.
#[test]
fn a_folder_only_worked_out_is_not_its_own() {
    let d = place("guessed");
    let home = d.0.join("Stuff");
    let before = books(windows_now() - SECOND, vec![]);
    file(home.join("lantern.exe"), "x");
    file(home.join("holiday.jpg"), "x");
    let p = program("Lantern", "T2", &home.to_string_lossy(), false);
    assert!(Who::light(&p).guessed);
    let r = once(before, &Log::default(), &p, Told::default(), &[]);
    assert!(!says(&p, None, &Scan::default(), &home).unwrap().0);
    let s = says(&p, Some(&r), &Scan::default(), &home).unwrap();
    assert!(!s.0, "{}", s.1);
}
/// An old folder was only renamed in those minutes. The journal knows that, and that its files weren't touched.
#[test]
fn a_renamed_folder_is_not_new() {
    let d = place("renamed");
    let home = d.0.join("Lantern");
    file(home.join("old.ini"), "years old");
    file(home.join("lantern.exe"), "x");
    { use std::os::windows::fs::FileTimesExt; std::fs::File::options().write(true).open(home.join("old.ini")).unwrap().set_times(std::fs::FileTimes::new().set_created(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))).unwrap(); }
    let now = windows_now();
    let log = Log::parse(&format!("drive {} 1 1 0\n{:x} {now:x} 1\n{:x} {now:x} 2", &home.to_string_lossy()[..1], number(&home), number(&home.join("lantern.exe"))));
    assert!(std::fs::metadata(home.join("old.ini")).unwrap().creation_time() < now + SECOND);
    let p = program("Lantern", "T3", &home.to_string_lossy(), true);
    let r = once(books(now - SECOND, vec![]), &log, &p, Told { setups: vec![Process { id: 1, parent: 0, name: "setup.exe".into(), since: now, file: "setup.exe".into(), wrote: 0 }], ..Told::default() }, &[]);
    assert_eq!(sure(&r, "lantern.exe"), Some(at("Certain")));
    assert_ne!(sure(&r, "old.ini"), Some(Sure::Certain));
}
/// An update. In the minutes before it the person drew something, and the program keeps drawings in its own folder.
#[test]
fn what_the_person_made_before_an_update() {
    let d = place("update");
    let home = d.0.join("Lantern");
    file(home.join("lantern.exe"), "x");
    file(home.join(r"projects\mine.kra"), "a drawing");
    let now = windows_now();
    let mut p = program("Lantern", "T4", &home.to_string_lossy(), true);
    let key = show(&p.keys[0]);
    let old = Record { start: 1, end: 2, auto: Auto::Seen, keys: vec![key.clone()], entries: vec![Entry { what: What::Dir, path: home.to_string_lossy().into(), new: true, sure: Sure::Certain, why: String::new(), mark: 0 }], file: "1-0.txt".into(), ..Record::default() };
    p.version = "3".into();
    let log = Log::parse(&format!("drive {} 1 1 0\n{:x} {now:x} 2\n{:x} {now:x} 2", &home.to_string_lossy()[..1], number(&home.join("lantern.exe")), number(&home.join(r"projects\mine.kra"))));
    let r = once(books(now - SECOND, vec![(key, "2".into())]), &log, &p, Told { setups: vec![Process { id: 1, parent: 0, name: "setup.exe".into(), since: now - SECOND, file: "setup.exe".into(), wrote: 0 }], ..Told::default() }, &[old]);
    assert_eq!(r.adds, "1-0.txt");
    assert_eq!(sure(&r, "lantern.exe"), Some(Sure::Certain));
    assert_ne!(sure(&r, "mine.kra"), Some(Sure::Certain));
}
/// Amazon Photos by Amazon, and the person's own new folder called Photos: what a list that calls it certain leads to.
/// The rules don't call it certain any more, see rules_nasty.rs.
#[test]
#[ignore = "shows what a wrong list leads to"]
fn a_folder_that_only_shares_a_word_is_not_ticked() {
    let d = place("word");
    let own = d.0.join("Photos");
    file(own.join("holiday.jpg"), "x");
    let mark = photo::mark_of(&own.join("holiday.jpg")).unwrap();
    let mut p = program("Amazon Photos", "T5", r"C:\Nowhere\Amazon Photos", true);
    p.maker = "Amazon".into();
    let e = |what, path: &Path, mark| Entry { what, path: path.to_string_lossy().into(), new: true, sure: Sure::Certain, why: "a new folder called like it".into(), mark };
    let r = Record { auto: Auto::Seen, entries: vec![e(What::Dir, &own, 0), e(What::File, &own.join("holiday.jpg"), mark)], ..Record::default() };
    let s = says(&p, Some(&r), &Scan::default(), &own).unwrap();
    assert!(!s.0, "{}", s.1);
}
/// A list that itself isn't sure about a file must not make "nothing in it changed since" out of it.
#[test]
fn a_file_the_list_is_not_sure_about_is_not_its_own() {
    let d = place("unsure");
    let home = d.0.join("Lantern");
    file(home.join("lantern.exe"), "x");
    file(home.join("mine.docx"), "x");
    let p = program("Lantern", "T6", &home.to_string_lossy(), true);
    for (other, auto) in [(Sure::Probably, Auto::Seen), (Sure::Other, Auto::No)] {
        let e = |what, path: &Path, sure| Entry { what, path: path.to_string_lossy().into(), new: true, sure, why: String::new(), mark: photo::mark_of(path).unwrap() };
        let r = Record { auto, entries: vec![e(What::Dir, &home, Sure::Certain), e(What::File, &home.join("lantern.exe"), Sure::Certain), e(What::File, &home.join("mine.docx"), other)], ..Record::default() };
        let s = says(&p, Some(&r), &Scan::default(), &home).unwrap();
        assert!(!s.0, "{other:?}: {}", s.1);
    }
}
/// The person's own task copies the program's folder somewhere. Even if a list calls it certain, it stays unticked.
#[test]
fn a_task_that_only_mentions_it_stays_unticked() {
    let p = program("Lantern", "T7", r"C:\Program Files\Lantern", true);
    let runs = r#"C:\WINDOWS\SYSTEM32\ROBOCOPY.EXE "C:\PROGRAM FILES\LANTERN" D:\BACKUP"#;
    let scan = Scan { tasks: vec![(r"\My backup".into(), runs.into())], ..Scan::default() };
    let r = Record { auto: Auto::Seen, entries: vec![Entry { what: What::Task, path: r"\My backup".into(), new: true, sure: Sure::Certain, why: String::new(), mark: 0 }], ..Record::default() };
    let t = World::usual("C:", "mika", "S-1-5-21-1-2-3-1001");
    let tick = |r: Option<&Record>| find::find_with(&Who::light(&p), &[], &scan, &t, r).into_iter().find(|f| matches!(f.thing, find::Thing::Task(_))).map(|f| (f.ticked, f.says));
    println!("{:?}", tick(None));
    assert!(!tick(None).is_some_and(|f| f.0));
    assert!(!tick(Some(&r)).unwrap().0, "{:?}", tick(Some(&r)));
}
