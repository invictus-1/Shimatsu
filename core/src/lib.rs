// SPDX-License-Identifier: GPL-3.0-only

//! The only part of Shimatsu that changes anything on a PC. The window and the search ask; this decides.
//! Nothing is deleted: files and folders are moved into a box on the same drive, registry entries are saved first.
//! Every step is in a journal before it happens, so a power cut leaves nothing half done.
pub mod cut;
pub mod files;
pub mod guard;
pub mod here;
pub mod journal;
pub mod names;
pub mod reg;
pub mod rules;
pub mod sched;
pub mod vault;

use files::{Size, Tag};
use names::{show, Name};
pub use rules::World;
pub use vault::{Clash, Job, Vault};

pub type Res<T> = Result<T, No>;

/// What stays by a rule of its own, in the words shown: nothing went wrong then.
pub const KEPT: [&str; 5] = ["This firewall rule keeps something out, so it stays.", "It's a driver or a part of Windows. Only its own uninstaller should remove that.",
    "It runs as an account with a password, which undo couldn't give back.", "It starts something other than a program, so it stays.", "It runs with a saved password, which undo couldn't give back."];

/// Why something wasn't done.
#[derive(Clone, Debug, PartialEq)]
pub enum No {
    Gone, Taken, Denied, InUse, Link, Elsewhere, OddName, Place, Windows, OtherPerson, Personal, Ours, NotOurs, Away, Changed, NeedsAdmin, WithOther, OtherWindow, Damaged, Newer, Half, Guarded, Raised, Without, Needed, Unplugged, Full,
    Lives(String),
    Failed(String),
}
impl std::fmt::Display for No {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            No::Gone => "It isn't there any more.",
            No::Taken => "Something else is there now.",
            No::Denied => "Windows doesn't allow it.",
            No::InUse => "A program is using it.",
            No::Link => "A link leads somewhere else.",
            No::Elsewhere => "It isn't on one of this PC's own drives.",
            No::OddName => "Its name could mean something else.",
            No::Place => "That's a place Windows or you need, not a program's own.",
            No::Windows => "That belongs to Windows.",
            No::OtherPerson => "That belongs to another account on this PC.",
            No::Personal => "It's among your own files, so only you can tick it.",
            No::Ours => "That's Shimatsu's own.",
            No::NotOurs => "Someone else made a folder where the box should be.",
            No::Away => "It's only online right now. Download it first.",
            No::Changed => "It changed in the meantime.",
            No::NeedsAdmin => "That needs administrator rights.",
            No::WithOther => "It goes along with the folder it's in.",
            No::OtherWindow => "Shimatsu is already busy in another window.",
            No::Newer => "A newer Shimatsu made this.",
            No::Full => "The drive is full.",
            No::Unplugged => "Its drive isn't connected right now.",
            No::Damaged => "The backup is damaged.",
            No::Guarded => "It belongs to a program that protects this PC. Only that program's own uninstaller should remove it.",
            No::Raised => "Shimatsu was started as administrator. Close it and open it the normal way; it asks by itself when it needs more.",
            No::Without => "The program it starts isn't there, so it stays in the box.",
            No::Needed => "Something that had to stay still needs it.",
            No::Half => "Windows stopped it halfway. Shimatsu puts it right the next time it starts.",
            No::Lives(who) => return write!(f, "Another program lives there: {who}."),
            No::Failed(s) => return f.write_str(s),
        })
    }
}

/// One thing to remove: a file or folder, a registry key with everything in it, one value in a key,
/// a service by its name, or a scheduled task by its path (`\Folder\Name`).
/// Files are `C:\...`, keys are Windows' own names, `\REGISTRY\MACHINE\...`.
#[derive(Clone, Debug, PartialEq)]
pub enum What { File(Name), Key(Name), Value(Name, Name), Service(Name), Task(Name) }
impl std::fmt::Display for What {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self { What::File(p) => f.write_str(&show(p)), What::Key(k) => f.write_str(&reg::known(k)), What::Value(k, v) => write!(f, "{}, value \"{}\"", reg::known(k), show(v)), What::Service(n) => write!(f, "Service \"{}\"", show(n)), What::Task(p) => write!(f, "Scheduled task {}", show(p)) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Waiting,
    /// On its way into the box.
    Going,
    Boxed,
    /// It wasn't removed, and why.
    Stays(String),
    /// On its way back.
    Returning,
    Returned,
    Erasing,
    /// Gone for good, after its time in the box was up.
    Erased,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub what: What,
    /// The person ticked this one themself.
    pub by_hand: bool,
    /// What it is, in plain words. Kept for the history.
    pub note: String,
    pub state: State,
    pub size: Size,
    /// A file's marks: read-only, hidden and so on.
    pub marks: u32,
    /// Where it is in the box.
    pub place: Name,
    /// Which file or folder it is, whatever it's called. So another stick with the same letter isn't taken for this one.
    pub tag: Tag,
}
impl Item { pub fn new(what: What, by_hand: bool, note: &str) -> Item { Item { what, by_hand, note: note.into(), state: State::Waiting, size: Size::default(), marks: 0, place: vec![], tag: Tag::default() } } }
