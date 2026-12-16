// SPDX-License-Identifier: GPL-3.0-only

//! Tries removing made-up programs, each with a different kind of uninstaller. Only inside Windows Sandbox.
//! For each one the right answer is written down first: is it gone, how long was waited, which quiet word was used,
//! what stayed behind, and does undo bring back exactly what was there.
use shimatsu_core::{names::*, reg::{Key, Node, Rights}, Clash, Item, State, Vault, What, World};
use shimatsu_list::{self as list, find::{Group, Thing}, Broken, Program};
use shimatsu_remove::{self as remove, run, Family, Way};
use std::{fs, path::Path, process::Command, time::{Duration, Instant}};

fn cmd(s: &str) -> String { let o = std::os::windows::process::CommandExt::raw_arg(&mut Command::new("cmd"), format!("/c {s}")).output().unwrap(); String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr) }
fn put(p: &str, text: &str) { fs::create_dir_all(Path::new(p).parent().unwrap()).unwrap(); fs::write(p, text).unwrap(); }
fn reg(key: &str, name: &str, kind: &str, data: &str) {
    let v = if name.is_empty() { "/ve".to_string() } else { format!("/v \"{name}\"") };
    cmd(&format!("reg add \"{key}\" {v} /t {kind} /d \"{}\" /f", data.replace('"', "\\\"")));
}
fn env(n: &str) -> String { std::env::var(n).unwrap() }
fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() }
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Inno, Nsis, QuietLine, Cancel, Lie, Hang, Goodbye, Missing, Browser, Explorer, Late }
struct P { id: &'static str, name: &'static str, kind: Kind }
/// What must happen, written down before anything runs.
struct Want { gone: bool, wait_at_least: f32, word: &'static str, forced: bool }
fn want(k: Kind) -> Want {
    match k {
        Kind::Inno => Want { gone: true, wait_at_least: 2.4, word: "/VERYSILENT", forced: false },
        Kind::Nsis => Want { gone: true, wait_at_least: 2.4, word: "/S", forced: false },
        Kind::QuietLine => Want { gone: true, wait_at_least: 0.7, word: "--its-own-quiet", forced: false },
        Kind::Cancel | Kind::Lie => Want { gone: false, wait_at_least: 0.0, word: "", forced: false },
        Kind::Hang => Want { gone: false, wait_at_least: 3.0, word: "", forced: false },
        Kind::Goodbye => Want { gone: true, wait_at_least: 0.4, word: "", forced: false },
        Kind::Browser => Want { gone: true, wait_at_least: 0.4, word: "", forced: false },
        Kind::Explorer => Want { gone: true, wait_at_least: 1.4, word: "", forced: false },
        Kind::Late => Want { gone: true, wait_at_least: 4.4, word: "", forced: false },
        Kind::Missing => Want { gone: false, wait_at_least: 0.0, word: "", forced: true },
    }
}

fn main() {
    let sandbox = std::env::var("USERNAME").is_ok_and(|u| u == "WDAGUtilityAccount") && Path::new(r"C:\in\agent.ps1").exists();
    if !sandbox { eprintln!("This only runs inside Windows Sandbox."); std::process::exit(9); }
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Looks with the rights of a backup, as the helper does. Without them it would see nothing, before and after.
    shimatsu_core::reg::take_privileges();
    if args.first().is_some_and(|a| a == "--helper") { std::process::exit(shimatsu_remove::helper::serve(args.get(1).and_then(|p| p.parse().ok()).unwrap_or(0), args.get(2).map_or("", |s| s))); }
    if args.first().is_some_and(|a| a == "helper") { return helper_trial(); }
    if args.first().is_some_and(|a| a == "services") { return services_trial(); }
    if args.first().is_some_and(|a| a == "inuse") { return in_use_trial(); }
    let quiet = !args.iter().any(|a| a == "visible");
    if args.first().is_some_and(|a| a == "real") { return real(); }
    if args.first().is_some_and(|a| a == "time") { return timing(&args); }
    if args.first().is_some_and(|a| a == "packages") { return packages_trial(); }
    // `point`: asks the helper for a restore point, the way the window does before the first removal; says what came back.
    if args.first().is_some_and(|a| a == "point") {
        let mut h = match shimatsu_remove::helper::Helper::start() { Ok(h) => h, Err(e) => { println!("helper didn't start: {e}"); return; } };
        let t0 = Instant::now();
        let ok = h.restore_point();
        println!("restore point from the helper: {ok} ({:.1} s)", t0.elapsed().as_secs_f32());
        return;
    }
    let (a, l) = (env("APPDATA"), env("LOCALAPPDATA"));
    let pf = r"C:\Program Files";
    let fake = r"C:\in\fakeunins.exe";
    let ps = [
        P { id: "Shimatsu KazePaint", name: "Kaze Paint", kind: Kind::Inno },
        P { id: "Shimatsu MoriNotes", name: "Mori Notes", kind: Kind::Nsis },
        P { id: "Shimatsu SoraSync", name: "Sora Sync", kind: Kind::QuietLine },
        P { id: "Shimatsu UmiChess", name: "Umi Chess", kind: Kind::Cancel },
        P { id: "Shimatsu HanaDraw", name: "Hana Draw", kind: Kind::Lie },
        P { id: "Shimatsu TsukiPlayer", name: "Tsuki Player", kind: Kind::Hang },
        P { id: "Shimatsu KumoMail", name: "Kumo Mail", kind: Kind::Goodbye },
        P { id: "Shimatsu NagiViewer", name: "Nagi Viewer", kind: Kind::Missing },
        P { id: "Shimatsu HoshiNote", name: "Hoshi Note", kind: Kind::Browser },
        P { id: "Shimatsu MizuTiles", name: "Mizu Tiles", kind: Kind::Explorer },
        P { id: "Shimatsu KiriMaps", name: "Kiri Maps", kind: Kind::Late },
    ];
    let key = |p: &P| format!(r"HKLM\{UNINSTALL}\{}", p.id);
    let home = |p: &P| format!(r"{pf}\{}", p.name);
    let settings = |p: &P| format!(r"HKCU\Software\{}", p.name);

    // Away with an earlier run.
    let _ = fs::remove_dir_all(r"C:\fakelog");
    for p in &ps { cmd(&format!("reg delete \"{}\" /f", key(p))); cmd(&format!("reg delete \"{}\" /f", settings(p))); let _ = fs::remove_dir_all(home(p)); let _ = fs::remove_dir_all(format!(r"{a}\{}", p.name)); let _ = fs::remove_dir_all(format!(r"{l}\{}", p.name)); }
    let _ = fs::remove_dir_all(r"C:\ProgramData\Shimatsu\RemoveTrial");

    // Plant them: a folder with the uninstaller, an entry, settings in the registry and in AppData, a cache.
    for p in &ps {
        let (h, k) = (home(p), key(p));
        fs::create_dir_all(&h).unwrap();
        let exe = match p.kind { Kind::Inno => format!(r"{h}\unins000.exe"), _ => format!(r"{h}\uninstall.exe") };
        let short = p.name.replace(' ', "").to_lowercase();
        put(&format!(r"{h}\{short}.exe"), "made up");
        put(&format!(r"{h}\data\pack.bin"), &"x".repeat(50_000));
        if p.kind == Kind::Inno { put(&format!(r"{h}\unins000.dat"), "made up"); }
        if p.kind == Kind::Nsis {
            // The same made-up uninstaller, with the word NSIS keeps at the end of its own.
            let mut b = fs::read(fake).unwrap();
            b.extend(b"\0\0NullsoftInst\0\0");
            fs::write(&exe, b).unwrap();
        } else if p.kind != Kind::Missing { fs::copy(fake, &exe).unwrap(); }
        let mode = match p.kind { Kind::Inno | Kind::Nsis => "hop", Kind::QuietLine => "plain", Kind::Cancel => "cancel", Kind::Lie => "lie", Kind::Hang => "hang", Kind::Goodbye => "goodbye", Kind::Missing => "plain", Kind::Browser => "browser", Kind::Explorer => "explorer", Kind::Late => "late" };
        let line = format!("\"{exe}\" {mode} \"{h}\" \"{k}\" \"{}\"", settings(p));
        reg(&k, "DisplayName", "REG_SZ", p.name);
        reg(&k, "Publisher", "REG_SZ", "Shimatsu Trial");
        reg(&k, "DisplayVersion", "REG_SZ", "1.0");
        reg(&k, "InstallLocation", "REG_SZ", &h);
        reg(&k, "UninstallString", "REG_SZ", &line);
        if p.kind == Kind::QuietLine { reg(&k, "QuietUninstallString", "REG_SZ", &format!("{line} --its-own-quiet")); }
        if p.kind == Kind::Inno { reg(&k, "Inno Setup: Setup Version", "REG_SZ", "6.2.2"); }
        let s = settings(p);
        reg(&s, "Window", "REG_SZ", "10,10,800,600");
        reg(&s, "Colours", "REG_DWORD", "7");
        reg(&format!(r"{s}\Recent"), "1", "REG_SZ", &format!(r"{}\Documents\drawing.png", env("USERPROFILE")));
        put(&format!(r"{a}\{}\settings.ini", p.name), &format!("[{}]\nhome={h}\n", p.name));
        put(&format!(r"{l}\{}\cache\a.bin", p.name), &"c".repeat(20_000));
    }

    let t = World::here().unwrap();
    let box_home = w(r"C:\ProgramData\Shimatsu\RemoveTrial");
    let mut v = Vault::open(&box_home, true, Box::new(World::here)).unwrap();
    let all = list::all(&t);
    let (mut wrong, mut lines) = (0, vec![]);
    let mut bad = |s: String, lines: &mut Vec<String>| { wrong += 1; lines.push(format!("  WRONG: {s}")); };

    for p in &ps {
        let w8 = want(p.kind);
        let Some(prog) = all.iter().find(|x| x.keys.iter().any(|k| show(k).ends_with(p.id))).cloned() else { bad(format!("{} isn't in the list", p.name), &mut lines); continue };
        lines.push(format!("{} ({:?})", p.name, p.kind));
        let way = remove::way(&prog, quiet);
        lines.push(format!("  way: {}", match &way { Way::Own { line, quiet, family } => format!("{family:?}, quiet {quiet}: {}", line.split(&format!("\"{}\"", settings(p))).nth(1).unwrap_or(line).trim()), w => format!("{w:?}") }));
        if w8.forced != matches!(way, Way::Forced(_)) { bad(format!("forced should be {}", w8.forced), &mut lines); }
        let fam_ok = match p.kind { Kind::Inno => matches!(way, Way::Own { family: Family::Inno, .. }), Kind::Nsis => matches!(way, Way::Own { family: Family::Nsis, .. }), _ => true };
        if !fam_ok { bad("wrong kind of uninstaller".into(), &mut lines); }

        let before = remove::before(&prog, &t);
        let saved = remove::save(&mut v, &prog, &before, now()).unwrap();
        lines.push(format!("  saved before: {} registry things, job {saved:?}", before.settings.len()));
        let saved_node = Node::read(None, &shimatsu_core::reg::native(&settings(p), &t.sid).unwrap(), Rights { admin: true }).ok();

        let mut waited = 0.0;
        if let Way::Own { line, .. } = &way {
            match run::start(line) {
                run::Start::Ok(mut r) => {
                    let t0 = Instant::now();
                    loop {
                        if !r.busy() { break; }
                        if p.kind == Kind::Hang && t0.elapsed() > Duration::from_secs(3) {
                            lines.push(format!("  still running after 3 s: {:?}; stopped as asked", r.running()));
                            r.stop();
                            std::thread::sleep(Duration::from_millis(300));
                            if r.busy() { bad("it kept running after stop".into(), &mut lines); }
                            break;
                        }
                        if t0.elapsed() > Duration::from_secs(30) { bad("waited 30 s".into(), &mut lines); r.stop(); break; }
                        std::thread::sleep(Duration::from_millis(150));
                    }
                    waited = t0.elapsed().as_secs_f32();
                    lines.push(format!("  ran {waited:.1} s, ended with {:?}", r.code()));
                }
                run::Start::NeedsAdmin => bad("needs administrator".into(), &mut lines),
                run::Start::Missing => lines.push("  its uninstaller is missing".into()),
                run::Start::Failed(e) => bad(format!("couldn't start: {e}"), &mut lines),
            }
        }
        // A goodbye page or a new Explorer is the person's now: it never keeps the removal waiting, and nothing ends it.
        if matches!(p.kind, Kind::Browser | Kind::Explorer) && waited > 10.0 { bad(format!("a browser or Explorer kept it waiting {waited:.1} s"), &mut lines); }
        if p.kind == Kind::Explorer { std::thread::sleep(Duration::from_millis(1500)); if !cmd("tasklist /fi \"imagename eq explorer.exe\" /nh").to_lowercase().contains("explorer.exe") { bad("Explorer was ended".into(), &mut lines); } }
        if p.kind == Kind::Browser { let b = cmd("tasklist /fi \"imagename eq msedge.exe\" /nh").to_lowercase(); lines.push(format!("  browser open after: {}", b.contains("msedge.exe"))); if !b.contains("msedge.exe") { bad("the goodbye page's browser was ended".into(), &mut lines); } cmd("taskkill /im msedge.exe /f"); }
        if waited < w8.wait_at_least { bad(format!("waited only {waited:.1} s, its uninstaller needed {}", w8.wait_at_least), &mut lines); }
        // Which words its uninstaller really got.
        let got: String = fs::read_dir(r"C:\fakelog").map(|d| d.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&p.name)).map(|e| fs::read_to_string(e.path()).unwrap_or_default()).collect::<Vec<_>>().join(" / ")).unwrap_or_default();
        if !w8.word.is_empty() && quiet && !got.split(" | ").any(|x| x.trim() == w8.word || x.contains(w8.word)) { bad(format!("it didn't get {}: {got}", w8.word), &mut lines); }
        let there = remove::still_there(&prog);
        lines.push(format!("  still installed: {there}"));
        if there == w8.gone { bad(format!("still installed should be {}", !w8.gone), &mut lines); }
        if p.kind == Kind::Goodbye { cmd("taskkill /im notepad.exe /f"); }
        if there && !w8.forced { continue; }

        // What stayed. Its settings file, its cache, and for the forced one everything.
        let found = remove::leftovers(&prog, &before, &t);
        for f in &found { lines.push(format!("  found {:?} {:?} ticked {}: {} | {}", f.kind, f.group, f.ticked, thing(&f.thing), f.says)); }
        // Its settings name its folder, so they're certainly its own; the cache only has its name, so it's shown unticked.
        let must = [format!(r"{a}\{}", p.name)];
        let maybe = format!(r"{l}\{}", p.name);
        for m in &must { if !found.iter().any(|f| f.ticked && matches!(&f.thing, Thing::Path(x) if up(x) == up(&w(m)))) { bad(format!("not found and ticked: {m}"), &mut lines); } }
        if !found.iter().any(|f| !f.ticked && matches!(&f.thing, Thing::Path(x) if up(x) == up(&w(&maybe)))) { bad(format!("not shown unticked: {maybe}"), &mut lines); }
        // Forced: its folder is shown. Since round 2 it's ticked only when Shimatsu knows every file in it; this one holds
        // data\pack.bin, which nothing proves came with the setup, so it's shown unticked and says why.
        if w8.forced && !found.iter().any(|f| matches!(&f.thing, Thing::Path(x) if up(x) == up(&w(&home(p)))) && (f.ticked || f.says.contains("can't tell what some of its files are"))) { bad("forced, but its folder isn't shown with a reason".into(), &mut lines); }
        if found.iter().any(|f| f.ticked && f.group != Group::Certain) { bad("ticked without proof".into(), &mut lines); }

        // Into the box, and back again.
        let picture = |paths: &[String]| paths.iter().map(|p| cmd(&format!("dir /s /b \"{p}\" 2>nul"))).collect::<String>();
        let mut paths = must.to_vec();
        if w8.forced && found.iter().any(|f| f.ticked && matches!(&f.thing, Thing::Path(x) if up(x) == up(&w(&home(p))))) { paths.push(home(p)); }
        let before_pic = picture(&paths);
        let (j, skipped) = remove::clean(&mut v, &prog, &before, &found, now()).unwrap();
        for (f, why) in &skipped { lines.push(format!("  stays: {} ({why})", thing(&f.thing))); }
        let job = &v.jobs[j];
        let stays: Vec<String> = job.items.iter().filter_map(|i| match &i.state { State::Stays(why) => Some(format!("{}: {why}", i.what)), _ => None }).collect();
        for s in &stays { bad(format!("didn't go: {s}"), &mut lines); }
        lines.push(format!("  boxed {} things, {} bytes", job.boxed().count(), job.size()));
        if paths.iter().any(|x| Path::new(x).exists()) { bad("something is still there after cleaning".into(), &mut lines); }
        if w8.forced && remove::still_there(&prog) { bad("forced, but its entry is still there".into(), &mut lines); }
        let id = job.id.clone();
        let back = v.undo(&id, None, Clash::Ask, now()).unwrap();
        for (n, r) in &back { if let Err(e) = r { bad(format!("undo {n}: {e}"), &mut lines); } }
        if picture(&paths) != before_pic { bad("undo didn't bring back the same files".into(), &mut lines); }
        if w8.forced && !remove::still_there(&prog) { bad("undo didn't bring back its entry".into(), &mut lines); }

        // The settings its own uninstaller deleted come back from what was saved before.
        if let Some(sid) = &saved {
            let back = v.undo(sid, None, Clash::Ask, now()).unwrap();
            for (n, r) in &back { if let Err(e) = r { bad(format!("undo of saved {n}: {e}"), &mut lines); } }
            let now_node = Node::read(None, &shimatsu_core::reg::native(&settings(p), &t.sid).unwrap(), Rights { admin: true }).ok();
            if now_node != saved_node { bad("its settings didn't come back exactly".into(), &mut lines); } else { lines.push("  its settings came back exactly".into()); }
        }
    }
    // A real Windows Installer package and a Store app, both made up, both removed the way the app will.
    for (name, msi) in [("Mado Package", true), ("Mado Pocket", false)] {
        let all = list::all(&t);
        let Some(prog) = all.iter().find(|x| x.name == name).cloned() else { lines.push(format!("{name}: not installed, skipped")); continue };
        lines.push(name.to_string());
        let way = remove::way(&prog, quiet);
        lines.push(format!("  way: {way:?}"));
        match &way {
            Way::Own { line, family: Family::Msi(_), .. } if msi => match run::start(line) {
                run::Start::Ok(mut r) => {
                    let t0 = Instant::now();
                    while r.busy() && t0.elapsed() < Duration::from_secs(60) { std::thread::sleep(Duration::from_millis(200)); }
                    lines.push(format!("  ran {:.1} s, ended with {:?}", t0.elapsed().as_secs_f32(), r.code()));
                    if r.code() != Some(0) { bad("Windows Installer didn't say done".into(), &mut lines); }
                }
                _ => bad("couldn't start Windows Installer".into(), &mut lines),
            },
            Way::Store(full) if !msi => if let Err(e) = remove::remove_store(full) { bad(format!("Store removal: {e}"), &mut lines); },
            w => bad(format!("wrong way: {w:?}"), &mut lines),
        }
        let there = remove::still_there(&prog);
        lines.push(format!("  still installed: {there}"));
        if there { bad(format!("{name} is still installed"), &mut lines); }
    }
    let _ = Key::open;
    let _ = Item::new;
    let _ = Broken::None;
    let _: Option<Program> = None;
    let _ = What::File(vec![]);
    for l in &lines { println!("{l}"); }
    println!("\nWRONG: {wrong}");
}
fn thing(t: &Thing) -> String { match t { Thing::Path(p) => show(p), Thing::Key(k) => shimatsu_core::reg::known(k), Thing::Value(k, v) => format!("{} = {}", shimatsu_core::reg::known(k), show(v)), Thing::Service(s) => format!("service {s}"), Thing::Task(s) => format!("task {s}") } }

// ---- where a real removal's time goes, stage by stage ----

/// `time <name>`: removes one installed program the way the window does, quietly, and times each stage: the looks at
/// this PC before, saving its settings, its uninstaller and everything it started, the settling, the looks after, and
/// putting what stayed into the box. Into C:\out\timing-<name>-<seconds>.txt.
fn timing(args: &[String]) {
    let want = args.get(1).map(|s| s.to_lowercase()).unwrap_or_default();
    let t0 = Instant::now();
    let mut lines: Vec<String> = vec![];
    let mut say = |s: String| { let s = format!("{:>9.3} s  {s}", t0.elapsed().as_secs_f64()); println!("{s}"); lines.push(s); };
    fn took<T>(f: impl FnOnce() -> T) -> (T, f64) { let s = Instant::now(); let r = f(); (r, s.elapsed().as_secs_f64()) }
    let (t, d) = took(|| World::here().unwrap()); say(format!("World::here: {d:.3} s"));
    let (all, d) = took(|| list::all(&t)); say(format!("list::all: {d:.3} s, {} programs", all.len()));
    let Some(p) = all.into_iter().find(|p| p.name.to_lowercase().contains(&want)) else { say(format!("no program called like {want}")); return };
    say(format!("{} {} | {:?} | home {:?}", p.name, p.version, p.from, p.home.as_ref().map(|h| show(h))));
    let (_, d) = took(|| shimatsu_list::find::Scan::new(&t)); say(format!("Scan::new alone: {d:.3} s"));
    let (b, d) = took(|| remove::before(&p, &t)); say(format!("before (both looks and matching): {d:.3} s, {} settings", b.settings.len()));
    let mut v = Vault::open(&w(r"C:\ProgramData\Shimatsu\Timing"), true, Box::new(World::here)).unwrap();
    let (saved, d) = took(|| remove::save(&mut v, &p, &b, now())); say(format!("settings into the box: {d:.3} s ({:?})", saved.map(|s| s.is_some())));
    let way = remove::way(&p, true);
    say(format!("way: {way:?}"));
    let started = Instant::now();
    let Way::Own { line, .. } = &way else { say("not an uninstaller of its own; stopping".into()); return };
    let run::Start::Ok(mut r) = remove::start(line) else { say("couldn't start it".into()); return };
    let (mut root_end, mut last) = (None, Vec::<String>::new());
    while r.busy() {
        if root_end.is_none() && r.code().is_some() { root_end = Some(started.elapsed().as_secs_f64()); say(format!("its first process ended, code {:?}", r.code())); }
        let now_running = r.running();
        if now_running != last { say(format!("running: {now_running:?}")); last = now_running; }
        if started.elapsed() > Duration::from_secs(1800) { say("still running after 30 minutes; stopped".into()); r.stop(); break; }
        std::thread::sleep(Duration::from_millis(100));
    }
    say(format!("uninstaller and everything it started: {:.3} s (first process {:?} s), code {:?}", started.elapsed().as_secs_f64(), root_end, r.code()));
    let (busy, d) = took(|| { std::thread::sleep(Duration::from_millis(800)); r.busy() }); say(format!("settling and one more look: {d:.3} s, busy {busy}"));
    let (there, d) = took(|| remove::still_there(&p)); say(format!("still installed? {there} ({d:.3} s)"));
    let (t2, d) = took(|| World::here().unwrap()); say(format!("World::here again: {d:.3} s"));
    let (found, d) = took(|| remove::leftovers(&p, &b, &t2)); say(format!("leftovers (both looks and matching): {d:.3} s, {} found, {} ticked", found.len(), found.iter().filter(|f| f.ticked).count()));
    let (_, d) = took(|| shimatsu_list::find::Scan::new(&t2)); say(format!("  of which the places alone: {d:.3} s"));
    let (_, d) = took(|| list::all(&t2)); say(format!("  and the program list alone: {d:.3} s"));
    for f in &found { say(format!("  {} {:?} {:?}: {} ({} files, {} bytes)", if f.ticked { "[x]" } else { "[ ]" }, f.group, f.kind, thing(&f.thing), f.files, f.bytes)); }
    if found.iter().any(|f| f.ticked) {
        let (c, d) = took(|| remove::clean(&mut v, &p, &b, &found, now()));
        say(format!("into the box: {d:.3} s, {} bytes ticked, {:?}", found.iter().filter(|f| f.ticked).map(|f| f.bytes).sum::<u64>(), c.map(|c| c.1.len())));
    }
    say(format!("all: {:.3} s", t0.elapsed().as_secs_f64()));
    let _ = fs::write(format!(r"C:\out\timing-{}-{}.txt", want.replace(' ', "_"), now()), lines.join("\n"));
}

// ---- Scoop and Chocolatey, as the window removes them ----

/// `packages`: every Scoop and Chocolatey package installed in here goes the way the window takes: Scoop by its own
/// script from this account, Chocolatey through the helper's one command. Then: gone, what Chocolatey noted gone too,
/// and nothing inside the tools' own folders offered.
fn packages_trial() {
    use list::packages::{self as pk, Area, Manager};
    use shimatsu_remove::helper::Helper;
    let mut wrong = 0;
    let t = World::here().unwrap();
    println!("roots: {:?}", pk::roots());
    let areas = pk::areas();
    println!("protected: {areas:?}");
    println!("choco.exe: {:?}", remove::choco());
    // As the window lists them: Windows' list, and the packages beside it.
    let packages: Vec<Program> = pk::installed();
    println!("{} packages: {:?}", packages.len(), packages.iter().map(|p| (&p.name, &p.from, p.guarded)).collect::<Vec<_>>());
    let mut helper: Option<Helper> = None;
    for p in &packages {
        let list::From::Managed(m, id) = &p.from else { continue };
        println!("\n== {} ({:?} {id})", p.name, m);
        let names = if *m == Manager::Chocolatey { pk::chocolatey_entries(id) } else { vec![] };
        let linked: Vec<(Program, remove::Before)> = list::all(&t).into_iter().filter(|e| e.keys.iter().any(|k| show(k).rsplit('\\').next().is_some_and(|n| names.contains(&n.to_lowercase())))).map(|e| { let b = remove::before(&e, &t); (e, b) }).collect();
        println!("  Chocolatey noted {names:?}; in Windows' list: {:?}", linked.iter().map(|l| &l.0.name).collect::<Vec<_>>());
        if !names.is_empty() && linked.is_empty() { wrong += 1; println!("  WRONG: noted entries not matched"); }
        let b = remove::before(p, &t);
        let way = remove::way(p, true);
        println!("  way: {way:?}");
        if way != Way::Managed(*m, id.clone()) { wrong += 1; println!("  WRONG: not through its tool"); continue; }
        let t0 = Instant::now();
        let code = match m {
            Manager::Scoop => match remove::start_scoop(id) {
                run::Start::Ok(mut r) => { r.own(&[]); let hung = wait(&mut r, 300); if let Some(h) = hung { wrong += 1; println!("  WRONG: {h}"); } r.code() }
                s => { wrong += 1; println!("  WRONG: scoop didn't start: {}", match s { run::Start::Missing => "missing".into(), run::Start::NeedsAdmin => "needs admin".into(), run::Start::Failed(e) => e, _ => String::new() }); continue }
            },
            Manager::Chocolatey => {
                if helper.as_mut().is_none_or(|h| !h.alive()) { helper = Helper::start().map_err(|e| println!("  WRONG: helper: {e}")).ok(); }
                let Some(h) = helper.as_mut() else { wrong += 1; continue };
                match h.choco(id) {
                    Ok(n) => {
                        let mut last = (true, None, vec![]);
                        while last.0 && t0.elapsed() < Duration::from_secs(300) { last = h.state(n).unwrap_or((false, None, vec![])); std::thread::sleep(Duration::from_millis(250)); }
                        last.1
                    }
                    Err(e) => { wrong += 1; println!("  WRONG: the helper refused: {e}"); continue }
                }
            }
        };
        println!("  {:?} ran {:.1} s, ended with {code:?}, an end: {}", m, t0.elapsed().as_secs_f32(), remove::managed_ended(code));
        std::thread::sleep(Duration::from_millis(800));
        let there = remove::still_there(p);
        let left: Vec<String> = linked.iter().filter(|(e, _)| remove::still_there(e)).map(|(e, _)| e.name.clone()).collect();
        println!("  package still there: {there}; noted entries still listed: {left:?}");
        if there || !left.is_empty() || !remove::managed_ended(code) { wrong += 1; println!("  WRONG: not removed"); continue; }
        let t2 = World::here().unwrap();
        let mut found = remove::leftovers(p, &b, &t2);
        for (e, eb) in &linked { remove::merge(&mut found, remove::leftovers(e, eb, &t2)); }
        for f in &found {
            let a = if let Thing::Path(x) = &f.thing { pk::area(&show(x), &areas) } else { None };
            println!("  {} {:?} {:?}: {} ({} files) {:?}", if f.ticked { "[x]" } else { "[ ]" }, f.group, f.kind, thing(&f.thing), f.files, a);
            if matches!(a, Some(Area::Tool)) || (matches!(a, Some(Area::Persist)) && f.ticked) { wrong += 1; println!("  WRONG: the tool's own folder offered"); }
        }
    }
    println!("\n{} wrong", wrong);
}

// ---- real programs, only ever run in here ----

/// How each setup installs without questions.
fn setup_line(f: &str) -> String {
    let p = format!(r"C:\in\real\{f}");
    let low = f.to_lowercase();
    if low.ends_with(".msi") { return format!("\"C:\\Windows\\System32\\msiexec.exe\" /i \"{p}\" /qn /norestart"); }
    let inno = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-";
    let rest = if low.starts_with("audacity") || low.starts_with("gimp") || low.starts_with("winmerge") || low.starts_with("git-") || low.starts_with("greenshot") { inno.to_string() }
        else if low.starts_with("sharex") { format!("{inno} /NORUN") }
        else if low.starts_with("vscode") { format!("{inno} /MERGETASKS=!runcode") }
        else if low.starts_with("python") { "/quiet".into() }
        else if low.starts_with("sumatra") { "-install -s -all-users".into() }
        else { "/S".into() };
    format!("\"{p}\" {rest}")
}
fn wait(r: &mut run::Running, limit: u64) -> Option<String> {
    let t0 = Instant::now();
    while r.busy() {
        if t0.elapsed() > Duration::from_secs(limit) { let s = format!("still running after {limit} s: {:?}", r.running()); r.stop(); return Some(s); }
        std::thread::sleep(Duration::from_millis(250));
    }
    None
}
/// Every file below a folder, with its size, to hold against what undo gives back.
fn files(p: &Path, out: &mut Vec<(String, u64)>) {
    let Ok(m) = fs::symlink_metadata(p) else { return };
    if m.is_dir() { if let Ok(rd) = fs::read_dir(p) { for e in rd.flatten() { files(&e.path(), out); } } } else { out.push((p.display().to_string().to_uppercase(), m.len())); }
}
fn picture(found: &[shimatsu_list::find::Found], t: &World) -> Vec<String> {
    let mut v = vec![];
    for f in found.iter().filter(|f| f.ticked) {
        match &f.thing {
            Thing::Path(p) => { let mut o = vec![]; files(Path::new(&show(p)), &mut o); o.sort(); v.push(format!("{o:?}")); }
            Thing::Key(k) => v.push(format!("{:?}", Node::read(None, k, Rights { admin: true }).ok())),
            Thing::Value(k, n) => v.push(format!("{:?}", Key::open(None, k, Rights { admin: true }, false).and_then(|k| k.values()).map(|vs| vs.into_iter().filter(|x| up(&x.name) == up(n)).map(|x| format!("{:?}", x.data)).collect::<Vec<_>>()).ok())),
            _ => {}
        }
    }
    let _ = t;
    v
}

fn real() {
    let t = World::here().unwrap();
    let mut lines: Vec<String> = vec![];
    let mut wrong = 0;
    let say = |s: String, lines: &mut Vec<String>| { println!("{s}"); lines.push(s); };
    let before_all: Vec<Vec<Name>> = list::all(&t).into_iter().map(|p| p.keys).collect();
    let mut setups: Vec<String> = fs::read_dir(r"C:\in\real").unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    setups.sort_by_key(|s| s.to_lowercase());
    let only: Vec<String> = std::env::args().skip(2).map(|a| a.to_lowercase()).collect();
    if !only.is_empty() { setups.retain(|s| only.iter().any(|o| s.to_lowercase().starts_with(o))); }
    say(format!("Installing {} programs", setups.len()), &mut lines);
    for f in &setups {
        let t0 = Instant::now();
        match run::start(&setup_line(f)) {
            run::Start::Ok(mut r) => { let hung = wait(&mut r, 600); say(format!("  {f}: {:.0} s, ended with {:?}{}", t0.elapsed().as_secs_f32(), r.code(), hung.map(|h| format!(" ({h})")).unwrap_or_default()), &mut lines); }
            _ => say(format!("  {f}: couldn't start"), &mut lines),
        }
    }
    let installed: Vec<Program> = list::all(&t).into_iter().filter(|p| !before_all.contains(&p.keys)).collect();
    say(format!("\n{} new entries:", installed.len()), &mut lines);
    for p in &installed { say(format!("  {} | {:?} | {:?} | hidden {:?} | only me {} | home {:?}", p.name, p.from, p.role, p.hidden.is_some(), p.only_me, p.home.as_ref().map(|h| show(h))), &mut lines); }

    // Used once, so they write their settings like they would for anyone.
    say("\nOpening each once".into(), &mut lines);
    for p in installed.iter().filter(|p| p.hidden.is_none()) {
        let exe = p.icon.split(',').next().unwrap_or("").trim().trim_matches('"').to_string();
        if !exe.to_lowercase().ends_with(".exe") || exe.to_lowercase().contains("unins") || !Path::new(&exe).exists() { continue; }
        if let run::Start::Ok(mut r) = run::start(&format!("\"{exe}\"")) { std::thread::sleep(Duration::from_secs(8)); r.busy(); r.stop(); say(format!("  {}: opened {exe}", p.name), &mut lines); }
    }
    std::thread::sleep(Duration::from_secs(2));

    let mut v = Vault::open(&w(r"C:\ProgramData\Shimatsu\RealTrial"), true, Box::new(World::here)).unwrap();
    let mut left = installed.clone();
    for p in installed.iter().filter(|p| p.hidden.is_none() && matches!(p.role, shimatsu_list::Role::Own)) {
        left.retain(|o| o.keys != p.keys);
        say(format!("\n== {} {} ({})", p.name, p.version, if p.only_me { "only me" } else { "everyone" }), &mut lines);
        // Something of it may still run; a person would close it first.
        if let Some(h) = &p.home { cmd(&format!("powershell -NoProfile -Command \"Get-Process | ? {{ $_.Path -like '{}\\*' }} | Stop-Process -Force\"", show(h))); }
        let b = remove::before(p, &t);
        let saved = remove::save(&mut v, p, &b, now());
        say(format!("  {} of its programs known, {} registry things saved before ({:?})", b.who.exes.len(), b.settings.len(), saved.as_ref().map(|s| s.is_some())), &mut lines);
        let way = remove::way(p, true);
        say(format!("  way: {way:?}"), &mut lines);
        let t0 = Instant::now();
        if !remove::still_there(p) { say("  already gone, with an earlier one".into(), &mut lines); } else { match &way {
            Way::Own { line, .. } => match remove::start(line) {
                run::Start::Ok(mut r) => { r.own(&remove::own_files(&b, line)); let hung = wait(&mut r, 300); say(format!("  ran {:.1} s, ended with {:?}{}", t0.elapsed().as_secs_f32(), r.code(), hung.map(|h| format!(" ({h})")).unwrap_or_default()), &mut lines); }
                run::Start::NeedsAdmin => say("  needs administrator".into(), &mut lines),
                run::Start::Missing => say("  its uninstaller is missing".into(), &mut lines),
                run::Start::Failed(e) => say(format!("  couldn't start: {e}"), &mut lines),
            },
            Way::Store(f) => say(format!("  store: {:?}", remove::remove_store(f)), &mut lines),
            w => say(format!("  {w:?}"), &mut lines),
        } }
        std::thread::sleep(Duration::from_secs(2));
        let there = remove::still_there(p);
        say(format!("  still installed: {there}"), &mut lines);
        if there { wrong += 1; say("  WRONG: its uninstaller didn't remove it".into(), &mut lines); continue; }

        let found = remove::leftovers(p, &b, &t);
        // Who is "called the same"?
        let first = p.name.split(' ').next().unwrap_or("").to_lowercase();
        for o in list::all(&t).iter().filter(|o| o.name.to_lowercase().contains(&first)) { say(format!("  still listed: {} | {:?} | {:?}", o.name, o.from, o.keys.iter().map(|k| show(k)).collect::<Vec<_>>()), &mut lines); }
        for f in &found { say(format!("  {} {:?} {:?}: {} ({} files, {} bytes) | {}", if f.ticked { "[x]" } else { "[ ]" }, f.group, f.kind, thing(&f.thing), f.files, f.bytes, f.says), &mut lines); }
        // Nothing ticked may belong to a program that is still installed.
        let homes: Vec<(String, Name)> = left.iter().chain(list::all(&t).iter().filter(|o| !installed.iter().any(|i| i.keys == o.keys))).filter_map(|o| o.home.as_ref().map(|h| (o.name.clone(), up(h)))).collect();
        for f in found.iter().filter(|f| f.ticked) {
            if let Thing::Path(x) = &f.thing { let x = up(x); for (n, h) in &homes { if x.starts_with(h.as_slice()) || h.starts_with(&x) { wrong += 1; say(format!("  WRONG: ticked {} is {n}'s", show(&x)), &mut lines); } } }
        }
        if !found.iter().any(|f| f.ticked) { say("  nothing certain stayed behind".into(), &mut lines); continue; }
        let pic = picture(&found, &t);
        match remove::clean(&mut v, p, &b, &found, now()) {
            Ok((j, skipped)) => {
                for (f, why) in &skipped { say(format!("  stays: {} ({why})", thing(&f.thing)), &mut lines); }
                let job = &v.jobs[j];
                for i in &job.items { if let State::Stays(why) = &i.state { say(format!("  didn't go: {} ({why})", i.what), &mut lines); } }
                say(format!("  boxed {} things, {:.1} MB", job.boxed().count(), job.size() as f64 / 1048576.0), &mut lines);
                let id = job.id.clone();
                let back = v.undo(&id, None, Clash::Ask, now()).unwrap();
                let bad: Vec<_> = back.iter().filter(|(_, r)| r.is_err()).collect();
                if !bad.is_empty() { wrong += 1; say(format!("  WRONG: undo {bad:?}"), &mut lines); }
                if picture(&found, &t) != pic { wrong += 1; say("  WRONG: undo didn't bring back exactly the same".into(), &mut lines); } else { say("  undo brought back exactly the same".into(), &mut lines); }
                // And away again, as a person would after looking.
                let _ = remove::clean(&mut v, p, &b, &found, now());
            }
            Err(e) => { wrong += 1; say(format!("  WRONG: clean failed: {e}"), &mut lines); }
        }
    }
    println!("\nWRONG: {wrong}");
    let _ = fs::write(r"C:\out\real.txt", lines.join("\n") + &format!("\nWRONG: {wrong}\n"));
}

/// The administrator helper: it starts, takes a made-up program's folder and key into its own box, lists it, gives it back.
/// Another program can't use its pipe.
fn helper_trial() {
    use shimatsu_remove::helper::Helper;
    let mut wrong = 0;
    let home = r"C:\Program Files\Shimatsu Helper Trial";
    let key = r"HKLM\Software\Shimatsu Helper Trial";
    let _ = fs::remove_dir_all(home);
    put(&format!(r"{home}\app.exe"), "made up");
    put(&format!(r"{home}\data\a.bin"), &"a".repeat(10_000));
    reg(key, "Size", "REG_DWORD", "3");
    let t = World::here().unwrap();
    let native = shimatsu_core::reg::native(key, &t.sid).unwrap();
    let before = Node::read(None, &native, Rights { admin: true }).ok();
    if before.is_none() { wrong += 1; println!("WRONG: the made-up key can't be read"); }
    let mut h = match Helper::start() { Ok(h) => h, Err(e) => { println!("WRONG: helper didn't start: {e}"); return; } };
    println!("helper started, alive {}", h.alive());
    // Nobody else gets in: the pipe takes one client, and only the window that started it.
    let others = cmd(r#"powershell -NoProfile -Command "[IO.Directory]::GetFiles('\\.\pipe\') | ? { $_ -like '*Shimatsu-*' } | % { try { $c = New-Object IO.Pipes.NamedPipeClientStream('.', ($_ -replace '^.*\\',''), 'InOut'); $c.Connect(1500); 'GOT IN' } catch { 'kept out' } }""#);
    println!("another program: {}", others.trim());
    if others.contains("GOT IN") { wrong += 1; println!("WRONG: another program got in"); }
    let items = vec![Item::new(What::File(w(home)), false, "Its folder"), Item::new(What::Key(native.clone()), false, "Its settings")];
    match h.clean("Shimatsu Helper Trial, what stayed behind", &w("Shimatsu Helper Trial"), &items) {
        Ok((id, n, b, stays)) => {
            println!("boxed {n} things, {b} bytes, job {id}, stays {stays:?}");
            if n != 2 || Path::new(home).exists() || Key::open(None, &native, Rights { admin: true }, false).is_ok() { wrong += 1; println!("WRONG: not everything went"); }
            let jobs = h.jobs().unwrap_or_default();
            println!("jobs: {:?}", jobs.iter().map(|j| (&j.id, &j.title, j.things)).collect::<Vec<_>>());
            if !jobs.iter().any(|j| j.id == id) { wrong += 1; println!("WRONG: job not listed"); }
            let errs = h.undo(&id, false).map_or_else(|e| vec![e], |b| b.wrong);
            println!("undo: {errs:?}");
            if !errs.is_empty() || !Path::new(&format!(r"{home}\data\a.bin")).exists() || Node::read(None, &native, Rights { admin: true }).ok() != before { wrong += 1; println!("WRONG: undo didn't bring it back"); }
        }
        Err(e) => { wrong += 1; println!("WRONG: clean: {e}"); }
    }
    // Settings for everyone, saved before an uninstaller deletes them, come back out of the helper's box.
    match h.save("Shimatsu Helper Trial", &w("Shimatsu Helper Trial"), &items[1..]) {
        Ok((id, 1, ..)) => {
            let kept = Key::open(None, &native, Rights { admin: true }, false).is_ok();
            cmd(&format!("reg delete \"{key}\" /f"));
            let back = h.undo(&id, false);
            let same = Node::read(None, &native, Rights { admin: true }).ok() == before;
            println!("saved settings: left alone {kept}, undo {back:?}, the same {same}");
            if !kept || !same || !back.as_ref().is_ok_and(|b| b.done == 1) { wrong += 1; println!("WRONG: saved settings"); }
            let again = h.undo(&id, false);
            if !again.as_ref().is_ok_and(|b| b.done == 0 && b.wrong.is_empty()) { wrong += 1; println!("WRONG: a second undo: {again:?}"); }
        }
        r => { wrong += 1; println!("WRONG: save: {r:?}"); }
    }
    if h.save("x", &[], &items[..1]).is_ok_and(|r| r.1 > 0) { wrong += 1; println!("WRONG: it saved a folder"); }
    // Something newer in the way: said, and swapped when the person wants that.
    match h.clean("Shimatsu Swap Trial", &w("Shimatsu Helper Trial"), &items[..1]) {
        Ok((id, 1, ..)) => {
            put(&format!(r"{home}\new.txt"), "newer");
            let first = h.undo(&id, false);
            let stayed = Path::new(&format!(r"{home}\new.txt")).exists();
            let second = h.undo(&id, true);
            let old = Path::new(&format!(r"{home}\data\a.bin")).exists() && !Path::new(&format!(r"{home}\new.txt")).exists();
            println!("newer in the way: {first:?}, left alone {stayed}; swapped: {second:?}, the old one back {old}");
            if !first.is_ok_and(|b| b.taken == 1 && b.done == 0) || !stayed || !second.is_ok_and(|b| b.done == 1) || !old { wrong += 1; println!("WRONG: swap"); }
        }
        r => { wrong += 1; println!("WRONG: clean for swap: {r:?}"); }
    }
    // Its box empties itself too, but only by the choices Settings has, and only days after it noted that the time is up. The sandbox sets its clock right again after a
    // while, so the clock is looked at again after each question.
    let secs = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    match h.clean("Shimatsu Tidy Trial", &w("Shimatsu Helper Trial"), &items) {
        Ok((id, 2, ..)) => {
            let there = |h: &mut Helper| h.jobs().unwrap_or_default().iter().any(|j| j.id == id);
            let start = secs();
            for d in [0, 1, 6, 7, 30, 90] { h.tidy(d); if !there(&mut h) { wrong += 1; println!("WRONG: {d} days emptied what came in just now"); } }
            for (d, after, gone) in [(0u64, 40u64, false), (1, 40, false), (90, 40, false), (30, 40, false), (30, 44, true)] {
                let mut sure = false;
                for _ in 0..5 {
                    cmd("powershell -NoProfile -Command \"Set-Date ([DateTimeOffset]::FromUnixTimeSeconds(START).LocalDateTime.AddDays(AFTER))\"".replace("START", &start.to_string()).replace("AFTER", &after.to_string()).as_str());
                    let a = secs(); h.tidy(d); let b = secs();
                    if a > start + (after - 1) * 86400 && b > start + (after - 1) * 86400 { sure = true; break; }
                }
                let now = there(&mut h);
                println!("{after} days later, tidy {d}: clock moved {sure}, still in the box {now}");
                if !sure || now == gone { wrong += 1; println!("WRONG: tidy {d}"); }
            }
            cmd(&format!("powershell -NoProfile -Command \"Set-Date ([DateTimeOffset]::FromUnixTimeSeconds({}).LocalDateTime)\"", start + 60));
        }
        r => { wrong += 1; println!("WRONG: clean for tidy: {r:?}"); }
    }
    // Something the rules refuse stays refused through the helper too.
    match h.clean("Windows", &[], &[Item::new(What::File(w(r"C:\Windows\System32\drivers")), true, "trick")]) {
        Ok((_, n, _, stays)) => { println!("Windows folder: boxed {n}, stays {stays:?}"); if n > 0 { wrong += 1; println!("WRONG: it took part of Windows"); } }
        Err(e) => println!("Windows folder refused: {e}"),
    }
    // Starting an uninstaller: only one a program's own entry for everyone names, read by the helper itself.
    let ph = r"C:\Program Files\Shimatsu Run Trial";
    let pk = format!(r"HKLM\{UNINSTALL}\Shimatsu RunTrial");
    let _ = fs::remove_dir_all(ph);
    fs::create_dir_all(ph).unwrap();
    put(&format!(r"{ph}\runtrial.exe"), "made up");
    fs::copy(r"C:\in\fakeunins.exe", format!(r"{ph}\uninstall.exe")).unwrap();
    reg(&pk, "DisplayName", "REG_SZ", "Shimatsu Run Trial");
    reg(&pk, "InstallLocation", "REG_SZ", ph);
    reg(&pk, "UninstallString", "REG_SZ", &format!("\"{ph}\\uninstall.exe\" plain \"{ph}\" \"{pk}\""));
    let pn = shimatsu_core::reg::native(&pk, &t.sid).unwrap();
    match h.run(&pn, true, &["runtrial.exe".into()]) {
        Ok(id) => {
            let t0 = Instant::now();
            let mut last = (true, None, vec![]);
            while last.0 && t0.elapsed() < Duration::from_secs(30) { last = h.state(id).unwrap_or((false, None, vec![])); std::thread::sleep(Duration::from_millis(200)); }
            h.done(id);
            let gone = !Path::new(&format!(r"{ph}\\runtrial.exe")).exists() && Key::open(None, &pn, Rights { admin: true }, false).is_err();
            println!("run through the helper: {:.1} s, ended with {:?}, gone {gone}", t0.elapsed().as_secs_f32(), last.1);
            if !gone || last.1 != Some(0) { wrong += 1; println!("WRONG: the uninstaller didn't do its work"); }
        }
        Err(e) => { wrong += 1; println!("WRONG: run: {e}"); }
    }
    // What a tricked window might send: a key of the person's own, any other key, one that isn't there.
    let mine = format!(r"HKCU\{UNINSTALL}\Shimatsu RunMine");
    reg(&mine, "DisplayName", "REG_SZ", "Shimatsu Run Mine");
    reg(&mine, "UninstallString", "REG_SZ", r"C:\Windows\System32\cmd.exe /c echo tricked > C:\tricked.txt");
    for k in [shimatsu_core::reg::native(&mine, &t.sid).unwrap(), w(r"\REGISTRY\MACHINE\SOFTWARE\Shimatsu Helper Trial"), w(r"\REGISTRY\MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Nothing Here")] {
        match h.run(&k, true, &[]) { Ok(id) => { wrong += 1; println!("WRONG: it ran {} ({id})", show(&k)); } Err(e) => println!("refused {}: {e}", show(&k)) }
    }
    std::thread::sleep(Duration::from_secs(1));
    if Path::new(r"C:\tricked.txt").exists() { wrong += 1; println!("WRONG: the trick worked"); }
    cmd(&format!("reg delete \"{mine}\" /f"));
    drop(h);
    println!("\nWRONG: {wrong}");
}

/// A made-up program that leaves two services and two scheduled tasks behind, one service running.
/// They must be found, go into the box, come back exactly as they were, and go again. Windows' own must never go.
fn services_trial() {
    let (mut wrong, mut lines) = (0, Vec::<String>::new());
    let mut bad = |s: String, lines: &mut Vec<String>| { wrong += 1; lines.push(format!("  WRONG: {s}")); };
    let h = r"C:\Program Files\Kawa Sync";
    let k = format!(r"HKLM\{UNINSTALL}\Shimatsu KawaSync");
    // Away with an earlier run.
    for s in ["KawaSync", "KawaUpdate", "KawaWin"] { cmd(&format!("sc stop {s}")); cmd(&format!("sc delete {s}")); }
    for t in [r"\Kawa Sync\Kawa Update", r"\Kawa Sync Tray"] { cmd(&format!("schtasks /delete /tn \"{t}\" /f")); }
    std::thread::sleep(Duration::from_secs(1));
    let _ = fs::remove_dir_all(h);
    let _ = fs::remove_dir_all(r"C:\ProgramData\Shimatsu\ServiceTrial");

    fs::create_dir_all(h).unwrap();
    for f in ["kawasvc.exe", "kawasync.exe"] { fs::copy(r"C:\in\fakeunins.exe", format!(r"{h}\{f}")).unwrap(); }
    put(&format!(r"{h}\data.bin"), &"k".repeat(30_000));
    reg(&k, "DisplayName", "REG_SZ", "Kawa Sync");
    reg(&k, "Publisher", "REG_SZ", "Shimatsu Trial");
    reg(&k, "InstallLocation", "REG_SZ", h);
    reg(&k, "UninstallString", "REG_SZ", &format!(r"{h}\uninstall.exe"));
    lines.push(cmd(&format!(r#"sc create KawaSync binPath= "\"{h}\kawasvc.exe\" service" start= auto DisplayName= "Kawa Sync Service""#)).trim().to_string());
    cmd(r#"sc description KawaSync "Keeps Kawa Sync's folders in step.""#);
    cmd(r#"sc failure KawaSync reset= 86400 actions= restart/60000"#);
    reg(r"HKLM\SYSTEM\CurrentControlSet\Services\KawaSync\Parameters", "Folder", "REG_SZ", &format!(r"{h}\data"));
    lines.push(cmd(&format!(r#"sc create KawaUpdate binPath= "\"{h}\kawasync.exe\" --update" start= demand obj= "NT AUTHORITY\LocalService""#)).trim().to_string());
    lines.push(cmd("sc start KawaSync").lines().find(|l| l.contains("STATE")).unwrap_or("not started").trim().to_string());
    lines.push(cmd(&format!(r#"schtasks /create /tn "\Kawa Sync\Kawa Update" /tr "\"{h}\kawasync.exe\" --update" /sc daily /st 03:00 /ru SYSTEM /f"#)).trim().to_string());
    lines.push(cmd(&format!(r#"schtasks /create /tn "\Kawa Sync Tray" /tr "\"{h}\kawasync.exe\" --tray" /sc onlogon /it /f"#)).trim().to_string());
    // A made-up service that runs inside Windows' own svchost: it must never be taken.
    cmd(r#"sc create KawaWin binPath= "C:\Windows\System32\svchost.exe -k KawaWin" start= demand"#);

    let picture = || {
        let mut s = String::new();
        for n in ["KawaSync", "KawaUpdate"] {
            s += &cmd(&format!("sc qc {n} 4096"));
            s += &cmd(&format!("sc qdescription {n}"));
            s += &cmd(&format!("sc qfailure {n}"));
            s += &cmd(&format!(r"reg query HKLM\SYSTEM\CurrentControlSet\Services\{n} /s"));
        }
        for t in [r"\Kawa Sync\Kawa Update", r"\Kawa Sync Tray"] { s += &cmd(&format!("schtasks /query /tn \"{t}\" /xml")); }
        s
    };
    let running = || cmd("sc query KawaSync").contains("RUNNING");
    let before_pic = picture();
    lines.push(format!("running before: {}", running()));
    if !running() { bad("the made-up service didn't start".into(), &mut lines); }

    let t = World::here().unwrap();
    let Some(prog) = list::all(&t).into_iter().find(|x| x.name == "Kawa Sync") else { println!("Kawa Sync isn't in the list"); return };
    let before = remove::before(&prog, &t);
    // Its uninstaller ran: the entry is gone, everything else stayed. The service still holds its file.
    cmd(&format!("reg delete \"{k}\" /f"));
    let found = remove::leftovers(&prog, &before, &t);
    for f in &found { lines.push(format!("  found {:?} {:?} ticked {}: {} | {}", f.kind, f.group, f.ticked, thing(&f.thing), f.says)); }
    let has = |x: &dyn Fn(&Thing) -> bool| found.iter().any(|f| f.ticked && x(&f.thing));
    for s in ["KawaSync", "KawaUpdate"] { if !has(&|t| matches!(t, Thing::Service(n) if n == s)) { bad(format!("service {s} not found and ticked"), &mut lines); } }
    for p in [r"\Kawa Sync\Kawa Update", r"\Kawa Sync Tray"] { if !has(&|t| matches!(t, Thing::Task(n) if n == p)) { bad(format!("task {p} not found and ticked"), &mut lines); } }
    if found.iter().any(|f| matches!(&f.thing, Thing::Service(n) if n == "KawaWin")) { bad("Windows' kind of service was offered".into(), &mut lines); }

    let mut v = Vault::open(&w(r"C:\ProgramData\Shimatsu\ServiceTrial"), true, Box::new(World::here)).unwrap();
    let (j, _) = remove::clean(&mut v, &prog, &before, &found, now()).unwrap();
    for i in &v.jobs[j].items { lines.push(format!("  {:?}: {}", i.state, i.what)); if let State::Stays(why) = &i.state { bad(format!("stayed: {} ({why})", i.what), &mut lines); } }
    let gone = |l: &mut Vec<String>| {
        let mut ok = true;
        for n in ["KawaSync", "KawaUpdate"] { if !cmd(&format!("sc query {n}")).contains("1060") { l.push(format!("  still there: service {n}")); ok = false; } }
        for p in [r"\Kawa Sync\Kawa Update", r"\Kawa Sync Tray"] { if cmd(&format!("schtasks /query /tn \"{p}\"")).contains(&p[p.rfind('\\').unwrap() + 1..]) { l.push(format!("  still there: task {p}")); ok = false; } }
        if Path::new(h).exists() { l.push("  still there: its folder".into()); ok = false; }
        ok
    };
    if !gone(&mut lines) { bad("not all of it went".into(), &mut lines); } else { lines.push("all of it is gone, the folder too".into()); }
    if cmd("tasklist /fi \"imagename eq kawasvc.exe\"").contains("kawasvc") { bad("the service's program still runs".into(), &mut lines); }
    for f in ["0.reg", "0.key"] { let n = fs::read_dir(r"C:\ProgramData\Shimatsu\ServiceTrial").unwrap().flatten().map(|d| d.path().join(f)).filter(|p| p.exists()).count(); if n == 0 { bad(format!("no {f} in the box"), &mut lines); } }

    let id = v.jobs[j].id.clone();
    let back = v.undo(&id, None, Clash::Ask, now()).unwrap();
    for (n, r) in &back { if let Err(e) = r { bad(format!("undo {n}: {e}"), &mut lines); } }
    std::thread::sleep(Duration::from_secs(2));
    let after_pic = picture();
    if after_pic != before_pic {
        bad("undo didn't bring back exactly the same".into(), &mut lines);
        for (a, b) in before_pic.lines().zip(after_pic.lines()) { if a != b { lines.push(format!("    before: {a}\n    after:  {b}")); } }
    } else { lines.push("undo brought back exactly the same: settings, description, restart rule, key, both tasks".into()); }
    if !running() { bad("the service didn't run again after undo".into(), &mut lines); } else { lines.push("the service runs again".into()); }

    // And once more, to leave it clean.
    let found = remove::leftovers(&prog, &before, &t);
    let (j, _) = remove::clean(&mut v, &prog, &before, &found, now()).unwrap();
    let stays = v.jobs[j].items.iter().filter(|i| matches!(i.state, State::Stays(_))).count();
    if stays > 0 || !gone(&mut lines) { bad("the second time, not all of it went".into(), &mut lines); } else { lines.push("gone again".into()); }

    // Windows' own, and odd names: each must stay, with its reason.
    let tests = [What::Service(w("Spooler")), What::Service(w("KawaWin")), What::Service(w(r"Kawa\Sync")), What::Task(w(r"\Microsoft\Windows\Defrag\ScheduledDefrag")), What::Task(w("Kawa Sync Tray")), What::Task(w(r"\..\Kawa"))];
    let items: Vec<Item> = tests.iter().map(|x| Item::new(x.clone(), true, "test")).collect();
    let j = v.remove("Refusals", None, items, now()).unwrap();
    for i in &v.jobs[j].items { match &i.state { State::Stays(why) => lines.push(format!("  refused {}: {why}", i.what)), s => bad(format!("{} was {s:?}", i.what), &mut lines) } }
    if !cmd("sc query Spooler").contains("RUNNING") { bad("the print service stopped".into(), &mut lines); }
    if !cmd("sc query KawaWin").contains("STOPPED") { bad("KawaWin is gone".into(), &mut lines); }
    if !cmd(r"schtasks /query /tn \Microsoft\Windows\Defrag\ScheduledDefrag").contains("ScheduledDefrag") { bad("Windows' defrag task is gone".into(), &mut lines); }
    // Without administrator rights: the helper's job.
    let mut u = Vault::open(&w(&format!(r"{}\Shimatsu\ServiceTrialUser", env("LOCALAPPDATA"))), false, Box::new(World::here)).unwrap();
    let j = u.remove("No rights", None, vec![Item::new(What::Service(w("KawaWin")), true, "test")], now()).unwrap();
    lines.push(format!("  without rights: {:?}", u.jobs[j].items[0].state));
    if u.jobs[j].items[0].state != State::Stays(shimatsu_core::No::NeedsAdmin.to_string()) { bad("without rights it should need administrator".into(), &mut lines); }
    cmd("sc delete KawaWin");

    for l in &lines { println!("{l}"); }
    println!("\nWRONG: {wrong}");
}

/// A file a program has open: who it is, asked to close, then the folder goes. A service holding a file is never asked.
fn in_use_trial() {
    use shimatsu_remove::held;
    let (mut wrong, mut lines) = (0, Vec::<String>::new());
    let mut bad = |s: String, lines: &mut Vec<String>| { wrong += 1; lines.push(format!("  WRONG: {s}")); };
    let dir = format!(r"{}\Ishi Notes", env("APPDATA"));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(r"C:\ProgramData\Shimatsu\InUseTrial");
    put(&format!(r"{dir}\notes.db"), &"n".repeat(5000));
    put(&format!(r"{dir}\more\settings.ini"), "[x]");
    let picture = || cmd(&format!("dir /s /b \"{dir}\""));
    let before = picture();
    // The made-up program this trial starts itself, and only it is asked to close.
    let mut holder = Command::new(r"C:\in\fakeunins.exe").args(["hold", &format!(r"{dir}\notes.db")]).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(2));
    let who = held::holders(&dir);
    lines.push(format!("holders: {who:?}"));
    if !who.iter().any(|h| h.pid == holder.id() && h.closable) { bad("the program holding it wasn't named".into(), &mut lines); }
    lines.push(format!("says: {}", held::say(&who)));
    let mut v = Vault::open(&w(r"C:\ProgramData\Shimatsu\InUseTrial"), true, Box::new(World::here)).unwrap();
    let j = v.remove("Ishi Notes, what stayed behind", None, vec![Item::new(What::File(w(&dir)), false, "Its settings")], now()).unwrap();
    lines.push(format!("first try: {:?}", v.jobs[j].items[0].state));
    if v.jobs[j].items[0].state != State::Stays(shimatsu_core::No::InUse.to_string()) { bad("it should have stayed, in use".into(), &mut lines); }
    if picture() != before { bad("a failed try changed something".into(), &mut lines); }
    let closed = held::close(&dir);
    std::thread::sleep(Duration::from_millis(500));
    let ended = holder.try_wait().ok().flatten().is_some();
    lines.push(format!("asked to close: {closed}, it ended: {ended}"));
    if !closed || !ended { bad("it wasn't closed".into(), &mut lines); let _ = holder.kill(); }
    let j = v.remove("Ishi Notes, what stayed behind", None, vec![Item::new(What::File(w(&dir)), false, "Its settings")], now()).unwrap();
    lines.push(format!("second try: {:?}", v.jobs[j].items[0].state));
    if v.jobs[j].items[0].state != State::Boxed || Path::new(&dir).exists() { bad("it didn't go the second time".into(), &mut lines); }
    let id = v.jobs[j].id.clone();
    for (n, r) in v.undo(&id, None, Clash::Ask, now()).unwrap() { if let Err(e) = r { bad(format!("undo {n}: {e}"), &mut lines); } }
    if picture() != before { bad("undo didn't bring back the same".into(), &mut lines); } else { lines.push("undo brought back the same".into()); }

    // A service's own program is in use by the service: named, but never asked to close.
    let h = r"C:\Program Files\Ishi Service";
    cmd("sc stop IshiSvc"); cmd("sc delete IshiSvc");
    std::thread::sleep(Duration::from_secs(1));
    let _ = fs::remove_dir_all(h);
    fs::create_dir_all(h).unwrap();
    fs::copy(r"C:\in\fakeunins.exe", format!(r"{h}\ishisvc.exe")).unwrap();
    cmd(&format!(r#"sc create IshiSvc binPath= "\"{h}\ishisvc.exe\" service" start= demand"#));
    cmd("sc start IshiSvc");
    std::thread::sleep(Duration::from_secs(1));
    let who = held::holders(h);
    lines.push(format!("service holders: {who:?}"));
    if who.is_empty() { bad("the service wasn't named".into(), &mut lines); }
    if who.iter().any(|h| h.closable) { bad("a service was called closable".into(), &mut lines); }
    if held::close(h) { bad("it said it closed a service".into(), &mut lines); }
    if !cmd("sc query IshiSvc").contains("RUNNING") { bad("the service was stopped".into(), &mut lines); } else { lines.push("the service still runs".into()); }
    cmd("sc stop IshiSvc"); std::thread::sleep(Duration::from_secs(1)); cmd("sc delete IshiSvc");

    for l in &lines { println!("{l}"); }
    println!("\nWRONG: {wrong}");
}
