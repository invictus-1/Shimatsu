// SPDX-License-Identifier: GPL-3.0-only

//! Files and folders through opened handles. A name can be swapped for a link between a check and a change;
//! an opened thing can't. So every path is walked one folder at a time, links are refused on the way, and the
//! same handle that was checked is the one that is moved.
use crate::{cut, names::*, No, Res};
use std::{ffi::c_void, mem::size_of, ptr::{null, null_mut}};
use windows_sys::Win32::{Foundation::*, Security::{Authorization::*, *}, Storage::FileSystem::*};

#[repr(C)] struct Ustr { len: u16, max: u16, buf: *const u16 }
#[repr(C)] struct Oa { len: u32, root: HANDLE, name: *const Ustr, attrs: u32, sd: *const c_void, qos: *const c_void }
#[repr(C)] #[derive(Default)] struct Iosb { status: isize, info: usize }

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtCreateFile(h: *mut HANDLE, access: u32, oa: *const Oa, io: *mut Iosb, size: *const i64, attrs: u32, share: u32, disp: u32, opt: u32, ea: *const c_void, ealen: u32) -> i32;
    fn NtSetInformationFile(h: HANDLE, io: *mut Iosb, p: *const c_void, len: u32, class: u32) -> i32;
    fn NtFlushBuffersFile(h: HANDLE, io: *mut Iosb) -> i32;
}

const OPEN: u32 = 1;
const CREATE: u32 = 2;
const OPEN_IF: u32 = 3;
const DIR_ONLY: u32 = 0x1;
const SYNC: u32 = 0x20;
const BACKUP: u32 = 0x4000;
const NO_FOLLOW: u32 = 0x20_0000;
const COLLISION: i32 = 0xC000_0035u32 as i32;
const NOT_FOUND: [i32; 2] = [0xC000_0034u32 as i32, 0xC000_003Au32 as i32];
const DENIED: i32 = 0xC000_0022u32 as i32;
const NOT_EMPTY: &str = "0xc0000101";
const SHARING: i32 = 0xC000_0043u32 as i32;

/// Something opened. Closed when dropped.
pub struct Open(HANDLE);
impl Drop for Open { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }

#[derive(Clone, Copy, Debug)]
pub struct About { pub attrs: u32, pub tag: u32 }
impl About {
    pub fn dir(&self) -> bool { self.attrs & FILE_ATTRIBUTE_DIRECTORY != 0 }
    /// A link to somewhere else. Not the marks OneDrive and others put on ordinary files.
    pub fn link(&self) -> bool { self.attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 && self.tag & 0x2000_0000 != 0 }
    /// The contents are only on the internet.
    pub fn away(&self) -> bool { self.attrs & (FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_OFFLINE) != 0 }
}

/// Windows' search, the Start menu and antivirus programs open a file for a moment right after it changed. So a "no, it's
/// in use" is asked again for up to a second before it counts.
fn patient(no: impl Fn(i32) -> bool, mut ask: impl FnMut() -> i32) -> i32 {
    let mut s = ask();
    for _ in 0..8 { if !no(s) { break; } std::thread::sleep(std::time::Duration::from_millis(125)); s = ask(); }
    s
}

pub(crate) fn why(s: i32) -> No {
    match s {
        s if NOT_FOUND.contains(&s) => No::Gone,
        COLLISION => No::Taken,
        DENIED => No::Denied,
        SHARING => No::InUse,
        s if s as u32 == 0xC000_007F => No::Full,
        s => No::Failed(format!("Windows said 0x{:08x}", s as u32)),
    }
}

fn nt_open(root: Option<&Open>, name: &[u16], access: u32, disp: u32, opt: u32, sd: *const c_void) -> Result<Open, i32> {
    let n = (name.len() * 2) as u16;
    let u = Ustr { len: n, max: n, buf: name.as_ptr() };
    let oa = Oa { len: size_of::<Oa>() as u32, root: root.map_or(null_mut(), |r| r.0), name: &u, attrs: 0x40, sd, qos: null() };
    let (mut h, mut io) = (null_mut(), Iosb::default());
    let s = unsafe { NtCreateFile(&mut h, access | SYNCHRONIZE, &oa, &mut io, null(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, disp, opt | SYNC | BACKUP | NO_FOLLOW, null(), 0) };
    if s >= 0 { Ok(Open(h)) } else { Err(s) }
}

/// `C:\` is written `C:` here, like every other folder.
fn bare(p: &[u16]) -> &[u16] { p.strip_suffix(&[b'\\' as u16]).unwrap_or(p) }

const WALK: u32 = FILE_TRAVERSE | FILE_READ_ATTRIBUTES;

impl Open {
    pub fn about(&self) -> Res<About> {
        let mut t: FILE_ATTRIBUTE_TAG_INFO = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandleEx(self.0, FileAttributeTagInfo, &mut t as *mut _ as _, size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32) } == 0 {
            // FAT and exFAT have no links, and don't know the question.
            let mut b: FILE_BASIC_INFO = unsafe { std::mem::zeroed() };
            if unsafe { GetLastError() } != ERROR_INVALID_PARAMETER || unsafe { GetFileInformationByHandleEx(self.0, FileBasicInfo, &mut b as *mut _ as _, size_of::<FILE_BASIC_INFO>() as u32) } == 0 { return Err(last()); }
            // If it says it's a link all the same, it counts as one.
            return Ok(About { attrs: b.FileAttributes, tag: if b.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 { 0x2000_0000 } else { 0 } });
        }
        Ok(About { attrs: t.FileAttributes, tag: t.ReparseTag })
    }
    /// Where this really is, whatever way led to it.
    pub fn real(&self) -> Res<Name> {
        let mut b = vec![0u16; 1024];
        loop {
            let n = unsafe { GetFinalPathNameByHandleW(self.0, b.as_mut_ptr(), b.len() as u32, 0) } as usize;
            if n == 0 { return Err(last()); }
            if n < b.len() { b.truncate(n); break; }
            b = vec![0; n + 1];
        }
        let p = w(r"\\?\");
        match b.strip_prefix(&p[..]) { Some(r) if r.get(1) == Some(&(b':' as u16)) => Ok(bare(r).to_vec()), _ => Err(No::Elsewhere) }
    }
    fn child(&self, name: &[u16], access: u32, disp: u32, opt: u32) -> Result<Open, i32> { nt_open(Some(self), name, access, disp, opt, null()) }

    /// Moves this into another folder of the same drive. Never over something that is there.
    pub fn move_to(&self, dir: &Open, name: &[u16]) -> Res<()> {
        let mut b = vec![0u64; (24 + name.len() * 2).div_ceil(8) + 1];
        let p = b.as_mut_ptr() as *mut u8;
        unsafe {
            *(p.add(8) as *mut HANDLE) = dir.0;
            *(p.add(16) as *mut u32) = (name.len() * 2) as u32;
            std::ptr::copy_nonoverlapping(name.as_ptr(), p.add(20) as *mut u16, name.len());
            let mut io = Iosb::default();
            let s = patient(|s| s == DENIED || s == SHARING, || NtSetInformationFile(self.0, &mut io, p as _, (20 + name.len() * 2).max(24) as u32, 10));
            // We were allowed to open it for moving, so a "no" now means a program has something in it open.
            if s == DENIED { Err(No::InUse) } else if s < 0 { Err(why(s)) } else { Ok(()) }
        }
    }
    /// Windows marks a file as "changed since the last backup" when it's moved. This puts the marks back as they were.
    /// Only sure to work on something opened after the move: the mark is set when the mover's handle closes.
    pub fn mark(&self, attrs: u32) {
        if self.about().is_ok_and(|a| a.attrs == attrs || a.dir()) { return; }
        let mut b: FILE_BASIC_INFO = unsafe { std::mem::zeroed() };
        b.FileAttributes = if attrs == 0 { FILE_ATTRIBUTE_NORMAL } else { attrs };
        unsafe { SetFileInformationByHandle(self.0, FileBasicInfo, &b as *const _ as _, size_of::<FILE_BASIC_INFO>() as u32); }
    }
    /// Has Windows write down what changed in this folder, before anything else goes on.
    pub fn flush(&self) -> Res<()> {
        let mut io = Iosb::default();
        let s = unsafe { NtFlushBuffersFile(self.0, &mut io) };
        if s >= 0 { Ok(()) } else { Err(why(s)) }
    }
    /// Names and marks of everything in this folder.
    pub fn list(&self) -> Res<Vec<(Name, About, u64)>> {
        let (mut out, mut b) = (vec![], vec![0u64; 8192]);
        loop {
            if unsafe { GetFileInformationByHandleEx(self.0, FileFullDirectoryInfo, b.as_mut_ptr() as _, (b.len() * 8) as u32) } == 0 {
                return if unsafe { GetLastError() } == ERROR_NO_MORE_FILES { Ok(out) } else { Err(last()) };
            }
            let mut at = 0usize;
            loop {
                let e = unsafe { &*((b.as_ptr() as *const u8).add(at) as *const FILE_FULL_DIR_INFO) };
                let n = unsafe { std::slice::from_raw_parts(e.FileName.as_ptr(), e.FileNameLength as usize / 2) }.to_vec();
                if n != w(".") && n != w("..") { out.push((n, About { attrs: e.FileAttributes, tag: if e.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 { e.EaSize } else { 0 } }, e.EndOfFile as u64)); }
                if e.NextEntryOffset == 0 { break; }
                at += e.NextEntryOffset as usize;
            }
        }
    }
    /// How many things are in here and how big they are. Links count as themselves.
    pub fn measure(&self) -> Res<Size> {
        let a = self.about()?;
        if a.away() { return Err(No::Away); }
        if self.windows() { return Err(No::Windows); }
        if !a.dir() || a.link() {
            let mut s: FILE_STANDARD_INFO = unsafe { std::mem::zeroed() };
            unsafe { GetFileInformationByHandleEx(self.0, FileStandardInfo, &mut s as *mut _ as _, size_of::<FILE_STANDARD_INFO>() as u32) };
            return Ok(Size { things: 1, bytes: s.EndOfFile as u64 });
        }
        let mut sum = Size { things: 1, bytes: 0 };
        let d = self.child(&[], FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES, OPEN, DIR_ONLY).map_err(why)?;
        for (n, a, len) in d.list()? {
            if a.away() { return Err(No::Away); }
            sum.things += 1;
            if !a.dir() || a.link() {
                sum.bytes += len;
                // A part of Windows in a program's folder stays Windows'.
                let low = show(&n).to_lowercase();
                if !a.link() && [".exe", ".dll", ".sys", ".ocx"].iter().any(|e| low.ends_with(e)) && d.child(&n, READ_CONTROL, OPEN, 0).is_ok_and(|h| h.owned_by_windows()) { return Err(No::Windows); }
                continue;
            }
            match d.child(&n, FILE_READ_ATTRIBUTES, OPEN, DIR_ONLY).map_err(why).and_then(|c| c.measure()) {
                Ok(s) => { sum.things += s.things - 1; sum.bytes += s.bytes; }
                // A folder we may not look into could hold anything, so it isn't moved blindly. The helper may look.
                Err(No::Denied) => return Err(if crate::reg::is_admin() { No::Denied } else { No::NeedsAdmin }),
                Err(e) => return Err(e),
            }
        }
        Ok(sum)
    }
    /// Does this drive know owners and permissions? FAT and exFAT don't.
    fn keeps_owners(&self) -> bool {
        let mut flags = 0;
        unsafe { GetVolumeInformationByHandleW(self.0, null_mut(), 0, null_mut(), null_mut(), &mut flags, null_mut(), 0) == 0 || flags & 0x8 != 0 }
    }
    /// Does Windows own this? Its own parts belong to "TrustedInstaller".
    pub fn windows(&self) -> bool {
        self.child(&[], READ_CONTROL, OPEN, 0).is_ok_and(|h| h.owned_by_windows())
    }
    fn owned_by_windows(&self) -> bool {
        let (mut b, mut need) = ([0u64; 64], 0);
        unsafe { GetKernelObjectSecurity(self.0, OWNER_SECURITY_INFORMATION, b.as_mut_ptr() as _, 512, &mut need) != 0 && crate::reg::windows_owns(std::slice::from_raw_parts(b.as_ptr() as *const u8, 512)) }
    }
    /// Which file this is, whatever it's called and wherever it goes on its drive.
    pub fn tag(&self) -> Tag {
        unsafe {
            let mut i: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
            if GetFileInformationByHandle(self.0, &mut i) == 0 { return Tag::default(); }
            Tag { drive: i.dwVolumeSerialNumber, id: if self.keeps_owners() { (i.nFileIndexHigh as u64) << 32 | i.nFileIndexLow as u64 } else { 0 } }
        }
    }
    /// Do only `owners` own this, and have any of the rights in `mask`? Needs a handle that may read permissions.
    fn only(&self, owners: &[&str], mask: u32) -> Res<bool> {
        unsafe {
            let (mut sid, mut acl, mut sd) = (null_mut(), null_mut(), null_mut());
            let e = GetSecurityInfo(self.0, SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION, &mut sid, null_mut(), &mut acl, null_mut(), &mut sd);
            if e != 0 { return Err(No::Failed(format!("permissions: {e}"))); }
            let name = |s: PSID| { let mut p = null_mut(); ConvertSidToStringSidW(s, &mut p); take(p) };
            // Without a list at all, everyone may do everything.
            let mut ok = !acl.is_null() && owners.contains(&name(sid).as_str());
            for i in 0..if acl.is_null() { 0 } else { (*acl).AceCount as u32 } {
                let mut a = null_mut();
                if GetAce(acl, i, &mut a) == 0 { ok = false; break; }
                let a = a as *const ACCESS_ALLOWED_ACE;
                // Forbidding gives nobody anything. "Whoever makes something in here" is only about new things.
                if matches!((*a).Header.AceType, 1 | 6 | 10 | 12) || (*a).Mask & mask == 0 { continue; }
                ok &= (*a).Header.AceType == 0 && { let who = name(&raw const (*a).SidStart as PSID); owners.contains(&who.as_str()) || who == "S-1-3-0" && (*a).Header.AceFlags & 8 != 0 };
            }
            LocalFree(sd);
            Ok(ok)
        }
    }
    pub fn owner(&self) -> Res<String> {
        unsafe {
            let (mut sid, mut sd) = (null_mut(), null_mut());
            let e = GetSecurityInfo(self.0, SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, &mut sid, null_mut(), null_mut(), null_mut(), &mut sd);
            if e != 0 { return Err(No::Failed(format!("owner: {e}"))); }
            let mut p = null_mut();
            ConvertSidToStringSidW(sid, &mut p);
            let s = take(p);
            LocalFree(sd);
            Ok(s)
        }
    }
}

/// Which drive, and which file on it. `id` is 0 on drives that give files new numbers when they move.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Tag { pub drive: u32, pub id: u64 }
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Size { pub things: u64, pub bytes: u64 }

/// The text of a string Windows made, which is then given back.
pub(crate) unsafe fn take(p: *mut u16) -> String {
    if p.is_null() { return String::new(); }
    let n = (0..).take_while(|&i| *p.add(i) != 0).count();
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
    LocalFree(p as _);
    s
}
fn last() -> No { match unsafe { GetLastError() } { ERROR_ACCESS_DENIED => No::Denied, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => No::Gone, e => No::Failed(format!("Windows error {e}")) } }

/// Opens a folder, one step at a time from the drive down. Any link on the way ends it.
/// With `make`, missing folders are made.
pub fn walk(path: &[u16], make: bool) -> Res<Open> { walk_with(path, make, WALK) }
fn walk_with(path: &[u16], make: bool, access: u32) -> Res<Open> {
    let parts = split(path)?;
    let mut root = w(r"\??\");
    root.extend(parts[0]);
    root.push(b'\\' as u16);
    let mut at = nt_open(None, &root, if parts.len() == 1 { access } else { WALK }, OPEN, DIR_ONLY, null()).map_err(why)?;
    for (i, p) in parts[1..].iter().enumerate() {
        let a = if i + 2 == parts.len() { access } else { WALK };
        // Opened without asking for a folder, so a file or a link in the way is seen for what it is.
        let next = match at.child(p, a, OPEN, 0) {
            Err(s) if make && NOT_FOUND.contains(&s) => { cut::here(); at.child(p, a, OPEN_IF, DIR_ONLY).map_err(why)? }
            r => r.map_err(why)?,
        };
        let about = next.about()?;
        if about.link() { return Err(No::Link); }
        if !about.dir() { return Err(No::Gone); }
        at = next;
        cut::here();
    }
    Ok(at)
}
/// A folder of our own, opened so things can be moved in and written down.
pub fn walk_own(path: &[u16], make: bool) -> Res<Open> { walk_with(path, make, WALK | FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY | FILE_LIST_DIRECTORY) }

/// Could this be put back into the folder it's in? Taking something out and putting something in are two different rights:
/// Windows lets whoever set up the PC take shortcuts out of everyone's Start menu and desktop, but not put any there.
pub fn can_return(path: &[u16], folder: bool) -> Res<()> {
    let dir = parent(path)?.0;
    match walk_with(dir, false, WALK | if folder { FILE_ADD_SUBDIRECTORY } else { FILE_ADD_FILE }) {
        Err(No::Denied) => Err(if crate::reg::is_admin() { No::Denied } else { No::NeedsAdmin }),
        r => r.map(|_| ()),
    }
}

/// Opens the thing itself, ready to be moved. If it's a link, that's the link and not its target.
pub fn open_to_move(path: &[u16]) -> Res<Open> {
    let (dir, name) = parent(path)?;
    let dir = walk(dir, false)?;
    cut::here();
    let mut h = Err(SHARING);
    patient(|s| s == SHARING, || {
        h = match dir.child(name, DELETE | FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES, OPEN, 0) { Err(DENIED) => dir.child(name, DELETE | FILE_READ_ATTRIBUTES, OPEN, 0), h => h };
        h.as_ref().err().copied().unwrap_or(0)
    });
    let h = h.map_err(why)?;
    // Asking Windows where it really is catches everything else: short names, made-up drives, other spellings.
    if up(&h.real()?) != up(path) { return Err(No::Link); }
    Ok(h)
}
/// Is the drive there at all? Without this, a USB stick that isn't plugged in looks like everything on it is gone.
pub fn drive(path: &[u16]) -> Res<()> { walk(path.get(..2).ok_or(No::OddName)?, false).map(|_| ()).map_err(|_| No::Unplugged) }

/// Takes away a folder in the box, only if it's empty.
pub fn drop_empty(path: &[u16]) -> Res<()> {
    let h = open_to_move(path)?;
    if !h.about()?.dir() || h.about()?.link() { return Err(No::Elsewhere); }
    cut::here();
    let mut io = Iosb::default();
    let s = unsafe { NtSetInformationFile(h.0, &mut io, &1u8 as *const _ as _, 1, 13) };
    if s >= 0 { Ok(()) } else { Err(why(s)) }
}

/// Is there anything with this name? Links aren't followed.
pub fn there(path: &[u16]) -> Res<bool> {
    let (dir, name) = parent(path)?;
    let d = match walk(dir, false) { Err(No::Gone) => return Ok(false), d => d? };
    match d.child(name, FILE_READ_ATTRIBUTES, OPEN, 0) { Ok(_) => Ok(true), Err(s) if NOT_FOUND.contains(&s) => Ok(false), Err(s) if s == DENIED || s == SHARING => Ok(true), Err(s) => Err(why(s)) }
}

/// Making, changing, deleting things in it, or its permissions.
const CHANGE: u32 = 0x2 | 0x4 | 0x10 | 0x40 | 0x100 | 0x1_0000 | 0x4_0000 | 0x8_0000 | 0x1000_0000 | 0x4000_0000;
/// Taking it away as a whole, or someone else's things in it.
const SWAP: u32 = 0x40 | 0x1_0000 | 0x4_0000 | 0x8_0000 | 0x1000_0000;
pub const ADMINS: [&str; 2] = ["S-1-5-32-544", "S-1-5-18"];
/// A program file nobody but administrators can have changed, also not by putting something beside it or swapping a folder.
pub fn only_admins(file: &[u16]) -> Res<bool> {
    let owners = [ADMINS[0], ADMINS[1], "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464"];
    let (dir, name) = parent(file)?;
    let d = walk_with(dir, false, WALK | READ_CONTROL)?;
    let f = d.child(name, FILE_READ_ATTRIBUTES | READ_CONTROL, OPEN, 0).map_err(why)?;
    if f.about()?.link() || f.about()?.dir() || !f.keeps_owners() || !f.only(&owners, CHANGE)? || !d.only(&owners, CHANGE)? { return Ok(false); }
    let mut at = dir;
    while let Ok((up, _)) = parent(at) {
        if split(up)?.len() < 2 { break; }
        if !walk_with(up, false, WALK | READ_CONTROL)?.only(&owners, SWAP)? { return Ok(false); }
        at = up;
    }
    Ok(true)
}
/// Which drive this path is on right now.
pub fn drive_tag(path: &[u16]) -> Res<u32> { walk(path.get(..2).ok_or(No::OddName)?, false).map(|d| d.tag().drive).map_err(|_| No::Unplugged) }
/// Is this folder still only `owners`'? Nothing is made or changed.
pub fn still_own(path: &[u16], owners: &[&str]) -> Res<()> { let h = walk_with(path, false, WALK | READ_CONTROL)?; if h.keeps_owners() && !h.only(owners, CHANGE)? { Err(No::NotOurs) } else { Ok(()) } }

/// Makes a folder with exactly these permissions. If it's there already, only `owners` may own it and change anything in it.
pub fn own_folder(path: &[u16], sddl: &str, owners: &[&str]) -> Res<()> {
    let (dir, name) = parent(path)?;
    let d = walk(dir, true)?;
    let sd = sd_of(sddl)?;
    match nt_open(Some(&d), name, WALK | READ_CONTROL, CREATE, DIR_ONLY, sd.as_ptr() as _) {
        Ok(_) => Ok(()),
        Err(COLLISION) => {
            let h = d.child(name, WALK | READ_CONTROL, OPEN, 0).map_err(why)?;
            let a = h.about()?;
            // On a drive without owners anyone can change anything. Things from there only ever go back to there, so that gains nobody anything.
            if a.link() || !a.dir() || h.keeps_owners() && !h.only(owners, CHANGE)? { return Err(No::NotOurs); }
            Ok(())
        }
        Err(s) => Err(why(s)),
    }
}
fn sd_of(s: &str) -> Res<Vec<u64>> {
    unsafe {
        let (mut p, mut n) = (null_mut(), 0);
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(wz(s).as_ptr(), 1, &mut p, &mut n) == 0 { return Err(last()); }
        let mut v = vec![0u64; (n as usize).div_ceil(8)];
        std::ptr::copy_nonoverlapping(p as *const u8, v.as_mut_ptr() as *mut u8, n as usize);
        LocalFree(p);
        Ok(v)
    }
}

/// Deletes for good. The only place that does, and only for things inside the box: `name` in the opened folder `dir`,
/// and `dir` has to be where the caller says the box is. Links go themselves, never what they point to.
pub fn erase(dir: &Open, boxed: &[u16], name: &[u16]) -> Res<()> {
    if up(&dir.real()?) != up(bare(boxed)) { return Err(No::Elsewhere); }
    // A virus scanner may still hold something we deleted a moment ago, so its folder isn't empty yet.
    for _ in 0..40 {
        match erase_in(dir, name) { Err(No::Failed(e)) if e.ends_with(NOT_EMPTY) => std::thread::sleep(std::time::Duration::from_millis(25)), r => return r }
    }
    erase_in(dir, name)
}
fn erase_in(dir: &Open, name: &[u16]) -> Res<()> {
    let h = match dir.child(name, DELETE | FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES, OPEN, 0) { Err(s) if NOT_FOUND.contains(&s) => return Ok(()), h => h.map_err(why)? };
    let a = h.about()?;
    if a.dir() && !a.link() {
        for (n, ..) in dir.child(name, FILE_LIST_DIRECTORY | WALK, OPEN, DIR_ONLY).map_err(why)?.list()? { erase_in(&dir.child(name, WALK, OPEN, DIR_ONLY).map_err(why)?, &n)?; }
    }
    cut::here();
    let mut io = Iosb::default();
    // Right away, also when it's read-only.
    let flags = 0x1u32 | 0x2 | 0x10;
    let mut s = unsafe { NtSetInformationFile(h.0, &mut io, &flags as *const _ as _, 4, 64) };
    if s < 0 && s != DENIED && s != SHARING {
        // Drives that don't know that (FAT, exFAT).
        let mut b: FILE_BASIC_INFO = unsafe { std::mem::zeroed() };
        b.FileAttributes = FILE_ATTRIBUTE_NORMAL;
        unsafe { SetFileInformationByHandle(h.0, FileBasicInfo, &b as *const _ as _, size_of::<FILE_BASIC_INFO>() as u32); }
        s = unsafe { NtSetInformationFile(h.0, &mut io, &1u8 as *const _ as _, 1, 13) };
    }
    if s >= 0 { Ok(()) } else { Err(why(s)) }
}
