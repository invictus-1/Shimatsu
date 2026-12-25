//! What can go wrong in Shimatsu: a number that never changes, where it was, what happened, what to
//! try. These words are all the problem log ever says (see `problems.rs`).
//!
//! Stricter than in most apps: what someone has, had or removed is nobody's business. So nothing here
//! says what kind of program or thing it was about, where that tells something (a game from Steam, an
//! antivirus), and no counts. `live::trouble` also notes each at most once in ten minutes.

pub const APP: &str = "Shimatsu";

/// The app's own source files, the only names an entry may give as its place. A test compares them
/// with the folders in `SOURCES`.
pub const FILES: &[&str] = &[
    "access.rs", "always.rs", "always_tests.rs", "art.rs", "books.rs", "classic.rs", "command.rs", "cut.rs", "demo.rs", "disk.rs", "extensions.rs", "files.rs", "garbage_tests.rs", "gfx.rs", "guard.rs", "held.rs", "helper.rs", "here.rs", "homes_tests.rs", "icons.rs", "journal.rs", "keep.rs", "keep_tests.rs", "kept.rs", "kept_tests.rs", "last_tests.rs", "lib.rs", "lists_tests.rs", "live.rs", "look.rs", "main.rs", "merge_tests.rs", "minimal_tests.rs", "mod.rs",
    "names.rs", "old.rs", "packages.rs", "photo.rs", "problem_list.rs", "problems.rs", "problems_test.rs", "reg.rs", "rules.rs", "rules_merge.rs", "rules_nasty.rs", "rules_tests.rs", "run.rs", "save.rs", "scan.rs", "scene.rs", "speak.rs", "speak_tests.rs", "sched.rs", "settings.rs", "setup.rs", "size.rs", "stage_tests.rs", "startup.rs", "store.rs", "theme.rs",
    "trace.rs", "tray.rs", "turn.rs", "ui.rs", "update.rs", "update_tests.rs", "used.rs", "vault.rs", "watch_page_tests.rs", "weeks_tests.rs", "who.rs", "words.rs", "words_list.rs", "words_said.rs", "words_tests.rs",
];
#[cfg(test)]
pub const SOURCES: &[&str] = &["src", "../core/src", "../list/src", "../remove/src"];

crate::problems! {
    Crash = 1, "Inside Shimatsu", "Something failed that shouldn't have.", "Nothing in the box is lost by that. If it keeps happening, copy the report and send it to whoever helps you with Shimatsu.";
    ClosedUnexpectedly = 2, "The last time Shimatsu was open", "It ended without closing. It crashed, or it was ended from outside, in Task Manager for example.", "If it keeps happening, look for other entries around the same time.";
    Page = 3, "Shimatsu's window", "A picture in the window couldn't be drawn.", "Close Shimatsu and open it again.";

    LookAtPc = 10, "Looking at this PC", "Windows didn't say where its own folders are, so Shimatsu does nothing.", "Restart the PC and open Shimatsu again.";

    BoxShut = 20, "The box", "It couldn't be opened, so nothing can be cleaned or brought back.", "Check that the disk isn't full, then open Shimatsu again.";
    BoxUnread = 21, "The box", "Something in it couldn't be read. It stays in the box and nothing of it is deleted.", "If you miss something, copy the report and send it to whoever helps you with Shimatsu.";

    HelperStart = 30, "Asking for administrator rights", "The part of Shimatsu that needs them didn't start.", "Try again. If it stays, an antivirus may have stopped it.";
    HelperSilent = 31, "Working with administrator rights", "The part of Shimatsu that has them stopped answering.", "Close Shimatsu, open it again and look in History. What was left halfway is put right at the start.";

    SaveFirst = 40, "Removing a program", "Its settings couldn't be saved first.", "Check that the disk isn't full and that the program is closed.";
    UninstallerStart = 41, "Removing a program", "Its own uninstaller couldn't be started.", "Restart the PC and try again.";

    CleanStays = 50, "Cleaning up leftovers", "Something couldn't be put into the box, so it stayed where it was.", "Restart the PC and try again. Shimatsu shows what stayed, and why, after cleaning.";

    UndoStays = 60, "Bringing something back", "Not all of it came back. The rest is still in the box.", "Try again from History, which also says why.";

    EraseStays = 61, "Deleting something from the box", "Not all of it could be deleted.", "Close Shimatsu, open it again and look in History. What was left halfway is put right at the start.";

    StartupTurn = 70, "Startup", "Something couldn't be turned on or off.", "Try again. If it stays, the program's own settings may have a switch for it.";

    WatchStart = 80, "Watching an installation", "The setup couldn't be started.", "Try to start the setup without Shimatsu.";
    WatchSave = 81, "Watching an installation", "The list of what changed couldn't be saved.", "Check that the disk isn't full.";
    AlwaysLook = 83, "Automatic watching", "What a new program brought couldn't be looked at or written down.", "Check that the disk isn't full. If it keeps happening, turn automatic watching off and on again in Settings.";
    WatchRead = 82, "Watching an installation", "A list from before couldn't be read.", "Watch that setup again.";

    SettingsSave = 90, "Shimatsu's settings", "They couldn't be saved.", "Check that the disk isn't full.";
    ListSave = 91, "Saving the list of programs", "The file couldn't be written.", "Save it in another folder, or check that the disk isn't full and the file isn't open.";

    UpdateCheck = 100, "Checking for updates", "GitHub couldn't be asked, or its answer couldn't be read.", "Check the internet connection, then try again later.";
    UpdateFetch = 101, "Downloading an update", "It couldn't be downloaded, or it wasn't signed as Shimatsu's, so it wasn't opened.", "Try again later, or download it from Shimatsu's web page.";
}
