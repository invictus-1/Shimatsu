// SPDX-License-Identifier: GPL-3.0-only

//! Windows' own journal of file changes: what was made since a certain moment, without looking at every file.
//! The door used here is meant for programs without administrator rights: it tells each file's number, not its name.
//! By the number Windows says where the file is now. Only reads.
//! The journal forgets: on a busy PC it goes back only minutes. So it is read in small steps, and only the numbers
//! of what is new are kept.
use std::{collections::HashMap, ptr::{null, null_mut}};
use windows_sys::Win32::{Foundation::*, Storage::FileSystem::*, System::IO::DeviceIoControl};

const QUERY: u32 = 0x900F4;
/// FSCTL_READ_UNPRIVILEGED_USN_JOURNAL
const READ: u32 = 0x903AB;
const CREATE: u32 = 0x100;
const DELETE: u32 = 0x200;
const RENAMED: u32 = 0x2000;
/// How many new things are kept for one drive.
const MOST: usize = 250_000;

#[repr(C)] #[derive(Default, Clone, Copy, Debug)]
struct About { id: u64, first: i64, next: i64, lowest: i64, max_usn: i64, size: u64, step: u64 }
#[repr(C)] struct Wish { start: i64, mask: u32, close: u32, timeout: u64, wait: u64, id: u64 }

/// Open only while it is read, so nothing stands in the way of a drive that is checked or taken out.
struct Open(HANDLE);
impl Drop for Open { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }
fn open(drive: char) -> Option<Open> {
    let name: Vec<u16> = format!(r"\\.\{drive}:").encode_utf16().chain([0]).collect();
    let h = unsafe { CreateFileW(name.as_ptr(), FILE_TRAVERSE | SYNCHRONIZE, 7, null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, null_mut()) };
    (h != INVALID_HANDLE_VALUE).then_some(Open(h))
}
fn about(h: &Open) -> Option<About> {
    let (mut a, mut n) = (About::default(), 0);
    (unsafe { DeviceIoControl(h.0, QUERY, null(), 0, &mut a as *mut _ as _, size_of::<About>() as u32, &mut n, null_mut()) } != 0).then_some(a)
}

/// For tests: this drive's line as its journal is now, so made-up file numbers are read against the real journal.
#[cfg(test)]
pub fn line(drive: &str, whole: u64) -> String {
    let c = drive.chars().next().unwrap().to_ascii_uppercase();
    let a = open(c).and_then(|h| about(&h)).expect("the test drive keeps a journal");
    format!("drive {c} {} {} {whole}\n", a.id, a.next)
}

/// Something made or moved since then that is still there.
#[derive(Clone, Debug)]
pub struct Made { pub path: String, pub folder: bool, pub when: u64, /// Not made, only moved or renamed.
    pub moved: bool }

#[derive(Clone, Copy, Debug)]
struct File { when: u64, folder: bool, made: bool }
/// One drive: up to where the journal was read, and what is new on it.
#[derive(Clone, Debug)]
struct Drive { letter: char, id: u64, at: i64, /// Before this moment something may be missing.
    whole: u64, live: HashMap<u64, File> }
#[derive(Clone, Default, Debug)]
pub struct Log { drives: Vec<Drive>, pub changes: usize }

impl Log {
    /// Starts now, on every fixed drive that keeps a journal.
    pub fn begin(now: u64) -> Log {
        let there = unsafe { GetLogicalDrives() };
        let fixed = |c: char| { let n: Vec<u16> = format!("{c}:\\\0").encode_utf16().collect(); unsafe { GetDriveTypeW(n.as_ptr()) == 3 } };
        let drives = (0..26u8).filter(|i| there & 1 << i != 0).map(|i| (b'A' + i) as char).filter(|c| fixed(*c))
            .filter_map(|c| { let h = open(c)?; let a = about(&h)?; let mut d = Drive { letter: c, id: a.id, at: a.next, whole: now, live: HashMap::new() }; d.read(&h).ok()?; Some(d) }).collect();
        Log { drives, changes: 0 }
    }
    /// Drives that were plugged in since.
    pub fn more(&mut self, now: u64) { for d in Log::begin(now).drives { if !self.drives.iter().any(|o| o.letter == d.letter) { self.drives.push(d); } } }
    pub fn letters(&self) -> String { self.drives.iter().map(|d| d.letter).collect() }
    pub fn kept(&self) -> usize { self.drives.iter().map(|d| d.live.len()).sum() }
    /// Does it know everything since then, for this drive?
    pub fn whole(&self, drive: char, since: u64) -> bool { self.drives.iter().any(|d| d.letter == drive && d.whole <= since) }
    /// Reads on from the last time. Answers how much of a journal went by, from 0 to 1: at 1 something was lost.
    pub fn read(&mut self, now: u64) -> f64 {
        let mut part = 0f64;
        for d in &mut self.drives {
            let Some(h) = open(d.letter) else { d.gap(); part = 1.0; continue };
            let Some(a) = about(&h) else { d.gap(); part = 1.0; continue };
            if d.resume(a, now) { part = 1.0; }
            else { part = part.max((a.next - d.at) as f64 / a.size.max(1) as f64); }
            match d.read(&h) { Ok(n) => self.changes = self.changes.saturating_add(n), Err(()) => { d.gap(); part = 1.0; } }
            // Never more than this in memory: the older half goes.
            if d.live.len() > MOST { let mut t: Vec<u64> = d.live.values().map(|f| f.when).collect(); let n = t.len() / 2; let half = *t.select_nth_unstable(n).1; d.live.retain(|_, f| f.when > half); d.live.shrink_to_fit(); d.whole = d.whole.max(half.saturating_add(1)); }
        }
        part
    }
    /// Lets go of what is older.
    pub fn forget(&mut self, before: u64) { for d in &mut self.drives { d.live.retain(|_, f| f.when >= before); d.live.shrink_to_fit(); d.whole = d.whole.max(before); } }
    /// Where the things made since then are now, and how many couldn't be found.
    pub fn made(&self, since: u64) -> (Vec<Made>, usize) {
        let (mut out, mut lost) = (vec![], 0);
        for d in &self.drives {
            let Some(h) = open(d.letter).filter(|h| about(h).is_some_and(|a| a.id == d.id && d.at >= a.lowest.max(a.first) && d.at <= a.next)) else { lost += d.live.len(); continue };
            for (id, f) in d.live.iter().filter(|(_, f)| f.when >= since) {
                match place(&h, *id) { Some(path) => out.push(Made { path, folder: f.folder, when: f.when, moved: !f.made }), None => lost += 1 }
            }
        }
        (out, lost)
    }
    /// For the short-lived part that looks, and for after a restart.
    pub fn text(&self) -> String {
        let mut o = String::new();
        for d in &self.drives {
            o += &format!("drive {} {} {} {}\n", d.letter, d.id, d.at, d.whole);
            for (id, f) in &d.live { o += &format!("{id:x} {:x} {}\n", f.when, f.folder as u8 | (f.made as u8) << 1); }
        }
        o
    }
    pub fn parse(t: &str) -> Log {
        let mut l = Log::default();
        for line in t.lines() {
            match line.split(' ').collect::<Vec<_>>()[..] {
                ["drive", c, id, at, whole] => if let (Some(letter), Ok(id), Ok(at), Ok(whole)) = (c.chars().next(), id.parse(), at.parse(), whole.parse()) { if c.len() != 1 || !letter.is_ascii_uppercase() || l.drives.iter().any(|d| d.letter == letter) { return Log::default(); }
                    l.drives.push(Drive { letter, id, at, whole, live: HashMap::new() }); },
                [id, when, how] => if let (Some(d), Ok(id), Ok(when), Ok(how)) = (l.drives.last_mut(), u64::from_str_radix(id, 16), u64::from_str_radix(when, 16), how.parse::<u8>()) { if how > 3 || d.live.len() >= MOST { return Log::default(); }
                    d.live.insert(id, File { when, folder: how & 1 != 0, made: how & 2 != 0 }); },
                _ => {}
            }
        }
        l
    }
}
impl Drive {
    fn gap(&mut self) {
        self.live.clear();
        self.at = -1;
        self.whole = u64::MAX;
    }
    fn resume(&mut self, a: About, now: u64) -> bool {
        if self.id == a.id && self.at >= a.first.max(a.lowest) && self.at <= a.next && self.whole != u64::MAX { return false; }
        // A missed deletion makes every old file number suspect. Start a new observation.
        self.live.clear();
        (self.id, self.at, self.whole) = (a.id, a.next, now);
        true
    }
    /// How many changes were read. An error: the journal forgot something meanwhile.
    fn read(&mut self, h: &Open) -> Result<usize, ()> {
        let mut room = vec![0u64; 1 << 13];
        let mut count = 0;
        loop {
            let wish = Wish { start: self.at, mask: CREATE | DELETE | RENAMED, close: 0, timeout: 0, wait: 0, id: self.id };
            let mut n = 0;
            if unsafe { DeviceIoControl(h.0, READ, &wish as *const _ as _, size_of::<Wish>() as u32, room.as_mut_ptr() as _, (room.len() * 8) as u32, &mut n, null_mut()) } == 0 { return Err(()); }
            let b = unsafe { std::slice::from_raw_parts(room.as_ptr() as *const u8, n as usize) };
            if b.len() < 8 { return Err(()); }
            let next = i64::from_le_bytes(b[..8].try_into().unwrap());
            let mut i = 8;
            while i + 60 <= b.len() {
                let u4 = |o: usize| u32::from_le_bytes(b[i + o..i + o + 4].try_into().unwrap());
                let u8_ = |o: usize| u64::from_le_bytes(b[i + o..i + o + 8].try_into().unwrap());
                let len = u4(0) as usize;
                if len < 60 || len > b.len() - i { return Err(()); }
                if u16::from_le_bytes([b[i + 4], b[i + 5]]) == 2 {
                    count += 1;
                    let (file, when, why, kind) = (u8_(8), u8_(32), u4(40), u4(52));
                    if why & DELETE != 0 { self.live.remove(&file); }
                    else if why & (CREATE | RENAMED) != 0 { self.live.entry(file).or_insert(File { when, folder: kind & FILE_ATTRIBUTE_DIRECTORY != 0, made: false }).made |= why & CREATE != 0; }
                } else { return Err(()); }
                i += len;
            }
            if i != b.len() || next < self.at || (next == self.at && i > 8) { return Err(()); }
            // Without a record in it, it has caught up.
            let done = next == self.at || b.len() == 8;
            self.at = next;
            if done { return Ok(count); }
        }
    }
}
/// Where the file with this number is now.
fn place(h: &Open, id: u64) -> Option<String> {
    let d = FILE_ID_DESCRIPTOR { dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32, Type: FileIdType, Anonymous: FILE_ID_DESCRIPTOR_0 { FileId: id as i64 } };
    unsafe {
        let h = OpenFileById(h.0, &d, FILE_READ_ATTRIBUTES, 7, null(), FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT);
        if h == INVALID_HANDLE_VALUE { return None; }
        let h = Open(h);
        let mut b = vec![0u16; 1024];
        let mut n = GetFinalPathNameByHandleW(h.0, b.as_mut_ptr(), b.len() as u32, 0) as usize;
        if n > b.len() { b = vec![0; n + 1]; n = GetFinalPathNameByHandleW(h.0, b.as_mut_ptr(), b.len() as u32, 0) as usize; }
        if n == 0 || n > b.len() { return None; }
        Some(String::from_utf16_lossy(&b[..n]).trim_start_matches(r"\\?\").to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missed_changes_cannot_keep_old_file_numbers() {
        for (first, id, next) in [(12, 7, 20), (0, 9, 50), (0, 7, 3)] {
            let mut log = Log::parse("drive C 7 10 3\n123 5 2\n");
            assert_eq!(log.kept(), 1);
            assert!(log.drives[0].resume(About { id, first, next, ..About::default() }, 100));
            assert_eq!(log.kept(), 0);
            assert!(!log.whole('C', 99));
            log.drives[0].gap();
            assert!(!log.whole('C', 100));
        }
        assert_eq!(Log::parse("drive CC 1 1 1\n123 5 2\n").kept(), 0);
        assert_eq!(Log::parse("drive C 1 1 1\n123 5 9\n").kept(), 0);
    }
    #[test]
    fn keeps_itself_as_text() {
        let live = [(1, File { when: 10, folder: true, made: true }), (u64::MAX, File { when: 11, folder: false, made: false })].into();
        let l = Log { drives: vec![Drive { letter: 'C', id: 9, at: 77, whole: 5, live }, Drive { letter: 'D', id: 1, at: 2, whole: 3, live: HashMap::new() }], changes: 0 };
        let mut m = Log::parse(&l.text());
        assert_eq!((m.letters(), m.kept(), m.drives[0].at, m.drives[0].live[&1].folder, m.drives[0].live[&u64::MAX].made), ("CD".into(), 2, 77, true, false));
        assert!(m.whole('C', 5) && !m.whole('C', 4) && !m.whole('E', 99));
        m.forget(11);
        assert_eq!(m.kept(), 1);
        assert!(!m.whole('C', 10), "what it let go of, it no longer knows");
        Log::parse("drive C x\n\u{0}\n1 2 3 4 5 6\nzz zz 1\ndrive");
    }
    /// the place in waiting.txt is after the journal's end (a wrong digit, or the drive was put back from a picture).
    #[test]
    fn a_place_after_the_end_is_noticed() {
        let mut l = Log::begin(1);
        l.drives.retain(|d| d.letter == 'C');
        l.drives[0].at += 1 << 40;
        let r: Vec<(f64, i64)> = (0..3).map(|i| (l.read(100 + i), l.drives[0].at)).collect();
        println!("{r:?} whole {}", l.drives[0].whole);
        assert!(r[2].0 < 1.0, "it never finds its way back: {r:?}");
    }
    /// the numbers of a file that is deleted and made again, and of a file with two names.
    #[test]
    fn two_names_and_again() {
        let d = std::env::temp_dir().join(format!("rev1-j-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("old.txt"), "x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let mut l = Log::begin(0);
        l.drives.retain(|d| d.letter == 'C');
        std::fs::hard_link(d.join("old.txt"), d.join("second.txt")).unwrap();
        std::fs::write(d.join("a.txt"), "x").unwrap();
        std::fs::remove_file(d.join("a.txt")).unwrap();
        std::fs::write(d.join("a.txt"), "x").unwrap();
        std::fs::write(d.join("\u{1F600}.txt"), "x").unwrap();
        l.read(0);
        let m: Vec<Made> = l.made(0).0.into_iter().filter(|m| m.path.contains("rev1-j-")).collect();
        std::fs::remove_dir_all(&d).unwrap();
        println!("{m:?}");
        assert_eq!(m.iter().filter(|m| m.path.ends_with("a.txt")).count(), 1);
    }
    /// the place is in the middle of a record.
    #[test]
    fn a_place_inside_a_record() {
        let mut l = Log::begin(1);
        l.drives.retain(|d| d.letter == 'C');
        let d0 = l.drives[0].at;
        for back in [8, 4096 + 8, 1 << 20 | 24] {
            l.drives[0].at = d0 - back;
            let r: Vec<(f64, i64, u64)> = (0..3).map(|i| (l.read(100 + i), l.drives[0].at - d0, l.drives[0].whole)).collect();
            println!("back {back}: {r:?} error {}", unsafe { GetLastError() });
        }
    }
    #[test]
    fn bad_place_in_the_kept_text() {
        let mut l = Log::begin(1);
        l.drives.retain(|d| d.letter == 'C');
        l.drives[0].at += 1 << 40;
        l.read(100);
        assert!(!l.whole('C', 50), "it says it knows everything, but reads nothing");
    }
}
