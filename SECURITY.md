# Security

Please report vulnerabilities privately through the repository's **Security > Report a vulnerability** page, not in a public issue.

## What Shimatsu guarantees

- **One part changes things.** Only `core` moves or deletes anything. It checks its rules right before each change, whatever the window asked for: never Windows' own things, never a place another installed program lives in, never through a link.
- **Backup first.** Registry entries, services and tasks are saved, read back and compared before they go. Files are moved on the same drive. What can't be saved isn't removed.
- **Every step is written down first.** After a power cut the next start finishes it or takes it back.
- **The window never has administrator rights.** A small helper gets them after Windows asked. It serves only the window that started it, and only while that window is open.
- **The helper doesn't trust the window.** It checks the rules itself, refuses to touch antivirus and backup programs, and never quietly starts an uninstaller that another program could have swapped.
- **Deleting for good needs a new yes.** A running helper can't be told to empty the administrator's box. A new one is started, Windows asks again, and it can delete only the jobs it was started with.
- **The administrator's box is closed.** Normal accounts can neither read nor change it.
- **The part that can stay only looks.** Watching by itself is off until somebody turns it on. That part never has administrator rights, refuses to run with them, and writes only its own lists. A list never decides alone what may go: `core` checks its rules all the same.
- **DLLs come from Windows only,** never from the folder Shimatsu lies in.
- **Online only for updates.** The window asks GitHub for Shimatsu's newest release once a day while it's open (or only when asked, as Settings says) and when you press Check now. A download comes only from Shimatsu's own GitHub releases, only after a click, and its setup is opened only if the suite's key signed it and it is a newer Shimatsu setup. The part that can stay never goes online.
- **The list shown first is only shown.** The last list of programs is kept to show it at once. What is removed is always looked up again in a fresh list.

## Not covered

- The portable version: any program you run can change or swap it. The installed one is protected by Program Files.
- Malware that already has administrator rights.
- Your own box, settings, history and lists: other programs of your account can change those, as they can your other files. The rules still apply to whatever is in there.
