// SPDX-License-Identifier: GPL-3.0-only

//! Looking at files by name, without waking up a network or following a link out of a folder.
use shimatsu_core::names::*;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{Foundation::*, Storage::FileSystem::*};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Where {
    There,
    Missing,
    Unplugged,
    /// On a network, or not a place we can ask about.
    Elsewhere,
}

/// `\\?\C:\...` for a plain name on one of this PC's own drives, with the zero at the end.
pub fn long(p: &str) -> Result<Name, Where> {
    let b = p.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || &b[1..3] != b":\\" || p.contains('\0') { return Err(Where::Elsewhere); }
    match unsafe { GetDriveTypeW(wz(&p[..3]).as_ptr()) } { 0 | 1 => return Err(Where::Unplugged), 4 => return Err(Where::Elsewhere), _ => {} }
    // Takes out "..", double signs and dots at the end, like Windows does.
    let z = wz(p);
    let mut f = vec![0u16; z.len() + 300];
    let n = unsafe { GetFullPathNameW(z.as_ptr(), f.len() as u32, f.as_mut_ptr(), null_mut()) } as usize;
    // "C:\App\nul" isn't a file at all.
    if n == 0 || n >= f.len() || f[1] != b':' as u16 { return Err(Where::Elsewhere); }
    let mut v = w(r"\\?\");
    v.extend(&f[..n]);
    v.push(0);
    Ok(v)
}
fn marks(p: &str) -> Result<u32, Where> {
    let z = long(p)?;
    let a = unsafe { GetFileAttributesW(z.as_ptr()) };
    if a != INVALID_FILE_ATTRIBUTES { return Ok(a); }
    Err(match unsafe { GetLastError() } {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND | ERROR_INVALID_NAME | ERROR_DIRECTORY | ERROR_FILENAME_EXCED_RANGE => Where::Missing,
        ERROR_NOT_READY => Where::Unplugged,
        // We may not look, so it isn't missing.
        _ => Where::There,
    })
}
pub fn file(p: &str) -> Where { match marks(p) { Ok(a) if a & FILE_ATTRIBUTE_DIRECTORY != 0 => Where::Missing, Ok(_) => Where::There, Err(w) => w } }
pub fn folder(p: &str) -> Where { match marks(p) { Ok(a) if a & FILE_ATTRIBUTE_DIRECTORY == 0 => Where::Missing, Ok(_) => Where::There, Err(w) => w } }

pub struct Thing { pub name: Name, pub dir: bool, pub link: bool, pub id: i64, pub takes: u64 }
/// An opened folder, and whether files on its drive can have more than one name.
pub struct Dir(HANDLE, pub bool);
impl Drop for Dir { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }
impl Dir {
    /// `p` as `long` gives it. Only the first folder may be a link: the program said it lives there.
    pub fn open(p: &[u16], first: bool) -> Option<Dir> {
        assert!(p.last() == Some(&0));
        let flags = FILE_FLAG_BACKUP_SEMANTICS | if first { 0 } else { FILE_FLAG_OPEN_REPARSE_POINT };
        let h = unsafe { CreateFileW(p.as_ptr(), FILE_LIST_DIRECTORY, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, null(), OPEN_EXISTING, flags, null_mut()) };
        if h == INVALID_HANDLE_VALUE { return None; }
        let mut f = 0;
        unsafe { GetVolumeInformationByHandleW(h, null_mut(), 0, null_mut(), null_mut(), &mut f, null_mut(), 0); }
        Some(Dir(h, f & 0x0040_0000 != 0))
    }
    /// What's in it. `None` if Windows stopped halfway.
    pub fn list(&self, buf: &mut Vec<u64>) -> Option<Vec<Thing>> {
        buf.resize(8192, 0);
        let mut out = vec![];
        loop {
            if unsafe { GetFileInformationByHandleEx(self.0, FileIdBothDirectoryInfo, buf.as_mut_ptr() as _, (buf.len() * 8) as u32) } == 0 {
                return (unsafe { GetLastError() } == ERROR_NO_MORE_FILES).then_some(out);
            }
            let mut at = buf.as_ptr() as *const u8;
            loop {
                let e = at as *const FILE_ID_BOTH_DIR_INFO;
                let (attrs, ea, next) = unsafe { ((*e).FileAttributes, (*e).EaSize, (*e).NextEntryOffset) };
                let name = unsafe { std::slice::from_raw_parts(&raw const (*e).FileName as *const u16, (*e).FileNameLength as usize / 2) }.to_vec();
                // For a link, Windows puts its kind where the size of the extras would be.
                let link = attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 && ea & 0x2000_0000 != 0;
                if name != [46] && name != [46, 46] { out.push(Thing { dir: attrs & FILE_ATTRIBUTE_DIRECTORY != 0, link, id: unsafe { (*e).FileId }, takes: unsafe { (*e).AllocationSize }.max(0) as u64, name }); }
                if next == 0 { break; }
                at = unsafe { at.add(next as usize) };
            }
        }
    }
}
