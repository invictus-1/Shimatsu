// SPDX-License-Identifier: GPL-3.0-only

//! Windows' own journal of file changes: what was made since a certain moment, without looking at every file.
//! The door used here is meant for programs without administrator rights. Only reads.
use std::{collections::HashMap, ptr::{null, null_mut}};
use windows_sys::Win32::{Foundation::*, Storage::FileSystem::*, System::IO::DeviceIoControl};

const QUERY: u32 = 0x900F4;
/// FSCTL_READ_UNPRIVILEGED_USN_JOURNAL
const READ: u32 = 0x903AB;
const CREATE: u32 = 0x100;
const DELETE: u32 = 0x200;
const RENAMED: u32 = 0x2000;

#[repr(C)] #[derive(Default, Clone, Copy, Debug)]
pub struct About { pub id: u64, pub first: i64, pub next: i64, pub lowest: i64, pub max_usn: i64, pub size: u64, pub step: u64 }
#[repr(C)] struct Wish { start: i64, mask: u32, close: u32, timeout: u64, wait: u64, id: u64 }

pub struct Journal { h: HANDLE, pub about: About }
impl Drop for Journal { fn drop(&mut self) { unsafe { CloseHandle(self.h); } } }

/// Something made or moved since then that is still there.
#[derive(Clone, Debug)]
pub struct Made { pub path: String, pub folder: bool, pub when: u64, /// Not made, only moved or renamed.
    pub moved: bool }
#[derive(Default, Debug)]
pub struct Tally { pub records: usize, pub nameless: usize, pub lost: usize, pub parents: usize, /// When the first change was.
    pub oldest: u64 }

impl Journal {
    pub fn open(drive: char) -> Result<Journal, String> {
        let name: Vec<u16> = format!(r"\\.\{drive}:").encode_utf16().chain([0]).collect();
        let h = unsafe { CreateFileW(name.as_ptr(), FILE_TRAVERSE | SYNCHRONIZE, 7, null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, null_mut()) };
        if h == INVALID_HANDLE_VALUE { return Err(format!("the drive doesn't open ({})", unsafe { GetLastError() })); }
        let (mut a, mut n) = (About::default(), 0);
        if unsafe { DeviceIoControl(h, QUERY, null(), 0, &mut a as *mut _ as _, size_of::<About>() as u32, &mut n, null_mut()) } == 0 { let e = unsafe { GetLastError() }; unsafe { CloseHandle(h); } return Err(format!("no journal ({e})")); }
        Ok(Journal { h, about: a })
    }
    /// Everything that was made since `start`, and where it is now.
    pub fn since(&self, start: i64) -> Result<(Vec<Made>, Tally), String> { self.from(start, 0) }
    /// The same, but only what was made after `time` is looked up.
    pub fn from(&self, start: i64, time: u64) -> Result<(Vec<Made>, Tally), String> {
        let mut room = vec![0u64; 1 << 16];
        let mut at = start;
        let mut t = Tally::default();
        // By Windows' number for each file: its folder's number, its name, when, and whether it was made or only moved.
        let mut live: HashMap<u64, (u64, String, u64, bool, bool)> = HashMap::new();
        loop {
            let wish = Wish { start: at, mask: CREATE | DELETE | RENAMED, close: 0, timeout: 0, wait: 0, id: self.about.id };
            let mut n = 0;
            if unsafe { DeviceIoControl(self.h, READ, &wish as *const _ as _, size_of::<Wish>() as u32, room.as_mut_ptr() as _, (room.len() * 8) as u32, &mut n, null_mut()) } == 0 { return Err(format!("the journal can't be read ({})", unsafe { GetLastError() })); }
            let b = unsafe { std::slice::from_raw_parts(room.as_ptr() as *const u8, n as usize) };
            if b.len() < 8 { break; }
            let next = i64::from_le_bytes(b[..8].try_into().unwrap());
            let mut i = 8;
            while i + 60 <= b.len() {
                let u4 = |o: usize| u32::from_le_bytes(b[i + o..i + o + 4].try_into().unwrap());
                let u8_ = |o: usize| u64::from_le_bytes(b[i + o..i + o + 8].try_into().unwrap());
                let u2 = |o: usize| u16::from_le_bytes(b[i + o..i + o + 2].try_into().unwrap()) as usize;
                let len = u4(0) as usize;
                if len < 60 || i + len > b.len() { break; }
                if u2(4) == 2 {
                    t.records += 1;
                    let (file, parent, when, why, kind) = (u8_(8), u8_(16), u8_(32), u4(40), u4(52));
                    let name = String::from_utf16_lossy(&b[i + u2(58)..i + u2(58) + u2(56)].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
                    if name.is_empty() { t.nameless += 1; }
                    if t.oldest == 0 { t.oldest = when; }
                    if why & DELETE != 0 { live.remove(&file); }
                    else if why & (CREATE | RENAMED) != 0 {
                        let made = why & CREATE != 0;
                        let e = live.entry(file).or_insert((parent, String::new(), when, kind & FILE_ATTRIBUTE_DIRECTORY != 0, made));
                        (e.0, e.1) = (parent, name);
                        e.4 |= made;
                    }
                }
                i += len;
            }
            if next == at || i == 8 { break; }
            at = next;
        }
        let mut folders: HashMap<u64, Option<String>> = HashMap::new();
        let mut out = vec![];
        for (file, (parent, name, when, folder, made)) in live.into_iter().filter(|(_, l)| l.2 >= time) {
            let path = if name.is_empty() { self.place(file) } else { folders.entry(parent).or_insert_with(|| self.place(parent)).as_ref().map(|p| format!("{}\\{name}", p.trim_end_matches('\\'))) };
            match path { Some(path) => out.push(Made { path, folder, when, moved: !made }), None => t.lost += 1 }
        }
        t.parents = folders.len();
        Ok((out, t))
    }
    /// Where the file with this number is now.
    fn place(&self, id: u64) -> Option<String> {
        let d = FILE_ID_DESCRIPTOR { dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32, Type: FileIdType, Anonymous: FILE_ID_DESCRIPTOR_0 { FileId: id as i64 } };
        unsafe {
            let h = OpenFileById(self.h, &d, FILE_READ_ATTRIBUTES, 7, null(), FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT);
            if h == INVALID_HANDLE_VALUE { return None; }
            let mut b = vec![0u16; 1024];
            let mut n = GetFinalPathNameByHandleW(h, b.as_mut_ptr(), b.len() as u32, 0) as usize;
            if n > b.len() { b = vec![0; n + 1]; n = GetFinalPathNameByHandleW(h, b.as_mut_ptr(), b.len() as u32, 0) as usize; }
            CloseHandle(h);
            if n == 0 || n > b.len() { return None; }
            Some(String::from_utf16_lossy(&b[..n]).trim_start_matches(r"\\?\").to_string())
        }
    }
}
