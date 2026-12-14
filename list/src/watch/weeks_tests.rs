// SPDX-License-Identifier: GPL-3.0-only

//! Weeks of a made-up PC, by dice that fall the same way for the same seed. Programs come, are updated, go and come back,
//! while the person, Windows and other programs do their own things. Who really made what is kept beside it, and after
//! every look and every removal nothing of anybody else may be certain, or ticked because of a list.
//! Real small files in the temp folder; the registry, the tasks, the journal and the clock are only data.
//! `WEEKS=200` plays that many seeds, `WEEK=17` only that one, with all it did.
use super::{always::{marks, records, Process, Told, SECOND}, books::{Books, New}, journal::Log, stage::{self, Stage}, *};
use crate::{find::{self, scan, who, Scan, Spot, Who}, Broken, From, Program, Role};
use shimatsu_core::World;
use std::{collections::BTreeSet, os::windows::fs::{FileTimesExt, OpenOptionsExt}, time::{Duration, SystemTime}};

pub struct Dice(pub u64);
impl Dice {
    pub fn next(&mut self) -> u64 { self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15); let mut z = self.0; z = (z ^ z >> 30).wrapping_mul(0xBF58476D1CE4E5B9); z = (z ^ z >> 27).wrapping_mul(0x94D049BB133111EB); z ^ z >> 31 }
    /// From 0 to below n.
    pub fn n(&mut self, n: u64) -> u64 { self.next() % n.max(1) }
    pub fn yes(&mut self, percent: u64) -> bool { self.n(100) < percent }
    pub fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T { &v[self.n(v.len() as u64) as usize] }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Own { P(usize), Me, Windows, Other }
struct Made { name: &'static str, maker: &'static str, key: &'static str, home: &'static str, told: bool, extra: &'static [&'static str] }
/// Names that are easily mixed up, with each other and with what a person calls a folder.
const MADE: [Made; 12] = [
    Made { name: "Lantern 2.1", maker: "Akari Ltd.", key: "Lantern_is1", home: r"Program Files\Lantern", told: true, extra: &[r"Users\Mika\AppData\Roaming\Lantern", r"ProgramData\Akari\Lantern"] },
    Made { name: "Lantern Pro", maker: "Akari Ltd.", key: "LanternPro", home: r"Program Files\Lantern Pro", told: true, extra: &[r"Users\Mika\AppData\Local\Lantern Pro"] },
    Made { name: "Mado Photos", maker: "Mado", key: "MadoPhotos", home: r"Program Files\Mado\Photos", told: true, extra: &[r"Users\Mika\AppData\Roaming\Mado\Photos"] },
    Made { name: "Harbor", maker: "Minato", key: "Harbor", home: r"Program Files (x86)\Harbor", told: true, extra: &[r"Users\Mika\AppData\Local\Harbor"] },
    Made { name: "Chess", maker: "Shogi Works", key: "Harbor App 77", home: r"Program Files (x86)\Harbor\games\Chess", told: true, extra: &[r"Users\Mika\AppData\Roaming\Shogi Works\Chess", r"Users\Mika\Documents\My Games\Chess"] },
    Made { name: "Kite", maker: "Kite Inc.", key: "Kite", home: r"Users\Mika\AppData\Local\Kite", told: true, extra: &[r"Users\Mika\AppData\Roaming\Kite"] },
    Made { name: "Paint Box (x64)", maker: "Akari Ltd.", key: "{00112233-4455-6677-8899-AABBCCDDEEFF}", home: r"Program Files\Akari\Paint Box", told: true, extra: &[r"ProgramData\Akari\Paint Box"] },
    Made { name: "Notes", maker: "Suzu", key: "{10112233-4455-6677-8899-AABBCCDDEEFF}", home: r"Apps\Notes", told: true, extra: &[r"Users\Mika\AppData\Roaming\Notes"] },
    Made { name: "Dragon Field", maker: "Ryu Games", key: "Dragon Field", home: r"Games\Dragon Field", told: true, extra: &[r"Users\Mika\Saved Games\Dragon Field", r"Users\Mika\AppData\LocalLow\Ryu Games\Dragon Field"] },
    Made { name: "Tako 3.12 (64-bit)", maker: "Tako Foundation", key: "Tako312", home: r"Users\Mika\AppData\Local\Programs\Tako\Tako312", told: true, extra: &[r"Users\Mika\AppData\Roaming\Tako"] },
    Made { name: "Tako 3.13 (64-bit)", maker: "Tako Foundation", key: "Tako313", home: r"Users\Mika\AppData\Local\Programs\Tako\Tako313", told: true, extra: &[r"Users\Mika\AppData\Local\Tako"] },
    Made { name: "Sora", maker: "", key: "Sora", home: r"Tools\Sora Files", told: false, extra: &[r"Users\Mika\AppData\Roaming\Sora"] },
];
const ML: &str = r"\REGISTRY\MACHINE\SOFTWARE";
const ME: &str = r"\REGISTRY\USER\S-1-5-21-1-2-3-1001\Software";
const CL: &str = r"\REGISTRY\USER\S-1-5-21-1-2-3-1001_Classes";
const SV: &str = r"\REGISTRY\MACHINE\SYSTEM\ControlSet001\Services";

struct Reg { path: String, what: What, text: String, own: Own }
struct Sim {
    d: Dice, t: u64, room: String, loud: bool,
    who: HashMap<String, Own>, ids: HashMap<String, u64>, live: BTreeMap<u64, (u64, u8)>, whole: u64,
    reg: BTreeMap<String, Reg>, wrote: HashMap<String, u64>, seen: HashSet<String>,
    tasks: BTreeMap<String, (String, Own)>, books: Books,
    version: [u32; 12], here: [bool; 12], /// Nobody plays while it is still being installed.
    ready: [u64; 12], entry: HashMap<String, u64>,
    files: Vec<(String, String)>, bad: BTreeSet<String>, sure: [usize; 3], ticks: usize, n: usize, log: Vec<String>,
}
fn low(p: &str) -> String { p.to_lowercase() }
fn exe(i: usize) -> String { format!("{}.exe", who::product(MADE[i].name)) }
fn key(i: usize) -> String { format!(r"{ML}\Microsoft\Windows\CurrentVersion\Uninstall\{}", MADE[i].key) }
/// The number the journal knows it by.
pub fn number(full: &str) -> u64 {
    use windows_sys::Win32::{Foundation::CloseHandle, Storage::FileSystem::*};
    unsafe {
        let z: Vec<u16> = full.encode_utf16().chain([0]).collect();
        let h = CreateFileW(z.as_ptr(), 0x80, 7, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, std::ptr::null_mut());
        let mut i: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        assert!(GetFileInformationByHandle(h, &mut i) != 0, "{full}");
        CloseHandle(h);
        (i.nFileIndexHigh as u64) << 32 | i.nFileIndexLow as u64
    }
}
impl Sim {
    fn new(seed: u64, tag: &str) -> Sim {
        let top = std::env::temp_dir().canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_string();
        let room = format!(r"{top}\weeks-{}-{tag}-{seed}", std::process::id());
        let _ = std::fs::remove_dir_all(&room);
        // Always the same day, so a seed says the same tomorrow.
        let mut s = Sim { d: Dice(seed), t: 1_770_000_000, room, loud: std::env::var("WEEK").is_ok(), who: HashMap::new(), ids: HashMap::new(), live: BTreeMap::new(), whole: 0, reg: BTreeMap::new(), wrote: HashMap::new(), seen: HashSet::new(), tasks: BTreeMap::new(), books: Books::default(),
            version: [1; 12], here: [false; 12], ready: [0; 12], entry: HashMap::new(), files: vec![], bad: BTreeSet::new(), sure: [0; 3], ticks: 0, n: 0, log: vec![] };
        for (p, _) in stage::PLACES { std::fs::create_dir_all(format!("{}\\{p}", s.room)).unwrap(); s.stamp(&s.full(p)); }
        for p in [r"Program Files\Finder\plugins", r"ProgramData\Guard", r"Users\Mika\AppData\Local\Browser\Cache", r"Users\Mika\AppData\Local\Temp", r"Users\Mika\AppData\Roaming\Microsoft\Windows\Recent", r"Users\Mika\AppData\Roaming\Microsoft\Windows\Start Menu\Programs", r"ProgramData\Microsoft\Windows\Start Menu\Programs", r"Users\Mika\AppData\Local\Programs", r"Users\Mika\Downloads", r"Games", r"Tools", r"Windows\Prefetch"] { s.dir(p, Own::Other); }
        s.stage();
        s.keep_books();
        s
    }
    fn say(&mut self, w: String) { if self.loud { println!("{} {w}", self.t); } self.log.push(format!("{} {w}", self.t)); }
    fn stage(&self) { stage::set(Some(Stage { room: self.room.clone(), now: self.t, tasks: self.tasks.iter().map(|(p, t)| (p.clone(), t.0.clone())).collect(), entries: self.entry.clone() })); }
    fn win(&self) -> u64 { (self.t + 11_644_473_600) * SECOND }
    fn full(&self, p: &str) -> String { format!("{}\\{p}", self.room) }
    fn wait(&mut self, most: u64) { self.t += self.d.n(most + 1); }

    // ---- files ----
    fn stamp(&self, full: &str) {
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(self.t);
        std::fs::OpenOptions::new().access_mode(0x180).custom_flags(0x0200_0000).open(full).unwrap().set_times(std::fs::FileTimes::new().set_created(t).set_modified(t)).unwrap();
    }
    fn came(&mut self, full: &str, own: Own, folder: bool) {
        self.stamp(full);
        let id = number(full);
        self.live.insert(id, (self.win(), folder as u8 | 2));
        self.ids.insert(low(full), id);
        self.who.insert(low(full), own);
    }
    fn dir(&mut self, p: &str, own: Own) {
        let full = self.full(p);
        if Path::new(&full).is_dir() { return; }
        if let Some((up, _)) = p.rsplit_once('\\') { self.dir(up, own); }
        std::fs::create_dir(&full).unwrap();
        self.came(&full, own, true);
    }
    /// Over an old one it's only written again, which the journal isn't asked about.
    fn file(&mut self, p: &str, own: Own, text: &str) {
        if let Some((up, _)) = p.rsplit_once('\\') { self.dir(up, own); }
        let full = self.full(p);
        let new = !Path::new(&full).exists();
        self.n += 1;
        std::fs::write(&full, text).unwrap();
        if new { return self.came(&full, own, false); }
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(self.t);
        std::fs::File::options().write(true).open(&full).unwrap().set_times(std::fs::FileTimes::new().set_modified(t)).unwrap();
        let o = self.who.entry(low(&full)).or_insert(own);
        if *o != Own::Me { *o = own; }
    }
    fn under(&self, full: &str) -> Vec<String> { let l = low(full); let mut v: Vec<String> = self.who.keys().filter(|k| k.strip_prefix(&l).is_some_and(|r| r.is_empty() || r.starts_with('\\'))).cloned().collect(); v.sort(); v }
    fn delete(&mut self, p: &str) {
        let full = self.full(p);
        for k in self.under(&full) { self.who.remove(&k); if let Some(i) = self.ids.remove(&k) { self.live.remove(&i); } }
        if Path::new(&full).is_dir() { std::fs::remove_dir_all(&full).unwrap(); } else { let _ = std::fs::remove_file(&full); }
    }
    fn rename(&mut self, a: &str, b: &str) -> bool {
        let (a, b) = (self.full(a), self.full(b));
        if !Path::new(&a).exists() || Path::new(&b).exists() || !Path::new(&b).parent().unwrap().is_dir() || low(&b).starts_with(&(low(&a) + "\\")) { return false; }
        std::fs::rename(&a, &b).unwrap();
        for k in self.under(&a) {
            let to = low(&b) + &k[a.len()..];
            if let Some(o) = self.who.remove(&k) { self.who.insert(to.clone(), o); }
            if let Some(i) = self.ids.remove(&k) { self.ids.insert(to, i); }
        }
        let id = number(&b);
        self.ids.insert(low(&b), id);
        let (t, f) = (self.win(), Path::new(&b).is_dir() as u8);
        self.live.entry(id).or_insert((t, f));
        true
    }
    fn link(&mut self, p: &str, to: &str, own: Own) { let to = format!("LNK:{to}"); self.file(p, own, &to); }

    // ---- registry ----
    fn key(&mut self, k: &str, own: Own) {
        if self.reg.contains_key(&low(k)) { return; }
        self.reg.insert(low(k), Reg { path: k.into(), what: What::Key, text: String::new(), own });
        self.wrote.insert(low(k), self.win());
    }
    fn value(&mut self, k: &str, n: &str, text: &str, own: Own) {
        self.key(k, own);
        let p = format!("{k}|{n}");
        self.reg.insert(low(&p), Reg { path: p, what: What::Value, text: text.into(), own });
        self.wrote.insert(low(k), self.win());
    }
    fn tidy(&mut self) {
        loop {
            let gone: Vec<String> = self.reg.keys().filter(|k| k.split_once('|').is_some_and(|(k, _)| !self.reg.contains_key(k))).cloned().collect();
            if gone.is_empty() { break; }
            for g in gone { self.reg.remove(&g); }
        }
        let r = &self.reg;
        self.seen.retain(|p| r.contains_key(p));
    }
    fn unkey(&mut self, k: &str) { let l = low(k); self.reg.retain(|p, _| !(p == &l || p.starts_with(&format!("{l}\\")) || p.starts_with(&format!("{l}|")))); self.tidy(); }

    // ---- the others ----
    fn someone(&mut self) {
        let n = self.d.n(1000);
        let i = self.d.n(12) as usize;
        let its = format!(r"{}\{}", self.full(MADE[i].home), exe(i));
        let word = *self.d.pick(&["Lantern", "Photos", "Chess", "Kite", "Notes", "Paint Box", "Dragon Field", "Sora", "Tako", "Akari", "Holiday", "Mado", "Harbor"]);
        match self.d.n(34) {
            // The person.
            0 => self.file(&format!(r"Users\Mika\Documents\{word}\mine {n}.txt"), Own::Me, "mine"),
            1 => self.file(&format!(r"Users\Mika\Documents\letter {n}.docx"), Own::Me, "mine"),
            2 => self.file(&format!(r"Users\Mika\Desktop\{word}\picture {n}.jpg"), Own::Me, "mine"),
            3 => self.file(&format!(r"{word}\holiday {n}.jpg"), Own::Me, "mine"),
            4 => {
                let name = *self.d.pick(&["Photos", "Notes", "Old", "Lantern", "Chess"]);
                let from = *self.d.pick(&[r"Users\Mika\Documents\", r"Users\Mika\Desktop\", "", r"Users\Mika\Saved Games\"]);
                let to = *self.d.pick(&[r"Users\Mika\Documents\", "", r"Users\Mika\", r"Games\", r"Tools\"]);
                let (a, b) = (format!("{from}{word}"), format!("{to}{name}"));
                if self.who.get(&low(&self.full(&a))) == Some(&Own::Me) && self.rename(&a, &b) { self.say(format!("the person moves {a} to {b}")); }
            }
            5 | 6 | 7 if self.here[i] && self.t > self.ready[i] => {
                let (p, what) = (*self.d.pick(&[r"saves\slot", r"screenshots\shot", r"projects\mine", r"worlds\w"]), *self.d.pick(&["sav", "png", "kra"]));
                self.file(&format!(r"{}\{p}{n}.{what}", MADE[i].home), Own::Me, "hours");
            }
            8 => for e in MADE[i].extra { if self.here[i] && self.t > self.ready[i] && Path::new(&self.full(e)).is_dir() { self.file(&format!(r"{e}\saves\game{n}.sav"), Own::Me, "hours"); } },
            9 => self.file(&format!(r"Users\Mika\Saved Games\{word}\{n}.sav"), Own::Me, "mine"),
            10 => self.file(&format!(r"Users\Mika\Downloads\{word}-{n}.zip"), Own::Me, "x"),
            11 => self.link(&format!(r"Users\Mika\Desktop\my {word} {n}.lnk"), &self.full(&format!(r"Users\Mika\Documents\{word}")), Own::Me),
            // Another program: a list of what it saw, its plugins, its cache, its own new things.
            12 | 13 => self.value(&format!(r"{ME}\Finder\Recent"), &n.to_string(), &its, Own::Other),
            14 => self.value(&format!(r"{ME}\Finder\{word}"), "Seen", "noon", Own::Other),
            15 => { self.value(&format!(r"{ML}\Guard\Seen\{n}"), "", &its, Own::Other); self.value(&format!(r"{ML}\Guard\Seen\{n}"), "when", "noon", Own::Other); }
            16 => self.file(&format!(r"Program Files\Finder\plugins\{word}\p{n}.dll"), Own::Other, "x"),
            17 | 18 => self.file(&format!(r"Users\Mika\AppData\Local\Browser\Cache\f_{n}"), Own::Other, "x"),
            19 => self.file(&format!(r"ProgramData\Guard\{word}\{n}.log"), Own::Other, "x"),
            20 => self.value(&format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run"), &format!("Helper{n}"), &format!(r#""C:\Guard\guard.exe" --watch "{its}""#), Own::Other),
            21 => { self.tasks.insert(format!(r"\Guard {word} {n}"), (format!(r#"C:\GUARD\SCAN.EXE "{}""#, its.to_uppercase()), Own::Other)); }
            22 => { self.tasks.insert(format!(r"\My backup {n}"), (format!(r#"C:\WINDOWS\SYSTEM32\ROBOCOPY.EXE "{}" D:\BACKUP"#, its.to_uppercase()), Own::Me)); }
            23 => { let k = format!(r"{ML}\Classes\Finder.{}{n}", who::norm(word)); self.key(&k, Own::Other); self.value(&format!(r"{k}\DefaultIcon"), "", &format!("{its},0"), Own::Other); self.value(&format!(r"{k}\shell\open\command"), "", r#""C:\Program Files\Finder\finder.exe" "%1""#, Own::Other); }
            24 => self.value(&format!(r"{ME}\Finder\Open\{word}"), "With", &its, Own::Other),
            // Windows.
            25 => self.file(&format!(r"Windows\Prefetch\{}-{n}.pf", exe(i).to_uppercase()), Own::Windows, "x"),
            26 => self.value(&format!(r"{CL}\Local Settings\Software\Microsoft\Windows\Shell\MuiCache"), &format!("{its}.FriendlyAppName"), MADE[i].name, Own::Windows),
            27 => self.link(&format!(r"Users\Mika\AppData\Roaming\Microsoft\Windows\Recent\{word} {n}.lnk"), &its, Own::Windows),
            28 => self.file(&format!(r"ProgramData\Microsoft\{word}\{n}.dat"), Own::Windows, "x"),
            29 => self.value(&format!(r"{ML}\Microsoft\Windows\CurrentVersion\Installer\{word}"), &n.to_string(), &its, Own::Windows),
            30 => self.file(&format!(r"Users\Mika\AppData\Local\Temp\{word}\{n}.tmp"), Own::Other, "x"),
            31 => self.value(&format!(r"{SV}\Guard{n}"), "ImagePath", &format!(r#"C:\Guard\g.exe "{its}""#), Own::Other),
            _ => {}
        }
    }
    fn busy(&mut self, n: u64) { for _ in 0..self.d.n(n + 1) { self.wait(5); self.someone(); } }

    // ---- programs ----
    fn program(&self, i: usize) -> Program {
        let m = &MADE[i];
        Program { from: if m.key.starts_with('{') { From::Msi(m.key.into()) } else { From::Setup }, keys: vec![w(&key(i))], name: m.name.into(), maker: m.maker.into(), version: self.version[i].to_string(), day: None, about: false, used: None, home: Some(w(&self.full(m.home))), told: m.told, outside: None, unplugged: false, claims: None, icon: String::new(), only_me: false, remove: String::new(), quiet: String::new(), broken: Broken::None, hidden: None, role: Role::Own, guarded: false }
    }
    fn list(&self) -> Vec<Program> { (0..12).filter(|i| self.here[*i]).map(|i| self.program(i)).collect() }
    fn write_entry(&mut self, i: usize) {
        let (k, v, h, o) = (key(i), self.version[i].to_string(), self.full(MADE[i].home), Own::P(i));
        for (n, t) in [("DisplayName", MADE[i].name), ("DisplayVersion", v.as_str()), ("InstallLocation", h.as_str())] { self.value(&k, n, t, o); }
        self.entry.insert(low(&k), self.win());
        self.here[i] = true;
        self.say(format!("{} is in Windows' list, version {v}", MADE[i].name));
    }
    /// One step of its setup. False: it's done.
    fn step(&mut self, i: usize, at: usize, update: bool, entry_at: usize) -> bool {
        let (m, o) = (&MADE[i], Own::P(i));
        let (h, v, n) = (m.home, self.version[i], who::product(m.name));
        let me = self.full(&format!(r"{h}\{}", exe(i)));
        if at == entry_at { self.write_entry(i); }
        match at {
            0 => self.file(&format!(r"{h}\{}", exe(i)), o, &format!("x{v}")),
            1 => {
                // Replaced the usual way: the old one away, the new one in its place. Or written over.
                if update && self.d.yes(50) { self.delete(&format!(r"{h}\lib\core.dll")); }
                self.file(&format!(r"{h}\lib\core.dll"), o, &format!("c{v}"));
                self.file(&format!(r"{h}\lib\v{v}\part.dll"), o, "p");
            }
            2 => for x in 0..3 { self.file(&format!(r"{h}\res\{x}.dat"), o, &format!("r{v}")); },
            3 => for e in m.extra { if e.contains(r"\Documents\") || e.contains(r"\Saved Games\") { self.dir(e, o); } else { self.file(&format!(r"{e}\settings.ini"), o, &format!("s{v}")); self.file(&format!(r"{e}\cache\a.tmp"), o, "t"); } },
            4 => { self.link(&format!(r"ProgramData\Microsoft\Windows\Start Menu\Programs\{n}\{n}.lnk"), &me, o); self.link(&format!(r"Users\Mika\Desktop\{n}.lnk"), &me, o); }
            5 => { let top = if m.maker.is_empty() { format!(r"{ME}\{}", m.name) } else { format!(r"{ML}\{}\{n}", m.maker.trim_end_matches(" Ltd.")) }; self.value(&top, "Path", &me, o); self.value(&format!(r"{top}\More"), "Colour", "red", o); }
            6 => { let k = format!(r"{CL}\{n}.File"); self.value(&k, "", m.name, o); self.key(&format!(r"{k}\shell"), o); self.key(&format!(r"{k}\shell\open"), o); self.value(&format!(r"{k}\shell\open\command"), "", &format!(r#""{me}" "%1""#), o); self.key(&format!(r"{CL}\.{n}x"), o); self.value(&format!(r"{CL}\.{n}x\OpenWithProgids"), &format!("{n}.File"), "", o); }
            7 => { self.value(&format!(r"{ME}\Microsoft\Windows\CurrentVersion\Run"), &n, &format!(r#""{me}" /tray"#), o); self.tasks.insert(format!(r"\{n} Update"), (format!(r#""{}" /UPDATE"#, me.to_uppercase()), o)); self.value(&format!(r"{SV}\{n}Svc"), "ImagePath", &me, o); self.value(&format!(r"{ML}\Microsoft\Windows\CurrentVersion\App Paths\{}", exe(i)), "", &me, o); }
            8 if m.key.starts_with('{') => for (x, f) in [(1, me.clone()), (2, self.full(&format!(r"{h}\lib\core.dll")))] { let f = format!("{}?{}", &f[..1], &f[2..]); self.value(&format!(r"{ML}\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-18\Components\{:032X}", i * 10 + x), &rules::packed(m.key).to_uppercase(), &f, Own::Windows); },
            9 => self.file(&format!(r"{h}\log.txt"), o, "log"),
            _ => {}
        }
        at < 10
    }
    /// The person made the folder before, or moves one there, and chooses it in the setup.
    /// Known limit: without a setup that was seen, a folder made up to three hours before counts as made for the program.
    fn made_by_hand(&mut self, i: usize, seen: bool) {
        let h = MADE[i].home;
        if Path::new(&self.full(h)).exists() || !Path::new(&self.full(h)).parent().unwrap().is_dir() { return; }
        let from = format!(r"Users\Mika\Documents\Stuff {}", self.n);
        self.file(&format!(r"{from}\mine.txt"), Own::Me, "mine");
        self.t += self.d.n(3 * 86_400);
        self.rename(&from, h);
        self.say(format!("the person made {h} before"));
        self.wait(1200);
        if !seen { self.t += 3 * 3600; }
    }
    /// Some programs at once, all that happens beside them, and then the look.
    fn setups(&mut self) {
        let mut what: Vec<usize> = (0..1 + self.d.n(10).saturating_sub(6)).map(|_| self.d.n(12) as usize).collect();
        what.sort();
        what.dedup();
        // The launcher first.
        if what.contains(&4) && !self.here[3] { what = vec![3, 4]; }
        let seen = self.d.yes(70);
        for &i in &what { if !self.here[i] && self.d.yes(12) { self.made_by_hand(i, seen); } }
        self.busy(6);
        self.wait(900);
        let mut told = Told { awake: self.win() - 86_400 * SECOND, ..Told::default() };
        // Something else that looks like a setup has been running for a while.
        if self.d.yes(10) {
            let since = self.win();
            told.setups.push(Process { id: 77, parent: 0, name: "installhelper.exe".into(), since, file: self.full(r"Users\Mika\Downloads\installhelper.exe"), wrote: 0 });
            for _ in 0..4 { self.wait(1800); self.someone(); }
        }
        let since = self.win();
        if seen { for &i in &what { told.setups.push(Process { id: i, parent: 0, name: "setup.exe".into(), since, file: self.full(&format!(r"Users\Mika\Downloads\{}-setup.exe", who::product(MADE[i].name))), wrote: 0 }); } }
        let names: Vec<&str> = what.iter().map(|i| MADE[*i].name).collect();
        self.say(format!("setups of {names:?}, seen {seen}"));
        let mut runs: Vec<(usize, usize, bool, usize)> = what.iter().map(|&i| (i, 0, self.here[i], *self.d.pick(&[0, 5, 8, 9]))).collect();
        let first: Vec<usize> = what.iter().copied().filter(|i| !self.here[*i]).collect();
        for &i in &first { self.ready[i] = u64::MAX; }
        for r in &runs { if r.2 { self.version[r.0] += 1; } }
        // The last page may stay open before its last steps.
        let open = seen && self.d.yes(20);
        let mut looked = false;
        while !runs.is_empty() {
            let n = self.d.n(runs.len() as u64) as usize;
            let (i, at, up, e) = runs[n];
            self.wait(20);
            if self.step(i, at, up, e) { runs[n].1 += 1; } else { runs.remove(n); if !up { self.ready[i] = self.t + 90; } }
            if self.d.yes(40) { self.someone(); }
            if open && !looked && !runs.is_empty() && runs.iter().all(|r| r.1 > 8) {
                self.wait(300);
                self.busy(4);
                told.again = self.look(&told);
                looked = true;
                let t = self.win();
                for s in &mut told.setups { s.since = t; }
                self.wait(8000);
                self.busy(10);
            }
        }
        // It starts by itself at the end, or the person starts it.
        for &i in &first { if self.d.yes(50) { self.file(&format!(r"{}\prefs.json", MADE[i].home), Own::P(i), "{}"); } }
        self.t += 15 + self.d.n(10);
        // A game fills the screen, or it was the battery.
        if self.d.yes(30) { let until = self.t + self.d.n(4 * 3600); while self.t < until { self.wait(900); self.someone(); } }
        if looked && told.again.is_empty() { return; }
        self.look(&told);
    }
    fn journal(&mut self) -> Log {
        // Now and then it forgot something.
        if self.d.yes(5) { let t = self.win(); let cut = t - self.d.n(1200) * SECOND; self.live.retain(|_, f| f.0 >= cut); self.whole = cut; self.say("the journal forgot".into()); }
        let mut t = format!("drive {} 1 1 {}\n", &self.room[..1], self.whole);
        for (id, (w, f)) in &self.live { t += &format!("{id:x} {w:x} {f}\n"); }
        let l = Log::parse(&t);
        assert_eq!(l.kept(), self.live.len());
        l
    }
    fn fresh(&self) -> Vec<New> { self.reg.iter().filter(|(k, _)| !self.seen.contains(*k)).map(|(k, r)| New { what: r.what, path: r.path.clone(), when: self.wrote[k.split('|').next().unwrap()], mark: photo::fnv(r.text.as_bytes()), text: r.text.clone() }).collect() }
    fn keep_books(&mut self) {
        self.seen = self.reg.keys().cloned().collect();
        self.books = Books::default().with(marks(&self.list()), self.tasks.keys().cloned().collect());
        self.books.time = self.win();
    }
    fn lists(&self) -> Vec<Record> { together(self.files.iter().map(|(f, t)| { let mut r = Record::parse(t).expect("its own text"); r.file = f.into(); r }).collect()) }
    fn owner(&self, e: What, path: &str) -> Option<Own> {
        match e { What::Task => self.tasks.get(path).map(|t| t.1), What::Key | What::Value => self.reg.get(&low(path)).map(|r| r.own), _ => self.who.get(&low(path)).copied() }
    }
    /// Does a folder above belong to the program?
    fn inside(&self, i: usize, p: &str) -> bool { Path::new(&low(p)).ancestors().skip(1).any(|a| self.who.get(a.to_string_lossy().as_ref()) == Some(&Own::P(i)) || a.to_string_lossy() == low(&self.full(MADE[i].home))) }
    fn fault(&mut self, short: String, long: String) { self.say(format!("FAULT {short}: {long}")); self.bad.insert(short); }
    /// The helper's work, and everything it says checked. Gives back the entries of the programs it noted.
    fn look(&mut self, told: &Told) -> Vec<String> {
        self.stage();
        let log = self.journal();
        let (new, list, known) = (self.fresh(), self.list(), self.lists());
        let (found, _) = records(&self.books, &new, &log, &list, told, &known);
        let mut noted = vec![];
        for r in found {
            let i = (0..12).find(|i| r.keys.contains(&key(*i))).unwrap();
            noted.push(key(i));
            let text = r.text();
            assert_eq!(text, Record::parse(&text).unwrap().text());
            let file = (0..).map(|n| format!("{}-{n}.txt", r.start)).find(|f| !self.files.iter().any(|x| x.0 == *f)).unwrap();
            let count = |s: Sure| r.entries.iter().filter(|e| e.sure == s).count();
            self.say(format!("noted {} as {file}: {} certain, {} not sure, adds {:?}", r.name, count(Sure::Certain), count(Sure::Probably), r.adds));
            self.sure[0] += count(Sure::Certain);
            self.sure[1] += count(Sure::Probably);
            for e in r.entries.iter().filter(|e| e.sure == Sure::Certain) {
                let o = self.owner(e.what, &e.path);
                // Nobody can know a program that isn't in Windows' list yet, or any more. What its things lead to is asked again before anything is ticked.
                // Both Takos use the same keys and the same folder in the Start menu. The values and shortcuts in them are whose they lead to.
                // A folder the person's things lie in, and "games" that Chess made in Harbor's: what's in them is looked at one by one.
                if o == Some(Own::P(i)) || matches!(e.what, What::Key | What::Dir) && matches!((i, o), (9, Some(Own::P(10))) | (10, Some(Own::P(9)))) || matches!(o, Some(Own::P(j)) if !self.here[j]) || e.what == What::Dir && (o == Some(Own::Me) && self.inside(i, &e.path) || (i, o) == (3, Some(Own::P(4)))) { continue; }
                let p = e.path.replace(&self.room, "C:");
                self.fault(format!("certain, but of {o:?}: {:?}, {}", e.what, e.why), format!("{p} for {}", MADE[i].name));
            }
            self.files.push((file, text));
        }
        self.keep_books();
        // What the waiting part lets go of.
        let cut = self.win() - 1800 * SECOND;
        self.live.retain(|_, f| f.0 >= cut);
        self.whole = self.whole.max(cut);
        noted
    }
    fn world(&self) -> World { let mut t = World::usual(&self.room, "Mika", "S-1-5-21-1-2-3-1001"); t.installed = self.list().iter().map(|p| (up(&p.keys[0]), up(p.home.as_ref().unwrap()))).collect(); t }
    fn scan(&self) -> Scan {
        let mut s = Scan { tasks: self.tasks.iter().map(|(p, t)| (p.clone(), t.0.clone())).collect(), ..Scan::default() };
        let subs = |p: &str| -> Vec<(String, String)> { let mut v: Vec<_> = std::fs::read_dir(p).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| (e.path().to_string_lossy().into_owned(), e.file_name().to_string_lossy().into_owned())).collect(); v.sort(); v };
        let places = [("Program Files", Spot::Programs), ("Program Files (x86)", Spot::Programs), ("ProgramData", Spot::Programs), (r"Users\Mika\AppData\Local\Programs", Spot::Programs), (r"Users\Mika\AppData\Roaming", Spot::AppData), (r"Users\Mika\AppData\Local", Spot::AppData), (r"Users\Mika\AppData\LocalLow", Spot::AppData), (r"Users\Mika\Documents", Spot::Personal), (r"Users\Mika\Saved Games", Spot::Personal), (r"Users\Mika\Documents\My Games", Spot::Personal), (r"Users\Mika\AppData\Local\Temp", Spot::Temp)].map(|(p, s)| (self.full(p), s));
        for (p, spot) in &places { for (c, n) in subs(p) {
            if places.iter().any(|q| q.0 == c) { continue; }
            for (g, gn) in subs(&c) { s.dirs.push(scan::Dir { path: w(&g), name: gn, maker: n.clone(), spot: *spot, place: "there".into() }); }
            s.dirs.push(scan::Dir { path: w(&c), name: n, maker: String::new(), spot: *spot, place: "there".into() });
        } }
        for (p, deep, spot) in [(r"Users\Mika\Desktop", false, Spot::Desktop), (r"ProgramData\Microsoft\Windows\Start Menu\Programs", true, Spot::Start)] {
            let top = low(&self.full(p)) + "\\";
            let mut l: Vec<&String> = self.who.keys().filter(|k| k.ends_with(".lnk") && k.strip_prefix(&top).is_some_and(|r| deep || !r.contains('\\'))).collect();
            l.sort();
            for k in l { s.links.push((w(k), crate::used::leads(k).unwrap().to_uppercase(), spot)); }
        }
        s.start_roots = vec![up(&w(&self.full(r"ProgramData\Microsoft\Windows\Start Menu\Programs"))), up(&w(&self.full(r"Users\Mika\AppData\Roaming\Microsoft\Windows\Start Menu\Programs")))];
        for r in self.reg.values().filter(|r| r.what == What::Value) {
            let (k, n) = r.path.split_once('|').unwrap();
            let (t, thing) = (r.text.to_uppercase(), find::Thing::Value(w(k), w(n)));
            if k.ends_with(r"\CurrentVersion\Run") { s.refs.push(scan::Ref { thing, text: t, what: scan::What::Run }); }
            else if k.ends_with(r"\MuiCache") { s.refs.push(scan::Ref { thing, text: n.to_uppercase(), what: scan::What::Remembers }); }
            else if k.contains(r"\App Paths\") { s.refs.push(scan::Ref { thing: find::Thing::Key(w(k)), text: t, what: scan::What::AppPath }); }
            else if k.ends_with(r"\shell\open\command") { s.refs.push(scan::Ref { thing: find::Thing::Key(w(k.trim_end_matches(r"\shell\open\command"))), text: t, what: scan::What::Open }); }
            else if n == "ImagePath" { s.services.push((k.rsplit('\\').next().unwrap().into(), t, w(k))); }
        }
        s
    }
    /// What would be ticked, and what of it isn't the program's.
    fn ticked(&self, i: usize, who: &Who, rec: Option<&Record>) -> (BTreeSet<String>, Vec<(String, String)>) {
        let others: Vec<Who> = self.list().iter().filter(|p| p.keys != who.keys).map(Who::light).collect();
        let v = find::find_with(who, &others, &self.scan(), &self.world(), rec);
        let (mut all, mut bad) = (BTreeSet::new(), vec![]);
        for f in v.iter().filter(|f| f.ticked) {
            let names: Vec<(What, String)> = match &f.thing {
                find::Thing::Path(p) => self.under(&show(p)).into_iter().filter(|k| Path::new(k).exists()).map(|k| (What::File, k)).collect(),
                find::Thing::Key(k) => vec![(What::Key, show(k))],
                find::Thing::Value(k, n) => vec![(What::Value, format!("{}|{}", show(k), show(n)))],
                find::Thing::Task(t) => vec![(What::Task, t.clone())],
                find::Thing::Service(n) => vec![(What::Key, format!(r"{SV}\{n}"))],
            };
            for (w, n) in names {
                all.insert(low(&n));
                let o = self.owner(w, &n);
                // Windows' own notes about a program go with it.
                if o != Some(Own::P(i)) && f.kind != find::Kind::Notes && !(w == What::File && Path::new(&n).is_dir()) { bad.push((low(&n), format!("{o:?} {}", f.says))); }
            }
        }
        (all, bad)
    }
    fn remove(&mut self) {
        let here: Vec<usize> = (0..12).filter(|i| self.here[*i]).collect();
        if here.is_empty() { return; }
        let i = *self.d.pick(&here);
        if i == 3 && self.here[4] { return; }
        self.stage();
        let who = Who::of(&self.program(i));
        let rec = of(&who.keys, &self.lists());
        self.say(format!("{} is removed, with a list: {}", MADE[i].name, rec.is_some()));
        // Its own uninstaller: most of its things, if it works at all.
        self.unkey(&key(i));
        self.entry.remove(&low(&key(i)));
        self.here[i] = false;
        if !self.d.yes(15) {
            let rest = self.d.n(60);
            let mut v: Vec<String> = self.who.iter().filter(|(k, o)| **o == Own::P(i) && Path::new(k).is_file()).map(|(k, _)| k[self.room.len() + 1..].to_string()).collect();
            v.sort();
            for p in v { if self.d.yes(100 - rest) { self.delete(&p); } }
            self.empty(i);
            let v: Vec<String> = self.reg.values().filter(|r| r.own == Own::P(i)).map(|r| r.path.clone()).collect();
            for p in v { if self.d.yes(100 - rest) { self.reg.remove(&low(&p)); } }
            self.tidy();
        }
        self.stage();
        let (_, plain) = self.ticked(i, &who, None);
        let (all, bad) = self.ticked(i, &who, rec.as_ref());
        self.ticks += all.len();
        let without: HashSet<&String> = plain.iter().map(|p| &p.0).collect();
        for (p, why) in &bad {
            let q = p.replace(&low(&self.room), "c:");
            if without.contains(p) { self.sure[2] += 1; if self.loud { println!("also without a list: {q} {why}"); } }
            else { self.fault(format!("ticked because of the list: {}", why.split('.').next().unwrap()), format!("{q}: {why}")); }
        }
        // The person lets Shimatsu take the rest, or it stays for the next time.
        if self.d.yes(50) {
            let v: Vec<String> = self.who.iter().filter(|(k, o)| **o == Own::P(i) && Path::new(k).is_file()).map(|(k, _)| k[self.room.len() + 1..].to_string()).collect();
            for p in v { self.delete(&p); }
            self.empty(i);
            self.reg.retain(|_, r| r.own != Own::P(i));
            self.tasks.retain(|_, t| t.1 != Own::P(i));
            self.tidy();
        }
        self.wait(30);
        self.look(&Told { awake: 0, ..Told::default() });
    }
    /// Its folders with nothing in them.
    fn empty(&mut self, i: usize) {
        let mut v: Vec<String> = self.who.iter().filter(|(k, o)| **o == Own::P(i) && Path::new(k).is_dir()).map(|(k, _)| k.clone()).collect();
        v.sort_by_key(|k| std::cmp::Reverse((k.len(), k.clone())));
        for k in v { if std::fs::read_dir(&k).unwrap().next().is_none() { self.delete(&k[self.room.len() + 1..]); } }
    }
    fn weeks(&mut self, steps: usize) {
        for _ in 0..steps {
            let gap = self.d.n(2 * 86_400);
            self.busy(8);
            self.t += gap;
            if self.d.yes(30) { self.remove(); } else { self.setups(); }
        }
        // Everything the lists say, whatever the order things were in. Marks come from sizes and times, so they're the same, too.
        for (_, t) in &self.files { let mut l: Vec<String> = t.lines().map(|l| l.replace(&self.room, "C:")).collect(); l.sort(); self.log.extend(l); }
    }
}
impl Drop for Sim { fn drop(&mut self) { stage::set(None); let _ = std::fs::remove_dir_all(&self.room); } }

fn play(seed: u64, tag: &str, steps: usize) -> (BTreeSet<String>, [usize; 3], usize, usize, Vec<String>) {
    let mut s = Sim::new(seed, tag);
    s.weeks(steps);
    (std::mem::take(&mut s.bad), s.sure, s.ticks, s.files.len(), std::mem::take(&mut s.log))
}
#[test]
fn weeks_of_a_pc() {
    let many: u64 = std::env::var("WEEKS").ok().and_then(|n| n.parse().ok()).unwrap_or(12);
    let seeds: Vec<u64> = match std::env::var("WEEK").ok().and_then(|n| n.parse().ok()) { Some(n) => vec![n], None => (0..many).collect() };
    let next = std::sync::atomic::AtomicUsize::new(0);
    let all: Vec<_> = std::thread::scope(|s| (0..8).map(|_| s.spawn(|| { let mut v = vec![]; while let Some(n) = seeds.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) { v.push((*n, std::panic::catch_unwind(|| play(*n, "a", 30)))); } v })).collect::<Vec<_>>().into_iter().flat_map(|h| h.join().unwrap()).collect());
    let mut bad: BTreeMap<String, (usize, u64, String)> = BTreeMap::new();
    let (mut sure, mut ticks, mut files) = ([0; 3], 0, 0);
    for (n, r) in all {
        let Ok((b, s, t, f, log)) = r else { bad.insert(format!("it fell over, seed {n}"), (1, n, String::new())); continue };
        for i in 0..3 { sure[i] += s[i]; }
        ticks += t;
        files += f;
        for x in b { let l = log.iter().find(|l| l.contains(&x)).cloned().unwrap_or_default(); bad.entry(x).or_insert((0, n, l)).0 += 1; }
    }
    println!("{} seeds, {files} lists, {} certain, {} not sure, {ticks} ticked; somebody else's ticked with and without a list: {}", seeds.len(), sure[0], sure[1], sure[2]);
    assert!(bad.is_empty(), "\n{}", bad.iter().map(|(k, (n, s, l))| format!("{n} seeds, like {s}: {k}\n    {l}")).collect::<Vec<_>>().join("\n"));
    assert!(seeds.len() < 2 || sure[0] > 300 * seeds.len() && ticks > 20 * seeds.len(), "it says too little to prove anything");
}
#[test]
fn the_same_seed_says_the_same() {
    for seed in [3, 4] {
        let (a, b) = (play(seed, "b", 25).4, play(seed, "b", 25).4);
        for (x, y) in a.iter().zip(&b) { assert_eq!(x, y); }
        assert_eq!(a.len(), b.len());
    }
}
/// The same files replaced again and again: the joined list stays as long as it was. What's on disk grows by one list each time.
#[test]
fn the_same_update_every_day_for_four_months() {
    let mut s = Sim::new(1, "d");
    let mut long = vec![];
    for day in 0..120u32 {
        s.t += 86_400;
        let since = s.win();
        if day > 0 { s.version[5] += 1; }
        for n in 0..10 { let f = format!(r"{}\app\{n}.dll", MADE[5].home); s.delete(&f); s.file(&f, Own::P(5), &format!("{day}")); s.t += 1; }
        s.write_entry(5);
        s.t += 20;
        let p = Process { id: 1, parent: 0, name: "kite-setup.exe".into(), since, file: "kite-setup.exe".into(), wrote: 0 };
        s.look(&Told { setups: vec![p], awake: 0, ..Told::default() });
        let all = s.lists();
        assert_eq!(all.len(), 1, "day {day}");
        long.push((all[0].entries.len(), s.files.len(), s.files.iter().map(|f| f.1.len()).sum::<usize>()));
    }
    println!("{:?} {:?} {:?}", long[0], long[1], long[119]);
    assert_eq!(long[1].0, long[119].0);
    assert!(s.bad.is_empty(), "{:?}", s.bad);
}
