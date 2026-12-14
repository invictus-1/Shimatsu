// SPDX-License-Identifier: GPL-3.0-only

//! Step 1 of automatic watching: is it light, and does it see what a setup did? Inside Windows Sandbox.
//! `time <hands> [calm]` only reads, keeps nothing and prints numbers, no names.
//! `look <hands> [calm]` takes the first list, or compares with the last one. `wait <log>` sleeps until a program comes.
use shimatsu_core::World;
use shimatsu_list::watch::{always::{self, *}, journal::Journal, Sure};
use std::time::{Duration, Instant};
use windows_sys::Win32::{Foundation::FILETIME, System::{ProcessStatus::*, Threading::*}};

fn used() -> (f64, usize, usize) {
    unsafe {
        let mut t: [FILETIME; 4] = std::mem::zeroed();
        let [a, b, c, d] = &mut t;
        GetProcessTimes(GetCurrentProcess(), a, b, c, d);
        let s = |f: &FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e7;
        let mut m: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, size_of_val(&m) as u32);
        (s(c) + s(d), m.PrivateUsage >> 20, m.PeakPagefileUsage >> 20)
    }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let word = |i: usize| a.get(i).map_or("", |s| s.as_str());
    if !["time", "jtime", "registry"].contains(&word(0)) && std::env::var("USERNAME").as_deref() != Ok("WDAGUtilityAccount") { println!("This only runs inside Windows Sandbox."); return; }
    let hands = word(1).parse().unwrap_or(2);
    if a.iter().any(|w| w == "calm") { CALM.store(true, std::sync::atomic::Ordering::Relaxed); }
    let t = World::here().unwrap();
    match word(0) {
        "time" => {
            let i = Instant::now();
            let l = always::look(&t.sid, None, hands);
            let (cpu, _, peak) = used();
            println!("{hands} hands{}: {:.1} s, {cpu:.1} s of one processor, {} things, {} MB at most", if a.iter().any(|w| w == "calm") { ", calm" } else { "" }, i.elapsed().as_secs_f32(), l.prints.len(), peak);
        }
        "look" => {
            // Written down before looking, so nothing that comes meanwhile is lost: it's new the next time.
            let time = windows_now();
            let i = Instant::now();
            let list = programs(&t);
            let base = Base::load();
            let l = always::look(&t.sid, base.as_ref(), hands);
            let looked = i.elapsed();
            let start = std::env::var("ALWAYS_START").ok().and_then(|s| s.parse().ok());
            let setup = std::env::var("ALWAYS_SETUP").unwrap_or_default();
            if let Some(b) = &base {
                println!("new since the last look: {}", l.new.len());
                for (mut r, name) in records(b, &l, &list, start, &setup) {
                    let n = |s: Sure| r.entries.iter().filter(|e| e.sure == s).count();
                    println!("  {name}: certain {}, not sure {}, setup \"{}\"", n(Sure::Certain), n(Sure::Probably), r.setup);
                    let _ = r.save();
                    println!("  kept as {}", r.file.display());
                }
            }
            let size = Base { time, programs: marks(&list), prints: l.prints }.save().unwrap_or(0);
            let (cpu, _, peak) = used();
            println!("looked {:.1} s, all {:.1} s, {cpu:.1} s of one processor, {peak} MB at most, {} KB on disk", looked.as_secs_f32(), i.elapsed().as_secs_f32(), size >> 10);
        }
        "wait" => {
            let say = |s: String| { use std::io::Write; let _ = std::fs::OpenOptions::new().append(true).create(true).open(word(1)).and_then(|mut f| writeln!(f, "{s}")); };
            let me = std::env::current_exe().unwrap();
            let look = |start: Option<u64>, setup: &str| {
                let mut c = std::process::Command::new(&me);
                c.args(["look", "2", "calm"]).env("ALWAYS_SETUP", setup);
                if let Some(s) = start { c.env("ALWAYS_START", s.to_string()); }
                c.output().map_or_else(|e| e.to_string(), |o| String::from_utf8_lossy(&o.stdout).into_owned())
            };
            let mut bell = Bell::new();
            say(format!("first: {}", look(None, "")));
            let mut last = windows_now();
            loop {
                let (cpu, mem, _) = used();
                say(format!("waiting: {cpu:.2} s of one processor so far, {mem} MB"));
                // The bell, and a look at the names alone every few minutes in case it doesn't ring.
                let was = marks(&programs(&t));
                while !bell.wait(300_000) { if marks(&programs(&t)) != was { say("noticed without the bell".into()); break; } }
                let rang = Instant::now();
                let mut seen: Vec<Process> = vec![];
                let mut quiet = Instant::now();
                // Until the setup is gone and nothing more comes for a while. Somebody may leave its last page open.
                loop {
                    let now = setups(last);
                    for p in &now { if !seen.iter().any(|s| s.id == p.id && s.since == p.since) { seen.push(p.clone()); } }
                    if now.iter().any(|p| !p.name.eq_ignore_ascii_case("msiexec.exe")) && rang.elapsed() < Duration::from_secs(1800) { quiet = Instant::now(); }
                    if quiet.elapsed() > Duration::from_secs(15) { break; }
                    if bell.wait(1000) { quiet = Instant::now(); }
                }
                let start = seen.iter().map(|p| p.since).min();
                for p in &seen { say(format!("setup seen: {} {} ({:.0} s before it was noticed)", p.name, p.file, (windows_now().saturating_sub(p.since)) as f64 / 1e7 - rang.elapsed().as_secs_f64())); }
                let file = seen.iter().min_by_key(|p| p.since).map(|p| p.file.clone()).unwrap_or_default();
                let before = windows_now();
                say(format!("after {:.0} s: {}", rang.elapsed().as_secs_f32(), look(start, &file)));
                last = before;
            }
        }
        // `jmark <file>`: where the journal is now. `jread <file> <out>`: what was made since, with the paths written down.
        "jmark" => match Journal::open('C') { Ok(j) => { println!("{:?}", j.about); std::fs::write(word(1), format!("{} {}", j.about.id, j.about.next)).unwrap(); } Err(e) => println!("{e}") },
        "jread" => {
            let m = std::fs::read_to_string(word(1)).unwrap();
            let (id, at) = m.split_once(' ').unwrap();
            let i = Instant::now();
            match Journal::open('C').and_then(|j| if j.about.id.to_string() != id { Err("another journal".into()) } else if at.parse::<i64>().unwrap() < j.about.first { Err("it doesn't go back that far".into()) } else { j.since(at.parse().unwrap()) }) {
                Ok((v, t)) => {
                    let (cpu, _, peak) = used();
                    println!("{} things, {} of them moved, {t:?}, {:.2} s, {cpu:.2} s of one processor, {peak} MB at most", v.len(), v.iter().filter(|m| m.moved).count(), i.elapsed().as_secs_f32());
                    std::fs::write(word(2), v.iter().map(|m| format!("{}\t{}\t{}\n", if m.folder { 'D' } else { 'F' }, m.path, m.moved as u8)).collect::<String>()).unwrap();
                }
                Err(e) => println!("{e}"),
            }
        }
        // Only reads and prints numbers: how far back the journal goes, and how long reading it takes.
        "jtime" => match Journal::open('C') {
            Err(e) => println!("{e}"),
            Ok(j) => for minutes in [0u64, 30] {
                let i = Instant::now();
                let (start, time) = (j.about.first.max(j.about.lowest), windows_now() - minutes * 60 * SECOND);
                match j.from(start, time) {
                    Err(e) => println!("{e}"),
                    Ok((v, t)) => { let (cpu, _, peak) = used(); println!("journal of {} MB, {} changes, goes back {:.1} hours; made in the last {minutes} minutes: {} things, {} not found; {:.2} s, {cpu:.1} s of one processor, {peak} MB at most", j.about.size >> 20, t.records, (windows_now() - t.oldest) as f64 / 3.6e10, v.len(), t.lost, i.elapsed().as_secs_f32()); }
                }
            },
        },
        "registry" => { let i = Instant::now(); let l = always::registry_only(&t.sid, None, hands); let (cpu, _, peak) = used(); println!("registry, {hands} hands: {:.1} s, {cpu:.1} s of one processor, {} things, {peak} MB at most", i.elapsed().as_secs_f32(), l.prints.len()); }
        "bell" => { let mut b = Bell::new(); println!("ready"); for _ in 0..12 { println!("{}", if b.wait(20_000) { "rang" } else { "quiet" }); } }
        _ => println!("time, look, wait or bell"),
    }
}
