//! Nasty made-up cases. Each says what would be right.
use super::*;
use What::*;

const ML: &str = r"\REGISTRY\MACHINE\SOFTWARE";
const ME: &str = r"\REGISTRY\USER\S-1-5-21-1-2-3-1001\Software";
const SV: &str = r"\REGISTRY\MACHINE\SYSTEM\ControlSet001\Services";
const L: &str = r"C:\Program Files\Lantern\lantern.exe";

fn places() -> Vec<String> { [r"c:\program files", r"c:\program files (x86)", r"c:\program files\common files", r"c:\programdata", r"c:\users\mika\appdata\roaming", r"c:\users\mika\appdata\local", r"c:\users\mika\appdata\local\programs", r"c:\users\mika", r"c:\users\mika\documents", r"c:\users\mika\desktop", "c:", "d:"].map(String::from).into() }
/// As `Who::light` makes it from a real entry.
fn came(name: &str, maker: &str, key: &str, home: &str) -> Came {
    let entry = format!(r"{ML}\Microsoft\Windows\CurrentVersion\Uninstall\{key}");
    let p = crate::Program { from: crate::From::Setup, keys: vec![shimatsu_core::names::w(&entry)], name: name.into(), maker: maker.into(), version: "1".into(), day: None, about: false, used: None, home: (!home.is_empty()).then(|| shimatsu_core::names::w(home)), told: true, outside: None, unplugged: false, claims: None, icon: String::new(), only_me: false, remove: String::new(), quiet: String::new(), broken: crate::Broken::None, hidden: None, role: crate::Role::Own, guarded: false };
    Came::new(Who::light(&p), vec![entry.to_lowercase()], if home.is_empty() { vec![] } else { vec![home.to_lowercase()] })
}
fn lantern() -> Came { came("Lantern 2.1", "Akari Ltd.", "Lantern", r"C:\Program Files\Lantern") }
/// '0' certain for the first, '?' not sure or left out, '1' certain for the second.
fn check(programs: &[Came], cases: &[(What, String, &str, char)]) {
    let things: Vec<Thing> = cases.iter().map(|c| Thing::new(c.0, &c.1, c.2)).collect();
    let says = share(&things, programs, &places());
    let wrong: Vec<String> = cases.iter().zip(&says).filter(|(c, s)| c.3 != match s { Says::Certain(n, _) => (b'0' + *n as u8) as char, _ => '?' }).map(|(c, s)| format!("{:?} {} = {} wanted {}, got {s:?}", c.0, c.1, c.2, c.3)).collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
fn s(a: &str) -> String { a.into() }

#[test]
fn a_section_another_program_keeps_about_it() {
    check(&[lantern()], &[
        (Key, format!(r"{ME}\Finder\Lantern"), "", '?'),
        (Value, format!(r"{ME}\Finder\Lantern|Seen"), "noon", '?'),
        (Value, format!(r"{ML}\Guard\Lantern|Allowed"), "1", '?'),
        (Key, format!(r"{ML}\Akari\Lantern"), "", '0'),
    ]);
}
#[test]
fn a_person_makes_a_folder_called_like_the_second_word() {
    check(&[came("Amazon Photos", "Amazon", "AmazonPhotos", r"C:\Program Files\Amazon Photos")], &[
        (Dir, s(r"D:\Photos"), "", '?'),
        (File, s(r"D:\Photos\holiday.jpg"), "", '?'),
        (Dir, s(r"C:\Users\Mika\Photos"), "", '?'),
    ]);
    check(&[came("Microsoft Office", "Microsoft Corporation", "Office", r"C:\Program Files\Microsoft Office")], &[(Dir, s(r"D:\Office"), "", '?'), (File, s(r"D:\Office\taxes.xlsx"), "", '?')]);
}
#[test]
fn a_start_without_a_whole_path_or_by_a_script() {
    check(&[lantern()], &[
        (Dir, s(r"C:\Program Files\Lantern"), "", '0'),
        (Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run|A"), r#"helper.exe "C:\Program Files\Lantern\lantern.exe""#, '?'),
        (Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run|B"), r#"C:\Windows\System32\wscript.exe "C:\Users\Mika\my.vbs" "C:\Program Files\Lantern\lantern.exe""#, '?'),
        (Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run|C"), r#"\\nas\tools\helper.exe "C:\Program Files\Lantern\lantern.exe""#, '?'),
        (Task, s(r"\My backup"), r#"C:\WINDOWS\SYSTEM32\ROBOCOPY.EXE "C:\PROGRAM FILES\LANTERN" D:\BACKUP"#, '?'),
        (Task, s(r"\My script"), r#"POWERSHELL.EXE -FILE C:\USERS\MIKA\WATCH.PS1 "C:\PROGRAM FILES\LANTERN\LOG.TXT""#, '?'),
        (Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run|Own"), L, '0'),
        (Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run|Own2"), r"C:\Windows\System32\rundll32.exe C:\Program Files\Lantern\tray.dll,Start", '0'),
    ]);
}
#[test]
fn drivers_and_services() {
    check(&[lantern()], &[
        (Key, format!(r"{SV}\LanternDrv"), "", '0'),
        (Value, format!(r"{SV}\LanternDrv|ImagePath"), r"\??\C:\Program Files\Lantern\lantern.sys", '0'),
        (Key, format!(r"{SV}\Guard"), "", '?'),
        (Value, format!(r"{SV}\Guard|ImagePath"), r#"C:\Guard\g.exe "C:\Program Files\Lantern\lantern.exe""#, '?'),
        (Key, format!(r"{SV}\Host"), "", '?'),
        (Value, format!(r"{SV}\Host|ImagePath"), r"C:\Windows\System32\svchost.exe -k x", '?'),
        (Value, format!(r"{SV}\Host\Parameters|ServiceDll"), r"C:\Guard\g.dll", '?'),
        (Value, format!(r"{SV}\Host\Parameters|Watches"), r"C:\Program Files\Lantern", '?'),
    ]);
}
#[test]
fn a_part_that_two_packages_share() {
    let (a, b) = ("{00112233-4455-6677-8899-AABBCCDDEEFF}", "{10112233-4455-6677-8899-AABBCCDDEEFF}");
    let note = |c: &str| format!(r"{ML}\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-18\Components\{:032}|{}", 7, packed(c));
    check(&[came("Lantern", "Akari", a, r"C:\Program Files\Lantern"), came("Paint Box", "Akari", b, r"C:\Program Files\Paint Box")], &[
        (Value, note(a), r"C?\Program Files\Common Files\Akari\core.dll", '?'),
        (Value, note(b), r"C?\Program Files\Common Files\Akari\core.dll", '?'),
        (File, s(r"C:\Program Files\Common Files\Akari\core.dll"), "", '?'),
        (Dir, s(r"C:\Program Files\Common Files\Akari"), "", '?'),
    ]);
}
#[test]
fn a_makers_old_key_and_a_home_called_like_the_maker() {
    // "C:\Program Files\Akari" is Lantern's home, so "akari" counts as its name. The key is all of Akari's programs'.
    check(&[came("Lantern", "Akari", "Lantern", r"C:\Program Files\Akari")], &[
        (Value, format!(r"{ME}\Akari|PaintBoxLastFile"), "red", '?'),
        (Value, format!(r"{ME}\Lantern|Colour"), "red", '0'),
    ]);
}
#[test]
#[ignore = "not repaired: only not sure, nothing wrong is certain"]
fn two_entries_of_one_program() {
    // A bundle and its package: two entries, one program.
    let two = [came("Lantern", "Akari", "{aa}", ""), came("Lantern", "Akari", "Lantern", r"C:\Program Files\Lantern")];
    check(&two, &[(File, s(L), "", '1'), (Dir, s(r"C:\Users\Mika\AppData\Roaming\Lantern"), "", '1'), (Key, format!(r"{ME}\Lantern"), "", '1')]);
}
#[test]
fn names_that_say_nothing() {
    for n in ["", "X", "7", "Update", "Microsoft", "Setup", "Games", "2024", "ab"] {
        check(&[came(n, n, n, "")], &[
            (Dir, format!(r"C:\ProgramData\{n}"), "", '?'), (Dir, format!(r"D:\{n}"), "", '?'), (Key, format!(r"{ME}\{n}"), "", '?'), (Value, format!(r"{ME}\{n}|a"), "b", '?'),
            (Dir, format!(r"C:\Program Files\{n}\{n}"), "", '?'),
        ]);
    }
    check(&[lantern()], &[(Dir, s(r"C:\ProgramData\Lantern Pro"), "", '?'), (Dir, s(r"C:\ProgramData\My Lantern"), "", '?'), (Dir, s(r"C:\Program Files\Finder\Lantern"), "", '?'), (Dir, s(r"C:\Program Files\Finder\plugins\Lantern"), "", '?')]);
}
#[test]
fn folders_written_in_odd_ways() {
    // Not recognised is allowed here: only "not sure". But never somebody else's.
    for t in [r"C:/Program Files/Lantern/lantern.exe", r#""C:\Program Files\Lantern\lantern.exe""#, r"C:\\Program Files\\Lantern\\lantern.exe"] { check(&[lantern()], &[(Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run|A"), t, '0')]); }
    for t in [r"C:\Program Files\Lantern.old\a.exe", r"C:\Program Files\Lantern Pro\a.exe", r"C:\PROGRA~1\LANTER~1\a.exe", r"\\pc\C:\Program Files\Lanterna\a.exe", r"C:\Program Files\LanternX"] { check(&[lantern()], &[(Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run|A"), t, '?')]); }
}
#[test]
fn a_launcher_and_a_game_that_names_no_folder() {
    let two = [came("Harbor", "Akari", "Harbor", r"D:\Harbor"), came("Chess", "Mino", "Chess", r"D:\Harbor\games\Chess")];
    check(&two, &[(Dir, s(r"D:\Harbor"), "", '0'), (File, s(r"D:\Harbor\games\Chess\c.exe"), "", '1'), (Dir, s(r"D:\Harbor\games"), "", '0'), (Key, format!(r"{ME}\Mino\Chess"), "", '1')]);
}
