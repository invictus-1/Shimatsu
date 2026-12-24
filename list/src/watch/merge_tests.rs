// SPDX-License-Identifier: GPL-3.0-only
//! Ordinary installations after the fixes were put together, with small real folders of its own: what must not become
//! certain, and what of the program's own must not get lost.
use super::*;
use std::os::windows::fs::{FileTimesExt, MetadataExt, OpenOptionsExt};
use std::time::{Duration, SystemTime};

const HOUR: u64 = 3600;
struct Room(PathBuf);
impl Drop for Room { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
fn room(name: &str) -> Room {
    let d = std::env::temp_dir().canonicalize().unwrap();
    let d = PathBuf::from(d.to_string_lossy().trim_start_matches(r"\\?\")).join(format!("rev7-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    Room(d)
}
fn put(p: &Path) { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, "x").unwrap(); }
/// As if this was made so many seconds ago.
fn aged(p: &Path, secs: u64) {
    let t = SystemTime::now() - Duration::from_secs(secs);
    std::fs::OpenOptions::new().access_mode(0x100).custom_flags(0x0200_0000).open(p).unwrap().set_times(std::fs::FileTimes::new().set_created(t).set_modified(t)).unwrap();
}
fn age(p: &Path) -> u64 { (windows_now() + SECOND).saturating_sub(std::fs::metadata(p).unwrap().creation_time()) / SECOND }
fn key(k: &str) -> String { format!(r"\REGISTRY\USER\S-1-0-0\Software\Microsoft\Windows\CurrentVersion\Uninstall\{k}") }
fn program(name: &str, k: &str, home: Option<&Path>) -> Program {
    Program { from: crate::From::Setup, keys: vec![w(&key(k))], name: name.into(), maker: "Akari".into(), version: "2".into(), day: None, about: false, used: None, home: home.map(|h| up(&w(&h.to_string_lossy()))), told: true, outside: None, unplugged: false, claims: None, icon: String::new(), only_me: true, remove: String::new(), quiet: String::new(), broken: crate::Broken::None, hidden: None, role: crate::Role::Own, guarded: false }
}
fn entry(k: &str, when: u64) -> New { New { what: What::Key, path: key(k), when, mark: 0, text: String::new() } }
fn setup(file: &str, since: u64) -> Process { Process { id: 9, parent: 1, name: file.rsplit('\\').next().unwrap().into(), since, file: file.into(), wrote: 0 } }
fn books(time: u64, programs: Vec<(String, String)>) -> Books { let mut b = Books::default().with(programs, crate::find::scan::tasks().into_iter().map(|t| t.0).collect()); b.time = time; b }
fn sure(r: &[Record], p: &Path) -> Option<Sure> { r.iter().flat_map(|r| &r.entries).find(|e| e.path.eq_ignore_ascii_case(&p.to_string_lossy())).map(|e| e.sure) }
fn told(setups: Vec<Process>) -> Told { Told { setups, ..Told::default() } }
fn noted(k: &str, what: &[&Path]) -> Record {
    Record { start: 1, end: 2, auto: Auto::Seen, keys: vec![key(k)], file: "1-0.txt".into(), entries: what.iter().map(|p| Entry { what: if p.is_dir() { What::Dir } else { What::File }, path: p.to_string_lossy().into_owned(), new: true, sure: Sure::Certain, why: String::new(), mark: 1 }).collect(), ..Record::default() }
}
/// Starts the journal after what is there by now.
fn start() -> (u64, Log) { std::thread::sleep(Duration::from_millis(1100)); let t = windows_now(); (t, Log::begin(t)) }

/// What Windows does with a name that is given again within some seconds, by the ways setups do it: does the new file get
/// the old one's birthday? Only shows it.
#[test]
fn how_windows_keeps_birthdays() {
    use windows_sys::Win32::Storage::FileSystem::*;
    let d = room("birthdays");
    let z = |p: &Path| wz(&p.to_string_lossy());
    let (a, b, h, o) = (d.0.join("a.db"), d.0.join("b.tmp"), d.0.join("Lantern"), d.0.join("Lantern.old"));
    let say = |what: &str, p: &Path| { println!("{what}: {} s old", age(p)); aged(p, 400 * HOUR); };
    put(&a); aged(&a, 400 * HOUR); std::fs::create_dir(&h).unwrap(); aged(&h, 400 * HOUR);
    unsafe {
        put(&b); assert!(MoveFileExW(z(&b).as_ptr(), z(&a).as_ptr(), MOVEFILE_REPLACE_EXISTING) != 0); say("file replaced by moving", &a);
        assert!(DeleteFileW(z(&a).as_ptr()) != 0); put(&a); say("file deleted and made again", &a);
        assert!(MoveFileW(z(&a).as_ptr(), z(&d.0.join("a.bak")).as_ptr()) != 0); put(&a); say("file renamed away and made again", &a);
        put(&b); assert!(ReplaceFileW(z(&a).as_ptr(), z(&b).as_ptr(), null(), 0, null(), null()) != 0); say("file replaced by ReplaceFile", &a);
        assert!(RemoveDirectoryW(z(&h).as_ptr()) != 0); std::fs::create_dir(&h).unwrap(); say("folder removed and made again", &h);
        assert!(MoveFileW(z(&h).as_ptr(), z(&o).as_ptr()) != 0); std::fs::create_dir(&h).unwrap(); say("folder renamed away and made again", &h);
    }
}

/// While the setup is open, or right after, the person moves an old file of theirs into the new folder.
#[test]
fn an_old_file_moved_into_the_new_folder_is_the_persons() {
    let d = room("moved");
    let mine = d.0.join("atlas.dat");
    put(&mine); aged(&mine, 400 * HOUR);
    let (t, mut log) = start();
    let home = d.0.join("Lantern");
    put(&home.join("lantern.exe")); put(&home.join("base.dat"));
    std::fs::rename(&mine, home.join("atlas.dat")).unwrap();
    log.read(windows_now());
    let r = records(&books(t, vec![]), &[entry("L", windows_now())], &log, &[program("Lantern", "L", Some(&home))], &told(vec![setup(r"C:\x\lantern-setup.exe", t)]), &[]).0;
    assert_eq!((sure(&r, &home.join("lantern.exe")), sure(&r, &home.join("base.dat"))), (Some(Sure::Certain), Some(Sure::Certain)));
    assert_ne!(sure(&r, &home.join("atlas.dat")), Some(Sure::Certain));
}
/// The program keeps the person's library in its own folder and saves it by replacing it. That happens beside an update.
/// What the list knew as the program's own, and was replaced the same way, stays its own.
#[test]
fn a_library_saved_beside_an_update() {
    let d = room("library");
    let home = d.0.join("Lantern");
    let (exe, own, mine) = (home.join("lantern.exe"), home.join("shapes.dat"), home.join("library.dat"));
    for f in [&exe, &own, &mine] { put(f); aged(f, 400 * HOUR); }
    let base = noted("L", &[&home, &exe, &own]);
    let (t, mut log) = start();
    // Out of the way, then written anew: Windows gives the new file the old one's birthday.
    for f in [&exe, &own, &mine] { std::fs::rename(f, f.with_extension("bak")).unwrap(); put(f); }
    put(&home.join("new.dat"));
    log.read(windows_now());
    if age(&mine) < HOUR { println!("Windows doesn't keep birthdays here"); return; }
    let r = records(&books(t, vec![(key("L"), "1".into())]), &[], &log, &[program("Lantern", "L", Some(&home))], &told(vec![setup(r"C:\x\lantern-setup.exe", t)]), &[base]).0;
    assert_eq!((sure(&r, &exe), sure(&r, &own), sure(&r, &home.join("new.dat"))), (Some(Sure::Certain), Some(Sure::Certain), Some(Sure::Certain)));
    assert_ne!(sure(&r, &mine), Some(Sure::Certain));
}
/// The person made "Tools" two hours ago and put things in it. Now a small setup nobody saw puts a program there, too.
#[test]
fn a_folder_called_tools_from_this_morning() {
    let d = room("tools");
    let home = d.0.join("Tools");
    put(&home.join("my-list.dat")); put(&home.join("lantern.exe"));
    aged(&home.join("my-list.dat"), 2 * HOUR); aged(&home, 2 * HOUR);
    let now = windows_now();
    // Without a journal, as on a second drive, and with one tool from Downloads running all day.
    for setups in [vec![], vec![setup(r"C:\Users\Mika\Downloads\viewer.exe", now - 5 * HOUR * SECOND), setup(r"C:\x\setup.exe", now - 60 * SECOND)]] {
        let r = records(&books(now - 24 * HOUR * SECOND, vec![]), &[entry("L", now)], &Log::default(), &[program("Lantern", "L", Some(&home))], &told(setups), &[]).0;
        assert_ne!(sure(&r, &home.join("my-list.dat")), Some(Sure::Certain));
    }
}
/// The same folder, but the setup made it. Also its own folder with its own name, hours before the entry: a big game.
#[test]
fn folders_the_setup_made() {
    let d = room("made");
    let now = windows_now();
    for (n, before, setups) in [("Tools", 60, vec![]), ("Tools", 1500, vec![setup(r"C:\x\setup.exe", now - 1600 * SECOND)]), ("Lantern", 2 * HOUR, vec![])] {
        let home = d.0.join(format!("{n}{before}")).join(n);
        put(&home.join("lantern.exe"));
        aged(&home, before);
        let r = records(&books(now - 24 * HOUR * SECOND, vec![]), &[entry("L", now)], &Log::default(), &[program("Lantern", "L", Some(&home))], &told(setups), &[]).0;
        assert_eq!(sure(&r, &home.join("lantern.exe")), Some(Sure::Certain), "{n} {before}");
    }
}
/// The person moved their games to another drive and left a link in their place. The setup is told the link. The journal
/// had lost something, so what is old can't be told by it.
#[test]
fn a_new_link_to_an_old_folder() {
    let d = room("link");
    let old = d.0.join("Old");
    put(&old.join("mine.dat")); aged(&old.join("mine.dat"), 400 * HOUR); aged(&old, 400 * HOUR);
    let (t, mut log) = start();
    let link = d.0.join("Lantern");
    assert!(std::os::windows::process::CommandExt::creation_flags(&mut std::process::Command::new("cmd"), 0x0800_0000).args(["/c", "mklink", "/J"]).arg(&link).arg(&old).output().unwrap().status.success());
    log.read(windows_now());
    let text: String = log.text().lines().map(|l| if l.starts_with("drive") { format!("{} {}\n", l.rsplit_once(' ').unwrap().0, windows_now() + 5 * SECOND) } else { format!("{l}\n") }).collect();
    let r = records(&books(t, vec![]), &[entry("L", windows_now())], &Log::parse(&text), &[program("Lantern", "L", Some(&link))], &told(vec![setup(r"C:\x\setup.exe", t)]), &[]).0;
    let s = sure(&r, &link.join("mine.dat"));
    std::fs::remove_dir(&link).unwrap();
    assert_ne!(s, Some(Sure::Certain));
}
/// An older version was there, but in no list. Its new setup removes it first and makes the folder again at once.
#[test]
fn a_folder_removed_and_made_again() {
    let d = room("again");
    let home = d.0.join("Lantern");
    put(&home.join("lantern.exe")); aged(&home.join("lantern.exe"), 400 * HOUR); aged(&home, 400 * HOUR);
    let (t, mut log) = start();
    std::fs::remove_dir_all(&home).unwrap();
    put(&home.join("lantern.exe")); put(&home.join("base.dat"));
    log.read(windows_now());
    println!("folder is {} s old", age(&home));
    let r = records(&books(t, vec![(key("L"), "1".into())]), &[], &log, &[program("Lantern", "L", Some(&home))], &told(vec![setup(r"C:\x\lantern-setup.exe", t)]), &[]).0;
    assert_eq!((sure(&r, &home.join("lantern.exe")), sure(&r, &home.join("base.dat"))), (Some(Sure::Certain), Some(Sure::Certain)));
}
/// An update that renames the old folder away and a new one in its place, and carries the person's things over.
#[test]
fn an_update_by_renaming_the_folder() {
    let d = room("swap");
    let home = d.0.join("Lantern");
    for f in ["lantern.exe", r"data\library.dat"] { put(&home.join(f)); aged(&home.join(f), 400 * HOUR); }
    aged(&home, 400 * HOUR);
    let base = noted("L", &[&home, &home.join("lantern.exe")]);
    let (t, mut log) = start();
    let new = d.0.join("Lantern.new");
    for f in ["lantern.exe", "base.dat", r"plugins\a.dll"] { put(&new.join(f)); }
    std::fs::create_dir(new.join("data")).unwrap();
    std::fs::rename(&home, d.0.join("Lantern.old")).unwrap();
    std::fs::rename(&new, &home).unwrap();
    std::fs::rename(d.0.join(r"Lantern.old\data\library.dat"), home.join(r"data\library.dat")).unwrap();
    log.read(windows_now());
    for base in [vec![base], vec![]] {
        let r = records(&books(t, vec![(key("L"), "1".into())]), &[], &log, &[program("Lantern", "L", Some(&home))], &told(vec![setup(r"C:\x\lantern-setup.exe", t)]), &base).0;
        for f in ["lantern.exe", "base.dat", r"plugins\a.dll"] { assert_eq!(sure(&r, &home.join(f)), Some(Sure::Certain), "{f} with {} lists", base.len()); }
        assert_ne!(sure(&r, &home.join(r"data\library.dat")), Some(Sure::Certain));
    }
}
/// Per account, with "app-1.0.0" inside. Later its own updater puts "app-1.0.1" beside it, and no setup is seen.
#[test]
fn an_app_with_a_folder_for_each_version() {
    let d = room("squirrel");
    let home = d.0.join("Lantern");
    let files = |v: &str| ["Update.exe".to_string(), format!(r"app-{v}\Lantern.exe"), format!(r"app-{v}\icudtl.dat"), format!(r"app-{v}\LICENSES.chromium.html"), format!(r"app-{v}\resources\app.asar"), format!(r"packages\Lantern-{v}-full.nupkg")];
    let (t, mut log) = start();
    for f in files("1.0.0") { put(&home.join(f)); }
    log.read(windows_now());
    let mut first = records(&books(t, vec![]), &[entry("L", windows_now())], &log, &[program("Lantern", "L", Some(&home))], &told(vec![setup(r"C:\Users\Mika\Downloads\LanternSetup.exe", t)]), &[]).0;
    for f in files("1.0.0") { assert_eq!(sure(&first, &home.join(&f)), Some(Sure::Certain), "{f}"); }
    (first[0].file, first[0].end) = ("1-0.txt".into(), 2);
    let (t, mut log) = start();
    for f in files("1.0.1") { if f != "Update.exe" { put(&home.join(f)); } }
    put(&home.join(r"app-1.0.1\notes\mine.docx"));
    log.read(windows_now());
    let r = records(&books(t, vec![(key("L"), "1".into())]), &[], &log, &[program("Lantern", "L", Some(&home))], &told(vec![]), &first).0;
    assert_eq!(r[0].adds, "1-0.txt");
    for f in &files("1.0.1")[1..] { assert_eq!(sure(&r, &home.join(f)), Some(Sure::Certain), "{f}"); }
    assert_ne!(sure(&r, &home.join(r"app-1.0.1\notes\mine.docx")), Some(Sure::Certain));
}
/// A setup that brings a package: two entries, one program. The package's entry is hidden. Windows and the person only
/// know the other one, so that one needs the list. First both say the same folder, then only the package.
#[test]
fn a_setup_around_a_package() {
    const CODE: &str = "{00112233-4455-6677-8899-AABBCCDDEEFF}";
    let d = room("bundle");
    let (t, mut log) = start();
    let home = d.0.join("Lantern");
    put(&home.join("lantern.exe"));
    log.read(windows_now());
    for both in [true, false] {
        let seen = program("Lantern", "Lantern 2", both.then_some(home.as_path()));
        let mut inner = program("Lantern", CODE, Some(&home));
        (inner.from, inner.hidden) = (crate::From::Msi(CODE.into()), Some(crate::Hidden::Asked));
        for list in [[seen.clone(), inner.clone()], [inner, seen]] {
            let now = windows_now();
            let r = records(&books(t, vec![]), &[entry("Lantern 2", now), entry(CODE, now)], &log, &list, &told(vec![setup(r"C:\x\setup.exe", t)]), &[]).0;
            let its = r.iter().find(|r| r.keys.contains(&key("Lantern 2"))).expect("no list");
            assert_eq!(sure(std::slice::from_ref(its), &home.join("lantern.exe")), Some(Sure::Certain), "both: {both}");
        }
    }
    // Two programs of one maker that share a folder stay apart.
    let two = [program("Lantern", "A", Some(&home)), program("Kite", "B", Some(&home))];
    let now = windows_now();
    let r = records(&books(t, vec![]), &[entry("A", now), entry("B", now)], &log, &two, &told(vec![setup(r"C:\x\setup.exe", t)]), &[]).0;
    assert_ne!(sure(&r, &home.join("lantern.exe")), Some(Sure::Certain));
}
/// Nobody saw a setup of another account (an administrator signed for it): its file may be unknown. The home still counts.
#[test]
fn a_setup_started_as_another_account() {
    let d = room("admin");
    let (t, mut log) = start();
    let home = d.0.join("Lantern");
    put(&home.join("lantern.exe"));
    log.read(windows_now());
    let mut s = setup("setup.exe", t);
    s.file = String::new();
    for setups in [vec![s], vec![]] {
        let r = records(&books(t, vec![]), &[entry("L", windows_now())], &log, &[program("Lantern", "L", Some(&home))], &told(setups), &[]).0;
        assert_eq!(sure(&r, &home.join("lantern.exe")), Some(Sure::Certain));
    }
}
/// A part that two packages use stands in Windows' books under both numbers. Any part here with several will do.
#[test]
fn who_else_uses_a_part() {
    let top = r"\REGISTRY\MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-18\Components";
    let read = shimatsu_core::reg::Rights { admin: false };
    let Ok(k) = shimatsu_core::reg::Key::open(None, &w(top), read, false) else { return };
    let shared = k.children().unwrap_or_default().into_iter().take(20_000).find_map(|c| {
        let n = shimatsu_core::reg::Key::open(Some(&k), &c, read, false).ok()?.value_names().ok()?;
        (n.len() > 1).then(|| (format!("{top}\\{}", show(&c)), show(&n[0]), n.len()))
    });
    let Some((key, first, n)) = shared else { println!("none here"); return };
    let mine = vec![Thing::new(What::Value, &format!("{key}|{first}"), r"C:\x")];
    assert_eq!(others_parts(&mine).len(), n - 1);
}

// ---- from the list to the ticks ----

/// Is this ticked once its own uninstaller ran? As `remove::leftovers` asks: with the entries it had, which are gone now.
fn ticked(p: &Program, rec: Option<&Record>, what: &Path) -> Option<(bool, String)> {
    let me = std::env::var("USERPROFILE").unwrap();
    let t = World::usual(&me[..2], me.rsplit('\\').next().unwrap(), "S-1-5-21-1-2-3-1001");
    crate::find::find_with(&Who::light(p), &[], &crate::find::Scan::default(), &t, rec).into_iter()
        .find(|f| matches!(&f.thing, crate::find::Thing::Path(q) if show(q).eq_ignore_ascii_case(&what.to_string_lossy()))).map(|f| (f.ticked, f.says))
}
/// An ordinary program: what its uninstaller left in its folder. base.dat could be anything, so since round 2 the folder
/// stays unticked and says why, with a list and without (automatic watching can't prove it came with the setup).
/// Saves made before the look are never ticked. The tests in homes_tests.rs take the program's entries away.
#[test]
fn what_an_ordinary_uninstaller_leaves_is_ticked() {
    for mine in [None, Some("slot1.sav"), Some("wallet.dat")] {
        let d = room("ticks");
        let (t, mut log) = start();
        let home = d.0.join("Lantern");
        for f in ["lantern.exe", "base.dat", r"lang\en.json"] { put(&home.join(f)); }
        if let Some(m) = mine { put(&home.join(m)); }
        log.read(windows_now());
        let p = program("Lantern", "L", Some(&home));
        let r = records(&books(t, vec![]), &[entry("L", windows_now())], &log, std::slice::from_ref(&p), &told(vec![setup(r"C:\x\lantern-setup.exe", t)]), &[]).0;
        std::fs::remove_file(home.join("lantern.exe")).unwrap();
        for rec in [None, Some(&r[0])] {
            let s = ticked(&p, rec, &home).unwrap();
            assert!(!s.0, "{mine:?}, list: {}: {}", rec.is_some(), s.1);
            assert!(mine.is_some() || s.1.contains("can't tell what some of its files are"), "list: {}: {}", rec.is_some(), s.1);
        }
    }
}
/// A package that doesn't say where it lives: its folder is only known from its list. Another program was put in there since.
#[test]
fn a_program_put_into_a_folder_only_the_list_knows() {
    let d = room("guest");
    let home = d.0.join("Lantern");
    put(&home.join("lantern.ini"));
    let mut r = noted("L", &[&home, &home.join("lantern.ini")]);
    r.entries[1].mark = photo::mark_of(&home.join("lantern.ini")).unwrap();
    let p = program("Lantern", "L", None);
    assert!(ticked(&p, Some(&r), &home).unwrap().0);
    put(&home.join("kite.exe"));
    let s = ticked(&p, Some(&r), &home).unwrap();
    assert!(!s.0, "{}", s.1);
}
/// How it is on purpose: one "other" file that came into its own folder since takes the tick away, but only if there is a list.
#[test]
#[ignore = "shows how it is: a list makes it more careful than none"]
fn a_list_takes_the_tick_away() {
    let d = room("since");
    let (t, mut log) = start();
    let home = d.0.join("Lantern");
    for f in ["lantern.exe", "base.dat"] { put(&home.join(f)); }
    log.read(windows_now());
    let p = program("Lantern", "L", Some(&home));
    let r = records(&books(t, vec![]), &[entry("L", windows_now())], &log, std::slice::from_ref(&p), &told(vec![setup(r"C:\x\lantern-setup.exe", t)]), &[]).0;
    std::fs::remove_file(home.join("lantern.exe")).unwrap();
    put(&home.join("index.db"));
    println!("without: {:?}\nwith: {:?}", ticked(&p, None, &home), ticked(&p, Some(&r[0]), &home));
    assert_eq!(ticked(&p, None, &home).unwrap().0, ticked(&p, Some(&r[0]), &home).unwrap().0);
}
/// Its entry was written long before the last files, as when a program is downloaded piece by piece after it's in the list.
#[test]
#[ignore = "shows how it is: the program's own late files aren't certain"]
fn the_entry_first_and_the_files_after() {
    // Any old entry of this PC will do as "written long ago"; it's only read.
    let top = r"\REGISTRY\MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    let k = shimatsu_core::reg::Key::open(None, &w(top), shimatsu_core::reg::Rights { admin: false }, false).unwrap().children().unwrap().remove(0);
    let d = room("late");
    let (t, mut log) = start();
    let home = d.0.join("Lantern");
    for f in ["lantern.exe", "level1.bin", "base.pak"] { put(&home.join(f)); }
    log.read(windows_now());
    let mut p = program("Lantern", "L", Some(&home));
    p.keys = vec![join(&w(top), &k)];
    let r = records(&books(t, vec![]), &[], &log, &[p], &told(vec![setup(r"C:\x\lantern-setup.exe", t)]), &[]).0;
    println!("{:?}", ["lantern.exe", "level1.bin", "base.pak"].map(|f| sure(&r, &home.join(f))));
    assert_eq!(sure(&r, &home.join("level1.bin")), Some(Sure::Certain));
}
#[path = "last_tests.rs"]
mod last_tests;

/// A Scoop package's leftovers: Scoop's own folders are never offered, what it keeps of the person's data stays theirs.
#[test]
fn package_tools_folders_are_never_leftovers() {
    let d = room("scoop");
    let root = d.0.join("scoop");
    let (apps, persist, home) = (root.join(r"apps\night-ink"), root.join(r"persist\night-ink"), d.0.join("Night Ink"));
    for p in [apps.join(r"current\night-ink.exe"), persist.join("settings.json"), home.join("night-ink.ini")] { put(&p); }
    crate::packages::TEST_ROOTS.with(|t| *t.borrow_mut() = Some(vec![(format!("{}\\", root.to_string_lossy().to_lowercase()), crate::packages::Manager::Scoop)]));
    let p = program("Night Ink", "N", Some(&home));
    let r = noted("N", &[&home, &home.join("night-ink.ini"), &apps, &persist]);
    assert!(ticked(&p, Some(&r), &apps).is_none(), "Scoop's own folder");
    let s = ticked(&p, Some(&r), &persist).expect("its data is shown");
    assert!(!s.0, "{}", s.1);
    assert!(ticked(&p, Some(&r), &home).is_some_and(|s| s.0));
    crate::packages::TEST_ROOTS.with(|t| *t.borrow_mut() = None);
}
