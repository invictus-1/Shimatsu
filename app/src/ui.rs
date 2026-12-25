// SPDX-License-Identifier: GPL-3.0-only

//! Shimatsu's window: what is on each page, where everything is, and what a click does.
//! Sizes are in points, as in the design (look.css), and multiplied by the scale when drawn.
use crate::{
    art::{self, Art},
    demo::{self, Group, Item, Past, Prog, Tag, KINDS},
    live::{self, Ask, Live, News, Outcome, Stage, Watching},
    gfx::{blend, Canvas, R, F},
    icons as ic,
    theme::{kinds, Theme, THEMES},
    words::{self, count, fill, key, number, sentences, tr, Lang},
    words_said::{list as names_of, place as place_of, said, title as title_of},
};

#[path = "speak.rs"]
pub mod speak;
use crate::access::Role;
use speak::Heard;

pub const TOP: f32 = 60.0;
pub const RAIL: f32 = 84.0;
const PANE: f32 = 356.0;
/// Narrower than this, a list doesn't share the width with its pane: they take turns.
const MIN_LIST: f32 = 300.0;
const PAD: f32 = 22.0;
const GAP: f32 = 12.0;
const FOOT: f32 = 62.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page { Programs, Leftovers, Watch, History, Startup, Settings }
pub const PAGES: [(Page, &str, &str); 6] = [(Page::Programs, key("Programs"), ic::GRID), (Page::Leftovers, key("Leftovers"), ic::BROOM), (Page::Watch, key("Watch||page"), ic::EYE), (Page::History, key("History"), ic::HISTORY), (Page::Startup, key("Startup||page"), ic::POWER), (Page::Settings, key("Settings"), ic::SETTINGS)];

const HINT: &str = key("Undo can't bring back what a program's own uninstaller deleted. Install it again, and undo returns its settings.");
/// Shown above the programs.
const HIDDEN: usize = 5;
pub const FILTERS: [&str; 6] = [key("All||filter: every program"), key("Large||filter: programs"), key("New||filter: programs"), key("Not used lately||filter: programs"), key("Store||filter: programs"), key("Hidden||filter: programs")];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    No, Min, Max, Close, Page(Page), Find,
    /// Shows the pane instead of the list (true), or the list again, where there's no room for both.
    Side(bool),
    /// Registry Editor at the place of a leftover (1) or of a watched thing (2).
    Regedit(u8),
    Visibility(usize), Filter(usize), Pick(usize), Tick(usize), Uninstall, UninstallOne, Clear, Stop,
    Group(usize), GroupTick(usize), Item(usize, usize), ItemTick(usize, usize), CleanUp, KeepAll,
    Undo(usize), Theme(usize), Start(usize), TakeBack, KeepIt, TurnOff(usize), Nothing,
    /// "It's still running": wait longer, or stop it and go on.
    Wait, StopIt,
    /// Ask the programs that have leftovers open to close, and try those again.
    CloseRetry,
    /// Shows in File Explorer: the program's folder (0), the leftover in the pane (1), the watched thing in the pane (2).
    Open(u8),
    /// Puts on the clipboard: the program's folder (0), where the leftover is (1), where the watched thing is (2), the program's name (3).
    Copy(u8),
    /// A row of what a setup did, picked to see it in the pane. A row in History, for its menu.
    WRow(usize), HRow(usize),
    /// In the setup window: its buttons and choices.
    Setup(u8),
    /// A line in the right-click menu, and a click beside it.
    Menu(usize), MenuClose,
    /// A setting, and the choice made.
    Set(u8, u8),
    /// Watching an installation: pick a setup, say it's finished, stop, show one watched before.
    PickSetup, WatchDone, WatchCancel, ShowRecord(usize),
    /// Puts a list into the box: one of those watched before, or the one open.
    DropRecord(usize), DropList,
    /// Look for what programs left behind that went long ago.
    FindOld,
    /// Turns off, or on again, what a watched setup made start by itself: which of its things.
    TurnItem(usize),
    /// The problem log: show it (0), back to Settings (1), copy the report (2), delete all (3), keep a list (4) or not (5).
    Problems(u8),
    /// The licences, shown or closed again. And Shimatsu's page on the web.
    Legal(bool), Web, Extensions, Manage(usize),
    /// Asks GitHub for a newer Shimatsu now. Downloads it and opens its setup, or for the portable one its page.
    Check, Install,
    /// Deletes a line of History from the box for good, or all of them: asks first. Then the answer.
    Erase(usize), EraseAll, EraseYes, EraseNo,
    /// Saves the list of programs as a file.
    SaveList,
}

/// What the window must do once the app has let go of itself.
pub enum After { Command(u32), Title, Quit, /// Shows this in File Explorer: a folder opened, a file picked out.
    Show(String), /// Windows' own box for picking a setup.
    PickSetup, /// Shimatsu itself is to be removed: its own window does that.
    RemoveMe, /// Text for the clipboard.
    Copy(String), /// Windows' own box for where the list of programs goes.
    SaveList, /// Shimatsu's own page, in the browser.
    Web, /// The settings changed, so they're saved.
    Save, /// A newer setup, downloaded and signed by the suite's key: opened, and this window closes for it.
    RunSetup(crate::update::Receipt), /// A release's page on Shimatsu's own GitHub, in the browser.
    Release(String), /// Registry Editor, opened at this key.
    Regedit(String) }

/// The right-click menu: where it opens, its lines, and the line picked with the keyboard.
#[derive(Clone, Debug)]
pub struct Menu { pub x: i32, pub y: i32, pub items: Vec<(String, Act)>, pub sel: Option<usize> }

/// What the person chose in Settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prefs {
    /// Animations: like Windows (0), off (1).
    pub motion: u8,
    /// How long removed things stay in the box: an index into `KEEP`.
    pub keep: u8,
    /// Ticked for you: what is surely its own (0), nothing (1).
    pub tick: u8,
    /// Uninstallers: with their own windows (0), quiet when several are picked (1), quiet when they can (2).
    pub quiet: u8,
    /// After an installation Shimatsu noticed by itself: says so (0), says nothing (1).
    pub tell: u8,
    /// Asks GitHub for a newer Shimatsu once a day while the window is open (0), or only when asked (1).
    pub updates: u8,
    /// When it last asked by itself, in seconds since 1970.
    pub checked: u64,
    pub point: bool,
    /// The language it's shown in, or none: the same as Windows.
    pub lang: Option<Lang>,
}
pub const KEEP: [u64; 3] = [7, 30, 90];
impl Default for Prefs { fn default() -> Prefs { Prefs { motion: 0, keep: 1, tick: 0, quiet: 1, tell: 0, updates: 0, checked: 0, point: false, lang: None } } }
impl Prefs {
    pub fn days(&self) -> u64 { KEEP[(self.keep as usize).min(KEEP.len() - 1)] }
    pub fn text(&self) -> String { format!("motion={}\nkeep={}\ntick={}\nquiet={}\ntell={}\nupdates={}\nchecked={}\npoint={}\n", self.motion, self.days(), self.tick, self.quiet, self.tell, self.updates, self.checked, self.point as u8) + &self.lang.map_or(String::new(), |l| format!("lang={}\n", l.tag())) }
    pub fn read(&mut self, k: &str, v: &str) {
        // One it doesn't know is the same as Windows'.
        if k == "lang" { self.lang = Lang::from_tag(v.trim()); return; }
        let Ok(n) = v.parse::<u64>() else { return };
        match k { "motion" => self.motion = n.min(1) as u8, "keep" => self.keep = KEEP.iter().position(|&d| d == n).unwrap_or(1) as u8, "tick" => self.tick = n.min(1) as u8, "quiet" => self.quiet = n.min(2) as u8, "tell" => self.tell = n.min(1) as u8, "updates" => self.updates = n.min(1) as u8, "checked" => self.checked = n, "point" => self.point = n == 1, _ => {} }
    }
}
/// Where a thing is, as it can be pasted: without the words in front of it.
/// A place in the registry, as Registry Editor can go to it. Only a whole name under one of the registry's roots.
pub fn regkey(place: &str) -> Option<String> {
    let k = place.strip_prefix("Registry, ")?;
    let root = ["HKEY_CURRENT_USER", "HKEY_LOCAL_MACHINE", "HKEY_USERS", "HKEY_CLASSES_ROOT", "HKEY_CURRENT_CONFIG"].iter().find(|r| k.get(..r.len()).is_some_and(|h| h.eq_ignore_ascii_case(r)))?;
    (k.len() < 2000 && (k.len() == root.len() || k[root.len()..].starts_with('\\')) && !k.chars().any(char::is_control)).then(|| k.trim_end_matches('\\').to_string())
}
fn location(place: &str) -> String { ["Registry, ", "Scheduled task, "].iter().find_map(|p| place.strip_prefix(p)).unwrap_or(place).to_string() }

/// The problem log as it was when the page was opened: what is copied is what can be seen.
pub struct Problems { pub list: Vec<crate::problems::Shown>, pub report: String, pub on: bool, /// This window keeps it. Otherwise nothing is known here.
    pub here: bool, /// Deleting or turning it off didn't work.
    pub stuck: bool }
impl Problems {
    pub fn read(stuck: bool) -> Problems { Problems { list: crate::problems::list(), report: crate::problems::report(), on: crate::problems::is_on(), here: crate::KEEPS.load(std::sync::atomic::Ordering::Relaxed), stuck } }
}

/// Something that starts by itself. `entry`: the real one, in real mode.
#[derive(Clone, Debug)]
pub struct Start { pub name: String, pub program: String, pub color: u32, pub how: String, pub on: bool, pub locked: bool, pub entry: Option<shimatsu_remove::startup::Entry> }

/// A row on its way out: cut in two by a sword in Shinobi, swept away by a broom in the others.
#[derive(Clone, Debug)]
pub struct Going { pub key: String, pub t: f32 }
/// Long enough to see, short enough not to wait for.
pub const CUT: f32 = 0.9;
pub const SWEEP: f32 = 0.85;
/// The row closes up after that.
pub const CLOSE: f32 = 0.22;
/// Seconds the mouse rests before a tip shows, as Windows' own tips.
const TIP: f32 = 0.5;

pub struct App {
    pub cv: Canvas,
    pub theme: usize,
    pub art: Art,
    pub page: Page,
    pub progs: Vec<Prog>,
    pub sel: usize,
    pub filter: usize,
    pub hidden: std::collections::BTreeSet<u64>,
    pub find: String,
    pub finding: bool,
    pub groups: Vec<Group>,
    pub item: (usize, usize),
    pub cleaned: Option<(usize, u64)>,
    pub history: Vec<Past>,
    pub starts: Vec<Start>,
    /// The one its menu is about.
    pub start: usize,
    /// How far down this page goes, past what fits.
    pub room: f32,
    pub turned_off: [bool; 2],
    pub scroll: f32,
    /// Programs still to remove, one after the other, and the one going now.
    pub queue: Vec<String>,
    pub going: Option<Going>,
    pub removed: usize,
    pub stopping: bool,
    pub hits: Vec<(R, Act)>,
    pub hover: Act,
    pub press: Option<Act>,
    pub maximized: bool,
    pub focused: bool,
    pub keyboard: Option<Act>,
    pub labels: Vec<(Act, String)>,
    details: Option<R>,
    /// How much taller than usual the foot is, for words that need more lines, and how much was asked for while drawing.
    foot_more: i32,
    foot_want: i32,
    detail_offset: f32,
    detail_room: f32,
    detail_of: Option<Act>,
    wrapping_details: bool,
    /// Windows' animations are on.
    pub smooth: bool,
    pub after: Vec<After>,
    /// Pictures for the theme cards in Settings, one per theme.
    cards: Vec<Option<resvg::tiny_skia::Pixmap>>,
    cards_scale: f32,
    // ---- real mode; all empty in demo mode ----
    pub live: Option<Live>,
    pub real: Vec<shimatsu_list::Program>,
    pub loading: bool,
    addons: Option<Vec<crate::extensions::Extension>>,
    addon_status: String,
    /// The rows are the list kept from last time, shown until the fresh one comes. Nothing can be removed by them.
    pub kept: bool,
    /// What "Check for updates" came to, while this window is open.
    pub update: Option<live::Up>,
    /// What the worker is doing now, while removing or cleaning.
    pub stage: Option<Stage>,
    /// The last round of removing: each program, how it went, and what stayed.
    pub done: Vec<live::Done>,
    /// The names in the round, in order.
    pub round: Vec<String>,
    /// After cleaning: what stayed, with the reason.
    pub stays: Vec<(String, String)>,
    /// Programs that have some of what stayed open, and may be asked to close.
    pub busy: Vec<String>,
    /// Something to tell, once.
    pub notice: Option<String>,
    /// Some of this couldn't come back because something newer is in its place. Undo then offers to swap them.
    clash: Option<String>,
    /// A shortcut somebody right-clicked, waiting for the list to be read.
    pub wanted: Option<String>,
    /// Show the leftovers once the rows have gone.
    left_after: bool,
    /// An installation being watched, and what one did.
    pub watching: Option<Watching>,
    pub watched: Option<live::Watched>,
    /// Lists kept from earlier watching.
    pub records: Vec<shimatsu_list::watch::Record>,
    /// Automatic watching, as it was when this page came.
    pub always: crate::tray::State,
    /// What the setup did, as rows, and the one in the pane.
    pub witems: Vec<Item>,
    pub wsel: Option<usize>,
    /// Lists the messages beside the clock told of, marked on the Watch page.
    pub fresh: Vec<std::path::PathBuf>,
    /// The list and its pane take turns, as both don't fit; the pane is shown.
    pub narrow: bool,
    pub side: bool,
    /// The kept list that was asked for and hasn't come yet. Comes it later than the person waited, it isn't shown.
    opening: Option<std::path::PathBuf>,
    /// Where the mouse is, and since when it is over the same thing: a tip shows after a moment.
    pub mouse: (i32, i32),
    hover_at: std::time::Instant,
    /// Seconds since the window opened, when the title bar may live. None for pictures.
    pub life: Option<f32>,
    /// All of it has been drawn at least once.
    pub ready: bool,
    /// When this page came, and when a clean-up ended: both are shown for a moment.
    page_at: Option<std::time::Instant>,
    pub party: Option<std::time::Instant>,
    /// How far each switch on the Startup page has glided.
    knobs: Vec<f32>,
    /// Full texts to show over shortened ones, where the mouse rests.
    tips: Vec<(R, String)>,
    pub menu: Option<Menu>,
    /// Which "Copy where it is" was pressed, and when: it says "Copied" for a moment.
    copied: Option<(u8, std::time::Instant)>,
    /// The problem log, while its page is open.
    pub problems: Option<Problems>,
    pub prefs: Prefs,
    /// Windows' own setting for animations.
    pub sys_smooth: bool,
    /// History as the worker sent it, to count the days again when the setting changes.
    past: Vec<live::Past>,
    /// The line of History that shows what's in it.
    pub opened: Option<usize>,
    /// The licences, as lines for this width. Nothing if they aren't shown.
    legal: Option<(i32, Vec<String>)>,
    /// The lines that are to be deleted for good, while the person is asked.
    pub sure: Option<Vec<usize>>,
    // ---- for screen readers ----
    /// Everything they are told of, by its number.
    spoken: Vec<speak::Spoken>,
    /// The words at the foot and at the head of the page, whole.
    foot_said: String,
    head_said: String,
    /// In the setup window: its boxes, and which are ticked.
    pub boxes: Vec<(Act, bool)>,
    /// How high the list of programs is, in points.
    list_h: f32,
}

fn size(b: u64) -> String {
    let f = b as f64;
    let (n, digits, unit) = if b < 1024 { (f, 0, "B") } else if f < 1024.0 * 1024.0 { (f / 1024.0, 0, "KB") } else if f < 1000.0 * 1048576.0 { (f / 1048576.0, 0, "MB") } else if f < 10.0 * 1073741824.0 { (f / 1073741824.0, 2, "GB") } else { (f / 1073741824.0, 1, "GB") };
    format!("{} {}", words::decimal(n, digits), words::unit(unit))
}
/// "1,410 MB": the parts of one program, all in the same unit so they can be compared.
fn mb(b: u64) -> String {
    if b == 0 { return tr("None||no bytes, no things").into(); }
    if b < 1 << 20 { return size(b); }
    format!("{} {}", number((b as f64 / 1048576.0).round() as u64), words::unit("MB"))
}
fn day_short(d: (u16, u16, u16)) -> String { if !(1..=12).contains(&d.1) { return tr("Not known").into(); } words::day_short(d) }
fn day_long(d: (u16, u16, u16)) -> String { if !(1..=12).contains(&d.1) { return tr("Not known").into(); } words::day_long(d) }
fn unix() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
/// Days since 1970 for a calendar day.
fn days((y, m, d): (u16, u16, u16)) -> i64 {
    let (y, m) = (y as i64 - (m <= 2) as i64, m as i64);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d as i64 - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}
/// A colour for a program's letter, the same every time for the same name.
fn color_of(name: &str) -> u32 {
    const C: [u32; 12] = [0x1f6f8b, 0x3b7d3f, 0x7a5230, 0xc8502b, 0xc43d57, 0xa8620e, 0x5b5fa8, 0x46587a, 0x2a7fb5, 0x8c2f39, 0xa9690f, 0x6a4ca0];
    C[name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) as usize % C.len()]
}
/// "Today", "3 days ago": from Windows' count of 100 ns since 1601. In English, as the filter reads it; `said` shows it.
fn ago(ft: Option<u64>) -> String {
    let Some(ft) = ft else { return "Not known".into() };
    let secs = (ft / 10_000_000).saturating_sub(11_644_473_600);
    let d = unix().saturating_sub(secs) / 86400;
    match d { 0 => "Today".into(), 1 => "Yesterday".into(), 2..=13 => format!("{d} days ago"), 14..=59 => format!("{} weeks ago", d / 7), 60..=729 => format!("{} months ago", d / 30), _ => format!("{} years ago", d / 365) }
}
fn prog_of(i: usize, p: &shimatsu_list::Program) -> Prog {
    use shimatsu_list::{Broken, From, Role};
    let day = p.day.unwrap_or((0, 0, 0));
    let age = if day.1 == 0 { u32::MAX } else { (unix() as i64 / 86400 - days(day)).max(0) as u32 };
    let tag = match &p.from { From::Store(..) => Tag::Store, From::Steam(_) => Tag::Steam, _ if p.role != Role::Own => Tag::Shared, _ if p.broken != Broken::None => Tag::Broken, _ => Tag::None };
    let tag = if tag == Tag::Store && p.role != Role::Own { Tag::Shared } else { tag };
    Prog {
        key: format!("#{i}"), name: p.name.clone(), maker: p.maker.clone(), color: color_of(&p.name), bytes: p.claims.unwrap_or(0), day, used: ago(p.used),
        watched: false, tag, ticked: false, version: p.version.clone(), folder: p.home.as_ref().map(|h| { let s = shimatsu_core::names::show(h); std::fs::canonicalize(&s).map(|c| c.to_string_lossy().trim_start_matches(r"\\?\").to_string()).unwrap_or(s) }).unwrap_or_default(),
        uses: [0; 4], background: 0, yours: None, age, real: Some(i), measured: false, only_me: p.only_me,
    }
}
/// What was found, as a row in the leftovers.
/// A registry place as a person knows it: their own part isn't a long number.
fn known(k: &[u16]) -> String { own(shimatsu_core::reg::known(k)) }
/// The same for words that begin with one.
pub fn own(s: String) -> String {
    static ME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let me = ME.get_or_init(shimatsu_core::reg::my_sid);
    for (from, to) in [(format!(r"HKEY_USERS\{me}_Classes\"), r"HKEY_CURRENT_USER\Software\Classes\"), (format!(r"HKEY_USERS\{me}\"), r"HKEY_CURRENT_USER\")] {
        if s.get(..from.len()).is_some_and(|h| h.eq_ignore_ascii_case(&from)) { return format!("{to}{}", &s[from.len()..]); }
    }
    s
}
fn item_of(r: usize, i: usize, f: &shimatsu_list::find::Found, program: &str) -> Item {
    use shimatsu_core::names::show;
    use shimatsu_list::find::{Group as G, Thing};
    let last = |s: &str| s.trim_end_matches('\\').rsplit('\\').next().unwrap_or(s).to_string();
    let (name, place, folder) = match &f.thing {
        // Spelled as on disk: what Shimatsu compares by is in capitals.
        Thing::Path(p) => { let s = show(p); let s = std::fs::canonicalize(&s).ok().map(|c| c.to_string_lossy().trim_start_matches(r"\\?\").to_string()).filter(|c| c.to_lowercase() == s.to_lowercase()).unwrap_or(s); (last(&s), s, true) }
        Thing::Key(k) => { let s = known(k); (last(&s), format!("Registry, {s}"), false) }
        Thing::Value(k, v) => { let n = show(v); (if n.is_empty() { "(Default)".into() } else { n }, format!("Registry, {}", known(k)), false) }
        Thing::Service(s) => (s.clone(), "A service".into(), false),
        Thing::Task(s) => (last(s), format!("Scheduled task, {s}"), false),
    };
    let warn = match f.group {
        G::Certain if !f.ticked => format!("Not ticked, because it may hold more than {program}'s own things. Tick it only if you want it gone."),
        G::Probably => format!("Not ticked, because nothing proves it's {program}'s."),
        G::Yours => "Not ticked, because it's yours. Tick it only if you want it gone.".into(),
        G::Shared => "Another program still uses it, so it stays.".into(),
        _ => String::new(),
    };
    Item { name, place, bytes: f.bytes, ticked: f.ticked, says: f.says.clone(), how: vec![], guess: String::new(), files: vec![], warn, folder, real: Some((r, i)), locked: matches!(f.group, G::Shared) }
}
fn first(s: &str) -> String { s.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default() }

impl App {
    pub fn new(scale: f32) -> App {
        App {
            cv: Canvas::new(scale), theme: 0, art: Art::default(), page: Page::Programs,
            progs: demo::programs(), sel: 4, filter: 0, hidden: Default::default(), find: String::new(), finding: false,
            groups: demo::leftovers(), item: (1, 5), cleaned: None, history: demo::history(),
            starts: [("Cobalt Player", "Cobalt Tray", 0x1f6f8b, "Starts when you sign in", true), ("Fern Backup", "Fern Backup Agent", 0x3b7d3f, "Starts when you sign in", true), ("Kite Browser", "Kite Update", 0xc8502b, "Scheduled task, every hour", true), ("Maple Notes", "Quick Note", 0xa8620e, "Starts when you sign in", false), ("Quill PDF", "Quill Quickstart", 0x8c2f39, "Starts when you sign in", true)].into_iter().map(|(program, name, color, how, on)| Start { name: name.into(), program: program.into(), color, how: how.into(), on, locked: false, entry: None }).collect(),
            turned_off: [false; 2], start: 0, room: 0.0, scroll: 0.0, queue: vec![], going: None, removed: 0, stopping: false,
            hits: vec![], hover: Act::No, press: None, maximized: false, focused: true, keyboard: None, labels: vec![], details: None, foot_more: 0, foot_want: 0, detail_offset: 0.0, detail_room: 0.0, detail_of: None, wrapping_details: false, smooth: true, after: vec![],
            cards: vec![], cards_scale: 0.0,
            live: None, real: vec![], loading: false, addons: None, addon_status: String::new(), kept: false, update: None, stage: None, done: vec![], round: vec![], stays: vec![], busy: vec![], notice: None, clash: None, wanted: None, left_after: false, watching: None, watched: None, records: vec![], always: crate::tray::State { can: true, ..Default::default() },
            witems: vec![], wsel: None, fresh: vec![], narrow: false, side: false, opening: None, mouse: (-1, -1), hover_at: std::time::Instant::now(), life: None, ready: false, page_at: None, party: None, knobs: vec![], tips: vec![], menu: None, copied: None, problems: None, prefs: Prefs::default(), sys_smooth: true, past: vec![], opened: None, sure: None, legal: None,
            spoken: vec![], foot_said: String::new(), head_said: String::new(), boxes: vec![], list_h: 0.0,
        }
    }
    /// The real window: the real list, really removed. The worker reads the list first.
    pub fn with_live(scale: f32, live: Live) -> App {
        let mut a = App::new(scale);
        a.progs.clear(); a.groups.clear(); a.history.clear(); a.starts.clear(); a.sel = 0; a.item = (0, 0);
        live.ask(Ask::List);
        a.live = Some(live);
        a.loading = true;
        a
    }
    pub fn is_live(&self) -> bool { self.live.is_some() }
    fn ask(&self, a: Ask) { if let Some(l) = &self.live { l.ask(a); } }
    /// Takes in what the worker has to say. True if anything changed.
    pub fn news(&mut self) -> bool {
        let Some(l) = &self.live else { return false };
        let got: Vec<News> = l.news.try_iter().collect();
        let any = !got.is_empty();
        for n in got {
            // Rows may change places now. What the mouse has pressed, or a menu is about, could be another one afterwards.
            let moved = match &n {
                News::Listed(_) | News::Left(_) | News::Cleaned { .. } | News::Startup(_) | News::History(_) | News::Watched(_) => true,
                News::Records(r) => !r.iter().map(|r| &r.file).eq(self.records.iter().map(|r| &r.file)),
                _ => false,
            };
            if moved { self.keyboard = None; self.hits.clear(); self.press = None; self.menu = None; }
            match n {
                News::Extensions(items) => if self.addons.is_some() {
                    self.addon_status = if items.is_empty() { "No extensions found in standard profiles.".into() } else { String::new() };
                    self.addons = Some(items);
                }
                News::Kept(all) => {
                    self.progs = all.iter().enumerate().map(|(i, p)| prog_of(i, p)).collect();
                    self.real = all;
                    self.kept = true;
                    if self.loading { self.page_at = Some(std::time::Instant::now()); }
                    self.loading = false;
                    self.sel = 0;
                    self.follow();
                }
                News::Guarded(g) => { for (p, g) in self.real.iter_mut().zip(g) { p.guarded = g; } }
                // Read again only when nothing is going on here: otherwise it comes when the Programs page is opened again.
                News::Update(u) => match u {
                    // The daily look says nothing unless there's something new.
                    live::Up::Fresh(true) | live::Up::Failed(_, true) => {}
                    live::Up::Newer(r, true) => {
                        if self.notice.is_none() { self.notice = Some(format!("Shimatsu {} is out. Settings has what's new.", r.version)); }
                        self.update = Some(live::Up::Newer(r, true));
                    }
                    live::Up::Ready(f) => { self.update = Some(live::Up::Ready(f.clone())); self.after.push(After::RunSetup(f)); }
                    u => self.update = Some(u),
                },
                News::Changed => { if self.page == Page::Programs && !self.busy() && !self.loading && self.menu.is_none() { self.ask(Ask::List); } }
                News::Listed(all) => {
                    let keep = self.progs.get(self.sel).map(|p| p.name.clone());
                    // What was ticked stays ticked, if it's still there.
                    let ticked: Vec<&shimatsu_list::Program> = self.progs.iter().filter(|p| p.ticked).filter_map(|p| p.real.and_then(|i| self.real.get(i))).collect();
                    let progs: Vec<Prog> = all.iter().enumerate().map(|(i, p)| Prog { ticked: !self.kept && ticked.iter().any(|t| shimatsu_list::kept::same(t, p)), ..prog_of(i, p) }).collect();
                    self.progs = progs;
                    self.real = all;
                    self.kept = false;
                    if self.loading { self.page_at = Some(std::time::Instant::now()); }
                    self.loading = false;
                    self.sel = keep.and_then(|k| self.progs.iter().position(|p| p.name == k)).unwrap_or(0);
                    self.follow();
                    if let Some(l) = self.wanted.take() { self.show_link(&l); }
                }
                News::Sized(i, b) => { if let Some(p) = self.progs.iter_mut().find(|p| p.real == Some(i)) { p.bytes = b; } }
                News::Stage(s) => self.stage = Some(s),
                News::Left(done) => {
                    self.stage = None;
                    self.groups.clear();
                    for (r, d) in done.iter().enumerate() {
                        for (i, f) in d.found.iter().enumerate() {
                            let k = f.kind as usize;
                            let mut it = item_of(r, i, f, &d.program.name);
                            if self.prefs.tick == 1 { it.ticked = false; }
                            if matches!(d.outcome, Outcome::Old(_)) && !it.locked { it.warn = "Not ticked, because there's less proof for things from long ago. Tick it if you don't need it.".into(); }
                            match self.groups.iter_mut().find(|g| g.kind == k) { Some(g) => g.items.push(it), None => self.groups.push(Group { kind: k, words: String::new(), items: vec![it], open: false }) }
                        }
                    }
                    self.groups.sort_by_key(|g| g.kind);
                    for g in self.groups.iter_mut() { g.words = format!("{} {}", g.items.len(), if g.items.len() == 1 { "thing" } else { "things" }); }
                    if let Some(g) = self.groups.first_mut() { g.open = true; }
                    self.item = (0, 0);
                    self.cleaned = None;
                    self.stays.clear();
                    self.busy.clear();
                    // The ones that went leave the list the way rows do here.
                    let gone: Vec<String> = done.iter().filter(|d| matches!(d.outcome, Outcome::Gone)).filter_map(|d| self.real.iter().position(|p| p.keys == d.program.keys && p.from == d.program.from)).map(|i| format!("#{i}")).collect();
                    self.done = done;
                    self.left_after = true;
                    self.queue = gone;
                    self.removed = 0;
                    self.next();
                }
                News::Cleaned { boxed, bytes, stays, busy } => {
                    self.busy = busy;
                    self.stage = None;
                    for g in self.groups.iter_mut() { g.items.retain(|i| !i.ticked); }
                    self.groups.retain(|g| !g.items.is_empty());
                    self.cleaned = Some((boxed, bytes));
                    if boxed > 0 { self.party = Some(std::time::Instant::now()); }
                    self.stays = stays;
                    self.item = (0, 0);
                    // A program removed by force is gone from Windows' list only now.
                    self.ask(Ask::List);
                }
                News::Startup(v) => { if matches!(&self.stage, Some(Stage::Finding(s)) if s.starts_with("Turning") || s.starts_with("Windows asks")) { self.stage = None; } self.starts = v.into_iter().map(|e| self.start_of(e)).collect(); }
                News::History(h) => { self.past = h; self.history_again(); }

                News::Undone(b, clash) => {
                    self.stage = None;
                    self.notice = Some(if clash.is_some() { format!("{} back. {} newer {} in the way. Press Swap to put the old one back; the newer one goes into the box.{}", b.done, b.taken, if b.taken == 1 { "thing is" } else { "things are" }, if b.wrong.len() > b.taken { " Something else couldn't come back, either." } else { "" }) }
                        else if !b.wrong.is_empty() { format!("Some things couldn't come back: {}", b.wrong.join("; ")) }
                        else if b.done == 0 { "There was nothing left in the box to bring back.".into() } else { "Everything is back where it was.".into() });
                    self.clash = clash;
                    self.ask(Ask::List);
                }
                News::Erased(wrong, lost) => {
                    self.stage = None;
                    self.clash = None;
                    let stay = match lost { 0 => String::new(), 1 => " One thing in the box can't be read, so it stays there.".into(), n => format!(" {n} things in the box can't be read, so they stay there.") };
                    self.notice = Some(if wrong.is_empty() { format!("Deleted for good.{stay}") } else { format!("Not all of it could be deleted: {}{stay}", wrong.join("; ")) });
                }
                News::Failed(m) => { self.stage = None; self.loading = false; self.opening = None; self.notice = Some(m); }
                News::Dropped(m) => { self.stage = None; self.notice = Some(m); }
                News::Watching(w) => self.watching = Some(w),
                // Asked for, but the person went on to something else meanwhile. While a program is being removed, its
                // questions are on the other pages, and nobody could get back to them.
                // A setup being watched now is not what it's about, either: that one's result comes after its second photo.
                News::Watched(w) if !matches!(self.watching, Some(Watching::Photo(false))) && self.opening.as_ref() != Some(&w.rec.file) => {}
                News::Watched(w) => {
                    self.opening = None;
                    // What was said about a watch that just ended stays: its list couldn't be kept.
                    if self.watching.is_none() { self.notice = None; }
                    // What runs by itself may have a switch there.
                    self.ask(Ask::Startup);
                    let name = w.program.as_ref().map_or_else(|| w.rec.setup_name(), |p| p.name.clone());
                    self.witems = w.found.iter().enumerate().map(|(i, f)| item_of(0, i, f, &name)).collect();
                    self.wsel = None;
                    self.watching = None; self.watched = Some(w); self.page = Page::Watch; self.scroll = 0.0; self.ask(Ask::Startup); self.ask(Ask::List); }
                News::Records(r) => self.records = r,
                News::WatchEnded(m) => { self.watching = None; self.notice = Some(m); }
            }
        }
        any
    }
    /// History's lines, with the days left by the setting.
    fn history_again(&mut self) {
        // The lines may be other ones now.
        self.opened = None;
        self.sure = None;
        let now = unix();
        let keep = self.prefs.days() as i64;
        self.history = self.past.iter().cloned().map(|j| {
            let name = j.title.trim_start_matches(shimatsu_core::vault::SAVED).trim_end_matches(", what stayed behind").trim_end_matches(", removed by force").to_string();
            let things = |n: usize| format!("{n} {}", if n == 1 { "thing" } else { "things" });
            let what = if j.forced { "Removed by force, so all of it can come back".to_string() }
                else if j.saved && j.left > 0 { format!("Its settings, and {} it left behind", things(j.left)) }
                else if j.saved { "Its settings, saved before its uninstaller ran".to_string() }
                else { format!("Leftovers: {}", things(j.left)) };
            let what = if j.id.split('|').any(|i| i.starts_with("A:")) { format!("Administrator box · {what}") } else { what };
            let left = if j.keep { "Kept for good".to_string() } else { let d = keep - ((now.saturating_sub(j.time)) / 86400) as i64; if d <= 0 { "Goes soon".into() } else if d == 1 { "Goes tomorrow".into() } else { format!("{d} days left") } };
            Past { color: color_of(&name), name, what, bytes: j.bytes, left, job: Some(j.id), things: j.what }
        }).collect();
    }
    /// Everything in the chosen language from now on, with the letters it's written in.
    pub fn speak(&mut self) {
        words::speak(self.prefs.lang);
        self.menu = None;
        let scale = self.cv.scale;
        self.cv.set_scale(scale);
    }
    pub fn t(&self) -> &'static Theme { &THEMES[self.theme] }
    pub fn p(&self, v: f32) -> i32 { self.cv.px(v) }

    // ---- what is shown ----

    /// The programs the filter and the find box let through.
    // Never persist row numbers, which change on refresh. Names alone can match two versions.
    fn identity(&self, p: &Prog) -> u64 {
        let key = match p.real.and_then(|i| self.real.get(i)) {
            Some(r) => match &r.from {
                shimatsu_list::From::Store(_, family) => format!("store:{family}"),
                shimatsu_list::From::Steam(id) => format!("steam:{id}"),
                _ if !r.keys.is_empty() => format!("keys:{:?}", r.keys),
                _ => format!("{}|{}|{}", p.name, p.maker, p.folder),
            },
            None => format!("demo:{}", p.key),
        };
        shimatsu_list::watch::photo::fnv(key.as_bytes())
    }
    fn hidden(&self, p: &Prog) -> bool { !self.hidden.is_empty() && self.hidden.contains(&self.identity(p)) }
    pub fn hidden_text(&self) -> String { self.hidden.iter().map(|id| format!("hidden={id:016x}\n")).collect() }
    pub fn shown(&self) -> Vec<usize> {
        let f = self.find.to_lowercase();
        (0..self.progs.len()).filter(|&i| {
            let p = &self.progs[i];
            if self.hidden(p) != (self.filter == HIDDEN) { return false; }
            let by = match self.filter { 1 => p.bytes >= 500 << 20, 2 => p.age <= 30, 3 => p.used.contains("month") || p.used.contains("year") || p.used == "Never", 4 => p.tag == Tag::Store, _ => true };
            by && (f.is_empty() || p.name.to_lowercase().contains(&f) || p.maker.to_lowercase().contains(&f))
        }).collect()
    }
    fn tickable(p: &Prog) -> bool { p.tag != Tag::Shared }
    pub fn ticked(&self) -> Vec<usize> { (0..self.progs.len()).filter(|&i| self.progs[i].ticked).collect() }
    pub fn busy(&self) -> bool { self.going.is_some() || !self.queue.is_empty() || self.stage.is_some() || self.watching.is_some() }
    /// Watches this setup install. `args` only in trials.
    pub fn watch_setup(&mut self, path: String, args: String) {
        if self.busy() || !self.is_live() { return; }
        self.notice = None;
        self.watched = None;
        self.opening = None;
        self.page = Page::Watch;
        self.watching = Some(Watching::Asking);
        self.ask(Ask::Watch(path, args));
    }
    /// The window came to the front: the tray part may have changed something meanwhile.
    pub fn refresh(&mut self) {
        if !self.is_live() || !matches!(self.page, Page::Watch | Page::Settings) { return; }
        self.always = crate::tray::state().after(self.always);
        if self.page == Page::Watch && !self.busy() { self.ask(Ask::Records); }
    }
    /// What the tray part noted, after a click on its message. `files`: the names of the lists, between |, or nothing
    /// for the page. One list is opened; several are marked on the page, as nobody can tell which message was clicked.
    pub fn show_noted(&mut self, files: &str) {
        if self.busy() || !self.is_live() { return; }
        self.act(Act::Page(Page::Watch));
        (self.watched, self.wsel, self.notice) = (None, None, None);
        // Only a name Shimatsu gives, in its own folder.
        let number = |s: &str| !s.is_empty() && s.len() < 20 && s.bytes().all(|b| b.is_ascii_digit());
        let mut v: Vec<std::path::PathBuf> = vec![];
        for f in files.split('|').take(20) {
            if !f.strip_suffix(".txt").and_then(|n| n.split_once('-')).is_some_and(|(a, b)| number(a) && number(b)) { continue; }
            let f = shimatsu_list::watch::folder().join(f);
            if !v.contains(&f) { v.push(f); }
        }
        match v.len() {
            0 => {}
            1 => self.open_list(v.remove(0)),
            n => { self.notice = Some(format!("Shimatsu noted {n} installations. Their lists are marked on the left.")); self.fresh = v; }
        }
    }
    /// Into the box, with the lists of its updates: History can bring it back. Back to the lists meanwhile.
    fn drop_list(&mut self, file: std::path::PathBuf) {
        if self.busy() || !self.is_live() { return; }
        (self.watched, self.opening, self.wsel, self.notice) = (None, None, None, None);
        self.witems.clear();
        self.fresh.retain(|f| *f != file);
        self.scroll = 0.0;
        self.ask(Ask::DropList(file));
    }
    /// Looking at what of it is still there can take a few seconds. Pressed twice, it's asked for once.
    fn open_list(&mut self, file: std::path::PathBuf) {
        if self.opening.as_ref() == Some(&file) { return; }
        self.ask(Ask::ShowWatched(file.clone()));
        self.opening = Some(file);
    }
    /// "Remove with Shimatsu" on a shortcut: shows the program it opens. Removing it stays the person's own click.
    pub fn show_link(&mut self, link: &str) {
        use shimatsu_core::names::{show, up};
        if self.busy() || !self.is_live() { return; }
        if self.loading { self.wanted = Some(link.into()); return; }
        let path = std::path::Path::new(link);
        let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let small = std::fs::metadata(path).is_ok_and(|m| m.len() < 1 << 20);
        let to = small.then(|| std::fs::read(path).ok()).flatten().and_then(|b| shimatsu_remove::startup::shortcut(&b)).map(|s| s.0.to_uppercase()).unwrap_or_default();
        let by_home = self.real.iter().enumerate().filter_map(|(i, p)| Some((i, show(&up(p.home.as_ref()?))))).filter(|(_, h)| to.starts_with(&format!("{h}\\"))).max_by_key(|(_, h)| h.len()).map(|(i, _)| i);
        // An installer's shortcut may lead to its own copy of the picture: then the names have to match exactly.
        let i = by_home.or_else(|| self.real.iter().position(|p| p.name.eq_ignore_ascii_case(&stem)));
        (self.page, self.filter, self.scroll, self.opening) = (Page::Programs, 0, 0.0, None);
        self.find.clear();
        match i.and_then(|i| self.progs.iter().position(|p| p.real == Some(i))) {
            Some(i) => {
                self.sel = i;
                if self.hidden(&self.progs[i]) { self.filter = HIDDEN; }
                let at = self.shown().iter().position(|&s| s == i).unwrap_or(0);
                self.scroll = (at as f32 - 4.0).max(0.0) * 43.0;
                self.notice = Some(format!("The shortcut belongs to {}. Press Uninstall to remove it.", self.progs[i].name));
            }
            None => { self.find = stem.clone(); self.follow(); self.notice = Some(format!("Shimatsu can't tell which program {stem} belongs to.")); }
        }
    }
    /// Something moves, so draw again at the next screen refresh.
    pub fn moving(&self) -> bool { self.going.is_some() || self.flair() || self.copied.is_some_and(|c| c.1.elapsed().as_secs_f32() < 1.6) || (self.tippable() && self.hover_at.elapsed().as_secs_f32() < TIP + 0.1) }
    fn tippable(&self) -> bool { matches!(self.hover, Act::Item(..) | Act::WRow(_)) && self.menu.is_none() }

    // ---- what starts by itself ----

    fn start_of(&self, e: shimatsu_remove::startup::Entry) -> Start {
        use shimatsu_core::names::{show, up};
        let file = e.path.to_uppercase();
        // The program it belongs to, if it's in the list; else its maker.
        let owner = self.real.iter().filter_map(|p| Some((p, show(&up(p.home.as_ref()?))))).filter(|(_, h)| file.starts_with(&format!("{h}\\"))).max_by_key(|(_, h)| h.len()).map(|(p, _)| p.name.clone());
        let how = if e.gone { format!("{}, but its program isn't there any more", e.when) } else if e.locked { format!("{}. An administrator decided this", e.when) } else if e.shared() { format!("{}, for everyone", e.when) } else { e.when.clone() };
        Start { name: e.title.clone(), program: owner.filter(|o| *o != e.title).unwrap_or(if e.maker == e.title { String::new() } else { e.maker.clone() }), color: color_of(&e.title), how, on: e.on, locked: e.locked, entry: Some(e) }
    }
    /// The one of them this found thing is.
    fn starter(&self, t: &shimatsu_list::find::Thing) -> Option<shimatsu_remove::startup::Entry> { self.starts.iter().filter_map(|s| s.entry.as_ref()).find(|e| e.is(t)).cloned() }
    fn turn(&mut self, e: shimatsu_remove::startup::Entry) {
        if self.busy() { return; }
        self.notice = None;
        self.stage = Some(Stage::Finding(format!("Turning {} {}", e.title, if e.on { "off" } else { "on" })));
        let on = !e.on;
        self.ask(Ask::Turn(e, on));
    }

    // ---- doing ----

    pub fn act(&mut self, a: Act) {
        match a {
            Act::Min => self.after.push(After::Command(0xF020)),
            Act::Max => self.after.push(After::Command(if self.maximized { 0xF120 } else { 0xF030 })),
            Act::Close => self.after.push(After::Quit),
            Act::Page(p) => {
                if self.busy() { return; }
                self.sure = None; self.opened = None; self.opening = None;
                if p != self.page { self.notice = None; self.fresh.clear(); self.side = false; self.page_at = Some(std::time::Instant::now()); }
                self.problems = None;
                self.legal = None;
                self.addons = None;
                self.page = p; self.scroll = 0.0; self.finding = false; self.find.clear();
                // Something else may have changed it meanwhile.
                if p == Page::Startup { self.ask(Ask::Startup); }
                if matches!(p, Page::Watch | Page::Settings) && self.is_live() { self.always = crate::tray::state(); }
                if p == Page::Watch { self.ask(Ask::Records); }
            }
            Act::Find => self.finding = self.can_find(),
            Act::Visibility(i) => {
                if self.busy() || self.loading || !self.shown().contains(&i) { return; }
                let id = self.identity(&self.progs[i]);
                let show = self.hidden.remove(&id);
                if !show { self.hidden.insert(id); }
                self.progs[i].ticked = false;
                self.side = false;
                self.follow();
                self.notice = Some(if show { "Shown in All again." } else { "Hidden from All. Find it under Hidden." }.into());
                if self.is_live() { self.after.push(After::Save); }
            }
            Act::Filter(i) => { self.filter = i; self.scroll = 0.0; self.side = false; self.follow(); }
            Act::Side(on) => self.side = on && self.narrow,
            Act::Pick(i) => { self.sel = i; self.side = self.narrow; }
            Act::Tick(i) => { if !self.busy() && self.filter != HIDDEN && self.shown().contains(&i) && Self::tickable(&self.progs[i]) { self.progs[i].ticked ^= true; } }
            Act::Clear => { for p in self.progs.iter_mut() { p.ticked = false; } }
            // Ticked ones the search or the filter hides are shown first: nothing goes that can't be seen.
            Act::Uninstall if { let s = self.shown(); self.ticked().iter().any(|i| !s.contains(i)) } => {
                self.find.clear(); self.finding = false; self.filter = 0; self.scroll = 0.0;
                self.notice = Some("Some ticked programs weren't shown. Here they all are: look, then press Uninstall again.".into());
            }
            Act::Uninstall => { let keys: Vec<String> = self.ticked().iter().map(|&i| self.progs[i].key.clone()).collect(); self.begin(keys); }
            Act::UninstallOne if self.filter == HIDDEN || !self.shown().contains(&self.sel) => {}
            Act::UninstallOne => { if let Some(p) = self.progs.get(self.sel) { if Self::tickable(p) { let k = vec![p.key.clone()]; self.begin(k); } } }
            Act::Stop => { self.stopping = true; if let Some(l) = &self.live { l.stop.store(true, std::sync::atomic::Ordering::Relaxed); } }
            Act::Wait => { if let Some(Stage::Hung { ask, .. } | Stage::Unsaved { ask, .. }) = self.stage { self.ask(Ask::Hang(true, ask)); } }
            Act::CloseRetry => { if !self.busy.is_empty() { self.stage = Some(Stage::Finding(format!("Asking {} to close", self.busy.join(" and ")))); self.ask(Ask::CloseAndRetry); } }
            Act::StopIt => { if let Some(Stage::Hung { can_stop: true, ask, .. } | Stage::Unsaved { ask, .. } | Stage::Steam(_, ask)) = self.stage { self.ask(Ask::Hang(false, ask)); } }
            Act::Group(g) => { self.groups[g].open ^= true; }
            Act::GroupTick(g) => { let on = !self.groups[g].items.iter().filter(|i| !i.locked).all(|i| i.ticked); for i in self.groups[g].items.iter_mut().filter(|i| !i.locked) { i.ticked = on; } }
            Act::Item(g, i) => { self.item = (g, i); self.side = self.narrow; }
            Act::ItemTick(g, i) => { if !self.groups[g].items[i].locked { self.groups[g].items[i].ticked ^= true; } }
            Act::CleanUp if self.is_live() => {
                let mut by: Vec<(usize, Vec<usize>)> = vec![];
                for it in self.groups.iter().flat_map(|g| &g.items).filter(|i| i.ticked && !i.locked) {
                    if let Some((r, i)) = it.real { match by.iter_mut().find(|b| b.0 == r) { Some(b) => b.1.push(i), None => by.push((r, vec![i])) } }
                }
                if !by.is_empty() { self.stage = Some(Stage::Finding("Putting it into the box".into())); self.ask(Ask::Clean(by)); }
            }
            Act::KeepAll if self.is_live() => { self.cleaned = Some((0, 0)); self.groups.clear(); self.stays.clear(); self.busy.clear(); }
            Act::Undo(i) if self.is_live() => { if self.busy() { return; } self.notice = None; if let Some(j) = self.history.get(i).and_then(|h| h.job.clone()) { let swap = self.swaps(&j); self.clash = None; self.stage = Some(Stage::Finding("Bringing it back".into())); self.ask(Ask::Undo(j, swap)); } }
            Act::CleanUp => {
                let (n, b) = self.groups.iter().flat_map(|g| &g.items).filter(|i| i.ticked).fold((0, 0), |(n, b), i| (n + 1, b + i.bytes));
                for g in self.groups.iter_mut() { g.items.retain(|i| !i.ticked); }
                self.groups.retain(|g| !g.items.is_empty());
                self.cleaned = Some((n, b));
                if n > 0 { self.party = Some(std::time::Instant::now()); }
                self.item = (0, 0);
                self.history.insert(0, Past { color: 0xc43d57, name: "Lantern Paint".into(), what: "Leftovers, just now".into(), bytes: b, left: "30 days left".into(), job: None, things: vec![] });
            }
            Act::KeepAll => { self.cleaned = Some((0, 0)); self.groups.clear(); }
            Act::Undo(i) => { if i < self.history.len() { self.history.remove(i); } }
            Act::Theme(i) => { self.theme = i; self.after.push(After::Title); }
            Act::Start(i) if self.is_live() => {
                let Some(e) = self.starts.get(i).filter(|s| !s.locked).and_then(|s| s.entry.clone()) else { return };
                self.turn(e);
            }
            Act::Start(i) => { self.starts[i].on ^= true; }
            Act::TurnItem(i) => { if let Some(e) = self.watched.as_ref().and_then(|w| w.found.get(i)).and_then(|f| self.starter(&f.thing)) { if !e.locked { self.turn(e); } } }
            Act::FindOld if self.is_live() => {
                if self.busy() { return; }
                if let Some(l) = &self.live { l.stop.store(false, std::sync::atomic::Ordering::Relaxed); }
                self.done.clear(); self.groups.clear(); self.cleaned = None; self.stays.clear(); self.busy.clear(); self.notice = None; self.stopping = false;
                self.page = Page::Leftovers;
                self.scroll = 0.0;
                self.stage = Some(Stage::Finding("Looking for old leftovers".into()));
                self.ask(Ask::Old);
            }
            Act::FindOld => {}
            Act::TurnOff(i) => self.turned_off[i] = true,
            Act::Open(0) => { if let Some(p) = self.progs.get(self.sel) { if !p.folder.is_empty() { self.after.push(After::Show(p.folder.clone())); } } }
            Act::Open(1) => { if let Some(it) = self.groups.get(self.item.0).and_then(|g| g.items.get(self.item.1)) { if it.folder { self.after.push(After::Show(it.place.clone())); } } }
            Act::Open(3) => { if let Some(e) = self.starts.get(self.start).and_then(|s| s.entry.as_ref()) { if !e.path.is_empty() { self.after.push(After::Show(e.path.clone())); } } }
            Act::Open(_) => { if let Some(it) = self.wsel.and_then(|i| self.witems.get(i)) { if it.folder { self.after.push(After::Show(it.place.clone())); } } }
            Act::Regedit(which) => {
                if !self.is_live() { return; }
                let place = if which == 1 { self.groups.get(self.item.0).and_then(|g| g.items.get(self.item.1)).map(|i| i.place.clone()) } else { self.wsel.and_then(|i| self.witems.get(i)).map(|i| i.place.clone()) };
                if let Some(k) = place.as_deref().and_then(regkey) { self.after.push(After::Regedit(k)); }
            }
            Act::Copy(k) => {
                let s = match k {
                    0 => self.progs.get(self.sel).map(|p| p.folder.clone()),
                    1 => self.groups.get(self.item.0).and_then(|g| g.items.get(self.item.1)).map(|i| location(&i.place)),
                    2 => self.wsel.and_then(|i| self.witems.get(i)).map(|i| location(&i.place)),
                    4 => self.starts.get(self.start).and_then(|s| s.entry.as_ref()).map(|e| if e.place == shimatsu_remove::startup::Place::Store { place_of(&e.source()) } else if e.path.is_empty() { e.source() } else { e.path.clone() }),
                    _ => self.progs.get(self.sel).map(|p| p.name.clone()),
                };
                if let Some(s) = s.filter(|s| !s.is_empty()) { self.after.push(After::Copy(s)); self.notice_copied(k); }
            }
            Act::WRow(i) => { self.wsel = if self.wsel == Some(i) { None } else { Some(i) }; self.side = self.narrow && self.wsel.is_some(); }
            Act::HRow(i) => { if !self.busy() { self.sure = None; self.opened = if self.opened == Some(i) { None } else { Some(i) }; } }
            Act::Erase(i) => { if !self.busy() && i < self.history.len() { self.notice = None; self.opened = Some(i); self.sure = Some(vec![i]); } }
            // What the search hides is shown first: nothing goes that can't be seen.
            Act::EraseAll => { if !self.busy() && !self.history.is_empty() { self.notice = None; self.opened = None; self.find.clear(); self.finding = false; self.scroll = 0.0; self.sure = Some((0..self.history.len()).collect()); } }
            Act::EraseNo => self.sure = None,
            Act::EraseYes => {
                if self.busy() { return; }
                let Some(rows) = self.sure.take() else { return };
                if self.is_live() {
                    let jobs: Vec<String> = rows.iter().filter_map(|&i| self.history.get(i)).filter_map(|h| h.job.clone()).collect();
                    if !jobs.is_empty() { self.stage = Some(Stage::Finding("Deleting it for good".into())); self.ask(Ask::Erase(jobs)); }
                } else { let mut i = 0; self.history.retain(|_| { i += 1; !rows.contains(&(i - 1)) }); self.opened = None; self.notice = Some("Deleted for good.".into()); }
            }
            Act::SaveList => { if !self.progs.is_empty() { self.after.push(After::SaveList); } }
            Act::Menu(k) => { if let Some((_, a)) = self.menu.take().and_then(|m| m.items.get(k).cloned()) { self.act(a); } }
            Act::MenuClose => self.menu = None,
            Act::Set(r, k) => {
                match r {
                    0 => { self.prefs.motion = k; self.smooth = self.sys_smooth && k == 0; }
                    1 => { self.prefs.keep = k; if self.is_live() { live::KEEP.store(self.prefs.days(), std::sync::atomic::Ordering::Relaxed); self.history_again(); } }
                    2 => self.prefs.tick = k,
                    3 => self.prefs.quiet = k,
                    9 => self.prefs.updates = k,
                    10 => self.prefs.point = k == 1,
                    // Shown at once: what is kept here is English, and only what is drawn is translated.
                    11 => { self.prefs.lang = (k as usize).checked_sub(1).and_then(|i| Lang::ALL.get(i)).copied(); self.speak(); }
                    4 => {
                        if !self.is_live() { (self.always.on, self.always.runs, self.always.paused) = (k == 1, k == 1, false); return; }
                        let done = if k == 0 { crate::tray::turn_off() } else if self.always.runs && self.always.on { crate::tray::go_on() } else { crate::tray::turn_on() };
                        self.always = crate::tray::state();
                        // It needs a moment to come or go.
                        if done { (self.always.runs, self.always.paused) = (k == 1, false); }
                        self.always.failed = !done;
                        return;
                    }
                    _ => self.prefs.tell = k,
                }
                self.after.push(After::Save);
            }
            Act::Problems(k) => {
                self.notice = None;
                match k {
                    0 => { self.problems = Some(Problems::read(false)); self.scroll = 0.0; }
                    1 => { self.problems = None; self.scroll = 0.0; }
                    2 => if let Some(p) = &self.problems { self.after.push(After::Copy(p.report.clone())); self.notice_copied(5); }
                    _ => { let done = if k == 3 { crate::problems::clear() } else { crate::problems::set_on(k == 4) }; self.problems = Some(Problems::read(!done)); self.copied = None; }
                }
            }
            Act::Legal(on) => { self.legal = on.then(|| (0, vec![])); self.scroll = 0.0; }
            Act::Extensions => {
                self.scroll = 0.0;
                if self.addons.take().is_none() {
                    self.addon_status.clear();
                    if self.is_live() {
                        self.addons = Some(vec![]);
                        self.addon_status = "Reading extension details…".into();
                        self.ask(Ask::Extensions);
                    } else { self.addons = Some(vec![crate::extensions::sample()]); }
                }
            }
            Act::Manage(i) => {
                if let Some(e) = self.addons.as_ref().and_then(|v| v.get(i)) {
                    self.addon_status = if !self.is_live() { "Demo only. No browser opened.".into() }
                        else if e.open() { format!("Check the profile in {:?} before making changes.", e.browser) }
                        else { format!("Open {} in {:?} to manage extensions.", e.browser.page(), e.browser) };
                    self.scroll = 0.0;
                }
            }
            Act::Web => self.after.push(After::Web),
            Act::Check => {
                if !self.is_live() { self.notice = Some("This is a demo: Shimatsu doesn't go online.".into()); return; }
                if !matches!(self.update, Some(live::Up::Checking | live::Up::Fetching)) { self.update = Some(live::Up::Checking); self.ask(Ask::Check(false)); }
            }
            Act::Install => {
                let Some(live::Up::Newer(r, _)) = self.update.clone() else { return };
                if self.busy() { self.notice = Some("Shimatsu is busy. Install the update once it's done.".into()); return; }
                // The portable one isn't installed: its page has the new file.
                if crate::setup::portable().is_some() || r.setup.is_none() || r.sig.is_none() { self.after.push(After::Release(r.page)); } else { self.ask(Ask::Fetch(r)); }
            }
            Act::PickSetup => { if !self.busy() { self.after.push(After::PickSetup); } }
            Act::WatchDone => self.ask(Ask::WatchDone),
            Act::WatchCancel => self.ask(Ask::WatchCancel),
            Act::DropRecord(i) => { if let Some(f) = self.records.get(i).map(|r| r.file.clone()) { self.drop_list(f); } }
            Act::DropList => { if let Some(f) = self.watched.as_ref().map(|w| w.rec.file.clone()) { self.drop_list(f); } }
            Act::ShowRecord(i) => { if let Some(r) = self.records.get(i) { if !self.busy() { let f = r.file.clone(); self.notice = None; self.open_list(f); } } }
            Act::TakeBack if self.is_live() => {
                let Some(w) = self.watched.clone() else { return };
                // Installed: removed the usual way, its own uninstaller first. Otherwise all it brought goes into the box.
                match w.program.as_ref().map(|p| (p, self.real.iter().position(|r| r.keys == p.keys && r.from == p.from))) {
                    // Other programs need it: not here either, as on the Programs page.
                    Some((p, Some(i))) if self.progs.iter().any(|q| q.real == Some(i) && !Self::tickable(q)) => self.notice = Some(format!("Other programs need {}, so it stays.", p.name)),
                    Some((_, Some(i))) => { self.watched = None; self.opening = None; self.begin(vec![format!("#{i}")]); }
                    // Installed, but not in the list. Never by force: its own uninstaller goes first.
                    Some((p, None)) if p.hidden.is_some() => self.notice = Some(format!("Windows' own list leaves {} out, so it stays.", p.name)),
                    Some((p, None)) => { self.notice = Some(format!("Shimatsu's list doesn't have {} yet. Wait a moment, then press it again.", p.name)); self.ask(Ask::List); self.open_list(w.rec.file.clone()); }
                    None => { self.watched = None; self.round = vec![w.rec.setup_name()]; self.stage = Some(Stage::Finding("Looking at what it brought".into())); self.ask(Ask::TakeBack(w.rec.file.clone())); }
                }
            }
            Act::KeepIt if self.is_live() => { self.watched = None; self.opening = None; self.witems.clear(); self.wsel = None; self.scroll = 0.0; }
            Act::TakeBack | Act::KeepIt | Act::Setup(_) | Act::Nothing | Act::No => {}
        }
    }
    /// In demo mode removing is only shown: the rows go, nothing else happens. For real, the worker removes them
    /// and the rows go afterwards, for the ones that really went.
    fn begin(&mut self, keys: Vec<String>) {
        if self.busy() || keys.is_empty() { return; }
        if self.kept && self.is_live() { self.notice = Some("One moment: Shimatsu is checking the list first. Then press it again.".into()); return; }
        if let Some(l) = &self.live {
            // Shimatsu can't go on working while it's being removed, so that's a job of its own.
            let own = |p: &Prog| p.real.and_then(|i| self.real.get(i)).is_some_and(|p| crate::setup::is_me(&p.remove));
            if self.progs.iter().any(|p| keys.contains(&p.key) && own(p)) {
                if keys.len() == 1 { self.after.push(After::RemoveMe); } else { self.notice = Some("Shimatsu itself has to go on its own. Untick it, and remove it last.".into()); self.page = Page::Programs; for p in self.progs.iter_mut() { if p.name == "Shimatsu" { p.ticked = false; } } }
                return;
            }
            let progs: Vec<shimatsu_list::Program> = keys.iter().filter_map(|k| self.progs.iter().find(|p| &p.key == k)).filter_map(|p| p.real).filter_map(|i| self.real.get(i).cloned()).collect();
            if progs.is_empty() { return; }
            self.round = progs.iter().map(|p| p.name.clone()).collect();
            l.stop.store(false, std::sync::atomic::Ordering::Relaxed);
            self.stopping = false;
            self.notice = None;
            self.stage = Some(Stage::Looking(self.round[0].clone()));
            l.ask(Ask::Remove(progs, self.prefs.quiet, self.prefs.point));
            return;
        }
        self.queue = keys;
        self.removed = 0;
        self.stopping = false;
        self.next();
    }
    fn next(&mut self) {
        if self.stopping && !self.is_live() { self.queue.clear(); }
        if self.queue.is_empty() {
            self.going = None;
            if std::mem::take(&mut self.left_after) { self.page = Page::Leftovers; self.scroll = 0.0; }
            return;
        }
        let key = self.queue.remove(0);
        if self.smooth { self.going = Some(Going { key, t: 0.0 }); } else { self.gone(&key); self.next(); }
    }
    fn gone(&mut self, key: &str) {
        if let Some(i) = self.progs.iter().position(|p| p.key == key) {
            let p = self.progs.remove(i);
            if !self.is_live() { self.history.insert(0, Past { color: p.color, name: p.name, what: "Uninstalled, with its leftovers".into(), bytes: p.bytes, left: "30 days left".into(), job: None, things: vec![] }); }
            if self.sel >= i && self.sel > 0 { self.sel -= 1; }
            self.sel = self.sel.min(self.progs.len().saturating_sub(1));
        }
        self.removed += 1;
    }
    /// Time passes, `dt` seconds.
    /// The small things that move for a moment: a page sliding in, a switch, a button lighting up, petals after a clean-up.
    fn flair(&self) -> bool {
        let young = |t: Option<std::time::Instant>, s: f32| t.is_some_and(|t| t.elapsed().as_secs_f32() < s);
        self.life.is_some() && self.smooth && (young(self.page_at, 0.4) || young(self.party, 2.5) || (matches!(self.hover, Act::Page(_)) || self.lights()) && self.hover_at.elapsed().as_secs_f32() < 0.2
            || self.page == Page::Startup && self.knobs.iter().zip(&self.starts).any(|(k, s)| (k - s.on as u8 as f32).abs() > 0.01))
    }
    /// Is the mouse on a button?
    fn lights(&self) -> bool { !matches!(self.hover, Act::No | Act::Pick(_) | Act::Item(..) | Act::WRow(_) | Act::HRow(_) | Act::Start(_) | Act::Find) }
    /// How lit what's under the mouse is, 0 to 255.
    fn heat(&self) -> u32 { if self.life.is_none() || !self.smooth { 255 } else { (crate::scene::ease(self.hover_at.elapsed().as_secs_f32() / 0.16) * 255.0) as u32 } }
    /// The title bar lives while the window is in front.
    pub fn breathing(&self) -> bool { self.life.is_some() && self.smooth && self.focused }
    /// Draws only the title bar again, over what is there.
    pub fn breathe(&mut self) {
        let t = self.t();
        let n = self.hits.len();
        let top = self.p(TOP);
        let all = R::new(0, 0, self.cv.w, top);
        let old = self.cv.clip(all);
        self.cv.fill(all, t.bg);
        // It says nothing new.
        let listen = std::mem::take(&mut self.cv.listen);
        self.title_bar();
        self.cv.listen = listen;
        self.cv.unclip(old);
        self.hits.truncate(n);
    }
    pub fn step(&mut self, dt: f32) {
        let to = 1.0 - (-dt * 18.0).exp();
        for (k, s) in self.knobs.iter_mut().zip(&self.starts) { let on = s.on as u8 as f32; *k += (on - *k) * to; if (*k - on).abs() < 0.012 { *k = on; } }
        let Some(g) = self.going.as_mut() else { return };
        g.t += dt;
        let end = if self.theme == 0 { CUT } else { SWEEP } + CLOSE;
        if g.t >= end { let k = g.key.clone(); self.gone(&k); self.going = None; self.next(); }
    }

    // ---- input ----

    pub fn at(&self, x: i32, y: i32) -> Option<Act> { self.hits.iter().rev().find(|(r, _)| r.has(x, y)).map(|(_, a)| *a) }
    pub fn mouse_move(&mut self, x: i32, y: i32) -> bool {
        self.mouse = (x, y);
        let h = self.at(x, y).unwrap_or(Act::No);
        let c = h != self.hover;
        if c { self.hover_at = std::time::Instant::now(); }
        self.hover = h;
        c
    }
    /// For pictures in trials: the mouse has rested here a while.
    #[cfg(feature = "try")]
    pub fn rest(&mut self, x: i32, y: i32) { self.mouse_move(x, y); self.hover_at = std::time::Instant::now() - std::time::Duration::from_secs(2); }
    /// For pictures in trials: the middle of what does this.
    pub fn spot(&self, a: Act) -> Option<(i32, i32)> { self.hits.iter().rev().find(|(_, x)| *x == a).map(|(r, _)| (r.x + r.w / 2, r.y + r.h / 2)) }
    /// The right mouse button let go here: a menu for what is under it, picked first as a click would.
    pub fn right_click(&mut self, x: i32, y: i32) {
        self.menu = None;
        let under = self.hits.iter().rev().filter(|(_, a)| !matches!(a, Act::Menu(_) | Act::MenuClose)).find(|(r, _)| r.has(x, y)).map(|(_, a)| *a);
        let Some(a) = under else { return };
        match a {
            Act::Pick(i) | Act::Tick(i) if self.page == Page::Programs => self.sel = i,
            Act::Item(g, i) | Act::ItemTick(g, i) => self.item = (g, i),
            Act::WRow(i) => self.wsel = Some(i),
            Act::Start(i) => self.start = i,
            _ => {}
        }
        self.open_menu(a, x, y, None);
    }
    /// The menu key, or Shift+F10: the menu for what is picked on this page.
    pub fn menu_key(&mut self) {
        if let Some(a) = self.keyboard.filter(|a| self.spot(*a).is_some()) {
            if let Some((x, y)) = self.spot(a) {
                self.right_click(x, y);
                if let Some(m) = &mut self.menu { m.sel = Some(0); }
                return;
            }
        }
        let a = match self.page {
            Page::Programs if self.shown().contains(&self.sel) => Act::Pick(self.sel),
            Page::Leftovers if !self.groups.is_empty() && self.cleaned.is_none() => Act::Item(self.item.0, self.item.1),
            Page::Watch if self.watched.is_some() => match self.wsel { Some(i) => Act::WRow(i), None => return },
            _ => return,
        };
        let full = self.cv.full();
        let (x, y) = if full.has(self.mouse.0, self.mouse.1) { self.mouse } else { (full.w / 3, full.h / 3) };
        self.open_menu(a, x, y, Some(0));
    }
    fn open_menu(&mut self, a: Act, x: i32, y: i32, sel: Option<usize>) {
        if self.busy() { return; }
        let mut items: Vec<(String, Act)> = vec![];
        let disk = |place: &str| if std::path::Path::new(place).is_dir() { tr("Open folder") } else { tr("Show in Explorer") };
        match a {
            Act::Pick(i) | Act::Tick(i) if self.page == Page::Programs => {
                let Some(p) = self.progs.get(i).cloned() else { return };
                // Uninstall stays first, where it always was; Hide comes after the ticking.
                if self.filter != HIDDEN && Self::tickable(&p) {
                    items.push((fill("Uninstall {name}", &[("name", &p.name)]), Act::UninstallOne));
                    items.push((if p.ticked { tr("Untick").into() } else { tr("Tick, to uninstall several").into() }, Act::Tick(i)));
                }
                if !self.busy() && !self.loading { items.push((if self.filter == HIDDEN { tr("Show in All") } else { tr("Hide from All") }.into(), Act::Visibility(i))); }
                if !p.folder.is_empty() && self.is_live() { items.push((tr("Open its folder").into(), Act::Open(0))); items.push((tr("Copy where it is").into(), Act::Copy(0))); }
                items.push((tr("Copy its name").into(), Act::Copy(3)));
            }
            Act::Item(g, i) | Act::ItemTick(g, i) => {
                let Some(it) = self.groups.get(g).and_then(|gr| gr.items.get(i)).cloned() else { return };
                if !it.locked { items.push((if it.ticked { tr("Untick").into() } else { tr("Tick, to clean it up").into() }, Act::ItemTick(g, i))); }
                if it.folder && self.is_live() { items.push((disk(&it.place).into(), Act::Open(1))); }
                if self.is_live() && regkey(&it.place).is_some() { items.push((tr("Open in Registry Editor").into(), Act::Regedit(1))); }
                items.push((tr("Copy where it is").into(), Act::Copy(1)));
            }
            Act::WRow(i) => {
                let Some(it) = self.witems.get(i).cloned() else { return };
                if it.folder { items.push((disk(&it.place).into(), Act::Open(2))); }
                if regkey(&it.place).is_some() { items.push((tr("Open in Registry Editor").into(), Act::Regedit(2))); }
                items.push((tr("Copy where it is").into(), Act::Copy(2)));
            }
            Act::HRow(i) | Act::Undo(i) | Act::Erase(i) => {
                items.push((tr("Undo, bring it back").into(), Act::Undo(i)));
                items.push((if self.opened == Some(i) { tr("Hide what's in it") } else { tr("Show what's in it") }.into(), Act::HRow(i)));
                items.push((tr("Delete it for good…").into(), Act::Erase(i)));
            }
            Act::Start(i) => {
                let Some(s) = self.starts.get(i).cloned() else { return };
                if !s.locked { items.push((if s.on { tr("Turn off").into() } else { tr("Turn on").into() }, Act::Start(i))); }
                if let Some(e) = &s.entry {
                    if !e.gone && !e.path.is_empty() { items.push((tr("Show its file in Explorer").into(), Act::Open(3))); }
                    items.push((tr("Copy where it is").into(), Act::Copy(4)));
                }
                if items.is_empty() { return; }
            }
            Act::ShowRecord(i) => { items.push((tr("Show what came with it").into(), Act::ShowRecord(i))); if self.is_live() { items.push((tr("Delete this list").into(), Act::DropRecord(i))); } }
            _ => return,
        }
        self.menu = Some(Menu { x, y, items, sel });
    }
    /// "Copied" for a moment is the clipboard's own business; here it's said once.
    /// Is this the one some of which is in the way of something newer?
    fn swaps(&self, job: &str) -> bool { self.clash.as_ref().is_some_and(|c| job.split('|').any(|j| c.split('|').any(|k| k == j))) }
    /// The whole list, whatever the search or the filter shows.
    pub fn save_list(&mut self, file: &str) {
        let name = std::path::Path::new(file).file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        self.notice = Some(match std::fs::write(file, crate::save::words(file, &self.progs, &self.real)) {
            Ok(()) => format!("All {} programs are saved in {name}.", self.progs.len()),
            Err(e) => { live::trouble(crate::problem_list::Problem::ListSave); match e.raw_os_error() { Some(32) => "It couldn't be saved: another program has that file open.".into(), Some(5) => "It couldn't be saved: Windows doesn't let you write there.".into(), Some(112) => "It couldn't be saved: the drive is full.".into(), _ => "The list couldn't be saved there. Try another folder.".into() } }
        });
    }
    /// Another program had the clipboard.
    pub fn not_copied(&mut self) { self.copied = None; self.notice = Some("It couldn't be copied: another program is using the clipboard. Try again.".into()); }
    fn notice_copied(&mut self, k: u8) { self.copied = Some((k, std::time::Instant::now())); }
    /// Empties the box of what has been there longer than the setting says.
    /// The daily look for a newer Shimatsu, if Settings says so and it's been a day. It only tells.
    pub fn daily(&mut self) {
        let now = unix();
        if !self.is_live() || !crate::update::due(self.prefs.updates == 0, self.prefs.checked, now) { return; }
        self.prefs.checked = now;
        self.ask(Ask::Check(true));
        self.after.push(After::Save);
    }
    pub fn tidy(&self) { live::KEEP.store(self.prefs.days(), std::sync::atomic::Ordering::Relaxed); self.ask(Ask::Tidy); }
    pub fn mouse_down(&mut self, x: i32, y: i32) { self.keyboard = None; self.press = self.at(x, y); if self.press != Some(Act::Find) { self.finding = false; } if self.menu.is_some() && !matches!(self.press, Some(Act::Menu(_))) { self.menu = None; self.press = None; } }
    pub fn mouse_up(&mut self, x: i32, y: i32) {
        let a = self.at(x, y);
        if let (Some(p), Some(a)) = (self.press.take(), a) { if p == a { self.act(a); } }
    }
    pub fn wheel(&mut self, lines: f32) {
        if self.details.is_some_and(|r| r.has(self.mouse.0, self.mouse.1)) && self.detail_room > 0.0 {
            self.detail_by(-lines * 84.0);
        } else { self.scroll = (self.scroll - lines * 43.0 * 3.0).clamp(0.0, self.room); }
    }
    fn detail_by(&mut self, lines: f32) { self.detail_offset = (self.detail_offset + lines).clamp(0.0, self.detail_room); }
    fn detail_start(&mut self, id: Act) -> i32 {
        self.wrapping_details = true;
        if self.detail_of != Some(id) { self.detail_of = Some(id); self.detail_offset = 0.0; }
        self.p(self.detail_offset)
    }
    fn detail_end(&mut self, pane: R, end: i32, bottom: i32) {
        self.wrapping_details = false;
        if pane.right() <= 0 { return; }
        self.details = Some(pane);
        self.detail_room = (self.detail_offset + (end + self.p(10.0) - bottom) as f32 / self.cv.scale).max(0.0);
        if self.detail_room < 1.0 { self.detail_room = 0.0; return; }
        let track = (bottom - pane.y - self.p(18.0)).max(1);
        let h = ((track as f32).powi(2) / (track + self.p(self.detail_room)) as f32) as i32;
        let h = h.max(self.p(20.0)).min(track);
        let y = pane.y + self.p(9.0) + ((track - h) as f32 * (self.detail_offset / self.detail_room).min(1.0)) as i32;
        self.cv.round(R::new(pane.right() - self.p(7.0), y, self.p(4.0), h), self.p(2.0), self.t().accent);
    }
    /// The page ended at `end`, with `bottom` as the last line that can be seen: how far it can be scrolled.
    fn ends(&mut self, end: i32, bottom: i32) { self.room = (self.scroll + (end - bottom) as f32 / self.cv.scale).max(0.0); }
    /// The search box is only where it finds something.
    fn can_find(&self) -> bool { matches!(self.page, Page::Programs | Page::History | Page::Startup) && !self.side }
    pub fn stops(&self) -> impl Iterator<Item = (R, Act)> + '_ {
        self.hits.iter().copied().filter(|(r,a)| r.w > 0 && r.h > 0 &&
            !matches!(a, Act::No | Act::Nothing | Act::MenuClose) &&
            self.menu.is_some() == matches!(a, Act::Menu(_)))
    }
    pub fn tab(&mut self, reverse: bool) {
        self.finding = false;
        if self.menu.is_some() { self.key(if reverse { 0x26 } else { 0x28 }, false); return; }
        // Each once, in the order drawn: a control hit twice would otherwise hold Tab between its two places.
        let mut list: Vec<Act> = vec![];
        for (_, a) in self.stops() { if !list.contains(&a) { list.push(a); } }
        if list.is_empty() { self.keyboard = None; return; }
        let at = list.iter().position(|a| self.keyboard == Some(*a));
        let next = if reverse { (at.unwrap_or(0) + list.len() - 1) % list.len() } else { at.map_or(0, |i| (i+1) % list.len()) };
        self.keyboard = Some(list[next]);
    }
    fn focus_mark(&mut self) {
        if self.menu.is_some() { return; }
        let Some(a) = self.keyboard else { return };
        let found = self.stops().find(|(_, act)| *act == a);
        let Some((r, _)) = found else { self.keyboard = None; return };
        let e = self.p(2.0).max(2);
        let c = self.t().accent_ink;
        for (r, ink) in [(r.inset(1), self.t().bg), (r.inset(1 + e), c)] {
            if r.h <= 2 * e || r.w <= 2 * e { continue; }
            for y in [r.y, r.bottom() - e] { self.cv.fill(R::new(r.x, y, r.w, e), ink); }
            for x in [r.x, r.right() - e] { self.cv.fill(R::new(x, r.y, e, r.h), ink); }
        }
    }
    pub fn key(&mut self, k: u32, ctrl: bool) {
        if let Some(m) = self.menu.as_mut() {
            let n = m.items.len();
            match k {
                0x26 => m.sel = Some(m.sel.map_or(n - 1, |s| (s + n - 1) % n)),
                0x28 => m.sel = Some(m.sel.map_or(0, |s| (s + 1) % n)),
                0x0D | 0x20 => { if let Some(s) = m.sel { self.act(Act::Menu(s)); } }
                0x1B => self.menu = None,
                _ => {}
            }
            return;
        }
        if matches!(k, 0x0D | 0x20) && !self.finding {
            if let Some(a) = self.keyboard {
                if self.stops().any(|(_, x)| x == a) {
                    self.keyboard = None;
                    let (was, asked) = (self.number(a), self.sure.is_some());
                    self.act(a);
                    self.hold(a, was, asked);
                }
                return;
            }
        }
        // Only the list of programs has a row of its own for the arrows. Elsewhere the keyboard would be nowhere, and a reader would say nothing.
        if k == 0x1B || self.page == Page::Programs && matches!(k, 0x26 | 0x28 | 0x21..=0x24) { self.keyboard = None; }
        match k {
            0x21 | 0x22 if ctrl && self.details.is_some() => self.detail_by(if k == 0x21 { -240.0 } else { 240.0 }),
            0x46 if ctrl => self.finding = self.can_find(), // Ctrl+F
            // F5 reads the list again, for what was installed meanwhile.
            0x74 if self.is_live() && !self.busy() && !self.loading => match self.page {
                Page::Programs => { self.loading = true; self.notice = None; self.ask(Ask::List); }
                Page::Startup => self.ask(Ask::Startup),
                Page::Watch => self.ask(Ask::Records),
                _ => {}
            },
            0x31..=0x36 if ctrl => self.act(Act::Page(PAGES[(k - 0x31) as usize].0)),
            0x53 if ctrl && self.page == Page::Programs => self.act(Act::SaveList), // Ctrl+S
            0x1B if self.sure.is_some() => self.sure = None,
            0x1B if self.side => self.side = false,
            0x1B => { if self.finding || !self.find.is_empty() { self.finding = false; self.find.clear(); } else if self.busy() { self.stopping = true; } }
            0x26 | 0x28 if self.page == Page::Programs => {
                let s = self.shown();
                if let Some(at) = s.iter().position(|&i| i == self.sel).or(Some(0)) {
                    let n = if k == 0x26 { at.saturating_sub(1) } else { (at + 1).min(s.len().saturating_sub(1)) };
                    if let Some(&i) = s.get(n) { self.sel = i; self.follow_keys(); }
                }
            }
            0x20 if self.page == Page::Programs && !self.finding => self.act(Act::Tick(self.sel)),
            0x2E if self.page == Page::Programs && !self.finding && self.keyboard.is_none() => self.act(Act::UninstallOne),
            // Page up and down, the end and the beginning.
            0x21 => self.wheel(4.0),
            0x22 => self.wheel(-4.0),
            0x23 => self.scroll = self.room,
            0x24 => self.scroll = 0.0,
            _ => {}
        }
    }
    pub fn typed(&mut self, c: char) {
        if !self.finding { return; }
        match c { '\u{8}' => { self.find.pop(); } c if !c.is_control() && self.find.chars().count() < 60 => self.find.push(c), _ => {} }
        self.scroll = 0.0;
        self.follow();
    }
    /// The program in the side pane is always one in the list.
    fn follow(&mut self) { let s = self.shown(); if !s.contains(&self.sel) { if let Some(&f) = s.first() { self.sel = f; } } }

    // ---- drawing ----

    pub fn hit(&mut self, r: R, a: Act) {
        let seen = r.and(self.cv.clip_rect());
        if seen.w > 0 && seen.h > 0 { self.hits.push((seen, a)); }
        // A reader is told of what has scrolled out of sight, too.
        if self.cv.listen { self.cv.heard.push(Heard::Hit(a, r, if seen.w > 0 && seen.h > 0 { seen } else { R::default() }, None)); }
    }
    /// A button that isn't drawn while a part of it would be out of sight: a reader is told of it, and it scrolls there.
    fn out_of_sight(&mut self, r: R, a: Act, label: &str) { if self.cv.listen { self.cv.heard.push(Heard::Hit(a, r, R::default(), Some(label.to_string()))); } }
    pub fn hot(&self, a: Act) -> bool { self.hover == a }

    pub fn render(&mut self) {
        self.draw();
        if self.foot_want != self.foot_more { self.foot_more = self.foot_want; self.draw(); }
        if self.detail_offset > self.detail_room + 0.5 { self.detail_offset = self.detail_room; self.draw(); }
        // The page got shorter: not below its end.
        if self.scroll > self.room + 0.5 { self.scroll = self.room; self.draw(); }
    }
    fn draw(&mut self) {
        #[cfg(test)]
        crate::gfx::drawn();
        self.hits.clear();
        self.cv.heard.clear();
        self.cv.hush = 0;
        (self.foot_said, self.head_said) = Default::default();
        self.labels.clear();
        self.tips.clear();
        self.detail_room = 0.0;
        self.foot_want = 0;
        self.details = None;
        self.room = 0.0;
        let t = self.t();
        let full = self.cv.full();
        self.cv.fill(full, t.bg);
        self.title_bar();
        self.rail();
        let (top, rail) = (self.p(TOP), self.rail_w());
        let main = R::new(rail, top, full.w - rail, full.h - top);
        // Rounded at the top left only: the other corners are outside the window.
        let r = self.p(9.0);
        self.cv.boxed(R::new(main.x, main.y, main.w + r * 2, main.h + r * 2), r, t.surface, t.line);
        let area = R::new(main.x + 1, main.y + 1, main.w - 1, main.h - 1);
        let old = self.cv.clip(area);
        // A page comes in from the side and out of the dark.
        let come = self.page_at.filter(|_| self.life.is_some() && self.smooth).map_or(1.0, |t| crate::scene::ease(t.elapsed().as_secs_f32() / 0.34));
        let keep = (come < 0.995).then(|| self.cv.grab(area));
        let main = R::new(main.x + (self.p(34.0) as f32 * (1.0 - come)) as i32, main.y, main.w, main.h);
        let first = self.hits.len();
        self.narrow = false;
        match self.page {
            Page::Programs => self.programs(main),
            Page::Leftovers => self.leftovers(main),
            Page::Watch => self.watch(main),
            Page::History => self.history_page(main),
            Page::Startup => self.startup(main),
            Page::Settings if self.addons.is_some() => self.extensions(main),
            Page::Settings if self.problems.is_some() => self.problems_page(main),
            Page::Settings if self.legal.is_some() => self.legal_page(main),
            Page::Settings => self.settings(main),
        }
        // Wide enough again, or a page without a pane: the list and its pane side by side.
        if !self.narrow { self.side = false; }
        // What has scrolled away under the title bar can't be pressed there: Close stays Close.
        for h in self.hits[first..].iter_mut() { h.0 = h.0.and(area); }
        if let Some(k) = keep { self.cv.veil(k, (come * 255.0) as u32); }
        // Petals after a clean-up.
        if let Some(s) = self.party.filter(|_| self.life.is_some() && self.smooth).map(|t| t.elapsed().as_secs_f32()) {
            let (x, y, w) = (main.x as f32, main.y as f32, main.w as f32);
            crate::scene::burst(&mut self.cv, t, (x + w * 0.12, y + main.h as f32 * 0.42), (x + w * 0.62, y + main.h as f32 * 0.2), s, 110);
        }
        self.cv.unclip(old);
        self.focus_mark();
        self.cv.hush = 1;
        self.draw_tip();
        self.draw_menu();
        self.cv.hush = 0;
    }
    /// The full text of something shortened, under it, once the mouse has rested on it.
    fn tip(&mut self, r: R, s: &str) { self.tips.push((r, s.to_string())); }
    fn draw_tip(&mut self) {
        if !self.tippable() || self.hover_at.elapsed().as_secs_f32() < TIP { return; }
        let (mx, my) = self.mouse;
        let Some((r, s)) = self.tips.iter().rev().find(|(r, _)| r.has(mx, my)).cloned() else { return };
        let t = self.t();
        let full = self.cv.full();
        let (pad, lh) = (self.p(10.0), self.p(19.0));
        let lines = self.cv.wrap(F::Small, &s, self.p(560.0).min(full.w - pad * 4), 5);
        let w = lines.iter().map(|l| self.cv.width(F::Small, l)).max().unwrap_or(0) + pad * 2;
        let h = lh * lines.len() as i32 + pad;
        let x = (mx + self.p(4.0)).min(full.right() - w - self.p(6.0)).max(0);
        let y = if r.bottom() + h + self.p(4.0) < full.bottom() { r.bottom() + self.p(4.0) } else { (r.y - h - self.p(4.0)).max(0) };
        let b = R::new(x, y, w, h);
        self.cv.boxed(b, self.p(5.0), t.raised, t.line_strong);
        for (i, l) in lines.iter().enumerate() { self.cv.text(F::Small, R::new(x + pad, y + pad / 2 + i as i32 * lh, w - pad * 2, lh), t.ink, l); }
    }
    fn draw_menu(&mut self) {
        let Some(m) = self.menu.clone() else { return };
        let t = self.t();
        let full = self.cv.full();
        self.hit(full, Act::MenuClose);
        let (ih, padx, e) = (self.p(34.0), self.p(14.0), self.p(5.0));
        let w = (m.items.iter().map(|(s, _)| self.cv.width(F::Body, s)).max().unwrap_or(0) + padx * 2).max(self.p(190.0));
        let h = ih * m.items.len() as i32 + e * 2;
        let x = m.x.min(full.right() - w - self.p(4.0)).max(0);
        let y = if m.y + h < full.bottom() { m.y } else { (m.y - h).max(0) };
        self.cv.round(R::new(x + self.p(2.0), y + self.p(3.0), w, h), self.p(7.0), blend(0, t.bg, 90));
        self.cv.boxed(R::new(x, y, w, h), self.p(7.0), t.raised, t.line_strong);
        for (k, (label, _)) in m.items.iter().enumerate() {
            let r = R::new(x + e, y + e + k as i32 * ih, w - e * 2, ih);
            let on = self.hot(Act::Menu(k)) || (m.sel == Some(k) && !matches!(self.hover, Act::Menu(_)));
            if on { self.cv.round(r, self.p(4.0), blend(t.accent, t.raised, 40)); }
            self.cv.text(F::Body, R::new(r.x + padx - e, r.y, r.w - padx * 2, ih), t.ink, label);
            self.hit(r, Act::Menu(k));
        }
    }

    fn title_bar(&mut self) {
        let t = self.t();
        let w = self.cv.w;
        let top = self.p(TOP);
        if let Some((a, b, c)) = t.beam {
            let h = self.p(8.0);
            for y in 0..h {
                let f = (y as f32 + 0.5) / h as f32;
                let col = if f > 0.705 { c } else { blend(b, a, (f / 0.7 * 255.0).min(255.0) as u32) };
                self.cv.fill(R::new(0, y, w, 1), col);
            }
        }
        // The mark, then the find box right after it.
        let rail = self.rail_w();
        self.cv.text_c(F::Mark, R::new(0, 0, rail, top), t.accent_ink, "始末");
        let fb = R::new(rail, (top - self.p(34.0)) / 2, self.p(300.0), self.p(34.0));
        let from = fb.right() + self.p(16.0);
        if self.side {
            self.button(fb.x, (top - self.p(36.0)) / 2, false, false, Some(ic::LEFT), tr("Back to the list"), Act::Side(false));
        } else if self.can_find() {
            let edge = if self.finding { t.accent } else { t.line_strong };
            self.cv.boxed(fb, self.p(6.0), t.sunken, edge);
            if self.finding { let e = self.p(1.0); self.cv.boxed(R::new(fb.x + e, fb.y + e, fb.w - e * 2, fb.h - e * 2), self.p(5.0), t.sunken, t.accent); }
            let s = self.p(18.0);
            self.cv.icon(ic::SEARCH, fb.x + self.p(11.0), fb.y + (fb.h - s) / 2, s, t.muted);
            let tx = R::new(fb.x + self.p(39.0), fb.y, fb.w - self.p(50.0), fb.h);
            if self.find.is_empty() {
                let ph = match self.page { Page::Programs => tr("Find a program"), Page::History => tr("Find in History"), _ => tr("Find in Startup") };
                self.cv.text(F::Body, tx, t.muted, ph);
                if self.finding { self.cv.fill(R::new(tx.x, fb.y + self.p(9.0), self.p(1.0).max(1), fb.h - self.p(18.0)), t.ink); }
            } else {
                let used = self.cv.text(F::Body, tx, t.ink, &self.find.clone());
                if self.finding { self.cv.fill(R::new(tx.x + used + 1, fb.y + self.p(9.0), self.p(1.0).max(1), fb.h - self.p(18.0)), t.ink); }
            }
            self.hit(fb, Act::Find);
        }
        // The picture, faded at both ends, never over the find box.
        let (aw, ax) = (self.p(art::W), w - self.p(140.0) - self.p(art::W));
        let theme = self.theme;
        let scale = self.cv.scale;
        let old = self.cv.clip(R::new(from, 0, w - from, top));
        let mut keep = std::mem::take(&mut self.art);
        if let Some(pm) = keep.get(theme, t, scale) {
            let ramp = move |i: i32| { let f = i as f32 / aw as f32; if f < 0.38 { f / 0.38 } else if f > 0.94 { (1.0 - f) / 0.06 } else { 1.0 } };
            art::put(&mut self.cv, pm, ax, 0, &ramp);
        }
        self.art = keep;
        self.cv.unclip(old);
        if let Some(l) = self.life.filter(|_| self.smooth) {
            let free = R::new(from, 0, w - self.p(140.0) - from, top);
            crate::scene::bar(&mut self.cv, t, free, l);
            if self.stage.is_some() || self.watching.is_some() { let h = self.p(2.0).max(2); crate::scene::runner(&mut self.cv, R::new(rail, top - h, w - rail, h), t.accent_ink, l); }
        }
        // Minimize, maximize, close.
        let (bw, bh, y) = (self.p(46.0), self.p(38.0), self.p(6.0));
        let heat = self.heat();
        for (i, (a, path)) in [(Act::Min, ic::MIN), (Act::Max, if self.maximized { ic::RESTORE } else { ic::MAX }), (Act::Close, ic::CLOSE)].into_iter().enumerate() {
            let r = R::new(w - bw * (3 - i as i32), y, bw, bh);
            let hot = self.hot(a);
            if hot { self.cv.fill(r, if a == Act::Close { blend(0xc42b1c, t.bg, heat) } else { blend(blend(t.ink, t.bg, 28), t.bg, heat) }); }
            let s = self.p(15.0);
            let c = if hot && a == Act::Close { 0xffffff } else if self.focused { t.ink } else { t.muted };
            self.cv.icon_w(path, r.x + (r.w - s) / 2, r.y + (r.h - s) / 2, s, c, 1.5);
            self.hit(r, a);
        }
    }

    /// As wide as its longest word needs.
    fn rail_w(&self) -> i32 { PAGES.iter().map(|p| self.cv.width(F::RailOn, tr(p.1)) + self.p(16.0)).max().unwrap_or(0).max(self.p(RAIL)) }
    fn rail(&mut self) {
        let t = self.t();
        let (top, pad, gap) = (self.p(TOP), self.p(6.0), self.p(4.0));
        let w = self.rail_w() - pad * 2;
        let bottom = self.cv.h - pad;
        // When Windows can't fit our minimum height, share the room with Settings.
        let rows = PAGES.len() as i32;
        let ih = self.p(60.0).min((bottom - top - pad - gap * (rows - 1)) / rows).max(1);
        self.cv.open(Role::Tabs, "Shimatsu");
        for (i, (pg, name, path)) in PAGES.into_iter().enumerate() {
            let y = if pg == Page::Settings { bottom - ih } else { top + pad + i as i32 * (ih + gap) };
            let r = R::new(pad, y, w, ih);
            let on = self.page == pg;
            if on { self.cv.round(r, self.p(7.0), t.soft); } else if self.hot(Act::Page(pg)) { let c = blend(blend(t.soft, t.bg, 110), t.bg, self.heat()); self.cv.round(r, self.p(7.0), c); }
            let s = self.p(18.0);
            let block = s + self.p(4.0) + self.p(16.0);
            let iy = y + (ih - block) / 2;
            self.cv.icon(path, pad + (w - s) / 2, iy, s, if on { t.accent_ink } else { t.muted });
            self.cv.text_c(if on { F::RailOn } else { F::Rail }, R::new(pad, iy + s + self.p(4.0), w, self.p(16.0)), if on { t.ink } else { t.muted }, tr(name));
            self.hit(r, Act::Page(pg));
        }
        self.cv.end();
    }

    // ---- shared pieces ----

    pub fn tick(&mut self, x: i32, y: i32, state: u8) {
        let t = self.t();
        let s = self.p(18.0);
        let r = R::new(x, y, s, s);
        if state == 0 {
            let e = (self.p(1.5)).max(1);
            self.cv.round(r, self.p(4.0), t.line_strong);
            self.cv.round(R::new(x + e, y + e, s - e * 2, s - e * 2), self.p(4.0) - e, t.sunken);
        } else {
            self.cv.round(r, self.p(4.0), t.accent);
            let i = self.p(14.0);
            self.cv.icon_w(if state == 1 { ic::CHECK } else { ic::DASH }, x + (s - i) / 2, y + (s - i) / 2, i, t.on_accent, 2.6 * 18.0 / 14.0);
        }
    }
    fn letter(&mut self, x: i32, y: i32, big: bool, c: u32, name: &str) {
        let (s, rad, f) = if big { (self.p(48.0), self.p(10.0), F::LetterBig) } else { (self.p(26.0), self.p(6.0), F::Letter) };
        self.cv.round(R::new(x, y, s, s), rad, c);
        self.cv.text_c(f, R::new(x, y, s, s), 0xffffff, &first(name));
    }
    fn dot(&mut self, x: i32, y: i32, kind: usize, s: f32) {
        let c = kinds(self.t())[kind];
        let s = self.p(s);
        self.cv.round(R::new(x, y - s / 2, s, s), self.p(3.0), c);
    }
    /// A button; returns its width. `main` is filled with the accent.
    pub fn button(&mut self, x: i32, y: i32, small: bool, main: bool, icon: Option<&'static str>, label: &str, a: Act) -> i32 {
        let t = self.t();
        let (h, padx, is) = if small { (self.p(30.0), self.p(12.0), self.p(15.0)) } else { (self.p(36.0), self.p(17.0), self.p(18.0)) };
        let f = if main { F::Bold } else { F::Semi };
        let tw = self.cv.width(f, label);
        let w = padx * 2 + tw + icon.map_or(0, |_| is + self.p(8.0));
        let r = R::new(x, y, w, h);
        let hot = self.hot(a);
        let (bg, edge, ink) = if main { (if hot { blend(0xffffff, t.accent, 30 * self.heat() / 255) } else { t.accent }, t.accent, t.on_accent) } else { (if hot { blend(t.raised, t.surface, self.heat()) } else { t.surface }, if hot { blend(t.accent_ink, t.line_strong, self.heat()) } else { t.line_strong }, t.ink) };
        self.cv.boxed(r, self.p(6.0), bg, edge);
        let mut cx = x + padx;
        if let Some(p) = icon { self.cv.icon(p, cx, y + (h - is) / 2, is, ink); cx += is + self.p(8.0); }
        self.cv.hush += 1;
        self.cv.text(f, R::new(cx, y, tw + 2, h), ink, label);
        self.cv.hush -= 1;
        self.hit(r, a);
        self.reads(label);
        self.labels.push((a, label.to_string()));
        w
    }
    /// The words on what can be pressed there, right after `hit`.
    pub fn reads(&mut self, label: &str) { if let Some(Heard::Hit(.., words)) = self.cv.heard.last_mut() { *words = Some(label.to_string()); } }
    pub fn button_w(&self, small: bool, main: bool, icon: bool, label: &str) -> i32 {
        let (padx, is) = if small { (self.p(12.0), self.p(15.0)) } else { (self.p(17.0), self.p(18.0)) };
        padx * 2 + self.cv.width(if main { F::Bold } else { F::Semi }, label) + if icon { is + self.p(8.0) } else { 0 }
    }
    /// Buttons from the right edge leftwards, in reading order.
    pub fn buttons_right(&mut self, right: i32, y: i32, list: &[(bool, Option<&'static str>, &str, Act)]) -> i32 {
        let gap = self.p(10.0);
        let total: i32 = list.iter().map(|(m, i, l, _)| self.button_w(false, *m, i.is_some(), l)).sum::<i32>() + gap * (list.len() as i32 - 1);
        let left = right - total;
        let mut x = left;
        for (m, i, l, a) in list { x += self.button(x, y, false, *m, *i, l, *a) + gap; }
        left
    }
    fn tag(&mut self, x: i32, cy: i32, s: &str, warn: bool) -> i32 {
        let t = self.t();
        let c = if warn { t.warn } else { t.muted };
        let w = self.cv.width(F::Tag, s) + self.p(12.0);
        let h = self.p(19.0);
        let r = R::new(x, cy - h / 2, w, h);
        self.cv.boxed(r, self.p(4.0), self.t().surface, c);
        self.cv.text_c(F::Tag, r, c, s);
        w
    }
    /// An icon and wrapped text beside it. Returns the height used.
    fn note(&mut self, x: i32, y: i32, w: i32, path: &'static str, c: u32, s: &str, f: F) -> i32 {
        let t = self.t();
        let is = self.p(18.0);
        self.cv.icon(path, x, y + self.p(1.0), is, c);
        self.para(x + is + self.p(10.0), y, w - is - self.p(10.0), s, f, t.ink, 1.45)
    }
    /// Wrapped text. Returns the height used.
    pub fn para(&mut self, x: i32, y: i32, w: i32, s: &str, f: F, c: u32, lh: f32) -> i32 {
        let size = match f { F::Say => 15.5, F::Small | F::Code => 13.0, _ => 14.0 };
        let line = self.p(size * lh);
        let lines = self.cv.wrap(f, s, w, if self.wrapping_details { 512 } else { 8 });
        self.cv.aloud(R::new(x, y, w, line * lines.len() as i32), Role::Text, s);
        self.cv.hush += 1;
        for (i, l) in lines.iter().enumerate() { self.cv.text(f, R::new(x, y + i as i32 * line, w, line), c, l); }
        self.cv.hush -= 1;
        line * lines.len() as i32
    }
    pub fn sep(&mut self, x: i32, y: i32, w: i32) { let c = self.t().line; self.cv.fill(R::new(x, y, w, self.p(1.0).max(1)), c); }
    fn foot_h(&self) -> i32 { self.p(FOOT) + self.foot_more }
    fn foot(&mut self, r: R) -> R {
        let t = self.t();
        let h = self.foot_h();
        let f = R::new(r.x, r.bottom() - h, r.w, h);
        self.cv.fill(f, t.raised);
        self.sep(f.x, f.y, f.w);
        f
    }
    /// Two lines at the left of a footer: a sentence with what is between `<b>` and `</b>` in bold, and a muted second
    /// line. Up to `right`, where the buttons begin.
    fn foot_text(&mut self, f: R, right: i32, first: &str, second: &str) {
        let t = self.t();
        let x = f.x + self.p(PAD);
        let w = (right - self.p(16.0) - x).max(0);
        let lh = self.p(20.0);
        // A long second line goes on below, in smaller letters. Where that needs more room, the foot grows: a question
        // before something goes has to be read whole.
        let small = self.p(17.0);
        let more = if self.cv.width(F::Body, second) > w { self.cv.wrap(F::Small, second, w, 12) } else { vec![] };
        // The words of the first line without the signs, and which of the letters are bold.
        let (mut plain, mut bold) = (String::new(), vec![]);
        for (i, part) in first.split("<b>").enumerate() {
            let (b, rest) = if i == 0 { ("", part) } else { part.split_once("</b>").unwrap_or((part, "")) };
            if !b.is_empty() { bold.push(plain.len()..plain.len() + b.len()); }
            plain += b;
            plain += rest;
        }
        let heads = if self.cv.width(F::Bold, &plain) > w { self.cv.wrap(F::Bold, &plain, w, 12) } else if plain.is_empty() { vec![] } else { vec![plain.clone()] };
        let tall = lh * heads.len() as i32 + if second.is_empty() { 0 } else if more.is_empty() { lh } else { small * more.len() as i32 };
        self.foot_want = self.foot_want.max((tall + self.p(8.0) - self.p(FOOT)).clamp(0, self.cv.h / 3));
        let mut y = f.y + (f.h - tall) / 2;
        self.foot_said = format!("{plain}{}{second}", if plain.is_empty() || second.is_empty() { "" } else if plain.ends_with(['.', '?', '!', '…', '。', '？']) { " " } else { ". " });
        self.cv.aloud(R::new(x, y, w, tall), Role::Text, &plain);
        self.cv.aloud(R::new(x, y + lh * heads.len() as i32, w, lh), Role::Text, second);
        self.cv.hush += 1;
        let mut from = 0;
        for l in &heads {
            let start = plain[from..].find(l.as_str()).map_or(from, |k| from + k);
            let (mut at, mut i) = (0, 0);
            while i < l.len() {
                let on = bold.iter().find(|b| b.contains(&(start + i)));
                let end = match on { Some(b) => b.end, None => bold.iter().map(|b| b.start).filter(|b| *b > start + i).min().unwrap_or(usize::MAX) };
                let end = end.saturating_sub(start).min(l.len());
                at += self.cv.text(if on.is_some() { F::Bold } else { F::Body }, R::new(x + at, y, w - at, lh), t.ink, l.get(i..end).unwrap_or(""));
                i = end.max(i + 1);
            }
            from = (start + l.len()).min(plain.len());
            y += lh;
        }
        if more.is_empty() { self.cv.text(F::Body, R::new(x, y, w, lh), t.muted, second); }
        for l in &more { self.cv.text(F::Small, R::new(x, y, w, small), t.muted, l); y += small; }
        self.cv.hush -= 1;
    }
    fn pane(&mut self, main: R) -> (R, R) {
        let t = self.t();
        let pw = self.p(PANE);
        self.narrow = main.w - pw < self.p(MIN_LIST);
        // Something going on is followed in the list's foot.
        if self.busy() || self.stage.is_some() { self.side = false; }
        if self.narrow {
            // Too narrow for both: the list, or what is picked in it, each across the whole width. The other one is
            // laid out far out of sight, so nothing of it shows or can be pressed.
            let away = R::new(-1_000_000, main.y, main.w, main.h);
            // The way back is in the title bar, where the find box is: finding is for the list.
            return if self.side { (away, main) } else { (main, R::new(away.x, away.y, pw, away.h)) };
        }
        let list = R::new(main.x, main.y, main.w - pw, main.h);
        let pane = R::new(main.right() - pw, main.y, pw, main.h);
        self.cv.fill(pane, t.bg);
        self.cv.fill(R::new(pane.x, pane.y, self.p(1.0).max(1), pane.h), t.line);
        (list, pane)
    }
    /// The head of a list with a large letter: a title and a line under it.
    fn big_head(&mut self, r: R, color: u32, name: &str, title: &str, line: &str) -> i32 {
        let t = self.t();
        let (x, y) = (r.x + self.p(PAD), r.y + self.p(17.0));
        self.letter(x, y, true, color, name);
        let tx = x + self.p(48.0 + 14.0);
        let tw = r.right() - tx - self.p(PAD);
        // What is too long for one line gets more of them, and the list begins lower.
        let (th, lh) = (self.p(26.0), self.p(20.0));
        let mut ty = y + self.p(1.0);
        self.head_said = format!("{title} {line}");
        self.cv.aloud(R::new(tx, ty, tw, th), Role::Heading(1), title);
        self.cv.aloud(R::new(tx, ty + th, tw, lh), Role::Text, line);
        self.cv.hush += 1;
        for l in self.cv.wrap(F::Title, title, tw, 3) { self.cv.text(F::Title, R::new(tx, ty, tw, th), t.ink, &l); ty += th; }
        ty += self.p(1.0);
        for l in self.cv.wrap(F::Body, line, tw, 4) { self.cv.text(F::Body, R::new(tx, ty, tw, lh), t.muted, &l); ty += lh; }
        self.cv.hush -= 1;
        (ty + self.p(12.0)).max(r.y + self.p(17.0 + 48.0 + 12.0))
    }
    /// Words in a row of a list: in one line, or in two smaller ones where the column is too narrow for them.
    fn cell(&mut self, f: F, r: R, c: u32, s: &str) {
        if r.w <= 0 { return; }
        let lh = self.p(18.0);
        if self.cv.width(f, s) <= r.w || r.h < lh * 2 { self.cv.text(f, r, c, s); return; }
        let lines = self.cv.wrap(f, s, r.w, 2);
        let y = r.y + (r.h - lh * lines.len() as i32) / 2;
        self.cv.aloud(r, Role::Text, s);
        self.cv.hush += 1;
        for (i, l) in lines.iter().enumerate() { self.cv.text(f, R::new(r.x, y + lh * i as i32, r.w, lh), c, l); }
        self.cv.hush -= 1;
    }
    /// A column at least this wide, and wide enough for the longest of these words, up to a point.
    fn wide(&self, least: f32, f: F, all: &[&str]) -> f32 {
        let need = all.iter().map(|s| self.cv.width(f, s)).max().unwrap_or(0) as f32 / self.cv.scale + 1.0;
        need.clamp(least, least * 1.35)
    }

    // ---- Programs ----

    fn programs(&mut self, main: R) {
        let t = self.t();
        let (list, pane) = self.pane(main);
        let (x0, w) = (list.x + self.p(PAD), list.w - self.p(PAD * 2.0));
        // Head: title, count, filters.
        let hy = list.y + self.p(17.0);
        let tw = self.cv.text(F::Title, R::new(x0, hy, w, self.p(26.0)), t.ink, tr("Programs"));
        let total: u64 = self.progs.iter().map(|p| p.bytes).fold(0, u64::saturating_add);
        let all = count("{n} programs, {size}", self.progs.len() as u64, &[("size", &size(total))]);
        let mut fx = list.right() - self.p(PAD);
        // Beside the title, or below it where the words are too long for that.
        let pad = self.p(if w < self.p(620.0) { 10.0 } else { 22.0 });
        let all_w: i32 = (0..FILTERS.len()).map(|i| self.cv.width(if self.filter == i { F::Bold } else { F::Body }, tr(FILTERS[i])) + pad + self.p(4.0)).sum();
        let below = if tw + self.p(10.0) + all_w > w { fx = (x0 - pad / 2 + all_w).min(fx); self.p(32.0) } else { 0 };
        self.cv.open(Role::Panel, tr("Programs"));
        for i in (0..FILTERS.len()).rev() {
            let on = self.filter == i;
            let f = if on { F::Bold } else { F::Body };
            let fw = self.cv.width(f, tr(FILTERS[i])) + pad;
            fx -= fw;
            let r = R::new(fx, hy - self.p(2.0) + below, fw, self.p(30.0));
            if on { self.cv.round(r, self.p(6.0), t.soft); } else if self.hot(Act::Filter(i)) { self.cv.round(r, self.p(6.0), t.raised); }
            self.cv.text_c(f, r, if on { t.ink } else { t.muted }, tr(FILTERS[i]));
            self.hit(r, Act::Filter(i));
            fx -= self.p(4.0);
        }
        self.cv.end();
        let cx = x0 + tw + self.p(14.0);
        let fx = if below > 0 { list.right() - self.p(PAD) } else { fx };
        if self.cv.width(F::Body, &all) <= fx - self.p(12.0) - cx { self.cv.text(F::Body, R::new(cx, hy, fx - cx, self.p(26.0)), t.muted, &all); }
        // Column heads.
        let th = list.y + self.p(17.0 + 26.0 + 12.0) + below;
        // Name, made by, size, installed, last used: the last, the maker and the day go first when there is no room.
        let day_w = self.wide(92.0, F::Body, &[&words::day_short((2026, 12, 28)), tr("Installed||column: the day")]);
        let used_w = self.wide(100.0, F::Body, &[&said("11 months ago"), &said("13 days ago"), &said("Yesterday"), tr("Last used||column: when")]);
        let mut keep = [true; 5];
        for drop in [4usize, 1, 3] {
            let fixed: f32 = [104.0, 78.0, day_w, used_w].iter().zip([1usize, 2, 3, 4]).filter(|(_, k)| keep[*k]).map(|(v, _)| v + GAP).sum::<f32>() + 18.0 + 26.0 + GAP * 2.0;
            if w - self.p(fixed) >= self.p(250.0) { break; }
            keep[drop] = false;
        }
        let widths: Vec<f32> = [(0, 18.0), (0, 26.0), (0, -1.0), (1, 104.0), (2, 78.0), (3, day_w), (4, used_w)].iter().filter(|(k, _)| keep[*k]).map(|(_, v)| *v).collect();
        let got = self.cols(x0, w, &widths);
        // Every column keeps its place in the list; one that is left out has no width.
        let mut cols = vec![(0, 0); 7];
        let mut n = 0;
        for (i, k) in [0usize, 0, 0, 1, 2, 3, 4].into_iter().enumerate() { if keep[k] { cols[i] = got[n]; n += 1; } }
        let hr = R::new(list.x, th, list.w, self.p(32.0));
        for (i, s) in ["", "", tr("Name"), tr("Made by||column: who made the program"), tr("Size"), tr("Installed||column: the day"), tr("Last used||column: when")].iter().enumerate() {
            if cols[i].1 == 0 { continue; }
            let c = R::new(cols[i].0, hr.y, cols[i].1, hr.h);
            if i == 4 { self.cv.text_r(F::Small, c, t.muted, s); } else { self.cv.text(F::Small, c, t.muted, s); }
        }
        self.sep(list.x, hr.bottom() - self.p(1.0), list.w);
        // Rows.
        let foot_h = self.foot_h();
        let body = R::new(list.x, hr.bottom(), list.w, list.bottom() - foot_h - hr.bottom());
        let rh = self.p(43.0);
        let shown = self.shown();
        let room = (shown.len() as i32 * rh - body.h).max(0) as f32;
        self.scroll = self.scroll.min(room / self.cv.scale);
        self.room = room / self.cv.scale;
        self.list_h = body.h as f32 / self.cv.scale;
        let old = self.cv.clip(body);
        self.cv.open(Role::List, tr("Programs"));
        let mut y = body.y - self.p(self.scroll);
        for (n, &i) in shown.iter().enumerate() {
            let p = self.progs[i].clone();
            let mut h = rh;
            let going = self.going.as_ref().filter(|g| g.key == p.key).map(|g| g.t);
            if let Some(gt) = going {
                let d = if self.theme == 0 { CUT } else { SWEEP };
                if gt > d { h = (rh as f32 * (1.0 - ((gt - d) / CLOSE).min(1.0))) as i32; }
            }
            let r = R::new(list.x, y, list.w, h);
            let seen = r.bottom() > body.y && r.y < body.bottom();
            if (seen || self.tells(n)) && h > 0 {
                let inner = self.cv.clip(r.and(body));
                self.program_row(r, &cols, &p, i);
                if let Some(gt) = going.filter(|_| seen) { self.leave(R::new(r.x, r.y, r.w, rh), gt); }
                self.cv.unclip(inner);
            }
            y += h;
        }
        self.cv.end();
        if shown.is_empty() { let say = if self.loading { tr("Reading the list of programs…") } else { tr("No program matches.") }; self.cv.text_c(F::Body, R::new(body.x, body.y + self.p(40.0), body.w, self.p(20.0)), t.muted, say); }
        self.cv.unclip(old);
        // Footer.
        let f = self.foot(list);
        let ticked = self.ticked();
        let bytes: u64 = ticked.iter().map(|&i| self.progs[i].bytes).fold(0, u64::saturating_add);
        let by = f.y + (f.h - self.p(36.0)) / 2;
        if let Some(st) = self.stage.clone() {
            let round = self.round.clone();
            let at = |n: &str| round.iter().position(|r| r == n).map_or(String::new(), |i| if round.len() > 1 { format!("<b>{}</b> ", fill("{i} of {n}:||which of several programs goes now", &[("i", &(i + 1)), ("n", &round.len())])) } else { String::new() });
            let several = self.round.len() > 1;
            let stop = if self.stopping { tr("Stopping after this one") } else { tr("Stop after this one") };
            match st {
                Stage::Hung { name, waiting, mins, can_stop, .. } => {
                    let list: Vec<(bool, Option<&'static str>, &str, Act)> = if can_stop { vec![(false, None, tr("Stop it and go on"), Act::StopIt), (true, None, tr("Wait longer"), Act::Wait)] } else { vec![(true, None, tr("Wait longer"), Act::Wait)] };
                    let left = self.buttons_right(f.right() - self.p(PAD), by, &list);
                    let what = if waiting.is_empty() { String::new() } else { fill("Still running: {names}.", &[("names", &waiting.join(", "))]) };
                    let second = sentences(&[&what, if can_stop { tr("Its window may be waiting for you.") } else { tr("It has administrator rights, so only you can close it.") }]);
                    self.foot_text(f, left, &(at(&name) + &count("<b>{name}</b>'s uninstaller has run for {n} minutes", mins, &[("name", &name)])), &second);
                }
                Stage::Unsaved { name, why, .. } => {
                    let left = self.buttons_right(f.right() - self.p(PAD), by, &[(false, None, tr("Uninstall anyway"), Act::Wait), (true, None, tr("Leave it installed"), Act::StopIt)]);
                    self.foot_text(f, left, &(at(&name) + &fill("<b>{name}</b>'s settings couldn't be saved", &[("name", &name)])), &sentences(&[&said(&why), tr("Undo couldn't bring its settings back.")]));
                }
                Stage::Steam(name, _) => {
                    let left = self.buttons_right(f.right() - self.p(PAD), by, &[(false, None, tr("Stop waiting"), Act::StopIt)]);
                    self.foot_text(f, left, &(at(&name) + &fill("<b>{name}</b>: Steam asks you", &[("name", &name)])), tr("Say yes there, and Shimatsu sees it go."));
                }
                st => {
                    let (name, first, second) = match st {
                        Stage::Looking(n) => (n.clone(), fill("<b>{name}</b>: getting ready", &[("name", &n)]), tr("Its settings are saved first, so undo can bring them back.")),
                        Stage::Running { name, quiet: true, raised, secs } => (name.clone(), fill("<b>{name}</b>: removing it quietly, {secs} s", &[("name", &name), ("secs", &secs)]), if raised { tr("Windows gave its uninstaller administrator rights.") } else { tr("Without its questions, because you chose several.") }),
                        Stage::Running { name, raised, .. } => (name.clone(), fill("<b>{name}</b>: its uninstaller is open", &[("name", &name)]), if raised { tr("Answer its questions in its own window. Windows gave it administrator rights.") } else { tr("Answer its questions in its own window.") }),
                        Stage::Store(n) => (n.clone(), fill("<b>{name}</b>: Windows is removing it", &[("name", &n)]), tr("For your account only.")),
                        Stage::Finding(n) if round.contains(&n) => (n.clone(), fill("<b>{name}</b>: looking for what stayed", &[("name", &n)]), tr("Nothing is removed until you say so.")),
                        Stage::Finding(what) => (String::new(), format!("<b>{}</b>", said(&what)), ""),
                        _ => (String::new(), String::new(), ""),
                    };
                    let left = if several && round.contains(&name) { self.buttons_right(f.right() - self.p(PAD), by, &[(false, None, stop, Act::Stop)]) } else { f.right() };
                    self.foot_text(f, left, &(at(&name) + &first), second);
                }
            }
        } else if self.busy() {
            let now = self.going.as_ref().and_then(|g| self.progs.iter().find(|p| p.key == g.key)).map(|p| p.name.clone()).unwrap_or_default();
            let all = self.removed + self.queue.len() + 1;
            let label = if self.stopping { tr("Stopping after this one") } else { tr("Stop after this one") };
            let left = self.buttons_right(f.right() - self.p(PAD), by, &[(false, None, label, Act::Stop)]);
            self.foot_text(f, left, &fill("<b>{n} ticked</b>, {size}", &[("n", &number(ticked.len() as u64)), ("size", &size(bytes))]), &fill("Removing {name}, {i} of {n}", &[("name", &now), ("i", &(self.removed + 1)), ("n", &all)]));
        } else if self.filter == HIDDEN {
            let left = self.buttons_right(f.right() - self.p(PAD), by, &[(false, None, tr("Back to All"), Act::Filter(0))]);
            self.foot_text(f, left, tr("<b>Hidden programs</b>"), tr("Show a program in All to select it again."));
        } else if ticked.is_empty() {
            let n = self.notice.as_deref().map_or_else(|| tr("Tick programs to remove several, one after the other").into(), said);
            let left = if self.progs.is_empty() { f.right() } else { self.buttons_right(f.right() - self.p(PAD), by, &[(false, Some(ic::SAVE), tr("Save the list…"), Act::SaveList)]) };
            self.foot_text(f, left, tr("<b>Nothing ticked</b>"), &n);
        } else {
            let second = self.notice.as_deref().map_or_else(|| if ticked.iter().all(|&i| self.progs[i].real.and_then(|r| self.real.get(r)).is_some_and(|p| p.guarded)) { tr("Only its own uninstaller opens, and Windows asks you first").into() } else { tr("One after the other, backed up first").into() }, said);
            let label = fill("Uninstall {n}||button: that many programs", &[("n", &ticked.len())]);
            let left = self.buttons_right(f.right() - self.p(PAD), by, &[(false, None, tr("Clear||button: untick all"), Act::Clear), (true, Some(ic::BROOM), &label, Act::Uninstall)]);
            self.foot_text(f, left, &fill("<b>{n} ticked</b>, {size}", &[("n", &number(ticked.len() as u64)), ("size", &size(bytes))]), &second);
        }
        if !shown.contains(&self.sel) { return; }
        self.cv.open(Role::Panel, &self.progs[self.sel].name.clone());
        if self.filter == HIDDEN {
            let x = pane.x + self.p(18.0);
            let y = pane.y + self.p(20.0);
            let p = &self.progs[self.sel];
            self.cv.text(F::H2, R::new(x, y, pane.w - self.p(36.0), self.p(28.0)), t.ink, &p.name);
            if !self.busy() { self.button(x, y + self.p(48.0), false, true, None, tr("Show in All"), Act::Visibility(self.sel)); }
        } else { self.program_pane(pane); }
    }
    /// Column positions for widths in points; -1 is the one that takes what is left.
    fn cols(&self, x: i32, w: i32, ws: &[f32]) -> Vec<(i32, i32)> {
        let gap = self.p(GAP);
        let fixed: i32 = ws.iter().filter(|&&v| v >= 0.0).map(|&v| self.p(v)).sum::<i32>() + gap * (ws.len() as i32 - 1);
        let mut out = vec![];
        let mut cx = x;
        for &v in ws { let cw = if v < 0.0 { (w - fixed).max(0) } else { self.p(v) }; out.push((cx, cw)); cx += cw + gap; }
        out
    }
    fn program_row(&mut self, r: R, cols: &[(i32, i32)], p: &Prog, i: usize) {
        let t = self.t();
        if i == self.sel { self.cv.fill(r, t.soft); } else if self.hot(Act::Pick(i)) { self.cv.fill(r, t.raised); }
        self.hit(r, Act::Pick(i));
        let cy = r.y + self.p(43.0) / 2;
        if p.tag == Tag::Shared || self.filter == HIDDEN {
            let s = self.p(18.0);
            self.cv.icon(ic::LOCK, cols[0].0, cy - s / 2, s, t.muted);
        } else {
            let s = self.p(18.0);
            self.tick(cols[0].0, cy - s / 2, p.ticked as u8);
            let hr = R::new(cols[0].0 - self.p(8.0), r.y, s + self.p(16.0), self.p(43.0));
            self.hit(hr, Act::Tick(i));
        }
        let s = self.p(26.0);
        self.letter(cols[1].0, cy - s / 2, false, p.color, &p.name);
        let rh = self.p(43.0);
        let row = |c: (i32, i32)| R::new(c.0, r.y, c.1, rh);
        // The name first; the eye and the tag only if they fit beside it.
        let cell = row(cols[2]);
        let name_w = self.cv.width(F::Semi, &p.name);
        let eye_w = if p.watched { self.p(23.0) } else { 0 };
        let tag_w = if p.tag != Tag::None { self.cv.width(F::Tag, tr(p.tag.words())) + self.p(20.0) } else { 0 };
        let (eye, tag) = if name_w + eye_w + tag_w <= cell.w { (true, true) } else if name_w + tag_w <= cell.w { (false, true) } else { (false, false) };
        let old = self.cv.clip(cell);
        let mut nx = cell.x + self.cv.text(F::Semi, cell, t.ink, &p.name) + self.p(8.0);
        if p.watched && eye { let e = self.p(15.0); self.cv.icon(ic::EYE, nx, cy - e / 2, e, t.muted); nx += e + self.p(8.0); }
        if p.tag != Tag::None && tag { self.tag(nx, cy, tr(p.tag.words()), p.tag == Tag::Broken); }
        self.cv.unclip(old);
        if cols[3].1 > 0 { self.cv.text(F::Body, row(cols[3]), t.muted, &p.maker); }
        if p.bytes > 0 { self.cv.text_r(F::Num, R::new(cols[4].0, r.y + self.p(1.0), cols[4].1, rh), t.ink, &size(p.bytes)); }
        if cols[5].1 > 0 { self.cv.text(F::Body, row(cols[5]), t.muted, &day_short(p.day)); }
        if cols[6].1 > 0 { self.cv.text(F::Body, row(cols[6]), t.muted, &said(&p.used)); }
    }
    fn program_pane(&mut self, pane: R) {
        let t = self.t();
        let Some(p) = self.progs.get(self.sel).cloned() else { return };
        let (x, w) = (pane.x + self.p(20.0), pane.w - self.p(40.0));
        let mut y = pane.y + self.p(20.0);
        let gap = self.p(14.0);
        // Both buttons beside each other, or one above the other where they're too long for that.
        let first_w = self.button_w(false, true, true, tr("Uninstall||button")) + self.p(9.0);
        let more_w = if self.is_live() { 0 } else { self.p(9.0) + self.button_w(false, false, false, tr("More")) };
        let two = Self::tickable(&p) && !self.busy() && !p.folder.is_empty() && first_w + self.button_w(false, false, false, tr("Open folder")) + more_w > w;
        let by = pane.bottom() - self.p(20.0 + 36.0 + if two { 44.0 } else { 0.0 });
        let above = self.cv.clip(R::new(pane.x, pane.y, pane.w, by - gap - pane.y));
        y -= self.detail_start(Act::Pick(self.sel));
        self.letter(x, y, true, p.color, &p.name);
        let tx = x + self.p(48.0 + 13.0);
        self.cv.text(F::H2, R::new(tx, y + self.p(2.0), w - self.p(61.0), self.p(23.0)), t.ink, &p.name);
        self.cv.text(F::Body, R::new(tx, y + self.p(25.0), w - self.p(61.0), self.p(20.0)), t.muted, &match (p.maker.is_empty(), p.version.is_empty()) { (false, false) => fill("{maker}, version {version}", &[("maker", &p.maker), ("version", &p.version)]), (true, false) => fill("Version {version}", &[("version", &p.version)]), _ => p.maker.clone() });
        y += self.p(48.0) + gap;
        let k = kinds(t);
        let (icon, c, say) = match p.tag {
            Tag::None if p.real.and_then(|i| self.real.get(i)).is_some_and(|p| matches!(p.from, shimatsu_list::From::Managed(shimatsu_list::packages::Manager::Chocolatey, _))) =>
                (ic::CHECK, t.ok, tr("A Chocolatey package, so Chocolatey removes it. Windows asks for administrator rights first. What it needs stays.").to_string()),
            Tag::None if p.real.and_then(|i| self.real.get(i)).is_some_and(|p| matches!(p.from, shimatsu_list::From::Managed(..))) =>
                (ic::CHECK, t.ok, tr("A Scoop package, so Scoop removes it, for your account. What Scoop keeps of your data stays, unticked.").to_string()),
            Tag::Shared => (ic::LOCK, t.muted, tr("Other programs need it, so it can't be ticked.").to_string()),
            Tag::Broken if p.real.and_then(|i| self.real.get(i)).is_some_and(|p| p.guarded) => (ic::WARN, t.warn, tr("Its own uninstaller is missing. It protects this PC, so only its maker's removal tool should remove it.").to_string()),
            Tag::Broken => (ic::WARN, t.warn, tr("Its own uninstaller is missing. Shimatsu can remove it by force, backed up first.").to_string()),
            Tag::Store => (ic::CHECK, t.ok, tr("From the Microsoft Store. Windows removes it, for your account only.").to_string()),
            Tag::Steam => (ic::CHECK, t.ok, tr("Installed through Steam, so Steam removes it.").to_string()),
            Tag::None if p.real.and_then(|i| self.real.get(i)).is_some_and(|p| p.guarded) => (ic::LOCK, t.ok, tr("It protects this PC. Shimatsu never touches it: only its own uninstaller opens, and Windows asks you first.").to_string()),
            Tag::None if p.watched => (ic::EYE, t.ok, count("Shimatsu watched its setup on {day}, so it knows all {n} things it made.", if p.name == "Lantern Paint" { 412 } else { 60 + p.name.len() as u64 * 13 }, &[("day", &day_long(p.day))])),
            Tag::None => (ic::EYE, t.muted, tr("Shimatsu didn't watch its setup. After its uninstaller, it looks for what stayed.").to_string()),
        };
        y += self.note(x, y, w, icon, c, &say, F::Body) + gap;
        self.sep(x, y, w);
        y += gap;
        let lh = self.p(20.0);
        // The names of the lines take as much room as the longest needs.
        let dt_w = [tr("Size"), tr("Installed||column: the day"), tr("Last used||column: when"), tr("For||for whom a program is installed"), tr("Folder")].iter().map(|s| self.cv.width(F::Body, s)).max().unwrap_or(0).clamp(self.p(96.0), self.p(150.0)) + self.p(10.0);
        if !p.measured {
            // Only its size is known before it goes; what else it has is found when it goes.
            let dl = |a: &mut App, y: &mut i32, dt: &str, dd: &str, mono: bool| {
                a.cv.text(F::Body, R::new(x, *y, dt_w - a.p(6.0), lh), t.muted, dt);
                let used = a.para(x + dt_w, *y, w - dt_w, dd, if mono { F::Code } else { F::Body }, t.ink, 1.45);
                *y += used.max(lh) + a.p(6.0);
            };
            dl(self, &mut y, tr("Size"), &if p.bytes > 0 { size(p.bytes) } else { tr("Not known").into() }, false);
            dl(self, &mut y, tr("Installed||column: the day"), &day_long(p.day), false);
            dl(self, &mut y, tr("Last used||column: when"), &said(&p.used), false);
            dl(self, &mut y, tr("For||for whom a program is installed"), if p.only_me { tr("You||for whom a program is installed") } else { tr("Everyone on this PC") }, false);
            if !p.folder.is_empty() { dl(self, &mut y, tr("Folder"), &p.folder, true); }
            self.cv.unclip(above);
            self.detail_end(pane, y, by - gap);
            let mut bx = x;
            if Self::tickable(&p) && !self.busy() { bx += self.button(x, by, false, true, Some(ic::BROOM), tr("Uninstall||button"), Act::UninstallOne) + self.p(9.0); }
            if !p.folder.is_empty() { let (bx, by) = if two { (x, by + self.p(44.0)) } else { (bx, by) }; self.button(bx, by, false, false, None, tr("Open folder"), Act::Open(0)); }
            return;
        }
        self.cv.text(F::Bold, R::new(x, y, w, lh), t.ink, &fill("What it uses, {size}", &[("size", &size(p.bytes))]));
        y += lh + gap;
        // The bar: each kind at least a sliver, so none disappears.
        let bh = self.p(13.0);
        let parts: Vec<(f32, usize)> = p.uses.iter().enumerate().map(|(i, &v)| ((v as f32 / 1048576.0).max(16.0), i)).collect();
        let sum: f32 = parts.iter().map(|v| v.0).sum();
        let g2 = self.p(2.0);
        let room = w - g2 * (parts.len() as i32 - 1);
        let old = self.cv.clip(R::new(x, y, w, bh));
        let mut bx = x;
        for (n, (v, i)) in parts.iter().enumerate() {
            let pw = if n + 1 == parts.len() { x + w - bx } else { (room as f32 * v / sum).round() as i32 };
            self.cv.fill(R::new(bx, y, pw, bh), k[*i]);
            bx += pw + g2;
        }
        // Rounded ends: corners cut back to the pane's colour.
        self.cv.unclip(old);
        self.corners(R::new(x, y, w, bh), self.p(4.0), t.bg);
        y += bh + gap;
        let rows: Vec<(usize, String)> = (0..4).map(|i| (i, mb(p.uses[i]))).chain(std::iter::once((4, if p.background == 0 { tr("None||no bytes, no things").into() } else { count("{n} things", p.background as u64, &[]) }))).collect();
        for (i, v) in rows {
            let s = self.p(11.0);
            self.cv.round(R::new(x, y + (lh - s) / 2, s, s), self.p(3.0), k[i]);
            self.cv.text(F::Body, R::new(x + s + self.p(9.0), y, w - self.p(100.0), lh), t.ink, tr(KINDS[i]));
            self.cv.text_r(F::Num, R::new(x, y, w, lh), t.ink, &v);
            y += lh + self.p(5.0);
        }
        y += gap - self.p(5.0);
        if let Some((n, b)) = p.yours {
            y += self.note(x, y, w, ic::FOLDER, k[6], &count("Your {n} pictures in Documents ({size}) aren't counted, and stay.", n as u64, &[("size", &size(b))]), F::Body) + gap;
        }
        self.sep(x, y, w);
        y += gap;
        let dl = |a: &mut App, y: &mut i32, dt: &str, dd: &str, mono: bool| {
            a.cv.text(F::Body, R::new(x, *y, dt_w - a.p(6.0), lh), t.muted, dt);
            let ddw = w - dt_w;
            let used = a.para(x + dt_w, *y, ddw, dd, if mono { F::Code } else { F::Body }, t.ink, 1.45);
            *y += used.max(lh) + a.p(6.0);
        };
        dl(self, &mut y, tr("Installed||column: the day"), &day_long(p.day), false);
        dl(self, &mut y, tr("For||for whom a program is installed"), if p.tag == Tag::Store { tr("You||for whom a program is installed") } else { tr("Everyone on this PC") }, false);
        dl(self, &mut y, tr("Folder"), &p.folder, true);
        self.cv.unclip(above);
        self.detail_end(pane, y, by - gap);
        {
            let mut bx = x;
            let one = Self::tickable(&p) && !self.busy();
            let y2 = if two { by + self.p(44.0) } else { by };
            if one { bx += self.button(bx, by, false, true, Some(ic::BROOM), tr("Uninstall||button"), Act::UninstallOne) + self.p(9.0); }
            if two { bx = x; }
            bx += self.button(bx, y2, false, false, None, tr("Open folder"), if self.is_live() { Act::Open(0) } else { Act::Nothing }) + self.p(9.0);
            self.button(bx, y2, false, false, None, tr("More"), Act::Nothing);
        }
    }
    /// Paints the outside of rounded corners with `c`, for shapes made of straight pieces.
    fn corners(&mut self, r: R, rad: i32, c: u32) {
        let w = self.cv.w;
        let clip = self.cv.clip_rect();
        let rf = rad as f32;
        let p = self.cv.pixels();
        for (cx, cy, sx, sy) in [(r.x, r.y, 1, 1), (r.right() - 1, r.y, -1, 1), (r.x, r.bottom() - 1, 1, -1), (r.right() - 1, r.bottom() - 1, -1, -1)] {
            for dy in 0..rad { for dx in 0..rad {
                let (px, py) = (cx + dx * sx, cy + dy * sy);
                if !clip.has(px, py) { continue; }
                let (fx, fy) = (rf - dx as f32 - 0.5, rf - dy as f32 - 0.5);
                let d = (fx * fx + fy * fy).sqrt() - rf;
                let out = (d + 0.5).clamp(0.0, 1.0);
                if out > 0.0 { let i = (py * w + px) as usize; p[i] = blend(c, p[i], (out * 255.0) as u32); }
            } }
        }
    }

    /// A row leaving: Shinobi cuts it, the others sweep it. `r` is the row at full height; `gt` seconds in.
    fn leave(&mut self, r: R, gt: f32) {
        let t = self.t();
        let bg = t.surface;
        if self.theme == 0 {
            // The blade crosses first, then the halves slide apart and fade.
            let blade = (gt / 0.16).min(1.0);
            let apart = ((gt - 0.14) / 0.5).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - apart).powi(3);
            let fade = ((gt - 0.45) / (CUT - 0.45)).clamp(0.0, 1.0);
            let (w, h) = (r.w, r.h);
            let clip = self.cv.clip_rect();
            let snap = self.cv.grab(r.and(clip));
            self.cv.fill(r, bg);
            let (dx, dy) = (self.p(9.0) as f32 * ease, self.p(5.0) as f32 * ease);
            let cw = self.cv.w;
            let (rr, px) = snap;
            let p = self.cv.pixels();
            // The cut runs from 78% down at the left to 22% at the right.
            let line = |x: f32| h as f32 * (0.78 - 0.56 * x / w as f32);
            for (half, sx, sy) in [(0, dx, -dy), (1, -dx, dy)] {
                for yy in 0..rr.h { for xx in 0..rr.w {
                    let above = (yy as f32 + 0.5) < line(xx as f32 + (rr.x - r.x) as f32) ;
                    if (half == 0) != above { continue; }
                    let (tx, ty) = (rr.x + xx + sx.round() as i32, rr.y + yy + sy.round() as i32);
                    if !clip.has(tx, ty) || !r.has(tx, ty) { continue; }
                    let i = (ty * cw + tx) as usize;
                    p[i] = blend(bg, px[(yy * rr.w + xx) as usize], (fade * 255.0) as u32);
                } }
            }
            // The blade's trail: white, with the accent beside it, fading after.
            let glow = (1.0 - ((gt - 0.2) / 0.5).clamp(0.0, 1.0)) * blade.min(1.0);
            if glow > 0.0 {
                let key = format!("cut{}x{}", w, h);
                let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 880 43" preserveAspectRatio="none"><path d="M-10 35.5Q440 20 890 7.5 440 24 -10 35.5z" fill="#fff"/><path d="M-10 37Q440 17 890 6 440 28 -10 37z" fill="#{:06x}" opacity=".55"/>{}</svg>"##, t.accent, sparks(t));
                let _ = key;
                if let Some(pm) = art::draw(&svg, w, h) {
                    let reach = blade * w as f32;
                    art::put(&mut self.cv, &pm, r.x, r.y, &|i| if (i as f32) < reach { glow } else { 0.0 });
                }
            }
        } else {
            // The broom moves across; behind it the row is clean.
            let f = (gt / SWEEP).min(1.0);
            let ease = f * f * (3.0 - 2.0 * f);
            let e = -60.0 + ease * 1560.0;
            let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 880 43" preserveAspectRatio="none">{}</svg>"##, r.w, r.h, stroke(e, t));
            if let Some(pm) = art::draw(&svg, r.w, r.h) { art::put(&mut self.cv, &pm, r.x, r.y, &|_| 1.0); }
        }
    }

    // ---- Leftovers ----

    fn leftovers(&mut self, main: R) {
        if self.is_live() { return self.leftovers_live(main); }
        let t = self.t();
        let (list, pane) = if self.cleaned.is_some() { (main, main) } else { self.pane(main) };
        let total: usize = self.groups.iter().map(|g| g.items.len()).sum();
        let ticked: Vec<&demo::Item> = self.groups.iter().flat_map(|g| &g.items).filter(|i| i.ticked).collect();
        let (n, bytes) = (ticked.len(), ticked.iter().map(|i| i.bytes).sum::<u64>());
        if let Some((done, b)) = self.cleaned {
            let y = self.big_head(list, 0xc43d57, "Lantern Paint", if done > 0 { tr("Cleaned up.") } else { tr("Nothing removed.") }, if done > 0 { tr("It's all in the box for 30 days. History has the way back.") } else { tr("Everything stayed where it was.") });
            if done > 0 { self.para(list.x + self.p(PAD), y + self.p(10.0), list.w - self.p(PAD * 2.0), &count("{n} things, {size}. In demo mode nothing really moved.", done as u64, &[("size", &size(b))]), F::Body, t.muted, 1.45); }
            if !self.groups.is_empty() {
                let left: usize = self.groups.iter().map(|g| g.items.len()).sum();
                self.para(list.x + self.p(PAD), y + self.p(40.0), list.w - self.p(PAD * 2.0), &count("{n} things you didn't tick stay where they are.", left as u64, &[]), F::Body, t.ink, 1.45);
            }
            return;
        }
        let y0 = self.big_head(list, 0xc43d57, "Lantern Paint", &fill("{name} is gone. This stayed behind.", &[("name", &"Lantern Paint")]), &count("{n} things its own uninstaller left. Ticked is what surely belonged to it.", total as u64, &[]));
        self.group_list(list, pane, y0, n, total, bytes);
    }
    /// The groups and their rows from `y0` down, the footer, and the pane.
    fn group_list(&mut self, list: R, pane: R, y0: i32, n: usize, total: usize, bytes: u64) {
        let t = self.t();
        let (x0, w) = (list.x + self.p(PAD), list.w - self.p(PAD * 2.0));
        let kinds_w = self.wide(190.0, F::Bold, &KINDS.map(tr));
        let gcols = self.cols(x0, w, &[18.0, 12.0, kinds_w, -1.0, 72.0, 16.0]);
        let icols = self.cols(x0 + self.p(30.0), w - self.p(30.0), &[18.0, 184.0, -1.0, 72.0, 16.0]);
        let body = R::new(list.x, y0, list.w, list.bottom() - self.foot_h() - y0);
        let old = self.cv.clip(body);
        let mut y = body.y - self.p(self.scroll);
        self.sep(list.x, y, list.w);
        let (gh, ih) = (self.p(47.0), self.p(36.0));
        self.cv.open(Role::List, tr("Leftovers"));
        let mut told = 0;
        for g in 0..self.groups.len() {
            let grp = self.groups[g].clone();
            let r = R::new(list.x, y, list.w, gh);
            if self.hot(Act::Group(g)) { self.cv.fill(r, t.raised); }
            self.hit(r, Act::Group(g));
            let cy = y + gh / 2;
            let all = grp.items.iter().any(|i| i.ticked) && grp.items.iter().filter(|i| !i.locked).all(|i| i.ticked);
            let some = grp.items.iter().any(|i| i.ticked);
            let s = self.p(18.0);
            self.tick(gcols[0].0, cy - s / 2, if all { 1 } else if some { 2 } else { 0 });
            self.hit(R::new(gcols[0].0 - self.p(8.0), y, s + self.p(16.0), gh), Act::GroupTick(g));
            self.dot(gcols[1].0, cy, grp.kind, 12.0);
            self.cell(F::Bold, R::new(gcols[2].0, y, gcols[2].1, gh), t.ink, tr(KINDS[grp.kind]));
            let n_ticked = grp.items.iter().filter(|i| i.ticked).count();
            let words = if grp.kind == 1 || self.is_live() { count("{n} things, {ticked} ticked", grp.items.len() as u64, &[("ticked", &n_ticked)]) } else { grp.words.to_string() };
            self.cell(F::Body, R::new(gcols[3].0, y, gcols[3].1, gh), t.muted, &words);
            let b: u64 = grp.items.iter().map(|i| i.bytes).fold(0, u64::saturating_add);
            if b > 0 { self.cv.text_r(F::Num, R::new(gcols[4].0, y + self.p(1.0), gcols[4].1, gh), t.ink, &size(b)); }
            let cs = self.p(15.0);
            self.cv.icon(if grp.open { ic::DOWN } else { ic::RIGHT }, gcols[5].0, cy - cs / 2, cs, t.muted);
            y += gh;
            self.sep(list.x, y - self.p(1.0), list.w);
            if grp.open {
                for (i, it) in grp.items.iter().enumerate() {
                    let r = R::new(list.x, y, list.w, ih);
                    told += 1;
                    if (r.bottom() < body.y || r.y > body.bottom()) && !self.tells(told) { y += ih; continue; }
                    if self.item == (g, i) { self.cv.fill(r, t.soft); } else if self.hot(Act::Item(g, i)) { self.cv.fill(r, t.raised); }
                    self.hit(r, Act::Item(g, i));
                    let cy = y + ih / 2;
                    if it.locked { self.cv.icon(ic::LOCK, icols[0].0, cy - s / 2, s, t.muted); } else {
                        self.tick(icols[0].0, cy - s / 2, it.ticked as u8);
                        self.hit(R::new(icols[0].0 - self.p(8.0), y, s + self.p(16.0), ih), Act::ItemTick(g, i));
                    }
                    let nm = self.cv.short(F::Body, &it.name, icols[1].1);
                    self.cv.text(F::Body, R::new(icols[1].0, y, icols[1].1, ih), t.ink, &nm);
                    let whole = place_of(&it.place);
                    let place = self.cv.short(F::Body, &whole, icols[2].1);
                    self.cv.text(F::Body, R::new(icols[2].0, y, icols[2].1, ih), t.muted, &place);
                    if place != whole || nm != it.name { self.tip(r, &whole); }
                    if it.bytes > 0 { self.cv.text_r(F::Num, R::new(icols[3].0, y + self.p(1.0), icols[3].1, ih), t.ink, &size(it.bytes)); }
                    y += ih;
                }
            }
        }
        self.cv.end();
        self.ends(y, body.bottom());
        self.cv.unclip(old);
        let f = self.foot(list);
        let by = f.y + (f.h - self.p(36.0)) / 2;
        let label = fill("Clean up {n}||button: that many things", &[("n", &n)]);
        if let Some(Stage::Finding(what)) = self.stage.clone() {
            self.foot_text(f, f.right(), &format!("<b>{}</b>…", said(&what)), "");
        } else {
            let list: Vec<(bool, Option<&'static str>, &str, Act)> = if n > 0 { vec![(false, None, tr("Keep everything"), Act::KeepAll), (true, Some(ic::BROOM), &label, Act::CleanUp)] } else { vec![(false, None, tr("Keep everything"), Act::KeepAll)] };
            let left = self.buttons_right(f.right() - self.p(PAD), by, &list);
            self.foot_text(f, left, &fill("<b>{n} of {total} ticked</b>, {size}", &[("n", &n), ("total", &total), ("size", &size(bytes))]), &count("Goes into the box for {n} days. You can undo it.", self.prefs.days(), &[]));
        }
        self.leftover_pane(pane);
    }
    /// The leftovers of the last real round: how each program went, then what stayed.
    fn leftovers_live(&mut self, main: R) {
        let t = self.t();
        let done = self.done.clone();
        let total: usize = self.groups.iter().map(|g| g.items.len()).sum();
        let (n, bytes) = self.groups.iter().flat_map(|g| &g.items).filter(|i| i.ticked).fold((0, 0), |(n, b), i| (n + 1, b + i.bytes));
        let gone: Vec<&live::Done> = done.iter().filter(|d| matches!(d.outcome, Outcome::Gone | Outcome::Forced)).collect();
        let (name, color) = match done.first() { Some(d) if done.len() == 1 => (title_of(&d.program.name), color_of(&d.program.name)), Some(_) => (count("{n} programs", done.len() as u64, &[]), color_of("several")), None => (tr("Leftovers").into(), t.accent) };
        let name = if done.len() > 1 && done.iter().any(|d| matches!(d.outcome, Outcome::Old(_))) { tr("Old leftovers").to_string() } else { name };
        let full = self.cleaned.is_some() || (self.groups.is_empty());
        let (list, pane) = if full { (main, main) } else { self.pane(main) };
        let (x0, w) = (list.x + self.p(PAD), list.w - self.p(PAD * 2.0));
        if done.is_empty() {
            if let Some(Stage::Finding(what)) = self.stage.clone() {
                self.big_head(list, color, "始", &(said(&what) + tr(".||the end of a sentence")), tr("It may take half a minute. Shimatsu only looks, nothing is removed."));
                let f = self.foot(list);
                let by = f.y + (f.h - self.p(36.0)) / 2;
                let left = self.buttons_right(f.right() - self.p(PAD), by, &[(false, None, if self.stopping { tr("Stopping") } else { tr("Stop") }, Act::Stop)]);
                self.foot_text(f, left, tr("<b>Nothing is ticked for you</b>"), tr("There's less proof for things from long ago, so you decide."));
                return;
            }
            let y = self.big_head(list, color, "始", tr("Nothing to clean up yet."), tr("Remove a program and what it leaves behind shows here."));
            self.offer_old(x0, y, w);
            return;
        }
        let old = done.iter().any(|d| matches!(d.outcome, Outcome::Old(_)));
        let forced = done.iter().any(|d| matches!(d.outcome, Outcome::Forced));
        let one = gone.first().map(|d| d.program.name.clone()).unwrap_or_default();
        let (title, line): (String, String) = if let Some((k, b)) = self.cleaned {
            if k > 0 { (tr("Cleaned up.").into(), count("{n} things, {size}, are in the box for {days} days. History has the way back.", k as u64, &[("size", &size(b)), ("days", &self.prefs.days())])) }
            else if !self.busy.is_empty() { (tr("Not yet.").into(), tr("A program has it open. Once it's closed, it can go.").into()) }
            else { (tr("Nothing removed.").into(), tr("Everything stayed where it was.").into()) }
        } else if old {
            if total == 0 { (tr("No old leftovers.").into(), tr("Nothing here names a program that's gone.").into()) }
            else { (tr("Old leftovers").into(), count("{n} things, from programs that seem to be gone. Nothing is ticked, because there's less proof.", total as u64, &[])) }
        } else if gone.is_empty() {
            (if done.len() == 1 { fill("{name} is still installed.", &[("name", &name)]) } else { tr("None of them was removed.").into() }, tr("Nothing was cleaned up.").into())
        } else if total == 0 {
            (if gone.len() == 1 { fill("{name} is gone, and left nothing behind.", &[("name", &one)]) } else { count("{n} programs are gone, and left nothing behind.", gone.len() as u64, &[]) }, tr("Shimatsu looked in every place programs keep things.").into())
        } else if forced && done.len() == 1 {
            (fill("This is all of {name}.", &[("name", &name)]), if done.first().is_some_and(|d| d.program.keys.is_empty()) { tr("Windows doesn't list it, so what its setup made goes through Shimatsu, into the box.") } else { tr("Its uninstaller is missing, so everything of it goes through Shimatsu, into the box.") }.into())
        } else if gone.len() == 1 {
            (fill("{name} is gone. This stayed behind.", &[("name", &one)]), count("{n} things its own uninstaller left. Ticked is what surely belonged to it.", total as u64, &[]))
        } else {
            (count("{n} programs are gone. This stayed behind.", gone.len() as u64, &[]), count("{n} things their uninstallers left. Ticked is what surely belonged to them.", total as u64, &[]))
        };
        let mut y = self.big_head(list, color, &name, &title, &line);
        // How each went, when something didn't go as asked.
        for d in &done {
            let say = match &d.outcome { Outcome::Still(w) | Outcome::Not(w) => Some(fill("{name}: {why}", &[("name", &d.program.name), ("why", &said(w))])), _ => None };
            if let Some(s) = say { y += self.note(x0, y, w, ic::WARN, t.warn, &s, F::Body) + self.p(8.0); }
        }
        if let Some(nt) = self.notice.clone() { y += self.note(x0, y, w, ic::CHECK, t.ok, &said(&nt), F::Body) + self.p(8.0); }
        if self.cleaned.is_some() {
            y += self.p(6.0);
            if !self.stays.is_empty() {
                y += self.para(x0, y, w, &count("{n} things stayed where they were:", self.stays.len() as u64, &[]), F::Bold, t.ink, 1.45) + self.p(6.0);
                for (what, why) in self.stays.clone().iter().take(12) { y += self.note(x0, y, w, ic::DASH, t.muted, &fill("{what}. {why}||a file or key, and why it stayed", &[("what", &said(what)), ("why", &said(why))]), F::Small) + self.p(4.0); }
            }
            if !self.busy.is_empty() && self.stage.is_none() {
                // Asked the way Windows asks before an update. A program with unsaved work may ask you first.
                let names = names_of(&self.busy);
                y += self.p(10.0);
                self.button(x0, y, false, true, None, &fill("Close {names} and try again", &[("names", &names)]), Act::CloseRetry);
                y += self.p(50.0);
                y += self.para(x0, y, w, tr("It's asked to close, as when Windows updates. If it has unsaved work, it may ask you first."), F::Small, t.muted, 1.45);
            }
            if !self.groups.is_empty() { y += self.para(x0, y + self.p(6.0), w, &count("{n} things you didn't tick stay where they are.", total as u64, &[]), F::Body, t.ink, 1.45) + self.p(14.0); }
            if !old && self.busy.is_empty() { self.offer_old(x0, y, w); }
            return;
        }
        if total > 0 { self.group_list(list, pane, y + self.p(6.0), n, total, bytes); } else if !old { self.offer_old(x0, y, w); }
    }
    /// Old leftovers are only looked for when asked.
    fn offer_old(&mut self, x: i32, y: i32, w: i32) {
        if self.busy() { return; }
        let t = self.t();
        let y = y + self.p(14.0);
        self.button(x, y, false, false, Some(ic::SEARCH), tr("Look for old leftovers"), Act::FindOld);
        self.para(x, y + self.p(48.0), w.min(self.p(620.0)), tr("Things from programs that went long ago, before you had Shimatsu. It may take half a minute, and nothing is ticked for you."), F::Small, t.muted, 1.45);
    }
    fn leftover_pane(&mut self, pane: R) {
        let t = self.t();
        let (g, i) = self.item;
        let Some(grp) = self.groups.get(g).cloned() else { return };
        let Some(it) = grp.items.get(i).cloned() else { return };
        self.cv.open(Role::Panel, &it.name);
        let (x, w) = (pane.x + self.p(20.0), pane.w - self.p(40.0));
        let mut y = pane.y + self.p(20.0);
        let gap = self.p(14.0);
        let lh = self.p(20.0);
        let by = pane.bottom() - self.p(20.0 + 36.0);
        let above = self.cv.clip(R::new(pane.x, pane.y, pane.w, by - gap - pane.y));
        y -= self.detail_start(Act::Item(g, i));
        self.dot(x, y + lh / 2, grp.kind, 12.0);
        self.cv.text(F::Bold, R::new(x + self.p(21.0), y, w, lh), t.ink, tr(KINDS[grp.kind]));
        y += lh + gap;
        y += self.where_is(x, y, w, &it, 1);
        y += self.para(x, y, w, &said(&it.says), F::Say, t.ink, 1.5) + gap;
        if self.done.len() > 1 { if let Some(d) = it.real.and_then(|(r, _)| self.done.get(r)).filter(|d| !matches!(d.outcome, Outcome::Old(true))) { let s = if matches!(d.outcome, Outcome::Old(_)) { fill("From {name}, it seems.||a leftover", &[("name", &d.program.name)]) } else { fill("Left by {name}.||a leftover", &[("name", &d.program.name)]) }; y += self.para(x, y, w, &s, F::Body, t.muted, 1.45) + gap; } }
        self.sep(x, y, w);
        y += gap;
        if !it.how.is_empty() {
            self.cv.text(F::Bold, R::new(x, y, w, lh), t.ink, tr("How Shimatsu knows"));
            y += lh + gap;
            let good = it.ticked || it.warn.contains("Documents");
            for h in &it.how { y += self.note(x, y, w, if good { ic::CHECK } else { ic::DASH }, if good { t.ok } else { t.muted }, h, F::Body) + gap; }
        }
        if !it.guess.is_empty() { y += self.para(x, y, w, &it.guess, F::Body, t.muted, 1.45) + gap; }
        if !it.files.is_empty() {
            self.sep(x, y, w);
            y += gap;
            for (a, b) in &it.files {
                self.cv.text(F::Body, R::new(x, y, self.p(96.0), lh), t.muted, a);
                self.cv.text(F::Body, R::new(x + self.p(106.0), y, w - self.p(106.0), lh), t.ink, b);
                y += lh + self.p(6.0);
            }
            y += gap - self.p(6.0);
        }
        if !it.warn.is_empty() && !it.ticked { y += self.note(x, y, w, ic::WARN, t.warn, &said(&it.warn), F::Body); }
        self.cv.unclip(above);
        self.detail_end(pane, y, by - gap);
        if it.locked { return; }
        self.button(x, by, false, true, Some(ic::CHECK), if it.ticked { tr("Untick it") } else { tr("Tick it") }, Act::ItemTick(g, i));
    }
    /// Where a thing is, in full, and the buttons to go there or copy it. Returns the height used.
    fn where_is(&mut self, x: i32, y: i32, w: i32, it: &Item, which: u8) -> i32 {
        let t = self.t();
        let (y0, gap) = (y, self.p(14.0));
        let mut y = y;
        let place = self.cv.wrap(F::H2, &place_of(&it.place), w, 4);
        self.cv.aloud(R::new(x, y, w, self.p(23.0)), Role::Text, &place_of(&it.place));
        self.cv.hush += 1;
        for l in &place { self.cv.text(F::H2, R::new(x, y, w, self.p(23.0)), t.ink, l); y += self.p(23.0); }
        self.cv.hush -= 1;
        y += self.p(10.0);
        let live = self.is_live();
        let mut bx = x;
        if it.folder {
            let label = if std::path::Path::new(&it.place).is_dir() { tr("Open folder") } else { tr("Show in Explorer") };
            bx += self.button(bx, y, true, false, None, label, if live { Act::Open(which) } else { Act::Nothing }) + self.p(8.0);
        } else if live && regkey(&it.place).is_some() {
            bx += self.button(bx, y, true, false, None, tr("Open in Registry Editor"), Act::Regedit(which)) + self.p(8.0);
        }
        let copied = self.copied.is_some_and(|c| c.0 == which && c.1.elapsed().as_secs_f32() < 1.5);
        let label = if copied { tr("Copied") } else { tr("Copy where it is") };
        // Too long for beside the other one: below it.
        if bx > x && bx + self.button_w(true, false, copied, label) > x + w { bx = x; y += self.p(38.0); }
        self.button(bx, y, true, false, if copied { Some(ic::CHECK) } else { None }, label, if live { Act::Copy(which) } else { Act::Nothing });
        y += self.p(30.0) + gap;
        y - y0
    }

    // ---- Watch ----

    fn watch(&mut self, main: R) {
        if !self.is_live() && self.records.is_empty() { return self.watch_demo(main); }
        if let Some(w) = self.watching.clone() { return self.watch_now(main, w); }
        if self.watched.is_some() { return self.watch_result(main); }
        self.watch_start(main);
    }

    /// Nothing watched right now: how to start, and the lists kept from before.
    fn watch_start(&mut self, main: R) {
        let t = self.t();
        let list = main;
        let (x0, w) = (list.x + self.p(PAD), list.w - self.p(PAD * 2.0));
        // With automatic watching there can be many lists, so this page scrolls.
        let line = self.notice.as_deref().map(said).or_else(|| self.opening.as_ref().map(|_| tr("Looking at what of it is still there…").into()));
        let body = if line.is_some() { R::new(list.x, list.y, list.w, list.h - self.foot_h()) } else { list };
        let old = self.cv.clip(body);
        let (mut y, first) = (list.y + self.p(17.0) - self.p(self.scroll), self.hits.len());
        self.cv.text(F::Title, R::new(x0, y, w, self.p(26.0)), t.ink, tr("Watch an installation"));
        self.cv.text(F::Body, R::new(x0, y + self.p(28.0), w, self.p(20.0)), t.muted, tr("Shimatsu notes what a setup puts where, so less stays behind when you remove the program later."));
        y += self.p(48.0 + 20.0);
        let bw = w.min(self.p(720.0));
        let boxh = self.p(178.0);
        let r = R::new(x0, y, bw, boxh);
        self.cv.boxed(r, self.p(10.0), t.raised, t.line);
        let (ix, iw) = (x0 + self.p(24.0), bw - self.p(48.0));
        let mut iy = y + self.p(22.0);
        self.cv.text(F::H2, R::new(ix, iy, iw, self.p(23.0)), t.ink, tr("Pick a setup, or drop it here"));
        iy += self.p(23.0 + 8.0);
        iy += self.para(ix, iy, iw, tr("Install it as you always do. Shimatsu waits until it's done, then shows what it did."), F::Body, t.muted, 1.45);
        iy += self.p(14.0);
        self.button(ix, iy, false, true, Some(ic::EYE), tr("Pick a setup"), Act::PickSetup);
        y += boxh + self.p(14.0);
        y += self.para(x0, y, bw, tr("Windows asks once whether Shimatsu may use Windows' own reporting. Then it knows which program wrote what. Without it, Shimatsu compares before and after, and is less sure."), F::Small, t.muted, 1.45);
        if self.always.can || self.always.on {
            y += self.p(14.0);
            let words = if self.always.paused && !self.always.can { tr("Watching by itself is paused, from the icon beside the clock.") } else if !self.always.runs && self.always.on && !self.always.can { tr("Watching by itself is on, but it isn't running right now.") } else if !self.always.on { tr("Shimatsu can also notice new programs by itself. Turn that on in Settings, under Watch installations.") } else if self.always.paused { tr("Watching by itself is paused. Settings can turn it on again.") } else if !self.always.runs { tr("Watching by itself is on, but it isn't running right now. Settings can start it again.") } else { tr("Shimatsu also notices new programs by itself. They show up here.") };
            y += self.note(x0, y, bw, ic::EYE, if self.always.on && self.always.runs && !self.always.paused { t.ok } else { t.muted }, words, F::Body);
        }
        if !self.records.is_empty() {
            y += self.p(26.0);
            self.cv.text(F::Bold, R::new(x0, y, w, self.p(22.0)), t.ink, tr("Watched before"));
            y += self.p(30.0);
            let day_w = self.wide(140.0, F::Body, &[&day_long((2026, 12, 28)), &day_long((2026, 9, 28))]);
            let cols = self.cols(x0, w, &[26.0, 240.0, -1.0, day_w]);
            let rh = self.p(46.0);
            self.cv.open(Role::List, tr("Watched before"));
            self.sep(list.x, y, list.w);
            // Only what a line says is copied: a list can hold a hundred thousand things.
            for i in 0..self.records.len() {
                let r = R::new(list.x, y, list.w, rh);
                if (r.bottom() < body.y || r.y > body.bottom()) && !self.tells(i) { y += rh; continue; }
                let rec = { let a = &self.records[i]; shimatsu_list::watch::Record { entries: vec![], adds: String::new(), keys: vec![], busy: vec![], setup: a.setup.clone(), name: a.name.clone(), traced: a.traced, auto: a.auto, joined: a.joined, start: a.start, ..Default::default() } };
                if self.hot(Act::ShowRecord(i)) { self.cv.fill(r, t.raised); }
                // Told of by a message beside the clock: a mark along its edge.
                if self.fresh.contains(&self.records[i].file) { self.cv.fill(R::new(list.x, y + self.p(6.0), self.p(4.0), rh - self.p(12.0)), t.accent); }
                self.hit(r, Act::ShowRecord(i));
                let name = title_of(&rec.setup_name());
                let s = self.p(26.0);
                self.letter(cols[0].0, y + (rh - s) / 2, false, color_of(&name), &name);
                self.cv.text(F::Bold, R::new(cols[1].0, y, cols[1].1, rh), t.ink, &name);
                use shimatsu_list::watch::Auto;
                let how = match rec.auto { Auto::Seen => tr("Shimatsu noticed it by itself."), Auto::Later => tr("Came while Shimatsu wasn't watching."), Auto::No if rec.traced => tr("Windows reported who did what."), Auto::No => tr("Compared before and after.") };
                let n = self.records[i].certain() as u64;
                let said = sentences(&[&if rec.joined { count("{n} things noted, with later updates.", n, &[]) } else { count("{n} things noted.", n, &[]) }, how]);
                self.cell(F::Body, R::new(cols[2].0, y, cols[2].1, rh), t.muted, &said);
                let d = shimatsu_list::classic::day(rec.start.saturating_add(11_644_473_600).saturating_mul(10_000_000)).map(day_long).unwrap_or_default();
                self.cv.text_r(F::Body, R::new(cols[3].0, y, cols[3].1, rh), t.muted, &d);
                y += rh;
                self.sep(list.x, y - self.p(1.0), list.w);
            }
            self.cv.end();
        }
        self.ends(y + self.p(12.0), body.bottom());
        self.cv.unclip(old);
        // What has scrolled out of sight can't be pressed.
        for h in self.hits[first..].iter_mut() { h.0 = h.0.and(body); }
        if let Some(n) = line {
            let f = self.foot(list);
            self.foot_text(f, f.right(), &n, "");
        }
    }

    /// A setup runs, and is watched.
    fn watch_now(&mut self, main: R, st: Watching) {
        let t = self.t();
        let list = main;
        let name = match &st { Watching::Setup { name, .. } => name.clone(), _ => tr("The setup").into() };
        let (title, line): (String, String) = match &st {
            Watching::Asking => (tr("Getting ready to watch").into(), tr("Windows asks whether Shimatsu may use its reporting.").into()),
            Watching::Photo(true) => (tr("Getting ready to watch").into(), tr("A photo of the places programs install to, first. It takes a few seconds.").into()),
            Watching::Photo(false) => (tr("Looking at what changed").into(), tr("A photo again, to compare. It takes a few seconds.").into()),
            Watching::Setup { secs, .. } => (fill("Watching {name}'s setup", &[("name", &name)]), fill("Install it as usual, in its own window. {secs} s so far.", &[("secs", secs)])),
        };
        let y0 = self.big_head(list, color_of(&name), &name, &title, &line);
        let (x0, w) = (list.x + self.p(PAD), list.w - self.p(PAD * 2.0));
        let mut y = y0 + self.p(8.0);
        if let Watching::Setup { still, traced, .. } = &st {
            let how = if *traced { tr("Windows reports which program writes what, so what other programs do meanwhile stays out of the list.") } else { tr("Shimatsu compares before and after. What other programs do meanwhile may show up as Not sure.") };
            y += self.note(x0, y, w.min(self.p(720.0)), ic::EYE, t.muted, how, F::Body) + self.p(12.0);
            if !still.is_empty() { y += self.note(x0, y, w.min(self.p(720.0)), ic::DASH, t.muted, &fill("Still running: {names}. If the setup is done and only the program itself runs, say it's finished.", &[("names", &still.join(", "))]), F::Body); }
        }
        let _ = y;
        let f = self.foot(list);
        let by = f.y + (f.h - self.p(36.0)) / 2;
        if matches!(st, Watching::Setup { .. }) {
            let left = self.buttons_right(f.right() - self.p(PAD), by, &[(false, None, tr("Stop watching"), Act::WatchCancel), (true, None, tr("It's finished"), Act::WatchDone)]);
            self.foot_text(f, left, tr("<b>Nothing is removed</b>"), tr("Shimatsu only looks. The list is kept, so removing it later is clean."));
        } else {
            self.foot_text(f, f.right(), tr("<b>Nothing is removed</b>"), tr("Shimatsu only looks."));
        }
    }

    /// What a watched setup did.
    fn watch_result(&mut self, main: R) {
        // Taken out while it's drawn, not copied: a list can be long.
        let Some(wd) = self.watched.take() else { return };
        self.result_of(main, &wd);
        self.watched = Some(wd);
    }
    fn result_of(&mut self, main: R, wd: &live::Watched) {
        let t = self.t();
        let (list, pane) = self.pane(main);
        let name = wd.program.as_ref().map_or_else(|| title_of(&wd.rec.setup_name()), |p| p.name.clone());
        let auto = wd.rec.auto != shimatsu_list::watch::Auto::No;
        let title = match (wd.program.is_some(), auto) { (true, true) => fill("{name} is installed. This is what Shimatsu noted.", &[("name", &name)]), (true, false) => fill("{name} is installed. This is what its setup did.", &[("name", &name)]), (false, true) => fill("This is what Shimatsu noted about {name}.", &[("name", &name)]), (false, false) => fill("This is what {name} did.||name of a setup", &[("name", &name)]) };
        let line = if wd.rec.auto == shimatsu_list::watch::Auto::Later { tr("It came while Shimatsu wasn't watching. What isn't proven is marked Not sure.") } else if auto { tr("Shimatsu noticed it by itself. What isn't proven is marked Not sure.") } else if wd.rec.traced { tr("Shimatsu remembers it, so uninstalling will be clean.") } else { tr("Shimatsu compared before and after, so some things are only Not sure.") };
        let mut y0 = self.big_head(list, color_of(&name), &name, &title, line);
        let (x0, w) = (list.x + self.p(PAD), list.w - self.p(PAD * 2.0));
        // Why something couldn't be turned off or removed.
        if let Some(n) = self.notice.clone() { y0 += self.note(x0, y0, w, ic::DASH, t.warn, &said(&n), F::Body) + self.p(10.0); }
        let cols = self.cols(x0, w, &[12.0, 170.0, 220.0, -1.0, 72.0]);
        let rh = self.p(46.0);
        let f = R::new(list.x, list.bottom() - self.foot_h(), list.w, self.foot_h());
        let body = R::new(list.x, y0, list.w, f.y - y0);
        let old = self.cv.clip(body);
        let mut y = y0 - self.p(self.scroll);
        self.sep(list.x, y, list.w);
        use shimatsu_list::find::Group as G;
        self.cv.open(Role::List, &title);
        for (n, fd) in wd.found.iter().enumerate() {
            let Some(it) = self.witems.get(n).cloned() else { break };
            if (y + rh < body.y || y > body.bottom()) && !self.tells(n) { y += rh; continue; }
            let k = if fd.group == G::Probably { 7 } else { fd.kind as usize };
            let cy = y + rh / 2;
            let r = R::new(list.x, y, list.w, rh);
            if self.wsel == Some(n) { self.cv.fill(r, t.soft); } else if self.hot(Act::WRow(n)) { self.cv.fill(r, t.raised); }
            self.hit(r, Act::WRow(n));
            self.dot(cols[0].0, cy, k, 12.0);
            self.cell(F::Bold, R::new(cols[1].0, y, cols[1].1, rh), t.ink, if fd.group == G::Probably { tr("Not sure") } else { tr(KINDS[fd.kind as usize]) });
            let nm = self.cv.short(F::Body, &it.name, cols[2].1);
            self.cv.text(F::Body, R::new(cols[2].0, y, cols[2].1, rh), t.ink, &nm);
            let whole = place_of(&it.place);
            let place = self.cv.short(F::Body, &whole, cols[3].1);
            self.cv.text(F::Body, R::new(cols[3].0, y, cols[3].1, rh), t.muted, &place);
            if place != whole || nm != it.name { self.tip(r, &whole); }
            if fd.bytes > 0 { self.cv.text_r(F::Num, R::new(cols[4].0, y + self.p(1.0), cols[4].1, rh), t.ink, &size(fd.bytes)); }
            y += rh;
            self.sep(list.x, y - self.p(1.0), list.w);
        }
        self.cv.end();
        y += self.p(18.0);
        if wd.found.is_empty() { y += self.note(x0, y, w, ic::DASH, t.muted, if auto { tr("Nothing of what Shimatsu noted is still there.") } else { tr("The setup left nothing that is still there.") }, F::Body) + self.p(8.0); }
        for (who, n) in wd.rec.busy.iter().take(2) { y += self.note(x0, y, w, ic::CHECK, t.ok, &count("{name} was busy at the same time. Its {n} changes aren't in this list.", *n as u64, &[("name", who)]), F::Body) + self.p(8.0); }
        let changed = wd.rec.entries.iter().filter(|e| !e.new && e.sure == shimatsu_list::watch::Sure::Changed).count();
        if changed > 0 { y += self.note(x0, y, w, ic::DASH, t.muted, &count("It also changed {n} things that were there before. Those are never counted as its own.", changed as u64, &[]), F::Body) + self.p(8.0); }
        if wd.rec.lost > 0 && auto { y += self.note(x0, y, w, ic::DASH, t.muted, tr("Windows had forgotten some changes already, so something may be missing."), F::Body); }
        else if wd.rec.lost > 0 { y += self.note(x0, y, w, ic::DASH, t.muted, &count("Windows lost {n} of its reports, so something may be missing.", wd.rec.lost as u64, &[]), F::Body); }
        // Into the box, never outright: the list is what tells later what was the program's.
        if self.is_live() {
            y += self.p(10.0);
            if y >= body.y && y + self.p(30.0) <= body.bottom() { self.button(x0, y, true, false, Some(ic::TRASH), tr("Delete this list"), Act::DropList); } else { self.out_of_sight(R::new(x0, y, self.p(90.0), self.p(30.0)), Act::DropList, tr("Delete this list")); }
            y += self.p(30.0 + 12.0);
        }
        self.ends(y, body.bottom());
        self.cv.unclip(old);
        let f = self.foot(list);
        let by = f.y + (f.h - self.p(36.0)) / 2;
        // Its program went some other way since: what the list names may be in use by a newer one.
        let back = if wd.program.is_some() { tr("Uninstall it") } else if !wd.rec.keys.is_empty() { tr("Show what's left") } else { tr("Take it all back") };
        let left = self.buttons_right(f.right() - self.p(PAD), by, &[(false, None, back, Act::TakeBack), (true, None, if auto { tr("Back||to the lists") } else { tr("Keep it||what a setup installed") }, Act::KeepIt)]);
        self.foot_text(f, left, &count("<b>{n} things noted</b>, {size}", wd.rec.certain() as u64, &[("size", &size(wd.bytes))]), "");
        // The pane: the thing picked, or else what runs by itself.
        if let Some(it) = self.wsel.and_then(|i| self.witems.get(i)).cloned() {
            let fd = &wd.found[self.wsel.unwrap_or(0)];
            self.cv.open(Role::Panel, &it.name);
            let (x, w) = (pane.x + self.p(20.0), pane.w - self.p(40.0));
            let mut y = pane.y + self.p(20.0);
            let (gap, lh) = (self.p(14.0), self.p(20.0));
            let k = if fd.group == G::Probably { 7 } else { fd.kind as usize };
            // Scrolled text stays inside the pane.
            let above = self.cv.clip(pane);
            y -= self.detail_start(Act::WRow(self.wsel.unwrap_or(0)));
            self.dot(x, y + lh / 2, k, 12.0);
            self.cv.text(F::Bold, R::new(x + self.p(21.0), y, w, lh), t.ink, if fd.group == G::Probably { tr("Not sure") } else { tr(KINDS[k]) });
            y += lh + gap;
            y += self.where_is(x, y, w, &it, 2);
            // The kind is said above already.
            y += self.para(x, y, w, &said(it.says.split_once(". ").map_or(it.says.as_str(), |s| s.1)), F::Say, t.ink, 1.5);
            self.cv.unclip(above);
            self.detail_end(pane, y, pane.bottom());
            return;
        }
        let bg: Vec<&shimatsu_list::find::Found> = wd.found.iter().filter(|f| f.kind == shimatsu_list::find::Kind::Background).collect();
        let (x, w) = (pane.x + self.p(20.0), pane.w - self.p(40.0));
        let mut y = pane.y + self.p(20.0);
        let (gap, lh) = (self.p(14.0), self.p(20.0));
        self.dot(x, y + lh / 2, 4, 12.0);
        self.cv.text(F::Bold, R::new(x + self.p(21.0), y, w, lh), t.ink, tr(KINDS[4]));
        y += lh + gap;
        let head = match bg.len() { 0 => tr("Nothing found").to_string(), 1 => tr("One thing runs by itself").into(), n => count("{n} things run by themselves", n as u64, &[]) };
        self.cv.text(F::H2, R::new(x, y, w, self.p(23.0)), t.ink, &head);
        y += self.p(23.0) + gap;
        if bg.is_empty() { self.para(x, y, w, tr("Shimatsu found nothing here that starts by itself."), F::Say, t.ink, 1.5); }
        for b in bg.iter().take(6) {
            self.sep(x, y, w);
            y += gap;
            y += self.para(x, y, w, &said(b.says.split_once(". ").map_or(b.says.as_str(), |x| x.1)), F::Say, t.ink, 1.5) + gap;
            // A service has no switch; the rest can be turned off without removing anything.
            let Some((i, e)) = wd.found.iter().position(|f| f.thing == b.thing).and_then(|i| Some((i, self.starter(&b.thing)?))) else { continue };
            if e.locked { continue; }
            if !e.on { y += self.note(x, y, w, ic::CHECK, t.ok, tr("It's turned off."), F::Body) + self.p(8.0); }
            self.button(x, y, true, false, None, if e.on { tr("Turn off") } else { tr("Turn it on again") }, Act::TurnItem(i));
            y += self.p(30.0) + gap;
        }
    }

    fn watch_demo(&mut self, main: R) {
        let t = self.t();
        let (list, pane) = self.pane(main);
        let y0 = self.big_head(list, 0x8c2f39, "Quill PDF", &fill("{name} is installed. This is what its setup did.", &[("name", &"Quill PDF")]), tr("Shimatsu remembers it, so uninstalling will be clean."));
        let (x0, w) = (list.x + self.p(PAD), list.w - self.p(PAD * 2.0));
        let cols = self.cols(x0, w, &[12.0, 190.0, -1.0, 72.0]);
        let rh = self.p(50.0);
        let mut y = y0;
        self.sep(list.x, y, list.w);
        for (n, (k, kind, words, b)) in demo::watched().into_iter().enumerate() {
            let r = R::new(list.x, y, list.w, rh);
            if k == 4 { self.cv.fill(r, t.soft); }
            let cy = y + rh / 2;
            self.dot(cols[0].0, cy, k, 12.0);
            self.cell(F::Bold, R::new(cols[1].0, y, cols[1].1, rh), t.ink, if k == 7 { tr("Came along with it") } else { tr(kind) });
            self.cell(F::Body, R::new(cols[2].0, y, cols[2].1, rh), t.muted, words);
            if b > 0 { self.cv.text_r(F::Num, R::new(cols[3].0, y + self.p(1.0), cols[3].1, rh), t.ink, &size(b)); }
            y += rh;
            self.sep(list.x, y - self.p(1.0), list.w);
            let _ = n;
        }
        y += self.p(18.0);
        self.note(x0, y, w, ic::CHECK, t.ok, &count("{name} was busy at the same time. Its {n} changes aren't in this list.", 37, &[("name", &"Cobalt Player")]), F::Body);
        let f = self.foot(list);
        let by = f.y + (f.h - self.p(36.0)) / 2;
        let left = self.buttons_right(f.right() - self.p(PAD), by, &[(false, None, tr("Take it all back"), Act::TakeBack), (true, None, tr("Keep it||what a setup installed"), Act::KeepIt)]);
        self.foot_text(f, left, &count("<b>{n} things noted</b>, {size}", 286, &[("size", &size(327 << 20))]), "");
        // The pane: two things that run in the background.
        let (x, w) = (pane.x + self.p(20.0), pane.w - self.p(40.0));
        let mut y = pane.y + self.p(20.0);
        let (gap, lh) = (self.p(14.0), self.p(20.0));
        self.dot(x, y + lh / 2, 4, 12.0);
        self.cv.text(F::Bold, R::new(x + self.p(21.0), y, w, lh), t.ink, tr(KINDS[4]));
        y += lh + gap;
        for l in self.cv.wrap(F::H2, tr("Two things you may not want"), w, 3) { self.cv.text(F::H2, R::new(x, y, w, self.p(23.0)), t.ink, &l); y += self.p(23.0); }
        y += gap;
        for (i, (name, say)) in [("Quill Quickstart", "Starts every time you sign in. Quill PDF still works without it."), ("Quill Update Check", "A scheduled task, every day at 10:00. Without it you look for new versions yourself.")].into_iter().enumerate() {
            self.sep(x, y, w);
            y += gap;
            self.cv.text(F::Bold, R::new(x, y, w, lh), t.ink, name);
            y += lh + gap;
            y += self.para(x, y, w, say, F::Say, t.ink, 1.5) + gap;
            if self.turned_off[i] { self.note(x, y + self.p(5.0), w, ic::CHECK, t.ok, tr("Turned off."), F::Body); } else { self.button(x, y, true, false, None, tr("Turn off"), Act::TurnOff(i)); }
            y += self.p(30.0) + gap;
        }
    }

    // ---- History ----

    fn history_page(&mut self, main: R) {
        let t = self.t();
        let list = main;
        let (x0, w) = (list.x + self.p(PAD), list.w - self.p(PAD * 2.0));
        let y = list.y + self.p(17.0);
        self.cv.text(F::Title, R::new(x0, y, w, self.p(26.0)), t.ink, tr("History"));
        let sub = tr("Everything you removed, and the way back. Click one to see what's in the box.");
        let held: u64 = self.history.iter().map(|h| h.bytes).fold(0, u64::saturating_add);
        let (holds, days) = (fill("The box holds {size}", &[("size", &size(held))]), count("Each thing stays {n} days", self.prefs.days(), &[]));
        let side = self.cv.width(F::Bold, &holds).max(self.cv.width(F::Body, &days));
        let y0 = if self.cv.width(F::Body, sub) + self.p(24.0) + side <= w {
            self.cv.text(F::Body, R::new(x0, y + self.p(28.0), w, self.p(20.0)), t.muted, sub);
            self.cv.text_r(F::Bold, R::new(x0, y, w, self.p(22.0)), t.ink, &holds);
            self.cv.text_r(F::Body, R::new(x0, y + self.p(22.0), w, self.p(20.0)), t.muted, &days);
            list.y + self.p(17.0 + 48.0 + 12.0)
        } else {
            // No room beside each other: the box on a line of its own.
            let mut y = y + self.p(28.0);
            y += self.para(x0, y, w, sub, F::Body, t.muted, 1.45);
            let bw = self.cv.text(F::Bold, R::new(x0, y, w, self.p(22.0)), t.ink, &holds) + self.p(18.0);
            self.cv.text(F::Body, R::new(x0 + bw, y, w - bw, self.p(22.0)), t.muted, &days);
            y + self.p(22.0 + 12.0)
        };
        // Narrow: what it was makes way, and the name takes what's left. The days left and the button take what they need.
        let left_w = self.history.iter().map(|h| self.cv.width(F::Body, &said(&h.left))).max().unwrap_or(0).clamp(self.p(112.0), self.p(190.0)) as f32 / self.cv.scale + 1.0;
        let back_w = [tr("Undo"), tr("Swap")].iter().map(|s| self.button_w(true, true, true, s)).max().unwrap_or(0).max(self.p(92.0)) as f32 / self.cv.scale + 1.0;
        let cols = if w >= self.p(26.0 + 200.0 + 92.0 + left_w + back_w + GAP * 5.0 + 120.0) { self.cols(x0, w, &[26.0, 200.0, -1.0, 92.0, left_w, back_w]) }
            else { let c = self.cols(x0, w, &[26.0, -1.0, 92.0, left_w, back_w]); vec![c[0], c[1], (c[2].0, 0), c[2], c[3], c[4]] };
        // The hint below needs room too. Where the foot has too little, it comes after the last line.
        let f = R::new(list.x, list.bottom() - self.foot_h(), list.w, self.foot_h());
        let hint_w = f.w - self.p(PAD * 3.0) - if self.history.is_empty() { 0 } else { self.button_w(false, false, true, tr("Empty the box…")) };
        let hint_below = self.cv.wrap(F::Body, tr(HINT), hint_w, 8).len() > 2;
        let rh = self.p(60.0);
        let body = R::new(list.x, y0, list.w, f.y - y0);
        let old = self.cv.clip(body);
        let mut y = y0 - self.p(self.scroll);
        self.sep(list.x, y, list.w);
        let find = self.find.to_lowercase();
        self.cv.open(Role::List, tr("History"));
        for (i, h) in self.history.clone().iter().enumerate() {
            if !find.is_empty() && !h.name.to_lowercase().contains(&find) { continue; }
            let r = R::new(list.x, y, list.w, rh);
            let (open, going) = (self.opened == Some(i), self.sure.as_ref().is_some_and(|s| s.contains(&i)));
            if open || going || self.hot(Act::HRow(i)) { self.cv.fill(r, t.raised); }
            if going { self.cv.fill(R::new(r.x, r.y, self.p(3.0), r.h), t.warn); }
            // What's out of sight can't be clicked: it would lie under the footer.
            self.hit(r, Act::HRow(i));
            let cy = y + rh / 2;
            let s = self.p(26.0);
            self.letter(cols[0].0, cy - s / 2, false, h.color, &h.name);
            self.cv.text(F::Bold, R::new(cols[1].0, y, cols[1].1, rh), t.ink, &title_of(&h.name));
            if cols[2].1 > 0 { self.cell(F::Body, R::new(cols[2].0, y, cols[2].1, rh), t.muted, &said(&h.what)); }
            self.cv.text_r(F::Num, R::new(cols[3].0, y + self.p(1.0), cols[3].1, rh), t.ink, &size(h.bytes));
            self.cv.text_r(F::Body, R::new(cols[4].0, y, cols[4].1, rh), t.muted, &said(&h.left));
            let swap = h.job.as_ref().is_some_and(|j| self.swaps(j));
            let label = if swap { tr("Swap") } else { tr("Undo") };
            let bw = self.button_w(true, swap, true, label);
            self.button(cols[5].0 + cols[5].1 - bw, cy - self.p(15.0), true, swap, Some(ic::UNDO), label, Act::Undo(i));
            y += rh;
            if open {
                // Each thing in it, where it was. Many lines only make sense up to a point.
                let (lh, most) = (self.p(24.0), 60);
                let (tx, end) = (cols[1].0, cols[3].0 + cols[3].1);
                let n = h.things.len();
                let top = y;
                let tall = lh * (n.min(most) as i32 + (n > most || n == 0) as i32) + self.p(48.0);
                self.cv.fill(R::new(list.x, top, list.w, tall), t.raised);
                for (k, (what, b)) in h.things.iter().take(most).enumerate() {
                    let what = &said(what);
                    let ly = top + k as i32 * lh;
                    if (ly + lh < body.y || ly > body.bottom()) && !self.cv.listen { continue; }
                    let ww = cols[3].0 - tx - self.p(12.0);
                    let short = self.cv.short(F::Body, what, ww);
                    self.cv.aloud(R::new(tx, ly, ww, lh), Role::Text, what);
                    self.cv.hush += 1;
                    self.cv.text(F::Body, R::new(tx, ly, ww, lh), t.muted, &short);
                    self.cv.hush -= 1;
                    if short != *what { let tip = R::new(tx, ly, ww, lh).and(body); if tip.h > 0 { self.tip(tip, what); } }
                    if *b > 0 { self.cv.text_r(F::Num, R::new(cols[3].0, ly, end - cols[3].0, lh), t.muted, &size(*b)); }
                }
                let ly = top + n.min(most) as i32 * lh;
                if n > most { self.cv.text(F::Body, R::new(tx, ly, w, lh), t.muted, &fill("and {n} more", &[("n", &(n - most))])); }
                if n == 0 { self.cv.text(F::Body, R::new(tx, ly, w, lh), t.muted, tr("Shimatsu sees what's in it the next time it has administrator rights.")); }
                let by = top + tall - self.p(40.0);
                if by >= body.y && by + self.p(30.0) <= body.bottom() { self.button(tx, by, true, false, Some(ic::TRASH), tr("Delete it for good…"), Act::Erase(i)); } else { self.out_of_sight(R::new(tx, by, self.p(90.0), self.p(30.0)), Act::Erase(i), tr("Delete it for good…")); }
                y += tall;
            }
            self.sep(list.x, y - self.p(1.0), list.w);
        }
        self.cv.end();
        if self.history.is_empty() { self.cv.text_c(F::Body, R::new(list.x, y0 + self.p(40.0), list.w, self.p(20.0)), t.muted, tr("The box is empty.")); y = y0 + self.p(70.0); }
        if hint_below { y += self.p(16.0); y += self.para(x0, y, w, tr(HINT), F::Body, t.muted, 1.45) + self.p(12.0); }
        self.ends(y, body.bottom());
        self.cv.unclip(old);
        let f = self.foot(list);
        if let Some(Stage::Finding(what)) = self.stage.clone() { self.foot_text(f, f.right(), &format!("<b>{}</b>…", said(&what)), ""); return; }
        let by = f.y + (f.h - self.p(36.0)) / 2;
        if let Some(rows) = self.sure.clone() {
            let these: Vec<&Past> = rows.iter().filter_map(|&i| self.history.get(i)).collect();
            let n: usize = these.iter().map(|h| h.things.len()).sum();
            let b: u64 = these.iter().map(|h| h.bytes).fold(0, u64::saturating_add);
            let asks = these.iter().any(|h| h.job.as_ref().is_some_and(|j| j.split('|').any(|j| j.starts_with("A:"))));
            let what = match these.as_slice() { [one] => fill("Delete {name} for good?", &[("name", &title_of(&one.name))]), _ => tr("Empty the whole box?").into() };
            let rest = if n > 0 { count("{n} things, {size}.", n as u64, &[("size", &size(b))]) } else { fill("{size}.||a size, as a sentence", &[("size", &size(b))]) };
            let second = sentences(&[tr("Undo can't bring it back after that."), if asks { tr("Windows asks for administrator rights.") } else { "" }]);
            let left = self.buttons_right(f.right() - self.p(PAD), by, &[(false, Some(ic::TRASH), tr("Delete for good"), Act::EraseYes), (true, None, tr("Keep it||what is in the box"), Act::EraseNo)]);
            self.foot_text(f, left, &format!("<b>{what}</b> {rest}"), &second);
            return;
        }
        let left = if self.history.is_empty() { f.right() - self.p(PAD) } else { self.buttons_right(f.right() - self.p(PAD), by, &[(false, Some(ic::TRASH), tr("Empty the box…"), Act::EraseAll)]) };
        if let Some(n) = self.notice.clone() { self.foot_text(f, left, "", &said(&n)); return; }
        if hint_below { return; }
        let lines = self.cv.wrap(F::Body, tr(HINT), left - f.x - self.p(PAD * 2.0), 8).len() as i32;
        let lh = self.p(14.0 * 1.45);
        self.para(f.x + self.p(PAD), f.y + (f.h - lh * lines) / 2, left - f.x - self.p(PAD * 2.0), tr(HINT), F::Body, t.muted, 1.45);
    }
    // ---- Startup ----

    fn startup(&mut self, main: R) {
        let t = self.t();
        let (x0, w) = (main.x + self.p(PAD), main.w - self.p(PAD * 2.0));
        let y = main.y + self.p(17.0);
        self.cv.text(F::Title, R::new(x0, y, w, self.p(26.0)), t.ink, tr("Startup||page"));
        self.cv.text(F::Body, R::new(x0, y + self.p(28.0), w, self.p(20.0)), t.muted, tr("What starts by itself. Turning one off removes nothing, and you can turn it on again."));
        let y0 = main.y + self.p(17.0 + 48.0 + 12.0);
        let foot_h = if self.is_live() { self.foot_h() } else { 0 };
        let body = R::new(main.x, y0, main.w, main.bottom() - foot_h - y0);
        if self.knobs.len() != self.starts.len() || self.life.is_none() || !self.smooth { self.knobs = self.starts.iter().map(|s| s.on as u8 as f32).collect(); }
        let old = self.cv.clip(body);
        let mut y = y0 - self.p(self.scroll);
        let cols = self.cols(x0, w, &[26.0, 220.0, 180.0, -1.0, 44.0]);
        let rh = self.p(56.0);
        self.sep(main.x, y, main.w);
        let find = self.find.to_lowercase();
        self.cv.open(Role::List, tr("Startup||page"));
        for i in 0..self.starts.len() {
            let s = self.starts[i].clone();
            if !find.is_empty() && !s.name.to_lowercase().contains(&find) && !s.program.to_lowercase().contains(&find) { continue; }
            let r = R::new(main.x, y, main.w, rh);
            if r.bottom() > body.y && r.y < body.bottom() || self.tells(i) {
                if self.hot(Act::Start(i)) && self.is_live() { self.cv.fill(r, t.raised); }
                self.hit(r, Act::Start(i));
                let cy = y + rh / 2;
                let l = self.p(26.0);
                self.letter(cols[0].0, cy - l / 2, false, s.color, if s.program.is_empty() { &s.name } else { &s.program });
                let (mut cut, how) = (false, said(&s.how));
                for (c, f, ink, words) in [(1, F::Bold, t.ink, &s.name), (2, F::Body, t.muted, &s.program), (3, F::Body, t.muted, &how)] {
                    // How it starts is said in whole: in two lines, if one is too short.
                    if c == 3 && self.cv.width(f, words) <= cols[c].1 * 2 { self.cell(f, R::new(cols[c].0, y, cols[c].1, rh), ink, words); continue; }
                    let said = self.cv.short(f, words, cols[c].1);
                    cut |= said != *words;
                    self.cv.text(f, R::new(cols[c].0, y, cols[c].1, rh), ink, &said);
                }
                if cut { self.tip(r, &[&s.name, &s.program, &how].into_iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(". ")); }
                if s.locked { let k = self.p(18.0); self.cv.icon(ic::LOCK, cols[4].0 + cols[4].1 - k, cy - k / 2, k, t.muted); } else {
                    // A switch.
                    let (sw, sh) = (self.p(40.0), self.p(22.0));
                    let r = R::new(cols[4].0 + cols[4].1 - sw, cy - sh / 2, sw, sh);
                    let f = self.knobs.get(i).copied().unwrap_or(s.on as u8 as f32);
                    let m = (f * 255.0) as u32;
                    self.cv.boxed(r, sh / 2, blend(t.accent, t.sunken, m), blend(t.accent, t.line_strong, m));
                    // The knob stretches a little while it glides.
                    let (k, far) = (self.p(14.0), self.p(5.0) as f32 * (f * std::f32::consts::PI).sin());
                    let kw = k + far as i32;
                    let (from, to) = ((r.x + self.p(4.0)) as f32, (r.right() - kw - self.p(4.0)) as f32);
                    self.cv.round(R::new((from + (to - from) * f) as i32, cy - k / 2, kw, k), k / 2, blend(t.on_accent, t.muted, m));
                }
            }
            y += rh;
            self.sep(main.x, y - self.p(1.0), main.w);
        }
        self.cv.end();
        self.ends(y, body.bottom());
        self.cv.unclip(old);
        if !self.is_live() { return; }
        let f = self.foot(main);
        let on = self.starts.iter().filter(|s| s.on).count();
        if let Some(Stage::Finding(what)) = self.stage.clone() { self.foot_text(f, f.right(), &format!("<b>{}</b>…", said(&what)), ""); }
        else if let Some(n) = self.notice.clone() { self.foot_text(f, f.right(), "", &said(&n)); }
        else if self.starts.is_empty() { self.foot_text(f, f.right(), tr("<b>Looking at what starts</b>…"), ""); }
        else { self.foot_text(f, f.right(), &fill("<b>{on} on, {off} off</b>", &[("on", &on), ("off", &(self.starts.len() - on))]), tr("Windows' own tasks and services aren't listed here.")); }
    }

    // ---- Settings ----

    fn extensions(&mut self, main: R) {
        let t = self.t();
        let (x, w) = (main.x + self.p(PAD), (main.w - self.p(PAD * 2.0)).min(self.p(820.0)));
        let mut y = main.y + self.p(18.0) - self.p(self.scroll);
        self.button(x, y, true, false, None, tr("Back to Settings"), Act::Extensions);
        y += self.p(48.0);
        self.cv.text(F::Title, R::new(x, y, w, self.p(30.0)), t.ink, tr("Browser extensions"));
        y += self.p(40.0);
        y += self.para(x, y, w, tr("Your browser handles changes. Check the profile there first. Firefox opens its current profile. Sizes include old versions still on disk."), F::Body, t.muted, 1.45);
        y += self.para(x, y, w, &said(&self.addon_status), F::Body, t.accent_ink, 1.45) + self.p(16.0);
        let items = self.addons.take().unwrap_or_default();
        for (i, e) in items.iter().enumerate() {
            self.sep(x, y, w);
            let b = self.button_w(true, false, false, tr("Manage||browser extensions"));
            let col = w - b - self.p(14.0);
            self.cv.text(F::Semi, R::new(x, y+self.p(10.0), col, self.p(23.0)), t.ink, &e.name);
            let detail = format!("{:?} · {} · {}", e.browser, e.profile, e.bytes.map_or_else(|| tr("Size unknown").into(), size));
            self.cv.text(F::Body, R::new(x, y+self.p(34.0), col, self.p(23.0)), t.muted, &detail);
            self.button(x + w - b, y + self.p(16.0), true, false, None, tr("Manage||browser extensions"), Act::Manage(i));
            self.labels.push((Act::Manage(i), fill("Manage {name}, {detail}||browser extension", &[("name", &e.name), ("detail", &detail)])));
            y += self.p(66.0);
        }
        self.addons = Some(items);
        self.ends(y + self.p(12.0), main.bottom());
    }
    fn settings(&mut self, main: R) {
        let t = self.t();
        let (x0, w) = (main.x + self.p(PAD), main.w - self.p(PAD * 2.0));
        let mut y = main.y + self.p(17.0) - self.p(self.scroll);
        self.cv.text(F::Title, R::new(x0, y, w, self.p(26.0)), t.ink, tr("Settings"));
        y += self.p(26.0 + 22.0);
        self.cv.text(F::Bold, R::new(x0, y, w, self.p(20.0)), t.ink, tr("Theme"));
        y += self.p(20.0 + 12.0);
        // Cards: the title bar's picture, the name, and the theme's colours.
        let (cw, ch, gap) = (self.p(206.0), self.p(118.0), self.p(14.0));
        let per = ((w + gap) / (cw + gap)).max(1);
        if self.cards_scale != self.cv.scale || self.cards.len() != THEMES.len() {
            self.cards = THEMES.iter().map(|th| art::draw(art::svg_of(th.id), (art::W * 64.0 / art::H * self.cv.scale) as i32, self.p(64.0))).collect();
            self.cards_scale = self.cv.scale;
        }
        self.cv.open(Role::Panel, tr("Theme"));
        for (i, th) in THEMES.iter().enumerate() {
            let (cx, cy) = (x0 + (i as i32 % per) * (cw + gap), y + (i as i32 / per) * (ch + gap));
            let r = R::new(cx, cy, cw, ch);
            let on = i == self.theme;
            let rad = self.p(8.0);
            let (e, edge) = if on { (self.p(2.0).max(2), t.accent) } else { (self.p(1.0).max(1), if self.hot(Act::Theme(i)) { t.line_strong } else { t.line }) };
            self.cv.round(r, rad, edge);
            let inner = r.inset(e);
            self.cv.fill(inner, th.surface);
            let top = R::new(inner.x, inner.y, inner.w, self.p(64.0) - e);
            self.cv.fill(top, th.bg);
            let old = self.cv.clip(top);
            if let Some((a, _, c)) = th.beam { self.cv.fill(R::new(top.x, top.y, top.w, self.p(4.0)), a); self.cv.fill(R::new(top.x, top.y + self.p(4.0), top.w, self.p(1.0)), c); }
            if let Some(pm) = self.cards[i].take() {
                // The right part of the picture, where the most is.
                let pw = pm.width() as i32;
                let px = top.right() - pw + (pw as f32 * 0.06) as i32;
                let (cw0, left) = (inner.w as f32, inner.x);
                art::put(&mut self.cv, &pm, px, r.y, &|x| { let c = (px + x - left) as f32 / cw0; ((c - 0.22) / 0.3).clamp(0.0, 1.0) });
                self.cards[i] = Some(pm);
            }
            self.cv.unclip(old);
            self.cv.text(F::Mark, R::new(top.x + self.p(10.0), top.y, self.p(60.0), top.h), th.accent_ink, "始末");
            self.corners(inner, rad - e, edge);
            let ly = top.bottom();
            let nh = self.p(26.0);
            let nw = self.cv.text(F::Semi, R::new(inner.x + self.p(12.0), ly + self.p(8.0), inner.w, nh), th.ink, tr(th.name));
            self.cv.text(F::Body, R::new(inner.x + self.p(18.0) + nw, ly + self.p(8.0), inner.w, nh), th.muted, th.signs);
            let s = self.p(14.0);
            for (k, c) in [th.accent, th.ok, th.warn, th.line_strong].into_iter().enumerate() {
                self.cv.round(R::new(inner.x + self.p(12.0) + k as i32 * (s + self.p(6.0)), ly + self.p(8.0) + nh, s, s), s / 2, c);
            }
            self.hit(r, Act::Theme(i));
        }
        self.cv.end();
        let rows = (THEMES.len() as i32 + per - 1) / per;
        y += rows * (ch + gap) + self.p(10.0);
        let pr = self.prefs;
        let keep = KEEP.map(|d| count("{n} days", d, &[]));
        // Each row: its number for Act::Set, its name, its choices, the one chosen, and what that means.
        let mut rows: Vec<(u8, &str, Vec<&str>, u8, String)> = vec![
            (11, tr("Language"), std::iter::once(tr("Same as Windows")).chain(Lang::ALL.iter().map(|l| l.name())).collect(), pr.lang.and_then(|l| Lang::ALL.iter().position(|a| *a == l)).map_or(0, |i| i as u8 + 1), tr("Names of programs stay as they are, and so do the problem report and a saved list.").into()),
            (0, tr("Animations"), vec![tr("Like Windows"), tr("Off||animations")], pr.motion, if pr.motion == 1 { tr("Nothing moves.") } else if self.sys_smooth { tr("On, because they're on in Windows.") } else { tr("Off, because they're off in Windows.") }.into()),
            (1, tr("Removed things stay"), vec![keep[0].as_str(), &keep[1], &keep[2]], pr.keep, count("In the box for {n} days, so Undo can bring them back. Then they're deleted.", pr.days(), &[])),
            (2, tr("Ticked for you"), vec![tr("What is surely its own"), tr("Nothing||is ticked for you")], pr.tick, if pr.tick == 0 { tr("Leftovers that surely belonged to the program are ticked, ready to clean up.") } else { tr("Nothing is ticked. You tick each leftover yourself.") }.into()),
            (3, tr("Uninstallers"), vec![tr("Show their windows"), tr("Quiet for several"), tr("Quiet when they can")], pr.quiet, match pr.quiet { 0 => tr("Each uninstaller asks its own questions, also when you pick several."), 1 => tr("One program: its uninstaller asks its questions. Several: they run quietly, one after the other."), _ => tr("Uninstallers run without their questions, where the program allows it.") }.into()),
        ];
        let w8 = self.always;
        rows.push((4, tr("Watch installations"), if w8.can { vec![tr("Only when I start one"), tr("Always||watch installations")] } else { vec![] }, w8.on as u8, w8.words().into()));
        if w8.can && w8.on { rows.push((5, tr("After an installation"), vec![tr("Say so"), tr("Say nothing")], pr.tell, if pr.tell == 0 { tr("A small message says what was installed. Not for updates.") } else { tr("Shimatsu says nothing. What it noted is on the Watch page.") }.into())); }
        // Updates goes through this same loop: drawn by a loop of its own, rustc 1.99's LLVM crashed on it in release
        // builds ("SmallVector unable to grow").
        rows.push((10, tr("Restore point"), vec![tr("Off||restore point"), tr("Before removing")], pr.point as u8,
            tr("At most one in 24 hours. Needs administrator rights. Windows may reuse a recent point. If it cannot confirm one, that removal stops, and the next one asks again.").into()));
        rows.push((9, tr("Updates"), vec![tr("Once a day"), tr("Only when I ask")], pr.updates, self.update_words()));
        // Narrow: the names only as wide as the longest needs, so the choices have room.
        let widest = rows.iter().map(|r| self.cv.width(F::Semi, r.1)).max().unwrap_or(0) + self.p(20.0);
        let lw = if w < self.p(640.0) { widest.min(self.p(220.0)) } else { self.p(220.0) };
        for (r, label, choices, on, said) in rows.iter() {
            self.sep(main.x, y, main.w);
            y += self.p(14.0);
            // For a reader it's the name of its choices.
            self.cv.hush += !choices.is_empty() as u32;
            self.cv.text(F::Semi, R::new(x0, y, lw, self.p(30.0)), t.ink, label);
            self.cv.hush = 0;
            // Nothing to choose: the words stand in the choices' place.
            if choices.is_empty() { y += self.p(5.0); y += self.para(x0 + lw + self.p(10.0), y, w - lw - self.p(10.0), said, F::Body, t.muted, 1.45) + self.p(17.0); continue; }
            let mut bx = x0 + lw + self.p(10.0);
            self.cv.open(Role::Panel, label);
            for (k, c) in choices.iter().enumerate() {
                // One that would run past the edge starts a line of its own.
                if bx > x0 + lw + self.p(10.0) && bx + self.button_w(true, k as u8 == *on, false, c) > x0 + w { bx = x0 + lw + self.p(10.0); y += self.p(30.0 + 8.0); }
                bx += self.button(bx, y, true, k as u8 == *on, None, c, Act::Set(*r, k as u8)) + self.p(8.0);
            }
            self.cv.end();
            y += self.p(30.0 + 6.0);
            y += self.para(x0 + lw + self.p(10.0), y, w - lw - self.p(10.0), said, F::Body, t.muted, 1.45) + self.p(12.0);
        }
        y = self.updates_row(x0, w, lw, y);
        self.sep(main.x, y, main.w);
        let rh = self.p(52.0);
        self.cv.text(F::Semi, R::new(x0, y, lw, rh), t.ink, tr("Browser extensions"));
        self.button(x0 + lw + self.p(10.0), y + self.p(11.0), true, false, None, tr("Read extension details"), Act::Extensions);
        y += rh;
        self.sep(main.x, y, main.w);
        self.cv.text(F::Semi, R::new(x0, y, lw, rh), t.ink, tr("Problems"));
        let b = self.button(x0 + lw + self.p(10.0), y + (rh - self.p(30.0)) / 2, true, false, None, tr("Show the list"), Act::Problems(0));
        y += self.beside(x0 + lw + self.p(22.0) + b, y, w - lw - self.p(22.0) - b, tr("What went wrong in Shimatsu, without names. It stays on this PC."));
        self.sep(main.x, y, main.w);
        self.cv.text(F::Semi, R::new(x0, y, lw, rh), t.ink, tr("Version"));
        let kind = match crate::setup::portable() { Some(f) => fill("{version}, portable. These settings are in {path}.", &[("version", &crate::setup::VERSION), ("path", &f.display())]), None => crate::setup::VERSION.to_string() };
        self.cv.aloud(R::new(x0 + lw + self.p(10.0), y, w - lw - self.p(10.0), rh), Role::Text, &kind);
        let kind = self.cv.short(F::Body, &kind, w - lw - self.p(10.0));
        self.cv.hush += 1;
        self.cv.text(F::Body, R::new(x0 + lw + self.p(10.0), y, w - lw - self.p(10.0), rh), t.muted, &kind);
        self.cv.hush -= 1;
        y += rh;
        self.sep(main.x, y, main.w);
        self.cv.text(F::Semi, R::new(x0, y, lw, rh), t.ink, tr("About"));
        let (bx, by) = (x0 + lw + self.p(10.0), y + (rh - self.p(30.0)) / 2);
        let b = self.button(bx, by, true, false, None, tr("Licences"), Act::Legal(true)) + self.p(8.0);
        let b = b + self.button(bx + b, by, true, false, None, tr("Shimatsu's web page"), Act::Web) + self.p(12.0);
        y += self.beside(bx + b, y, w - lw - self.p(10.0) - b, tr("© 2026 invictus-1. Free software under the GPL 3, without any warranty."));
        self.ends(y, main.bottom());
    }
    /// A line's words beside its button, on two lines or more if they need them. Returns the line's height.
    fn beside(&mut self, x: i32, y: i32, w: i32, s: &str) -> i32 {
        let c = self.t().muted;
        let lh = self.p(14.0 * 1.45);
        let n = self.cv.wrap(F::Body, s, w, 8).len() as i32;
        let h = self.p(52.0).max(lh * n + self.p(16.0));
        // One line stands level with the button; more begin a little higher.
        self.para(x, if n > 1 { y + self.p(8.0) } else { y + (self.p(52.0) - lh) / 2 }, w, s, F::Body, c, 1.45);
        h
    }
    /// What "Updates" in Settings says: how often Shimatsu asks, or what came of asking.
    fn update_words(&self) -> String {
        use live::Up;
        match &self.update {
            None | Some(Up::Fresh(true) | Up::Failed(_, true)) => if self.prefs.updates == 0 { tr("Once a day, while this window is open, Shimatsu asks GitHub whether there's a newer version. It only tells you: nothing is downloaded or installed without your click.").into() } else { tr("Shimatsu asks GitHub only when you press Check now. Nothing is downloaded or installed without your click.").into() },
            Some(Up::Checking) => tr("Asking GitHub…").into(),
            Some(Up::Fresh(false)) => fill("Shimatsu {version} is the newest version.", &[("version", &crate::setup::VERSION)]),
            Some(Up::Failed(e, _)) => said(e),
            Some(Up::Fetching) => tr("Downloading, and checking that it's signed as Shimatsu's…").into(),
            Some(Up::Ready(_)) => tr("Opening the setup. Shimatsu closes so it can be updated.").into(),
            Some(Up::Newer(r, _)) => fill("Shimatsu {version} is out. You have {own}.", &[("version", &r.version), ("own", &crate::setup::VERSION)]),
        }
    }
    /// Under "Updates" in Settings: the button to ask now, and a newer version's news.
    fn updates_row(&mut self, x0: i32, w: i32, lw: i32, mut y: i32) -> i32 {
        use live::Up;
        let t = self.t();
        let (x, pw) = (x0 + lw + self.p(10.0), w - lw - self.p(10.0));
        if !matches!(self.update, Some(Up::Checking | Up::Fetching)) {
            self.button(x, y, true, false, None, tr("Check now"), Act::Check);
            y += self.p(30.0 + 14.0);
        }
        if let Some(Up::Newer(r, _)) = self.update.clone() {
            // What's new, as its page says it: a few plain lines.
            let lines: Vec<String> = r.notes.lines().map(|l| shimatsu_list::clean(l.trim_start_matches(['#', '*', '-', ' ', '>']).replace("**", "").as_str())).filter(|l| !l.is_empty()).take(10).collect();
            for l in &lines { y += self.para(x + self.p(12.0), y, pw - self.p(12.0), l, F::Body, t.muted, 1.45) + self.p(2.0); }
            y += self.p(8.0);
            let portable = crate::setup::portable().is_some() || r.setup.is_none() || r.sig.is_none();
            self.button(x, y, true, true, None, if portable { tr("Open the download page") } else { tr("Download and install") }, Act::Install);
            y += self.p(30.0 + 14.0);
        }
        y
    }
    /// Shimatsu's own licence, and those of the parts other people made.
    fn legal_page(&mut self, main: R) {
        let Some((was, mut lines)) = self.legal.take() else { return };
        let t = self.t();
        let (x0, w) = (main.x + self.p(PAD), (main.w - self.p(PAD * 2.0)).min(self.p(820.0)));
        if was != w {
            let terms = include_str!("../../ADDITIONAL-TERMS.md").replace("**", "").replace("[GNU General Public License](LICENSE)", "GNU General Public License").replace("## ", "").replace("# ", "");
            let parts = [terms.as_str(), include_str!("../../docs/third-party.txt"), include_str!("../../LICENSE")];
            lines = parts.join("\n\n\n").lines().flat_map(|l| if l.trim().is_empty() { vec![String::new()] } else { self.cv.wrap(F::Code, l, w, 40) }).collect();
        }
        let mut y = main.y + self.p(14.0) - self.p(self.scroll);
        self.button(x0, y, true, false, None, tr("Back to Settings"), Act::Legal(false));
        y += self.p(30.0 + 16.0);
        self.cv.text(F::Title, R::new(x0, y, w, self.p(26.0)), t.ink, tr("Licences"));
        y += self.p(26.0 + 14.0);
        let lh = self.p(18.0);
        for (k, l) in lines.iter().enumerate() {
            let ly = y + k as i32 * lh;
            if ly + lh < main.y || l.is_empty() { continue; }
            if ly > main.bottom() { break; }
            self.cv.text(F::Code, R::new(x0, ly, w, lh), t.ink, l);
        }
        self.ends(y + lines.len() as i32 * lh + self.p(14.0), main.bottom());
        self.legal = Some((w, lines));
    }
    /// What went wrong in Shimatsu itself, and all of the report before it's copied.
    fn problems_page(&mut self, main: R) {
        let Some(pr) = self.problems.take() else { return };
        let t = self.t();
        let (x0, w) = (main.x + self.p(PAD), (main.w - self.p(PAD * 2.0)).min(self.p(820.0)));
        let mut y = main.y + self.p(14.0) - self.p(self.scroll);
        self.button(x0, y, true, false, None, tr("Back to Settings"), Act::Problems(1));
        y += self.p(30.0 + 16.0);
        self.cv.text(F::Title, R::new(x0, y, w, self.p(26.0)), t.ink, tr("Problems"));
        y += self.p(26.0 + 10.0);
        y += self.para(x0, y, w, tr("When something goes wrong, Shimatsu writes down what, where and when, so it's easier to fix. It never writes down which programs you have or removed, names of files, folders or registry keys, or anything you typed. The list stays on this PC, and Shimatsu removes entries older than 30 days."), F::Body, t.muted, 1.45) + self.p(16.0);
        for (k, p) in pr.list.iter().enumerate() {
            if k > 0 { self.sep(x0, y, w); }
            y += self.p(12.0);
            let times = if p.times > 1 { count("{when}, {n} times", p.times as u64, &[("when", &words::moment(&p.when))]) } else { words::moment(&p.when) };
            let tw = self.cv.width(F::Small, &times);
            self.cv.text(F::Semi, R::new(x0, y, w - tw - self.p(12.0), self.p(22.0)), t.ink, tr(p.place));
            self.cv.text(F::Small, R::new(x0 + w - tw, y, tw + 2, self.p(22.0)), t.muted, &times);
            y += self.p(24.0);
            y += self.para(x0, y, w, tr(p.what), F::Body, t.ink, 1.45) + self.p(2.0);
            y += self.para(x0, y, w, tr(p.fix), F::Body, t.muted, 1.45) + self.p(4.0);
            let code = format!("code {}{}{}, {}, Shimatsu {}", p.code, if p.detail.is_empty() { "" } else { ", " }, p.detail, p.spot, p.version);
            self.cv.text(F::Code, R::new(x0, y, w, self.p(18.0)), t.muted, &code);
            y += self.p(18.0 + 12.0);
        }
        if pr.list.is_empty() {
            let s = if !pr.here { tr("This window doesn't keep the list, so it can't show it. Another Shimatsu window has it, or this one was started as administrator.") } else if pr.on { tr("The list is empty.") } else { tr("No list is kept right now.") };
            y += self.para(x0, y, w, s, F::Semi, t.ink, 1.45) + self.p(14.0);
        } else {
            self.sep(x0, y, w);
            y += self.p(14.0);
            self.cv.text(F::Bold, R::new(x0, y, w, self.p(20.0)), t.ink, tr("Report"));
            y += self.p(20.0 + 6.0);
            y += self.para(x0, y, w, tr("This is all that gets copied. Shimatsu never sends it: paste it wherever you ask for help."), F::Body, t.muted, 1.45) + self.p(10.0);
            let lines: Vec<String> = pr.report.lines().flat_map(|l| if l.is_empty() { vec![String::new()] } else { self.cv.wrap(F::Code, l, w - self.p(28.0), 8) }).collect();
            let lh = self.p(18.0);
            let box_ = R::new(x0, y, w, lh * lines.len() as i32 + self.p(24.0));
            self.cv.boxed(box_, self.p(6.0), t.raised, t.line);
            for (k, l) in lines.iter().enumerate() { self.cv.text(F::Code, R::new(x0 + self.p(14.0), y + self.p(12.0) + k as i32 * lh, w - self.p(28.0), lh), t.ink, l); }
            y = box_.bottom() + self.p(12.0);
            let copied = self.copied.is_some_and(|c| c.0 == 5 && c.1.elapsed().as_secs_f32() < 1.5);
            let b = self.button(x0, y, true, true, if copied { Some(ic::CHECK) } else { None }, if copied { tr("Copied") } else { tr("Copy report") }, Act::Problems(2));
            self.button(x0 + b + self.p(8.0), y, true, false, None, tr("Delete all"), Act::Problems(3));
            y += self.p(30.0 + 16.0);
        }
        if !pr.here { self.ends(y, main.bottom()); self.problems = Some(pr); return; }
        self.sep(x0, y, w);
        y += self.p(14.0);
        let lw = self.p(220.0);
        self.cv.hush += 1;
        self.cv.text(F::Semi, R::new(x0, y, lw, self.p(30.0)), t.ink, tr("Keep a list"));
        self.cv.hush -= 1;
        self.cv.open(Role::Panel, tr("Keep a list"));
        let b = self.button(x0 + lw + self.p(10.0), y, true, pr.on, None, tr("Yes"), Act::Problems(4));
        self.button(x0 + lw + self.p(18.0) + b, y, true, !pr.on, None, tr("No"), Act::Problems(5));
        self.cv.end();
        y += self.p(30.0 + 6.0);
        y += self.para(x0 + lw + self.p(10.0), y, w - lw - self.p(10.0), tr("No also deletes the list."), F::Body, t.muted, 1.45) + self.p(10.0);
        if pr.stuck { y += self.note(x0, y, w, ic::DASH, t.warn, tr("That didn't work, so nothing has changed. Another program may be using the list. Wait a moment and try again."), F::Body) + self.p(10.0); }
        if let Some(n) = self.notice.clone() { y += self.note(x0, y, w, ic::DASH, t.warn, &said(&n), F::Body) + self.p(10.0); }
        self.ends(y, main.bottom());
        self.problems = Some(pr);
    }
}

/// The sparks along the cut, the same every time.
fn sparks(t: &Theme) -> String {
    let rnd = |i: u32, k: u32| { let v = ((i * 97 + k * 31) as f32 * 12.9898).sin() * 43758.5453; v - v.floor() };
    let mut s = String::new();
    for i in 0..22u32 {
        let x = 300.0 + rnd(i, 7) * 570.0;
        let y = 34.0 - x * 0.031;
        let c = if i % 3 != 0 { format!("#{:06x}", t.accent_ink) } else { "#fff".into() };
        s += &format!(r#"<path d="M{x:.1} {y:.1}l{:.1} {:.1}" stroke="{c}" stroke-width="{:.2}" stroke-linecap="round" opacity="{:.2}"/>"#, 6.0 + rnd(i, 3) * 20.0, -(2.0 + rnd(i, 4) * 13.0), 0.7 + rnd(i, 5) * 1.2, 0.45 + rnd(i, 6) * 0.5);
    }
    s
}
/// The broom's stroke with its front at `e` (0 to 880 across the row): clean behind, bristle marks, dust ahead.
fn stroke(e: f32, t: &Theme) -> String {
    let rnd = |i: u32, k: u32| { let v = ((i * 97 + k * 31) as f32 * 12.9898).sin() * 43758.5453; v - v.floor() };
    let mut s = format!(r##"<path d="M-20 -2H{e:.1}Q{:.1} 21 {:.1} 45H-20z" fill="#{:06x}"/>"##, e + 16.0, e - 12.0, t.surface);
    for i in 0..30u32 {
        let y = 2.0 + i as f32 * 1.35;
        let x = (e - 530.0) + rnd(i, 2) * 190.0;
        s += &format!(r##"<path d="M{x:.1} {:.1}C{:.1} {:.1} {:.1} {:.1} {:.1} {y:.1}" fill="none" stroke="#{:06x}" stroke-width="{:.2}" opacity="{:.2}" stroke-linecap="round"/>"##,
            y + rnd(i, 5) * 2.0, x + 120.0, y - 3.0, e - 160.0, y + 3.0, e - 24.0 + rnd(i, 3) * 36.0, t.accent, 0.8 + rnd(i, 4) * 2.4, 0.15 + rnd(i, 6) * 0.65);
    }
    for i in 0..26u32 {
        s += &format!(r##"<circle cx="{:.1}" cy="{:.1}" r="{:.2}" fill="#{:06x}" opacity="{:.2}"/>"##, e + 16.0 + rnd(i, 7) * 110.0, rnd(i, 8) * 43.0, 0.8 + rnd(i, 9) * 2.0, t.muted, 0.8 - rnd(i, 7) * 0.55);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::AtomicBool, mpsc, Arc};
    /// The window with nobody behind it: what it would ask for comes out at the end, nothing is done.
    fn window() -> (App, mpsc::Receiver<Ask>, mpsc::Sender<News>) {
        let ((ask, asked), (tell, news)) = (mpsc::channel(), mpsc::channel());
        let a = App::with_live(1.0, Live { ask, news, quit: Arc::new(AtomicBool::new(false)), stop: Arc::new(AtomicBool::new(false)), hurry: Arc::new(AtomicBool::new(false)) });
        while asked.try_recv().is_ok() {}
        (a, asked, tell)
    }
    fn item(ticked: bool, locked: bool, i: usize) -> Item { Item { name: format!("thing {i}"), place: String::new(), bytes: 1, ticked, says: String::new(), how: vec![], guess: String::new(), files: vec![], warn: String::new(), folder: false, real: Some((0, i)), locked } }
    #[test]
    fn damaged_program_sizes_do_not_stop_the_list() {
        let mut a = App::new(1.0);
        a.cv.resize(1320, 812);
        for p in &mut a.progs { p.bytes = u64::MAX; p.ticked = true; }
        a.render();
        assert!(a.spot(Act::Pick(0)).is_some());
    }
    #[test]
    fn what_another_program_uses_is_never_ticked() {
        let (mut a, asked, _t) = window();
        a.groups = vec![Group { kind: 0, words: String::new(), items: vec![item(true, false, 0), item(false, true, 1), item(false, false, 2)], open: true }];
        a.act(Act::GroupTick(0));
        assert_eq!(a.groups[0].items.iter().map(|i| i.ticked).collect::<Vec<_>>(), [true, false, true]);
        a.act(Act::ItemTick(0, 1));
        assert!(!a.groups[0].items[1].ticked);
        // Even if it came to be ticked some other way, it isn't asked for.
        a.groups[0].items[1].ticked = true;
        a.act(Act::CleanUp);
        assert!(matches!(asked.try_recv(), Ok(Ask::Clean(v)) if v == [(0, vec![0, 2])]));
        a.stage = None;
        a.act(Act::GroupTick(0));
        assert!(!a.groups[0].items[0].ticked && !a.groups[0].items[2].ticked);
    }
    #[test]
    fn restore_point_is_optional_and_remembered() {
        let mut p = Prefs::default();
        assert!(!p.point);
        p.read("point", "1");
        assert!(p.point && p.text().contains("point=1"));
    }
    #[test]
    fn tab_order_round_trips_on_every_page() {
        let mut a = App::new(1.0);
        a.cv.resize(1320, 812);
        for (page, ..) in PAGES {
            a.act(Act::Page(page));
            a.render();
            let all: Vec<_> = a.stops().map(|(_, act)| act).collect();
            let mut list: Vec<Act> = vec![];
            for x in &all { if !list.contains(x) { list.push(*x); } }
            if all.len() != list.len() { println!("{page:?}: {} controls drawn twice", all.len() - list.len()); }
            assert!(!list.is_empty());
            a.keyboard = None;
            // Every control once, then round again: Tab never sticks.
            for act in &list { a.tab(false); assert_eq!(a.keyboard, Some(*act), "{page:?}"); }
            a.tab(false);
            a.tab(true);
            assert_eq!(a.keyboard.as_ref(), list.last());
        }
        a.keyboard = Some(Act::Page(Page::History));
        a.key(0x0D, false);
        assert_eq!(a.page, Page::History);
    }
    #[test]
    fn long_folder_keeps_the_buttons_and_scrolls_separately() {
        let mut a = App::new(1.0);
        a.cv.resize(1320, 630);
        a.progs[a.sel].folder = "sample folder ".repeat(125);
        a.render();
        let before = a.spot(Act::UninstallOne);
        assert!(a.detail_room > 240.0);
        a.key(0x22, true);
        a.render();
        assert!(a.detail_offset > 0.0 && a.scroll == 0.0);
        assert_eq!(a.spot(Act::UninstallOne), before);
    }
    #[test]
    fn uninstall_stays_first_in_the_menu() {
        let mut a = App::new(1.0);
        a.cv.resize(1320, 812);
        a.render();
        let (x, y) = a.spot(Act::Pick(a.sel)).unwrap();
        a.right_click(x, y);
        let names: Vec<String> = a.menu.as_ref().unwrap().items.iter().map(|v| v.0.clone()).collect();
        let at = |t: &str| names.iter().position(|n| n.starts_with(t)).unwrap_or(usize::MAX);
        assert!(at("Uninstall") == 0 && at("Tick") == 1 && at("Hide from All") == 2 && at("Copy its name") > 2, "{names:?}");
    }
    #[test]
    fn hide_and_show_clear_the_tick() {
        let mut a = App::new(1.0);
        let i = a.sel;
        a.act(Act::Clear);
        a.progs[i].ticked = true;
        a.act(Act::Visibility(i));
        assert!(!a.shown().contains(&i) && a.ticked().is_empty());
        a.act(Act::Filter(HIDDEN));
        assert_eq!(a.shown(), [i]);
        a.cv.resize(1320, 812);
        a.progs[(i + 1) % 2].ticked = true;
        a.render();
        assert!(a.spot(Act::Tick(i)).is_none() && a.spot(Act::Uninstall).is_none());
        a.act(Act::UninstallOne);
        assert!(!a.busy());
        a.act(Act::Visibility(i));
        a.act(Act::Filter(0));
        assert!(a.shown().contains(&i) && a.hidden.is_empty());
    }
    #[test]
    fn nothing_goes_that_is_not_shown() {
        let mut a = App::new(1.0);
        for p in a.progs.iter_mut() { p.ticked = false; }
        a.act(Act::Tick(0));
        a.find = "no program is called this".into();
        a.act(Act::Uninstall);
        assert!(!a.busy() && a.find.is_empty() && a.notice.is_some() && a.progs[0].ticked);
        a.act(Act::Uninstall);
        assert!(a.busy());
    }
    #[test]
    fn the_six_pages_have_separate_buttons_on_a_short_screen() {
        for (w, h, scale) in [(1040, 600, 1.0), (1920, 1040, 2.0), (1920, 1040, 3.0), (1920, 1080, 3.0)] {
            let mut a = App::new(scale);
            a.cv.resize(w, h);
            a.render();
            let mut end = a.p(TOP);
            for (pg, name, _) in PAGES {
                let action = Act::Page(pg);
                let r = a.hits.iter().find(|(_, b)| *b == action).unwrap().0;
                assert!(r.y >= end && r.bottom() <= h && r.h >= a.p(38.0), "{h} {name}");
                let (x, y) = a.spot(action).unwrap();
                assert_eq!(a.at(x, y), Some(action), "{h} {name}");
                end = r.bottom();
            }
        }
    }
    #[test]
    fn f5_reads_the_list_again_once() {
        let (mut a, asked, tell) = window();
        a.page = Page::Programs;
        a.loading = false;
        a.key(0x74, false);
        assert!(matches!(asked.try_recv(), Ok(Ask::List)) && a.loading);
        a.key(0x74, false);
        assert!(asked.try_recv().is_err());
        tell.send(News::Listed(vec![])).unwrap();
        a.news();
        assert!(!a.loading);
    }
    #[test]
    fn the_search_box_is_only_where_it_finds_something() {
        let mut a = App::new(1.0);
        a.cv.resize(1320, 812);
        for (p, yes) in [(Page::Programs, true), (Page::Leftovers, false), (Page::Watch, false), (Page::History, true), (Page::Startup, true), (Page::Settings, false)] {
            a.act(Act::Page(p));
            a.render();
            assert_eq!(a.at(100, 30) == Some(Act::Find), yes, "{p:?}");
            a.key(0x46, true);
            assert_eq!(a.finding, yes, "{p:?}");
        }
    }
    #[test]
    fn nothing_is_deleted_for_good_without_asking() {
        let (mut a, asked, tell) = window();
        let past = |job: &str| Past { color: 0, name: job.into(), what: String::new(), bytes: 1, left: String::new(), job: Some(job.into()), things: vec![] };
        a.history = vec![past("1|A:2"), past("3"), past("4")];
        a.act(Act::EraseYes);
        a.act(Act::Erase(1));
        assert!(asked.try_recv().is_err());
        a.act(Act::EraseNo);
        a.act(Act::EraseYes);
        assert!(asked.try_recv().is_err());
        a.act(Act::Erase(1));
        a.act(Act::EraseYes);
        assert!(matches!(asked.try_recv(), Ok(Ask::Erase(v)) if v == ["3"]));
        // While that goes on, nothing else is asked for.
        a.act(Act::EraseAll);
        a.act(Act::EraseYes);
        assert!(asked.try_recv().is_err());
        tell.send(News::Erased(vec![], 0)).unwrap();
        a.news();
        // All of it: first what the search hides is shown.
        a.find = "4".into();
        a.act(Act::EraseAll);
        assert!(a.find.is_empty());
        // The list came anew meanwhile: the lines may be other ones, so the question is gone.
        tell.send(News::History(vec![])).unwrap();
        a.news();
        a.act(Act::EraseYes);
        assert!(asked.try_recv().is_err());
        a.history = vec![past("1|A:2"), past("4")];
        a.act(Act::EraseAll);
        a.act(Act::EraseYes);
        assert!(matches!(asked.try_recv(), Ok(Ask::Erase(v)) if v == ["1|A:2", "4"]));
    }
    #[test]
    fn undo_offers_to_swap_only_after_something_was_in_the_way() {
        let (mut a, asked, tell) = window();
        let past = |job: &str| Past { color: 0, name: "x".into(), what: String::new(), bytes: 1, left: String::new(), job: Some(job.into()), things: vec![] };
        a.history = vec![past("1|A:2"), past("3")];
        a.act(Act::Undo(0));
        assert!(matches!(asked.try_recv(), Ok(Ask::Undo(j, false)) if j == "1|A:2"));
        let back = |done, taken| shimatsu_remove::helper::Back { done, taken, wrong: vec!["x".into(); taken] };
        tell.send(News::Undone(back(1, 1), Some("1|A:2".into()))).unwrap();
        a.news();
        while asked.try_recv().is_ok() {}
        // The other box's part may have come back already.
        a.history = vec![past("A:2"), past("3")];
        a.act(Act::Undo(1));
        assert!(matches!(asked.try_recv(), Ok(Ask::Undo(_, false))));
        a.stage = None;
        tell.send(News::Undone(back(0, 1), Some("1|A:2".into()))).unwrap();
        a.news();
        while asked.try_recv().is_ok() {}
        a.act(Act::Undo(0));
        assert!(matches!(asked.try_recv(), Ok(Ask::Undo(_, true))));
        a.stage = None;
        tell.send(News::Undone(back(0, 0), None)).unwrap();
        a.news();
        assert!(a.notice.unwrap().contains("nothing left"));
    }
}
#[cfg(test)]
#[path = "watch_page_tests.rs"]
mod watch_page_tests;
#[cfg(test)]
#[path = "speak_tests.rs"]
mod speak_tests;
#[cfg(test)]
#[path = "words_tests.rs"]
mod words_tests;
