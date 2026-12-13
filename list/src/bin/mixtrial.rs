// SPDX-License-Identifier: GPL-3.0-only

//! What the reviewers said the finder would get wrong, with made-up programs. Inside Windows Sandbox only.
//! Also runs against the finder from before the review: there these lines say HOLE.
use shimatsu_core::{names::*, World};
use shimatsu_list::{find::{self, Found, Scan, Thing, Who}, watch::{self, Record}};
use std::{fs, path::Path, process::Command, sync::atomic::{AtomicU32, Ordering::SeqCst}};

static HOLES: AtomicU32 = AtomicU32::new(0);
fn is(id: &str, ok: bool, what: &str, got: impl std::fmt::Debug) { if !ok { HOLES.fetch_add(1, SeqCst); } println!("{} {id:<4} {what}{}", if ok { "ok  " } else { "HOLE" }, if ok { String::new() } else { format!(" ({got:?})") }); }
fn cmd(s: &str) -> String { let o = std::os::windows::process::CommandExt::raw_arg(&mut Command::new("cmd"), format!("/c {s}")).output().unwrap(); String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr) }
fn put(p: &str, text: &str) { fs::create_dir_all(Path::new(p).parent().unwrap()).unwrap(); fs::write(p, text).unwrap(); }
fn reg(key: &str, name: &str, data: &str) { cmd(&format!("reg add \"{key}\" /v \"{name}\" /t REG_SZ /d \"{}\" /f", data.replace('"', "\\\""))); }
const UN: &str = r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall";
fn label(t: &Thing) -> String { match t { Thing::Path(p) | Thing::Key(p) => show(&up(p)), Thing::Value(k, n) => format!("{}\\@{}", show(&up(k)), show(&up(n))), Thing::Service(s) => format!("SERVICE:{}", s.to_uppercase()), Thing::Task(s) => format!("TASK:{}", s.to_uppercase()) } }

/// A program in Windows' list, with its files. `said`: it tells Windows where it lives.
fn install(id: &str, name: &str, maker: &str, home: &str, exes: &[&str], said: bool) {
    for e in exes.iter().chain(&["unins000.exe"]) { put(&format!(r"{home}\{e}"), "MZ made up"); }
    let k = format!(r"{UN}\{id}");
    cmd(&format!("reg delete \"{k}\" /f"));
    for (n, v) in [("DisplayName", name), ("Publisher", maker), ("UninstallString", &format!("\"{home}\\unins000.exe\""))] { reg(&k, n, v); }
    if said { reg(&k, "InstallLocation", home); }
}
fn programs() -> Vec<shimatsu_list::Program> { shimatsu_list::all(&World::here().unwrap()) }
fn who(name: &str) -> Who { Who::of(programs().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("{name} isn't in the list"))) }
/// Its uninstaller ran: the entry is gone, and these files.
fn uninstall(id: &str, home: &str, files: &[&str]) { cmd(&format!("reg delete \"{UN}\\{id}\" /f")); for f in files.iter().chain(&["unins000.exe"]) { let _ = fs::remove_file(format!(r"{home}\{f}")); } let _ = fs::remove_dir(home); }
fn look(w: &Who, rec: Option<&Record>) -> Vec<Found> {
    let t = World::here().unwrap();
    let others: Vec<Who> = programs().iter().filter(|p| !p.keys.iter().any(|k| w.keys.contains(k))).map(Who::light).collect();
    find::find_with(w, &others, &Scan::new(&t), &t, rec)
}
/// Is something ticked that has this in it, or lies above it?
fn ticked(f: &[Found], what: &str) -> Vec<String> { let x = what.to_uppercase(); f.iter().filter(|f| f.ticked).map(|f| label(&f.thing)).filter(|l| l.contains(&x) || x.starts_with(&format!("{l}\\"))).collect() }
fn shown(f: &[Found], what: &str) -> bool { let x = what.to_uppercase(); f.iter().any(|f| label(&f.thing).contains(&x)) }
fn says(f: &[Found], what: &str) -> String { let x = what.to_uppercase(); f.iter().filter(|f| label(&f.thing).contains(&x)).map(|f| format!("{}: {:?} {}", label(&f.thing), f.group, f.says)).collect::<Vec<_>>().join(" / ") }

fn main() {
    if std::env::var("USERNAME").as_deref() != Ok("WDAGUtilityAccount") || !Path::new(r"C:\in\agent.ps1").exists() { eprintln!("This only runs inside Windows Sandbox."); std::process::exit(9); }
    let e = |n: &str| std::env::var(n).unwrap();
    let (a, l, me) = (e("APPDATA"), e("LOCALAPPDATA"), e("USERPROFILE"));
    let low = format!(r"{me}\AppData\LocalLow");
    let sid = shimatsu_core::reg::my_sid();

    // L1: a game's progress, under names that look like settings.
    let h = r"C:\Games\Kazemaru";
    install("MixKaze", "Kazemaru", "Mado", h, &["kaze.exe"], true);
    put(&format!(r"{low}\Mado\Kazemaru\user1.dat"), "forty hours");
    put(&format!(r"{low}\Mado\Kazemaru\Player.log"), &format!("Loading {h}\\kaze.exe\r\n"));
    put(&format!(r"{a}\Kazemaru\Saves\slot1"), "more hours");
    put(&format!(r"{a}\Kazemaru\settings.ini"), &format!("home={h}"));
    put(&format!(r"{l}\Kazemaru\wallet\default.json"), "{}");
    put(&format!(r"{l}\Kazemaru\run.log"), h);
    let w = who("Kazemaru");
    uninstall("MixKaze", h, &["kaze.exe"]);
    let f = look(&w, None);
    for p in [format!(r"{low}\Mado\Kazemaru\user1.dat"), format!(r"{a}\Kazemaru\Saves\slot1"), format!(r"{l}\Kazemaru\wallet\default.json")] { let t = ticked(&f, &p); is("L1", t.is_empty(), &format!("not ticked: {}", p.replace(&me, "…")), &t); }
    // And what's clearly only settings still is.
    put(&format!(r"{a}\Kazemaru\Saves\slot1"), ""); let _ = fs::remove_dir_all(format!(r"{a}\Kazemaru\Saves"));
    let f = look(&w, None);
    is("L1", !ticked(&f, &format!(r"{a}\Kazemaru")).is_empty(), "with only settings in it, it's ticked again", says(&f, r"ROAMING\KAZEMARU"));

    // L3: two entries, one folder.
    let h = r"C:\Program Files\Mado Twin";
    install("MixTwinA", "Mado Twin Basic", "Mado", h, &["basic.exe"], true);
    install("MixTwinB", "Mado Twin Full", "Mado", h, &["full.exe"], true);
    let run = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    reg(run, "MixTwin", &format!("\"{h}\\full.exe\" /tray"));
    cmd(&format!(r#"sc create MixTwinSvc binPath= "\"{h}\full.exe\" /svc" start= demand"#));
    let w = who("Mado Twin Basic");
    cmd(&format!("reg delete \"{UN}\\MixTwinA\" /f")); let _ = fs::remove_file(format!(r"{h}\basic.exe"));
    let f = look(&w, None);
    for x in [r"\RUN\@MIXTWIN", "SERVICE:MIXTWINSVC", h] { let t = ticked(&f, x); is("L3", t.is_empty(), &format!("the one that stays keeps {x}"), &t); }
    cmd(&format!("sc delete MixTwinSvc & reg delete \"{run}\" /v MixTwin /f & reg delete \"{UN}\\MixTwinB\" /f"));

    // L6: a folder that became home to something else, too.
    let h = r"C:\Mado Tools";
    install("MixTools", "Mado Tools", "Mado", h, &["tools.exe"], true);
    put(&format!(r"{h}\Other\other.exe"), "MZ something portable");
    let w = who("Mado Tools");
    uninstall("MixTools", h, &["tools.exe"]);
    let f = look(&w, None);
    let t = ticked(&f, h);
    is("L6", t.is_empty() && shown(&f, h), "a program its uninstaller left in its folder isn't ticked away", says(&f, h));

    // L7: it never said where it lives, and shares the folder with who knows what.
    let h = r"C:\Stuff";
    install("MixGuess", "Mado Guess", "Mado", h, &["guess.exe"], false);
    reg(&format!(r"{UN}\MixGuess"), "DisplayIcon", &format!(r"{h}\guess.exe"));
    put(&format!(r"{h}\my thing\data.bin"), "mine");
    let w = who("Mado Guess");
    uninstall("MixGuess", h, &["guess.exe"]);
    let f = look(&w, None);
    let t = ticked(&f, h);
    is("L7", t.is_empty(), "a folder that was only worked out isn't ticked", &t);

    // L10: your own task, which only hands a file in its folder to another program; and the program's own.
    let h = r"C:\Program Files\Mado Clock";
    install("MixClock", "Mado Clock", "Mado", h, &["clock.exe"], true);
    cmd(&format!(r#"schtasks /create /tn MixMine /tr "'C:\Windows\System32\robocopy.exe' '{h}\faces' 'C:\keep'" /sc daily /f & schtasks /create /tn MixIts /tr "'{h}\clock.exe' /check" /sc daily /f"#));
    let w = who("Mado Clock");
    uninstall("MixClock", h, &["clock.exe"]);
    let f = look(&w, None);
    let t = ticked(&f, r"TASK:\MIXMINE");
    is("L10", t.is_empty(), "your own task isn't ticked", &t);
    is("L10", !ticked(&f, r"TASK:\MIXITS").is_empty(), "the program's own is", says(&f, "TASK:"));
    cmd("schtasks /delete /tn MixMine /f & schtasks /delete /tn MixIts /f");

    // What a watched setup made. Written the way the watching writes it.
    let mark = |p: &str| watch::photo::mark_of(Path::new(p)).unwrap_or(0);
    let key = |k: &str| show(&shimatsu_core::reg::native(k, &sid).unwrap());
    let entry = |what, path: String, mark| watch::Entry { what, path, new: true, sure: watch::Sure::Certain, why: String::new(), mark };
    use watch::What as W;

    // L5, L12: things that changed since.
    let h = r"C:\Program Files\Mado Watched";
    install("MixWatched", "Mado Watched", "Mado", h, &["watched.exe"], true);
    let (doc, dir) = (format!(r"{me}\mado-list.dat"), format!(r"{l}\MixShared"));
    let _ = fs::remove_dir_all(&dir);
    cmd(r"reg delete HKCU\Software\MixMaker /f");
    put(&doc, "as the setup made it"); put(&format!(r"{dir}\own.ini"), "x=1");
    reg(r"HKCU\Software\MixMaker", "Path", h);
    let rec = Record { setup: r"C:\x\setup.exe".into(), start: 1_700_000_000, end: 1_700_000_100, traced: true, keys: vec![key(&format!(r"{UN}\MixWatched"))],
        entries: vec![entry(W::File, doc.clone(), mark(&doc)), entry(W::Dir, dir.clone(), 0), entry(W::File, format!(r"{dir}\own.ini"), mark(&format!(r"{dir}\own.ini"))), entry(W::Key, key(r"HKCU\Software\MixMaker"), 0), entry(W::Value, format!("{}|Path", key(r"HKCU\Software\MixMaker")), 0)], ..Default::default() };
    let w = who("Mado Watched");
    uninstall("MixWatched", h, &["watched.exe"]);
    let f = look(&w, Some(&rec));
    is("L5", !ticked(&f, &dir).is_empty() && !ticked(&f, r"SOFTWARE\MIXMAKER").is_empty(), "unchanged since the setup: ticked", says(&f, "MIX"));
    println!("     a single file among yours, unchanged: {}", says(&f, "MADO-LIST"));
    std::thread::sleep(std::time::Duration::from_millis(1100));
    put(&doc, "my own list by now");
    put(&format!(r"{dir}\another program.ini"), "y=2"); put(&format!(r"{dir}\another.exe"), "MZ");
    reg(r"HKCU\Software\MixMaker\Another Program", "Licence", "bought");
    let f = look(&w, Some(&rec));
    for (id, x, say) in [("L12", doc.as_str(), "a file you changed since"), ("L5", dir.as_str(), "a folder something else moved into"), ("L5", r"SOFTWARE\MIXMAKER", "a key another program wrote into")] { let t = ticked(&f, x); is(id, t.is_empty(), &format!("not ticked: {say}"), &t); }

    // L4, L8: a setup that brought two programs, and Visual C++.
    let (h1, h2) = (r"C:\Program Files\Mado Helper", r"C:\Program Files\Mado Big");
    install("MixHelper", "Mado Helper", "Mado", h1, &["helper.exe"], true);
    install("MixBig", "Mado Big", "Mado", h2, &["big.exe"], true);
    let (data, pack, inst) = (format!(r"{a}\MixBigData"), r"C:\ProgramData\Package Cache\{mix}".to_string(), r"HKLM\Software\Classes\Installer\Products\MIX00000000000000000000000000000");
    put(&format!(r"{data}\big.ini"), "x"); put(&format!(r"{pack}\vc.exe"), "MZ"); reg(inst, "ProductName", "Visual C++");
    let rec = Record { setup: r"C:\x\big-setup.exe".into(), start: 1_700_000_000, end: 1_700_000_100, traced: true, keys: vec![key(&format!(r"{UN}\MixHelper")), key(&format!(r"{UN}\MixBig"))],
        entries: vec![entry(W::Dir, h1.into(), 0), entry(W::Dir, h2.into(), 0), entry(W::Dir, data.clone(), 0), entry(W::File, format!(r"{data}\big.ini"), mark(&format!(r"{data}\big.ini"))), entry(W::Dir, pack.clone(), 0), entry(W::File, format!(r"{pack}\vc.exe"), mark(&format!(r"{pack}\vc.exe"))), entry(W::Key, key(inst), 0)], ..Default::default() };
    let w = who("Mado Helper");
    uninstall("MixHelper", h1, &["helper.exe"]);
    let f = look(&w, Some(&rec));
    for x in [h2, data.as_str()] { let t = ticked(&f, x); is("L4", t.is_empty(), &format!("the big program that stays keeps {}", x.replace(&me, "…")), &t); }
    for x in [pack.as_str(), r"INSTALLER\PRODUCTS\MIX0"] { let t = ticked(&f, x); is("L8", t.is_empty(), &format!("what Windows' installer needs stays: {x}"), &t); }
    let w = who("Mado Big");
    uninstall("MixBig", h2, &["big.exe"]);
    let f = look(&w, Some(&rec));
    is("L4", !ticked(&f, &data).is_empty(), "once the last one went, the rest is offered", says(&f, "MIX"));
    for x in [pack.as_str(), r"INSTALLER\PRODUCTS\MIX0"] { let t = ticked(&f, x); is("L8", t.is_empty(), &format!("but still not {x}"), &t); }

    // L11: an old folder outside the places for programs that holds your own source code.
    let src = r"C:\code\mado";
    put(&format!(r"{src}\main.rs"), "fn main() {}"); put(&format!(r"{src}\Cargo.toml"), "[package]");
    cmd(&format!(r#"reg add "HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache" /v "{src}\mado.exe.FriendlyAppName" /d "Mado" /f"#));
    let t = World::here().unwrap();
    let old = find::old::find(&programs(), &Scan::new(&t), &t, &[], 0, &Default::default());
    let hit: Vec<String> = old.iter().flat_map(|o| &o.found).filter(|f| label(&f.thing) == src.to_uppercase()).map(|f| f.says.clone()).collect();
    is("L11", hit.is_empty(), "a folder with your own files outside the places for programs isn't offered as an old program", &hit);

    for p in [doc] { let _ = fs::remove_file(p); }
    println!("{} holes", HOLES.load(SeqCst));
}
