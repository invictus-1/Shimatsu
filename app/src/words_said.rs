// SPDX-License-Identifier: GPL-3.0-only

//! What the search, the box, the helper and the worker say, in the reader's language.
//!
//! Those parts speak English only, and some of it is more than words: a reason is compared, a title is kept in the box,
//! a line goes to the helper. So none of it is translated where it's made. Here, at the very end, just before it's drawn,
//! an English sentence is recognised by its form and said in the other language. Names, paths and keys in it are kept
//! letter for letter. What isn't recognised stays as it is. Nothing that decides anything may call this.
use crate::words::{self, count, counted, decimal, fill, key, lang, number, sentences, tr, Lang};
use std::{collections::HashMap, fmt::Display};

/// Sentences, and where a place ends one also phrases. A form that contains another one stands before it.
/// What may stand in a place, by its name: `why` and `what` something from here again, `day` a day, `size` a size,
/// `n` and `more` numbers, `holds` a list of things, `names` several names, `file` a file or "its files", and anything else a name.
const FORMS: &[&str] = &[
    // ---- list/src/find: what a thing is ----
    key("This folder in {place} was made on {day}."),
    key("This folder in {place}."),
    key("This folder was made on {day}."),
    key("This folder."),
    key("It holds {holds} ({size})."),
    key("It holds {holds}."),
    key("Nothing in it looks like yours."),
    key("Look at them before it goes."),
    counted("A settings file beside {n} files that look like yours."),
    counted("A key in the registry with {n} values."),
    counted("A folder in the Start menu with {n} shortcuts."),
    key("Its entry in Windows' list of programs."),
    key("Starts {file} when you sign in."),
    key("Lets Windows find {file} by its name."),
    key("Lets files open with {file}."),
    key("A part other programs can call, in {file}."),
    key("The name Windows remembers for {file}."),
    key("Windows' compatibility note about {file}."),
    key("Windows' count of how often you started {file}."),
    key("A firewall rule for {file}."),
    key("Windows' installer remembers this folder."),
    key("Windows' count of programs using {file}."),
    key("Makes it the program for {ext} files."),
    key("Lets {ext} files open with it."),
    key("Windows' note whether it may start when you sign in."),
    key("A Windows service called {name} that starts {file}."),
    key("A Windows service called {name}."),
    key("A scheduled task called {name} that starts {file}."),
    key("A scheduled task called {name}."),
    key("A shortcut on the desktop to {file}."),
    key("A shortcut pinned to the taskbar, to {file}."),
    key("A shortcut that starts {file} when you sign in."),
    key("A shortcut in the Start menu to {file}."),
    key("Windows' note for starting {file} quicker."),
    key("A crash dump of {file}."),
    key("A crash report about {file}."),
    key("A key in the registry too large to check fully."),
    key("Windows' list of what it opened lately in {place}."),
    key("Windows' list of what it opened lately."),
    key("A shortcut in {place}."),
    key("A shortcut."),
    key("A font in {place}."),
    key("A font."),
    key("A program file in {place}."),
    key("A program file."),
    key("A file that may be yours in {place}."),
    key("A file that may be yours."),
    key("A log in {place}."),
    key("A log."),
    key("A cache file in {place}."),
    key("A cache file."),
    key("A file in {place}."),
    key("A file."),
    key("A setting in the registry."),
    // ---- list/src/find: how we know, and why it isn't ticked ----
    key("Programs were started from this folder, and none is in it any more."),
    key("It names a program that isn't there any more."),
    key("It's empty, no installed program is called like it, and it's from {day}."),
    key("No installed program is called like it, and nothing in it changed since {day}."),
    key("Games keep their progress in places like this, too."),
    key("The program didn't say where it lives. Shimatsu worked this folder out, so look at it first; it isn't ticked."),
    key("It's the folder the program was installed in."),
    key("It names the program's folder, so it's certainly its own."),
    key("It's about {file}, one of the program's own files."),
    key("It starts something else and only mentions the program's folder, so it isn't ticked."),
    key("It's named after {name} and its maker, and was made the day it was installed, but nothing in it points at the program, so it isn't ticked."),
    key("It's named after {name} and its maker, but nothing in it points at the program, so it isn't ticked."),
    key("It's named after {name}, and was made the day it was installed, but nothing in it points at the program, so it isn't ticked."),
    key("It's named after {name}, but nothing in it points at the program, so it isn't ticked."),
    key("Only its name matches {name}, so we can't be sure it's the program's."),
    key("It's the program's own entry, still there."),
    key("Windows made this folder for this app alone."),
    key("It names {name}'s own file type."),
    key("It has the name of the program's startup entry."),
    key("Shimatsu saw it come with its setup on {day} or with a later update."),
    key("Shimatsu watched its setup make it on {day}."),
    key("Shimatsu noticed it come with its setup on {day} or with a later update."),
    key("Shimatsu noticed it come with its setup or an update on {day}."),
    key("Shimatsu wasn't watching, but found afterwards that it came around {day} or later."),
    key("Shimatsu wasn't watching, but found afterwards that it came around {day}."),
    key("It came with its setup on {day}, which also brought another program that's still installed."),
    key("It came around {day}, and so did another program that's still installed."),
    key("It came while its setup ran on {day}, but other programs were busy then too."),
    key("It came around the time of its setup on {day} or of a later update, but nothing proves that it's the program's."),
    key("It came around the time of its setup on {day}, but nothing proves that it's the program's."),
    key("Shimatsu could not check every entry, so it isn't ticked."),
    counted("Since then {n} entries came into it, which could be another program's, so it isn't ticked."),
    key("It hasn't changed since."),
    key("Nothing in it changed since."),
    key("It has changed since, perhaps by you, so it isn't ticked."),
    key("It has changed since."),
    key("Shimatsu couldn't compare everything in it, so it isn't ticked."),
    counted("Since then {n} files in it changed and {more} came."),
    counted("Since then {n} files in it changed."),
    counted("Since then {n} files came into it."),
    key("What changed could be yours, so it isn't ticked."),
    key("Some of that could be yours, so it isn't ticked."),
    key("{name} still uses it, so it can't be ticked."),
    key("It's among your own files, so it isn't ticked by itself, though it came with the program."),
    key("It's among your own files, and what changed could be yours, so it isn't ticked."),
    key("It's among your own files, so it isn't ticked by itself."),
    key("{name} is called the same and is still installed, so it can't be ticked."),
    key("But {name} said it lives in {path}, where other programs may live too, so it isn't ticked."),
    key("But the maker of {name}, which is still installed, is called the same. It may use this too, so it isn't ticked."),
    key("Shimatsu can't tell what some of its files are, and they could be yours, so it isn't ticked."),
    key("Some contents could not be checked. The folder stays unticked."),
    key("But {file} is another uninstaller inside it, so another program may live there. Look first; it isn't ticked."),
    key("But its uninstaller left {list} in it. That may be another program, so it isn't ticked."),
    key("It also names files of {name}, which is still installed, so it can't be ticked."),
    key("Shimatsu couldn't read all of it, so it isn't ticked."),
    // ---- core: why something wasn't done ----
    key("This firewall rule keeps something out, so it stays."),
    key("It's a driver or a part of Windows. Only its own uninstaller should remove that."),
    key("It runs as an account with a password, which undo couldn't give back."),
    key("It starts something other than a program, so it stays."),
    key("It runs with a saved password, which undo couldn't give back."),
    key("It isn't there any more."),
    key("Something else is there now."),
    key("Windows doesn't allow it."),
    key("A program is using it."),
    key("A link leads somewhere else."),
    key("It isn't on one of this PC's own drives."),
    key("Its name could mean something else."),
    key("That's a place Windows or you need, not a program's own."),
    key("That belongs to Windows."),
    key("That belongs to another account on this PC."),
    key("It's among your own files, so only you can tick it."),
    key("That's Shimatsu's own."),
    key("Someone else made a folder where the box should be."),
    key("It's only online right now. Download it first."),
    key("It changed in the meantime."),
    key("That needs administrator rights."),
    key("It goes along with the folder it's in."),
    key("Shimatsu is already busy in another window."),
    key("A newer Shimatsu made this."),
    key("The drive is full."),
    key("Its drive isn't connected right now."),
    key("The backup is damaged."),
    key("It belongs to a program that protects this PC. Only that program's own uninstaller should remove it."),
    key("Shimatsu was started as administrator. Close it and open it the normal way; it asks by itself when it needs more."),
    key("The program it starts isn't there, so it stays in the box."),
    key("Something that had to stay still needs it."),
    key("Windows stopped it halfway. Shimatsu puts it right the next time it starts."),
    key("Another program lives there: {name}."),
    key("Windows said {code}"),
    key("Windows error {code}"),
    key("It wouldn't stop."),
    key("Windows didn't take the change."),
    key("Only registry entries can be saved."),
    key("The PC went off before this was done."),
    // ---- what is in the box ----
    key("Settings as they were: {what}"),
    key("Service \"{name}\""),
    key("Scheduled task {name}"),
    key("{path}, value \"{name}\""),
    // ---- what starts by itself, and when ----
    key("{what}, but its program isn't there any more"),
    key("{what}. An administrator decided this"),
    key("{what}, for everyone"),
    key("Starts when you sign in"),
    key("Runs when you sign in"),
    key("Runs when the PC starts"),
    key("Runs every day"),
    key("Runs every week"),
    key("Runs every month"),
    key("Runs at set times"),
    key("Runs when something happens"),
    // ---- remove: how it goes, and why it doesn't ----
    key("{names} has it open.||one program"),
    key("{names} have it open.||two or more programs"),
    key("It protects this PC, so only {name} should remove it, as you do there."),
    key("Its uninstaller is gone: {path} It protects this PC, so only its own uninstaller or its maker's removal tool should remove it."),
    key("It protects this PC, so only its own uninstaller or its maker's removal tool should remove it."),
    key("Its uninstaller is gone: {path}"),
    key("It didn't tell Windows how to remove it."),
    key("Windows' installer doesn't know it any more."),
    key("The file Windows needs to remove it is gone."),
    key("Another program still uses it."),
    key("It isn't a Scoop package any more."),
    key("Scoop's own script wasn't found where Scoop keeps it."),
    key("Chocolatey's program isn't signed by Chocolatey Software, so Shimatsu won't start it."),
    key("Chocolatey's own program wasn't found where only administrators can change it."),
    key("Windows wouldn't make room to follow it."),
    key("Windows couldn't start it (error {code})."),
    key("You said no when Windows asked."),
    key("No random number for the pipe."),
    key("The helper didn't start."),
    key("Something else answered in the helper's place, so Shimatsu stopped."),
    key("The helper didn't answer."),
    key("The helper is gone."),
    key("Incomplete status."),
    key("Missing history."),
    key("Incomplete history."),
    key("Unreadable history."),
    key("Only programs installed for everyone go through the helper."),
    key("It isn't in the list of programs any more."),
    key("It has no uninstaller to start."),
    key("Its uninstaller is missing."),
    key("It needs administrator rights."),
    key("It isn't a Chocolatey package any more."),
    key("Chocolatey's program is missing."),
    key("Windows didn't start its reporting (error {code})."),
    key("Nothing was being watched."),
    // ---- live: what the worker does now ----
    key("Windows asks for administrator rights"),
    key("Putting it into the box"),
    key("Bringing it back"),
    key("Deleting it for good"),
    key("Checking a Windows restore point"),
    key("Looking for old leftovers"),
    key("Looking at what it brought"),
    key("Asking {names} to close"),
    key("Turning {name} off"),
    key("Turning {name} on"),
    // ---- live: what came of it ----
    key("Shimatsu couldn't look at this PC: {why}"),
    key("The box couldn't be opened: {why}"),
    key("it stopped halfway"),
    key("The administrator helper isn't running any more."),
    key("Shimatsu couldn't get administrator rights."),
    key("It's installed again, so nothing of it was taken."),
    key("That list couldn't be read."),
    key("That list isn't there any more."),
    key("Administrator history refreshed. Review it and choose again."),
    key("Could not confirm administrator history. Nothing changed."),
    key("It isn't in Windows' list any more, or it changed. Shimatsu reads the list again."),
    key("Stopped before removal. Windows couldn't confirm a restore point. Check System Protection or turn off Restore point in Settings."),
    key("Its settings couldn't be saved, so you left it as it is."),
    key("Windows couldn't remove it: {why}"),
    key("Steam didn't open. Is it installed?"),
    key("Steam didn't remove it. Maybe you said no there."),
    key("Lost track of {name}. Check that it finished before looking for leftovers. The queue has stopped."),
    key("You stopped {name}, so the package may still be there."),
    key("{name} said it couldn't remove it (code {code})."),
    key("{name} said it couldn't remove it."),
    key("{name} ended, but the package is still there."),
    key("{maker} removed the package, but {name} is still in Windows' list of programs."),
    key("Windows PowerShell is missing, so Scoop can't run."),
    key("Scoop asked for administrator rights. Shimatsu removes only Scoop packages of your own account."),
    key("Lost track of the uninstaller. Check that it finished before looking for leftovers. The queue has stopped."),
    key("You stopped its uninstaller, so it's still installed."),
    key("Its uninstaller was cancelled."),
    key("Its uninstaller ended, but the program is still installed."),
    key("The list of protected files could not be refreshed. No leftovers were selected."),
    key("Nothing was cleaned."),
    key("So nothing was brought back yet."),
    key("So nothing was deleted."),
    key("{name} stayed as it was."),
    key("The setup isn't there any more."),
    key("The setup needs administrator rights."),
    key("Stopped watching. Nothing was kept."),
    key("The list couldn't be kept: {why}"),
    key("The list is in Shimatsu's box. History can bring it back."),
    key("Part of the list is in Shimatsu's box; the rest is in use. History can bring it back."),
    key("The list stays: another program is using it. Try again in a moment."),
    key("The list stays: {why}"),
    key("The list stays."),
    key("Shimatsu's list of what came with it"),
    // ---- the window's own notes: kept in English, too, so another language shows at once ----
    key("Today"),
    key("Yesterday"),
    counted("{n} days ago"),
    counted("{n} weeks ago"),
    counted("{n} months ago"),
    counted("{n} years ago"),
    key("Never||last used"),
    key("Not known"),
    key("Shimatsu {version} is out. Settings has what's new."),
    counted("{n} newer things are in the way. Press Swap to put the old one back; the newer one goes into the box."),
    key("{more} back.||that many things were brought back"),
    key("Something else couldn't come back, either."),
    key("Some things couldn't come back: {reasons}"),
    key("There was nothing left in the box to bring back."),
    key("Everything is back where it was."),
    key("Deleted for good."),
    key("One thing in the box can't be read, so it stays there."),
    counted("{n} things in the box can't be read, so they stay there."),
    key("Not all of it could be deleted: {reasons}"),
    counted("Shimatsu noted {n} installations. Their lists are marked on the left."),
    key("The shortcut belongs to {name}. Press Uninstall to remove it."),
    key("Shimatsu can't tell which program {name} belongs to."),
    key("Shown in All again."),
    key("Hidden from All. Find it under Hidden."),
    key("Some ticked programs weren't shown. Here they all are: look, then press Uninstall again."),
    key("This is a demo: Shimatsu doesn't go online."),
    key("Shimatsu is busy. Install the update once it's done."),
    key("Other programs need {name}, so it stays."),
    key("Windows' own list leaves {name} out, so it stays."),
    key("Shimatsu's list doesn't have {name} yet. Wait a moment, then press it again."),
    key("One moment: Shimatsu is checking the list first. Then press it again."),
    key("Shimatsu itself has to go on its own. Untick it, and remove it last."),
    counted("All {n} programs are saved in {file}."),
    key("It couldn't be saved: another program has that file open."),
    key("It couldn't be saved: Windows doesn't let you write there."),
    key("It couldn't be saved: the drive is full."),
    key("The list couldn't be saved there. Try another folder."),
    key("It couldn't be copied: another program is using the clipboard. Try again."),
    key("Last time, Shimatsu ended without closing. Settings has more, under Problems."),
    key("Shimatsu couldn't read its settings this time. They stay as they are; what you change now isn't kept."),
    key("No extensions found in standard profiles."),
    key("Reading extension details…"),
    key("Demo only. No browser opened."),
    key("Check the profile in {name} before making changes."),
    key("Open {path} in {name} to manage extensions."),
    key("Administrator box · {what}"),
    key("Removed by force, so all of it can come back"),
    counted("Its settings, and {n} things it left behind"),
    key("Its settings, saved before its uninstaller ran"),
    counted("Leftovers: {n} things"),
    key("Leftovers, just now"),
    key("Uninstalled, with its leftovers"),
    key("Kept for good"),
    key("Goes soon"),
    key("Goes tomorrow"),
    counted("{n} days left"),
    key("Not ticked, because it may hold more than {name}'s own things. Tick it only if you want it gone."),
    key("Not ticked, because nothing proves it's {name}'s."),
    key("Not ticked, because it's yours. Tick it only if you want it gone."),
    key("Another program still uses it, so it stays."),
    key("Not ticked, because there's less proof for things from long ago. Tick it if you don't need it."),
    // ---- update: why there is none ----
    key("Couldn't reach GitHub. Check your internet connection."),
    key("GitHub is limiting update checks right now. Try again in a little while."),
    key("GitHub answered with an error ({code}). Try again later."),
    key("GitHub sent something unexpected. Try again later."),
    key("The download was sent somewhere other than GitHub, so it was stopped."),
    key("The download was far bigger than Shimatsu's setup, so it was stopped."),
    key("This release has no signed setup. Its page has the download."),
    key("This update's signature doesn't match, so it wasn't opened."),
    key("This download isn't a newer Shimatsu, so it wasn't opened."),
    key("The update folder couldn't be checked."),
    key("Couldn't make a fresh update folder."),
    key("The update folder changed."),
    key("Couldn't reserve a new setup file."),
    key("Couldn't finish saving the update."),
    key("The setup could not be verified again. Nothing was opened."),
    key("Windows couldn't open the verified setup."),
];

/// What a folder holds, as it stands in a list.
const HOLDS: &[&str] = &[
    counted("{n} program files||in a list of what a folder holds"),
    counted("{n} settings files||in a list of what a folder holds"),
    counted("{n} cache files||in a list of what a folder holds"),
    counted("{n} logs||in a list of what a folder holds"),
    counted("{n} files that look like yours||in a list of what a folder holds"),
    counted("{n} other files||in a list of what a folder holds"),
];

/// The kind of a leftover, as the search calls it and as the window does.
pub const KINDS: &[&str] = &[key("The program itself"), key("Settings"), key("Caches and temp files"), key("Logs and crash reports"), key("Runs in the background"), key("Windows' own notes about it"), key("Windows' own notes"), key("Your own things"), key("Not sure")];

/// What the search, the box, the helper or the worker said in English, in the reader's language.
pub fn said(english: &str) -> String {
    if lang() == Lang::En || english.is_empty() { return english.to_string(); }
    #[cfg(test)]
    if lang() == Lang::Long { return crate::words::longer(english); }
    // Two sentences in one say the same, and need only one form each.
    let text = english.replace(", and it hasn't changed since.", ". It hasn't changed since.").replace(", and nothing in it changed since.", ". Nothing in it changed since.").replace(", and nothing that looks like yours.", ". Nothing in it looks like yours.");
    // The finder says the kind first.
    let kind = KINDS.iter().find_map(|k| Some((k, text.strip_prefix(k)?.strip_prefix(". ")?)));
    match kind {
        Some((k, rest)) => sentences(&[&fill("{kind}.||a kind of leftover as a sentence", &[("kind", &tr(k))]), &all(rest).unwrap_or_else(|| rest.to_string())]),
        None => all(&text).unwrap_or(text),
    }
}
/// "Lantern Paint: The drive is full.": a name as it is, and why something of it stayed.
fn named(english: &str) -> String {
    if lang() == Lang::En { return english.to_string(); }
    let at = english.match_indices(": ").find_map(|(i, _)| Some((&english[..i], all(&english[i + 2..])?)));
    at.map_or_else(|| said(english), |(name, why)| fill("{name}: {why}", &[("name", &name), ("why", &why)]))
}
/// Where a thing is: only the words in front of it are translated.
pub fn place(place: &str) -> String {
    if let Some(k) = place.strip_prefix("Registry, ") { return fill("Registry, {path}", &[("path", &k)]); }
    if let Some(k) = place.strip_prefix("Scheduled task, ") { return fill("Scheduled task, {path}", &[("path", &k)]); }
    if place == "A service" { return tr("A service").into(); }
    if place == "The app itself, from the Microsoft Store or an app package" { return tr("The app itself, from the Microsoft Store or an app package").into(); }
    place.into()
}
/// A line of History: a program's name, or what made way for something older, or one of Shimatsu's own lists.
pub fn title(name: &str) -> String {
    if let Some(n) = name.strip_prefix(shimatsu_core::vault::MADE_WAY) { return fill("Made way for {name}", &[("name", &n)]); }
    if name == "The setup" { return tr("The setup").into(); }
    if name == "Folders no program is called like" { return tr("Folders no program is called like").into(); }
    if let Some(n) = name.strip_suffix(", Shimatsu's list") { return fill("{name}, Shimatsu's list", &[("name", &n)]); }
    name.into()
}
/// "A, B and C".
pub fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => fill("{list} and {last}||the end of a list", &[("list", &first.join(tr(", ||between the things of a list"))), ("last", last)]),
    }
}

type Tried = HashMap<usize, Option<String>>;
/// All of it, or nothing.
fn all(text: &str) -> Option<String> { rest(text, &mut Tried::new()) }
/// What is left of a text, as one or more sentences. `tried`: by its length, as it's always the end of the same text.
fn rest(text: &str, tried: &mut Tried) -> Option<String> {
    if let Some(t) = tried.get(&text.len()) { return t.clone(); }
    let got = FORMS.iter().find_map(|form| {
        let english = form.split_once("||").map_or(*form, |f| f.0);
        match words::english_forms(form) {
            Some(two) => two.iter().find_map(|e| fits(form, e, text, true, vec![], tried)),
            None => fits(form, english, text, false, vec![], tried),
        }
    });
    tried.insert(text.len(), got.clone());
    got
}
/// Does `text` begin with this form, and can the rest be said too? `form` is what's left of the English one.
fn fits(key: &'static str, form: &str, text: &str, counts: bool, mut got: Vec<(String, String)>, tried: &mut Tried) -> Option<String> {
    let Some((before, after)) = form.split_once('{') else {
        let left = text.strip_prefix(form)?;
        let more = if left.is_empty() { String::new() } else { rest(left.strip_prefix(' ')?, tried)? };
        let with: Vec<(&str, &dyn Display)> = got.iter().filter(|g| !(counts && g.0 == "n")).map(|(k, v)| (k.as_str(), v as &dyn Display)).collect();
        let n = got.iter().find(|g| counts && g.0 == "n").and_then(|g| g.1.parse().ok());
        let one = match n { Some(n) => count(key, n, &with), None => fill(key, &with) };
        return Some(if more.is_empty() { one } else { sentences(&[&one, &more]) });
    };
    let text = text.strip_prefix(before)?;
    let (place, form) = after.split_once('}')?;
    // At the end of a form a place takes all that's left.
    if form.is_empty() {
        got.push((place.into(), value(place, text, counts)?));
        return fits(key, "", "", counts, got, tried);
    }
    let next = form.split('{').next().unwrap_or(form);
    for (i, _) in text.match_indices(next) {
        if i == 0 { continue; }
        let Some(v) = value(place, &text[..i], counts) else { continue };
        let mut got = got.clone();
        got.push((place.into(), v));
        if let Some(done) = fits(key, form, &text[i..], counts, got, tried) { return Some(done); }
    }
    None
}
/// What stands in a place, as it's shown. None if that can't stand there.
fn value(place: &str, s: &str, counts: bool) -> Option<String> {
    let plain = s.replace(',', "");
    let digits = || !plain.is_empty() && !s.starts_with(',') && plain.bytes().all(|b| b.is_ascii_digit());
    match place {
        "n" if counts => digits().then(|| plain.clone()),
        "n" | "more" => digits().then(|| plain.parse().ok()).flatten().map(number),
        "day" => words::day_of(s).map(words::day_long).or_else(|| (s == "a day the clock didn't know").then(|| tr("a day the clock didn't know||where a date would stand").into())),
        "size" => size(s),
        "holds" => holds(s),
        "reasons" => Some(s.split("; ").map(named).collect::<Vec<_>>().join("; ")),
        "why" | "what" => Some(all(s).unwrap_or_else(|| s.to_string())),
        "file" if s == "its files" => Some(tr("its files||where the name of a file would stand").into()),
        "names" => Some(match s.rsplit_once(" and ") { Some((a, b)) => list(&a.split(", ").chain([b]).map(String::from).collect::<Vec<_>>()), None => s.into() }),
        "place" if s.contains(". ") => None,
        _ => Some(s.into()),
    }
}
/// "12.3 MB" or "1 byte".
fn size(s: &str) -> Option<String> {
    let (n, unit) = s.split_once(' ')?;
    if matches!(unit, "byte" | "bytes") { return Some(count("{n} bytes", n.parse().ok()?, &[])); }
    if !matches!(unit, "KB" | "MB" | "GB") { return None; }
    let digits = n.split_once('.').map_or(0, |d| d.1.len());
    Some(format!("{} {}", decimal(n.parse().ok()?, digits), words::unit(unit)))
}
fn holds(s: &str) -> Option<String> {
    if s == "nothing" { return Some(tr("nothing||what an empty folder holds").into()); }
    let one = |s: &str| HOLDS.iter().find_map(|key| words::english_forms(key)?.iter().find_map(|f| {
        let n = s.strip_suffix(f.strip_prefix("{n}")?)?;
        (n.bytes().all(|b| b.is_ascii_digit())).then(|| n.parse().ok()).flatten().map(|n| count(key, n, &[]))
    }));
    let parts = match s.rsplit_once(" and ") { Some((a, b)) => a.split(", ").chain([b]).map(one).collect::<Option<Vec<_>>>()?, None => vec![one(s)?] };
    Some(list(&parts))
}
