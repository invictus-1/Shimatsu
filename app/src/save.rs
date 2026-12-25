// SPDX-License-Identifier: GPL-3.0-only

//! The list of programs as a file: a table for Excel and the like, or plain text to read or print.
use crate::{demo::Prog, wide, words::{fill, tr}};
use shimatsu_list::{From, Program};
use windows_sys::Win32::{Foundation::*, Globalization::GetLocaleInfoEx, System::SystemInformation::GetLocalTime, UI::Controls::Dialogs::*};

pub fn today() -> (u16, u16, u16) { unsafe { let mut t: SYSTEMTIME = std::mem::zeroed(); GetLocalTime(&mut t); (t.wYear, t.wMonth, t.wDay) } }
fn iso(d: (u16, u16, u16)) -> String { if d.1 == 0 { String::new() } else { format!("{:04}-{:02}-{:02}", d.0, d.1, d.2) } }
/// The day of one of Windows' own counts, in this PC's time.
fn day_of(ft: Option<u64>) -> (u16, u16, u16) {
    use windows_sys::Win32::{Storage::FileSystem::FileTimeToLocalFileTime, System::Time::FileTimeToSystemTime};
    let Some(n) = ft else { return (0, 0, 0) };
    unsafe {
        let (f, mut l, mut t) = (FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 }, std::mem::zeroed(), std::mem::zeroed());
        if FileTimeToLocalFileTime(&f, &mut l) == 0 || FileTimeToSystemTime(&l, &mut t) == 0 { return (0, 0, 0); }
        (t.wYear, t.wMonth, t.wDay)
    }
}
/// What this PC puts between the columns of a table, so Excel opens it as one.
fn comma() -> char {
    let mut b = [0u16; 8];
    // LOCALE_SLIST
    let n = unsafe { GetLocaleInfoEx(std::ptr::null(), 0xC, b.as_mut_ptr(), b.len() as i32) };
    match String::from_utf16_lossy(&b[..(n - 1).max(0) as usize]).trim() { ";" => ';', _ => ',' }
}

/// `real`: what the rows are about, in real mode.
pub fn table(progs: &[Prog], real: &[Program], comma: char) -> String {
    let cell = |s: &str| {
        // A program's name is whatever its setup wrote. Excel would run one that begins like a formula.
        let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let s = if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s };
        format!("\"{}\"", s.replace('"', "\"\""))
    };
    let line = |c: &[&str]| c.iter().map(|s| cell(s)).collect::<Vec<_>>().join(&comma.to_string()) + "\r\n";
    // The mark at the front tells Excel which letters these are.
    let mut out = String::from("\u{feff}") + &line(&["Name", "Version", "Made by", "Size in KB", "Installed", "Last used", "From", "For", "Folder"]);
    for p in sorted(progs) {
        let r = p.real.and_then(|i| real.get(i));
        let from = match r.map(|r| &r.from) { Some(From::Store(..)) => "Microsoft Store", Some(From::Steam(_)) => "Steam", Some(From::Managed(m, _)) => m.label(), _ => "" };
        let kb = if p.bytes == 0 { String::new() } else { p.bytes.div_ceil(1024).to_string() };
        out += &line(&[&p.name, &p.version, &p.maker, &kb, &iso(p.day), &iso(day_of(r.and_then(|r| r.used))), from, if p.only_me { "Only me" } else { "Everyone" }, &p.folder]);
    }
    out
}
pub fn text(progs: &[Prog]) -> String {
    let (y, m, d) = today();
    let mut out = format!("\u{feff}Programs on this PC, {}\r\n{} in all\r\n\r\n", iso((y, m, d)), progs.len());
    for p in sorted(progs) {
        let s = format!("{}{}{}", p.name, if p.version.is_empty() || p.name.contains(&p.version) { String::new() } else { format!(", {}", p.version) }, if p.maker.is_empty() { String::new() } else { format!(" ({})", p.maker) });
        out.extend(s.chars().map(|c| if c.is_control() { ' ' } else { c }));
        out += "\r\n";
    }
    out
}
fn sorted(progs: &[Prog]) -> Vec<&Prog> { let mut v: Vec<&Prog> = progs.iter().collect(); v.sort_by_key(|p| p.name.to_lowercase()); v }
/// The file's words, by its ending.
pub fn words(file: &str, progs: &[Prog], real: &[Program]) -> String { if file.to_lowercase().ends_with(".txt") { text(progs) } else { table(progs, real, comma()) } }

/// Windows' own box for where it goes. It asks before it replaces a file.
pub fn pick(h: HWND) -> Option<String> {
    let mut b = vec![0u16; 4096];
    let name = wide(&fill("Programs {date}||name of a file", &[("date", &iso(today()))]));
    b[..name.len()].copy_from_slice(&name);
    let filter: Vec<u16> = format!("{}\0*.csv\0{}\0*.txt\0", tr("Table, for Excel and others (*.csv)"), tr("Text (*.txt)")).encode_utf16().chain([0]).collect();
    let (title, ending) = (wide(tr("Save the list of programs")), wide("csv"));
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = h;
        o.lpstrFilter = filter.as_ptr();
        o.lpstrFile = b.as_mut_ptr();
        o.nMaxFile = b.len() as u32;
        o.lpstrTitle = title.as_ptr();
        // Windows puts the ending of the chosen kind behind a name that has none.
        o.lpstrDefExt = ending.as_ptr();
        o.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT;
        if GetSaveFileNameW(&mut o) == 0 { return None; }
    }
    let n = b.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&b[..n]))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn one(name: &str) -> Prog { let mut p = crate::ui::App::new(1.0).progs[0].clone(); (p.name, p.version, p.maker, p.bytes, p.day) = (name.into(), "1.2".into(), "Kite; \"Sons\"".into(), 1025, (2026, 3, 9)); p }
    #[test]
    fn a_name_cant_leave_its_cell_or_run() {
        let t = table(&[one("=cmd|' /c calc'!A0"), one("b\r\nc")], &[], ';');
        let l: Vec<&str> = t.trim_end().split("\r\n").collect();
        assert_eq!(l.len(), 3);
        assert!(l[0].starts_with("\u{feff}\"Name\";\"Version\""));
        assert!(l[1].starts_with("\"'=cmd|"), "{}", l[1]);
        assert!(l[2].starts_with("\"b  c\";\"1.2\";\"Kite; \"\"Sons\"\"\";\"2\";\"2026-03-09\";\"\";"), "{}", l[2]);
    }
    #[test]
    fn text_is_one_line_each_by_name() {
        let t = text(&[one("b"), one("A 1.2")]);
        assert!(t.ends_with("2 in all\r\n\r\nA 1.2 (Kite; \"Sons\")\r\nb, 1.2 (Kite; \"Sons\")\r\n"), "{t}");
    }
    #[test]
    fn a_windows_count_becomes_a_day() { assert_eq!(day_of(None), (0, 0, 0)); assert_eq!(day_of(Some(134_100_576_000_000_000)).0, 2025); }
}
