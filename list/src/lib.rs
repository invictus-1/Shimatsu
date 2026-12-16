// SPDX-License-Identifier: GPL-3.0-only

//! What is installed on this PC: programs, and apps from the Store. Only reads, never changes anything.
pub mod classic;
pub mod command;
pub mod disk;
pub mod find;
pub mod kept;
pub mod packages;
pub mod size;
pub mod store;
pub mod used;
pub mod watch;

use shimatsu_core::{names::*, World};

/// A day without a time, as `(2026, 12, 3)`. Sorts by itself.
pub type Day = (u16, u16, u16);

#[derive(Clone, Debug, PartialEq)]
pub enum From {
    Managed(packages::Manager, String),
    /// It has its own uninstaller.
    Setup,
    /// Installed by Windows' own installer, with its number.
    Msi(String),
    /// Steam takes it away, with its number there.
    Steam(String),
    /// A Store app, with its full name and its family.
    Store(String, String),
}

/// Why its own uninstaller won't work.
#[derive(Clone, Debug, PartialEq)]
pub enum Broken { None, NoUninstaller, Missing(String), Unknown, NoPackage }
impl std::fmt::Display for Broken {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Broken::None => "",
            Broken::NoUninstaller => "It didn't tell Windows how to remove it.",
            Broken::Missing(p) => return write!(f, "Its uninstaller is gone: {p}"),
            Broken::Unknown => "Windows' installer doesn't know it any more.",
            Broken::NoPackage => "The file Windows needs to remove it is gone.",
        })
    }
}

/// Why Windows leaves it out of both of its lists.
#[derive(Clone, Debug, PartialEq)]
pub enum Hidden {
    /// The program asked for it.
    Asked,
    /// An update of another program.
    Update,
    /// A part of Windows, of an app or of a program, or shared by several.
    Part,
    /// Windows' installer doesn't know it any more.
    NoWay,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Role {
    Own,
    /// Other programs may need it, like Visual C++.
    Shared,
    /// Part of Windows.
    Windows,
    /// Its maker switched removing off.
    Fixed,
}

#[derive(Clone, Debug)]
pub struct Program {
    pub from: From,
    /// Its entries in the registry, as full names. More than one if it registered twice. None for Store apps.
    pub keys: Vec<Name>,
    pub name: String,
    pub maker: String,
    pub version: String,
    pub day: Option<Day>,
    /// The day is only when its entry last changed.
    pub about: bool,
    /// When it was last started from the desktop, the taskbar or the Start menu, in Windows' own count. Not knowing isn't "never".
    pub used: Option<u64>,
    /// The folder it lives in.
    pub home: Option<Name>,
    /// It said so itself. Otherwise we worked it out from its picture or its uninstaller.
    pub told: bool,
    /// A package that only lends a normal program its identity, for Windows' right-click menu for example: the folder
    /// its files are really in, as Windows knows it.
    pub outside: Option<Name>,
    /// Its drive isn't connected right now, so nothing can be said about it.
    pub unplugged: bool,
    /// How big it says it is.
    pub claims: Option<u64>,
    pub icon: String,
    pub only_me: bool,
    pub remove: String,
    /// The same without questions, if it offers that.
    pub quiet: String,
    pub broken: Broken,
    pub hidden: Option<Hidden>,
    pub role: Role,
    /// It protects this PC, as an antivirus or a backup does. Only its own uninstaller may remove it.
    pub guarded: bool,
}

impl Program {
    /// Is this a package that came with that program? Its files are in that program's folder, so it isn't another program.
    pub fn helps(&self, p: &Program) -> bool {
        matches!((&self.outside, &p.home), (Some(mine), Some(home)) if within(&up(mine), &up(home)))
    }
}

/// Everything there is, also what Windows leaves out (`hidden`). Sorted by name.
pub fn all(t: &World) -> Vec<Program> {
    let (mut a, b) = std::thread::scope(|s| {
        let store = s.spawn(store::list);
        (classic::list(t), store.join().unwrap_or_default())
    });
    a.extend(b);
    for p in &mut a { p.guarded = t.protects(&p.keys, p.home.as_deref().unwrap_or_default()); }
    used::fill(&mut a, t);
    a.sort_by_cached_key(|p| (p.name.to_lowercase(), p.version.clone(), p.keys.clone()));
    a
}

/// Text from somebody else, ready to be shown: nothing invisible, nothing that turns the line around, not endless.
pub fn clean(s: &str) -> String {
    // The marks for "left to right" and back are kept out, so a name like "txt.exe" can't pretend to be "exe.txt".
    let odd = |c: char| matches!(c as u32, 0xAD | 0x61C | 0x180E | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F | 0xFEFF | 0xFFF9..=0xFFFB | 0xE0000..=0xE0FFF);
    let t: String = s.chars().filter(|&c| !odd(c)).map(|c| if c.is_control() || c.is_whitespace() { ' ' } else { c }).collect();
    let t = t.split(' ').filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
    if t.chars().count() <= 200 { return t; }
    t.chars().take(199).collect::<String>().trim_end().to_string() + "…"
}
