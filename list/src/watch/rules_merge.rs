//! Ordinary kinds of setups, after the fixes were put together: whole lists, nothing lost and nothing wrong.
use super::*;
use What::*;

const ML: &str = r"\REGISTRY\MACHINE\SOFTWARE";
const ME: &str = r"\REGISTRY\USER\S-1-5-21-1-2-3-1001\Software";
const CL: &str = r"\REGISTRY\USER\S-1-5-21-1-2-3-1001_Classes";
const SV: &str = r"\REGISTRY\MACHINE\SYSTEM\ControlSet001\Services";
const LOCAL: &str = r"C:\Users\Mika\AppData\Local";
const ROAM: &str = r"C:\Users\Mika\AppData\Roaming";
const MENU: &str = r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs";
const A: &str = "{00112233-4455-6677-8899-AABBCCDDEEFF}";
const B: &str = "{10112233-4455-6677-8899-AABBCCDDEEFF}";

/// As `always::places` gives them.
fn places() -> Vec<String> { [r"c:\program files", r"c:\program files (x86)", r"c:\program files\common files", r"c:\programdata", r"c:\users\mika\appdata\roaming", r"c:\users\mika\appdata\local", r"c:\users\mika\appdata\local\programs", r"c:\users\mika\appdata\locallow", r"c:\users\mika", r"c:\users\mika\documents", r"c:\users\mika\desktop", r"c:\users\mika\saved games", r"c:\users\public", "c:", "d:"].map(String::from).into() }
/// As `Who::light` makes it from a real entry.
fn came(name: &str, maker: &str, root: &str, key: &str, home: &str) -> Came {
    let entry = format!(r"{root}\Microsoft\Windows\CurrentVersion\Uninstall\{key}");
    let p = crate::Program { from: crate::From::Setup, keys: vec![shimatsu_core::names::w(&entry)], name: name.into(), maker: maker.into(), version: "1".into(), day: None, about: false, used: None, home: (!home.is_empty()).then(|| shimatsu_core::names::w(home)), told: true, outside: None, unplugged: false, claims: None, icon: String::new(), only_me: false, remove: String::new(), quiet: String::new(), broken: crate::Broken::None, hidden: None, role: crate::Role::Own, guarded: false };
    Came::new(Who::light(&p), vec![entry.to_lowercase()], if home.is_empty() { vec![] } else { vec![home.to_lowercase()] })
}
type Case = (What, String, String, char);
/// '0' or '1' certain for that one, '?' not sure or left out. In both orders: the registry is read by several hands.
fn check(programs: &[Came], cases: &[Case]) {
    for turned in [false, true] {
        let mut cases: Vec<&Case> = cases.iter().collect();
        if turned { cases.reverse(); }
        let things: Vec<Thing> = cases.iter().map(|c| Thing::new(c.0, &c.1, &c.2)).collect();
        let says = share(&things, programs, &places());
        let wrong: Vec<String> = cases.iter().zip(&says).filter(|(c, s)| c.3 != match s { Says::Certain(n, _) => (b'0' + *n as u8) as char, _ => '?' }).map(|(c, s)| format!("{:?} {} = {} wanted {}, got {s:?}", c.0, c.1, c.2, c.3)).collect();
        assert!(wrong.is_empty(), "turned: {turned}\n{}", wrong.join("\n"));
    }
}
fn c(what: What, path: impl Into<String>, text: impl Into<String>, want: char) -> Case { (what, path.into(), text.into(), want) }
fn note(n: u32, code: &str) -> String { format!(r"{ML}\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-18\Components\{n:032}|{}", packed(code)) }

#[test]
fn inno_setup() {
    let h = r"C:\Program Files\Lantern";
    check(&[came("Lantern version 2.1", "Akari Ltd.", ML, "{1B0F0B5E-0A5E-4F64-9E4A-6E5A1E0C0B11}_is1", h)], &[
        c(Dir, h, "", '0'), c(File, format!(r"{h}\unins000.exe"), "", '0'), c(File, format!(r"{h}\unins000.dat"), "", '0'), c(File, format!(r"{h}\lantern.exe"), "", '0'),
        c(Key, format!(r"{ML}\Microsoft\Windows\CurrentVersion\Uninstall\{{1B0F0B5E-0A5E-4F64-9E4A-6E5A1E0C0B11}}_is1"), "", '0'),
        c(Dir, format!(r"{MENU}\Lantern"), "", '0'), c(File, format!(r"{MENU}\Lantern\Lantern.lnk"), format!(r"{h}\lantern.exe"), '0'), c(File, format!(r"{MENU}\Lantern\Lantern on the Web.url"), "", '0'), c(File, format!(r"{MENU}\Lantern\Uninstall Lantern.lnk"), format!(r"{h}\unins000.exe"), '0'),
        c(File, r"C:\Users\Public\Desktop\Lantern.lnk", format!(r"{h}\lantern.exe"), '0'),
        c(Key, format!(r"{ML}\Classes\LanternFile.lan"), "", '0'), c(Key, format!(r"{ML}\Classes\LanternFile.lan\shell\open\command"), "", '0'), c(Value, format!(r"{ML}\Classes\LanternFile.lan\shell\open\command|"), format!(r#""{h}\lantern.exe" "%1""#), '0'),
        c(Value, format!(r"{ML}\Classes\.lan\OpenWithProgids|LanternFile.lan"), "", '0'),
        c(Key, format!(r"{ML}\Classes\Applications\lantern.exe\SupportedTypes"), "", '0'), c(Key, format!(r"{ML}\Classes\Applications\lantern.exe"), "", '0'), c(Value, format!(r"{ML}\Classes\Applications\lantern.exe\shell\open\command|"), format!(r#""{h}\lantern.exe" "%1""#), '0'),
        c(Dir, r"C:\Users\Mika\AppData\Local\Temp\is-AB12.tmp", "", '?'),
    ]);
}
#[test]
fn nsis_with_a_service_and_a_task() {
    let h = r"C:\Program Files (x86)\Akari\Lantern";
    let wow = format!(r"{ML}\WOW6432Node");
    check(&[came("Lantern", "Akari Ltd.", &wow, "Lantern", h)], &[
        c(Dir, r"C:\Program Files (x86)\Akari", "", '0'), c(Dir, h, "", '0'), c(File, format!(r"{h}\lantern.exe"), "", '0'),
        c(Key, format!(r"{wow}\Akari"), "", '0'), c(Key, format!(r"{wow}\Akari\Lantern"), "", '0'), c(Value, format!(r"{wow}\Akari\Lantern|InstallDir"), h, '0'),
        c(Key, format!(r"{SV}\LanternUpdater"), "", '0'), c(Value, format!(r"{SV}\LanternUpdater|ImagePath"), format!(r#""{h}\updater.exe" --service"#), '0'), c(Value, format!(r"{SV}\LanternUpdater|ObjectName"), "LocalSystem", '0'), c(Value, format!(r"{SV}\LanternUpdater|Start"), "", '0'),
        // Without quotes, and with a path in small letters.
        c(Key, format!(r"{SV}\LanternHelper"), "", '0'), c(Value, format!(r"{SV}\LanternHelper|ImagePath"), format!(r"{h}\helper.exe -k run"), '0'),
        c(Task, r"\Lantern\Update", format!(r#"{h}\UPDATER.EXE /SILENT"#).to_uppercase(), '0'),
        c(Task, r"\Lantern\Two", format!(r#""{h}\UPDATER.EXE" /A|"{h}\UPDATER.EXE" /B"#).to_uppercase(), '0'),
        c(Task, r"\Lantern\Clean", format!(r#"C:\WINDOWS\SYSTEM32\CMD.EXE /C DEL "{h}\OLD""#).to_uppercase(), '0'),
        // The driver lies in Windows' folder and names nobody.
        c(Key, format!(r"{SV}\lndrv"), "", '?'), c(Value, format!(r"{SV}\lndrv|ImagePath"), r"\SystemRoot\System32\drivers\lndrv.sys", '?'),
        c(Value, format!(r"{SV}\EventLog\Application\Lantern|EventMessageFile"), format!(r"{h}\updater.exe"), '?'),
    ]);
}
#[test]
fn a_package_whose_part_another_installed_before() {
    // Paint came last year and has the part as well. Lantern brings a newer one in its place, so the file is new.
    let core = r"C:\Program Files\Common Files\Akari\core.dll";
    check(&[came("Lantern", "Akari", ML, A, r"C:\Program Files\Lantern")], &[
        c(File, r"C:\Program Files\Lantern\lantern.exe", "", '0'),
        c(Value, note(1, A), r"C:\Program Files\Lantern\lantern.exe", '?'),
        c(Value, note(2, A), r"C:\ProgramData\Lantern Data\a.ini", '?'), c(File, r"C:\ProgramData\Lantern Data\a.ini", "", '0'),
        c(Value, note(7, A), core.replacen(':', "?", 1), '?'),
        // What `others_parts` adds: there before, under the other's number.
        c(Value, note(7, B), core.replacen(':', "?", 1), '?'),
        c(File, core, "", '?'),
    ]);
}
#[test]
fn a_per_user_app_with_an_updater() {
    let h = format!(r"{LOCAL}\Lantern");
    check(&[came("Lantern", "Akari Inc.", ME, "Lantern", &h)], &[
        c(Dir, &h[..], "", '0'), c(File, format!(r"{h}\Update.exe"), "", '0'), c(File, format!(r"{h}\app-1.0.1\Lantern.exe"), "", '0'), c(File, format!(r"{h}\packages\RELEASES"), "", '0'),
        c(Key, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Uninstall\Lantern"), "", '0'),
        c(Dir, format!(r"{ROAM}\Lantern"), "", '0'), c(File, format!(r"{ROAM}\Lantern\Preferences"), "", '0'),
        c(Dir, format!(r"{ROAM}\Microsoft\Windows\Start Menu\Programs\Akari Inc"), "", '0'), c(File, format!(r"{ROAM}\Microsoft\Windows\Start Menu\Programs\Akari Inc\Lantern.lnk"), format!(r"{h}\Update.exe"), '0'),
        c(Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run|com.squirrel.Lantern.Lantern"), format!(r#""{h}\Update.exe" --processStart "Lantern.exe" --process-start-args "--startup""#), '0'),
        c(Key, format!(r"{CL}\lantern"), "", '0'), c(Value, format!(r"{CL}\lantern|URL Protocol"), "", '0'), c(Value, format!(r"{CL}\lantern\shell\open\command|"), format!(r#""{h}\app-1.0.1\Lantern.exe" --url -- "%1""#), '0'),
        c(Value, r"\REGISTRY\MACHINE\SYSTEM\ControlSet001\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules|{x}", format!(r"v2.31|Action=Allow|App={h}\app-1.0.1\lantern.exe|Name=Lantern|"), '0'),
        // A note by Windows about it, and another account's.
        c(Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Explorer\Something|{h}\Update.exe"), "", '?'),
        c(Dir, r"C:\Users\Anna\AppData\Local\Lantern", "", '?'),
    ]);
}
#[test]
fn a_launcher_puts_a_game_on_another_drive() {
    check(&[came("Chess Deluxe", "Mino Games", ML, "Harbor App 77", r"D:\Games\Chess")], &[
        c(Dir, r"D:\Games\Chess", "", '0'), c(File, r"D:\Games\Chess\chess.exe", "", '0'), c(File, r"D:\Games\Chess\data\level1.bin", "", '0'),
        c(File, r"C:\Users\Mika\Desktop\Chess Deluxe.lnk", r"D:\Games\Chess\chess.exe", '0'),
        c(Key, format!(r"{ML}\Mino Games\Chess Deluxe"), "", '0'),
        // Saves and the launcher's own things.
        c(Dir, r"C:\Users\Mika\Saved Games\Chess Deluxe", "", '?'), c(Dir, r"C:\Users\Mika\Documents\My Games\Chess Deluxe", "", '?'),
        c(Key, format!(r"{ML}\Harbor\Games\77"), "", '?'), c(Value, format!(r"{ML}\Harbor\Games\77|Path"), r"D:\Games\Chess", '?'),
        c(File, r"D:\Games\other.txt", "", '?'), c(Dir, r"D:\Games\Draughts", "", '?'),
    ]);
}
#[test]
fn a_small_tool_in_a_folder_for_tools() {
    // Into "D:\Tools\Lantern", and once into "D:\Tools" itself, which was there before.
    check(&[came("Lantern Portable", "Akari", ME, "LanternPortable", r"D:\Tools\Lantern")], &[
        c(Dir, r"D:\Tools\Lantern", "", '0'), c(File, r"D:\Tools\Lantern\App\lantern.exe", "", '0'), c(File, r"D:\Tools\other.exe", "", '?'), c(Dir, r"D:\Lantern", "", '?'),
        c(File, r"C:\Users\Mika\Desktop\Lantern.lnk", r"D:\Tools\Lantern\LanternPortable.exe", '0'),
    ]);
    let mut p = came("Lantern Portable", "Akari", ME, "LanternPortable", r"D:\Tools");
    p.homes.clear();
    check(&[p], &[c(File, r"D:\Tools\lantern.exe", "", '?'), c(Dir, r"D:\Tools\mine", "", '?'), c(Key, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Uninstall\LanternPortable"), "", '0')]);
}
#[test]
fn two_at_once_where_one_keeps_a_section_about_the_other() {
    let two = [came("Finder", "Suzu", ML, "Finder", r"C:\Program Files\Finder"), came("Lantern", "Akari", ML, "Lantern", r"C:\Program Files\Lantern")];
    check(&two, &[
        c(Key, format!(r"{ME}\Finder"), "", '0'), c(Value, format!(r"{ME}\Finder|Language"), "en", '0'),
        c(Key, format!(r"{ME}\Finder\Lantern"), "", '0'), c(Value, format!(r"{ME}\Finder\Lantern|Plugin"), "1", '0'),
        c(Key, format!(r"{ME}\AkariSoft"), "", '1'), c(Key, format!(r"{ME}\AkariSoft\Lantern"), "", '1'), c(Value, format!(r"{ME}\AkariSoft\Lantern|Colour"), "red", '1'),
    ]);
}
