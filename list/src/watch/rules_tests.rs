//! Made-up programs, with others busy at the same time.
use super::*;
use What::*;

const ML: &str = r"\REGISTRY\MACHINE\SOFTWARE";
const ME: &str = r"\REGISTRY\USER\S-1-5-21-1-2-3-1001\Software";
const CL: &str = r"\REGISTRY\USER\S-1-5-21-1-2-3-1001_Classes";
const GUID: &str = "{11111111-2222-3333-4444-555555555555}";
const LIB: &str = "{AAAAAAAA-2222-3333-4444-555555555555}";

fn places() -> Vec<String> { [r"c:\program files", r"c:\program files (x86)", r"c:\programdata", r"c:\users\mika\appdata\roaming", r"c:\users\mika\appdata\local", r"c:\users\mika\appdata\local\programs", r"c:\users\mika\documents", r"c:\users\mika\desktop", r"d:"].map(String::from).into() }
fn came(name: &str, maker: &str, key: &str, home: &str) -> Came {
    let who = Who { names: vec![who::product(name)], makers: vec![who::maker(maker)], ..Who::default() };
    Came::new(who, vec![format!(r"{ML}\Microsoft\Windows\CurrentVersion\Uninstall\{key}").to_lowercase()], if home.is_empty() { vec![] } else { vec![home.to_lowercase()] })
}
fn lantern() -> Came { came("Lantern 2.1", "Akari Ltd.", "Lantern", r"C:\Program Files\Lantern") }

#[test]
fn a_shared_folder_stays_shared_even_when_its_name_matches() {
    let other = came("Maple", "Paper", "Maple", r"C:\Program Files\Lantern");
    let cases = [
        c(Dir, r"C:\Program Files\Lantern", "", '?'),
        c(File, r"C:\Program Files\Lantern\maple.ini", "", '?'),
        c(Dir, r"C:\Program Files\Lantern\Maple", "", '?'),
        c(File, r"C:\Program Files\Lantern\Maple\index.db", "", '?'),
    ];
    for pair in [[lantern(), other.clone()], [other, lantern()]] { try_it(&pair, &cases); }
    try_it(&[lantern()], &[c(File, r"C:\Program Files\Lantern\lantern.ini", "", '0')]);
}
#[test]
fn two_tools_share_a_folder_inside_the_suite() {
    let dir = r"C:\Program Files\Lantern\Tools";
    let maple = came("Maple", "Paper", "Maple", dir);
    let birch = came("Birch", "Paper", "Birch", dir);
    let things = [
        Thing::new(Dir, r"C:\Program Files\Lantern", ""),
        Thing::new(Dir, dir, ""),
        Thing::new(File, &format!(r"{dir}\maple.ini"), ""),
        Thing::new(File, r"C:\Program Files\Lantern\lantern.ini", ""),
    ];
    let says = share(&things, &[lantern(), maple, birch], &places());
    assert!(says[..3].iter().all(|s| !matches!(s, Says::Certain(..))), "{says:?}");
    assert!(matches!(says[3], Says::Certain(0, _)));
}
/// A shared folder inside another program's: what points into it is nobody's, the outer program keeps its own file.
#[test]
fn what_points_into_a_shared_folder_is_nobodys() {
    let dir = r"C:\Program Files\Lantern\Tools";
    let three = [lantern(), came("Maple", "Paper", "Maple", dir), came("Birch", "Paper", "Birch", dir)];
    try_it(&three, &[
        c(File, r"C:\Users\Mika\Desktop\Maple.lnk", r"C:\Program Files\Lantern\Tools\maple.exe", '?'),
        c(Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run|Maple"), r#""C:\Program Files\Lantern\Tools\maple.exe" /tray"#, '?'),
        c(File, r"C:\Program Files\Lantern\lantern.exe", "", '0'),
    ]);
}
/// A third program's own folder inside a shared one stays its own; the shared folder around it is nobody's.
#[test]
fn a_program_inside_a_shared_folder_keeps_its_own() {
    let three = [came("Akari Core", "Akari", "Core", r"C:\Program Files\Akari"), came("Akari Help", "Akari", "Help", r"C:\Program Files\Akari"), came("Lamp", "Akari", "Lamp", r"C:\Program Files\Akari\Lamp")];
    let lamp = [
        c(Dir, r"C:\Program Files\Akari\Lamp", "", '2'),
        c(File, r"C:\Program Files\Akari\Lamp\lamp.exe", "", '2'),
        c(File, r"C:\Users\Mika\Desktop\Lamp.lnk", r"C:\Program Files\Akari\Lamp\lamp.exe", '2'),
    ];
    try_it(&three, &lamp);
    let mut more = vec![c(Dir, r"C:\Program Files\Akari", "", '?')];
    more.extend(lamp);
    try_it(&three, &more);
}

/// (kind, path, text, the number of the program it's certain for, or '?' not sure, '-' left out)
type Case<'a> = (What, String, String, char);
fn try_it(programs: &[Came], cases: &[Case]) {
    let things: Vec<Thing> = cases.iter().map(|c| Thing::new(c.0, &c.1, &c.2)).collect();
    let says = share(&things, programs, &places());
    let wrong: Vec<String> = cases.iter().zip(&says).filter(|(c, s)| c.3 != match s { Says::Certain(n, _) => (b'0' + *n as u8) as char, Says::Unsure(_) => '?', Says::Out => '-' }).map(|(c, s)| format!("{:?} {} = {} wanted {}, got {s:?}", c.0, c.1, c.2, c.3)).collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
fn c<'a>(what: What, path: impl Into<String>, text: &str, want: char) -> Case<'a> { (what, path.into(), text.into(), want) }

#[test]
fn an_ordinary_setup() {
    try_it(&[lantern()], &[
        c(Dir, r"C:\Program Files\Lantern", "", '0'),
        c(File, r"C:\Program Files\Lantern\lantern.exe", "", '0'),
        c(File, r"C:\Program Files\Lantern\lib\a.dll", "", '0'),
        c(Key, format!(r"{ML}\Microsoft\Windows\CurrentVersion\Uninstall\Lantern"), "", '0'),
        c(Value, format!(r"{ML}\Microsoft\Windows\CurrentVersion\Uninstall\Lantern|DisplayName"), "Lantern 2.1", '0'),
        c(Key, format!(r"{ML}\Microsoft\Windows\CurrentVersion\App Paths\lantern.exe"), "", '0'),
        c(Value, format!(r"{ML}\Microsoft\Windows\CurrentVersion\App Paths\lantern.exe|"), r"C:\Program Files\Lantern\lantern.exe", '0'),
        c(File, r"C:\Users\Mika\Desktop\Lantern.lnk", r"C:\Program Files\Lantern\lantern.exe", '0'),
        c(Dir, r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Akari", "", '0'),
        c(File, r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Akari\Lantern.lnk", r"C:\Program Files\Lantern\lantern.exe", '0'),
        c(File, r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Akari\Uninstall.lnk", r"C:\Windows\System32\msiexec.exe", '0'),
        c(File, r"C:\Users\Mika\AppData\Roaming\Microsoft\Windows\SendTo\Lantern.lnk", r"C:\Program Files\Lantern\lantern.exe", '0'),
        c(File, r"C:\Users\Mika\AppData\Roaming\Microsoft\Windows\SendTo\Finder.lnk", r"C:\Program Files\Finder\finder.exe", '-'),
        c(Dir, r"C:\Users\Mika\AppData\Roaming\Lantern", "", '0'),
        c(File, r"C:\Users\Mika\AppData\Roaming\Lantern\settings.ini", "", '0'),
        c(Dir, r"C:\Users\Mika\AppData\Roaming\Akari", "", '0'),
        c(Dir, r"C:\Users\Mika\AppData\Roaming\Akari\Lantern", "", '0'),
        c(Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run|Lantern"), r#""C:\Program Files\Lantern\lantern.exe" /tray"#, '0'),
        c(Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run|Lantern"), "", '0'),
        c(Task, r"\Lantern Update", r"C:\Program Files\Lantern\update.exe", '0'),
        c(Key, r"\REGISTRY\MACHINE\SYSTEM\ControlSet001\Services\LanternSvc", "", '0'),
        c(Value, r"\REGISTRY\MACHINE\SYSTEM\ControlSet001\Services\LanternSvc|ImagePath", r#""C:\Program Files\Lantern\svc.exe""#, '0'),
        c(Key, r"\REGISTRY\MACHINE\SYSTEM\ControlSet001\Services\LanternSvc\Security", "", '0'),
        c(Value, r"\REGISTRY\MACHINE\SYSTEM\ControlSet001\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules|{x}", r"v2.31|Action=Allow|App=C:\Program Files\Lantern\lantern.exe|Name=Lantern|", '0'),
    ]);
}
#[test]
fn others_that_are_busy_meanwhile() {
    try_it(&[lantern()], &[
        c(Dir, r"C:\Program Files\Lantern", "", '0'),
        // Another program's list of what it saw names ours. That's not ours.
        c(Key, format!(r"{ME}\Finder\Recent"), "", '-'),
        c(Value, format!(r"{ME}\Finder\Recent|1"), r"C:\Program Files\Lantern\lantern.exe", '?'),
        c(Value, format!(r"{ME}\Finder|Last"), r"C:\Program Files\Lantern", '?'),
        c(Value, format!(r"{ME}\Finder|Colour"), "red", '-'),
        // A virus scanner's note, and one with both.
        c(Key, format!(r"{ML}\Guard\Seen\7"), "", '-'),
        c(Value, format!(r"{ML}\Guard\Seen\7|"), r"C:\Program Files\Lantern\lantern.exe", '?'),
        c(Value, format!(r"{ML}\Guard\Seen\7|when"), "noon", '-'),
        c(Dir, r"C:\Users\Mika\AppData\Roaming\Guard\new", "", '-'),
        c(Dir, r"C:\Users\Mika\AppData\Roaming\Akari\new", "", '?'),
        c(Dir, r"C:\Program Files\WindowsApps\Lantern_1", "", '-'),
        // Another program starts with Windows since then, and one that only opens our file.
        c(Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run|Finder"), r"C:\Program Files\Finder\finder.exe", '-'),
        c(Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run|Helper"), r#""C:\Tools\helper.exe" "C:\Program Files\Lantern\lantern.exe""#, '?'),
        c(Task, r"\Guard Scan", r#"C:\Guard\scan.exe "C:\Program Files\Lantern\lantern.exe""#, '-'),
        // A kind of file that another program opens, with our picture.
        c(Key, format!(r"{ML}\Classes\Finder.Lantern"), "", '?'),
        c(Value, format!(r"{ML}\Classes\Finder.Lantern\DefaultIcon|"), r"C:\Program Files\Lantern\lantern.exe,0", '?'),
        c(Key, format!(r"{ML}\Classes\Finder.Lantern\DefaultIcon"), "", '?'),
        c(Key, format!(r"{ML}\Classes\Finder.Lantern\shell"), "", '?'),
        c(Key, format!(r"{ML}\Classes\Finder.Lantern\shell\open"), "", '?'),
        c(Key, format!(r"{ML}\Classes\Finder.Lantern\shell\open\command"), "", '?'),
        c(Value, format!(r"{ML}\Classes\Finder.Lantern\shell\open\command|"), r#""C:\Program Files\Finder\finder.exe" "%1""#, '?'),
        // A shortcut to another, a saved page, the browser's files, something in Temp.
        c(File, r"C:\Users\Mika\Desktop\Finder.lnk", r"C:\Program Files\Finder\finder.exe", '?'),
        c(File, r"C:\Users\Mika\AppData\Local\Browser\Cache\f_01", "", '-'),
        c(Dir, r"C:\Users\Mika\AppData\Local\Browser\Cache\new", "", '-'),
        c(File, r"C:\Users\Mika\AppData\Local\Temp\lantern\x.tmp", "", '-'),
        c(Dir, r"C:\Users\Mika\AppData\Local\Temp\Lantern", "", '-'),
        c(Dir, r"C:\Users\Mika\AppData\Roaming\Finder", "", '?'),
        c(File, r"C:\Users\Mika\AppData\Roaming\Finder\a.txt", "", '?'),
        // Names that only begin alike.
        c(Dir, r"C:\Program Files\Lantern Pro", "", '?'),
        c(File, r"C:\Program Files\Lantern Pro\a.exe", "", '?'),
        c(Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run|Pro"), r"C:\Program Files\Lantern Pro\a.exe", '-'),
        c(Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run|Copy"), r"D:\Backup\C:\Program Files\Lanterns\a.exe", '-'),
        c(Key, format!(r"{ME}\LanternPro"), "", '?'),
    ]);
}
#[test]
fn a_persons_own_things_are_never_certain_by_name() {
    try_it(&[lantern()], &[
        c(Dir, r"C:\Users\Mika\Documents\Lantern", "", '?'),
        c(File, r"C:\Users\Mika\Documents\Lantern\picture.lan", "", '?'),
        c(Dir, r"C:\Users\Mika\Desktop\Lantern", "", '?'),
        c(File, r"C:\Users\Mika\Documents\letter.txt", "", '?'),
    ]);
}
#[test]
fn kinds_of_files_and_parts() {
    let g = GUID.to_lowercase();
    try_it(&[lantern()], &[
        c(Key, format!(r"{CL}\Lantern.Picture"), "", '0'),
        c(Value, format!(r"{CL}\Lantern.Picture|"), "Lantern picture", '0'),
        c(Key, format!(r"{CL}\Lantern.Picture\shell"), "", '0'),
        c(Key, format!(r"{CL}\Lantern.Picture\shell\open\command"), "", '0'),
        c(Value, format!(r"{CL}\Lantern.Picture\shell\open\command|"), r#""C:\Program Files\Lantern\lantern.exe" "%1""#, '0'),
        // New kinds of file: the key with nothing but ours in it, and one that was there.
        c(Key, format!(r"{CL}\.lan"), "", '0'),
        c(Value, format!(r"{CL}\.lan|"), "Lantern.Picture", '0'),
        c(Key, format!(r"{CL}\.lan\OpenWithProgids"), "", '0'),
        c(Value, format!(r"{CL}\.lan\OpenWithProgids|Lantern.Picture"), "", '0'),
        c(Value, format!(r"{CL}\.png\OpenWithProgids|Lantern.Picture"), "", '0'),
        c(Value, format!(r"{CL}\.png\OpenWithProgids|Finder.Picture"), "", '-'),
        c(Value, format!(r"{CL}\.lan|Content Type"), "image/lantern", '0'),
        c(Key, format!(r"{CL}\.txt2"), "", '?'),
        c(Value, format!(r"{CL}\.txt2|Content Type"), "text/plain", '?'),
        // One that another program also entered itself in.
        c(Value, format!(r"{CL}\.new|Content Type"), "image/new", '?'),
        c(Key, format!(r"{CL}\.new"), "", '?'),
        c(Key, format!(r"{CL}\.new\OpenWithProgids"), "", '?'),
        c(Value, format!(r"{CL}\.new\OpenWithProgids|Lantern.Picture"), "", '0'),
        c(Value, format!(r"{CL}\.new\OpenWithProgids|Finder.Picture"), "", '?'),
        // A part, its type library, an interface that names the library, a menu entry that names the part.
        c(Key, format!(r"{ML}\Classes\CLSID\{GUID}"), "", '0'),
        c(Key, format!(r"{ML}\Classes\CLSID\{GUID}\InprocServer32"), "", '0'),
        c(Value, format!(r"{ML}\Classes\CLSID\{GUID}\InprocServer32|"), r"C:\Program Files\Lantern\menu.dll", '0'),
        c(Key, format!(r"{ML}\Classes\TypeLib\{LIB}"), "", '0'),
        c(Value, format!(r"{ML}\Classes\TypeLib\{LIB}\1.0\0\win64|"), r"C:\Program Files\Lantern\menu.dll", '0'),
        c(Key, format!(r"{ML}\Classes\Interface\{{99999999-2222-3333-4444-555555555555}}"), "", '0'),
        c(Value, format!(r"{ML}\Classes\Interface\{{99999999-2222-3333-4444-555555555555}}\TypeLib|"), LIB, '0'),
        c(Value, format!(r"{ML}\Classes\Interface\{{99999999-2222-3333-4444-555555555555}}\ProxyStubClsid32|"), "{00020424-0000-0000-C000-000000000046}", '0'),
        c(Key, format!(r"{ML}\Classes\Interface\{{88888888-2222-3333-4444-555555555555}}"), "", '?'),
        c(Key, format!(r"{ML}\Classes\Interface\{{88888888-2222-3333-4444-555555555555}}\ProxyStubClsid32"), "", '?'),
        c(Value, format!(r"{ML}\Classes\Interface\{{88888888-2222-3333-4444-555555555555}}\ProxyStubClsid32|"), "{00020424-0000-0000-C000-000000000046}", '?'),
        c(Key, format!(r"{ML}\Classes\*\shellex\ContextMenuHandlers\LanternMenu"), "", '0'),
        c(Value, format!(r"{ML}\Classes\*\shellex\ContextMenuHandlers\LanternMenu|"), &g, '0'),
        c(Value, format!(r"{ML}\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved|{GUID}"), "Lantern menu", '0'),
        c(Key, format!(r"{CL}\Directory\shell\Open with Lantern"), "", '0'),
        c(Value, format!(r"{CL}\Directory\shell\Open with Lantern\command|"), r"C:\Program Files\Lantern\lantern.exe %1", '0'),
        // What it can do, told to Windows.
        c(Key, format!(r"{ML}\Akari"), "", '0'),
        c(Key, format!(r"{ML}\Akari\Lantern"), "", '0'),
        c(Key, format!(r"{ML}\Akari\Lantern\Capabilities"), "", '0'),
        c(Value, format!(r"{ML}\RegisteredApplications|Lantern"), r"Software\Akari\Lantern\Capabilities", '0'),
        c(Value, format!(r"{ML}\RegisteredApplications|Finder"), r"Software\Finder\Capabilities", '-'),
        c(Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\ApplicationAssociationToasts|Lantern.Picture_.png"), "", '0'),
        c(Value, format!(r"{ME}\Microsoft\Windows\CurrentVersion\ApplicationAssociationToasts|Finder.Picture_.png"), "", '-'),
    ]);
}
#[test]
fn two_at_once() {
    let two = [lantern(), came("Paint Box", "Akari Ltd.", "PaintBox", r"C:\Program Files\Akari\Paint Box")];
    try_it(&two, &[
        c(File, r"C:\Program Files\Lantern\a", "", '0'),
        c(File, r"C:\Program Files\Akari\Paint Box\a", "", '1'),
        c(Dir, r"C:\Program Files\Akari\Paint Box", "", '1'),
        c(Dir, r"C:\Program Files\Akari", "", '1'),
        c(Key, format!(r"{ML}\Microsoft\Windows\CurrentVersion\Uninstall\Lantern"), "", '0'),
        c(Key, format!(r"{ML}\Microsoft\Windows\CurrentVersion\Uninstall\PaintBox"), "", '1'),
        // The maker's key holds both: neither's. What each put in it is clear.
        c(Key, format!(r"{ML}\Akari"), "", '?'),
        c(Key, format!(r"{ML}\Akari\Lantern"), "", '0'),
        c(Value, format!(r"{ML}\Akari\Lantern|Folder"), r"C:\Program Files\Lantern\", '0'),
        c(Key, format!(r"{ML}\Akari\Paint Box"), "", '1'),
        c(Key, format!(r"{ML}\Akari\Shared"), "", '?'),
        // Speaks of both.
        c(Key, format!(r"{ML}\Classes\Akari.Any"), "", '?'),
        c(Value, format!(r"{ML}\Classes\Akari.Any\shell\a\command|"), r"C:\Program Files\Lantern\a.exe", '?'),
        c(Value, format!(r"{ML}\Classes\Akari.Any\shell\b\command|"), r"C:\Program Files\Akari\Paint Box\b.exe", '?'),
        c(Dir, r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Akari", "", '-'),
        c(File, r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Akari\Lantern.lnk", r"C:\Program Files\Lantern\lantern.exe", '0'),
        c(File, r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Akari\Paint Box.lnk", r"C:\Program Files\Akari\Paint Box\p.exe", '1'),
    ]);
}
#[test]
fn two_that_name_the_same_folder() {
    let two = [came("Lantern Core", "Akari", "Core", r"C:\Program Files\Akari Tools"), came("Lantern Help", "Akari", "Help", r"C:\Program Files\Akari Tools")];
    try_it(&two, &[
        c(Dir, r"C:\Program Files\Akari Tools", "", '?'),
        c(File, r"C:\Program Files\Akari Tools\a.exe", "", '?'),
        c(File, r"C:\Users\Mika\Desktop\Lantern.lnk", r"C:\Program Files\Akari Tools\a.exe", '?'),
        c(Key, format!(r"{ML}\Microsoft\Windows\CurrentVersion\Uninstall\Core"), "", '0'),
        c(Key, format!(r"{ML}\Microsoft\Windows\CurrentVersion\Uninstall\Help"), "", '1'),
    ]);
}
#[test]
fn one_program_inside_anothers_folder() {
    let two = [came("Suite", "Akari", "Suite", r"C:\Program Files\Suite"), came("Lamp", "Akari", "Lamp", r"C:\Program Files\Suite\Lamp")];
    try_it(&two, &[
        c(File, r"C:\Program Files\Suite\a", "", '0'),
        c(File, r"C:\Program Files\Suite\Lamp\a", "", '1'),
        c(File, r"C:\Users\Mika\Desktop\Lamp.lnk", r"C:\Program Files\Suite\Lamp\lamp.exe", '1'),
        c(File, r"C:\Users\Mika\Desktop\Suite.lnk", r"C:\Program Files\Suite\suite.exe", '0'),
    ]);
}
#[test]
fn windows_own_installer_says_what_belongs_to_a_package() {
    let code = "{00112233-4455-6677-8899-AABBCCDDEEFF}";
    assert_eq!(packed(code), "33221100554477668899aabbccddeeff");
    assert_eq!(packed("{12345678-ABCD-1234-ABCD-123456789ABC}"), "87654321dcba4321badc2143658709cb".replace("8709cb", "87a9cb"));
    let book = |n: u32| format!(r"{ML}\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-18\Components\{n:032}|{}", packed(code));
    let p = came("Lamp release 0.85 (64-bit)", "Akari", code, "");
    let t = |n, s: &str| Thing::new(Value, &book(n), s);
    assert_eq!(part_folders(&[t(1, r"C:\Program Files\Lamp\lamp.exe"), t(2, r"C:\Program Files\Lamp\doc\a.txt"), t(3, r"02:\SOFTWARE\Lamp\"), Thing::new(Value, &book(4).replace("33", "44"), r"C:\Other\x"), t(5, "C:\\Program Files\\Lamp\\"), t(6, r"C:\Program Files\loose.txt")], &packed(code), |d| d != r"c:\program files"), [r"c:\program files\lamp"]);
    let lamp = Came { homes: vec![r"c:\program files\lamp".into()], ..p.clone() };
    try_it(&[lamp], &[
        c(Value, book(1), r"C:\Program Files\Lamp\lamp.exe", '-'),
        c(Value, book(2), r"22:\SOFTWARE\Akari\Keys\", '-'),
        c(Value, book(3), r"22:\SYSTEM\CurrentControlSet\x", '-'),
        c(Value, book(4), r"C?\ProgramData\shared\lamp.ini", '-'),
        c(Value, book(5), r"22:\SOFTWARE\Finder\Plugins\Lamp", '-'),
        c(File, r"C:\Program Files\Lamp\readme.txt", "", '0'),
        c(File, r"C:\ProgramData\shared\lamp.ini", "", '0'),
        c(Key, format!(r"{ML}\Akari\Keys"), "", '0'),
        c(Value, format!(r"{ML}\Akari\Keys|a"), "x", '0'),
        c(Value, format!(r"{ML}\Finder\Plugins|Lamp"), "1", '0'),
        c(Value, format!(r"{ML}\Finder\Plugins|Other"), "1", '-'),
        // Windows' own books stay Windows', even with the package's number in them.
        c(Key, format!(r"{ML}\Classes\Installer\Products\{}", packed(code)), "", '-'),
    ]);
}
#[test]
fn an_older_folder_proves_nothing() {
    // Installed into a folder that was there: no home, so only Windows' list is certain.
    try_it(&[came("Lantern", "Akari", "Lantern", "")], &[
        c(File, r"C:\Tools\lantern.exe", "", '-'),
        c(Key, format!(r"{ML}\Microsoft\Windows\CurrentVersion\Uninstall\Lantern"), "", '0'),
        c(File, r"C:\Users\Mika\Desktop\Lantern.lnk", r"C:\Tools\lantern.exe", '?'),
        // Its key was left there by an earlier installation, and it writes into it again.
        c(Value, format!(r"{ML}\Lantern|Language"), "en", '0'),
        c(Value, format!(r"{ML}\Finder|Language"), "en", '-'),
        c(Value, format!(r"{ML}\Finder\Lantern|Plugin"), r"C:\Finder\x.dll", '-'),
    ]);
}
#[test]
fn strange_texts_do_no_harm() {
    let odd = ["", "\\", "|", "{", "{}}", ":\\", "a:\\", "é:\\x.exe", r"C:\Program Files\Lantern", "{11111111-2222-3333-4444-55555555555é", "02:", "22:\\", "c?\\", "ß:\\ä.dll"];
    let mut v = vec![];
    for a in odd { for b in odd { for w in [Dir, File, Key, Value, Task] { v.push(Thing::new(w, a, b)); v.push(Thing::new(w, &format!(r"{ML}\{a}|{b}"), a)); v.push(Thing::new(w, &format!(r"{CL}\{a}\{b}"), b)); } } }
    share(&v, &[lantern(), Came::default(), came("", "", "{00112233-4455-6677-8899-AABBCCDDEEFF}", "c:")], &places());
    part_folders(&v, "x", |_| true);
    for a in odd { part(a, ""); spot(a); }
}
