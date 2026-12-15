//! Made-up programs only.
use super::*;
use std::time::Instant;

fn made_up(i: usize) -> Program {
    let from = match i % 4 { 0 => From::Setup, 1 => From::Msi(format!("{{0000000{}-AAAA-BBBB-CCCC-DDDDDDDDDDDD}}", i % 10)), 2 => From::Steam(format!("{i}")), _ => From::Store(format!("Akari.Lamp_{i}_x64__abc"), "Akari.Lamp_abc".into()) };
    Program {
        from, keys: if i % 4 == 3 { vec![] } else { vec![w(&format!(r"\REGISTRY\MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Lamp {i}")), w("\\REGISTRY\\USER\\x\tz%")] },
        name: format!("Lamp {i} 夜\t%09"), maker: "Akari Ltd.".into(), version: format!("1.{i}"), day: (i % 3 != 0).then_some((2026, 12, (i % 28) as u16 + 1)), about: i % 2 == 0, used: (i % 5 != 0).then_some(133_000_000_000_000_000 + i as u64),
        home: (i % 6 != 0).then(|| w(&format!(r"C:\Program Files\Lamp {i}"))), told: i % 3 == 0, outside: (i % 7 == 0).then(|| w(r"C:\Program Files\Lamp\Helper")), unplugged: i % 11 == 0, claims: (i % 2 == 1).then_some(i as u64 * 1000),
        icon: format!(r"C:\Program Files\Lamp {i}\lamp.exe,0"), only_me: i % 2 == 1, remove: format!(r#""C:\Program Files\Lamp {i}\unins000.exe""#), quiet: String::new(),
        broken: match i % 5 { 0 => Broken::None, 1 => Broken::NoUninstaller, 2 => Broken::Missing("C:\\gone\nx.exe".into()), 3 => Broken::Unknown, _ => Broken::NoPackage },
        hidden: match i % 5 { 0 => None, 1 => Some(Hidden::Asked), 2 => Some(Hidden::Update), 3 => Some(Hidden::Part), _ => Some(Hidden::NoWay) },
        role: match i % 4 { 0 => Role::Own, 1 => Role::Shared, 2 => Role::Windows, _ => Role::Fixed }, guarded: i % 9 == 0,
    }
}
fn list(n: usize) -> (Vec<Program>, Vec<u64>) { ((0..n).map(made_up).collect(), (0..n as u64).map(|i| i * 7).collect()) }

#[test]
fn a_kept_list_reads_back_the_same() {
    let (p, s) = list(40);
    let t = text(&p, &s);
    let (q, r) = parse(&t).unwrap();
    assert_eq!(r, s);
    assert_eq!(format!("{p:?}"), format!("{q:?}"));
    assert_eq!(text(&q, &r), t);
    assert_eq!(parse(&text(&[], &[])).unwrap().0.len(), 0);
}
/// Cut anywhere, or one letter changed where it matters: not read at all, so the window opens as it always did.
#[test]
fn a_damaged_kept_list_is_not_read() {
    let (p, s) = list(12);
    let t = text(&p, &s);
    for i in 0..t.len() { if t.is_char_boundary(i) { assert!(parse(&t[..i]).is_none(), "cut at {i}"); } }
    assert!(parse(&t.replacen("\t1\n", "\t2\n", 1)).is_none());
    assert!(parse(&t.replacen("\to\t", "\tz\t", 1)).is_none());
    assert!(parse(&t.replace("\n", "\r\n")).is_none());
    assert!(parse("").is_none());
}
/// How long the window waits before it shows a big list it kept, against reading Windows' list again (3.7 s on Chris's
/// PC for 302 programs: 3.1 s looking at the PC, 0.6 s the list).
#[test]
fn a_kept_list_is_there_at_once() {
    let dir = std::env::temp_dir().join(format!("shimatsu-kept-{}", std::process::id()));
    for n in [300, 3000] {
        let (p, s) = list(n);
        save_to(&dir, &p, &s).unwrap();
        let t = Instant::now();
        let (q, _) = load_from(&dir).unwrap();
        let took = t.elapsed();
        eprintln!("{n} programs: read back in {took:?}, {} bytes", std::fs::metadata(dir.join(FILE)).unwrap().len());
        assert_eq!(q.len(), n);
        assert!(took.as_millis() < 500, "{took:?}");
    }
    assert!(!dir.join(FILES[1]).exists());
    std::fs::write(dir.join(FILE), "Shimatsu's last list of programs\t1\nnonsense\nend\n").unwrap();
    assert!(load_from(&dir).is_none());
    let _ = std::fs::remove_dir_all(&dir);
    assert!(load_from(&dir).is_none());
}
