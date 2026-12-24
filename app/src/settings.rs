// SPDX-License-Identifier: GPL-3.0-only

//! The settings file, read and written so that neither a scanner nor a power cut can lose it.
use std::{fs, io::{self, Write}, path::Path, time::Duration};

/// What's in it. Nothing if there's no such file. None if there is one and it can't be read, which isn't the same at all.
pub fn read(f: &Path) -> Option<String> {
    for _ in 0..10 {
        match fs::read(f) {
            Ok(b) => return Some(String::from_utf8_lossy(&b).into_owned()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Some(String::new()),
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    None
}
/// Whole, or not at all: beside it, then in its place.
pub fn write(f: &Path, text: &str) -> io::Result<()> {
    if let Some(d) = f.parent() { let _ = fs::create_dir_all(d); }
    let new = f.with_file_name(format!("{}.new", f.file_name().unwrap_or_default().to_string_lossy()));
    let put = || { let mut o = fs::File::create(&new)?; o.write_all(text.as_bytes())?; o.sync_all() };
    let mut done = put();
    if done.is_ok() {
        for n in 0..10 {
            if n > 0 { std::thread::sleep(Duration::from_millis(50)); }
            done = fs::rename(&new, f);
            if done.is_ok() { return done; }
        }
    }
    let _ = fs::remove_file(&new);
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    fn temp(n: &str) -> std::path::PathBuf { let d = std::env::temp_dir().join(format!("shimatsu settings {n} {}", std::process::id())); let _ = fs::remove_dir_all(&d); d }

    /// A scanner or a backup holds the file while Shimatsu starts.
    #[test]
    fn a_file_that_can_not_be_read_is_not_no_file() {
        let d = temp("held");
        let f = d.join("settings.txt");
        assert_eq!(read(&f).as_deref(), Some(""), "a first start");
        write(&f, "theme=susuharai\n").unwrap();
        let held = fs::File::open(&f).unwrap();
        held.lock().unwrap();
        assert_eq!(read(&f), None);
        // Let go of a moment later, it's read all the same.
        std::thread::scope(|s| { s.spawn(move || { std::thread::sleep(Duration::from_millis(120)); drop(held); }); assert_eq!(read(&f).as_deref(), Some("theme=susuharai\n")); });
        fs::write(&f, b"theme=susuharai\nnote=\xFF\n").unwrap();
        assert!(read(&f).is_some_and(|s| s.starts_with("theme=susuharai")), "one bad letter doesn't lose the rest");
        fs::remove_dir_all(d).unwrap();
    }
    /// The PC goes off in the middle of saving: what was there before is never half gone.
    #[test]
    fn the_old_settings_are_whole_until_the_new_ones_are() {
        let d = temp("whole");
        let f = d.join("settings.txt");
        write(&f, "old").unwrap();
        let mut before = fs::File::open(&f).unwrap();
        // Left by a save that was cut off.
        fs::write(d.join("settings.txt.new"), "ne").unwrap();
        write(&f, "new").unwrap();
        let mut s = String::new();
        before.read_to_string(&mut s).unwrap();
        assert_eq!(s, "old", "written beside it, not over it");
        assert_eq!(fs::read_to_string(&f).unwrap(), "new");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1);
        fs::remove_dir_all(d).unwrap();
    }
}
