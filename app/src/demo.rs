// SPDX-License-Identifier: GPL-3.0-only

//! Made-up programs, leftovers and history, the same as in the first drawings. Demo mode shows only these.
//! Nothing here is real, and nothing in demo mode touches the PC.

use crate::words::key;

/// Why a program is marked in the list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tag { None, Broken, Store, Steam, Shared }
impl Tag {
    pub fn words(self) -> &'static str { match self { Tag::None => "", Tag::Broken => key("Broken||a mark on a program"), Tag::Store => key("Store||a mark on a program: from the Microsoft Store"), Tag::Steam => key("Steam"), Tag::Shared => key("Others need it||a mark on a program: other programs need it") } }
}

#[derive(Clone, Debug)]
pub struct Prog {
    /// What it's known by while it goes: its name in demo mode, its place in the list otherwise.
    pub key: String,
    pub name: String,
    pub maker: String,
    pub color: u32,
    pub bytes: u64,
    /// Year, month, day.
    pub day: (u16, u16, u16),
    pub used: String,
    /// Shimatsu watched its setup.
    pub watched: bool,
    pub tag: Tag,
    pub ticked: bool,
    pub version: String,
    pub folder: String,
    /// The program itself, settings, caches, logs; and how many things run in the background.
    pub uses: [u64; 4],
    pub background: u32,
    /// Things of yours that stay, if any: how many, and how big.
    pub yours: Option<(u32, u64)>,
    /// It was installed this long ago, in days. For the "New" filter.
    pub age: u32,
    /// Its place in the real list; none in demo mode.
    pub real: Option<usize>,
    /// What it uses is known kind by kind (demo mode), not only its size.
    pub measured: bool,
    /// Installed for this account only.
    pub only_me: bool,
}

const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;

fn p(name: &str, maker: &str, color: u32, bytes: u64, day: (u16, u16, u16), used: &str, watched: bool, tag: Tag, age: u32) -> Prog {
    let rest = bytes / 20;
    Prog { key: name.into(), name: name.into(), maker: maker.into(), color, bytes, day, used: used.into(), watched, tag, ticked: false, version: "1.0".into(), folder: String::new(), uses: [bytes - rest * 2, rest / 8, rest + rest * 3 / 4, rest / 8], background: 0, yours: None, age, real: None, measured: true, only_me: tag == Tag::Store }
}

pub fn programs() -> Vec<Prog> {
    let mut v = vec![
        p("Cobalt Player", "Blue Pier", 0x1f6f8b, 412 * MB, (2026, 11, 14), "Today", true, Tag::None, 27),
        p("Fern Backup", "Fern & Co", 0x3b7d3f, 188 * MB, (2026, 9, 2), "3 days ago", true, Tag::None, 100),
        p("Harbor Chess", "Tiny Harbor", 0x7a5230, 96 * MB, (2025, 6, 21), "8 months ago", false, Tag::None, 538),
        p("Kite Browser", "Kite Project", 0xc8502b, 684 * MB, (2025, 1, 30), "Today", false, Tag::None, 680),
        p("Lantern Paint", "Mado Soft", 0xc43d57, 1_954_210_119, (2026, 12, 3), "Yesterday", true, Tag::None, 8),
        p("Maple Notes", "Maple Street", 0xa8620e, 74 * MB, (2026, 8, 8), "Today", true, Tag::None, 125),
        p("Marble Mail", "Marble", 0x5b5fa8, 231 * MB, (2025, 3, 19), "5 months ago", false, Tag::None, 632),
        p("Old Toolbar Helper", "Unknown", 0x6d6d6d, 9 * MB, (2022, 2, 11), "Never", false, Tag::Broken, 1764),
        p("Orbit Video Cutter", "Orbit Tools", 0x46587a, 1_181_116_006, (2026, 10, 6), "2 months ago", true, Tag::None, 66),
        p("Pocket Weather", "Pocket Apps", 0x2a7fb5, 58 * MB, (2026, 7, 25), "Today", false, Tag::Store, 139),
        p("Quill PDF", "Quill", 0x8c2f39, 327 * MB, (2026, 12, 9), "Today", true, Tag::None, 2),
        p("Tin Robot Racing", "Tin Robot", 0xa9690f, 15_676_630_630, (2026, 4, 17), "6 weeks ago", false, Tag::Steam, 238),
        p("Visual C++ 2022", "Microsoft", 0x6a4ca0, 21 * MB, (2025, 1, 30), "", false, Tag::Shared, 680),
    ];
    for x in v.iter_mut() { x.ticked = matches!(x.name.as_str(), "Harbor Chess" | "Marble Mail"); x.folder = "C:\\Program Files".into(); }
    let l = v.iter_mut().find(|x| x.name == "Lantern Paint").unwrap();
    (l.version, l.folder, l.uses, l.background, l.yours) = ("4.2".into(), "C:\\Program Files\\Lantern Paint".into(), [1410 * MB, 12 * MB, 386 * MB, 8 * MB], 2, Some((14, 64 * MB)));
    v
}

/// The kinds of leftovers, in the order they're shown.
pub const KINDS: [&str; 8] = ["The program itself", "Settings", "Caches and temp files", "Logs and crash reports", "Runs in the background", "Windows' own notes", "Your own things", "Not sure"];

#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub place: String,
    pub bytes: u64,
    pub ticked: bool,
    pub says: String,
    /// How Shimatsu knows, one line each.
    pub how: Vec<String>,
    /// Why it's there, when that is a guess.
    pub guess: String,
    pub files: Vec<(String, String)>,
    /// Why it isn't ticked, if it isn't.
    pub warn: String,
    pub folder: bool,
    /// Which removed program it's from, and which of what was found; none in demo mode.
    pub real: Option<(usize, usize)>,
    /// Can't be ticked: another program uses it.
    pub locked: bool,
}
#[derive(Clone, Debug)]
pub struct Group { pub kind: usize, pub words: String, pub items: Vec<Item>, pub open: bool }

fn it(name: &str, place: &str, bytes: u64, ticked: bool, says: &str) -> Item {
    Item { name: name.into(), place: place.into(), bytes, ticked, says: says.into(), how: vec![], guess: String::new(), files: vec![], warn: String::new(), folder: place.contains('\\') && !place.starts_with("Registry"), real: None, locked: false }
}

/// What Lantern Paint left behind, as in the picture.
pub fn leftovers() -> Vec<Group> {
    const KB: u64 = 1024;
    let watched: Vec<String> = ["It saw the setup make it.", "It hasn't changed since.", "No other program uses it."].map(String::from).to_vec();
    let mut s = vec![
        Group { kind: 0, words: "Its folder and 3 shortcuts".into(), open: false, items: vec![
            it("Its folder", "Program Files\\Lantern Paint", 12 * MB, true, "The folder Lantern Paint was installed in. Its own uninstaller left 31 files behind."),
            it("Shortcut on the desktop", "Desktop\\Lantern Paint.lnk", 2 * KB, true, "A shortcut to a program that is gone."),
            it("Shortcut in the Start menu", "Start menu\\Lantern Paint.lnk", 2 * KB, true, "A shortcut to a program that is gone."),
            it("Shortcut on the taskbar", "Taskbar\\Lantern Paint.lnk", 2 * KB, true, "A shortcut pinned to the taskbar, to a program that is gone."),
        ] },
        Group { kind: 1, words: "6 things, 5 ticked".into(), open: true, items: vec![
            it("Brushes and tools", "AppData\\Roaming\\Lantern Paint\\tools", 11 * MB, true, "The brushes and tools you set up. The setup made this folder on 3 December."),
            it("Shortcuts you set", "AppData\\Roaming\\Lantern Paint\\keys.ini", 4 * KB, true, "The keyboard shortcuts you chose in Lantern Paint."),
            it("Window positions", "Registry, 1 entry", 0, true, "Where Lantern Paint's windows were, so they opened there again."),
            it("Recent colours", "Registry, 1 entry", 0, true, "The colours you used last."),
            it("Language", "Registry, 1 entry", 0, true, "The language Lantern Paint spoke."),
            it("Lantern Paint", "Documents\\Lantern Paint", 40 * KB, false, "The setup made this folder on 3 December. It holds two settings files and nothing of yours."),
        ] },
        Group { kind: 2, words: "Previews and undo steps, 3 folders".into(), open: false, items: vec![
            it("Previews", "AppData\\Local\\Lantern Paint\\previews", 240 * MB, true, "Small pictures of your drawings, for the open dialog. Lantern Paint made them again whenever it needed them."),
            it("Undo steps", "AppData\\Local\\Lantern Paint\\undo", 140 * MB, true, "Copies kept so you could undo. Nothing in them is needed any more."),
            it("Temporary files", "AppData\\Local\\Temp\\LanternPaint", 6 * MB, true, "Files it made while it ran and didn't clear away."),
        ] },
        Group { kind: 3, words: "2 folders".into(), open: false, items: vec![
            it("Logs", "AppData\\Local\\Lantern Paint\\logs", 7 * MB, true, "What Lantern Paint wrote down while it ran, for its makers when something went wrong."),
            it("Crash reports", "AppData\\Local\\CrashDumps", 1 * MB, true, "Two crash dumps of lpaint.exe, made when it closed unexpectedly."),
        ] },
        Group { kind: 4, words: "An update check and a startup entry".into(), open: false, items: vec![
            it("Update check", "Scheduled task, daily at 10:00", 0, true, "Looked for new versions of Lantern Paint every day. With the program gone, it only fails."),
            it("Startup entry", "Registry, starts lptray.exe", 0, true, "Started a small helper every time you signed in. The helper is gone."),
        ] },
        Group { kind: 5, words: "Recently used, 5 entries".into(), open: false, items: vec![
            it("Recently opened files", "Registry, 3 entries", 0, true, "Windows' list of drawings you opened with Lantern Paint. The drawings themselves stay."),
            it("Open with", "Registry, .lpimg files", 0, true, "Made Lantern Paint the program for .lpimg files."),
            it("Firewall rule", "Windows Firewall, lpaint.exe", 0, true, "Let Lantern Paint go online. It points at a file that is gone."),
            it("Compatibility note", "Registry, 1 entry", 0, true, "Windows' note about how to start lpaint.exe on this version of Windows."),
            it("Count of starts", "Registry, 1 entry", 0, true, "Windows' count of how often you started Lantern Paint, for the Start menu."),
        ] },
        Group { kind: 6, words: "14 pictures in Documents".into(), open: false, items: vec![
            it("Lantern Paint Pictures", "Documents\\Lantern Paint Pictures", 64 * MB, false, "14 pictures you drew. They're yours, so they stay unless you tick them."),
        ] },
        Group { kind: 7, words: "A folder that might belong to it".into(), open: false, items: vec![
            it("LPaint", "AppData\\LocalLow\\LPaint", 3 * MB, false, "Only its name matches Lantern Paint, so we can't be sure it's the program's."),
        ] },
    ];
    for g in s.iter_mut() { for i in g.items.iter_mut() { if i.ticked { i.how = watched.clone(); } } }
    let d = &mut s[1].items[5];
    d.how = ["It saw the setup make both files.", "Neither has changed since.", "No other program uses them."].map(String::from).to_vec();
    let _ = watched;
    d.guess = "Why in Documents? Probably so you can copy them to another PC. That part is a guess.".into();
    d.files = vec![("brushes.json".into(), "38 KB, 3 December".into()), ("export.ini".into(), "2 KB, 3 December".into())];
    d.warn = "Not ticked, because it's in Documents. There you always decide.".into();
    s[6].items[0].warn = "Not ticked, because it's yours. Tick it only if you want it gone.".into();
    s[6].items[0].how = ["It's in Documents.", "The pictures were made after the setup ran."].map(String::from).to_vec();
    s[7].items[0].warn = "Not ticked, because nothing proves it's Lantern Paint's.".into();
    s[7].items[0].how = ["Its name is like Lantern Paint's.", "Nothing in it points at the program."].map(String::from).to_vec();
    s
}

#[derive(Clone, Debug)]
pub struct Past { pub color: u32, pub name: String, pub what: String, pub bytes: u64, pub left: String, pub job: Option<String>,
    /// Each thing in it, and how big it is.
    pub things: Vec<(String, u64)> }
fn past(color: u32, name: &str, what: &str, bytes: u64, left: &str) -> Past { Past { color, name: name.into(), what: what.into(), bytes, left: left.into(), job: None, things: inside(name) } }
fn inside(name: &str) -> Vec<(String, u64)> {
    let f = |s: &str| s.replace("{}", name);
    vec![(f(r"HKEY_CURRENT_USER\Software\{}"), 0), (f(r"C:\Users\you\AppData\Roaming\{}"), 2 * MB), (f(r"C:\Users\you\AppData\Local\{}\Cache"), 118 * MB)]
}
pub fn history() -> Vec<Past> {
    vec![
        past(0xc43d57, "Lantern Paint", "Leftovers: settings, caches, logs", 418 * MB, "30 days left"),
        past(0x46587a, "Skylark Screensaver", "Removed by force, so all of it can come back", 287 * MB, "22 days left"),
        past(0x3b7d3f, "Garden Planner", "Leftovers: settings and caches", 146 * MB, "17 days left"),
        past(0x7a5230, "Bookworm Reader", "Leftovers: one folder, you kept the rest", 169 * MB, "9 days left"),
        past(0x6d6d6d, "Pebble Toolbar", "Leftovers: 6 registry entries", 12 * 1024, "Kept for good"),
    ]
}

/// What Quill PDF's setup did, as Shimatsu saw it: kind, words, size.
pub fn watched() -> Vec<(usize, &'static str, &'static str, u64)> {
    vec![
        (0, "The program itself", "A folder in Program Files and 2 shortcuts", 322 * MB),
        (1, "Settings", "A folder in AppData, a folder in Documents", MB),
        (2, "Caches and temp files", "Unpacked files in Temp, already gone", 0),
        (4, "Runs in the background", "Starts with Windows, looks for updates daily", 0),
        (5, "Windows' own notes", "\"Open with\" for PDF files", 0),
        (7, "Not sure", "Quill Print Helper, a second small program", 4 * MB),
    ]
}
/// Lists as automatic watching writes them, for pictures.
pub fn lists() -> Vec<shimatsu_list::watch::Record> {
    use shimatsu_list::watch::{Auto, Entry, Record, Sure, What};
    let one = |name: &str, days: u64, n: usize, auto: Auto, joined: bool| {
        let e = |i: usize| Entry { what: What::File, path: format!("{name} {i}"), new: true, sure: Sure::Certain, why: String::new(), mark: 0 };
        let start = 1_797_200_000 - days * 86_400;
        Record { name: name.into(), start, end: start + 40, traced: auto == Auto::No, auto, joined, entries: (0..n).map(e).collect(), ..Record::default() }
    };
    vec![one("Lantern Paint", 0, 412, Auto::Seen, false), one("Maple Notes", 1, 87, Auto::Seen, true), one("Quill PDF", 3, 1240, Auto::No, false), one("Cobalt Player", 8, 36, Auto::Later, false), one("Kite Browser", 12, 2051, Auto::Seen, true), one("Fern Backup", 30, 154, Auto::Seen, false)]
}
