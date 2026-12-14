// SPDX-License-Identifier: GPL-3.0-only

//! The registry through Windows' lowest door (ntdll). The usual functions can't see every name,
//! and lose details an exact undo needs.
use crate::{cut, files::{take, why}, names::*, No, Res};
use std::{ffi::c_void, io, ptr::{null, null_mut}};
use windows_sys::Win32::{Foundation::*, Security::{Authorization::*, *}, System::Threading::*};

#[repr(C)] struct Ustr { len: u16, max: u16, buf: *const u16 }
#[repr(C)] struct Oa { len: u32, root: isize, name: *const Ustr, attrs: u32, sd: *const c_void, qos: *const c_void }

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtOpenKeyEx(h: *mut isize, access: u32, oa: *const Oa, options: u32) -> i32;
    fn NtCreateKey(h: *mut isize, access: u32, oa: *const Oa, title: u32, class: *const Ustr, options: u32, disp: *mut u32) -> i32;
    fn NtDeleteKey(h: isize) -> i32;
    fn NtDeleteValueKey(h: isize, name: *const Ustr) -> i32;
    fn NtFlushKey(h: isize) -> i32;
    fn NtSetValueKey(h: isize, name: *const Ustr, title: u32, kind: u32, data: *const c_void, len: u32) -> i32;
    fn NtEnumerateKey(h: isize, i: u32, class: u32, out: *mut c_void, len: u32, need: *mut u32) -> i32;
    fn NtEnumerateValueKey(h: isize, i: u32, class: u32, out: *mut c_void, len: u32, need: *mut u32) -> i32;
    fn NtQueryKey(h: isize, class: u32, out: *mut c_void, len: u32, need: *mut u32) -> i32;
    fn NtQuerySecurityObject(h: isize, info: u32, out: *mut c_void, len: u32, need: *mut u32) -> i32;
    fn NtSetSecurityObject(h: isize, info: u32, sd: *const c_void) -> i32;
    fn NtClose(h: isize) -> i32;
}

const INSENSITIVE: u32 = 0x40;
const OPENLINK: u32 = 0x100;
const NO_MORE: i32 = 0x8000001Au32 as i32;
const ACCESS_SACL: u32 = 0x0100_0000;

pub const VOLATILE: u32 = 1;
pub const LINK: u32 = 2;
pub const BACKUP: u32 = 4;

fn ok(s: i32) -> Res<()> { if s >= 0 { Ok(()) } else { Err(why(s)) } }

pub struct Key(isize);
impl Drop for Key { fn drop(&mut self) { unsafe { NtClose(self.0); } } }

#[derive(Clone, Copy)]
pub struct Rights { pub admin: bool }

fn with<T>(root: isize, name: &[u16], f: impl FnOnce(&Oa) -> T) -> T {
    let u = Ustr { len: (name.len() * 2) as u16, max: (name.len() * 2) as u16, buf: name.as_ptr() };
    // Links are opened themselves, never what they point to.
    let oa = Oa { len: size_of::<Oa>() as u32, root, name: &u, attrs: INSENSITIVE | OPENLINK, sd: null(), qos: null() };
    f(&oa)
}

impl Key {
    pub fn open(parent: Option<&Key>, name: &[u16], r: Rights, write: bool) -> Res<Key> {
        let mut h = 0;
        let mut access = 0x20019u32; // read
        if write { access |= 0x2_0006 | 0x1_0000 | 0xC_0000; } // set value, create, delete, write DACL and owner
        if r.admin { access |= ACCESS_SACL; }
        let opt = 8 | if r.admin { BACKUP } else { 0 };
        with(parent.map_or(0, |k| k.0), name, |oa| ok(unsafe { NtOpenKeyEx(&mut h, access, oa, opt) }))?;
        Ok(Key(h))
    }
    pub fn create(parent: Option<&Key>, name: &[u16], class: &[u16], flags: u32, r: Rights) -> Res<(Key, bool)> {
        let (mut h, mut d) = (0, 0);
        let c = Ustr { len: (class.len() * 2) as u16, max: (class.len() * 2) as u16, buf: class.as_ptr() };
        let mut access = 0xF_003Fu32;
        if r.admin { access |= ACCESS_SACL; }
        let opt = flags | if r.admin { BACKUP } else { 0 };
        with(parent.map_or(0, |k| k.0), name, |oa| ok(unsafe { NtCreateKey(&mut h, access, oa, 0, &c, opt, &mut d) }))?;
        Ok((Key(h), d == 1))
    }
    pub fn set(&self, name: &[u16], kind: u32, data: &[u8]) -> Res<()> {
        let u = Ustr { len: (name.len() * 2) as u16, max: (name.len() * 2) as u16, buf: name.as_ptr() };
        ok(unsafe { NtSetValueKey(self.0, &u, 0, kind, data.as_ptr() as _, data.len() as u32) })
    }
    pub fn unset(&self, name: &[u16]) -> Res<()> {
        let u = Ustr { len: (name.len() * 2) as u16, max: (name.len() * 2) as u16, buf: name.as_ptr() };
        ok(unsafe { NtDeleteValueKey(self.0, &u) })
    }
    pub fn flush(&self) -> Res<()> { ok(unsafe { NtFlushKey(self.0) }) }
    /// Where this really is, spelled the way the registry has it.
    pub fn real(&self) -> Res<Name> { let b = Self::grow(|p, n, need| unsafe { NtQueryKey(self.0, 3, p, n, need) }).map_err(why)?; let n = u32at(&b, 0) as usize; Ok(u16s(&b[4..4 + n])) }
    pub fn delete(self) -> Res<()> { ok(unsafe { NtDeleteKey(self.0) }) }
    /// When something in it last changed, in Windows' own count of time.
    pub fn written(&self) -> Res<u64> { let b = Self::grow(|p, n, need| unsafe { NtQueryKey(self.0, 0, p, n, need) }).map_err(why)?; Ok(u64::from_le_bytes(b[..8].try_into().unwrap())) }

    fn grow(mut f: impl FnMut(*mut c_void, u32, *mut u32) -> i32) -> Result<Vec<u8>, i32> {
        let mut b = vec![0u8; 1024];
        loop {
            let mut need = 0;
            let s = f(b.as_mut_ptr() as _, b.len() as u32, &mut need);
            if s >= 0 { b.truncate(need as usize); return Ok(b); }
            if need as usize > b.len() { b = vec![0; need as usize + 64]; continue; }
            return Err(s);
        }
    }
    pub fn children(&self) -> Res<Vec<Vec<u16>>> {
        let mut out = vec![];
        for i in 0.. {
            match Self::grow(|p, n, need| unsafe { NtEnumerateKey(self.0, i, 0, p, n, need) }) {
                Ok(b) => out.push(u16s(&b[16..16 + u32at(&b, 12) as usize])),
                Err(NO_MORE) => break,
                Err(s) => return Err(why(s)),
            }
        }
        Ok(out)
    }
    pub fn values(&self) -> Res<Vec<Value>> {
        let mut out = vec![];
        for i in 0.. {
            match Self::grow(|p, n, need| unsafe { NtEnumerateValueKey(self.0, i, 1, p, n, need) }) {
                Ok(b) => {
                    let (kind, off, len, nl) = (u32at(&b, 4), u32at(&b, 8) as usize, u32at(&b, 12) as usize, u32at(&b, 16) as usize);
                    out.push(Value { name: u16s(&b[20..20 + nl]), kind, data: if len == 0 { vec![] } else { b[off..off + len].to_vec() } });
                }
                Err(NO_MORE) => break,
                Err(s) => return Err(why(s)),
            }
        }
        Ok(out)
    }
    /// The keys in it, with when each last changed. Cheaper than opening every one to ask.
    pub fn children_at(&self) -> Res<Vec<(Name, u64)>> {
        let mut out = vec![];
        for i in 0.. {
            match Self::grow(|p, n, need| unsafe { NtEnumerateKey(self.0, i, 0, p, n, need) }) {
                Ok(b) => out.push((u16s(&b[16..16 + u32at(&b, 12) as usize]), u64::from_le_bytes(b[..8].try_into().unwrap()))),
                Err(NO_MORE) => break,
                Err(s) => return Err(why(s)),
            }
        }
        Ok(out)
    }
    /// The same for a whole tree: one room for all answers, and whether a key has keys in it, so it needn't be opened to see.
    pub fn each_child(&self, room: &mut Vec<u64>, mut f: impl FnMut(&[u16], u64, bool)) {
        if room.len() < 128 { room.resize(128, 0); }
        let mut i = 0;
        loop {
            let mut need = 0;
            let r = unsafe { NtEnumerateKey(self.0, i, 0, room.as_mut_ptr() as _, (room.len() * 8) as u32, &mut need) };
            if r < 0 { if need as usize > room.len() * 8 { room.resize(need as usize / 8 + 8, 0); continue; } return; }
            // Asked second and without its name, which doesn't fit: the numbers are there all the same.
            let mut full = [0u64; 8];
            let q = unsafe { NtEnumerateKey(self.0, i, 2, full.as_mut_ptr() as _, 64, &mut need) };
            let kids = if q >= 0 || q == 0x80000005u32 as i32 { full[2] >> 32 } else { 1 };
            let b = unsafe { std::slice::from_raw_parts(room.as_ptr() as *const u16, room.len() * 4) };
            let len = (b[6] as usize | (b[7] as usize) << 16) / 2;
            f(&b[8..8 + len], room[0], kids != 0);
            i += 1;
        }
    }
    /// Only the names of its values, not what they say.
    pub fn value_names(&self) -> Res<Vec<Name>> {
        let mut out = vec![];
        for i in 0.. {
            match Self::grow(|p, n, need| unsafe { NtEnumerateValueKey(self.0, i, 0, p, n, need) }) {
                Ok(b) => out.push(u16s(&b[12..12 + u32at(&b, 8) as usize])),
                Err(NO_MORE) => break,
                Err(s) => return Err(why(s)),
            }
        }
        Ok(out)
    }
    /// Class name and flags (volatile, link).
    pub fn about(&self) -> Res<(Vec<u16>, u32)> {
        let b = Self::grow(|p, n, need| unsafe { NtQueryKey(self.0, 1, p, n, need) }).map_err(why)?;
        let (off, len) = (u32at(&b, 12) as usize, u32at(&b, 16) as usize);
        let class = if len == 0 || len == u32::MAX as usize { vec![] } else { u16s(&b[off..off + len]) };
        let f = Self::grow(|p, n, need| unsafe { NtQueryKey(self.0, 5, p, n, need) }).map_err(why)?;
        Ok((class, u32at(&f, 4)))
    }
    pub fn security(&self, r: Rights) -> Res<Vec<u8>> {
        let info = 7 | if r.admin { 0x18 } else { 0 }; // 0x10: the label that keeps weak programs out
        Self::grow(|p, n, need| unsafe { NtQuerySecurityObject(self.0, info, p, n, need) }).map_err(why)
    }
    pub fn set_security(&self, sd: &[u8], r: Rights) -> Res<()> {
        let mut sd = sd.to_vec();
        // Windows drops the "inherited" marks unless it is asked to keep them.
        let mut c = u16::from_le_bytes([sd[2], sd[3]]);
        if c & 0x0400 != 0 { c |= 0x0100; }
        if c & 0x0800 != 0 { c |= 0x0200; }
        [sd[2], sd[3]] = c.to_le_bytes();
        // Only what was there: setting an audit list that never existed would leave an empty one.
        let info = if r.admin { 7 | if c & 0x0010 != 0 { 0x18 } else { 0 } } else { 4 };
        ok(unsafe { NtSetSecurityObject(self.0, info, sd.as_ptr() as _) })
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Value { pub name: Vec<u16>, pub kind: u32, pub data: Vec<u8> }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Node { pub name: Vec<u16>, pub class: Vec<u16>, pub flags: u32, pub sd: Vec<u8>, pub values: Vec<Value>, pub kids: Vec<Node> }

pub fn u16s(b: &[u8]) -> Vec<u16> { b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect() }
fn u32at(b: &[u8], i: usize) -> u32 { u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) }

/// `HKLM\Software\X` as Windows' own name for it. HKCU needs the person's SID, and its classes live apart.
pub fn native(path: &str, sid: &str) -> Option<Name> {
    let (root, rest) = path.split_once('\\')?;
    let up = rest.to_uppercase();
    let cut = |n: usize| rest.get(n..).unwrap_or("");
    Some(w(&match root {
        "HKLM" => format!(r"\REGISTRY\MACHINE\{rest}"),
        "HKCU" if up.starts_with(r"SOFTWARE\CLASSES\") => format!(r"\REGISTRY\USER\{sid}_Classes\{}", cut(17)),
        "HKCU" => format!(r"\REGISTRY\USER\{sid}\{rest}"),
        _ => return None,
    }))
}
/// The name people know, for showing and for `.reg` files.
pub fn known(path: &[u16]) -> String {
    let p = show(path);
    let cut = |a: &str| p.get(..a.len()).filter(|s| s.eq_ignore_ascii_case(a)).map(|_| p[a.len()..].to_string());
    if let Some(r) = cut(r"\REGISTRY\MACHINE\") { return format!(r"HKEY_LOCAL_MACHINE\{r}"); }
    cut(r"\REGISTRY\USER\").map_or(p.clone(), |r| format!(r"HKEY_USERS\{r}"))
}
/// Opens a key by its full name. If a link leads somewhere else, it's refused.
pub fn open_at(path: &[u16], r: Rights, write: bool) -> Res<Key> {
    let k = Key::open(None, path, r, write)?;
    if up(&k.real()?) != up(path) { return Err(No::Link); }
    Ok(k)
}
/// Could this key, or something in it, be made here? The innermost key that exists has to allow it.
pub fn may_make(path: &[u16], r: Rights) -> Res<()> {
    let mut at = path;
    loop {
        let mut h = 0;
        // Read, set value, create.
        match with(0, at, |oa| ok(unsafe { NtOpenKeyEx(&mut h, 0x2001F, oa, 8 | if r.admin { BACKUP } else { 0 }) })) {
            Ok(()) => { drop(Key(h)); return Ok(()); }
            Err(No::Denied) => return Err(No::NeedsAdmin),
            Err(No::Gone) => at = &at[..at.iter().rposition(|&c| c == b'\\' as u16).filter(|&i| i > 0).ok_or(No::Gone)?],
            Err(e) => return Err(e),
        }
    }
}
/// Opens the key something is in, and makes it if it's missing.
fn make_at(path: &[u16], r: Rights) -> Res<Key> {
    match open_at(path, r, false) { Err(No::Gone) => {} k => return k }
    let i = path.iter().rposition(|&c| c == b'\\' as u16).filter(|&i| i > 0).ok_or(No::Gone)?;
    let up = make_at(&path[..i], r)?;
    cut::here();
    Ok(Key::create(Some(&up), &path[i + 1..], &[], 0, r)?.0)
}

impl Node {
    pub fn read(parent: Option<&Key>, name: &[u16], r: Rights) -> Res<Node> {
        let k = match parent { None => open_at(name, r, false)?, p => Key::open(p, name, r, false)? };
        let (class, flags) = k.about()?;
        let mut kids = vec![];
        for c in k.children()? { kids.push(Node::read(Some(&k), &c, r)?); }
        let name = if parent.is_none() { k.real()? } else { name.to_vec() };
        Ok(Node { name, class, flags: flags & 3, sd: k.security(r)?, values: k.values()?, kids })
    }
    /// Is everything here also in `other`, exactly? Then adding `other` to this loses nothing.
    /// `half`: putting it back may have stopped in the middle. Permissions come last there, so they don't count.
    pub fn part_of(&self, other: &Node, half: bool) -> bool {
        (half || self.sd == other.sd)
            && self.values.iter().all(|v| other.values.iter().any(|o| up(&o.name) == up(&v.name) && o.kind == v.kind && o.data == v.data))
            && self.kids.iter().all(|k| other.kids.iter().any(|o| up(&o.name) == up(&k.name) && k.part_of(o, half)))
    }
    /// Puts back what is missing. What is there stays as it is, so this can be done again after it was interrupted.
    /// `name` is the full name at the top, and the own name further down.
    pub fn merge(&self, parent: Option<&Key>, r: Rights) -> Res<()> {
        let k = match parent { None => open_at(&self.name, r, true), p => Key::open(p, &self.name, r, true) };
        let k = match k {
            Err(No::Gone) => {
                cut::here();
                match parent {
                    Some(p) => Key::create(Some(p), &self.name, &self.class, self.flags & 3, r)?.0,
                    None => {
                        let i = self.name.iter().rposition(|&c| c == b'\\' as u16).ok_or(No::OddName)?;
                        Key::create(Some(&make_at(&self.name[..i], r)?), &self.name[i + 1..], &self.class, self.flags & 3, r)?.0
                    }
                }
            }
            k => k?,
        };
        let have: std::collections::HashSet<Name> = k.values()?.into_iter().map(|v| v.name).collect();
        for v in self.values.iter().filter(|v| !have.contains(&v.name)) { cut::here(); k.set(&v.name, v.kind, &v.data)?; }
        for c in &self.kids { c.merge(Some(&k), r)?; }
        cut::here();
        // Last, so strict permissions don't get in our own way.
        k.set_security(&self.sd, r)?;
        if parent.is_none() { k.flush()?; }
        Ok(())
    }
    /// Takes out again what `merge` added to `before`, when it couldn't add everything.
    pub fn unmerge(&self, before: &Node, parent: Option<&Key>, r: Rights) -> Res<()> {
        let k = match parent { None => open_at(&self.name, r, true)?, p => Key::open(p, &self.name, r, true)? };
        for v in self.values.iter().filter(|v| !before.values.iter().any(|b| up(&b.name) == up(&v.name))) { match k.unset(&v.name) { Err(No::Gone) => {} e => e? } }
        for c in &self.kids {
            match before.kids.iter().find(|b| up(&b.name) == up(&c.name)) {
                Some(b) => c.unmerge(b, Some(&k), r)?,
                None => match Node::read(Some(&k), &c.name, r) { Err(No::Gone) => {} n => n?.remove(Some(&k), r)? },
            }
        }
        k.set_security(&before.sd, r)
    }
    /// May we change and delete every key here? Asked before anything is.
    pub fn can_go(&self, parent: Option<&Key>, r: Rights) -> Res<()> {
        let k = match parent { None => open_at(&self.name, r, true)?, p => Key::open(p, &self.name, r, true)? };
        self.kids.iter().try_for_each(|c| c.can_go(Some(&k), r))
    }
    /// Deletes exactly what was saved. If something new turned up in between, the key around it can't go, and this fails.
    pub fn remove(&self, parent: Option<&Key>, r: Rights) -> Res<()> {
        let k = match parent { None => open_at(&self.name, r, true)?, p => Key::open(p, &self.name, r, true)? };
        for c in &self.kids { c.remove(Some(&k), r)?; }
        cut::here();
        // Windows only refuses to delete a key with keys in it. A value written since we saved it has to be looked for.
        if k.values()? != self.values { return Err(No::Changed); }
        k.delete()
    }
    /// Text in this key or below that says which program it starts.
    pub fn any(&self, path: &str, f: &dyn Fn(&str, &str) -> bool) -> bool {
        self.values.iter().any(|v| v.name.is_empty() && matches!(v.kind, 1 | 2) && f(path, show(&u16s(&v.data)).trim_end_matches('\0')))
            || self.kids.iter().any(|k| k.any(&format!("{path}\\{}", show(&k.name)), f))
    }
    /// Does Windows own this key or one below it?
    pub fn windows(&self) -> bool { windows_owns(&self.sd) || self.kids.iter().any(|k| k.windows()) }
    /// The first key here that only an administrator could put back exactly: someone else owns it.
    pub fn needs_admin(&self, me: &str, short: &str) -> bool {
        let s = sddl(&self.sd);
        !(s.starts_with(&format!("O:{me}")) || s.starts_with(&format!("O:{short}"))) || self.kids.iter().any(|k| k.needs_admin(me, short))
    }
    pub fn count(&self) -> (usize, usize) { self.kids.iter().fold((1, self.values.len()), |a, k| { let b = k.count(); (a.0 + b.0, a.1 + b.1) }) }

    // ---- our own file ----
    pub fn pack(&self, o: &mut Vec<u8>) {
        let mut s = |b: &[u8]| { o.extend((b.len() as u32).to_le_bytes()); o.extend(b); };
        s(&bytes(&self.name)); s(&bytes(&self.class)); s(&self.flags.to_le_bytes()); s(&self.sd);
        o.extend((self.values.len() as u32).to_le_bytes());
        for v in &self.values { for b in [&bytes(&v.name)[..], &v.kind.to_le_bytes(), &v.data] { o.extend((b.len() as u32).to_le_bytes()); o.extend(b); } }
        o.extend((self.kids.len() as u32).to_le_bytes());
        for k in &self.kids { k.pack(o); }
    }
    pub fn unpack(b: &mut &[u8]) -> io::Result<Node> {
        fn n(b: &mut &[u8]) -> io::Result<usize> { let (a, r) = b.split_at_checked(4).ok_or(io::ErrorKind::UnexpectedEof)?; *b = r; Ok(u32::from_le_bytes(a.try_into().unwrap()) as usize) }
        fn s(b: &mut &[u8]) -> io::Result<Vec<u8>> { let l = n(b)?; let (a, r) = b.split_at_checked(l).ok_or(io::ErrorKind::UnexpectedEof)?; *b = r; Ok(a.to_vec()) }
        fn d(b: &mut &[u8]) -> io::Result<u32> { Ok(u32::from_le_bytes(s(b)?.try_into().map_err(|_| io::ErrorKind::InvalidData)?)) }
        let (name, class, flags, sd) = (u16s(&s(b)?), u16s(&s(b)?), d(b)?, s(b)?);
        let mut values = vec![];
        for _ in 0..n(b)? { values.push(Value { name: u16s(&s(b)?), kind: d(b)?, data: s(b)? }); }
        let mut kids = vec![];
        for _ in 0..n(b)? { kids.push(Node::unpack(b)?); }
        Ok(Node { name, class, flags, sd, values, kids })
    }

    /// The same as a normal .reg file. Returns what such a file can't hold.
    pub fn reg_file(&self, path: &str, o: &mut String, lost: &mut Vec<String>) {
        if self.flags & LINK != 0 { lost.push(format!("{path}: a link")); return; }
        // A line break in a name would start a new line here, and could pretend to be another entry.
        if path.contains(char::is_control) { lost.push(format!("{path}: a hidden name")); return; }
        o.push_str(&format!("\r\n[{path}]\r\n"));
        for v in &self.values {
            let Ok(name) = String::from_utf16(&v.name) else { lost.push(format!("{path}: a broken value name")); continue };
            if name.contains(char::is_control) { lost.push(format!("{path}: a hidden value name")); continue; }
            let name = if name.is_empty() { "@".into() } else { format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\"")) };
            let hex: Vec<String> = v.data.iter().map(|b| format!("{b:02x}")).collect();
            o.push_str(&format!("{name}=hex({:x}):{}\r\n", v.kind, hex.join(",")));
        }
        for k in &self.kids {
            let Ok(name) = String::from_utf16(&k.name) else { lost.push(format!("{path}: a broken key name")); continue };
            k.reg_file(&format!("{path}\\{name}"), o, lost);
        }
    }
    /// Every detail as text, to compare before and after.
    pub fn print(&self, path: &str, o: &mut Vec<String>) {
        let esc = |n: &[u16]| n.iter().map(|&c| if (32..127).contains(&c) { (c as u8 as char).to_string() } else { format!("\\u{c:04x}") }).collect::<String>();
        let p = format!("{path}\\{}", esc(&self.name));
        o.push(format!("KEY {p} class={} flags={} sd={}", esc(&self.class), self.flags, sddl(&self.sd)));
        for v in &self.values { o.push(format!("VAL {p} | {} | {:x} | {} bytes {:016x}", esc(&v.name), v.kind, v.data.len(), fnv(&v.data))); }
        for k in &self.kids { k.print(&p, o); }
    }
}
pub fn bytes(w: &[u16]) -> Vec<u8> { w.iter().flat_map(|c| c.to_le_bytes()).collect() }
pub fn fnv(b: &[u8]) -> u64 { b.iter().fold(0xcbf29ce484222325, |h, &c| (h ^ c as u64).wrapping_mul(0x100000001b3)) }

pub fn sddl(sd: &[u8]) -> String {
    unsafe {
        let mut p = null_mut();
        if ConvertSecurityDescriptorToStringSecurityDescriptorW(sd.as_ptr() as _, 1, 0x1F, &mut p, null_mut()) == 0 { return "?".into(); }
        take(p)
    }
}
pub fn from_sddl(s: &str) -> Vec<u8> {
    unsafe {
        let (mut p, mut n) = (null_mut(), 0);
        let w = wz(s);
        assert!(ConvertStringSecurityDescriptorToSecurityDescriptorW(w.as_ptr(), 1, &mut p, &mut n) != 0, "sddl");
        let v = std::slice::from_raw_parts(p as *const u8, n as usize).to_vec();
        LocalFree(p as _);
        v
    }
}
pub fn my_sid() -> String {
    unsafe {
        let mut t = null_mut();
        assert!(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t) != 0);
        let (mut b, mut n) = ([0u64; 32], 0);
        assert!(GetTokenInformation(t, TokenUser, b.as_mut_ptr() as _, 256, &mut n) != 0);
        CloseHandle(t);
        let mut p = null_mut();
        ConvertSidToStringSidW((*(b.as_ptr() as *const TOKEN_USER)).User.Sid, &mut p);
        take(p)
    }
}
pub fn is_admin() -> bool {
    unsafe {
        let mut t = null_mut();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t);
        let (mut e, mut n) = (0u32, 0);
        GetTokenInformation(t, TokenElevation, &mut e as *mut _ as _, 4, &mut n);
        CloseHandle(t);
        e != 0
    }
}
/// Was this started with "Run as administrator", on a PC where Windows asks before it gives those rights? Then anything
/// the account's own programs left for us to read would get those rights too.
pub fn raised() -> bool {
    unsafe {
        let mut t = null_mut();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t);
        let (mut e, mut n) = (0i32, 0);
        GetTokenInformation(t, TokenElevationType, &mut e as *mut _ as _, 4, &mut n);
        CloseHandle(t);
        e == TokenElevationTypeFull
    }
}
/// Lets an administrator read and write every key, whatever its permissions say.
pub fn take_privileges() {
    unsafe {
        let mut t = null_mut();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_ADJUST_PRIVILEGES, &mut t);
        for p in ["SeBackupPrivilege", "SeRestorePrivilege", "SeSecurityPrivilege", "SeTakeOwnershipPrivilege"] {
            let mut tp: TOKEN_PRIVILEGES = std::mem::zeroed();
            tp.PrivilegeCount = 1;
            tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
            LookupPrivilegeValueW(null(), wz(p).as_ptr(), &mut tp.Privileges[0].Luid);
            AdjustTokenPrivileges(t, 0, &tp, 0, null_mut(), null_mut());
        }
        CloseHandle(t);
    }
}

/// Does this belong to "TrustedInstaller"? Windows marks its own parts with that owner, installers of programs don't.
pub fn windows_owns(sd: &[u8]) -> bool {
    const SID: [u32; 7] = [0x0000_0601, 0x0500_0000, 80, 956008885, 3418522649, 1831038044, 1853292631];
    let Some(at) = sd.get(4..8).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize) else { return false };
    let Some(b) = sd.get(at..at + 32) else { return false };
    at != 0 && b[..28].chunks(4).zip(SID).all(|(b, s)| b == s.to_le_bytes()) && b[28..] == 2271478464u32.to_le_bytes()
}
