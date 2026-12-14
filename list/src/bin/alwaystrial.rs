// SPDX-License-Identifier: GPL-3.0-only

//! Automatic watching without a window, to try it out. Only inside Windows Sandbox, apart from `cost`.
//! `cost [seconds]` only reads, keeps nothing and prints numbers, no names.
//! `first` looks at everything once. `wait <log>` sleeps until a program comes and writes its list. `look` is its helper.
use shimatsu_core::World;
use shimatsu_list::watch::{always::{self, *}, books::{self, Books}, journal::Log, Sure};
use std::{io::{Read, Write}, sync::atomic::Ordering, time::{Duration, Instant}};
use windows_sys::Win32::{Foundation::FILETIME, System::{ProcessStatus::*, Threading::*}};

/// Processor seconds, memory now and at most in MB.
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
const HANDS: usize = 2;
/// How long to sleep until the journal is read again: the less, the faster it fills. A quarter of a minute on a quiet PC.
fn pause(part: f64, slept: f64) -> u32 { if part <= 0.0 { 15_000 } else { (slept.max(1.0) * 0.2 / part * 1000.0).clamp(5_000.0, 15_000.0) as u32 } }

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let word = |i: usize| a.get(i).map_or("", |s| s.as_str());
    if word(0) != "cost" && std::env::var("USERNAME").as_deref() != Ok("WDAGUtilityAccount") { println!("This only runs inside Windows Sandbox."); return; }
    CALM.store(true, Ordering::Relaxed);
    let t = World::here().unwrap();
    match word(0) {
        "cost" => {
            let (i, time) = (Instant::now(), windows_now());
            let mut log = Log::begin(time);
            println!("journals on {} drives", log.letters().len());
            let (b, _, w) = books::look(books::places(&t.sid), None, time, HANDS);
            let c = used().0;
            println!("first look: {:.1} s, {c:.1} s of one processor, {} things, {w:?}", i.elapsed().as_secs_f32(), b.size());
            let i = Instant::now();
            let (b2, n, w) = books::look(books::places(&t.sid), Some(&b), windows_now(), HANDS);
            println!("second look: {:.1} s, {:.1} s of one processor, {} things, {} new, {w:?}", i.elapsed().as_secs_f32(), used().0 - c, b2.size(), n.len());
            let until = Instant::now() + Duration::from_secs(word(1).parse().unwrap_or(0));
            while Instant::now() < until {
                std::thread::sleep(Duration::from_secs(20));
                let (i, c) = (Instant::now(), used().0);
                let part = log.read(windows_now());
                println!("20 s of the journal: {:.1} % of it, read in {:.3} s, {:.3} s of one processor, {} new things kept", part * 100.0, i.elapsed().as_secs_f32(), used().0 - c, log.kept());
            }
            println!("{} MB at most", used().2);
        }
        "first" => {
            let (i, time) = (Instant::now(), windows_now());
            let list = programs(&t);
            let (mut b, _, w) = books::look(books::places(&t.sid), None, time, HANDS);
            (b.programs, b.tasks) = (marks(&list), shimatsu_list::find::scan::tasks().into_iter().map(|t| t.0).collect());
            let size = b.save().unwrap_or(0);
            let (cpu, _, peak) = used();
            println!("looked {:.1} s, {cpu:.1} s of one processor, {peak} MB at most, {} KB on disk, {w:?}", i.elapsed().as_secs_f32(), size >> 10);
        }
        // The journal's part and the setups come in by the door, so nothing has to be read twice.
        "look" => {
            let (i, time) = (Instant::now(), windows_now());
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s).unwrap();
            let (runs, log) = s.split_once("\n\n").unwrap_or(("", &s));
            let setups: Vec<Process> = runs.lines().filter_map(|l| { let (n, f) = l.split_once('\t')?; Some(Process { id: 0, parent: 0, name: String::new(), since: n.parse().ok()?, file: f.into() }) }).collect();
            let Some(before) = Books::load() else { println!("no list from before"); return };
            let list = programs(&t);
            let (mut b, new, w) = books::look(books::places(&t.sid), Some(&before), time, HANDS);
            let looked = i.elapsed().as_secs_f32();
            let (found, lost) = always::records(&before, &new, &Log::parse(log), &list, &setups);
            for (mut r, name) in found {
                let n = |s: Sure| r.entries.iter().filter(|e| e.sure == s).count();
                println!("  {name}: certain {}, not sure {}, setup \"{}\", lost {}, files not found {lost}", n(Sure::Certain), n(Sure::Probably), r.setup, r.lost);
                let _ = r.save();
                println!("  kept as {}", r.file.display());
            }
            (b.programs, b.tasks) = (marks(&list), shimatsu_list::find::scan::tasks().into_iter().map(|t| t.0).collect());
            let size = b.save().unwrap_or(0);
            let (cpu, _, peak) = used();
            println!("registry {looked:.1} s, all {:.1} s, {cpu:.1} s of one processor, {peak} MB at most, {} KB on disk, {} new in the registry, {w:?}", i.elapsed().as_secs_f32(), size >> 10, new.len());
        }
        "wait" => {
            let say = |s: String| { let _ = std::fs::OpenOptions::new().append(true).create(true).open(word(1)).and_then(|mut f| writeln!(f, "{s}")); };
            let me = std::env::current_exe().unwrap();
            let help = |what: &str, give: String| -> String {
                use std::process::*;
                let Ok(mut c) = Command::new(&me).arg(what).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn() else { return "didn't start".into() };
                let _ = c.stdin.take().unwrap().write_all(give.as_bytes());
                c.wait_with_output().map_or_else(|e| e.to_string(), |o| String::from_utf8_lossy(&o.stdout).into_owned())
            };
            let mut bell = Bell::new();
            let mut log = Log::begin(windows_now());
            say(format!("first: {}", help("first", String::new())));
            let mut last = windows_now();
            let (mut slept, mut wait, mut lost) = (Instant::now(), 5_000, 0);
            let mut step = |log: &mut Log, wait: &mut u32| { let part = log.read(windows_now()); if part >= 1.0 { lost += 1; } *wait = pause(part, slept.elapsed().as_secs_f64()); slept = Instant::now(); (part, lost) };
            loop {
                let (cpu, mem, _) = used();
                say(format!("waiting: {cpu:.2} s of one processor so far, {mem} MB, {} changes read, {} kept", log.changes, log.kept()));
                // The bell, the journal, and a look at the names alone every few minutes in case it doesn't ring.
                let was = marks(&programs(&t));
                let mut names = Instant::now();
                loop {
                    let rang = bell.wait(wait);
                    let (part, lost) = step(&mut log, &mut wait);
                    if part > 0.3 { say(format!("{:.0} % of the journal went by, {lost} times too much", part * 100.0)); }
                    if rang { break; }
                    // Half an hour back is enough for a setup that asks many things before its entry comes.
                    log.forget(windows_now() - 1800 * SECOND);
                    if names.elapsed() > Duration::from_secs(300) { names = Instant::now(); if marks(&programs(&t)) != was { say("noticed without the bell".into()); break; } }
                }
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
                    if slept_enough(&mut wait) { step(&mut log, &mut wait); }
                }
                step(&mut log, &mut wait);
                for p in &seen { say(format!("setup seen: {} {}", p.name, p.file)); }
                let before = windows_now();
                let runs: String = seen.iter().map(|p| format!("{}\t{}\n", p.since, p.file)).collect();
                say(format!("after {:.0} s: {}", rang.elapsed().as_secs_f32(), help("look", format!("{runs}\n\n{}", log.text()))));
                last = before;
            }
        }
        _ => println!("cost, first, look or wait"),
    }
}
/// While a setup runs the journal is read every few seconds: counted down a second at a time.
fn slept_enough(wait: &mut u32) -> bool { if *wait <= 5_000 { true } else { *wait -= 1_000; false } }
