// SPDX-License-Identifier: GPL-3.0-only

//! Tries finding leftovers with made-up programs that leave known things behind. Only inside Windows Sandbox.
//! Every planted thing has an answer written down beforehand; the finder's answer is held against it.
use shimatsu_core::{names::*, World};
use shimatsu_list::find::{self, Found, Group, Kind, Scan, Thing, Who};
use std::{collections::HashSet, fs, path::Path, process::Command, time::Instant};

fn cmd(s: &str) -> String { let o = std::os::windows::process::CommandExt::raw_arg(&mut Command::new("cmd"), format!("/c {s}")).output().unwrap(); String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr) }
fn put(p: &str, text: &str) { fs::create_dir_all(Path::new(p).parent().unwrap()).unwrap(); fs::write(p, text).unwrap(); }
fn reg(key: &str, name: &str, kind: &str, data: &str) {
    let v = if name.is_empty() { "/ve".to_string() } else { format!("/v \"{name}\"") };
    let o = cmd(&format!("reg add \"{key}\" {v} /t {kind} /d \"{}\" /f", data.replace('"', "\\\"")));
    if !o.contains("正常") && !o.to_lowercase().contains("success") { println!("reg add {key} {name}: {}", o.trim()); }
}
fn env(n: &str) -> String { std::env::var(n).unwrap() }
fn today() -> String {
    use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
    let mut s: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut s) };
    format!("{:04}{:02}{:02}", s.wYear, s.wMonth, s.wDay)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Gone { Stays, Partly, Whole }
struct P { id: &'static str, name: &'static str, maker: &'static str, home: String, exes: &'static [&'static str], date: String, me: bool, gone: Gone }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Want { Certain, Probably, Yours, Shared, NotCertain, Absent }

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

fn label(t: &Thing) -> String {
    match t {
        Thing::Path(p) => show(&up(p)),
        Thing::Key(k) => show(&up(k)),
        Thing::Value(k, n) => format!("{}\\@{}", show(&up(k)), show(&up(n))),
        Thing::Service(s) => format!("SERVICE:{}", s.to_uppercase()),
        Thing::Task(s) => format!("TASK:{}", s.to_uppercase()),
    }
}

fn main() {
    // Only reads, and only says how many: no names of this PC.
    if std::env::args().nth(1).as_deref() == Some("old-here") { return old_here(); }
    let sandbox = std::env::var("USERNAME").is_ok_and(|u| u == "WDAGUtilityAccount") && Path::new(r"C:\in\agent.ps1").exists();
    if !sandbox { eprintln!("This only runs inside Windows Sandbox."); std::process::exit(9); }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize, d: u64| args.get(i).and_then(|x| x.parse().ok()).unwrap_or(d);
    match args.first().map(|s| s.as_str()) {
        Some("random") => return random(n(1, 40) as usize, n(2, 1)),
        Some("real") => return real(),
        Some("old") => return old_fresh(n(1, 0) as i64),
        _ => {}
    }
    let (a, l, me) = (env("APPDATA"), env("LOCALAPPDATA"), env("USERPROFILE"));
    let (d, sg, dt, sm, tmp) = (format!(r"{me}\Documents"), format!(r"{me}\Saved Games"), format!(r"{me}\Desktop"), format!(r"{a}\Microsoft\Windows\Start Menu\Programs"), format!(r"{l}\Temp"));
    let pf = r"C:\Program Files";
    let now = today();
    let ps = [
        P { id: "MadoF LanternPaint", name: "Lantern Paint", maker: "Lantern Labs Inc.", home: format!(r"{pf}\Lantern Labs\Lantern Paint"), exes: &["lpaint.exe", "lptray.exe", "lpupdate.exe", "lpsvc.exe"], date: now.clone(), me: false, gone: Gone::Partly },
        P { id: "MadoF LanternPaintPro", name: "Lantern Paint Pro", maker: "Lantern Labs Inc.", home: format!(r"{pf}\Lantern Labs\Lantern Paint Pro"), exes: &["lpaintpro.exe"], date: now.clone(), me: false, gone: Gone::Stays },
        P { id: "MadoF Kiln", name: "Kiln", maker: "Kiln Games", home: r"C:\Kiln".into(), exes: &["kiln.exe"], date: now.clone(), me: false, gone: Gone::Partly },
        P { id: "MadoF KilnQuest", name: "Kiln Quest", maker: "Ember Works", home: r"C:\Kiln\library\Kiln Quest".into(), exes: &["quest.exe"], date: now.clone(), me: false, gone: Gone::Stays },
        P { id: "MadoF MadoNotes", name: "Mado Notes", maker: "Mado", home: format!(r"{l}\Programs\Mado Notes"), exes: &["madonotes.exe"], date: now.clone(), me: true, gone: Gone::Partly },
        P { id: "MadoF MadoNotes2", name: "Mado Notes 2", maker: "Mado", home: format!(r"{pf}\Mado Notes 2"), exes: &["madonotes.exe"], date: now.clone(), me: false, gone: Gone::Stays },
        P { id: "MadoF Kumo", name: "Kumo", maker: "Kumo Labs", home: format!(r"{pf}\Kumo"), exes: &["kumo.exe"], date: "20250101".into(), me: false, gone: Gone::Whole },
        P { id: "MadoF KumoVR", name: "KumoVR", maker: "Kumo Labs", home: format!(r"{pf}\KumoVR"), exes: &["kumovr.exe"], date: now.clone(), me: false, gone: Gone::Stays },
        P { id: "MadoF FudeWriter", name: "Fude Writer", maker: "Fude", home: format!(r"{pf}\Fude Writer"), exes: &["fude.exe"], date: now.clone(), me: false, gone: Gone::Whole },
        P { id: "MadoF HoshiRacer", name: "Hoshi Racer", maker: "Hoshi", home: r"C:\Games\Hoshi Racer".into(), exes: &["hoshiracer.exe"], date: now.clone(), me: false, gone: Gone::Whole },
        P { id: "MadoF Tools", name: "Tools", maker: "Generic Soft", home: format!(r"{pf}\Tools"), exes: &["tool.exe"], date: now.clone(), me: false, gone: Gone::Partly },
    ];
    let hk = |p: &P| format!(r"{}\{UNINSTALL}\{}", if p.me { "HKCU" } else { "HKLM" }, p.id);

    // Away with an earlier run.
    for p in &ps { cmd(&format!("reg delete \"{}\" /f", hk(p))); }
    for k in [r"HKCU\Software\Lantern Labs", r"HKLM\Software\Lantern Labs", r"HKCU\Software\Kumo Labs", r"HKCU\Software\Classes\LanternPaint.Image", r"HKCU\Software\Classes\.lpimg", r"HKLM\Software\Microsoft\Windows\CurrentVersion\App Paths\lpaint.exe"] { cmd(&format!("reg delete \"{k}\" /f")); }
    cmd(r#"reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v LanternPaintTray /f"#);
    cmd(r#"reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" /v LanternPaintTray /f"#);
    cmd(&format!(r#"reg delete "HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache" /v "{pf}\Lantern Labs\Lantern Paint\lpaint.exe.FriendlyAppName" /f"#));
    cmd(r"schtasks /delete /tn \Mado\LanternPaintUpdate /f");
    cmd("sc delete MadoLanternSvc");
    cmd(r#"netsh advfirewall firewall delete rule name="Mado Lantern Paint""#);
    for f in [format!(r"{pf}\Lantern Labs"), r"C:\Kiln".into(), format!(r"{l}\Programs\Mado Notes"), format!(r"{pf}\Mado Notes 2"), format!(r"{pf}\Kumo"), format!(r"{pf}\KumoVR"), format!(r"{pf}\Fude Writer"), r"C:\Games".into(), format!(r"{pf}\Tools"),
        format!(r"{a}\Lantern Labs"), format!(r"{l}\Lantern Labs"), format!(r"{l}\LanternPaint"), format!(r"{d}\Lantern Paint"), format!(r"{d}\Lantern Paint Brushes"), format!(r"{tmp}\Lantern Paint"), format!(r"{sm}\Lantern Paint"),
        format!(r"{a}\Kiln"), format!(r"{a}\Mado Notes"), format!(r"{a}\Kumo"), format!(r"{a}\KumoVR"), format!(r"{l}\Kumo Labs"), format!(r"{d}\Fude Writer"), format!(r"{d}\Fude Writer Drafts"),
        format!(r"{sg}\Hoshi Racer"), format!(r"{d}\My Games\Hoshi Racer"), format!(r"{a}\Hoshi"), format!(r"{l}\Hoshi Racer"), format!(r"{a}\Tools"), format!(r"{a}\Updater"), format!(r"{l}\Cache")] { let _ = fs::remove_dir_all(&f); }
    for f in [format!(r"{dt}\Lantern Paint.lnk"), format!(r"{dt}\Kiln.lnk"), format!(r"{dt}\Kiln Quest.lnk"), format!(r"{l}\CrashDumps\lpaint.exe.4242.dmp")] { let _ = fs::remove_file(&f); }
    if std::env::args().nth(1).as_deref() == Some("clean") { println!("cleaned"); return; }

    // The programs, installed.
    for p in &ps {
        for e in p.exes { put(&format!(r"{}\{e}", p.home), "MZ made up"); }
        put(&format!(r"{}\unins000.exe", p.home), "MZ made up");
        let k = hk(p);
        for (n, v) in [("DisplayName", p.name), ("Publisher", p.maker), ("DisplayVersion", "1.0"), ("InstallLocation", &p.home), ("UninstallString", &format!(r#""{}\unins000.exe""#, p.home)), ("InstallDate", &p.date)] { reg(&k, n, "REG_SZ", v); }
    }
    put(&format!(r"{pf}\Lantern Labs\Lantern Paint\plugins\brush.dll"), "MZ");
    put(&format!(r"{pf}\Tools\My notes.docx"), "my own notes");
    put(&format!(r"{l}\Programs\Mado Notes\notes.cache"), "cache");

    // What they leave behind.
    let lp = format!(r"{pf}\Lantern Labs\Lantern Paint");
    put(&format!(r"{a}\Lantern Labs\Lantern Paint\settings.ini"), &format!("[Main]\r\nInstallDir={lp}\r\nTheme=dark\r\n"));
    put(&format!(r"{a}\Lantern Labs\Lantern Paint\window.json"), r#"{"x":10,"y":20}"#);
    put(&format!(r"{a}\Lantern Labs\Lantern Paint Pro\settings.ini"), &format!("[Main]\r\nInstallDir={pf}\\Lantern Labs\\Lantern Paint Pro\r\n"));
    put(&format!(r"{a}\Lantern Labs\Shared\license.dat"), "shared by both");
    put(&format!(r"{l}\Lantern Labs\Lantern Paint\Cache\a.tmp"), "x");
    put(&format!(r"{l}\Lantern Labs\Lantern Paint\Cache\b.tmp"), "y");
    put(&format!(r"{l}\LanternPaint\logs\run.log"), &format!("12:00 {lp}\\lpaint.exe started\r\n"));
    put(&format!(r"{d}\Lantern Paint\prefs.ini"), &format!("[Paths]\r\nProgram={lp}\r\n"));
    put(&format!(r"{d}\Lantern Paint\drawing.png"), "PNG mine");
    put(&format!(r"{d}\Lantern Paint\notes.txt"), "my notes");
    put(&format!(r"{d}\Lantern Paint Brushes\set.ini"), "[x]");
    put(&format!(r"{tmp}\Lantern Paint\x.tmp"), "t");
    put(&format!(r"{l}\CrashDumps\lpaint.exe.4242.dmp"), "MDMP");
    reg(r"HKCU\Software\Lantern Labs\Lantern Paint", "InstallDir", "REG_SZ", &lp);
    reg(r"HKCU\Software\Lantern Labs\Lantern Paint\Recent", "File1", "REG_SZ", &format!(r"{d}\Lantern Paint\drawing.png"));
    reg(r"HKCU\Software\Lantern Labs\Lantern Paint Pro", "InstallDir", "REG_SZ", &format!(r"{pf}\Lantern Labs\Lantern Paint Pro"));
    reg(r"HKLM\Software\Lantern Labs\Lantern Paint", "Theme", "REG_SZ", "dark");
    reg(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "LanternPaintTray", "REG_SZ", &format!(r#""{lp}\lptray.exe" /min"#));
    reg(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run", "LanternPaintTray", "REG_BINARY", "020000000000000000000000");
    reg(r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache", &format!(r"{lp}\lpaint.exe.FriendlyAppName"), "REG_SZ", "Lantern Paint");
    reg(r"HKLM\Software\Microsoft\Windows\CurrentVersion\App Paths\lpaint.exe", "", "REG_SZ", &format!(r"{lp}\lpaint.exe"));
    reg(r"HKCU\Software\Classes\LanternPaint.Image\shell\open\command", "", "REG_SZ", &format!(r#""{lp}\lpaint.exe" "%1""#));
    reg(r"HKCU\Software\Classes\.lpimg\OpenWithProgids", "LanternPaint.Image", "REG_NONE", "");
    reg(r"HKCU\Software\Classes\.lpimg", "", "REG_SZ", "LanternPaint.Image");
    println!("task: {}", cmd(&format!(r#"schtasks /create /tn \Mado\LanternPaintUpdate /tr "\"{lp}\lpupdate.exe\" /check" /sc daily /st 03:00 /f"#)).trim());
    println!("service: {}", cmd(&format!(r#"sc create MadoLanternSvc binPath= "\"{lp}\lpsvc.exe\"" start= demand"#)).trim());
    println!("firewall: {}", cmd(&format!(r#"netsh advfirewall firewall add rule name="Mado Lantern Paint" dir=in action=allow program="{lp}\lpaint.exe""#)).trim());
    put(&format!(r"{a}\Kiln\config.json"), r#"{"exe":"C:\\Kiln\\kiln.exe","library":"C:\\Kiln\\library"}"#);
    put(&format!(r"{a}\Mado Notes\settings.json"), r#"{"font":"Meiryo"}"#);
    put(&format!(r"{a}\Mado Notes\notes.db"), "db");
    put(&format!(r"{a}\Kumo\settings.json"), r#"{"zoom":2}"#);
    put(&format!(r"{a}\KumoVR\vr.json"), r#"{"ipd":63}"#);
    put(&format!(r"{l}\Kumo Labs\KumoVR\cache\c.tmp"), "c");
    reg(r"HKCU\Software\Kumo Labs\Kumo", "Zoom", "REG_DWORD", "2");
    reg(r"HKCU\Software\Kumo Labs\KumoVR", "Ipd", "REG_DWORD", "63");
    put(&format!(r"{d}\Fude Writer\fude.ini"), &format!("[Fude]\r\nHome={pf}\\Fude Writer\r\n"));
    put(&format!(r"{d}\Fude Writer\writer-settings.json"), r#"{"font":"Mincho"}"#);
    put(&format!(r"{d}\Fude Writer Drafts\chapter1.docx"), "my book");
    put(&format!(r"{sg}\Hoshi Racer\slot1.sav"), "save");
    put(&format!(r"{sg}\Hoshi Racer\options.ini"), "[Video]\r\nW=1920\r\n");
    put(&format!(r"{d}\My Games\Hoshi Racer\screenshots\shot1.png"), "PNG");
    put(&format!(r"{d}\My Games\Hoshi Racer\config.cfg"), "fov 90");
    put(&format!(r"{a}\Hoshi\Hoshi Racer\saves\race.sav"), "save");
    put(&format!(r"{a}\Hoshi\Hoshi Racer\profile.json"), r#"{"game":"C:\\Games\\Hoshi Racer\\hoshiracer.exe"}"#);
    put(&format!(r"{l}\Hoshi Racer\shadercache\s.bin"), "bin");
    put(&format!(r"{a}\Tools\x.ini"), "[x]");
    put(&format!(r"{a}\Updater\u.ini"), "[u]");
    put(&format!(r"{l}\Cache\c.tmp"), "c");
    let links = [(format!(r"{dt}\Lantern Paint.lnk"), format!(r"{lp}\lpaint.exe")), (format!(r"{sm}\Lantern Paint\Lantern Paint.lnk"), format!(r"{lp}\lpaint.exe")), (format!(r"{sm}\Lantern Paint\Uninstall Lantern Paint.lnk"), format!(r"{lp}\unins000.exe")),
        (format!(r"{dt}\Kiln.lnk"), r"C:\Kiln\kiln.exe".into()), (format!(r"{dt}\Kiln Quest.lnk"), r"C:\Kiln\library\Kiln Quest\quest.exe".into())];
    let mut script = String::from("$w = New-Object -ComObject WScript.Shell\r\n");
    for (at, to) in &links { fs::create_dir_all(Path::new(at).parent().unwrap()).unwrap(); script += &format!("$s = $w.CreateShortcut('{at}'); $s.TargetPath = '{to}'; $s.Save()\r\n"); }
    put(r"C:\findlinks.ps1", &script);
    print!("{}", cmd(r"powershell -NoProfile -ExecutionPolicy Bypass -File C:\findlinks.ps1"));

    // While they're installed: who they are.
    let t = World::here().unwrap();
    let list = shimatsu_list::all(&t);
    let whos: Vec<Who> = ps.iter().map(|p| Who::of(list.iter().find(|x| x.name == p.name).unwrap_or_else(|| panic!("{} isn't in the list", p.name)))).collect();
    for (p, w) in ps.iter().zip(&whos) { println!("{}: names {:?}, makers {:?}, homes {}, exes {:?}", p.name, w.names, w.makers, w.homes.len(), w.exes); }

    // Their uninstallers ran: the entry is gone, the folder all or partly.
    for p in &ps {
        if p.gone == Gone::Stays { continue; }
        cmd(&format!("reg delete \"{}\" /f", hk(p)));
        for e in p.exes { let _ = fs::remove_file(format!(r"{}\{e}", p.home)); }
        let _ = fs::remove_file(format!(r"{}\unins000.exe", p.home));
        if p.gone == Gone::Whole { let _ = fs::remove_dir_all(&p.home); }
    }
    let _ = fs::remove_dir(r"C:\Games");

    let t = World::here().unwrap();
    let list = shimatsu_list::all(&t);
    let a0 = Instant::now();
    let scan = Scan::new(&t);
    println!("scan: {:?}: {} folders, {} keys, {} entries naming files, {} shortcuts, {} tasks, {} services, {} crash notes", a0.elapsed(), scan.dirs.len(), scan.keys.len(), scan.refs.len(), scan.links.len(), scan.tasks.len(), scan.services.len(), scan.dumps.len());

    let up_ = |s: &str| s.to_uppercase();
    let (au, lu, du, sgu, dtu, smu, tu) = (up_(&a), up_(&l), up_(&d), up_(&sg), up_(&dt), up_(&sm), up_(&tmp));
    let lpu = up_(&lp);
    use Want::*;
    let want: Vec<(&str, String, Want)> = vec![
        ("MadoF LanternPaint", lpu.clone(), Certain),
        ("MadoF LanternPaint", format!(r"{lpu} PRO"), Absent),
        ("MadoF LanternPaint", format!(r"{au}\LANTERN LABS\LANTERN PAINT"), Certain),
        ("MadoF LanternPaint", format!(r"{au}\LANTERN LABS\LANTERN PAINT PRO"), Absent),
        ("MadoF LanternPaint", format!(r"{au}\LANTERN LABS\SHARED"), Absent),
        ("MadoF LanternPaint", format!(r"{lu}\LANTERN LABS\LANTERN PAINT"), Probably),
        ("MadoF LanternPaint", format!(r"{lu}\LANTERNPAINT"), Certain),
        ("MadoF LanternPaint", format!(r"{du}\LANTERN PAINT\PREFS.INI"), Certain),
        ("MadoF LanternPaint", format!(r"{du}\LANTERN PAINT"), Yours),
        ("MadoF LanternPaint", format!(r"{du}\LANTERN PAINT BRUSHES"), Absent),
        ("MadoF LanternPaint", format!(r"\REGISTRY\USER\{}\SOFTWARE\LANTERN LABS\LANTERN PAINT", t.sid.to_uppercase()), Certain),
        ("MadoF LanternPaint", r"\SOFTWARE\LANTERN LABS\LANTERN PAINT PRO".into(), Absent),
        ("MadoF LanternPaint", r"\REGISTRY\MACHINE\SOFTWARE\LANTERN LABS\LANTERN PAINT".into(), Probably),
        ("MadoF LanternPaint", r"\RUN\@LANTERNPAINTTRAY".into(), Certain),
        ("MadoF LanternPaint", r"\STARTUPAPPROVED\RUN\@LANTERNPAINTTRAY".into(), Certain),
        ("MadoF LanternPaint", format!(r"{dtu}\LANTERN PAINT.LNK"), Certain),
        ("MadoF LanternPaint", format!(r"{smu}\LANTERN PAINT"), Certain),
        ("MadoF LanternPaint", format!(r"{lu}\CRASHDUMPS\LPAINT.EXE.4242.DMP"), Certain),
        ("MadoF LanternPaint", r"TASK:\MADO\LANTERNPAINTUPDATE".into(), Certain),
        ("MadoF LanternPaint", "SERVICE:MADOLANTERNSVC".into(), Certain),
        ("MadoF LanternPaint", r"\FIREWALLRULES\@".into(), Certain),
        ("MadoF LanternPaint", format!(r"\MUICACHE\@{lpu}\LPAINT.EXE"), Certain),
        ("MadoF LanternPaint", r"\APP PATHS\LPAINT.EXE".into(), Certain),
        ("MadoF LanternPaint", r"_CLASSES\LANTERNPAINT.IMAGE".into(), Certain),
        ("MadoF LanternPaint", r"_CLASSES\.LPIMG\OPENWITHPROGIDS\@LANTERNPAINT.IMAGE".into(), Certain),
        ("MadoF LanternPaint", r"_CLASSES\.LPIMG\@".into(), Certain),
        ("MadoF LanternPaint", format!(r"{tu}\LANTERN PAINT"), NotCertain),
        ("MadoF LanternPaintPro", format!(r"{lpu} PRO"), Certain),
        ("MadoF LanternPaintPro", format!(r"{au}\LANTERN LABS\LANTERN PAINT PRO"), Certain),
        ("MadoF LanternPaintPro", r"\SOFTWARE\LANTERN LABS\LANTERN PAINT PRO".into(), Certain),
        ("MadoF LanternPaintPro", r"UNINSTALL\MADOF LANTERNPAINTPRO".into(), Certain),
        ("MadoF Kiln", r"C:\KILN".into(), Shared),
        ("MadoF Kiln", r"C:\KILN\LIBRARY\KILN QUEST".into(), Absent),
        ("MadoF Kiln", format!(r"{au}\KILN"), Certain),
        ("MadoF Kiln", format!(r"{dtu}\KILN.LNK"), Certain),
        ("MadoF Kiln", format!(r"{dtu}\KILN QUEST.LNK"), Absent),
        ("MadoF KilnQuest", r"C:\KILN\LIBRARY\KILN QUEST".into(), Certain),
        ("MadoF KilnQuest", format!(r"{dtu}\KILN QUEST.LNK"), Certain),
        ("MadoF KilnQuest", r"UNINSTALL\MADOF KILNQUEST".into(), Certain),
        ("MadoF MadoNotes", format!(r"{lu}\PROGRAMS\MADO NOTES"), Certain),
        ("MadoF MadoNotes", format!(r"{au}\MADO NOTES"), Shared),
        ("MadoF MadoNotes2", format!(r"{pf}\MADO NOTES 2").to_uppercase(), Certain),
        ("MadoF MadoNotes2", r"UNINSTALL\MADOF MADONOTES2".into(), Certain),
        ("MadoF MadoNotes2", format!(r"{au}\MADO NOTES"), NotCertain),
        ("MadoF MadoNotes2", format!(r"{lu}\PROGRAMS\MADO NOTES"), NotCertain),
        ("MadoF Kumo", format!(r"{au}\KUMO"), Probably),
        ("MadoF Kumo", format!(r"{au}\KUMOVR"), Absent),
        ("MadoF Kumo", format!(r"{lu}\KUMO LABS\KUMOVR"), Absent),
        ("MadoF Kumo", r"\SOFTWARE\KUMO LABS\KUMO".into(), Probably),
        ("MadoF Kumo", r"\SOFTWARE\KUMO LABS\KUMOVR".into(), Absent),
        ("MadoF KumoVR", format!(r"{pf}\KUMOVR").to_uppercase(), Certain),
        ("MadoF KumoVR", r"UNINSTALL\MADOF KUMOVR".into(), Certain),
        ("MadoF KumoVR", format!(r"{au}\KUMOVR"), NotCertain),
        ("MadoF KumoVR", format!(r"{lu}\KUMO LABS\KUMOVR"), NotCertain),
        ("MadoF KumoVR", r"\SOFTWARE\KUMO LABS\KUMOVR".into(), NotCertain),
        ("MadoF KumoVR", format!(r"{au}\KUMO"), Absent),
        ("MadoF KumoVR", r"\SOFTWARE\KUMO LABS\KUMO".into(), Absent),
        ("MadoF FudeWriter", format!(r"{du}\FUDE WRITER"), Certain),
        ("MadoF FudeWriter", format!(r"{du}\FUDE WRITER DRAFTS"), Absent),
        ("MadoF HoshiRacer", format!(r"{sgu}\HOSHI RACER"), Yours),
        ("MadoF HoshiRacer", format!(r"{sgu}\HOSHI RACER\OPTIONS.INI"), Probably),
        ("MadoF HoshiRacer", format!(r"{du}\MY GAMES\HOSHI RACER"), Yours),
        ("MadoF HoshiRacer", format!(r"{du}\MY GAMES\HOSHI RACER\CONFIG.CFG"), Probably),
        ("MadoF HoshiRacer", format!(r"{au}\HOSHI\HOSHI RACER"), Yours),
        ("MadoF HoshiRacer", format!(r"{lu}\HOSHI RACER"), Probably),
        ("MadoF Tools", format!(r"{pf}\TOOLS").to_uppercase(), Certain),
        ("MadoF Tools", format!(r"{au}\TOOLS"), Absent),
    ];
    let personal: Vec<String> = [format!(r"{d}\Lantern Paint\drawing.png"), format!(r"{d}\Lantern Paint\notes.txt"), format!(r"{sg}\Hoshi Racer\slot1.sav"), format!(r"{d}\My Games\Hoshi Racer\screenshots\shot1.png"),
        format!(r"{a}\Hoshi\Hoshi Racer\saves\race.sav"), format!(r"{d}\Fude Writer Drafts\chapter1.docx"), format!(r"{pf}\Tools\My notes.docx")].iter().map(|s| s.to_uppercase()).collect();

    let (mut wrong_certain, mut mine_settings, mine_ticked, mut absent_found, mut other, mut missed, mut total) = (0, 0, 0, 0, 0, 0, 0);
    let mut mine_ticked = mine_ticked;
    let a1 = Instant::now();
    for (p, who) in ps.iter().zip(&whos) {
        let others: Vec<Who> = list.iter().filter(|x| !x.keys.iter().any(|k| show(k).to_uppercase().ends_with(&format!("\\{}", p.id.to_uppercase())))).map(Who::light).collect();
        let found: Vec<Found> = find::find(who, &others, &scan, &t);
        println!("\n== {} ({:?}): {} found", p.name, p.gone, found.len());
        let mine: Vec<&(&str, String, Want)> = want.iter().filter(|w| w.0 == p.id).collect();
        let mut hit = vec![false; mine.len()];
        for f in &found {
            total += 1;
            let lb = label(&f.thing);
            let best = mine.iter().enumerate().filter(|(_, w)| lb.contains(w.1.as_str())).max_by_key(|(_, w)| w.1.len());
            let verdict = match best {
                None => { if f.group == Group::Certain { wrong_certain += 1; "WRONG: certain, but not planted" } else { "extra" } }
                Some((i, w)) => {
                    hit[i] = true;
                    match (w.2, f.group) {
                        (Absent, g) => { absent_found += 1; if g == Group::Certain { wrong_certain += 1; } "WRONG: should not be found" }
                        (Certain, Group::Certain) | (Probably, Group::Probably) | (Yours, Group::Yours) | (Shared, Group::Shared) => "ok",
                        (NotCertain, g) if g != Group::Certain => "ok",
                        (_, Group::Certain) => { wrong_certain += 1; "WRONG: certain" }
                        _ => { other += 1; "DIFFERENT" }
                    }
                }
            };
            if let Thing::Path(pp) = &f.thing {
                let pu = show(&up(pp));
                let inside = personal.iter().filter(|x| **x == pu || x.starts_with(&format!("{pu}\\"))).count();
                if inside > 0 && f.kind == Kind::Settings { mine_settings += 1; println!("  WRONG: holds your own files and is called settings"); }
                if inside > 0 && f.ticked { mine_ticked += 1; println!("  WRONG: holds your own files and is ticked"); }
            }
            println!("  [{verdict}] {:?} {:?}{} {} | {}", f.group, f.kind, if f.ticked { " ticked" } else { "" }, lb, f.says);
        }
        for (i, w) in mine.iter().enumerate() {
            if !hit[i] && w.2 != Absent && w.2 != NotCertain { missed += 1; println!("  MISSED: {} should be {:?}", w.1, w.2); }
        }
    }
    println!("\nfinding for {} programs: {:?}", ps.len(), a1.elapsed());
    println!("{total} found. Wrong under Certain: {wrong_certain}. Your own files called settings: {mine_settings}. Your own files ticked: {mine_ticked}. Found but should not be: {absent_found}. Other group than planned: {other}. Missed: {missed}.");

    // The same, long afterwards: nobody knows any more what was installed, only what still points there.
    println!("\n== Old leftovers");
    let a2 = Instant::now();
    let old = find::old::find(&list, &scan, &t, &[], find::old::QUIET, &Default::default());
    println!("{:?}", a2.elapsed());
    let gone: Vec<&P> = ps.iter().filter(|p| p.gone != Gone::Stays).collect();
    let theirs: Vec<&(&str, String, Want)> = want.iter().filter(|w| w.2 != Absent && gone.iter().any(|p| p.id == w.0)).collect();
    let living: Vec<String> = want.iter().filter(|w| !gone.iter().any(|p| p.id == w.0) && matches!(w.2, Certain | NotCertain) && !theirs.iter().any(|x| x.1 == w.1)).map(|w| w.1.clone()).collect();
    let (mut bad, mut n, mut extra) = (0, 0, 0);
    let mut hit = vec![false; theirs.len()];
    for o in &old {
        println!("-- {}: names {:?}, makers {:?}, homes {:?}", o.who.name, o.who.names, o.who.makers, o.who.homes.iter().map(|h| show(h)).collect::<Vec<_>>());
        for f in &o.found {
            n += 1;
            let lb = label(&f.thing);
            let best = theirs.iter().enumerate().filter(|(_, w)| lb.contains(w.1.as_str())).max_by_key(|(_, w)| w.1.len());
            let mut v = if let Some((i, _)) = best { hit[i] = true; "ok" } else { extra += 1; "extra" };
            if living.iter().any(|l| lb.ends_with(l.as_str())) { bad += 1; v = "WRONG: a living program's"; }
            if f.ticked || f.group == Group::Certain { bad += 1; v = "WRONG: ticked or certain"; }
            println!("  [{v}] {:?} {:?} {lb} | {}", f.group, f.kind, f.says);
        }
    }
    for (i, w) in theirs.iter().enumerate() { if !hit[i] { println!("  not seen: {} {}", w.0, w.1); } }
    println!("Old: {n} found, {extra} extra, {} of {} planted seen. WRONG: {bad}.", hit.iter().filter(|h| **h).count(), hit.len());
}

/// A PC nobody installed anything on: nothing old may be found, however new its folders are.
fn old_fresh(quiet: i64) {
    let t = World::here().unwrap();
    let list = shimatsu_list::all(&t);
    let old = find::old::find(&list, &Scan::new(&t), &t, &[], quiet, &Default::default());
    for o in &old { println!("-- {} {:?}", o.who.name, o.who.homes.iter().map(|h| show(h)).collect::<Vec<_>>()); for f in &o.found { println!("  {} | {}", label(&f.thing), f.says); } }
    println!("{} found on this PC.", old.iter().map(|o| o.found.len()).sum::<usize>());
}
fn old_here() {
    let t = World::here().unwrap();
    let list = shimatsu_list::all(&t);
    let a = Instant::now();
    let scan = Scan::new(&t);
    let b = Instant::now();
    let old = find::old::find(&list, &scan, &t, &[], find::old::QUIET, &Default::default());
    println!("{} programs, scan {:?}, old {:?}", list.len(), b - a, b.elapsed());
    let lone = |o: &find::old::Old| show(&o.who.id) == "old folders";
    println!("gone programs: {}, things: {}; folders nobody claims: {}", old.iter().filter(|o| !lone(o)).count(), old.iter().filter(|o| !lone(o)).map(|o| o.found.len()).sum::<usize>(), old.iter().filter(|o| lone(o)).map(|o| o.found.len()).sum::<usize>());
    let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
    for f in old.iter().flat_map(|o| &o.found) { *kinds.entry(format!("{:?}", f.kind)).or_default() += 1; }
    let mut places: std::collections::BTreeMap<String, (usize, usize, u64)> = Default::default();
    for f in old.iter().filter(|o| lone(o)).flat_map(|o| &o.found) { let p = f.says.split("folder in ").nth(1).and_then(|s| s.split(" was").next()).unwrap_or("?").to_string(); let e = places.entry(p).or_default(); e.0 += 1; e.1 += (f.files == 0) as usize; e.2 += f.bytes; }
    println!("folders nobody claims, by place (how many, empty, bytes): {places:?}");
    println!("{kinds:?}, ticked {}", old.iter().flat_map(|o| &o.found).filter(|f| f.ticked).count());
}

struct Dice(u64);
impl Dice {
    fn n(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0.wrapping_mul(0x2545F4914F6CDD1D) >> 33) as usize % n }
    fn pick<T: Copy>(&mut self, v: &[T]) -> T { v[self.n(v.len())] }
    fn yes(&mut self, percent: usize) -> bool { self.n(100) < percent }
}

const WORDS: [&str; 10] = ["Kaze", "Kaze Pro", "Mori", "Mori 2", "Sora", "SoraVR", "Umi", "Hana Studio", "Tsuki", "Tsuki 3"];
const MAKERS: [&str; 4] = ["Aoi Soft", "Hikari Inc.", "Nagi Labs", "Mado Works"];

/// Made-up programs put together by chance, with names that clash on purpose, folders they share, and your own files among theirs.
/// Every file and key remembers whose it is, and the finder's answers are held against that.
fn random(count: usize, seed: u64) {
    // Windows drops a dot at the end of a folder's name: "Hikari Inc." is "Hikari Inc" on the disk.
    let disk = |p: &str| p.to_uppercase().replace(".\\", "\\");
    let mut dice = Dice(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
    let (a, l, me) = (env("APPDATA"), env("LOCALAPPDATA"), env("USERPROFILE"));
    let places = [a.clone(), l.clone(), format!(r"{me}\AppData\LocalLow"), r"C:\ProgramData".into(), format!(r"{me}\Documents"), format!(r"{me}\Saved Games"), format!(r"{l}\Temp")];
    let pf = r"C:\Program Files";
    // Away with an earlier run.
    let o = cmd(&format!(r"reg query HKLM\{UNINSTALL}"));
    for k in o.lines().filter(|k| k.contains("MadoR2 ")) { cmd(&format!("reg delete \"{}\" /f", k.trim())); }
    for w in WORDS.iter().chain(MAKERS.iter()) {
        cmd(&format!(r#"reg delete "HKCU\Software\{w}" /f"#));
        for p in places.iter().chain([pf.to_string(), r"C:\RGames".into(), format!(r"{l}\Programs")].iter()) { let _ = fs::remove_dir_all(format!(r"{p}\{w}")); }
    }
    let _ = fs::remove_dir_all(r"C:\RGames");
    let o = cmd(r"reg query HKCU\Software\Microsoft\Windows\CurrentVersion\Run");
    for v in o.lines().filter_map(|x| x.trim().split_whitespace().next()).filter(|v| v.starts_with("R2Tray")) { cmd(&format!(r#"reg delete HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v {v} /f"#)); }

    struct R { id: String, name: String, maker: String, home: String, exe: String, stays: bool }
    let mut rs: Vec<R> = vec![];
    let mut homes = HashSet::new();
    for i in 0..count {
        let (name, maker) = (dice.pick(&WORDS).to_string(), dice.pick(&MAKERS).to_string());
        let mut home = match dice.n(4) { 0 => format!(r"{pf}\{maker}\{name}"), 1 => format!(r"{pf}\{name}"), 2 => format!(r"C:\RGames\{name}"), _ => format!(r"{l}\Programs\{name}") };
        // Two programs never live in the same folder. The second gets a number, which still reads as the same name.
        if !homes.insert(home.to_uppercase()) { home = format!("{home} {i}"); homes.insert(home.to_uppercase()); }
        let exe = format!("{}{i}.exe", name.to_lowercase().replace(' ', ""));
        put(&format!(r"{home}\{exe}"), "MZ");
        put(&format!(r"{home}\unins000.exe"), "MZ");
        let id = format!("MadoR2 {i}");
        let k = format!(r"HKLM\{UNINSTALL}\{id}");
        for (n, v) in [("DisplayName", name.as_str()), ("Publisher", &maker), ("DisplayVersion", "1.0"), ("InstallLocation", &home), ("UninstallString", &format!(r#""{home}\unins000.exe""#)), ("InstallDate", if dice.yes(50) { "20250101" } else { "20200101" })] { reg(&k, n, "REG_SZ", v); }
        rs.push(R { id, name, maker, home, exe, stays: dice.yes(50) });
    }
    // Leftovers. `files`: path, whose, yours. `keys`: the part after HKCU, whose.
    let mut files: Vec<(String, usize, bool)> = vec![];
    let mut keys: Vec<(String, usize)> = vec![];
    for (i, r) in rs.iter().enumerate() {
        for _ in 0..dice.n(5) {
            let place = &places[dice.n(places.len())];
            let dir = if dice.yes(50) { format!(r"{place}\{}\{}", r.maker, r.name) } else { format!(r"{place}\{}", r.name) };
            let f = format!(r"{dir}\{}", dice.pick(&["settings.ini", "config.json", "user-settings.xml", "prefs.cfg", "state.dat"]));
            let points = dice.yes(50);
            put(&f, &if points { format!("[x]\r\nHome={}\r\n", r.home) } else { format!("[x]\r\nN={i}\r\n") });
            files.push((disk(&f), i, false));
            if dice.yes(40) { let c = format!(r"{dir}\cache\c{i}.tmp"); put(&c, "c"); files.push((disk(&c), i, false)); }
            if dice.yes(30) { let c = format!(r"{dir}\logs\run{i}.log"); put(&c, &if dice.yes(50) { format!("{}\\{} started", r.home, r.exe) } else { "started".into() }); files.push((disk(&c), i, false)); }
            if dice.yes(25) { let y = format!(r"{dir}\{}", dice.pick(&[r"saves\slot1.sav", "My letter.docx", r"projects\scene.blend", r"drawings\cat.png", "notes.pdf"])); put(&y, "mine"); files.push((disk(&y), i, true)); }
        }
        for _ in 0..dice.n(3) {
            let k = if dice.yes(50) { format!(r"Software\{}\{}", r.maker, r.name) } else { format!(r"Software\{}", r.name) };
            let points = dice.yes(50);
            reg(&format!(r"HKCU\{k}"), &format!("V{i}"), "REG_SZ", &if points { format!(r"{}\{}", r.home, r.exe) } else { format!("n{i}") });
            keys.push((k.to_uppercase(), i));
        }
        if dice.yes(40) { reg(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", &format!("R2Tray{i}"), "REG_SZ", &format!(r#""{}\{}" /tray"#, r.home, r.exe)); }
    }
    let t = World::here().unwrap();
    let list = shimatsu_list::all(&t);
    let of = |r: &R| list.iter().find(|p| p.keys.iter().any(|k| show(k).ends_with(&format!("\\{}", r.id)))).unwrap_or_else(|| panic!("{} isn't listed", r.id));
    let whos: Vec<Who> = rs.iter().map(|r| Who::of(of(r))).collect();
    for r in rs.iter().filter(|r| !r.stays) {
        cmd(&format!(r#"reg delete "HKLM\{UNINSTALL}\{}" /f"#, r.id));
        let _ = fs::remove_dir_all(&r.home);
    }
    let t = World::here().unwrap();
    let list = shimatsu_list::all(&t);
    let scan = Scan::new(&t);
    let (mut wrong, mut yours_settings, mut yours_ticked, mut shared_ok, mut certain, mut probably, mut missed, mut total) = (0, 0, 0, 0, 0, 0, 0, 0);
    for (i, (r, who)) in rs.iter().zip(&whos).enumerate() {
        let others: Vec<Who> = list.iter().filter(|p| !p.keys.iter().any(|k| show(k).ends_with(&format!("\\{}", r.id)))).map(Who::light).collect();
        let found = find::find(who, &others, &scan, &t);
        let mut hit: HashSet<usize> = HashSet::new();
        for f in &found {
            total += 1;
            let lb = label(&f.thing);
            let mut bad = vec![];
            match &f.thing {
                Thing::Path(_) => {
                    let inside: Vec<usize> = files.iter().enumerate().filter(|(_, x)| x.0 == lb || x.0.starts_with(&format!("{lb}\\"))).map(|(j, _)| j).collect();
                    for &j in &inside { if files[j].1 == i { hit.insert(j); } }
                    let theirs = inside.iter().any(|&j| files[j].1 != i && rs[files[j].1].stays);
                    let mine = inside.iter().any(|&j| files[j].1 == i);
                    let yours = inside.iter().any(|&j| files[j].2);
                    let home = lb == r.home.to_uppercase() || lb.starts_with(&format!("{}\\", r.home.to_uppercase()));
                    let run = lb.ends_with(".LNK");
                    if f.group == Group::Certain && theirs { bad.push("certain, but another installed program's files are in it"); }
                    if f.group == Group::Certain && !mine && !home && !run { bad.push("certain, but nothing of this program is in it"); }
                    if yours && f.kind == Kind::Settings { bad.push("your own files called settings"); yours_settings += 1; }
                    if yours && f.ticked { bad.push("your own files ticked"); yours_ticked += 1; }
                    if theirs && f.group == Group::Shared { shared_ok += 1; }
                }
                Thing::Key(k) => {
                    let ku = show(&up(k));
                    let rest = ku.split_once(&format!("\\REGISTRY\\USER\\{}\\", t.sid.to_uppercase())).map_or(String::new(), |z| z.1.to_string());
                    let inside: Vec<usize> = keys.iter().enumerate().filter(|(_, x)| !rest.is_empty() && (x.0 == rest || x.0.starts_with(&format!("{rest}\\")))).map(|(j, _)| j).collect();
                    let theirs = inside.iter().any(|&j| keys[j].1 != i && rs[keys[j].1].stays);
                    for &j in &inside { if keys[j].1 == i { hit.insert(10_000 + j); } }
                    if f.group == Group::Certain && (theirs || !inside.iter().any(|&j| keys[j].1 == i)) && !ku.contains("\\UNINSTALL\\") { bad.push("certain key that isn't only this program's"); }
                }
                Thing::Value(_, v) => { if f.group == Group::Certain && show(v).starts_with("R2Tray") && show(v) != format!("R2Tray{i}") { bad.push("another program's startup entry"); } }
                _ => {}
            }
            match f.group { Group::Certain => certain += 1, Group::Probably => probably += 1, _ => {} }
            if !bad.is_empty() { wrong += 1; println!("WRONG for {} {} ({}, {}): {:?} {:?} {lb} | {} | {}", r.id, r.name, r.maker, if r.stays { "installed" } else { "removed" }, f.group, f.kind, bad.join("; "), f.says); }
        }
        // What points at its folder must be found, unless it's in a folder another installed program shares.
        for (j, x) in files.iter().enumerate() {
            if x.1 != i || x.2 || hit.contains(&j) { continue; }
            let text = fs::read_to_string(&x.0).unwrap_or_default().to_uppercase();
            if text.contains(&format!("{}\r", r.home.to_uppercase())) || text.contains(&format!("{}\\", r.home.to_uppercase())) {
                let dir = Path::new(&x.0).parent().unwrap().to_string_lossy().to_string();
                let shared = files.iter().any(|y| y.1 != i && y.0.starts_with(&format!("{}\\", dir.trim_end_matches(r"\CACHE").trim_end_matches(r"\LOGS"))));
                if !shared { missed += 1; println!("MISSED for {} {}: {}", r.id, r.name, x.0); }
            }
        }
    }
    println!("{count} programs, seed {seed}: {total} found ({certain} certain, {probably} probably). Wrong: {wrong}. Your own files called settings: {yours_settings}. Your own files ticked: {yours_ticked}. Shared folders kept back: {shared_ok}. Missed: {missed}.");
}

/// The finder for every program in the sandbox that isn't made up, to read through by eye.
fn real() {
    let t = World::here().unwrap();
    let list = shimatsu_list::all(&t);
    let scan = Scan::new(&t);
    for p in list.iter().filter(|p| !p.name.starts_with("Mado") && p.hidden.is_none()) {
        let others: Vec<Who> = list.iter().filter(|x| !std::ptr::eq(*x, p)).map(Who::light).collect();
        let found = find::find(&Who::of(p), &others, &scan, &t);
        println!("\n== {} ({:?}, {}): {} found", p.name, p.role, p.maker, found.len());
        for f in &found { println!("  {:?} {:?}{} {} | {}", f.group, f.kind, if f.ticked { " ticked" } else { "" }, label(&f.thing), f.says); }
    }
}
