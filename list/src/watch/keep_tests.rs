//! Made-up installations, second by second.
use super::*;
use crate::watch::{Auto, Entry, Record, What};

fn p(file: &str, since: u64, wrote: u64) -> Process { Process { id: since as usize, parent: 0, name: file.into(), since, file: file.into(), wrote } }
/// Runs through the seconds. `at(t)` says what there is. Gives back when it looked, and whether a setup was open then.
fn play(w: &mut Waiter, secs: std::ops::Range<u64>, noted: &[&str], at: impl Fn(u64) -> Sight) -> Vec<(u64, bool)> {
    let mut out = vec![];
    for t in secs { let s = at(t); let open = !s.running.is_empty() || s.works; if w.see(t, &s) == Do::Look { out.push((t, open)); w.looked(t, open, noted.iter().map(|s| s.to_string()).collect(), t); } }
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
