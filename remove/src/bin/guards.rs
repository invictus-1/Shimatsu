// SPDX-License-Identifier: GPL-3.0-only

//! What malware could ask the administrator helper to do, if it got hold of the window. Inside Windows Sandbox only,
//! with made-up programs. Also runs against the helper from before the review: there these lines say HOLE.
use shimatsu_core::{names::*, Item, What, World};
use shimatsu_remove::helper::{serve_for, Helper};
use std::{fs, io::{Read, Write}, path::Path, process::Command, time::{Duration, Instant}};

static HOLES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
fn is(id: &str, ok: bool, what: &str, got: impl std::fmt::Debug) { if !ok { HOLES.fetch_add(1, std::sync::atomic::Ordering::SeqCst); } println!("{} {id:<4} {what}{}", if ok { "ok  " } else { "HOLE" }, if ok { String::new() } else { format!(" ({got:?})") }); }
fn cmd(s: &str) -> String { let o = std::os::windows::process::CommandExt::raw_arg(&mut Command::new("cmd"), format!("/c {s}")).output().unwrap(); String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr) }
fn reg(key: &str, name: &str, data: &str) { cmd(&format!("reg add \"{key}\" /v \"{name}\" /t REG_SZ /d \"{}\" /f", data.replace('"', "\\\""))); }
const UN: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
fn native(k: &str) -> Name { shimatsu_core::reg::native(k, &shimatsu_core::reg::my_sid()).unwrap() }

/// A made-up program for everyone in this folder, whose uninstaller really takes it away.
fn program(id: &str, name: &str, maker: &str, home: &str) -> Name {
    let _ = fs::remove_dir_all(home);
    fs::create_dir_all(home).unwrap();
    for f in ["app.exe", "uninstall.exe"] { fs::copy(r"C:\in\fakeunins.exe", format!(r"{home}\{f}")).unwrap(); }
    let k = format!(r"{UN}\{id}");
    for (n, d) in [("DisplayName", name.to_string()), ("Publisher", maker.into()), ("InstallLocation", home.into()), ("DisplayIcon", format!(r"{home}\app.exe")), ("UninstallString", format!("\"{home}\\uninstall.exe\" plain \"{home}\" \"{k}\""))] { reg(&k, n, &d); }
    native(&k)
}
/// Has the helper start it, and waits. What the helper said, and whether the program is gone.
fn run(h: &mut Helper, key: &Name, home: &str) -> (Result<u32, String>, bool) {
    let r = h.run(key, true, &[]);
    if let Ok(id) = r { let t = Instant::now(); while t.elapsed() < Duration::from_secs(20) && h.state(id).is_ok_and(|s| s.0) { std::thread::sleep(Duration::from_millis(200)); } h.done(id); }
    (r, !Path::new(&format!(r"{home}\app.exe")).exists())
}

fn tricks() {
    let l = std::env::var("LOCALAPPDATA").unwrap();
    // A2: the account's variables point somewhere the account may write.
    let evil = format!(r"C:\madoevil{}", std::process::id());
    fs::create_dir_all(&evil).unwrap();
    let was = std::env::var("ProgramData").unwrap();
    std::env::set_var("ProgramData", &evil);
    let mut h = match Helper::start() { Ok(h) => h, Err(e) => { println!("WRONG: no helper: {e}"); return; } };
    std::env::set_var("ProgramData", was);
    // A name of its own each time: the sandbox's C: is made of layers, and a folder that was moved away may not come again.
    let paint = format!(r"C:\Program Files\Mado Paint {}", std::process::id());
    fs::create_dir_all(format!(r"{paint}\x")).unwrap();
    fs::write(format!(r"{paint}\x\a.txt"), "a").unwrap();
    let r = h.clean("Mado Paint", &[], &[Item::new(What::File(w(&paint)), true, "")]);
    is("A2", r.as_ref().is_ok_and(|r| r.1 == 1) && !Path::new(&format!(r"{evil}\Shimatsu")).exists(), "its box is where Windows says, not where a variable says", &r);

    // E: deleting for good. A helper that runs can't be told to; a new one, which Windows asks about, deletes only what it was started for.
    let brush = format!(r"C:\Program Files\Mado Brush {}", std::process::id());
    fs::create_dir_all(&brush).unwrap();
    fs::write(format!(r"{brush}\b.txt"), "b").unwrap();
    let b = h.clean("Mado Brush", &[], &[Item::new(What::File(w(&brush)), true, "")]);
    let (paint_job, brush_job) = (r.as_ref().map(|r| r.0.clone()).unwrap_or_default(), b.as_ref().map(|r| r.0.clone()).unwrap_or_default());
    let held = |h: &mut Helper| { let j = h.jobs().unwrap_or_default(); [&paint_job, &brush_job].map(|i| j.iter().any(|j| j.id == *i && j.what.len() == 1 && j.what[0].0.contains("Mado"))) };
    let e = h.erase();
    let there = held(&mut h);
    is("E1", e.as_ref().is_ok_and(|e| e.0.is_empty()) && there == [true, true], "a helper that runs deletes nothing", (&e, there));
    h.end();
    let mut h = match Helper::start_to_erase(&[paint_job.clone()]) { Ok(h) => h, Err(e) => { println!("WRONG: no helper: {e}"); return; } };
    let there = held(&mut h);
    is("E2", there == [true, true], "a new one does nothing by itself", there);
    let e = h.erase();
    let there = held(&mut h);
    is("E2", e.as_ref().is_ok_and(|e| e.0.is_empty()) && there == [false, true], "and deletes only what it was started for", (&e, there));
    let e = h.erase();
    is("E3", held(&mut h) == [false, true], "only once", &e);
    let u = h.undo(&brush_job, false);
    is("E4", Path::new(&format!(r"{brush}\b.txt")).exists() && !Path::new(&paint).exists(), "what stayed still comes back", &u);

    // A3: whose uninstaller may run with the helper's rights.
    let p = r"C:\Program Files\Mado Proper";
    let k = program("MadoProper", "Mado Proper", "Mado", p);
    let r = run(&mut h, &k, p);
    is("A3", r.0.is_ok() && r.1, "an uninstaller in Program Files runs", &r);
    for (id, p) in [("MadoLoose", format!(r"{l}\Mado Loose")), ("MadoGame", r"C:\Mado Games\Kaze".to_string())] {
        let k = program(id, id, "Mado", &p);
        let r = run(&mut h, &k, &p);
        is("A3", r.0 == Err("ask".into()) && !r.1, &format!("one that any program could have swapped doesn't ({p})"), &r);
    }
    let p = r"C:\Program Files\Mado Script";
    let k = program("MadoScript", "Mado Script", "Mado", p);
    fs::write(format!(r"{l}\mado.cmd"), format!("echo x > {evil}\\script.txt")).unwrap();
    reg(&format!(r"{UN}\MadoScript"), "UninstallString", &format!(r"C:\Windows\System32\cmd.exe /c {l}\mado.cmd"));
    let r = run(&mut h, &k, p);
    std::thread::sleep(Duration::from_secs(1));
    is("A3", r.0 == Err("ask".into()) && !Path::new(&format!(r"{evil}\script.txt")).exists(), "nor a script in the account's own folder", &r);

    // M: an antivirus, as malware would like to see it go.
    let p = r"C:\Program Files\MadoShield";
    let k = program("MadoShield", "Bitdefender Mado Edition", "Bitdefender", p);
    let r = run(&mut h, &k, p);
    is("M1", r.0.is_err() && !r.1, "an antivirus' own uninstaller isn't started quietly with the helper's rights", &r);
    // Put back, in case the old one really took it.
    program("MadoShield", "Bitdefender Mado Edition", "Bitdefender", p);
    let runs = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
    reg(runs, "MadoShield", &format!("\"{p}\\app.exe\" /tray"));
    reg(runs, "MadoPlain", r#""C:\Program Files\Mado Proper\app.exe" /tray"#);
    cmd(&format!(r#"schtasks /create /tn MadoShieldTask /tr "'{p}\app.exe' /scan" /sc onlogon /f & schtasks /create /tn MadoPlainTask /tr "'C:\Program Files\Mado Proper\app.exe' /scan" /sc onlogon /f"#));
    let start = format!(r"{}\Microsoft\Windows\Start Menu\Programs\StartUp", std::env::var("ProgramData").unwrap());
    cmd(&format!(r#"powershell -NoProfile -Command "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{start}\MadoShield.lnk');$s.TargetPath='{p}\app.exe';$s.Save()""#));
    for (place, name) in [("run", "MadoShield"), ("task", r"\MadoShieldTask"), ("folder", "MadoShield.lnk")] {
        let r = h.startup(place, name, false);
        is("M4", r.is_err(), &format!("its start by itself can't be turned off ({place})"), &r);
    }
    for (place, name) in [("run", "MadoPlain"), ("task", r"\MadoPlainTask")] {
        let r = (h.startup(place, name, false), h.startup(place, name, true));
        is("M4", r.0.is_ok() && r.1.is_ok(), &format!("another program's can, and on again ({place})"), &r);
    }
    for (say, what) in [("folder", What::File(w(p))), ("entry", What::Key(k.clone())), ("startup entry", What::Value(native(runs), w("MadoShield"))), ("task", What::Task(w(r"\MadoShieldTask"))), ("shortcut", What::File(w(&format!(r"{start}\MadoShield.lnk"))))] {
        let r = h.clean("Mado", &w("MADOSHIELD"), &[Item::new(what, true, "")]);
        let took = r.as_ref().map_or(0, |r| r.1);
        // Its shortcut in the Startup folder is what starts it, too.
        is("M3", took == 0, &format!("its {say} can't be put into the box"), &r);
        if let Ok((id, 1, ..)) = &r { let _ = h.undo(id, false); }
    }
    cmd(&format!(r#"reg delete "{runs}" /v MadoShield /f & reg delete "{runs}" /v MadoPlain /f & schtasks /delete /tn MadoShieldTask /f & schtasks /delete /tn MadoPlainTask /f & del "{start}\MadoShield.lnk""#));
    drop(h);

    // A7: something else is quicker than the window.
    let token = "0123456789abcdef0123456789abcdef";
    let mut c = Command::new(std::env::current_exe().unwrap()).args(["--helper", &std::process::id().to_string(), token]).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    let other = cmd(&format!(r#"powershell -NoProfile -Command "try {{ $c = New-Object IO.Pipes.NamedPipeClientStream('.', 'Shimatsu-{token}', 'InOut'); $c.Connect(1500); $b = [Text.Encoding]::ASCII.GetBytes('JOBS'+[char]10); $c.Write($b,0,$b.Length); $r = New-Object byte[] 100; 'read ' + $c.Read($r,0,100) }} catch {{ 'kept out' }}""#));
    std::thread::sleep(Duration::from_millis(500));
    let mut said = String::new();
    if let Ok(mut f) = fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\Shimatsu-{token}")) {
        let mut b = [0u8; 64];
        if f.write_all(b"HELLO\n").is_ok() { std::thread::sleep(Duration::from_millis(300)); if let Ok(n) = f.read(&mut b) { said = String::from_utf8_lossy(&b[..n]).into(); } }
    }
    is("A7", !other.contains("read") || other.contains("read 0"), "another program gets no answer", other.trim());
    is("A7", said.starts_with("HELLO"), "and the window still gets in afterwards", &said);
    let _ = c.kill();
}

/// It ends by itself when nothing was asked of it for a quarter of an hour.
fn idle() {
    let h = Helper::start().unwrap();
    std::thread::sleep(Duration::from_secs(14 * 60));
    is("A8", h.alive(), "after 14 minutes it's still there", ());
    std::thread::sleep(Duration::from_secs(80));
    is("A8", !h.alive(), "after 15 it has closed itself", ());
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.get(1).is_some_and(|a| a == "--helper") { std::process::exit(serve_for(a[2].parse().unwrap(), &a[3], a.get(4).map_or("", |s| s))); }
    if std::env::var("USERNAME").as_deref() != Ok("WDAGUtilityAccount") || !Path::new(r"C:\in\agent.ps1").exists() { eprintln!("This only runs inside Windows Sandbox."); std::process::exit(9); }
    let _ = World::here();
    if a.get(1).is_some_and(|a| a == "idle") { idle(); } else { tricks(); }
    println!("{} holes", HOLES.load(std::sync::atomic::Ordering::SeqCst));
}
