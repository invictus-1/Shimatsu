// SPDX-License-Identifier: GPL-3.0-only

//! Tries the list with made-up programs. Only inside Windows Sandbox.
use shimatsu_core::{names::*, reg::{self, Key, Rights}, World};
use shimatsu_list::{classic::ROOTS, command::packed, size::{self, Takes}, store, used, Broken, From, Hidden, Program, Role};
use std::{fs, os::windows::fs::MetadataExt, path::Path, process::Command, sync::atomic::AtomicBool, time::Instant};

const R: Rights = Rights { admin: false };
static GO: AtomicBool = AtomicBool::new(false);

fn line(p: &Program, t: &Takes) -> String {
    let home = p.home.as_ref().map(|h| show(h)).unwrap_or_default();
    let id = match &p.from { From::Store(f, _) => f.clone(), _ => p.keys.iter().map(|k| k.rsplit(|&c| c == 92).next().map(show).unwrap()).collect::<Vec<_>>().join("+") };
    let from = match &p.from { From::Setup => "setup", From::Msi(_) => "msi", From::Steam(_) => "steam", From::Store(..) => "store", From::Managed(..) => "package" };
    let takes = match t { Takes::Counted(a, b) => format!("counted {} {} files {} shut, data {}", a.bytes, a.files, a.shut, b.bytes), Takes::Says(n) => format!("says {n}"), Takes::Unknown => "unknown".into() };
    format!("{id}\t{}\t{from}\t{:?}\t{:?}\t{:?}\t{}\t{}\t{:?}{}\t{}\t{}{}\t{:?}\t{takes}", p.name, p.hidden, p.role, p.broken, p.maker, p.version, p.day, if p.about { "~" } else { "" }, p.only_me, home, if p.told { "" } else { " ?" }, p.used)
}
fn dump() {
    let t = World::here().unwrap();
    let l = shimatsu_list::all(&t);
    for p in &l { println!("{}", line(p, &size::of(p, &l, &GO))); }
}
fn all() {
    let a = Instant::now();
    let t = World::here().unwrap();
    let b = Instant::now();
    let c = shimatsu_list::classic::list(&t);
    let d = Instant::now();
    let s = store::list();
    let e = Instant::now();
    let l = shimatsu_list::all(&t);
    let f = Instant::now();
    let z: Vec<Takes> = l.iter().map(|p| size::of(p, &l, &GO)).collect();
    println!("places {:?}, {} programs {:?}, {} apps {:?}, everything {:?}, sizes {:?}, total {}", b - a, c.len(), d - b, s.len(), e - d, f - e, f.elapsed(), size::total(l.iter().zip(&z)));
    for (p, z) in l.iter().zip(&z) { println!("{}", line(p, z)); }
}

enum V<'a> { S(&'a str), E(&'a str), D(u32), Q(u64), Raw(u32, &'a [u8]) }
use V::*;
fn entry(root: usize, id: &[u16], values: &[(&str, V)]) {
    let top = Key::open(None, &reg::native(ROOTS[root].0, &reg::my_sid()).unwrap(), R, true).unwrap_or_else(|_| Key::create(None, &reg::native(ROOTS[root].0, &reg::my_sid()).unwrap(), &[], 0, R).unwrap().0);
    let k = Key::create(Some(&top), id, &[], 0, R).unwrap().0;
    for (n, v) in values {
        let z = |s: &str| reg::bytes(&wz(s));
        let (kind, data) = match v { S(s) => (1, z(s)), E(s) => (2, z(s)), D(n) => (4, n.to_le_bytes().to_vec()), Q(n) => (11, n.to_le_bytes().to_vec()), Raw(k, b) => (*k, b.to_vec()) };
        k.set(&w(n), kind, &data).unwrap();
    }
}
/// A file of `n` bytes. From an earlier run, a closed folder may already hold it.
fn file(p: &str, n: usize) { let _ = fs::create_dir_all(Path::new(p).parent().unwrap()); if let Err(e) = fs::write(p, vec![7u8; n]) { assert!(e.kind() == std::io::ErrorKind::PermissionDenied, "{p}: {e}"); } }
fn cmd(s: &str) -> String { let o = std::os::windows::process::CommandExt::raw_arg(&mut Command::new("cmd"), format!("/c {s}")).output().unwrap(); String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr) }

struct Dice(u64);
impl Dice {
    fn n(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0.wrapping_mul(0x2545F4914F6CDD1D) >> 33) as usize % n }
    fn pick<T: Copy>(&mut self, v: &[T]) -> T { v[self.n(v.len())] }
}
/// Entries put together by chance, to ask Windows which of them it shows. Every name is there only once.
fn make(count: usize, seed: u64) {
    let mut d = Dice(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
    file(r"C:\Program Files\Mado Random\remove.exe", 10);
    for i in 0..count {
        let root = d.n(3);
        let id = if d.n(4) == 0 { format!("{{6E1B7C52-0B7B-4C57-9B3B-{:012X}}}", i) } else { format!("MadoR {i}") };
        let name = format!("{}Mado {i:04}{}", d.pick(&["", "", "", " ", "%TEMP% ", "\u{202e}"]), d.pick(&["", "", " ünï", " (x64)", " 窓", "  two", " "]));
        let mut v: Vec<(&str, V)> = vec![];
        match d.n(14) { 0 => {} 1 => v.push(("DisplayName", S(""))), 2 => v.push(("DisplayName", D(5))), 3 => v.push(("DisplayName", E(&name))), _ => v.push(("DisplayName", S(&name))) }
        match d.n(9) { 0 => {} 1 => v.push(("UninstallString", S(""))), 2 => v.push(("UninstallString", E(r"%ProgramFiles%\Mado Random\remove.exe"))), 3 => v.push(("UninstallString", S(r"C:\gone\x.exe"))), 4 => v.push(("UninstallString", S("MsiExec.exe /X{6E1B7C52-0B7B-4C57-9B3B-5A1D0C00FFFF}"))), _ => v.push(("UninstallString", S(r#""C:\Program Files\Mado Random\remove.exe" /u"#))) }
        if d.n(9) == 0 { v.push(("UninstallPath", S(r"C:\Program Files\Mado Random\remove.exe"))); }
        if d.n(9) == 0 { v.push(("QuietUninstallString", S(r"C:\Program Files\Mado Random\remove.exe /q"))); }
        if d.n(9) == 0 { v.push(("ModifyPath", S(r"C:\Program Files\Mado Random\remove.exe /m"))); }
        match d.n(14) { 0 => v.push(("SystemComponent", D(1))), 1 => v.push(("SystemComponent", D(0))), 2 => v.push(("SystemComponent", S("1"))), 3 => v.push(("SystemComponent", D(2))), 4 => v.push(("SystemComponent", Q(1))), _ => {} }
        match d.n(12) { 0 => v.push(("WindowsInstaller", D(1))), 1 => v.push(("WindowsInstaller", D(0))), _ => {} }
        match d.n(14) { 0 => v.push(("ParentKeyName", S("OperatingSystem"))), 1 => v.push(("ParentKeyName", S("MadoR 1"))), 2 => v.push(("ParentKeyName", S(""))), 3 => v.push(("ParentDisplayName", S("Mado Parent"))), _ => {} }
        match d.n(16) { 0 => v.push(("ReleaseType", S("Security Update"))), 1 => v.push(("ReleaseType", S("Hotfix"))), 2 => v.push(("ReleaseType", S("Update Rollup"))), 3 => v.push(("ReleaseType", S("ServicePack"))), 4 => v.push(("ReleaseType", S("Update"))), 5 => v.push(("ReleaseType", S("Product"))), _ => {} }
        match d.n(16) { 0 => v.push(("NoRemove", D(1))), 1 => v.push(("NoModify", D(1))), 2 => v.push(("NoRepair", D(1))), _ => {} }
        match d.n(9) { 0 => v.push(("InstallDate", S("20240229"))), 1 => v.push(("InstallDate", S("20230229"))), 2 => v.push(("InstallDate", S("3/12/2024"))), 3 => v.push(("InstallDate", S("2024-03-12"))), 4 => v.push(("InstallDate", D(20240312))), _ => {} }
        match d.n(7) { 0 => v.push(("EstimatedSize", D(1234))), 1 => v.push(("EstimatedSize", S("1234"))), 2 => v.push(("EstimatedSize", Q(5000))), 3 => v.push(("EstimatedSize", D(0))), _ => {} }
        if d.n(3) == 0 { v.push(("Publisher", S("Mado Soft"))); }
        if d.n(3) == 0 { v.push(("DisplayVersion", S("1.2.3"))); }
        if d.n(16) == 0 { v.push(("Mystery", Raw(7, &[1, 2, 3]))); }
        entry(root, &w(&id), &v);
    }
}

struct Check { ok: usize, bad: usize }
impl Check { fn is(&mut self, what: &str, good: bool, saw: impl std::fmt::Debug) { if good { self.ok += 1; println!("ok     {what}"); } else { self.bad += 1; println!("WRONG  {what}: {saw:?}"); } } }

/// Windows counts whole pieces of the drive.
fn piece(n: u64) -> u64 { n.div_ceil(4096) * 4096 }

/// Programs where we know what the right answer is.
fn cases() {
    let t = World::here().unwrap();
    let pf = r"C:\Program Files";
    let mut c = Check { ok: 0, bad: 0 };
    let f = |s: &str| format!(r"{pf}\{s}");
    // --- what is there
    file(&f(r"Mado One\one.exe"), 100_000); file(&f(r"Mado One\data\big.bin"), 3_000_000); file(&f(r"Mado One\remove.exe"), 5000);
    entry(0, &w("MadoOne"), &[("DisplayName", S("Mado One")), ("Publisher", S("Mado Soft")), ("DisplayVersion", S("4.2")), ("InstallLocation", S(&f(r"Mado One\"))), ("UninstallString", S(&format!("\"{}\" /now", f(r"Mado One\remove.exe")))), ("QuietUninstallString", S("x /S")), ("InstallDate", S("20251203")), ("EstimatedSize", D(99_999_999))]);
    file(&f(r"Mado Two Words\uninstall\remove it.exe"), 5000);
    entry(1, &w("MadoTwo"), &[("DisplayName", S("Mado Two")), ("UninstallString", S(&format!("{} /now", f(r"Mado Two Words\uninstall\remove it.exe"))))]);
    file(&f(r"Mado Gone\app.exe"), 9000);
    entry(0, &w("MadoGone"), &[("DisplayName", S("Mado Gone")), ("UninstallString", S(&f(r"Mado Gone\un in.exe /x"))), ("InstallLocation", S(&format!("\"{}\"", f("Mado Gone"))))]);
    entry(2, &w("MadoNo"), &[("DisplayName", S("Mado No")), ("EstimatedSize", D(500))]);
    // Written by mistake: a folder that isn't its own.
    entry(0, &w("MadoWide"), &[("DisplayName", S("Mado Wide")), ("InstallLocation", S(pf)), ("UninstallString", S(&f(r"Mado One\remove.exe")))]);
    entry(0, &w("MadoWide2"), &[("DisplayName", S("Mado Wide2")), ("InstallLocation", S(r"C:\")), ("UninstallString", S(r"C:\Windows\System32\cmd.exe /c x"))]);
    entry(2, &w("MadoWide3"), &[("DisplayName", S("Mado Wide3")), ("InstallLocation", S(&std::env::var("LOCALAPPDATA").unwrap())), ("DisplayIcon", S(r"C:\Windows\notepad.exe,0")), ("UninstallString", S("x"))]);
    // Like a web app: its uninstaller is another program.
    file(&f(r"Mado Browser\Application\browser.exe"), 1000);
    entry(0, &w("MadoBrowser"), &[("DisplayName", S("Mado Browser")), ("InstallLocation", S(&f(r"Mado Browser\Application"))), ("UninstallString", S(&f(r"Mado Browser\Application\browser.exe --uninstall")))]);
    let web = format!(r"{}\Mado Browser Data\Web\App1", std::env::var("LOCALAPPDATA").unwrap());
    file(&format!(r"{web}\a.ico"), 2000);
    entry(2, &w("MadoWeb"), &[("DisplayName", S("Mado Web")), ("DisplayIcon", E(r"%LOCALAPPDATA%\Mado Browser Data\Web\App1\a.ico,0")), ("UninstallString", S(&format!("\"{}\" --uninstall-app=1", f(r"Mado Browser\Application\browser.exe"))))]);
    file(r"C:\ProgramData\Package Cache\{6E1B7C52-0B7B-4C57-9B3B-5A1D0C00AAAA}\setup.exe", 1000);
    entry(0, &w("{6E1B7C52-0B7B-4C57-9B3B-5A1D0C00AAAA}"), &[("DisplayName", S("Mado Visual C++ 2022 Redistributable")), ("Publisher", S("Microsoft Corporation")), ("EstimatedSize", D(20_000)), ("UninstallString", S(r#""C:\ProgramData\Package Cache\{6E1B7C52-0B7B-4C57-9B3B-5A1D0C00AAAA}\setup.exe"  /uninstall"#)), ("DisplayIcon", S(r"C:\ProgramData\Package Cache\{6E1B7C52-0B7B-4C57-9B3B-5A1D0C00AAAA}\setup.exe,0"))]);
    // One program inside another, and two entries for one folder.
    file(&f(r"Mado Suite\suite.exe"), 10_000); file(&f(r"Mado Suite\Inner\inner.exe"), 50_000);
    entry(0, &w("MadoSuite"), &[("DisplayName", S("Mado Suite")), ("InstallLocation", S(&f("Mado Suite"))), ("UninstallString", S(&f(r"Mado Suite\suite.exe")))]);
    entry(0, &w("MadoSuite2"), &[("DisplayName", S("Mado Suite Tools")), ("InstallLocation", S(&f(r"MADO SUITE\"))), ("UninstallString", S(&f(r"Mado Suite\suite.exe")))]);
    entry(1, &w("MadoInner"), &[("DisplayName", S("Mado Inner")), ("InstallLocation", S(&f(r"Mado Suite\Inner"))), ("UninstallString", S(&f(r"Mado Suite\Inner\inner.exe")))]);
    // Files that are more, or less, than they look.
    file(&f(r"Mado Odd\a.bin"), 1_000_000);
    let _ = fs::remove_file(f(r"Mado Odd\b.bin"));
    fs::hard_link(f(r"Mado Odd\a.bin"), f(r"Mado Odd\b.bin")).unwrap();
    cmd(&format!(r#"mklink /J "{0}\Mado Odd\win" C:\Windows & mklink /D "{0}\Mado Odd\sym" C:\Users & fsutil file createnew "{0}\Mado Odd\sparse" 50000000 & fsutil sparse setflag "{0}\Mado Odd\sparse" & fsutil sparse setrange "{0}\Mado Odd\sparse" 0 50000000"#, pf));
    file(&f(r"Mado Odd\deep\shut\x.bin"), 70_000);
    cmd(&format!(r#"icacls "{}" /inheritance:r /grant:r *S-1-5-18:F"#, f(r"Mado Odd\deep\shut")));
    let long = (0..12).fold(f(r"Mado Odd\long"), |a, _| a + r"\a folder with a long name");
    fs::create_dir_all(format!(r"\\?\{long}")).unwrap(); fs::write(format!(r"\\?\{long}\x.bin"), vec![1; 8192]).unwrap();
    entry(0, &w("MadoOdd"), &[("DisplayName", S("Mado Odd")), ("InstallLocation", S(&f(r"Mado Odd"))), ("UninstallString", S(r"rundll32.exe C:\Program Files\Mado One\remove.exe,Now"))]);
    entry(0, &w("MadoDll"), &[("DisplayName", S("Mado Dll")), ("UninstallString", S(r#"rundll32 "C:\Program Files\Mado One\gone.dll",Now"#))]);
    // Moved to another place, with a link left behind.
    file(r"C:\Elsewhere\Mado Moved\m.exe", 40_000);
    cmd(&format!(r#"mklink /J "{}" "C:\Elsewhere\Mado Moved""#, f("Mado Moved")));
    entry(0, &w("MadoMoved"), &[("DisplayName", S("Mado Moved")), ("InstallLocation", S(&f("Mado Moved"))), ("UninstallString", S(&f(r"Mado Moved\m.exe")))]);
    // Twice the same, a game from Steam, a drive that isn't there, a network.
    for r in [0, 1] { entry(r, &w("MadoTwin"), &[("DisplayName", S("Mado Twin")), ("UninstallString", S(&f(r"Mado One\remove.exe /t")))]); }
    entry(1, &w("MadoTwinB"), &[("DisplayName", S("Mado Twin")), ("UninstallString", S(&f(r"Mado One\remove.exe /t")))]);
    file(r"C:\Program Files (x86)\Steam\steam.exe", 1000); file(r"C:\Program Files (x86)\Steam\steamapps\common\Tin Robot\r.exe", 20_000);
    entry(1, &w("Steam"), &[("DisplayName", S("Steam")), ("UninstallString", S(r"C:\Program Files (x86)\Steam\steam.exe /u")), ("DisplayIcon", S(r"C:\Program Files (x86)\Steam\steam.exe"))]);
    entry(0, &w("Steam App 4711"), &[("DisplayName", S("Tin Robot")), ("InstallLocation", S(r"C:\Program Files (x86)\Steam\steamapps\common\Tin Robot")), ("UninstallString", S(r#""C:\Program Files (x86)\Steam\steam.exe" steam://uninstall/4711"#))]);
    entry(2, &w("MadoAway"), &[("DisplayName", S("Mado Away")), ("InstallLocation", S(r"Q:\Games\Mado Away")), ("UninstallString", S(r"Q:\Games\Mado Away\remove.exe")), ("EstimatedSize", D(1000))]);
    entry(2, &w("MadoNet"), &[("DisplayName", S("Mado Net")), ("InstallLocation", S(r"\\mado-server\share\app")), ("DisplayIcon", S(r"\\mado-server\share\app\a.ico")), ("UninstallString", S(r"\\mado-server\share\app\remove.exe"))]);
    // Odd names and wrong kinds of values.
    entry(2, &w("MadoName1"), &[("DisplayName", S("  Mado\u{202e}exe.\r\n\tNice\u{200b}  ")), ("UninstallString", S("x"))]);
    entry(2, &w("MadoName2"), &[("DisplayName", S("\u{200b}\u{202e}")), ("UninstallString", S("x"))]);
    entry(2, &w("MadoName3"), &[("DisplayName", S(&"Mado Long ".repeat(500))), ("Publisher", S(&"é".repeat(3000))), ("UninstallString", S("x"))]);
    entry(2, &w("MadoName4"), &[("DisplayName", Raw(1, &[77, 0, 97, 0, 100, 0, 111, 0, 52, 0, 9])), ("InstallLocation", Raw(3, &[1])), ("EstimatedSize", Raw(4, &[1, 2])), ("UninstallString", Raw(7, &[0, 0]))]);
    entry(2, &w("MadoName5"), &[("DisplayName", Raw(1, &[0x00, 0xD8, 77, 0, 0, 0, 65, 0])), ("InstallDate", S("20991231")), ("UninstallString", S(&"\"".repeat(40_000)))]);
    entry(2, &[77, 0, 78], &[("DisplayName", S("Mado Zero")), ("UninstallString", S("{"))]);
    entry(2, &w("MadoEmpty"), &[("UninstallString", S("x"))]);
    entry(0, &w("MadoAsked"), &[("DisplayName", S("Mado Asked")), ("SystemComponent", D(1)), ("UninstallString", S("x"))]);
    entry(0, &w("MadoUpdate"), &[("DisplayName", S("Mado Update")), ("ParentKeyName", S("MadoOne")), ("UninstallString", S("x"))]);
    entry(0, &w("MadoFixed"), &[("DisplayName", S("Mado Fixed")), ("NoRemove", D(1)), ("UninstallString", S(&f(r"Mado One\remove.exe")))]);
    entry(0, &w("{6E1B7C52-0B7B-4C57-9B3B-5A1D0C00BBBB}"), &[("DisplayName", S("Mado Msi Unknown")), ("WindowsInstaller", D(1)), ("UninstallString", S("MsiExec.exe /I{6E1B7C52-0B7B-4C57-9B3B-5A1D0C00BBBB}"))]);
    // Windows' own installer, for real.
    cmd(r"powershell -ExecutionPolicy Bypass -File C:\in\makemsi.ps1 C:\mado.msi & msiexec /i C:\mado.msi /qn");
    // A picture in a folder below, and an entry that is a link to somewhere else.
    file(&f(r"Mado Icon\resources\app.ico"), 3000); file(&f(r"Mado Icon\i.exe"), 3000);
    entry(0, &w("MadoIcon"), &[("DisplayName", S("Mado Icon")), ("DisplayIcon", S(&f(r"Mado Icon\resources\app.ico"))), ("UninstallString", S(r"C:\Windows\mado-remove.exe /all"))]);
    // --- started: two by file, one by shortcut, one uninstaller
    let list = reg::native(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist", &reg::my_sid()).unwrap();
    let note = |name: &str, at: u64| { let mut b = vec![0u8; 72]; b[60..68].copy_from_slice(&at.to_le_bytes()); let k = join(&join(&list, &w("{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}")), &w("Count")); Key::open(None, &k, R, true).unwrap().set(&w(&used::turn(name)), 3, &b).unwrap(); };
    note(r"{6D809377-6AF0-444B-8957-A3773F02200E}\Mado One\one.exe", 133_000_000_000_000_000);
    note(r"{6D809377-6AF0-444B-8957-A3773F02200E}\Mado One\remove.exe", 134_000_000_000_000_000);
    note(&f(r"Mado Suite\Inner\inner.exe"), 133_100_000_000_000_000);
    note(&f(r"Mado One Not\one.exe"), 133_900_000_000_000_000);
    cmd(r#"powershell -Command "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('C:\Users\Public\Desktop\Mado Icon.lnk'); $s.TargetPath='C:\Program Files\Mado Icon\i.exe'; $s.Save()""#);
    note(r"C:\Users\Public\Desktop\Mado Icon.lnk", 133_200_000_000_000_000);
    note("Mado.Family_8wekyb3d8bbwe!App", 133_300_000_000_000_000);

    let l = shimatsu_list::all(&t);
    let get = |n: &str| l.iter().find(|p| p.name == n).unwrap_or_else(|| panic!("{n} isn't in the list"));
    let takes = |n: &str| size::of(get(n), &l, &GO);
    let home = |n: &str| get(n).home.as_ref().map(|h| show(&up(h)));
    let at = |n: &str| Some(f(n).to_uppercase());
    let one = get("Mado One");
    c.is("maker, version, day", (one.maker.as_str(), one.version.as_str(), one.day, one.about) == ("Mado Soft", "4.2", Some((2025, 12, 3)), false), one);
    c.is("uninstaller in quotes", one.broken == Broken::None && one.from == From::Setup && one.told && one.quiet == "x /S" && !one.only_me, one);
    c.is("size is counted, not believed", takes("Mado One") == Takes::Counted(size::Size { bytes: piece(100_000) + piece(3_000_000) + piece(5000), files: 3, shut: 0 }, Default::default()), takes("Mado One"));
    c.is("uninstaller with spaces and no quotes", get("Mado Two").broken == Broken::None, get("Mado Two"));
    c.is("its folder worked out, one up from \"uninstall\"", home("Mado Two") == at("Mado Two Words") && !get("Mado Two").told, home("Mado Two"));
    c.is("no day: when the entry changed, and it says so", get("Mado Two").about && get("Mado Two").day.is_some(), get("Mado Two").day);
    c.is("uninstaller gone", get("Mado Gone").broken == Broken::Missing(f(r"Mado Gone\un in.exe")) && home("Mado Gone") == at("Mado Gone"), get("Mado Gone"));
    c.is("no uninstaller at all", get("Mado No").broken == Broken::NoUninstaller && get("Mado No").hidden.is_none() && get("Mado No").only_me && takes("Mado No") == Takes::Says(512_000), get("Mado No"));
    c.is("all of Program Files isn't its folder", home("Mado Wide").is_none(), home("Mado Wide"));
    c.is("nor is a drive or Windows", home("Mado Wide2").is_none(), home("Mado Wide2"));
    c.is("nor is all of AppData", home("Mado Wide3").is_none(), home("Mado Wide3"));
    c.is("a web app isn't the browser", home("Mado Web") == Some(web.to_uppercase()), home("Mado Web"));
    let v = get("Mado Visual C++ 2022 Redistributable");
    c.is("Visual C++: others need it, and no folder", v.role == Role::Shared && v.home.is_none() && takes(&v.name) == Takes::Says(20_480_000), v);
    c.is("a program inside another isn't counted twice", matches!(takes("Mado Suite"), Takes::Counted(a, _) if a.bytes == piece(10_000)) && matches!(takes("Mado Inner"), Takes::Counted(a, _) if a.bytes == piece(50_000)), (takes("Mado Suite"), takes("Mado Inner")));
    let three: Vec<(&Program, Takes)> = ["Mado Suite", "Mado Suite Tools", "Mado Inner"].iter().map(|n| (get(n), takes(n))).collect();
    c.is("two entries for one folder count once in the total", size::total(three.iter().map(|(p, t)| (*p, t))) == piece(10_000) + piece(50_000), size::total(three.iter().map(|(p, t)| (*p, t))));
    let odd = takes("Mado Odd");
    c.is("links not followed, two names once, empty room not counted", matches!(odd, Takes::Counted(a, _) if a.bytes == piece(1_000_000) + 8192 && a.shut == 1), odd);
    c.is("rundll32 with a file that's there", get("Mado Odd").broken == Broken::None, get("Mado Odd"));
    c.is("rundll32 with a file that's gone", matches!(&get("Mado Dll").broken, Broken::Missing(p) if p.ends_with("gone.dll")), get("Mado Dll"));
    c.is("moved, with a link at the old place", matches!(takes("Mado Moved"), Takes::Counted(a, _) if a.bytes == piece(40_000)), takes("Mado Moved"));
    let twins: Vec<usize> = l.iter().filter(|p| p.name == "Mado Twin").map(|p| p.keys.len()).collect();
    c.is("the same entry twice is one program, another entry isn't", twins.iter().sum::<usize>() == 3 && twins.len() == 2, &twins);
    c.is("Steam game", get("Tin Robot").from == From::Steam("4711".into()) && matches!(takes("Tin Robot"), Takes::Counted(a, _) if a.bytes == piece(20_000)), get("Tin Robot"));
    c.is("Steam itself without its games", matches!(takes("Steam"), Takes::Counted(a, _) if a.bytes == piece(1000)), (home("Steam"), takes("Steam")));
    let a = get("Mado Away");
    c.is("a drive that isn't there: not broken", a.unplugged && a.broken == Broken::None && takes("Mado Away") == Takes::Says(1_024_000), a);
    let start = Instant::now();
    let n = get("Mado Net");
    c.is("a network isn't asked", n.home.is_none() && n.broken == Broken::None && takes("Mado Net") == Takes::Unknown && start.elapsed().as_millis() < 50, n);
    c.is("a name that turns the line around", l.iter().any(|p| p.name == "Madoexe. Nice"), ());
    c.is("an invisible name: the entry's own", l.iter().any(|p| p.name == "MadoName2"), ());
    c.is("an endless name is cut", l.iter().any(|p| p.name.starts_with("Mado Long") && p.name.chars().count() <= 200 && p.maker.chars().count() <= 200), ());
    c.is("wrong kinds of values", get("Mado4").broken == Broken::NoUninstaller && get("Mado4").claims.is_none(), get("Mado4"));
    c.is("half a letter, a day that hasn't come", l.iter().any(|p| p.name == "\u{fffd}M" && p.about), ());
    c.is("an entry with a zero in its name", get("Mado Zero").keys[0].ends_with(&[77, 0, 78]), get("Mado Zero"));
    c.is("no name, not a program", !l.iter().any(|p| p.keys.iter().any(|k| k.ends_with(&w("MadoEmpty")))), ());
    c.is("Windows leaves it out, and why", get("Mado Asked").hidden == Some(Hidden::Asked) && get("Mado Update").hidden == Some(Hidden::Update) && one.hidden.is_none(), ());
    c.is("its maker switched removing off", get("Mado Fixed").role == Role::Fixed, get("Mado Fixed"));
    c.is("Windows' installer doesn't know it", get("Mado Msi Unknown").broken == Broken::Unknown, get("Mado Msi Unknown"));
    let m = get("Mado Package");
    c.is("Windows' installer, for real", m.broken == Broken::None && matches!(&m.from, From::Msi(g) if g.ends_with("000001}")), m);
    c.is("the picture's folder, one up", home("Mado Icon") == at("Mado Icon") && matches!(&get("Mado Icon").broken, Broken::Missing(_)), get("Mado Icon"));
    c.is("last used, not by its uninstaller", one.used == Some(133_000_000_000_000_000), one.used);
    c.is("last used, the inner one only", get("Mado Inner").used == Some(133_100_000_000_000_000) && get("Mado Suite").used.is_none(), (get("Mado Inner").used, get("Mado Suite").used));
    c.is("last used, by its shortcut", get("Mado Icon").used == Some(133_200_000_000_000_000), get("Mado Icon").used);
    // The installer's file taken away: Windows can't remove it any more.
    let k = reg::native(&format!(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-18\Products\{}\InstallProperties", packed("{6E1B7C52-0B7B-4C57-9B3B-5A1D0C000001}")), "").unwrap();
    let pack = Key::open(None, &k, R, false).unwrap().values().unwrap().into_iter().find(|v| show(&v.name) == "LocalPackage").map(|v| show(&reg::u16s(&v.data)).trim_end_matches('\0').to_string()).unwrap();
    fs::rename(&pack, pack.clone() + ".away").unwrap();
    c.is("its file is gone", shimatsu_list::all(&t).iter().any(|p| p.name == "Mado Package" && p.broken == Broken::NoPackage), ());
    fs::rename(pack.clone() + ".away", &pack).unwrap();
    // Store apps, made up and registered from a folder.
    match l.iter().find(|p| p.name == "Mado Pocket") {
        None => c.is("made-up Store app is in the list", false, ()),
        Some(p) => {
            let From::Store(_, family) = &p.from else { unreachable!() };
            c.is("Store app: maker, version, folder", p.maker == "Mado Soft" && p.version == "1.4.0.0" && p.role == Role::Own && p.hidden.is_none() && home("Mado Pocket").as_deref() == Some(r"C:\MADOAPPS\MADOPOCKET") && p.day.is_some(), p);
            let z = takes("Mado Pocket");
            c.is("Store app: its folder and its own data, apart", matches!(z, Takes::Counted(a, b) if a.files == 5 && a.bytes >= piece(300_000) && b.bytes >= piece(200_000) && b.bytes < piece(200_000) + 65536), z);
            note(&format!("{family}!App"), 133_400_000_000_000_000);
            let l = shimatsu_list::all(&t);
            let used = l.iter().find(|p| p.name == "Mado Pocket").and_then(|p| p.used);
            c.is("Store app: last used", used == Some(133_400_000_000_000_000), used);
        }
    }
    let h = l.iter().find(|p| p.name == "Mado Helper");
    c.is("a Store app without a place in Start is still listed, like in Settings", h.is_some_and(|h| h.hidden.is_none()), h);
    let e = l.iter().find(|p| matches!(&p.from, From::Store(f, _) if f.starts_with("Microsoft.MicrosoftEdge.Stable")));
    c.is("Edge's helper identity is a part", e.is_some_and(|e| e.hidden == Some(Hidden::Part)), e);
    let shown: Vec<&str> = l.iter().filter(|p| matches!(p.from, From::Store(..)) && p.hidden.is_none()).map(|p| p.name.as_str()).collect();
    c.is("Store apps shown: the same two as in Settings", shown == ["Mado Helper", "Mado Pocket"], shown);
    println!("{} ok, {} WRONG", c.ok, c.bad);
}

/// Sizes of folders put together by chance, against adding up every file the slow way.
fn sizes(count: usize, on: &str) {
    let mut d = Dice(77);
    let mut wrong = 0;
    for i in 0..count {
        let top = format!(r"{on}:\MadoSizes\{i}");
        let (mut want, mut files) = (0, 0);
        let mut dirs = vec![top.clone()];
        for j in 0..d.n(60) {
            let dir = dirs[d.n(dirs.len())].clone();
            if d.n(3) == 0 { let n = format!("{dir}\\{}{j}", d.pick(&["dir ", "窓", "a.b", " x"])); fs::create_dir_all(&n).unwrap(); dirs.push(n); continue; }
            fs::create_dir_all(&dir).unwrap();
            let p = format!("{dir}\\f{j}");
            fs::write(&p, vec![3u8; d.pick(&[0, 1, 700, 4096, 4097, 60_000, 1_000_000])]).unwrap();
            files += 1;
        }
        fs::create_dir_all(&top).unwrap();
        fn add(p: &Path, want: &mut u64) { for e in fs::read_dir(p).unwrap().flatten() { let m = e.metadata().unwrap(); if m.is_dir() { add(&e.path(), want); } else { *want += on_disk(&e.path()).unwrap_or(m.file_size()); } } }
        add(Path::new(&top), &mut want);
        let s = size::count(&w(&top), &[], &GO).unwrap();
        if s.bytes != want || s.files != files || s.shut != 0 { wrong += 1; println!("{top}: {s:?}, should be {want} in {files}"); }
    }
    println!("{count} folders on {on}:, {wrong} WRONG");
}
fn on_disk(p: &Path) -> Option<u64> {
    use windows_sys::Win32::Storage::FileSystem::*;
    let f = fs::File::open(p).ok()?;
    let mut s: FILE_STANDARD_INFO = unsafe { std::mem::zeroed() };
    (unsafe { GetFileInformationByHandleEx(std::os::windows::io::AsRawHandle::as_raw_handle(&f), FileStandardInfo, &mut s as *mut _ as _, size_of::<FILE_STANDARD_INFO>() as u32) } != 0).then_some(s.AllocationSize as u64)
}

fn main() {
    let sandbox = std::env::var("USERNAME").is_ok_and(|u| u == "WDAGUtilityAccount") && Path::new(r"C:\in\agent.ps1").exists();
    if !sandbox { eprintln!("This only runs inside Windows Sandbox."); std::process::exit(9); }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize, d: usize| a.get(i).and_then(|x| x.parse().ok()).unwrap_or(d);
    match a.first().map(|s| s.as_str()).unwrap_or("") {
        "all" => all(),
        "dump" => dump(),
        "make" => make(n(1, 300), n(2, 1) as u64),
        "cases" => cases(),
        "sizes" => sizes(n(1, 200), &a[2]),
        _ => eprintln!("all | dump | make <count> [seed] | cases | sizes <count> <letter>"),
    }
}
