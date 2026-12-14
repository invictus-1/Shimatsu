// SPDX-License-Identifier: GPL-3.0-only

//! A made-up PC for tests, in one small folder: that folder stands for the drive "C:", with its own clock, tasks and
//! times of Windows' list. Only for the thread that sets it; nothing of it is in the program itself.
use super::rules::{Came, Thing};
use shimatsu_core::names::*;
use std::{cell::RefCell, collections::HashMap, path::PathBuf};

#[derive(Default, Clone)]
pub struct Stage { pub room: String, pub now: u64, pub tasks: Vec<(String, String)>, /// By the entry's full name in small letters.
    pub entries: HashMap<String, u64> }
thread_local! { static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) }; }
pub fn set(s: Option<Stage>) { STAGE.with(|x| *x.borrow_mut() = s); }
fn get<T>(f: impl FnOnce(&Stage) -> T) -> Option<T> { STAGE.with(|x| x.borrow().as_ref().map(f)) }

pub fn now() -> Option<u64> { get(|s| s.now) }
pub fn tasks() -> Option<Vec<(String, String)>> { get(|s| s.tasks.clone()) }
pub fn leads(l: &str) -> Option<Option<String>> { get(|_| std::fs::read_to_string(l).ok().and_then(|t| t.strip_prefix("LNK:").map(String::from))) }
pub fn entry_time(p: &crate::Program) -> Option<Option<u64>> { get(|s| p.keys.iter().filter_map(|k| s.entries.get(&show(k).to_lowercase()).copied()).min()) }
pub const PLACES: [(&str, usize); 13] = [("Program Files", 99), ("Program Files (x86)", 99), ("ProgramData", 99), (r"Users\Mika\AppData\Roaming", 99), (r"Users\Mika\AppData\Local", 99), (r"Users\Mika\AppData\LocalLow", 99),
    (r"Users\Mika", 0), (r"Users\Mika\Documents", 4), (r"Users\Mika\Desktop", 4), (r"Users\Mika\Saved Games", 4), (r"Users\Public", 4), (r"Windows\Fonts", 0), ("", 1)];
pub fn places() -> Option<Vec<(PathBuf, usize)>> { get(|s| PLACES.iter().map(|(p, n)| (PathBuf::from(format!("{}\\{p}", s.room)), *n)).collect()) }
pub fn env(n: &str) -> Option<Option<Name>> {
    get(|s| Some(up(&w(&format!("{}\\{}", s.room, match n { "TEMP" => r"Users\Mika\AppData\Local\Temp", "APPDATA" => r"Users\Mika\AppData\Roaming", "LOCALAPPDATA" => r"Users\Mika\AppData\Local", "USERPROFILE" => r"Users\Mika", _ => return None })))))
}
/// With "C:" instead of the small folder.
pub fn shown(p: &str) -> String {
    get(|s| {
        let (low, room) = (p.to_lowercase(), s.room.to_lowercase());
        if low.len() != p.len() { return p.to_string(); }
        let (mut o, mut at) = (String::new(), 0);
        for (i, _) in low.match_indices(&room) { o += &p[at..i]; o += if low == p { "c:" } else { "C:" }; at = i + room.len(); }
        o + &p[at..]
    }).unwrap_or_else(|| p.to_string())
}
pub fn as_if(things: &[Thing], came: &[Came], places: &[String]) -> (Vec<Thing>, Vec<Came>, Vec<String>) {
    (things.iter().map(|t| Thing { path: shown(&t.path), text: shown(&t.text), ..t.clone() }).collect(),
     came.iter().map(|c| Came { homes: c.homes.iter().map(|h| shown(h)).collect(), ..c.clone() }).collect(),
     places.iter().map(|p| shown(p).trim_end_matches('\\').to_string()).collect())
}
