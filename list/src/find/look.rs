// SPDX-License-Identifier: GPL-3.0-only

//! What is inside a folder: what kind of files, how much, since when, and whether it names the program's folder.
use super::who::Who;
use crate::{classic::day, disk, Day};
use std::{os::windows::fs::MetadataExt, path::{Path, PathBuf}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cat { Program, Settings, Cache, Logs, Personal, Other }

/// What a file is, by its name and the folder it's in. `strict`: in your own folders, only clear settings count as settings.
pub fn cat(rel: &str, strict: bool) -> Cat {
    let low = rel.to_lowercase().replace('/', "\\");
    let name = low.rsplit('\\').next().unwrap_or("");
    let dirs: Vec<&str> = low.split('\\').collect();
    let dirs = &dirs[..dirs.len() - 1];
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    let indir = |w: &[&str]| dirs.iter().any(|d| w.iter().any(|x| d.contains(x)));
    const PERSONAL: &[&str] = &["doc", "docx", "xls", "xlsx", "ppt", "pptx", "pdf", "odt", "ods", "odp", "rtf", "txt", "md", "jpg", "jpeg", "png", "gif", "bmp", "psd", "tif", "tiff", "heic", "webp", "raw", "cr2", "nef", "svg", "mp3", "wav", "flac", "m4a", "ogg", "aac", "mp4", "mkv", "mov", "avi", "wmv", "sav", "save", "zip", "7z", "rar", "epub", "csv", "kra", "xcf", "blend", "ai", "indd"];
    let settings_named = ["setting", "config", "pref", "option"].iter().any(|w| stem.contains(w));
    if strict {
        return if ["ini", "cfg", "conf", "config", "settings", "prefs", "plist"].contains(&ext) || ["json", "xml", "yaml", "yml", "toml"].contains(&ext) && settings_named { Cat::Settings } else { Cat::Personal };
    }
    let program = ["exe", "dll", "sys", "ocx", "msi", "cab", "pak", "node", "asar", "jar", "pyd", "drv", "cpl", "msix", "appx"].contains(&ext);
    // Progress in a game, a wallet, a profile you made: yours, whatever the file's ending says. Asked before the endings.
    const MINE: &[&str] = &["profile", "profiles", "world", "worlds", "character", "characters", "wallet", "wallets", "keystore", "backup", "backups", "progress", "slots", "projects", "project", "documents", "notes", "vault", "vaults"];
    let made = |w: &str| w.contains("save") && !w.contains("saver") || w.contains("wallet") || MINE.iter().any(|m| w == *m);
    let slot = |w: &str| ["world", "character", "profile", "slot", "progress", "checkpoint"].iter().any(|m| w.strip_prefix(m).is_some_and(|r| r.is_empty() || r.starts_with(|c: char| !c.is_alphabetic())));
    if !program && (dirs.iter().any(|d| made(d)) || made(stem) || slot(stem)) { return Cat::Personal; }
    // A browser's or mail program's profile: bookmarks, history, saved passwords, mail. Yours, whatever the program.
    const PROFILE: &[&str] = &["places.sqlite", "logins.json", "key4.db", "key3.db", "cookies.sqlite", "formhistory.sqlite", "favicons.sqlite", "login data", "web data", "bookmarks", "bookmarks.bak", "history", "global-messages-db.sqlite", "abook.sqlite", "history.mab", "abook.mab"];
    if PROFILE.contains(&name) || ext == "msf" || ext == "eml" || ext == "mbox" || ext == "pst" || ext == "ost" { return Cat::Personal; }
    if program { return Cat::Program; }
    if ["log", "dmp", "mdmp", "etl", "evtx", "trace"].contains(&ext) || indir(&["log", "crash", "dump", "report"]) && ["txt", "json", "xml", ""].contains(&ext) { return Cat::Logs; }
    if ["tmp", "temp", "cache", "bak", "old", "part", "crdownload"].contains(&ext) || indir(&["cache", "temp", "tmp", "gpucache", "shadercache", "blob_storage", "code cache", "thumbnails"]) { return Cat::Cache; }
    if ["ini", "cfg", "conf", "config", "json", "xml", "yaml", "yml", "toml", "settings", "prefs", "plist", "reg", "properties", "lock", "lic"].contains(&ext) || settings_named { return Cat::Settings; }
    // What a browser inside a program keeps for itself.
    if ["local state", "preferences", "secure preferences", "network persistent state", "transportsecurity", "trust tokens", "trust tokens-journal", "cookies", "cookies-journal", "quotamanager", "quotamanager-journal", "sharedstorage", "sharedstorage-wal", "dips", "dips-wal", "lockfile"].contains(&name) { return Cat::Settings; }
    // "dat", "db" and the like can be anything, also the only copy of something you made. They stay "other".
    // Pictures, music and text come with many programs. They look like yours only in a folder for things you made.
    if ["doc", "docx", "xls", "xlsx", "ppt", "pptx", "pdf", "odt", "ods", "odp", "rtf", "psd", "kra", "xcf", "blend", "sav", "save", "epub", "indd"].contains(&ext)
        || PERSONAL.contains(&ext) && indir(&["save", "project", "document", "export", "backup", "screenshot", "drawing", "draft", "my "]) { return Cat::Personal; }
    Cat::Other
}

#[derive(Clone, Debug, Default)]
pub struct Look {
    pub bytes: u64,
    pub files: u64,
    pub made: Option<Day>,
    pub newest: Option<Day>,
    /// Bytes of each kind, in the order of `Cat`.
    pub by: [u64; 6],
    /// Files of each kind.
    pub count: [u64; 6],
    /// A file inside names the program's folder.
    pub mentions: bool,
    /// Some contents could not be classified. Never offer the whole tree automatically.
    pub incomplete: bool,
    /// Every file, with its kind, its size and whether it names the program's folder itself, if it was asked for (`strict`). At most a few thousand.
    pub list: Vec<(PathBuf, Cat, u64, bool)>,
}

fn is_text(name: &str) -> bool { ["ini", "cfg", "conf", "config", "json", "xml", "yaml", "yml", "toml", "txt", "log", "settings", "prefs", "properties", "reg", "vdf", "lnk"].iter().any(|e| name.ends_with(&format!(".{e}"))) }
/// Text in a file, as UTF-16 or UTF-8, in capitals.
fn read(p: &Path) -> Option<String> {
    let b = std::fs::read(p).ok()?;
    let wide = b.len() >= 2 && (b.starts_with(&[0xFF, 0xFE]) || b.iter().skip(1).step_by(2).take(64).filter(|&&c| c == 0).count() > 16);
    let s = if wide { String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()) } else { String::from_utf8_lossy(&b).into_owned() };
    Some(s.to_uppercase())
}

/// A folder, or one file. `who` is asked whether files inside name its folder. Links aren't followed.
pub fn look(path: &[u16], who: &Who, strict: bool) -> Option<Look> {
    let top = disk::long(&shimatsu_core::names::show(path)).ok()?;
    let top = PathBuf::from(String::from_utf16_lossy(&top[..top.len() - 1]));
    let m = std::fs::symlink_metadata(&top).ok()?;
    let mut l = Look { made: day(m.creation_time()), ..Default::default() };
    let mut read_some = 0;
    let mut one = |p: &Path, rel: &str, m: &std::fs::Metadata, l: &mut Look| {
        let c = cat(rel, strict);
        l.bytes += m.len();
        l.files += 1;
        l.by[c as usize] += m.len();
        l.count[c as usize] += 1;
        l.newest = l.newest.max(day(m.last_write_time()));
        let mut names = false;
        if (strict || !l.mentions) && read_some < 300 && m.len() < 256 * 1024 && is_text(&rel.to_lowercase()) {
            read_some += 1;
            let text = if rel.to_lowercase().ends_with(".lnk") { crate::used::leads(&p.to_string_lossy()).map(|t| t.to_uppercase()) } else { read(p) };
            names = text.is_some_and(|t| who.depth(&t) > 0);
            l.mentions |= names;
        }
        if strict && l.list.len() < 5000 { l.list.push((p.to_path_buf(), c, m.len(), names)); }
    };
    if m.file_attributes() & 0x400 != 0 { return None; }
    if m.is_file() { one(&top, &top.file_name()?.to_string_lossy(), &m, &mut l); return Some(l); }
    if !m.is_dir() || m.file_type().is_symlink() { return None; }
    let mut todo = vec![(top.clone(), String::new())];
    let mut seen = 0;
    while let Some((d, rel)) = todo.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { l.incomplete = true; continue };
        for entry in rd {
            let Ok(e) = entry else { l.incomplete = true; continue };
            seen += 1;
            if seen > 200_000 { l.incomplete = true; return Some(l); }
            let Ok(m) = e.metadata() else { l.incomplete = true; continue };
            let r = if rel.is_empty() { e.file_name().to_string_lossy().into_owned() } else { format!("{rel}\\{}", e.file_name().to_string_lossy()) };
            if m.file_attributes() & 0x400 != 0 { l.incomplete = true; continue; }
            if m.is_dir() { todo.push((e.path(), r)); } else { one(&e.path(), &r, &m, &mut l); }
        }
    }
    Some(l)
}
