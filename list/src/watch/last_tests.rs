// SPDX-License-Identifier: GPL-3.0-only
//! Where the last round's fixes meet: a setup that stays open and what is looked at again, and a package in its setup.
use super::*;

/// Windows' list says that this entry was written then. Everything else stays as it is on this PC.
struct Written;
impl Drop for Written { fn drop(&mut self) { super::super::super::stage::set(None); } }
fn written(k: &str, when: u64) -> Written {
    super::super::super::stage::set(Some(super::super::super::stage::Stage { room: r"Z:\nowhere".into(), now: windows_now() / SECOND - 11_644_473_600, entries: [(key(k).to_lowercase(), when)].into(), ..Default::default() }));
    Written
}

/// First look while the last page is open. Then the person works with the program, which changes a file that came with
/// the setup without making it anew. The second look must not say that it looked like that from the start.
#[test]
fn what_changed_between_two_looks_stays_changed() {
    let d = room("twice");
    let (t, mut log) = start();
    let home = d.0.join("Lantern");
    put(&home.join("lantern.exe")); put(&home.join("shapes.dat"));
    log.read(windows_now());
    let p = program("Lantern", "L", Some(&home));
    let s = vec![setup(r"C:\x\lantern-setup.exe", t)];
    let mut first = records(&books(t, vec![]), &[entry("L", windows_now())], &log, &[p.clone()], &told(s.clone()), &[]).0;
    first[0].file = "1-0.txt".into();
    std::fs::write(home.join("shapes.dat"), "what the person drew").unwrap();
    put(&home.join("late.dll"));
    log.read(windows_now());
    let again = Told { setups: s, again: vec![key("L")], awake: 0 };
    let r = records(&books(windows_now(), vec![(key("L"), "2".into())]), &[], &log, &[p], &again, &first).0;
    assert_eq!(sure(&r, &home.join("late.dll")), Some(Sure::Certain), "what it still brought is noted");
    assert_eq!(sure(&r, &home.join("shapes.dat")), None, "the person's change counts as how it came");
}
/// The person's "Tools" from two hours ago. A tool from Downloads runs all day, or another setup was left open since this
/// morning. The small setup itself was gone before anybody saw it.
#[test]
fn one_thing_running_is_not_always_its_setup() {
    for (file, again) in [(r"C:\Users\Mika\Downloads\viewer.exe", vec![]), (r"C:\x\kite-setup.exe", vec![key("K")])] {
        let d = room("one");
        let home = d.0.join("Tools");
        put(&home.join("my-list.dat")); put(&home.join("lantern.exe"));
        aged(&home.join("my-list.dat"), 2 * HOUR); aged(&home, 2 * HOUR);
        let now = windows_now();
        let _w = written("L", now);
        let mut before = books(now - 24 * HOUR * SECOND, vec![(key("K"), "2".into())]);
        if again.is_empty() { before = books(now - 24 * HOUR * SECOND, vec![]); }
        let list = if again.is_empty() { vec![program("Lantern", "L", Some(&home))] } else { vec![program("Kite", "K", None), program("Lantern", "L", Some(&home))] };
        let r = records(&before, &[entry("L", now)], &Log::default(), &list, &Told { setups: vec![setup(file, now - 5 * HOUR * SECOND)], again, awake: 0 }, &[]).0;
        assert_ne!(sure(&r, &home.join("my-list.dat")), Some(Sure::Certain), "{file}");
    }
}
/// Another setup is open since this morning. Meanwhile the person's library came into an older program's folder, and now
/// that one is updated by its own setup, which was seen.
#[test]
fn an_update_while_another_setup_is_open_since_this_morning() {
    let d = room("morning");
    let home = d.0.join("Lantern");
    put(&home.join("lantern.exe"));
    let base = noted("L", &[&home, &home.join("lantern.exe")]);
    let (t, mut log) = start();
    put(&home.join("library.dat")); aged(&home.join("library.dat"), 2 * HOUR);
    put(&home.join("new.dll"));
    log.read(windows_now());
    let _w = written("L", windows_now());
    let s = vec![setup(r"C:\x\kite-setup.exe", t - 5 * HOUR * SECOND), setup(r"C:\x\lantern-setup.exe", t)];
    let r = records(&books(t, vec![(key("L"), "1".into())]), &[], &log, &[program("Lantern", "L", Some(&home))], &told(s), &[base]).0;
    assert_eq!(sure(&r, &home.join("new.dll")), Some(Sure::Certain));
    assert_ne!(sure(&r, &home.join("library.dat")), Some(Sure::Certain));
}
fn bundle(home: Option<&Path>, inner_home: &Path, told: bool) -> [Program; 2] {
    const CODE: &str = "{00112233-4455-6677-8899-AABBCCDDEEFF}";
    let mut inner = program("Lantern", CODE, Some(inner_home));
    (inner.from, inner.hidden, inner.told) = (crate::From::Msi(CODE.into()), Some(crate::Hidden::Asked), told);
    // As WiX does it: the setup's own entry has a number for its name, too.
    [program("Lantern", "{99999999-4455-6677-8899-AABBCCDDEEFF}", home), inner]
}
fn part_note(n: u32, text: &str) -> New {
    let code = rules::packed("{00112233-4455-6677-8899-aabbccddeeff}").to_uppercase();
    New { what: What::Value, path: format!(r"\REGISTRY\MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-18\Components\{n:032}|{code}"), when: windows_now(), mark: 0, text: text.into() }
}
/// What Windows' installer says about the package inside counts for the program that is shown.
#[test]
fn the_parts_of_a_package_in_a_setup_with_a_number() {
    let d = room("parts");
    let (home, part) = (d.0.join("Lantern"), d.0.join(r"Shared\lantern-shell.dll"));
    put(&d.0.join(r"Shared\old.dll"));
    let (t, mut log) = start();
    put(&home.join("lantern.exe")); put(&part);
    log.read(windows_now());
    let now = windows_now();
    let list = bundle(Some(&home), &home, true);
    let new = [entry("{99999999-4455-6677-8899-AABBCCDDEEFF}", now), entry("{00112233-4455-6677-8899-AABBCCDDEEFF}", now), part_note(1, &home.join("lantern.exe").to_string_lossy()), part_note(2, &part.to_string_lossy())];
    let r = records(&books(t, vec![]), &new, &log, &list, &told(vec![setup(r"C:\x\setup.exe", t)]), &[]).0;
    assert_eq!((r.len(), sure(&r, &home.join("lantern.exe"))), (1, Some(Sure::Certain)));
    assert_eq!(sure(&r, &part), Some(Sure::Certain));
}
/// The package's own folder was only worked out from its picture, deeper inside: it's no other program.
#[test]
fn a_package_is_no_other_program_in_its_setups_folder() {
    let d = room("deeper");
    let (t, mut log) = start();
    let home = d.0.join("Lantern");
    put(&home.join("base.dll")); put(&home.join(r"bin\lantern.exe"));
    log.read(windows_now());
    let now = windows_now();
    let list = bundle(None, &home.join("bin"), false);
    let new = [entry("{99999999-4455-6677-8899-AABBCCDDEEFF}", now), entry("{00112233-4455-6677-8899-AABBCCDDEEFF}", now), part_note(1, &home.join("base.dll").to_string_lossy()), part_note(2, &home.join(r"bin\lantern.exe").to_string_lossy())];
    let r = records(&books(t, vec![]), &new, &log, &list, &told(vec![setup(r"C:\x\setup.exe", t)]), &[]).0;
    assert_eq!((sure(&r, &home.join("base.dll")), sure(&r, &home.join(r"bin\lantern.exe"))), (Some(Sure::Certain), Some(Sure::Certain)));
}
/// "Lantern 2" came by "Install with Shimatsu" while the setup of "Lantern" was open: it has its list and isn't looked at
/// again. The second look at "Lantern" goes back to before that.
#[test]
fn a_program_that_came_between_two_looks() {
    let d = room("between");
    let pf = d.0.join("Program Files");
    let stage = super::super::super::stage::Stage { room: d.0.to_string_lossy().into_owned(), now: windows_now() / SECOND - 11_644_473_600, ..Default::default() };
    let (t, mut log) = start();
    let (one, two) = (pf.join("Lantern"), pf.join("Lantern 2"));
    put(&one.join("lantern.exe")); put(&two.join("lantern2.exe")); put(&one.join("late.dll"));
    log.read(windows_now());
    let base = noted("L", &[&one, &one.join("lantern.exe")]);
    let list = [program("Lantern", "L", Some(&one)), program("Lantern 2", "L2", Some(&two))];
    let told = Told { setups: vec![setup(r"C:\x\lantern-setup.exe", t)], again: vec![key("L")], awake: 0 };
    super::super::super::stage::set(Some(stage));
    let r = records(&books(windows_now(), vec![(key("L"), "2".into()), (key("L2"), "2".into())]), &[], &log, &list, &told, &[base]).0;
    super::super::super::stage::set(None);
    assert_eq!(sure(&r, &one.join("late.dll")), Some(Sure::Certain));
    assert_eq!(sure(&r, &two.join("lantern2.exe")), None, "another installed program's file");
}
/// Installed, removed and installed again beside a setup that is open since this morning: both lists begin this morning, or
/// the second even earlier. The newer one counts.
#[test]
fn the_list_written_last_is_the_newest() {
    let l = |file: &str, start, end| Record { start, end, auto: Auto::Seen, keys: vec![key("L")], file: file.into(), ..Record::default() };
    for starts in [(10, 10), (20, 10)] {
        let v = super::super::super::together(vec![l("a-0.txt", starts.0, 30), l("b-0.txt", starts.1, 50)]);
        assert_eq!(v[0].file, PathBuf::from("b-0.txt"), "{starts:?}");
    }
}
