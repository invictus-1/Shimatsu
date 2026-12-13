//! The never-touch rules, asked about names only. Nothing is opened or changed here.
use shimatsu_core::{here::home_of, names::w, reg::native, rules::runs_windows, No, World};

const SID: &str = "S-1-5-21-1-2-3-1001";
fn pc() -> World {
    let mut t = World::usual("C:", "Mika", SID);
    t.installed = vec![(w("KITE"), w(r"C:\PROGRAM FILES\KITE")), (w("ODD"), w(r"C:\PROGRAM FILES")), (w("ODDER"), w("C:")), (w("LANTERN"), w(r"C:\PROGRAM FILES\MADO SOFT\LANTERN"))];
    t
}
fn file(p: &str) -> Result<(), No> { pc().path(&w(p), false, Some(&w("lantern")), false) }
fn hand(p: &str) -> Result<(), No> { pc().path(&w(p), true, Some(&w("lantern")), false) }
fn key(p: &str) -> Result<(), No> { pc().key(&native(p, SID).unwrap(), false, Some(&w("Lantern"))) }
fn value(p: &str) -> Result<(), No> { pc().key(&native(p, SID).unwrap(), true, Some(&w("Lantern"))) }

#[test] fn places_stay() {
    for p in ["C:", r"C:\", "D:", r"D:\", r"C:\Windows", r"c:\wINDOWS", r"C:\Windows\System32", r"C:\Windows\System32\drivers\x.sys", r"C:\Windows\Temp", r"C:\Windows\Installer\1a.msi", r"C:\Windows.old\x", r"C:\Program Files", r"C:\PROGRAM FILES (X86)", r"C:\Program Files\Common Files", r"C:\Program Files\WindowsApps\a", r"C:\Program Files\Windows NT\x", r"C:\ProgramData", r"C:\ProgramData\Microsoft", r"C:\ProgramData\Microsoft\Crypto\x", r"C:\ProgramData\Microsoft\Windows\Start Menu", r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs", r"C:\Users", r"C:\Users\Mika", r"C:\Users\Mika\NTUSER.DAT", r"C:\Users\Mika\ntuser.dat.LOG1", r"C:\Users\Mika\AppData", r"C:\Users\Mika\AppData\Local", r"C:\Users\Mika\AppData\Local\Temp", r"C:\Users\Mika\AppData\Roaming", r"C:\Users\Mika\AppData\LocalLow", r"C:\Users\Mika\AppData\Local\Microsoft", r"C:\Users\Mika\AppData\Local\Microsoft\Windows\UsrClass.dat", r"C:\Users\Mika\AppData\Roaming\Microsoft\Protect\k", r"C:\Users\Mika\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup", r"C:\Users\Mika\.ssh", r"C:\Users\Mika\.ssh\id", r"C:\pagefile.sys", r"C:\bootmgr", r"C:\System Volume Information\x", r"D:\System Volume Information", r"D:\$RECYCLE.BIN\S-1\x", r"E:\Windows\System32", r"C:\Recovery\a", r"C:\EFI\Boot"] {
        for r in [file(p), hand(p)] { assert!(matches!(r, Err(No::Place | No::Windows)), "{p}: {r:?}"); }
    }
    // Also when putting something back.
    for p in [r"C:\Windows\System32\a.dll", r"C:\Users\Mika\AppData\Roaming", r"C:\Program Files"] { assert!(pc().path(&w(p), true, None, true).is_err(), "{p}"); }
}
#[test] fn every_place_really_is_closed() {
    let t = pc();
    for p in t.places.iter().chain(&t.closed).chain(&t.personal).chain(&t.open) { assert!(t.path(p, true, None, true).is_err()); }
    // Everything inside a closed place is closed too, unless it's in one of the open ones.
    for p in &t.closed { let mut q = p.clone(); q.extend(w(r"\some\thing.txt")); assert!(t.path(&q, true, None, true).is_err(), "{}", String::from_utf16_lossy(&q)); }
}
#[test] fn programs_own_things_can_go() {
    for p in [r"C:\Program Files\Mado Soft", r"C:\Program Files\Mado Soft\Lantern", r"C:\Program Files (x86)\Lantern\a.dll", r"C:\Program Files\Common Files\Mado", r"C:\ProgramData\Mado", r"C:\Users\Mika\AppData\Local\Mado", r"C:\Users\Mika\AppData\Roaming\Mado\x\y", r"C:\Users\Mika\AppData\Local\Temp\mado.tmp", r"C:\Users\Mika\AppData\Local\Microsoft\Mado", r"C:\Users\Mika\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Lantern.lnk", r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Mado", r"C:\Users\Mika\AppData\Roaming\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\Lantern.lnk", r"C:\Windows\Temp\mado", r"C:\Windows\Prefetch\LANTERN.EXE-1.pf", r"C:\Lantern", r"D:\Games\Lantern", r"C:\Users\Mika\Desktop\Lantern.lnk", r"C:\Users\Public\Desktop\Lantern.LNK", r"C:\Users\Mika\.lantern", r"C:\WindowsMado", r"C:\Program Files\Windows NTX"] { assert_eq!(file(p), Ok(()), "{p}"); }
}
#[test] fn your_own_things_need_your_tick() {
    for p in [r"C:\Users\Mika\Documents\Lantern", r"C:\Users\Mika\Documents\Lantern\a.ini", r"C:\Users\Mika\Desktop\Lantern", r"C:\Users\Mika\Desktop\Folder\a.lnk", r"C:\Users\Mika\Pictures\a.png", r"C:\Users\Mika\Saved Games\Lantern", r"C:\Users\Mika\OneDrive\Lantern", r"C:\Users\Public\Documents\Lantern"] { assert_eq!(file(p), Err(No::Personal), "{p}"); assert_eq!(hand(p), Ok(()), "{p}"); }
    for p in [r"C:\Users\Mika\Documents", r"C:\Users\Mika\Desktop", r"C:\Users\Public\Documents"] { assert_eq!(hand(p), Err(No::Place), "{p}"); }
}
#[test] fn other_people_stay_out_of_it() {
    for p in [r"C:\Users\Rin", r"C:\Users\Rin\AppData\Roaming\Mado", r"C:\Users\Mika2\AppData\Local\Mado", r"C:\Users\Mik\x", r"C:\Users\Rin\Desktop\a.lnk"] { assert_eq!(hand(p), Err(No::OtherPerson), "{p}"); }
    let other = |k: &str| pc().key(&w(k), false, None);
    assert_eq!(other(r"\REGISTRY\USER\S-1-5-21-1-2-3-1002\SOFTWARE\Mado"), Err(No::OtherPerson));
    assert_eq!(other(r"\REGISTRY\USER\S-1-5-21-1-2-3-10011\SOFTWARE\Mado"), Err(No::OtherPerson));
    assert_eq!(other(r"\REGISTRY\USER\.DEFAULT\SOFTWARE\Mado"), Err(No::OtherPerson));
}
#[test] fn other_programs_stay() {
    assert_eq!(file(r"C:\Program Files\Kite"), Err(No::Lives("KITE".into())));
    assert_eq!(hand(r"C:\Program Files\KITE"), Err(No::Lives("KITE".into())));
    assert_eq!(file(r"C:\Program Files\Kite\plugins\lantern"), Err(No::Lives("KITE".into())));
    assert_eq!(hand(r"C:\Program Files\Kite\plugins\lantern"), Ok(()));
    assert_eq!(file(r"C:\Program Files\KiteRunner"), Ok(()));
    // Removing Kite must not take its maker's other program along.
    assert_eq!(pc().path(&w(r"C:\Program Files\Mado Soft"), false, Some(&w("KITE")), false), Err(No::Lives("LANTERN".into())));
}
#[test] fn odd_names_are_refused() {
    for p in ["", "x", r"\", r"\\server\share\x", r"\\?\C:\Mado", r"C:Mado", r"C:\Mado\..\Windows", r"C:\Mado\.", r"C:\Windows.", r"C:\Windows ", r"C:\\Windows", r"C:/Windows", r"C:\Windows/System32", r"C:\Mado:stream", r"C:\Windows::$INDEX_ALLOCATION", "C:\\Ma\0do", "C:\\Ma\ndo", r"C:\Ma*", r"1:\Mado", r"C:\Mado\", r"Ｃ:\Mado", r"GLOBALROOT\Device\x"] { assert_eq!(hand(p), Err(No::OddName), "{p:?}"); }
}
#[test] fn registry_only_what_is_listed() {
    for k in [r"HKLM\SOFTWARE", r"HKLM\SOFTWARE\Microsoft", r"HKLM\SOFTWARE\Microsoft\Windows", r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion", r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run", r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths", r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon", r"HKLM\SOFTWARE\WOW6432Node", r"HKLM\SOFTWARE\WOW6432Node\Microsoft", r"HKLM\SOFTWARE\Classes", r"HKLM\SOFTWARE\Classes\CLSID", r"HKLM\SOFTWARE\Classes\WOW6432Node\CLSID", r"HKLM\SOFTWARE\Classes\.txt", r"HKLM\SOFTWARE\Classes\*", r"HKLM\SOFTWARE\Classes\*\shell", r"HKLM\SOFTWARE\Classes\*\shellex\ContextMenuHandlers", r"HKLM\SOFTWARE\Classes\exefile", r"HKLM\SOFTWARE\Classes\exefile\shell\open", r"HKLM\SOFTWARE\Classes\Directory", r"HKLM\SOFTWARE\Classes\ms-settings", r"HKLM\SOFTWARE\Classes\http", r"HKLM\SOFTWARE\Classes\Installer", r"HKLM\SOFTWARE\Classes\Installer\Products", r"HKLM\SOFTWARE\Policies", r"HKLM\SOFTWARE\Policies\Mado", r"HKLM\SOFTWARE\RegisteredApplications", r"HKLM\SOFTWARE\Clients", r"HKLM\SOFTWARE\Clients\Mail", r"HKLM\SYSTEM", r"HKLM\SYSTEM\CurrentControlSet\Services\MadoService", r"HKLM\SYSTEM\ControlSet001\Control", r"HKLM\SAM", r"HKLM\SECURITY\x", r"HKLM\BCD00000000\x", r"HKLM\HARDWARE\x", r"HKCU\Environment", r"HKCU\Control Panel\Desktop", r"HKCU\SOFTWARE", r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer", r"HKCU\SOFTWARE\Classes\Local Settings", r"HKCU\SOFTWARE\Classes\CLSID", r"HKCU\SOFTWARE\AppDataLow\Software", r"HKCU\SOFTWARE\AppDataLow\Software\Microsoft"] {
        assert!(key(k).is_err(), "{k}");
    }
    for k in [r"HKLM\SOFTWARE\Mado", r"HKLM\SOFTWARE\Mado\Lantern", r"HKLM\SOFTWARE\WOW6432Node\Mado", r"HKCU\SOFTWARE\Mado", r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Lantern", r"HKLM\SOFTWARE\Wow6432Node\Microsoft\Windows\CurrentVersion\Uninstall\lantern", r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\lantern.exe", r"HKLM\SOFTWARE\Classes\Lantern.Picture", r"HKLM\SOFTWARE\Classes\CLSID\{1}", r"HKLM\SOFTWARE\Classes\WOW6432Node\CLSID\{1}", r"HKLM\SOFTWARE\Classes\*\shell\Lantern", r"HKLM\SOFTWARE\Classes\*\shellex\ContextMenuHandlers\Lantern", r"HKLM\SOFTWARE\Classes\Directory\Background\shell\Lantern", r"HKLM\SOFTWARE\Classes\Applications\lantern.exe", r"HKCU\SOFTWARE\Classes\Lantern.Picture", r"HKLM\SOFTWARE\Clients\Media\Lantern", r"HKCU\SOFTWARE\AppDataLow\Software\Mado", r"HKLM\SOFTWARE\Microsoft\Tracing\lantern_RASAPI32"] {
        assert_eq!(key(k), Ok(()), "{k}");
    }
    assert_eq!(key(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Kite"), Err(No::Lives("KITE".into())));
    for k in [r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run", r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Run", r"HKLM\SOFTWARE\Classes\.png\OpenWithProgids", r"HKLM\SOFTWARE\Classes\.png", r"HKLM\SOFTWARE\RegisteredApplications", r"HKLM\SYSTEM\ControlSet001\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules", r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\Folders", r"HKCU\SOFTWARE\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache", r"HKCU\SOFTWARE\Mado"] { assert_eq!(value(k), Ok(()), "{k}"); }
    for k in [r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon", r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System", r"HKLM\SYSTEM\ControlSet001\Control\Session Manager", r"HKCU\Environment", r"HKLM\SYSTEM\ControlSet001\Services\SharedAccess\Parameters\FirewallPolicy"] { assert!(value(k).is_err(), "{k}"); }
    for k in [r"HKLM\SOFTWARE\Mado", r"REGISTRY\MACHINE\SOFTWARE\Mado", r"\REGISTRY\MACHINE\SOFTWARE\\Mado", r"\REGISTRY\MACHINE", r"\REGISTRY\A\x\y", "\\REGISTRY\\MACHINE\\SOFTWARE\\Mi\0crosoft"] { assert!(pc().key(&w(k), false, None).is_err(), "{k:?}"); }
}
#[test] fn windows_parts_are_recognised() {
    let win = w(r"C:\WINDOWS");
    for (k, d) in [(r"X\InprocServer32", r"C:\Windows\System32\shell32.dll"), (r"X\InProcServer32", r"%SystemRoot%\system32\shell32.dll"), (r"X\InprocServer32", "ole32.dll"), (r"X\LocalServer32", r#""C:\Windows\explore.exe" /x"#), (r"X\shell\open\command", r#"%SystemRoot%\system32\NOTEPAD.EXE %1"#)] { assert!(runs_windows(&win, k, d), "{d}"); }
    for (k, d) in [(r"X\InprocServer32", r"C:\Program Files\Mado\a.dll"), (r"X\shell\open\command", r#""C:\Program Files\Mado\a.exe" "%1""#), (r"X\shell\open\command", r#"C:\Windows\System32\rundll32.exe "C:\Mado\a.dll",Run"#), (r"X\DefaultIcon", r"C:\Windows\System32\shell32.dll,3"), (r"X\InprocServer32", "")] { assert!(!runs_windows(&win, k, d), "{d}"); }
}
#[test] fn homes_are_read_right() {
    for (t, f, h) in [(r#""C:\Program Files\Kite\un.exe" /S"#, true, r"C:\PROGRAM FILES\KITE"), (r"C:\Program Files\Kite\un.exe /S", true, r"C:\PROGRAM FILES\KITE"), (r"C:\Kite\kite.ico,0", true, r"C:\KITE"), (r"C:\Program Files\Kite\", false, r"C:\PROGRAM FILES\KITE"), (r#""C:\Kite\""#, false, r"C:\KITE")] { assert_eq!(home_of(t, f), Some(w(h)), "{t}"); }
    for (t, f) in [("MsiExec.exe /X{1}", true), ("", false), ("rundll32 x", true), (r"\\server\x", false)] { assert_eq!(home_of(t, f), None, "{t}"); }
}
/// Tens of thousands of random names: whatever leads into Windows, however it's written, is never allowed.
#[test] fn random_names() {
    let (mut s, t) = (7u64, pc());
    let mut r = |n: usize| { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s % n as u64) as usize };
    let bits = ["Windows", "wInDoWs", "System32", "Program Files", "Users", "Mika", "Rin", "AppData", "Local", "Microsoft", "Mado", "Documents", "..", ".", "Windows.", "Temp", "a.txt", "", "Programdata", "Start Menu", "Programs", "$Recycle.Bin"];
    let mut yes = 0;
    for _ in 0..200_000 {
        let p = format!("{}:{}", ["C", "c", "D"][r(3)], (0..1 + r(6)).map(|_| format!("{}{}", ["\\", "\\", "\\", "\\", "/", "\\\\"][r(6)], bits[r(bits.len())])).collect::<String>());
        if t.path(&w(&p), true, None, false).is_err() { continue; }
        yes += 1;
        let low = p.to_lowercase();
        let first: Vec<&str> = low.split('\\').collect();
        assert!(!low.contains("..") && !low.contains('/') && !low.contains("\\\\"), "{p}");
        assert!(first[1] != "windows" || first[2] == "temp" && first.len() > 3, "{p}");
        assert!(!low.starts_with(r"c:\users\rin") && first[1] != "$recycle.bin", "{p}");
        assert!(first[1] != "users" || first[0] != "c:" || first.len() > 3, "{p}");
    }
    assert!(yes > 5000, "{yes}");
}
#[test] fn what_a_fresh_windows_has_stays() {
    let mut n = 0;
    for l in include_str!("../src/fresh.txt").lines() {
        assert!(!l.is_empty() && l == l.trim() && !l.contains('\r'), "{l:?}");
        // As its own key, or as a value in one: refused for the PC, the account and old programs alike.
        for root in [r"HKLM\SOFTWARE", r"HKCU\SOFTWARE", r"HKLM\SOFTWARE\WOW6432Node"] {
            assert!(key(&format!(r"{root}\{l}")).is_err(), "{root} {l}");
            let (k, v) = l.rsplit_once('\\').unwrap_or(("", l));
            assert!(pc().value(&native(&format!(r"{root}\{k}"), SID).unwrap(), &w(v), None).is_err(), "{root} {k} {v}");
        }
        assert!(key(&format!(r"HKLM\SOFTWARE\{l}\more\below")).is_err(), "{l}");
        n += 1;
    }
    assert!(n > 2000);
    // A menu line a program hung under one of these is the program's own.
    for p in [r"HKLM\SOFTWARE\Classes\AudioCD\shell\PlayWithMado", r"HKLM\SOFTWARE\Classes\Directory\shell\MadoHere", r"HKLM\SOFTWARE\Classes\Folder\shellex\ContextMenuHandlers\Mado"] { assert_eq!(key(p), Ok(()), "{p}"); }
    for p in [r"HKLM\SOFTWARE\Classes\AudioCD", r"HKLM\SOFTWARE\Classes\Directory\shell\find", r"HKLM\SOFTWARE\Classes\Applications\regedit.exe"] { assert_eq!(key(p), Err(No::Windows), "{p}"); }
    for p in [r"C:\Users\Mika\AppData\Local\Packages\Microsoft.Windows.Search_cw5n1h2txyewy", r"C:\Users\Mika\AppData\Local\Packages\windows.immersivecontrolpanel_cw5n1h2txyewy\x"] { assert_eq!(hand(p), Err(No::Windows), "{p}"); }
    assert_eq!(hand(r"C:\Users\Mika\AppData\Local\Packages\Mado.Lantern_abc123"), Ok(()));
}

/// Folders right in the account's own folder are the person's: never ticked for them. Sync folders can't go at all.
#[test]
fn profile_top() {
    for p in [r"C:\Users\Mika\Dropbox", r"C:\Users\Mika\Google Drive", r"C:\Users\Mika\iCloudDrive", r"C:\Users\Mika\OneDrive - Fern & Co", r"C:\Users\Mika\Creative Cloud Files"] { assert_eq!(file(p), Err(No::Place), "{p}"); assert_eq!(hand(p), Err(No::Place), "{p}"); }
    for p in [r"C:\Users\Mika\Dropbox\Lantern", r"C:\Users\Mika\Projects", r"C:\Users\Mika\Projects\site\index.html", r"C:\Users\Mika\Zotero", r"C:\Users\Mika\notes.txt"] { assert_eq!(file(p), Err(No::Personal), "{p}"); assert_eq!(hand(p), Ok(()), "{p}"); }
    for p in [r"C:\Users\Mika\.lantern", r"C:\Users\Mika\.lantern\config", r"C:\Users\Mika\AppData\Roaming\Lantern"] { assert_eq!(file(p), Ok(()), "{p}"); }
}
