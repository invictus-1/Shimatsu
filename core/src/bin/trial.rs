//! Tries to break the core, inside Windows Sandbox only. Everything it touches is made up, except where it
//! asks whether real parts of Windows would be allowed: those are only asked about.
use shimatsu_core::{cut, files, names::*, reg::{self, Key, Node, Rights, Value}, Clash, Item, No, State, Vault, What, World};
use std::{collections::BTreeMap, fs, os::windows::{ffi::{OsStrExt, OsStringExt}, fs::{FileTimesExt, MetadataExt, OpenOptionsExt}}, path::{Path, PathBuf}, process::Command, sync::atomic::Ordering::SeqCst};
use windows_sys::Win32::{Foundation::INVALID_HANDLE_VALUE, Security::*, Storage::FileSystem::*};

const ADMIN: Rights = Rights { admin: true };
static USER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn admin() -> bool { !USER.load(SeqCst) }
fn rights() -> Rights { Rights { admin: admin() } }

struct Dice(u64);
impl Dice {
    fn n(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0.wrapping_mul(0x2545F4914F6CDD1D) >> 33) as usize % n }
    fn yes(&mut self, of: usize) -> bool { self.n(of) == 0 }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T { &v[self.n(v.len())] }
}
fn dice(seed: u64) -> Dice { let mut d = Dice(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1); for _ in 0..8 { d.n(2); } d }

fn disk(p: &[u16]) -> PathBuf { let mut v = w(r"\\?\"); v.extend(p); std::ffi::OsString::from_wide(&v).into() }
fn wide(p: &Path) -> Vec<u16> { p.as_os_str().encode_wide().chain([0]).collect() }
/// The drive the made-up places are on. C: in the sandbox is built from layers with quirks of their own, V: is a plain one.
fn on() -> &'static str { static D: std::sync::OnceLock<String> = std::sync::OnceLock::new(); D.get_or_init(|| std::env::var("ON").unwrap_or("C".into())) }
fn var(s: &str) -> String { let v = std::env::var(s).unwrap(); if v.starts_with("C:") { format!("{}{}", on(), &v[1..]) } else { v } }
fn world() -> Result<World, No> {
    let mut t = World::here()?;
    if on() != "C" { let i = t.installed.clone(); let r = World::usual(&format!("{}:", on()), &std::env::var("USERNAME").unwrap(), &t.sid); t = r; t.installed = i; }
    Ok(t)
}
fn home(tag: &str) -> Name { w(&if admin() { format!(r"{}:\ProgramData\Shimatsu\Box{tag}", on()) } else { format!(r"{}\Shimatsu\Box{tag}", var("LOCALAPPDATA")) }) }
fn open(home: &[u16]) -> Vault { try_open(home).unwrap_or_else(|e| panic!("open: {e}")) }
fn try_open(home: &[u16]) -> Result<Vault, No> { Vault::open(home, admin(), Box::new(world)) }

// ---- looking at files and the registry, every detail ----

fn sddl_of(p: &Path) -> String {
    let (q, info) = (wide(p), 7 | if admin() { 8 } else { 0 });
    let mut b = vec![0u64; 1024];
    let mut need = 0;
    if unsafe { GetFileSecurityW(q.as_ptr(), info, b.as_mut_ptr() as _, 8192, &mut need) } == 0 { return "unreadable".into(); }
    reg::sddl(unsafe { std::slice::from_raw_parts(b.as_ptr() as *const u8, need as usize) })
}
fn streams(p: &Path) -> Vec<String> {
    let (mut out, mut d) = (vec![], unsafe { std::mem::zeroed::<WIN32_FIND_STREAM_DATA>() });
    let h = unsafe { FindFirstStreamW(wide(p).as_ptr(), FindStreamInfoStandard, &mut d as *mut _ as _, 0) };
    if h == INVALID_HANDLE_VALUE { return out; }
    loop {
        let n = d.cStreamName.iter().position(|&c| c == 0).unwrap_or(0);
        let name = show(&d.cStreamName[..n]);
        if name != "::$DATA" { let mut q = p.as_os_str().to_owned(); q.push(&name); out.push(format!("{name}={:016x}", fs::read(&q).map(|b| reg::fnv(&b)).unwrap_or(1))); }
        if unsafe { FindNextStreamW(h, &mut d as *mut _ as _) } == 0 { break; }
    }
    unsafe { FindClose(h); }
    out.sort();
    out
}
fn look(p: &Path, at: String, out: &mut BTreeMap<String, String>, top: bool) {
    let Ok(m) = fs::symlink_metadata(p) else { return };
    let link = m.file_attributes() & 0x400 != 0;
    // Putting something into a folder changes the folder's own date. That isn't what we look for at the top.
    let time = if top { 0 } else { m.last_write_time() };
    let body = if link { format!("-> {:?}", fs::read_link(p)) } else if m.is_dir() { String::new() } else { fs::read(p).map(|b| format!("{:016x}", reg::fnv(&b))).unwrap_or("unreadable".into()) };
    out.insert(at.clone(), format!("{:x} {} {} {} {body} {:?} {}", m.file_attributes(), if m.is_dir() { 0 } else { m.len() }, m.creation_time(), time, streams(p), sddl_of(p)));
    if m.is_dir() && !link { for e in fs::read_dir(p).into_iter().flatten().flatten() { look(&e.path(), format!("{at}\\{}", esc(&e.file_name().encode_wide().collect::<Vec<_>>())), out, false); } }
}
fn esc(n: &[u16]) -> String { n.iter().map(|&c| if (33..127).contains(&c) { (c as u8 as char).to_string() } else { format!("<{c:04x}>") }).collect() }
fn look_reg(k: &[u16], out: &mut BTreeMap<String, String>) {
    match Node::read(None, k, rights()) {
        Err(No::Gone) => {}
        Err(e) => { out.insert(format!("REG {}", show(k)), format!("{e}")); }
        Ok(n) => { let mut v = vec![]; n.print("", &mut v); 
            // Single values that come back go to the end of their key. Their order means nothing, so they count by name; everything deeper counts in order.
            let (top, mut i) = (v[0].split(" class=").next().unwrap()[4..].to_string(), 0);
            for l in v { let own = l.strip_prefix(&format!("VAL {top} |")).map(|r| r.split('|').next().unwrap().to_string()); i += own.is_none() as usize; out.insert(format!("REG {} {}", show(k), own.unwrap_or(format!("{i:05}"))), l); }
        }
    }
}

// ---- made-up programs ----

const NAMES: [&str; 22] = ["a", "B", "data", "Ünïcödé", "名前", "with space", " lead", "trail.", "trail ", "con", "nul.txt", "a.very.long.name.with.many.dots.in.it.that.goes.on.and.on.and.on.and.on.and.on.and.on.and.on.and.on", "~$x", "#%&{}", "desktop.ini", ".hidden", "x'y", "[b]", "e\u{301}", "\u{202e}txt", "😀", "UPPER"];
fn name(d: &mut Dice) -> Name { let mut n = w(d.pick(&NAMES)); if d.yes(12) { n.push(0xD800); } if d.yes(2) { let mut m = w(&format!("{}", d.n(100))); m.extend(n); n = m; } n }
fn set_sd(p: &Path, s: &str) { unsafe { SetFileSecurityW(wide(p).as_ptr(), 4, reg::from_sddl(s).as_ptr() as _); } }

fn stay() -> Name { w(&format!(r"{}:\MadoStay", on())) }
fn kept(s: &str) -> String { format!(r"{}:\MadoStay\{s}", on()) }
fn fill(dir: &Name, d: &mut Dice, depth: usize) {
    fs::create_dir_all(disk(dir)).unwrap();
    for _ in 0..d.n(if depth == 0 { 6 } else { 4 }) + (depth == 0) as usize {
        let p = join(dir, &name(d));
        let q = disk(&p);
        if fs::symlink_metadata(&q).is_ok() { continue; }
        match d.n(12) {
            0..=3 if depth < 5 => fill(&p, d, depth + 1),
            4 if admin() => { let _ = std::os::windows::fs::symlink_dir(kept("folder"), &q); }
            5 if admin() => { let _ = std::os::windows::fs::symlink_file(kept("file.txt"), &q); }
            6 => { let _ = fs::hard_link(kept("hard.txt"), &q); }
            _ => {
                let len = [0, 1, 13, 5000, 200_000][d.n(5)];
                fs::write(&q, (0..len).map(|i| (i as u64 ^ d.0) as u8).collect::<Vec<u8>>()).unwrap();
                if d.yes(4) { let mut s = q.as_os_str().to_owned(); s.push(":extra"); let _ = fs::write(s, b"a stream"); }
            }
        }
        let Ok(m) = fs::symlink_metadata(&q) else { continue };
        if m.file_attributes() & 0x400 == 0 && d.yes(3) {
            if let Ok(f) = fs::OpenOptions::new().write(true).custom_flags(0x0200_0000).open(&q) { let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000 + d.n(700_000_000) as u64); let _ = f.set_times(fs::FileTimes::new().set_modified(t).set_created(t)); }
            if m.is_file() && d.yes(2) { unsafe { SetFileAttributesW(wide(&q).as_ptr(), [1u32, 2, 4, 7, 0x20, 0x2000][d.n(6)]); } }
        }
        if admin() && d.yes(8) { set_sd(&q, ["D:P", "D:P(A;;FR;;;WD)", "D:P(D;;FA;;;WD)", "D:P(A;OICI;FA;;;SY)", "D:(A;;FA;;;BA)"][d.n(5)]); }
    }
}
fn fill_reg(d: &mut Dice, name: Name, depth: usize) -> Node {
    let me = reg::my_sid();
    let sd = if admin() && d.yes(6) { reg::from_sddl(["O:BAG:BAD:P(A;CI;KR;;;WD)", "O:SYG:SYD:P(A;CI;KA;;;SY)", "O:BAG:BAD:P(D;CI;KA;;;WD)S:(AU;SAFA;KA;;;WD)", "O:BAG:BAD:P"][d.n(4)]) } else { reg::from_sddl(&format!("O:{}G:{}D:(A;CIID;KA;;;{me})(A;CIID;KA;;;SY)(A;CIID;KA;;;BA)", if admin() { "BA" } else { &me }, if admin() { "BA" } else { &me })) };
    let mut values: Vec<Value> = vec![];
    for _ in 0..d.n(5) {
        let mut n = if d.yes(6) { vec![] } else { self::name(d) };
        if d.yes(10) { n.push(0); n.push(65); }
        if values.iter().any(|v| up(&v.name) == up(&n)) { continue; }
        let len = [0, 1, 2, 9, 600, 70_000][d.n(6)];
        values.push(Value { name: n, kind: [1, 2, 3, 4, 7, 11, 0, 99][d.n(8)], data: (0..len).map(|i| (i as u64 * 7 ^ d.0) as u8).collect() });
    }
    let mut kids: Vec<Node> = vec![];
    if depth < 4 { for _ in 0..d.n(4) { let mut n: Name = self::name(d); if d.yes(10) { n.push(0); } if kids.iter().any(|k| up(&k.name) == up(&n)) { continue; } kids.push(fill_reg(d, n, depth + 1)); } }
    Node { name, class: if d.yes(5) { w("Klass") } else { vec![] }, flags: 0, sd, values, kids }
}
fn bases() -> Vec<Name> {
    let mut v = vec![w(&format!(r"{}\MadoT", var("APPDATA"))), w(&format!(r"{}\Temp\MadoT", var("LOCALAPPDATA"))), w(&format!(r"{}\Documents\MadoT", var("USERPROFILE")))];
    if admin() { for p in ["Program Files", "ProgramData"] { v.push(w(&format!(r"{}:\{p}\MadoT", on()))); } }
    v
}
fn keys() -> Vec<Name> {
    let sid = reg::my_sid();
    let mut v = vec![r"HKCU\SOFTWARE\MadoT"];
    if admin() { v.push(r"HKLM\SOFTWARE\MadoT"); v.push(r"HKLM\SOFTWARE\Classes\MadoT.File"); }
    v.iter().map(|k| reg::native(k, &sid).unwrap()).collect()
}
fn snap() -> BTreeMap<String, String> {
    let mut o = BTreeMap::new();
    for b in bases() { look(&disk(&b), show(&b), &mut o, true); }
    look(&disk(&stay()), "stay".into(), &mut o, true);
    for k in keys() { look_reg(&k, &mut o); }
    o
}
fn diff(a: &BTreeMap<String, String>, b: &BTreeMap<String, String>) -> Vec<String> {
    let mut o = vec![];
    for (k, v) in a { match b.get(k) { None => o.push(format!("missing {k} {v}")), Some(x) if x != v => o.push(format!("different {k}\n    was {v}\n    now {x}")), _ => {} } }
    for (k, v) in b { if !a.contains_key(k) { o.push(format!("new {k} {v}")); } }
    o
}
/// Makes the made-up programs of one case and says what could be removed.
fn build(seed: u64, small: bool) -> Vec<Item> {
    clean();
    let d = &mut dice(seed);
    fs::create_dir_all(kept(r"folder\deep")).unwrap();
    for f in ["file.txt", "hard.txt", r"folder\in.txt", r"folder\deep\er.txt"] { fs::write(kept(f), f).unwrap(); }
    let mut items = vec![];
    for b in bases().into_iter().take(if small { 1 } else { 9 }) {
        if small { let d = &mut dice(seed); fs::create_dir_all(disk(&b)).unwrap(); fs::write(disk(&join(&b, &w("one.txt"))), "one").unwrap(); let t = join(&b, &w("two")); fs::create_dir_all(disk(&t)).unwrap(); for i in 0..3 + d.n(3) { fs::write(disk(&join(&t, &w(&format!("{i}")))), "x").unwrap(); } } else { fill(&b, d, 0); }
        let Ok(list) = fs::read_dir(disk(&b)) else { continue };
        let mut inner: Vec<Name> = list.flatten().map(|e| join(&b, &e.file_name().encode_wide().collect::<Vec<_>>())).collect();
        inner.sort();
        if !small && d.yes(4) { items.push(What::File(b.clone())); }
        for i in inner { if small || !d.yes(3) { items.push(What::File(i)); } }
    }
    for k in keys().into_iter().take(if small { 1 } else { 9 }) {
        let mut n = fill_reg(d, k.clone(), if small { 3 } else { 0 });
        if small { n.values.truncate(1); n.kids.truncate(2); if n.kids.is_empty() { let mut x = n.clone(); x.name = w("kid"); n.kids.push(x); } n.values.push(Value { name: w("v"), kind: 1, data: vec![65, 0, 0, 0] }); }
        n.merge(None, rights()).unwrap_or_else(|e| panic!("making {}: {e}", show(&k)));
        if !small && d.yes(3) { items.push(What::Key(k.clone())); continue; }
        for c in &n.kids { if small || d.yes(2) { items.push(What::Key(join(&k, &c.name))); } }
        for v in &n.values { if small || d.yes(2) { items.push(What::Value(k.clone(), v.name.clone())); } }
    }
    if !small { for i in (1..items.len()).rev() { items.swap(i, d.n(i + 1)); } }
    items.into_iter().map(|w| { let hand = matches!(&w, What::File(p) if show(p).contains(r"\Documents\")); Item::new(w, hand, "made up") }).collect()
}
/// Everything of ours goes, whatever its permissions say.
fn clean() {
    for b in bases().into_iter().chain([stay()]) {
        let (dir, n) = parent(&b).unwrap();
        files::walk(dir, false).and_then(|d| files::erase(&d, dir, n)).or_else(|e| if e == No::Gone { Ok(()) } else { Err(e) }).unwrap_or_else(|e| { let l = || { let mut o = BTreeMap::new(); look(&disk(&b), "x".into(), &mut o, true); o }; let x = l(); std::thread::sleep(std::time::Duration::from_secs(8)); let r = files::walk(dir, false).and_then(|d| files::erase(&d, dir, n)); panic!("cleaning {}: {e}\n{x:#?}\n8 s later {r:?} {:#?}", show(&b), l()) });
    }
    for k in keys() { match Node::read(None, &k, rights()) { Ok(n) => n.remove(None, rights()).unwrap(), Err(No::Gone) => {} Err(e) => panic!("{e}") } }
}
fn exists(i: &Item) -> bool {
    match &i.what { What::File(p) => fs::symlink_metadata(disk(p)).is_ok(), What::Key(k) => reg::open_at(k, rights(), false).is_ok(), What::Value(k, v) => reg::open_at(k, rights(), false).and_then(|k| k.values()).is_ok_and(|l| l.iter().any(|x| x.name == *v)), What::Service(s) => shimatsu_core::sched::service_there(s).unwrap_or(false), What::Task(p) => shimatsu_core::sched::task_there(p).unwrap_or(false) }
}

fn many(count: u64, from: u64) {
    let (mut tested, mut boxed, mut stays, mut things, mut swaps) = (0u64, 0u64, BTreeMap::<String, u64>::new(), 0u64, 0u64);
    let begun = std::time::Instant::now();
    for k in from / 50..=(from + count) / 50 { wipe(&home(&format!("M{k}"))); }
    for seed in from..from + count {
        let items = build(seed, false);
        let d = &mut dice(seed ^ 0xABCD);
        let before = snap();
        let h = home(&format!("M{}", seed / 50));
        if seed % 50 == 0 && seed > 50 { wipe(&home(&format!("M{}", seed / 50 - 1))); }
        let mut v = open(&h);
        assert!(v.interrupted.is_empty() && v.lost.is_empty(), "seed {seed}: {:?} {:?}", v.interrupted, v.lost);
        let j = v.remove(&format!("case {seed}"), None, items, seed).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let id = v.jobs[j].id.clone();
        for i in &v.jobs[j].items {
            tested += 1;
            match &i.state {
                State::Boxed => { boxed += 1; things += i.size.things; assert!(!exists(i), "seed {seed}: still there: {}", i.what); }
                State::Stays(why) => { *stays.entry(why.clone()).or_default() += 1; assert!(exists(i) || why.contains("goes along"), "seed {seed}: gone but not boxed: {} {why}", i.what); }
                s => panic!("seed {seed}: {s:?}"),
            }
        }
        // What stayed is exactly as it was.
        let after = snap();
        let wrong: Vec<_> = diff(&before, &after).into_iter().filter(|l| !l.starts_with("missing") && !l.contains(" REG ")).collect();
        assert!(wrong.is_empty(), "seed {seed} after removing:\n{}", wrong.join("\n"));
        if d.yes(2) { let n = v.jobs.len(); drop(v); v = open(&h); assert!(v.interrupted.is_empty() && v.jobs.len() == n, "seed {seed}: reopened differently"); }
        let j = v.jobs.iter().position(|x| x.id == id).unwrap();
        let list: Vec<usize> = v.jobs[j].boxed().map(|b| b.0).collect();
        if d.yes(3) && !list.is_empty() {
            // Something new at an old place: asked about first, and nothing is lost when they swap.
            let n = *d.pick(&list);
            let it = v.jobs[j].items[n].clone();
            match &it.what {
                What::File(p) => { fs::create_dir_all(disk(p)).unwrap_or_else(|e| panic!("{e}")); fs::write(disk(&join(p, &w("new.txt"))), "new").unwrap(); }
                What::Key(k) => Node { name: k.clone(), sd: reg::from_sddl(&format!("O:{}G:BAD:(A;CI;KA;;;WD)", if admin() { "BA".into() } else { reg::my_sid() })), values: vec![Value { name: w("new"), kind: 4, data: vec![1, 0, 0, 0] }], ..Default::default() }.merge(None, rights()).unwrap(),
                What::Value(k, x) => if let Ok(k) = reg::open_at(k, rights(), true) { k.set(x, 1, b"n\0e\0w\0\0\0").unwrap() },
                // This trial plants no services or tasks.
                What::Service(_) | What::Task(_) => {}
            }
            if exists(&it) {
                swaps += 1;
                let here = snap();
                assert_eq!(v.undo(&id, Some(&[n]), Clash::Ask, seed).unwrap(), vec![(n, Err(No::Taken))], "seed {seed}: {}", it.what);
                assert!(diff(&here, &snap()).is_empty(), "seed {seed}: asking changed something");
                let r = v.undo(&id, Some(&[n]), Clash::Swap, seed).unwrap();
                assert_eq!(r, vec![(n, Ok(()))], "seed {seed}: {}", it.what);
                let made = v.jobs.last().unwrap();
                assert!(made.title.starts_with("Made way") && made.items[0].state == State::Boxed, "seed {seed}");
                let m = made.id.clone();
                v.erase(&m).unwrap_or_else(|e| panic!("seed {seed}: erasing: {e}"));
            }
        }
        if d.yes(3) { let some: Vec<usize> = list.iter().copied().filter(|_| d.yes(2)).collect(); for (n, r) in v.undo(&id, Some(&some), Clash::Ask, seed).unwrap() { r.unwrap_or_else(|e| panic!("seed {seed}: undo {n}: {e}")); } }
        for (n, r) in v.undo(&id, None, Clash::Ask, seed).unwrap() { r.unwrap_or_else(|e| { let i = &v.jobs[j].items[n]; let mut o = BTreeMap::new(); if let What::File(p) = &i.what { look(&disk(p), "there".into(), &mut o, true); look(&disk(&i.place), "box".into(), &mut o, true); } panic!("seed {seed}: undo {n} {}: {e} {:?}\n{o:#?}\nall: {:#?}", i.what, i.state, v.jobs[j].items.iter().map(|i| format!("{} {:?}", i.what, i.state)).collect::<Vec<_>>()) }); }
        let wrong = diff(&before, &snap());
        assert!(wrong.is_empty(), "seed {seed} after undo, {} differences:\n{}", wrong.len(), wrong[..wrong.len().min(8)].join("\n"));
        if d.yes(4) {
            // Out for good: links inside must not take along what they point to.
            let mut rest = BTreeMap::new();
            look(&disk(&stay()), "stay".into(), &mut rest, true);
            let again: Vec<Item> = v.jobs[j].items.clone();
            let j = v.remove("again", None, again, seed).unwrap();
            let id = v.jobs[j].id.clone();
            v.erase(&id).unwrap_or_else(|e| panic!("seed {seed}: erasing: {e}"));
            assert!(v.jobs[j].boxed().next().is_none());
            let mut now = BTreeMap::new();
            look(&disk(&stay()), "stay".into(), &mut now, true);
            assert!(diff(&rest, &now).is_empty(), "seed {seed}: erasing reached outside: {:?}", diff(&rest, &now));
            for e in fs::read_dir(disk(&join(&h, &w(&id)))).unwrap().flatten() { assert!(!e.path().is_dir(), "seed {seed}: something left in the box"); }
        }
    }
    clean();
    println!("{count} cases in {:.0} s: {tested} things asked, {boxed} boxed (with {things} inside), {swaps} swaps. All came back exactly.", begun.elapsed().as_secs_f32());
    for (w, n) in stays { println!("  stayed {n}: {w}"); }
}

// ---- power cuts ----

/// Saving a program's settings, since round 2 with every copy forced onto the disk together: the power goes at every
/// step, and again while it's put right. The registry is never touched, nothing is left half done, and whatever the box
/// says it saved comes back after an uninstaller deleted it.
fn save_cuts(seeds: u64) {
    if admin() { reg::take_privileges(); }
    let h = home("C");
    let (mut steps, mut again) = (0i64, 0);
    let title = format!("{}cut", shimatsu_core::vault::SAVED);
    for seed in 1..=seeds {
        for at in 1.. {
            wipe(&h);
            build(seed, true);
            let before = snap();
            let done = child("save", seed, at) == 0;
            let d = &mut dice(seed * 1000 + at as u64);
            for _ in 0..d.n(4) { let n = 1 + d.n(25) as i64; if child("open", seed, n) == 77 { again += 1; } }
            let at_ = format!("seed {seed}, save cut at {at}");
            let mut v = open(&h);
            assert!(v.lost.is_empty(), "{at_}: lost {:?}", v.lost);
            drop(v);
            v = open(&h);
            assert!(v.interrupted.is_empty(), "{at_}: never settles");
            let changed = diff(&before, &snap());
            assert!(changed.is_empty(), "{at_}: saving changed something:\n{}", changed.join("\n"));
            match v.jobs.iter().find(|j| j.title == title) {
                None => assert!(!done, "{at_}: done, but no job"),
                Some(j) => {
                    for i in &j.items { assert!(matches!(i.state, State::Boxed | State::Stays(_)), "{at_}: left open: {} {:?}", i.what, i.state); }
                    let saved: Vec<Item> = j.items.iter().filter(|i| i.state == State::Boxed).cloned().collect();
                    assert!(!done || saved.len() == j.items.len(), "{at_}: done, but not all saved");
                    // As the uninstaller would: away with what the box says it has.
                    for i in &saved {
                        match &i.what {
                            What::Key(k) => { if let Ok(n) = Node::read(None, k, rights()) { n.remove(None, rights()).unwrap(); } }
                            What::Value(k, x) => { let _ = reg::open_at(k, rights(), true).and_then(|k| k.unset(x)); }
                            _ => {}
                        }
                    }
                    let id = j.id.clone();
                    for (n, r) in v.undo(&id, None, Clash::Ask, seed).unwrap() { r.unwrap_or_else(|e| panic!("{at_}: undo {n}: {e}")); }
                    let wrong = diff(&before, &snap());
                    assert!(wrong.is_empty(), "{at_}: after undo:\n{}", wrong.join("\n"));
                }
            }
            if done { steps += at - 1; break; }
        }
    }
    wipe(&h);
    clean();
    println!("power cut at every step of saving, {seeds} made-up programs: {steps} steps, and {again} more cuts while putting things right. The registry untouched; all that was saved came back.");
}

/// What the small made-up program left here, found by looking.
fn there() -> Vec<Item> {
    let (b, k) = (bases().remove(0), keys().remove(0));
    let mut f: Vec<What> = fs::read_dir(disk(&b)).unwrap().flatten().map(|e| What::File(join(&b, &e.file_name().encode_wide().collect::<Vec<_>>()))).collect();
    let n = Node::read(None, &k, rights()).unwrap();
    f.extend(n.kids.iter().map(|c| What::Key(join(&k, &c.name))));
    f.extend(n.values.iter().map(|v| What::Value(k.clone(), v.name.clone())));
    f.into_iter().map(|w| Item::new(w, false, "")).collect()
}

fn step(phase: &str, seed: u64, at: i64) {
    let items = if phase == "remove" { there() } else { vec![] };
    let h = home("C");
    cut::LEFT.store(if at < 0 { i64::MAX } else { at }, SeqCst);
    let mut v = open(&h);
    let last = v.jobs.last().map(|j| j.id.clone());
    match phase {
        "open" => {}
        "remove" => { v.remove("cut", None, items, seed).unwrap(); }
        "save" => { v.save("cut", None, there().into_iter().filter(|i| matches!(i.what, What::Key(_) | What::Value(..))).collect(), seed).unwrap(); }
        "undo" => { for (_, r) in v.undo(&last.unwrap(), None, Clash::Ask, seed).unwrap() { r.unwrap(); } }
        "swap" => { for (_, r) in v.undo(&last.unwrap(), None, Clash::Swap, seed).unwrap() { r.unwrap(); } }
        "erase" => v.erase(&last.unwrap()).unwrap(),
        _ => panic!(),
    }
    let used = i64::MAX - cut::LEFT.load(SeqCst);
    if at < 0 { println!("{used}"); }
}
fn child(phase: &str, seed: u64, at: i64) -> i32 {
    let mut c = Command::new(std::env::current_exe().unwrap());
    if !admin() { c.arg("user"); }
    let o = c.args([phase, &seed.to_string(), &at.to_string()]).output().unwrap();
    let code = o.status.code().unwrap_or(-1);
    assert!(code == 0 || code == 77, "child {phase} {seed} {at}: {code}\n{}", String::from_utf8_lossy(&o.stderr));
    code
}
fn wipe(h: &Name) { let (d, n) = parent(h).unwrap(); if let Ok(o) = files::walk(d, false) { files::erase(&o, d, n).unwrap(); } }
fn cuts(seeds: u64) {
    if admin() { reg::take_privileges(); }
    let h = home("C");
    let mut total = BTreeMap::new();
    let mut again = 0;
    for seed in 1..=seeds {
        for phase in ["remove", "undo", "swap", "erase"] {
            for at in 1.. {
                wipe(&h);
                let items = build(seed, true);
                let before = snap();
                if phase != "remove" {
                    let mut v = open(&h);
                    v.remove("cut", None, items.clone(), seed).unwrap();
                    // Without administrator rights, keys an administrator owns stay: undo couldn't give them back as they were.
                    assert!(v.jobs[0].items.iter().all(|i| i.state == State::Boxed || !admin() && matches!(&i.state, State::Stays(why) if *why == No::NeedsAdmin.to_string())), "{:?}", v.jobs[0].items.iter().map(|i| (i.what.to_string(), &i.state)).collect::<Vec<_>>());
                    let items: Vec<Item> = v.jobs[0].items.iter().filter(|i| i.state == State::Boxed).cloned().collect();
                    if phase == "swap" { for i in &items { match &i.what { What::File(p) => { fs::create_dir_all(disk(p)).unwrap(); } What::Key(k) => Node { name: k.clone(), sd: reg::from_sddl(&format!("O:{}G:BAD:(A;CI;KA;;;WD)", reg::my_sid())), ..Default::default() }.merge(None, rights()).unwrap(), What::Value(k, x) => reg::open_at(k, rights(), true).unwrap().set(x, 4, &[1, 2, 3, 4]).unwrap(), What::Service(_) | What::Task(_) => {} } } }
                }
                let done = child(phase, seed, at) == 0;
                // The power goes again while it's putting things right. Up to three times.
                let d = &mut dice(seed * 1000 + at as u64);
                for _ in 0..d.n(4) { let n = 1 + d.n(25) as i64; if child("open", seed, n) == 77 { again += 1; } }
                let at_ = format!("seed {seed}, {phase} cut at {at}");
                let mut v = open(&h);
                assert!(v.lost.is_empty(), "{at_}: lost {:?}", v.lost);
                drop(v);
                v = open(&h);
                assert!(v.interrupted.is_empty(), "{at_}: never settles");
                let now = snap();
                let way: Vec<_> = v.jobs.iter().filter(|j| j.title.starts_with("Made way")).flat_map(|j| j.items.clone()).collect();
                match v.jobs.iter().find(|j| j.title == "cut") {
                    None => assert!(phase == "remove" && diff(&before, &now).is_empty(), "{at_}: no journal but something changed"),
                    Some(j) => for i in &j.items {
                        match &i.state {
                            State::Boxed => assert!(!exists(i) || phase == "swap", "{at_}: in both places: {}", i.what),
                            State::Stays(_) | State::Returned => assert!(exists(i), "{at_}: in neither place: {} {:?}", i.what, i.state),
                            State::Erased => assert!(phase == "erase" && !exists(i), "{at_}"),
                            s => panic!("{at_}: left open: {s:?}"),
                        }
                    },
                }
                if phase != "erase" {
                    // Whatever happened, undo brings it all back.
                    if let Some(id) = v.jobs.iter().find(|j| j.title == "cut").map(|j| j.id.clone()) { for (n, r) in v.undo(&id, None, if phase == "swap" { Clash::Swap } else { Clash::Ask }, seed).unwrap() { r.unwrap_or_else(|e| panic!("{at_}: undo {n}: {e}")); } }
                    let wrong = diff(&before, &snap());
                    assert!(wrong.is_empty(), "{at_}: after undo:\n{}", wrong.join("\n"));
                    let _ = way;
                }
                if done { *total.entry(phase).or_insert(0) += at - 1; break; }
            }
        }
    }
    wipe(&h);
    clean();
    println!("power cut at every step, {seeds} made-up programs: {total:?}, and {again} more cuts while putting things right. Nothing lost, nothing half done.");
}

// ---- tricks ----

fn cmd(s: &str) -> String { let o = std::os::windows::process::CommandExt::raw_arg(&mut Command::new("cmd"), format!("/c {s}")).output().unwrap(); String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr) }
/// The box empties itself: only what is too old, never a second early, never what's kept for good or still young.
/// The time is told to the box, so the PC's clock doesn't matter.
fn tidy() {
    const DAY: u64 = 86400;
    let (t, mut wrong) = (2_000_000_000u64, 0);
    let mut is = |ok: bool, what: &str| { println!("{} {what}", if ok { "ok   " } else { wrong += 1; "WRONG" }); };
    for days in [7u64, 30, 90] {
        let h = home("Y");
        wipe(&h);
        let dir = |n: &str| format!(r"C:\Program Files\MadoT {n}");
        let mut v = open(&h);
        let mut ids = vec![];
        for (n, at) in [("old", t), ("young", t + 10 * DAY), ("kept", t), ("undone", t)] {
            let _ = fs::remove_dir_all(dir(n));
            fs::create_dir_all(dir(n)).unwrap();
            fs::write(format!(r"{}\a.txt", dir(n)), n).unwrap();
            let j = v.remove(n, None, vec![Item::new(file(&dir(n)), true, "")], at).unwrap();
            assert!(v.jobs[j].boxed().count() == 1 && !Path::new(&dir(n)).exists());
            ids.push(v.jobs[j].id.clone());
        }
        v.keep(&ids[2], true).unwrap();
        v.undo(&ids[3], None, Clash::Ask, t).unwrap();
        let held = |v: &Vault| ids.iter().map(|id| v.jobs.iter().find(|j| &j.id == id).map_or(9, |j| j.boxed().count())).collect::<Vec<_>>();
        is(v.tidy(t - 5 * DAY, days) == 0 && held(&v) == [1, 1, 1, 0], &format!("{days} days: a clock that went back deletes nothing"));
        is(v.tidy(t + days * DAY, days) == 0 && held(&v) == [1, 1, 1, 0], &format!("{days} days: on the last second everything is still there"));
        is(v.tidy(t + days * DAY + 1, days) == 0 && held(&v) == [1, 1, 1, 0], &format!("{days} days: a second later it's only written down that its time is up"));
        is(v.tidy(t + (days + 3) * DAY, days) == 1 && held(&v) == [0, 1, 1, 0], &format!("{days} days: three days after that only the old one is deleted"));
        is(!disk(&join(&join(&h, &w(&ids[0])), &w(r"0\MadoT old"))).exists(), &format!("{days} days: and it's gone from the disk"));
        drop(v);
        let mut v = open(&h);
        is(held(&v) == [0, 1, 1, 0] && v.lost.is_empty(), &format!("{days} days: the same after opening the box again"));
        let back = [1, 2].iter().all(|&i| v.undo(&ids[i], None, Clash::Ask, t).unwrap().iter().all(|r| r.1.is_ok()));
        is(back && ["young", "kept", "undone"].iter().all(|n| fs::read_to_string(format!(r"{}\a.txt", dir(n))).is_ok_and(|s| s == *n)), &format!("{days} days: the young one and the kept one come back"));
        for n in ["young", "kept", "undone"] { let _ = fs::remove_dir_all(dir(n)); }
    }
    println!("tidy: WRONG {wrong}");
}

fn one(v: &mut Vault, what: What) -> State { let j = v.remove("trick", None, vec![Item::new(what, true, "")], 1).unwrap(); v.jobs[j].items[0].state.clone() }
fn file(s: &str) -> What { What::File(w(s)) }
fn key(s: &str) -> What { What::Key(reg::native(s, &reg::my_sid()).unwrap()) }
fn no(n: No) -> State { State::Stays(n.to_string()) }
fn tricks() {
    reg::take_privileges();
    let h = home("T");
    wipe(&h);
    for p in ["MadoLink", "MadoReal", "MadoRace", "MadoDecoy"] { files::erase(&files::walk(&w("C:"), false).unwrap(), &w(r"C:\"), &w(p)).unwrap(); }
    let mut v = open(&h);
    let mut n = 0;
    let mut is = |a: State, b: State, what: &str| { n += 1; println!("{} {what}: {}", if a == b { "ok   " } else { "WRONG" }, match &a { State::Stays(s) => s.clone(), s => format!("{s:?}") }); };

    cmd(r"mklink /J C:\MadoLink C:\Windows & mkdir C:\MadoReal & mkdir C:\Windows\MadoDecoy & echo x> C:\Windows\MadoDecoy\x.txt & subst X: C:\Windows & subst Y: C:\MadoReal & mkdir C:\MadoReal\sub");
    is(one(&mut v, file(r"C:\MadoLink\MadoDecoy")), no(No::Link), "a link that leads into Windows");
    is(one(&mut v, file(r"X:\MadoDecoy")), no(No::Link), "a made-up drive that is Windows");
    is(one(&mut v, file(r"Y:\sub")), no(No::Link), "a made-up drive that is an ordinary folder");
    is(one(&mut v, file(r"C:\MadoLink")), State::Boxed, "the link itself");
    assert!(Path::new(r"C:\Windows\MadoDecoy\x.txt").exists());
    let id = v.jobs.last().unwrap().id.clone();
    v.erase(&id).unwrap();
    assert!(Path::new(r"C:\Windows\MadoDecoy\x.txt").exists(), "erasing the link reached Windows");
    if Path::new(r"V:\").exists() {
        cmd(r"fsutil 8dot3name set V: 0 & mkdir V:\WindowsLonger\MadoLongName & echo x> V:\WindowsLonger\MadoLongName\x.txt");
        let short = cmd(r"dir /x V:\*").lines().find(|l| l.contains("WindowsLonger")).and_then(|l| l.split_whitespace().find(|w| w.contains('~')).map(|s| s.to_string())).expect("a short name");
        assert!(Path::new(&format!(r"V:\{short}\MadoLongName")).exists());
        is(one(&mut v, file(&format!(r"V:\{short}\MadoLongName"))), no(No::Link), &format!("a short name ({short})"));
        is(one(&mut v, file(&format!(r"V:\{short}"))), no(No::Link), "the short name itself");
    }
    is(one(&mut v, file(r"\\localhost\C$\MadoReal")), no(No::OddName), "this PC through the network");
    is(one(&mut v, file(r"\\?\C:\MadoReal")), no(No::OddName), "a name for insiders");
    is(one(&mut v, file(r"C:\Windows\System32\drivers\etc\hosts")), no(No::Windows), "a file of Windows");
    is(one(&mut v, file(r"C:\ProgramData\Shimatsu")), no(No::Ours), "the box itself");
    is(one(&mut v, file(r"C:\ProgramData\Shimatsu\BoxT\x")), no(No::Ours), "something in the box");
    let hold = fs::File::create(r"C:\MadoReal\sub\open.txt").unwrap();
    is(one(&mut v, file(r"C:\MadoReal")), no(No::InUse), "a folder with an open file");
    let lone = fs::OpenOptions::new().read(true).share_mode(0).open(r"C:\MadoReal\sub\open.txt");
    drop(lone);
    drop(hold);
    let hold = fs::OpenOptions::new().read(true).share_mode(1).open(r"C:\MadoReal\sub\open.txt").unwrap();
    is(one(&mut v, file(r"C:\MadoReal\sub\open.txt")), no(No::InUse), "an open file");
    drop(hold);
    is(one(&mut v, file(r"C:\MadoReal\nothing")), no(No::Gone), "something that isn't there");
    unsafe { SetFileAttributesW(wz(r"C:\MadoReal\sub\open.txt").as_ptr(), FILE_ATTRIBUTE_OFFLINE); }
    is(one(&mut v, file(r"C:\MadoReal")), no(No::Away), "a folder with a file that's only online");

    // Links in the registry
    let soft = |s: &str| reg::native(&format!(r"HKLM\SOFTWARE\{s}"), "").unwrap();
    let target = w(r"\REGISTRY\MACHINE\SOFTWARE\Microsoft");
    let link = Node { name: soft("MadoLink"), flags: 2, sd: reg::from_sddl("O:BAG:BAD:(A;CI;KA;;;BA)"), values: vec![Value { name: w("SymbolicLinkValue"), kind: 6, data: reg::bytes(&target) }], ..Default::default() };
    link.merge(None, ADMIN).unwrap();
    is(one(&mut v, key(r"HKLM\SOFTWARE\MadoLink\Windows")), no(No::Link), "a registry link that leads into Windows");
    is(one(&mut v, key(r"HKLM\SOFTWARE\MadoLink")), State::Boxed, "the registry link itself");
    assert!(reg::open_at(&join(&target, &w("Windows")), ADMIN, false).is_ok());
    is(one(&mut v, key(r"HKLM\SYSTEM\CurrentControlSet\Services\Spooler")), no(No::Windows), "a service of Windows");
    is(one(&mut v, key(r"HKLM\SOFTWARE\Classes\CLSID\{00021401-0000-0000-C000-000000000046}")), no(No::Windows), "a part of Windows");
    is(one(&mut v, key(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run")), no(No::Windows), "the whole startup list");
    is(one(&mut v, key(r"HKLM\SOFTWARE\Classes\ADODB.Command")), no(No::Windows), "a file type only its owner gives away");
    is(one(&mut v, key(r"HKLM\SOFTWARE\Classes\AudioCD")), no(No::Windows), "a file type from the list");
    const TI: &str = "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";
    fs::create_dir_all(r"C:\MadoReal\old\a\b").unwrap();
    unsafe { SetFileAttributesW(wz(r"C:\MadoReal\sub\open.txt").as_ptr(), FILE_ATTRIBUTE_NORMAL); }
    unsafe { assert!(SetFileSecurityW(wz(r"C:\MadoReal\old\a\b").as_ptr(), 1, reg::from_sddl(&format!("O:{TI}")).as_ptr() as _) != 0); }
    is(one(&mut v, file(r"C:\MadoReal\old\a\b")), no(No::Windows), "a folder Windows owns");
    is(one(&mut v, file(r"C:\MadoReal\old")), no(No::Windows), "a folder with one of those deep inside");
    files::erase(&files::walk(&w(r"C:\MadoReal"), false).unwrap(), &w(r"C:\MadoReal"), &w("old")).unwrap();
    is(one(&mut v, key(r"HKLM\SOFTWARE\nothing")), no(No::Gone), "a key that isn't there");

    // Two at once, and someone else's box
    is(try_open(&h).err().map_or(State::Boxed, no), no(No::OtherWindow), "a second window");
    let evil = w(r"C:\ProgramData\Shimatsu\BoxE");
    wipe(&evil);
    files::own_folder(&evil, &format!("O:{}D:(A;OICI;FA;;;WD)", reg::my_sid()), &[]).unwrap();
    is(try_open(&evil).err().map_or(State::Boxed, no), no(No::NotOurs), "a box someone else made before us");
    wipe(&evil);
    cmd(r"mklink /J C:\ProgramData\Shimatsu\BoxE C:\MadoReal");
    is(try_open(&evil).err().map_or(State::Boxed, no), no(No::NotOurs), "a box that is a link");
    wipe(&evil);
    assert!(Path::new(r"C:\MadoReal\sub").exists());

    // Damaged backups
    unsafe { SetFileAttributesW(wz(r"C:\MadoReal\sub\open.txt").as_ptr(), FILE_ATTRIBUTE_NORMAL); }
    Node { name: soft("MadoBad"), sd: reg::from_sddl("O:BAG:BAD:(A;CI;KA;;;BA)"), values: vec![Value { name: w("v"), kind: 4, data: vec![1, 2, 3, 4] }], ..Default::default() }.merge(None, ADMIN).unwrap();
    is(one(&mut v, key(r"HKLM\SOFTWARE\MadoBad")), State::Boxed, "a key, to damage its backup");
    let id = v.jobs.last().unwrap().id.clone();
    let bad = disk(&join(&join(&h, &w(&id)), &w("0.key")));
    let good = fs::read(&bad).unwrap();
    let mut refused = 0;
    for i in 0..good.len() { let mut b = good.clone(); b[i] ^= 0x10; fs::write(&bad, &b).unwrap(); if v.undo(&id, None, Clash::Ask, 1).unwrap()[0].1 == Err(No::Damaged) { refused += 1; } assert!(reg::open_at(&soft("MadoBad"), ADMIN, false).is_err()); }
    for i in 0..good.len() { fs::write(&bad, &good[..i]).unwrap(); if v.undo(&id, None, Clash::Ask, 1).unwrap()[0].1 == Err(No::Damaged) { refused += 1; } }
    println!("{} damaged backups: {refused} of {} refused", if refused == good.len() * 2 { "ok   " } else { "WRONG" }, good.len() * 2);
    fs::write(&bad, &good).unwrap();
    assert_eq!(v.undo(&id, None, Clash::Ask, 1).unwrap()[0].1, Ok(()));
    v.remove("again", None, vec![Item::new(key(r"HKLM\SOFTWARE\MadoBad"), true, ""), Item::new(file(r"C:\MadoReal\sub"), true, "")], 1).unwrap();
    let id = v.jobs.last().unwrap().id.clone();
    drop(v);

    // A damaged journal: whatever is in the box is never thrown away, and nothing crashes.
    let jp = disk(&join(&join(&h, &w(&id)), &w("journal")));
    let good = fs::read(&jp).unwrap();
    let (mut known, mut shown, mut put_back) = (0, 0, 0);
    for i in (0..good.len()).step_by(3) {
        let mut b = good.clone();
        b[i] ^= 0x41;
        fs::write(&jp, &b).unwrap();
        let v = open(&h);
        match v.jobs.iter().find(|j| j.id == id) { Some(j) => { known += 1; for it in &j.items { let inbox = disk(&join(&join(&h, &w(&id)), &w("1\\sub"))).exists(); assert!(!matches!(it.what, What::File(_)) || (it.state == State::Boxed) == inbox, "byte {i}: {:?} but in the box: {inbox}", it.state); assert!((it.state == State::Boxed) != exists(it), "byte {i}: {} {:?}, but there: {}", it.what, it.state, exists(it)); }
            // A key may have been put back, to be safe. Out again for the next round.
            if let Ok(n) = Node::read(None, &soft("MadoBad"), ADMIN) { put_back += 1; assert!(n.values[0].data == [1, 2, 3, 4]); n.remove(None, ADMIN).unwrap(); } } None => { assert!(v.lost.contains(&id), "byte {i}: the box forgot something"); shown += 1; } }
    }
    println!("ok    damaged journal: {known} times still understood (the key put back {put_back} times), {shown} times shown as lost and kept");
    fs::write(&jp, &good).unwrap();

    // The disk is behind the journal: the journal says moved, but it never reached the disk.
    let mut v = open(&h);
    fs::rename(disk(&join(&join(&h, &w(&id)), &w("1\\sub"))), r"C:\MadoReal\sub").unwrap();
    let r = v.undo(&id, None, Clash::Ask, 1).unwrap();
    println!("{} a move that never reached the disk: {r:?}", if r.iter().all(|r| r.1.is_ok()) && Path::new(r"C:\MadoReal\sub\open.txt").exists() { "ok   " } else { "WRONG" });

    // A journal from a newer version: left alone, to the last byte.
    drop(v);
    let body = 99u64.to_le_bytes();
    let mut b = good.clone();
    b.extend(8u64.to_le_bytes()); b.extend(reg::fnv(&body).to_le_bytes()); b.extend(body);
    fs::write(&jp, &b).unwrap();
    let v2 = open(&h);
    println!("{} a journal from a newer version", if v2.lost.contains(&id) && fs::read(&jp).unwrap() == b { "ok   " } else { "WRONG" });
    drop(v2);
    fs::write(&jp, &good).unwrap();
    let mut v = open(&h);

    // A box with only a saved key in it, and a journal nobody can read: kept and shown.
    one(&mut v, key(r"HKLM\SOFTWARE\MadoBad"));
    let id2 = v.jobs.last().unwrap().id.clone();
    drop(v);
    let jp2 = disk(&join(&join(&h, &w(&id2)), &w("journal")));
    let good2 = fs::read(&jp2).unwrap();
    for junk in [vec![], vec![0u8; 900], good2[..20].to_vec(), b"hello".to_vec()] {
        fs::write(&jp2, &junk).unwrap();
        for _ in 0..2 { let v = open(&h); assert!(v.lost.contains(&id2), "an unreadable journal of {} bytes was thrown away", junk.len()); }
        assert!(disk(&join(&join(&h, &w(&id2)), &w("0.key"))).exists());
    }
    println!("ok    a journal nobody can read: the saved key is kept");
    fs::write(&jp2, &good2).unwrap();
    let mut v = open(&h);

    swapped(&mut v);
    cmd(r"subst X: /d & subst Y: /d & rmdir /s /q C:\Windows\MadoDecoy");
    drop(v);
    wipe(&h);
}
/// A drive with only so much room left, from nothing at all upwards.
fn full() {
    let h = home("F");
    let ballast = format!(r"{}:\ballast", on());
    let fill = |free: u64| {
        let _ = fs::remove_file(&ballast);
        let room = || { let mut n = 0u64; unsafe { GetDiskFreeSpaceExW(wz(&format!("{}:\\", on())).as_ptr(), &mut n, std::ptr::null_mut(), std::ptr::null_mut()) }; n };
        let f = fs::File::create(&ballast).unwrap();
        // Windows needs a little for the ballast itself, so it's made smaller until it fits.
        let mut size = room().saturating_sub(free);
        while f.set_len(size).is_err() { size = size.saturating_sub(4096); }
    };
    let (mut all, mut some, mut none, mut later) = (0, 0, 0, 0);
    for (round, free) in (0..120u64).map(|i| i * 2048).enumerate() {
        let seed = round as u64 + 1;
        for phase in ["removing", "undo", "erasing"] {
            let _ = fs::remove_file(&ballast);
            wipe(&h);
            let items = build(seed, true);
            let before = snap();
            let mut v = open(&h);
            let t = format!("{phase} with {free} free");
            if phase == "removing" { fill(free); }
            let r = v.remove("full", None, items, seed);
            if phase == "removing" {
                match &r {
                    Err(e) => { none += 1; assert!(diff(&before, &snap()).is_empty(), "{t}: {e}, but something changed"); }
                    Ok(j) => {
                        for i in &v.jobs[*j].items { assert!((i.state == State::Boxed) != exists(i) && matches!(i.state, State::Boxed | State::Stays(_)), "{t}: {} {:?}", i.what, i.state); }
                        if v.jobs[*j].items.iter().all(|i| i.state == State::Boxed) { all += 1 } else { some += 1 }
                    }
                }
            } else {
                let id = v.jobs[r.unwrap()].id.clone();
                fill(free);
                if phase == "undo" { for (n, r) in v.undo(&id, None, Clash::Ask, seed).unwrap() { let i = &v.jobs[0].items[n]; assert!(r.is_ok() == (i.state == State::Returned) && r.is_ok() == exists(i), "{t}: {} {r:?} {:?}", i.what, i.state); later += r.is_err() as u32; } }
                else { let _ = v.erase(&id); }
            }
            let was: Vec<State> = v.jobs.first().map(|j| j.items.iter().map(|i| i.state.clone()).collect()).unwrap_or_default();
            drop(v);
            fs::remove_file(&ballast).unwrap();
            let mut v = open(&h);
            assert!(v.lost.is_empty(), "{t}: {:?}", v.lost);
            if let Some(j) = v.jobs.first() {
                let now: Vec<State> = j.items.iter().map(|i| i.state.clone()).collect();
                assert!(phase == "erasing" || was.iter().zip(&now).all(|(a, b)| (*a == State::Boxed) == (*b == State::Boxed)), "{t}: said {was:?}, after a new start {now:?}");
                let id = j.id.clone();
                if phase != "erasing" { for (n, r) in v.undo(&id, None, Clash::Ask, seed).unwrap() { assert!(r.is_ok(), "{t}: later undo {n}: {r:?}"); } }
            }
            if phase != "erasing" { let d = diff(&before, &snap()); assert!(d.is_empty(), "{t}: {}", d.join("\n")); }
        }
    }
    let _ = fs::remove_file(&ballast);
    wipe(&h);
    clean();
    println!("ok    a full drive, 120 sizes of room left: all went {all} times, some {some} times, nothing {none} times; {later} things had to wait for room before coming back. Nothing lost.");
}

/// Someone swaps something for a link into Windows at exactly one moment, and that for every moment there is.
fn swapped(v: &mut Vault) {
    const DECOY: &str = r"C:\Windows\MadoDecoy\app";
    // The folder on the way, the thing itself, a folder inside the thing, and for undo a new folder at the old place.
    const WAYS: [(&str, fn()); 4] = [
        ("the folder it's in", || { if fs::rename(r"C:\MadoRace\app", r"C:\MadoRace\away").is_ok() || !Path::new(r"C:\MadoRace\app").exists() { let _ = fs::rename(r"C:\MadoRace\link", r"C:\MadoRace\app"); } }),
        ("the thing itself", || { if fs::rename(r"C:\MadoRace\app\thing", r"C:\MadoRace\was").is_ok() || fs::symlink_metadata(r"C:\MadoRace\app\thing").is_err() { let _ = fs::rename(r"C:\MadoRace\link", r"C:\MadoRace\app\thing"); } }),
        ("a folder inside it", || { if fs::rename(r"C:\MadoRace\app\thing\deep", r"C:\MadoRace\was").is_ok() { let _ = fs::rename(r"C:\MadoRace\link", r"C:\MadoRace\app\thing\deep"); } }),
        ("the folder two up", || { if fs::rename(r"C:\MadoRace", r"C:\MadoRace2").is_ok() { let _ = fs::rename(r"C:\MadoRace2\link", r"C:\MadoRace"); } }),
    ];
    let clear = || for n in ["MadoRace", "MadoRace2"] { files::erase(&files::walk(&w("C:"), false).unwrap(), &w("C:"), &w(n)).unwrap(); };
    let decoy = || { let mut o = BTreeMap::new(); look(Path::new(r"C:\Windows\MadoDecoy"), "decoy".into(), &mut o, true); o };
    fs::create_dir_all(format!(r"{DECOY}\thing\deep")).unwrap();
    for f in ["thing.txt", r"thing\a.txt", r"thing\deep\b.txt"] { fs::write(format!(r"{DECOY}\{f}"), "Windows' own").unwrap(); }
    let real = decoy();
    for (what, f) in WAYS {
        for phase in ["removing", "undo", "erasing"] {
            let (mut done, mut refused, mut hit) = (0, 0, 0);
            for at in 1.. {
                clear();
                fs::create_dir_all(r"C:\MadoRace\app\thing\deep").unwrap();
                for f in [r"thing\a.txt", r"thing\deep\b.txt"] { fs::write(format!(r"C:\MadoRace\app\{f}"), "mine").unwrap(); }
                cmd(&format!(r"mklink /J C:\MadoRace\link {DECOY}"));
                let item = vec![Item::new(file(r"C:\MadoRace\app\thing"), true, "")];
                let arm = || *cut::MEANWHILE.lock().unwrap() = Some((at, f));
                if phase == "removing" { arm(); }
                let j = v.remove("swapped", None, item, 1).unwrap();
                let id = v.jobs[j].id.clone();
                let ok = match phase {
                    "removing" => v.jobs[j].items[0].state == State::Boxed,
                    "undo" => { arm(); v.undo(&id, None, Clash::Ask, 1).unwrap()[0].1.is_ok() }
                    _ => { arm(); v.erase(&id).is_ok() }
                };
                let left = cut::MEANWHILE.lock().unwrap().take().unwrap().0;
                let now = decoy();
                assert!(diff(&real, &now).is_empty(), "{what} swapped while {phase}, step {at}: {:?}", diff(&real, &now));
                if v.jobs[j].items[0].state == State::Boxed {
                    let p = disk(&v.jobs[j].items[0].place);
                    let m = fs::symlink_metadata(&p).unwrap_or_else(|e| panic!("{what}, {phase}, {at}: {e}"));
                    assert!(m.file_attributes() & 0x400 != 0 || fs::read_to_string(p.join("a.txt")).unwrap() == "mine", "{what}, {phase}, {at}: not ours");
                }
                if ok { done += 1 } else { refused += 1 }
                let _ = v.erase(&id);
                assert!(diff(&real, &decoy()).is_empty(), "{what} swapped while {phase}, step {at}: erasing reached Windows");
                if left > 0 { break; }
                hit += 1;
            }
            println!("ok    {what}, swapped for a link into Windows while {phase}, at each of {hit} moments: went on {done} times, refused {refused} times. Windows' folder never touched.");
        }
    }
    clear();
}

/// The power goes while something on a USB stick is moved, and the stick isn't plugged in at the next start.
fn unplug(letter: &str, quiet: bool) {
    let h = home("U");
    let base = format!(r"{letter}:\Games\Mado");
    let id = cmd(&format!("mountvol {letter}: /L")).trim().to_string();
    assert!(id.starts_with(r"\\?\Volume"), "{id}");
    let see = || { let mut o = BTreeMap::new(); look(Path::new(&base), "x".into(), &mut o, true); o };
    let mut cuts = 0;
    for phase in ["take", "back", "away"] {
        for at in 1.. {
            wipe(&h);
            fs::create_dir_all(format!(r"{base}\deep")).unwrap();
            fs::write(format!(r"{base}\deep\a.txt"), "a").unwrap();
            let before = see();
            if phase != "take" { let mut v = open(&h); assert_eq!(one(&mut v, file(&base)), State::Boxed); }
            let o = Command::new(std::env::current_exe().unwrap()).args(["usb", phase, &at.to_string(), &base]).output().unwrap();
            let code = o.status.code().unwrap();
            assert!(code == 0 || code == 77, "{phase} {at}: {code} {}", String::from_utf8_lossy(&o.stderr));
            cmd(&format!("mountvol {letter}: /D"));
            assert!(!Path::new(&format!(r"{letter}:\")).exists());
            let v = open(&h);
            let without = v.jobs.first().map(|j| j.items[0].state.clone());
            drop(v);
            cmd(&format!(r"mountvol {letter}: {id}"));
            assert!(Path::new(&format!(r"{letter}:\")).exists());
            let mut v = open(&h);
            assert!(v.lost.is_empty(), "{phase} {at}: {:?}", v.lost);
            if let Some(j) = v.jobs.first() {
                let (s, there) = (j.items[0].state.clone(), Path::new(&base).exists());
                assert!(match s { State::Boxed => !there, State::Stays(_) | State::Returned => there, State::Erased => phase == "away" && !there, _ => false }, "{phase} cut at {at}: {s:?}, there: {there}, without the drive: {without:?}");
                let jid = j.id.clone();
                if s == State::Boxed { assert_eq!(v.undo(&jid, None, Clash::Ask, 1).unwrap()[0].1, Ok(())); }
            }
            if phase != "away" { assert!(diff(&before, &see()).is_empty(), "{phase} {at}: {:?}", diff(&before, &see())); }
            if code == 0 { break; }
            cuts += 1;
        }
    }
    // Told to delete it for good while the drive isn't there: it says so, and the thing can still come back, or go later.
    wipe(&h);
    fs::create_dir_all(format!(r"{base}\deep")).unwrap();
    fs::write(format!(r"{base}\deep\a.txt"), "a").unwrap();
    let before = see();
    let mut v = open(&h);
    assert_eq!(one(&mut v, file(&base)), State::Boxed);
    let jid = v.jobs[0].id.clone();
    cmd(&format!("mountvol {letter}: /D"));
    assert_eq!(v.erase(&jid), Err(No::Unplugged));
    assert_eq!(v.jobs[0].boxed().count(), 1);
    drop(v);
    cmd(&format!(r"mountvol {letter}: {id}"));
    let mut v = open(&h);
    assert_eq!(v.undo(&jid, None, Clash::Ask, 1).unwrap()[0].1, Ok(()));
    assert!(diff(&before, &see()).is_empty());
    assert_eq!(one(&mut v, file(&base)), State::Boxed);
    let jid = v.jobs.iter().find(|j| j.boxed().count() > 0).unwrap().id.clone();
    assert_eq!(v.erase(&jid), Ok(()));
    assert!(v.jobs.iter().all(|j| j.boxed().count() == 0) && !Path::new(&base).exists());
    drop(v);
    wipe(&h);
    if !quiet { println!("ok    drive {letter}: the power cut at {cuts} moments and the drive not there at the next start. Nothing lost."); }
}
fn usb(phase: &str, at: i64, base: &str) {
    let h = home("U");
    cut::LEFT.store(at, SeqCst);
    let mut v = open(&h);
    match phase {
        "take" => { v.remove("usb", None, vec![Item::new(file(base), true, "")], 1).unwrap(); }
        "back" => { let id = v.jobs[0].id.clone(); v.undo(&id, None, Clash::Ask, 1).unwrap()[0].1.as_ref().unwrap(); }
        _ => { let id = v.jobs[0].id.clone(); v.erase(&id).unwrap(); }
    }
}

// ---- what would be allowed on a clean Windows ----

fn audit() {
    let t = World::here().unwrap();
    let none = w("none");
    let ask = |p: &str| t.path(&w(p), true, Some(&none), false);
    println!("programs known: {}", t.installed.iter().map(|(a, b)| format!("{} = {}", show(a), show(b))).collect::<Vec<_>>().join("; "));
    for d in [r"C:".to_string(), r"C:\Program Files".into(), r"C:\Program Files (x86)".into(), r"C:\Program Files\Common Files".into(), r"C:\Program Files (x86)\Common Files".into(), r"C:\ProgramData".into(), r"C:\Users".into(), var("USERPROFILE"), var("LOCALAPPDATA"), var("APPDATA"), format!(r"{}Low", var("LOCALAPPDATA")), format!(r"{}\Microsoft", var("LOCALAPPDATA")), format!(r"{}\Microsoft", var("APPDATA")), format!(r"{}\Packages", var("LOCALAPPDATA"))] {
        let mut l: Vec<String> = fs::read_dir(format!("{d}\\")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| ask(&format!("{d}\\{n}")).is_ok()).collect();
        l.sort();
        println!("in {d}: {}", l.join(" | "));
    }
    let v = open(&home("A"));
    let mut fresh = std::collections::BTreeSet::new();
    let mut tell = |what: String, asked: usize, yes: Vec<Name>| { println!("in {what}: {} of {asked} allowed: {}", yes.len(), yes.iter().take(12).map(|c| show(c)).collect::<Vec<_>>().join(" | ")); for y in yes { fresh.insert(shimatsu_core::rules::short(&y).join("\\")); } };
    let soft = [r"HKLM\SOFTWARE", r"HKLM\SOFTWARE\WOW6432Node", r"HKCU\SOFTWARE"];
    let kids = |p: &Name| Key::open(None, p, ADMIN, false).and_then(|k| k.children()).unwrap_or_default().into_iter().map(|c| join(p, &c)).collect::<Vec<_>>();
    let at = |r: &str| reg::native(r, &t.sid).unwrap();
    let yes = |l: Vec<Name>| -> Vec<Name> { l.into_iter().filter(|q| v.check_in(&t, &What::Key(q.clone()), false, Some(&none)).is_ok()).collect() };
    for s in soft {
        for sub in ["", r"\Classes", r"\Classes\CLSID", r"\Classes\AppID", r"\Classes\Applications", r"\Classes\Interface", r"\Classes\TypeLib", r"\Classes\WOW6432Node\CLSID", r"\Classes\WOW6432Node\AppID", r"\Classes\WOW6432Node\Interface", r"\Classes\WOW6432Node\TypeLib", r"\Classes\Installer\Products", r"\Microsoft\Windows\CurrentVersion\App Paths", r"\Microsoft\Tracing", r"\Microsoft\Windows\Windows Error Reporting\LocalDumps", r"\Microsoft\RADAR\HeapLeakDetection\DiagnosedApplications", r"\Clients\Mail", r"\Clients\Media", r"\Clients\StartMenuInternet", r"\Clients\Contacts", r"\Clients\News"] {
            if s.contains("WOW") && sub == r"\Classes" { continue; }
            let p = at(&format!("{s}{sub}"));
            let l = kids(&p);
            let n = l.len();
            tell(show(&p), n, yes(l));
        }
        // Menu lines under every file type
        let mut l = vec![];
        for c in kids(&at(&format!(r"{s}\Classes"))).into_iter().chain(kids(&at(&format!(r"{s}\Classes\SystemFileAssociations")))) {
            for bg in [c.clone(), join(&c, &w("Background"))] { l.extend(kids(&join(&bg, &w("shell")))); for k in kids(&join(&bg, &w("shellex"))) { l.extend(kids(&k)); } }
        }
        let n = l.len();
        tell(format!("menu lines in {s}"), n, yes(l));
        // Single values
        let mut l = vec![];
        for sub in [r"Microsoft\Windows\CurrentVersion\Run", r"Microsoft\Windows\CurrentVersion\RunOnce", r"RegisteredApplications", r"Microsoft\Windows\CurrentVersion\SharedDLLs", r"Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run", r"Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32"] {
            let p = at(&format!(r"{s}\{sub}"));
            for x in Key::open(None, &p, ADMIN, false).and_then(|k| k.values()).unwrap_or_default() { l.push((p.clone(), x.name)); }
        }
        let n = l.len();
        tell(format!("single values in {s}"), n, l.into_iter().filter(|(p, n)| v.check_in(&t, &What::Value(p.clone(), n.clone()), false, Some(&none)).is_ok()).map(|(p, n)| join(&p, &n)).collect());
    }
    fresh.retain(|l| !l.contains("MADO") && !["GOOGLE", "INTEL", "AMD"].iter().any(|n| l == n));
    println!("{} names for the list", fresh.len());
    let _ = fs::write(r"C:\out\fresh.txt", fresh.into_iter().map(|l| l + "\n").collect::<String>());
}

/// Another drive, letter given: the box is on that drive, and everything comes back.
fn drive(letter: &str) {
    let h = home("D");
    wipe(&h);
    let base = format!(r"{letter}:\Games\Mado");
    fs::create_dir_all(format!(r"{base}\deep")).unwrap();
    fs::write(format!(r"{base}\deep\a.txt"), "a").unwrap();
    let see = || { let mut o = BTreeMap::new(); look(Path::new(&base), "x".into(), &mut o, true); o };
    let before = see();
    let mut v = open(&h);
    let s = one(&mut v, file(&base));
    let place = show(&v.jobs[0].items[0].place);
    assert!(s == State::Boxed && !Path::new(&base).exists(), "{s:?}");
    drop(v);
    v = open(&h);
    println!("boxed at {place}; into the box's own folder: {:?}", one(&mut v, file(&format!(r"{letter}:\Shimatsu box (administrator)"))));
    let id = v.jobs[0].id.clone();
    assert_eq!(v.undo(&id, None, Clash::Ask, 1).unwrap()[0].1, Ok(()));
    assert!(diff(&before, &see()).is_empty(), "{:?}", diff(&before, &see()));
    assert_eq!(one(&mut v, file(&base)), State::Boxed);
    let id = v.jobs.last().unwrap().id.clone();
    v.erase(&id).unwrap();
    let left: Vec<String> = fs::read_dir(format!(r"{letter}:\\")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.contains("Shimatsu")).collect();
    assert!(left.is_empty(), "left on the drive: {left:?}");
    println!("ok    drive {letter}: moved, came back, erased. Nothing of ours left on it.");
}

fn main() {
    let sandbox = var("USERNAME") == "WDAGUtilityAccount" && Path::new(r"C:\in\agent.ps1").exists();
    if !sandbox { eprintln!("This only runs inside Windows Sandbox."); std::process::exit(9); }
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().is_some_and(|x| x == "user") { USER.store(true, SeqCst); a.remove(0); }
    let n = |i: usize, d: i64| a.get(i).and_then(|x| x.parse().ok()).unwrap_or(d);
    if admin() { reg::take_privileges(); }
    match a.first().map(|s| s.as_str()).unwrap_or("") {
        "many" => many(n(1, 100) as u64, n(2, 1) as u64),
        "cuts" => cuts(n(1, 3) as u64),
        "savecuts" => save_cuts(n(1, 3) as u64),
        "tricks" => tricks(),
        "tidy" => tidy(),
        "audit" => audit(),
        "full" => full(),
        "drive" => drive(&a[1]),
        "unplug" => unplug(&a[1], false),
        "usb" => usb(&a[1], n(2, 0), &a[3]),
        p @ ("remove" | "save" | "undo" | "swap" | "erase" | "open") => step(p, n(1, 1) as u64, n(2, -1)),
        _ => eprintln!("many <count> [from] | cuts <programs> | tricks | audit | drive <letter>; 'user' first: without administrator"),
    }
}
