// SPDX-License-Identifier: GPL-3.0-only

//! Nonsense and damaged text for everything that reads a file or the helper's answer, and the waiting part played second
//! by second for weeks. By dice that fall the same way every time.
use super::{always::{Process, Told}, books::Books, journal::Log, keep::*, weeks::Dice, *};

/// A text with some of it changed: cut off, doubled, letters swapped, signs put in, numbers too big.
fn damage(d: &mut Dice, t: &str) -> String {
    const ODD: [&str; 22] = ["\t", "\n", "\r", "\0", "%", "%0", "%25", "%09", "\u{1F600}", "ä", "\u{FEFF}", "18446744073709551615", "18446744073709551616", "-1", "9223372036854775807", "\nend\n", "\ndone", "\n\n", "İ", "drive C 1 -9223372036854775808 0", "C\t+\tF\t", " "];
    let mut c: Vec<char> = t.chars().collect();
    for _ in 0..1 + d.n(6) {
        let i = d.n(c.len() as u64 + 1) as usize;
        match d.n(6) {
            0 => c.truncate(i),
            1 => { let j = (i + d.n(40) as usize).min(c.len()); c.drain(i..j); }
            2 => { let j = (i + d.n(200) as usize).min(c.len()); let x: Vec<char> = c[i..j].to_vec(); c.splice(i..i, x); }
            3 => if i < c.len() { c[i] = char::from_u32(d.n(0x500) as u32).unwrap_or('x'); },
            _ => { c.splice(i..i, d.pick(&ODD).chars()); }
        }
    }
    c.into_iter().collect()
}
fn soup(d: &mut Dice) -> String { (0..d.n(60)).map(|_| if d.yes(40) { *d.pick(&['\t', '\n', ' ', '%', '\\', '|', '{', '}', 'C', '+', 'F', '1', '-', ':']) } else { char::from_u32(d.n(0x11_0000) as u32).unwrap_or('?') }).collect() }
/// `GARBAGE=2000000` for a longer one.
fn rounds(n: u64) -> u64 { std::env::var("GARBAGE").ok().and_then(|n| n.parse().ok()).unwrap_or(n) }

fn any_text(d: &mut Dice) -> String { let a = *d.pick(&[r"C:\Program Files\Lantern", "", "a\tb", "%09", "%2509", "a\r\nb", "\u{1F600} ä", "x\u{85}y", "\u{2028}", "end", "\n\n", "\r"]); if d.yes(50) { a.into() } else { format!("{a}{}", soup(d)) } }
fn any_record(d: &mut Dice) -> Record {
    let sure = [Sure::Certain, Sure::Probably, Sure::Changed, Sure::Other];
    let what = [What::Dir, What::File, What::Key, What::Value, What::Task];
    Record { setup: any_text(d), start: d.next() >> d.n(64), end: d.next() >> d.n(64), traced: d.yes(50), lost: d.next() as u32, keys: (0..d.n(3)).map(|_| any_text(d)).collect(), busy: (0..d.n(3)).map(|_| (any_text(d), d.n(9) as usize)).collect(), programs: (0..d.n(3)).map(|_| any_text(d)).collect(),
        entries: (0..d.n(5)).map(|_| Entry { what: *d.pick(&what), path: any_text(d), new: d.yes(50), sure: *d.pick(&sure), why: any_text(d), mark: d.next() }).collect(), file: PathBuf::new(), name: any_text(d), auto: *d.pick(&[Auto::No, Auto::Seen, Auto::Later]), adds: any_text(d), joined: false, parts: vec![] }
}
/// Whatever is in it, a list says the same after it was written and read.
#[test]
fn a_list_says_the_same_after_reading() {
    let mut d = Dice(1);
    for _ in 0..rounds(20_000) {
        let r = any_record(&mut d);
        let b = Record::parse(&r.text()).unwrap();
        assert_eq!(format!("{r:?}"), format!("{b:?}"));
        let k = Known { told: Told { setups: (0..d.n(3)).map(|_| Process { id: 0, parent: 0, name: String::new(), since: d.next(), file: any_text(&mut d), wrote: 0 }).collect(), again: (0..d.n(3)).map(|_| any_text(&mut d)).collect(), awake: d.next() }, floor: d.next(), active: d.yes(50), log: Log::default() };
        let b = Known::parse(&k.text()).unwrap();
        assert_eq!(b.told.setups.iter().map(|p| (&p.file, p.since)).collect::<Vec<_>>(), k.told.setups.iter().map(|p| (&p.file, p.since)).collect::<Vec<_>>());
        assert_eq!((b.told.again, b.told.awake, b.floor, b.active), (k.told.again, k.told.awake, k.floor, k.active));
    }
}
#[test]
fn damaged_texts_do_no_harm() {
    let mut d = Dice(2);
    for _ in 0..rounds(20_000) {
        let list = any_record(&mut d).text();
        let live: String = (0..d.n(5)).map(|_| format!("{:x} {:x} {}\n", d.next(), d.next(), d.n(5))).collect();
        let log = format!("drive C {} {} {}\n{live}drive D 1 2 3\n", d.next(), d.next() as i64, d.next());
        let known = Known { told: Told { setups: vec![], again: vec![any_text(&mut d)], awake: 5 }, floor: 6, active: true, log: Log::parse(&log) }.text();
        let said = format!("noted\tK\t3\t1\tLantern\t1\t10-0.txt\nlost\t0\nkept\t0\ndone");
        let texts = [damage(&mut d, &list), soup(&mut d), damage(&mut d, &log), damage(&mut d, &known), damage(&mut d, &said)];
        for t in &texts {
            if let Some(r) = Record::parse(t) {
                // What was read can be written, read again and put together.
                let again = Record::parse(&r.text()).unwrap();
                assert_eq!(again.text(), r.text());
                let v = together(vec![r, again]);
                assert!(!v.is_empty() && v.len() <= 2);
                let _ = v.iter().map(|r| (r.setup_name(), r.certain())).count();
            }
            let l = Log::parse(t);
            assert_eq!(Log::parse(&l.text()).kept(), l.kept());
            if let Some(k) = Known::parse(t) { assert!(Known::parse(&k.text()).is_some()); }
            let n = heard(t);
            assert!(n.is_none() || t.lines().last() == Some("done"));
        }
    }
}
/// Books that were damaged are noticed by their sum. Here the sum is right again, so only the lengths can say it.
#[test]
fn damaged_books_do_no_harm() {
    let mut d = Dice(3);
    for _ in 0..rounds(20_000) {
        let b = Books::default().with((0..d.n(4)).map(|_| (any_text(&mut d), any_text(&mut d))).collect(), (0..d.n(4)).map(|_| any_text(&mut d)).collect());
        let mut t = b.bytes();
        for _ in 0..1 + d.n(4) {
            let i = d.n(t.len() as u64) as usize;
            match d.n(4) { 0 => t.truncate(i), 1 => t.insert(i, d.next() as u8), 2 if t.len() > 32 => { let at = *d.pick(&[8, 16, 24]); let n = *d.pick(&[0, 1, 7, 33, u64::MAX, u64::MAX - 31, 1 << 63, t.len() as u64]); t[at..at + 8].copy_from_slice(&n.to_le_bytes()); } _ => if !t.is_empty() { t[i] = d.next() as u8 } }
            if t.is_empty() { break; }
        }
        let _ = Books::from(&t);
        if t.len() > 8 { let end = t.len() - 8; let sum = photo::fnv(&t[..end]); t[end..].copy_from_slice(&sum.to_le_bytes()); let _ = Books::from(&t); }
    }
}

// ---- waiting ----

/// Weeks of seconds with setups, installers, games and a window that comes and goes. `hard`: something new all the time.
fn wait(seed: u64, secs: u64) -> (usize, usize) {
    const HOLD: u64 = 4 * 3600;
    const GIVE_UP: u64 = 12 * 3600;
    let mut d = Dice(seed);
    let mut w = Waiter::default();
    let mut run: Vec<(Process, u64, u64)> = vec![];
    let (mut works, mut busy, mut hold) = (0u64, 0u64, 0u64);
    let (mut looks, mut rings, mut last_ring, mut last_look) = (0, 0, None::<u64>, 0u64);
    let mut open_until = 0u64;
    // How long it may wait since the last ring: half an hour for a setup, what the window needs, and four hours of a game.
    let (mut pending, mut blocked) = (None::<u64>, 0u64);
    let mut looks_since = 0;
    for t in 0..secs {
        if d.n(4000) == 0 { let end = t + match d.n(4) { 0 => 5, 1 => 60, 2 => 2000, _ => 60_000 }; run.push((Process { id: d.n(50) as usize, parent: 0, name: "s".into(), since: t, file: format!("setup{}.exe", d.n(9)), wrote: 0 }, t + d.n(end - t + 1), end)); }
        if d.n(9000) == 0 { works = t + d.n(900); }
        if d.n(20_000) == 0 { busy = t + d.n(4000); }
        if d.n(20_000) == 0 { hold = t + d.n(40_000); }
        run.retain(|r| r.2 > t);
        for r in &mut run { if t < r.1 && d.yes(50) { r.0.wrote += d.n(1000); } }
        let rang = d.n(if run.is_empty() { 20_000 } else { 900 }) == 0;
        let s = Sight { rang, running: run.iter().map(|r| r.0.clone()).collect(), works: works > t, busy: busy > t, hold: hold > t };
        if rang { rings += 1; last_ring = Some(t); pending.get_or_insert(t); looks_since = 0; }
        if s.busy { blocked += 1; }
        let quiet = w.phase == Phase::Quiet;
        if w.see(t, &s) == Do::Look {
            assert!(!quiet || rang, "seed {seed}, {t}: a look out of nowhere");
            assert!(!s.busy, "seed {seed}, {t}: a look while the window is busy");
            let first = matches!(w.phase, Phase::Coming { .. });
            looks += 1;
            looks_since += 1;
            assert!(looks_since <= 2, "seed {seed}, {t}: {looks_since} looks since Windows' list last changed");
            assert!(t - last_look >= 15 || looks == 1, "seed {seed}, {t}: looked again after {} s", t - last_look);
            last_look = t;
            // Sometimes the helper fails; then it's asked again later and the waiter isn't told.
            if d.yes(10) { looks_since -= 1; last_look = t.saturating_sub(15); } else {
                let open = !s.running.is_empty() || s.works;
                let noted = if d.yes(70) { vec![format!("K{}", d.n(5))] } else { vec![] };
                w.looked(t, open, noted);
                if first { pending = None; blocked = 0; }
                open_until = t + GIVE_UP + HOLD + 5000;
                assert!(open || w.phase == Phase::Quiet, "seed {seed}, {t}: not quiet after the last look");
            }
        }
        match w.phase {
            Phase::Quiet => { assert!(w.runs.is_empty() && w.again.is_empty(), "seed {seed}, {t}: it remembers something while it's quiet"); pending = None; blocked = 0; }
            Phase::Coming { .. } => if let Some(p) = pending { assert!(t - p <= 1800 + HOLD + 200 + blocked * 2, "seed {seed}, {t}: waiting since {p}, {:?}", w.phase); },
            Phase::Open { .. } => assert!(t <= open_until.max(last_ring.unwrap_or(0) + GIVE_UP) + blocked, "seed {seed}, {t}: open for ever, {:?}", w.phase),
        }
        assert!(w.runs.len() < 2000, "seed {seed}, {t}: {} setups remembered", w.runs.len());
    }
    (looks, rings)
}
/// `SECONDS=50000000` for a longer one.
#[test]
fn weeks_of_waiting() {
    let secs: u64 = std::env::var("SECONDS").ok().and_then(|n| n.parse().ok()).unwrap_or(4_000_000);
    let all: Vec<(usize, usize)> = std::thread::scope(|s| (0..8).map(|n| s.spawn(move || wait(n, secs / 8))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
    println!("{secs} s: {all:?} looks and changes of Windows' list");
    assert!(all.iter().all(|a| a.0 > 5));
}
