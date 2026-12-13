// SPDX-License-Identifier: GPL-3.0-only

//! Names the way Windows stores them: 16-bit pieces that don't have to be valid text. Compared the way Windows compares.
use crate::{No, Res};

pub type Name = Vec<u16>;

#[link(name = "ntdll")]
unsafe extern "system" { fn RtlUpcaseUnicodeChar(c: u16) -> u16; }

pub fn w(s: &str) -> Name { s.encode_utf16().collect() }
pub fn wz(s: &str) -> Name { s.encode_utf16().chain([0]).collect() }
pub fn show(n: &[u16]) -> String { String::from_utf16_lossy(n) }
/// Windows' own capitals, so no letter counts as the same here that isn't the same there.
pub fn up(n: &[u16]) -> Name { n.iter().map(|&c| unsafe { RtlUpcaseUnicodeChar(c) }).collect() }

/// `C:\A\B` in pieces. Anything that could mean something else than it says is refused.
pub fn split(path: &[u16]) -> Res<Vec<&[u16]>> {
    let mut p: Vec<&[u16]> = path.split(|&c| c == b'\\' as u16).collect();
    if p.len() == 2 && p[1].is_empty() { p.pop(); }
    let drive = p[0].len() == 2 && p[0][1] == b':' as u16 && u8::try_from(p[0][0]).is_ok_and(|c| c.is_ascii_alphabetic());
    let odd = |n: &&[u16]| n.is_empty() || n.len() > 255 || n.iter().any(|&c| c < 32 || [b'/', b':', b'*', b'?', b'"', b'<', b'>', b'|'].iter().any(|&b| c == b as u16)) || [b'.' as u16, b' ' as u16].contains(n.last().unwrap());
    if !drive || p[1..].iter().any(odd) { return Err(No::OddName); }
    Ok(p)
}
/// The folder something is in, and its own name.
pub fn parent(path: &[u16]) -> Res<(&[u16], &[u16])> {
    if split(path)?.len() < 2 { return Err(No::Place); }
    let i = path.iter().rposition(|&c| c == b'\\' as u16).unwrap();
    Ok((&path[..i], &path[i + 1..]))
}
pub fn join(a: &[u16], b: &[u16]) -> Name { let mut v = a.to_vec(); v.push(b'\\' as u16); v.extend(b); v }
/// Is `a` the same as `b`, or inside it? Both in capitals.
pub fn within(a: &[u16], b: &[u16]) -> bool { a.len() >= b.len() && a[..b.len()] == *b && (a.len() == b.len() || a[b.len()] == b'\\' as u16) }
