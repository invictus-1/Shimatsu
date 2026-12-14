//! Made-up installations, second by second.
use super::*;
use crate::watch::{Auto, Entry, Record, What};

fn p(file: &str, since: u64, wrote: u64) -> Process { Process { id: since as usize, parent: 0, name: file.into(), since, file: file.into(), wrote } }
/// Runs through the seconds. `at(t)` says what there is. Gives back when it looked, and whether a setup was open then.
fn play(w: &mut Waiter, secs: std::ops::Range<u64>, noted: &[&str], at: impl Fn(u64) -> Sight) -> Vec<(u64, bool)> {
    let mut out = vec![];
    for t in secs { let s = at(t); let open = !s.running.is_empty() || s.works; if w.see(t, &s) == Do::Look { out.push((t, open)); w.looked(t, open, noted.iter().map(|s| s.to_string()).collect()); } }
    out
}
/// Writes a little every second until `busy`, and is gone at `end`.
fn setup(t: u64, busy: u64, end: u64) -> Vec<Process> { if t < end { vec![p("lantern-setup.exe", 1, t.min(busy))] } else { vec![] } }

#[test]
fn an_ordinary_setup_is_looked_at_once_it_is_gone() {
    let mut w = Waiter::default();
    assert_eq!(play(&mut w, 0..5000, &["L"], |t| Sight { rang: t == 10, running: setup(t, 30, 40), ..Sight::default() }), [(55, false)]);
    assert_eq!((w.phase, w.runs.len(), w.again.len()), (Phase::Quiet, 0, 0));
}
#[test]
fn nothing_is_looked_at_without_a_change_in_windows_list() {
    assert_eq!(play(&mut Waiter::default(), 0..5000, &[], |t| Sight { running: setup(t, 30, 4000), ..Sight::default() }), []);
}
#[test]
fn a_last_page_left_open_for_hours() {
    let mut w = Waiter::default();
    // Idle since 60: looked at after three minutes, and once more when it's closed.
    assert_eq!(play(&mut w, 0..20_000, &["L"], |t| Sight { rang: t == 10, running: setup(t, 60, 15_000), ..Sight::default() }), [(240, true), (15_015, false)]);
    assert_eq!(w.phase, Phase::Quiet);
}
#[test]
fn one_that_never_ends_is_given_up() {
    let mut w = Waiter::default();
    assert_eq!(play(&mut w, 0..60_000, &["L"], |t| Sight { rang: t == 10, running: setup(t, u64::MAX, u64::MAX), ..Sight::default() }), [(1810, true)]);
    assert_eq!((w.phase, w.again.len()), (Phase::Quiet, 0));
}
#[test]
fn if_nothing_was_noted_nobody_waits_for_the_open_one() {
    let mut w = Waiter::default();
    assert_eq!(play(&mut w, 0..20_000, &[], |t| Sight { rang: t == 10, running: setup(t, 60, 15_000), ..Sight::default() }), [(240, true)]);
}
#[test]
fn two_at_once_are_looked_at_together() {
    let mut w = Waiter::default();
    let two = |t: u64| { let mut v = setup(t, 30, 40); if (20..90).contains(&t) { v.push(p("akari-setup.exe", 20, t)); } v };
    let mut seen = 0;
    assert_eq!(play(&mut w, 0..95, &[], |t| Sight { rang: t == 10 || t == 80, running: two(t), ..Sight::default() }), []);
    for r in ["lantern-setup.exe", "akari-setup.exe"] { seen += w.runs.iter().filter(|x| x.file == r).count(); }
    assert_eq!(seen, 2);
    assert_eq!(play(&mut w, 95..500, &["L", "A"], |t| Sight { running: two(t), ..Sight::default() }), [(105, false)]);
}
#[test]
fn a_second_one_while_the_first_is_open() {
    let mut w = Waiter::default();
    let two = |t: u64| { let mut v = setup(t, 60, 2000); if (500..540).contains(&t) { v.push(p("akari-setup.exe", 500, t)); } v };
    let l = play(&mut w, 0..5000, &["L"], |t| Sight { rang: t == 10 || t == 530, running: two(t), ..Sight::default() });
    assert_eq!(l, [(240, true), (720, true), (2015, false)]);
}
#[test]
fn windows_installer_and_the_window_are_waited_for() {
    assert_eq!(play(&mut Waiter::default(), 0..900, &["L"], |t| Sight { rang: t == 10, works: t < 600, ..Sight::default() }), [(614, false)]);
    assert_eq!(play(&mut Waiter::default(), 0..9000, &["L"], |t| Sight { rang: t == 10, busy: t < 6000, ..Sight::default() }), [(6014, false)]);
}
#[test]
fn a_game_or_the_battery_puts_it_off_but_not_for_ever() {
    let play1 = |until: u64| play(&mut Waiter::default(), 0..50_000, &["L"], |t| Sight { rang: t == 10, running: setup(t, 30, 40), hold: t < until, ..Sight::default() });
    assert_eq!(play1(3000), [(3000, false)]);
    assert_eq!(play1(u64::MAX), [(55 + HOLD, false)]);
}
#[test]
fn what_it_knows_survives_being_written_and_not_being_cut_off() {
    let k = Known { told: Told { setups: vec![p(r"C:\Downloads\a	b%.exe", 77, 0)], again: vec![r"\REGISTRY\X".into()], awake: 5 }, floor: 6, active: true, log: Log::default() };
    let t = k.text();
    let r = Known::parse(&t).unwrap();
    assert_eq!((r.told.setups[0].file.as_str(), r.told.setups[0].since, &r.told.again[..], r.told.awake, r.floor, r.active), (r"C:\Downloads\a	b%.exe", 77, &[r"\REGISTRY\X".to_string()][..], 5, 6, true));
    for i in 0..t.len() - 1 { if t.is_char_boundary(i) { assert!(Known::parse(&t[..i]).is_none(), "{i}"); } }
}
#[test]
fn only_a_finished_helper_counts() {
    let n = Noted { key: "K".into(), certain: 3, unsure: 1, name: "Lantern\tPro".into(), first: true, file: "10-0.txt".into() };
    let t = format!("{}\nlost\t0\ndone", n.line());
    assert_eq!(heard(&t), Some(vec![n]));
    for i in 0..t.len() { assert_eq!(heard(&t[..i]), None); }
}

// ---- lists that belong together ----

fn e(path: &str, sure: Sure, mark: u64) -> Entry { Entry { what: What::File, path: path.into(), new: true, sure, why: String::new(), mark } }
fn list(file: &str, adds: &str, times: (u64, u64), entries: Vec<Entry>) -> Record { Record { file: file.into(), adds: adds.into(), start: times.0, end: times.1, keys: vec!["K".into()], auto: Auto::Seen, name: "Lantern".into(), entries, ..Record::default() } }
#[test]
fn an_update_adds_and_never_replaces() {
    use Sure::*;
    let v = super::super::together(vec![
        list(r"C:\w\20-0.txt", "10-0.txt", (20, 21), vec![e("A", Certain, 2), e("B", Certain, 1), e("C", Probably, 9)]),
        list(r"C:\w\30-0.txt", "10-0.txt", (30, 31), vec![e("a", Certain, 3)]),
        list(r"C:\w\10-0.txt", "", (10, 11), vec![e("A", Certain, 1), e("B", Probably, 1), e("C", Certain, 1), e("D", Certain, 1)]),
        // Removed and installed again: the older list no longer counts.
        list(r"C:\w\5-0.txt", "", (5, 6), vec![e("Z", Certain, 1)]),
        list(r"C:\w\7-0.txt", "6-0.txt", (7, 8), vec![e("Y", Certain, 1)]),
    ]);
    assert_eq!(v.iter().map(|r| (r.start, r.entries.len(), r.joined)).collect::<Vec<_>>(), [(10, 4, true), (7, 1, false), (5, 1, false)]);
    let m: Vec<(&str, Sure, u64)> = v[0].entries.iter().map(|e| (e.path.as_str(), e.sure, e.mark)).collect();
    assert_eq!(m, [("A", Certain, 3), ("B", Certain, 1), ("C", Certain, 9), ("D", Certain, 1)]);
}
#[test]
fn a_list_keeps_its_new_lines() {
    let r = Record { auto: Auto::Later, ..list("", "10-0.txt", (1, 2), vec![]) };
    let b = Record::parse(&r.text()).unwrap();
    assert_eq!((b.auto, b.name.as_str(), b.adds.as_str(), b.setup_name()), (Auto::Later, "Lantern", "10-0.txt", "Lantern".to_string()));
    // Lists of 1.0 don't have them.
    let o = Record::parse(&Record { setup: r"C:\x\mado-setup.exe".into(), ..Record::default() }.text()).unwrap();
    assert_eq!((o.auto, o.setup_name()), (Auto::No, "mado-setup".to_string()));
}
#[test]
fn only_its_own_old_halves_go() {
    let d = std::env::temp_dir().join(format!("shimatsu-halves-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let all = ["17-4.part", "17-4.txt", "mine.part", "17-.part", "17-4.part.txt"];
    for f in all { std::fs::write(d.join(f), "x").unwrap(); }
    drop_halves(&d, 3600);
    assert!(d.join("17-4.part").exists());
    drop_halves(&d, 0);
    let left: Vec<&str> = all.into_iter().filter(|f| d.join(f).exists()).collect();
    std::fs::remove_dir_all(&d).unwrap();
    assert_eq!(left, ["17-4.txt", "mine.part", "17-.part", "17-4.part.txt"]);
}

// ---- strange sequences ----

fn looks(w: &mut Waiter, secs: u64, noted: &[&str], at: impl Fn(u64) -> Sight) -> usize { play(w, 0..secs, noted, at).len() }
/// A program that touches its entry every ten seconds (a counter, "last used").
#[test]
fn rings_all_the_time_still_get_a_look() {
    assert!(looks(&mut Waiter::default(), 86_400, &[], |t| Sight { rang: t % 10 == 0, ..Sight::default() }) > 0, "a whole day, and it never looked");
}
/// On the battery for two days, one ring every three hours.
#[test]
fn rings_on_the_battery_still_get_a_look() {
    assert!(looks(&mut Waiter::default(), 2 * 86_400, &["L"], |t| Sight { rang: t % 10_800 == 10, hold: true, ..Sight::default() }) > 0, "two days, and it never looked");
}
/// A program in Temp that comes and goes every minute, on the battery: the waiting begins anew each time.
#[test]
fn one_that_comes_and_goes_on_the_battery() {
    let l = looks(&mut Waiter::default(), 2 * 86_400, &["L"], |t| Sight { rang: t == 10, hold: true, running: if t % 60 < 5 { vec![p("poll-setup.exe", t / 60 * 60 + 1, t)] } else { vec![] }, ..Sight::default() });
    assert!(l > 0, "two days, and it never looked");
}
/// A big setup works for 40 minutes. A part it brings makes its entry after one minute, the setup itself at the end.
#[test]
fn a_long_setup_keeps_its_beginning() {
    let mut w = Waiter::default();
    let big = |t: u64| if t < 2400 { vec![p("big-setup.exe", 1, t)] } else { vec![] };
    let mut told = vec![];
    for t in 0..3000 {
        let s = Sight { rang: t == 60 || t == 2395, running: big(t), ..Sight::default() };
        let open = !s.running.is_empty();
        if w.see(t, &s) == Do::Look { told.push((t, w.runs.iter().map(|r| r.since).min())); w.looked(t, open, vec!["part".into()]); }
    }
    assert_eq!(told.len(), 2);
    assert_eq!(told[1].1, Some(1), "the second look is told that the setup began at {:?}, so its first half hour is nobody's: {told:?}", told[1].1);
}
/// Anything at all, second by second.
#[test]
fn a_random_player() {
    let mut x = 88172645463325252u64;
    let mut r = move |n: u64| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x % n };
    let (mut never, mut most) = (0, 0);
    for game in 0..60 {
        let mut w = Waiter::default();
        let (mut open, mut wrote, mut busy, mut hold, mut works, mut id) = (Vec::<Process>::new(), 0u64, 0u64, 0u64, 0u64, 10u64);
        let (mut waits, mut since, mut n) = (None::<u64>, 0u64, 0);
        let (ring, start) = (1 + r(400), 1 + r(2000));
        for t in 1..20_000u64 {
            let rang = r(ring * 4) == 0;
            if r(start) == 0 { id += 1; open.push(p(&format!("s{}-setup.exe", id % 5), t, 0)); open.last_mut().unwrap().id = id as usize; }
            if r(300) == 0 { open.pop(); }
            if r(3) == 0 { wrote += 1; if let Some(o) = open.last_mut() { o.wrote = wrote; } }
            if r(3000) == 0 { busy = t + r(400); } if r(3000) == 0 { hold = t + r(3000); } if r(3000) == 0 { works = t + r(600); }
            if r(5000) == 0 { open.clear(); }
            let s = Sight { rang, running: open.clone(), works: t < works, busy: t < busy, hold: t < hold };
            if rang && waits.is_none() { waits = Some(t); since = 0; }
            if t < busy || t < hold { since = 0; } else { since += 1; }
            if w.see(t, &s) == Do::Look {
                n += 1;
                assert!(!s.busy, "never while the window is busy");
                let noted = if r(2) == 0 { vec![format!("k{}", r(4))] } else { vec![] };
                w.looked(t, !open.is_empty() || s.works, noted);
                waits = None;
            }
            if w.phase == Phase::Quiet { assert!(w.runs.is_empty() && w.again.is_empty()); }
            if let Some(a) = waits { if t - a > LONG + 60 && since > LONG + 60 { never += 1; eprintln!("game {game}: rang at {a}, not looked at by {t}; ring every ~{}, {} open", ring * 4, open.len()); break; } }
        }
        most = most.max(n);
    }
    eprintln!("most looks in 20000 s: {most}");
    assert_eq!(never, 0);
}

/// The real loop, with a made-up helper and its own folder. Reads Windows' list and the journal, changes nothing.
/// Alone, please: `cargo test --offline --lib real_ -- --ignored --test-threads 1 --nocapture`
fn real(helper: impl Fn(&str, &str) -> Option<String> + Sync, secs: u64, during: impl Fn()) -> (Vec<(f32, String)>, f32) {
    let d = std::env::temp_dir().join("shimatsu-real");
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    unsafe { std::env::set_var("LOCALAPPDATA", &d); }
    STOP.store(false, Relaxed); PAUSE.store(false, Relaxed);
    // This test lies in a Temp folder and would count as a setup itself.
    std::thread::sleep(Duration::from_millis(1500));
    let (from, log) = (Instant::now(), Mutex::new(vec![]));
    let mut took = 0.0;
    std::thread::scope(|s| {
        let t = s.spawn(|| run(&Hands { help: &|a, b| { log.lock().unwrap().push((from.elapsed().as_secs_f32(), format!("help {a}"))); helper(a, b) }, busy: &|| false,
            say: &|x| log.lock().unwrap().push((from.elapsed().as_secs_f32(), match x { Said::Failed => "FAILED".into(), Said::Noted(n) => format!("noted {}", n.len()), Said::Words(w) => w })) }));
        during();
        std::thread::sleep(Duration::from_secs(secs));
        let e = Instant::now();
        STOP.store(true, Relaxed); call();
        t.join().unwrap();
        took = e.elapsed().as_secs_f32();
    });
    (log.into_inner().unwrap(), took)
}
fn made_up(list: Vec<(String, String)>) -> Option<String> { Books::default().with(list, vec![]).save().ok()?; Some(DONE.into()) }
#[test] #[ignore]
fn real_a_list_that_never_matches_isnt_looked_at_for_ever() {
    let w = World::here().unwrap();
    // As it comes back from the books when one entry's name has a tab or a line break in it.
    let (l, took) = real(|_, _| { let mut m = marks(&programs(&w)); m.push((r"\REGISTRY\X\Uninstall\Lan".to_string() + "\ttern", "1.0".into())); m.remove(0); made_up(m) }, 100, || {});
    for p in setups(windows_now() - 110 * SECOND) { eprintln!("a setup, it thinks: {}", p.file); }
    for x in &l { eprintln!("{:6.1} {}", x.0, x.1); }
    eprintln!("stopped in {took}");
    assert!(l.iter().filter(|x| x.1 == "help look").count() <= 2);
}
#[test] #[ignore]
fn real_quiet_stays_quiet_and_pause_works() {
    let w = World::here().unwrap();
    let n = || { let l = made_up(marks(&programs(&w))); std::thread::sleep(Duration::from_secs(1)); l };
    let (l, took) = real(|_, _| n(), 22, || {
        std::thread::sleep(Duration::from_secs(4));
        for _ in 0..50 { PAUSE.store(true, Relaxed); call(); PAUSE.store(false, Relaxed); call(); std::thread::sleep(Duration::from_millis(7)); }
        PAUSE.store(true, Relaxed); call();
        std::thread::sleep(Duration::from_secs(5));
        PAUSE.store(false, Relaxed); call();
    });
    for x in &l { eprintln!("{:6.1} {}", x.0, x.1); }
    eprintln!("stopped in {took}");
    assert!(took < 4.0 && l.iter().filter(|x| x.1 == "help look").count() == 0 && l.last().unwrap().1 == "going on");
}
/// Windows shuts down while the third try runs: that is no failure, and what it waited for must still be on disk.
#[test] #[ignore]
fn real_stopped_while_the_helper_works() {
    let first = std::sync::atomic::AtomicUsize::new(0);
    let hang = std::env::var("SystemRoot").unwrap() + r"\System32\ping.exe";
    let (l, took) = real(|_, told| { first.fetch_add(1, Relaxed); ask(std::path::Path::new(&hang), &["-n", "60", "127.0.0.1"], &told.repeat(1)) }, 3, || {});
    for x in &l { eprintln!("{:6.1} {}", x.0, x.1); }
    eprintln!("stopped in {took}");
    assert!(took < 1.5);
}
/// The part that stays sees the same names and versions with its light start as the helper does with everything, or it
/// would look again and again. And it must stay small on a PC with many programs.
#[test]
fn the_light_start_sees_the_same_and_is_small() {
    use windows_sys::Win32::System::{ProcessStatus::*, Threading::GetCurrentProcess};
    let own = || unsafe { let mut m: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed(); K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, size_of_val(&m) as u32); m.PrivateUsage as f64 / 1048576.0 };
    let a = own();
    let light = World::folders().unwrap();
    let l = marks(&programs(&light));
    let b = own();
    let all = World::here().unwrap();
    assert_eq!(l, marks(&programs(&all)));
    eprintln!("{} entries; before {a:.1} MB, light {b:.1} MB, everything {:.1} MB", l.len(), own());
}
