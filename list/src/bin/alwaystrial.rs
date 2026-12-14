// SPDX-License-Identifier: GPL-3.0-only

//! Automatic watching without a window, to try it out. Only inside Windows Sandbox, apart from `cost`.
//! `cost [seconds]` only reads, keeps nothing and prints numbers, no names.
//! `first` looks at everything once. `wait <log>` sleeps until a program comes and writes its list. `look` is its helper.
use shimatsu_core::World;
use shimatsu_list::watch::{always::*, books, journal::Log, keep::{self, Said}};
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
        "first" | "look" => {
            let mut told = String::new();
            std::io::stdin().read_to_string(&mut told).unwrap();
            let Some(said) = keep::work(word(0), &told) else { std::process::exit(1) };
            let (cpu, _, peak) = used();
            print!("cost\t{cpu:.1} s of one processor, {peak} MB at most\n{said}");
        }
        "wait" => {
            let me = std::env::current_exe().unwrap();
            keep::run(&keep::Hands {
                help: &|what, told| keep::ask(&me, &[what], told),
                busy: &|| false,
                say: &|s| if let Said::Words(w) = s { let (cpu, mem, _) = used(); let _ = std::fs::OpenOptions::new().append(true).create(true).open(word(1)).and_then(|mut f| writeln!(f, "{w} ({cpu:.2} s, {mem} MB)")); },
            });
        }
        _ => println!("cost, first, look or wait"),
    }
}
