// SPDX-License-Identifier: GPL-3.0-only

//! The line a program gave Windows to remove it: which file does it start, and is that still there?
use crate::disk::{self, Where};

#[derive(Clone, Debug, PartialEq)]
pub enum Starts {
    Nothing,
    /// The file, whether it's there, and what comes after it.
    File(String, Where, String),
    /// Windows' own installer, with the product's number.
    Msi(String),
    /// Only a name, or something that isn't on one of this PC's drives.
    Unsure,
}

pub fn read(line: &str, windows: &str) -> Starts {
    let t = line.trim();
    if t.is_empty() { return Starts::Nothing; }
    let (first, rest) = match t.strip_prefix('"') {
        Some(q) => { let (a, b) = q.split_once('"').unwrap_or((q, "")); (a.trim().to_string(), b.trim().to_string()) }
        None => unquoted(t),
    };
    let first = first.replace('/', "\\");
    let name = first.rsplit('\\').next().unwrap_or("").to_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    if name == "msiexec" { if let Some(g) = guid(&rest) { return Starts::Msi(g); } }
    if !first.contains('\\') {
        // Windows looks in its own folders for a bare name.
        let full = ["\\System32", "\\SysWOW64", ""].iter().flat_map(|d| ["", ".exe"].map(|e| format!("{windows}{d}\\{first}{e}"))).find(|f| disk::file(f) == Where::There);
        return match full { Some(f) => helper(name, f, rest), None => Starts::Unsure };
    }
    match disk::file(&first) {
        Where::Elsewhere => Starts::Unsure,
        Where::There => helper(name, first, rest),
        // Windows adds the ending itself.
        Where::Missing if disk::file(&format!("{first}.exe")) == Where::There => Starts::File(first + ".exe", Where::There, rest),
        w => Starts::File(first, w, rest),
    }
}
/// `rundll32 C:\App\remove.dll,Now`: what counts is the second file.
fn helper(name: &str, first: String, rest: String) -> Starts {
    if name == "rundll32" {
        let dll = match rest.strip_prefix('"') { Some(q) => q.split('"').next(), None => rest.split(',').next() };
        let dll = dll.unwrap_or("").trim().replace('/', "\\");
        if dll.contains('\\') { let w = disk::file(&dll); return if w == Where::Elsewhere { Starts::Unsure } else { Starts::File(dll, w, String::new()) }; }
    }
    Starts::File(first, Where::There, rest)
}
/// Without quotes, a space can be part of the name. Windows tries the short one first, and so do we.
fn unquoted(t: &str) -> (String, String) {
    let there = |f: &str| f.contains('\\') && (disk::file(f) == Where::There || disk::file(&format!("{f}.exe")) == Where::There);
    for i in t.match_indices(' ').map(|(i, _)| i).chain([t.len()]) { if there(&t[..i].trim().replace('/', "\\")) { return (t[..i].into(), t[i..].trim().into()); } }
    // Nothing there: up to the first ending that looks like a program, else the first word.
    let low = t.to_ascii_lowercase();
    let end = |e: &&str| low.match_indices(*e).map(|(i, _)| i + 4).find(|&j| low[j..].chars().next().is_none_or(|c| " /,".contains(c)));
    let i = [".exe", ".bat", ".cmd", ".com"].iter().filter_map(|e| end(&e)).min().unwrap_or_else(|| t.find(' ').unwrap_or(t.len()));
    (t[..i].into(), t[i..].trim().into())
}
/// `{6E1B7C52-0B7B-4C57-9B3B-5A1D0C000001}` somewhere in a text, in capitals.
pub fn guid(s: &str) -> Option<String> {
    s.match_indices('{').find_map(|(i, _)| {
        let g = s.get(i..i + 38)?;
        g.bytes().enumerate().all(|(i, b)| match i { 0 => b == b'{', 37 => b == b'}', 9 | 14 | 19 | 24 => b == b'-', _ => b.is_ascii_hexdigit() }).then(|| g.to_ascii_uppercase())
    })
}
/// The same number the way Windows' installer writes it in its own part of the registry.
pub fn packed(g: &str) -> String {
    let h: Vec<u8> = g.bytes().filter(|b| b.is_ascii_hexdigit()).collect();
    let (mut o, mut at) = (String::new(), 0);
    for n in [8usize, 4, 4, 2, 2, 2, 2, 2, 2, 2, 2] { o.extend(h[at..at + n].iter().rev().map(|&b| b as char)); at += n; }
    o
}
