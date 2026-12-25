<img src="docs/social.jpg" width="100%" alt="Shimatsu 始末: remove programs, and what they leave behind. What it cleans up can come back. Beside it, Shimatsu's window lists what a removed program left.">

# 始末 Shimatsu

**Shimatsu removes programs and cleans up what they leave behind. It says what each thing is, and what it cleaned up can come back.**

[Install on Windows 11](#installing) · [Build from source](#building-it)

![What a removed program left behind, sorted by kind, with an explanation beside it](docs/leftovers.png)

**[Download Shimatsu](https://github.com/invictus-1/Shimatsu/releases/latest)** · for Windows 11 · free and open source · one file of about 4 MB

**Want the whole suite?** [Get Seikatsu](https://github.com/invictus-1/Seikatsu/releases/latest): one installer for every app in it.

## What it is for

You uninstall a program, and its settings, caches and startup entries stay behind. Other uninstallers sweep them up, but often don't tell you what you're about to delete.

Shimatsu does three things differently:

- **It says what each thing is,** and how it knows. Only what surely belonged to the program is ticked.
- **It deletes nothing straight away.** Files and registry entries go into a box for 30 days, and one click puts them back. In Settings you can make it 7 or 90 days instead. Only the program's own uninstaller can remove files outside the box.
- **It leaves your own things alone.** Nothing in Documents is ever ticked for you, even when it's clearly a program's settings.
- **It speaks your language:** English, Deutsch, Español, Русский, 中文, 日本語 and 한국어. Only the words change, never what it finds or ticks.

*Shimatsu* (始末) means *beginning* and *end*. It's the word for dealing with something properly and tidying up afterwards.

## Installing

1. Download `Shimatsu-Setup-<version>.exe` from the [latest release](https://github.com/invictus-1/Shimatsu/releases/latest) and open it.
2. Choose whether you want a desktop shortcut and the entries in File Explorer's right-click menu.
3. Windows asks for an administrator once. That's it.

| | |
|---|---|
| ![Setup: a moon over rooftops, and two choices](docs/setup.png) | ![Setup is finished](docs/setup-ready.png) |

Shimatsu isn't signed with a paid certificate, so Windows may warn you the first time. Choose **More info**, then **Run anyway**. **Some antivirus programs also flag it, wrongly as far as we know:** [which ones, and why](#if-your-antivirus-says-something).

To update, press **Check now** under Updates in Settings, or run a newer setup. To remove Shimatsu, use Windows' Installed apps. The box stays unless you tick **Also empty the box**.

**Without installing:** `Shimatsu-Portable-<version>.exe` is the same program. It keeps its settings beside itself when it can write there, otherwise in your usual settings folder. Automatic watching needs the installed version. The installed one is also safer: in Program Files no other program can swap it for a fake.

## What it does

### Lists every program, and removes it

Normal programs and Store apps are in one list, with size, maker, date and when you last used them. Pick one, or tick several and they go one after the other.

Shimatsu always runs the program's own uninstaller first and then looks at what stayed. If that uninstaller is missing or broken, it can remove the program itself. Steam games are handed to Steam.

![The list of programs, with details about the chosen one](docs/programs.png)

**Save the list** writes all your programs into a file, as a table for Excel or as plain text. That's handy before you set up a PC again. F5 reads the list again after you installed something.

To put a program out of sight, right-click it and choose **Hide from All**. Find it under **Hidden** and choose **Show in All** to bring it back. Hiding clears its tick. Programs recognized through Scoop and Chocolatey are shown for reference. Use their own manager to remove them.

Move between controls with **Tab** and **Shift+Tab**. Use **Enter** or **Space** to choose. Scroll long details with the wheel over the pane or **Ctrl+Page Up** and **Ctrl+Page Down**.

Under **Settings**, **Restore point** is off until you choose it. It needs administrator rights and System Protection. Shimatsu asks Windows before removal and limits requests to one a day. If it cannot confirm the request, removal stops. A restore point has limits. Keep a separate backup of important files.

Under **Browser extensions**, choose to read details when you want them. The browser handles changes. Check its active profile before making any.

### Shows what stayed behind, and why

Leftovers are sorted by kind: the program itself, settings, caches, logs, things that run in the background, Windows' own notes, your own things, and things it isn't sure about. Each has a sentence about what it is and how Shimatsu knows.

A matching name alone is never enough to tick something. **Look for old leftovers** also finds things from programs you removed long ago, and there nothing is ticked by itself.

### Brings it back

History lists everything you cleaned up. **Undo** puts it back where it was, with the same permissions. Click a line to see what's in the box. History remembers the last complete list from the administrator part. If it needs to refresh that list, review the new entries before continuing. You can delete one line for good, or empty the whole box. Shimatsu asks before it does either.

![History, with one line open and the question before deleting it for good](docs/history.png)

**What undo can't do:** bring back what the program's own uninstaller deleted. Install the program again, and undo gives it its settings back.

### Watches an installation

Right-click a setup and choose **Install with Shimatsu**, or drop it on the window. On Windows 11 the entry is under *Show more options*. Afterwards you see everything the setup did, and you can take back what was surely its. Shimatsu remembers the list, so removing the program later is more exact.

![What a setup did, with two things that start by themselves](docs/watch.png)

### Or watches by itself, if you turn it on

In Settings, set **Watch installations** to **Always**. Then Shimatsu notices new programs without you starting anything, writes down what came with them, and says so in a small message. It's off until you choose it, and nothing of Shimatsu runs in the background before that.

![The Watch page with programs Shimatsu noticed by itself](docs/watch-always.png)

- A small part of Shimatsu starts when you sign in, with an icon beside the clock. Pause it or turn it off there. Task Manager and Shimatsu's own Startup page show it, too.
- It sleeps until Windows' list of programs changes, and then reads Windows' own notes about which files changed. It has no administrator rights and changes nothing but its own lists.
- It knows *when* something came and what it belongs to, not which program made it. What it can't prove is marked "Not sure" and never ticked. **Install with Shimatsu** stays the more exact way.
- It can't look back. For programs you installed before, Shimatsu works as it always did.
- Only the installed Shimatsu can do this, not the portable one.

### Says what starts by itself

The Startup page has a switch for everything that starts when you sign in. Off removes nothing, and Windows' Task Manager shows the same.

![The Startup page](docs/startup.png)

### Comes in ten themes

| | |
|---|---|
| **Shinobi**<br>![Shinobi theme](docs/themes/shinobi.png) | **Susuharai**<br>![Susuharai theme](docs/themes/susuharai.png) |
| **Joya**<br>![Joya theme](docs/themes/joya.png) | **Hinoki**<br>![Hinoki theme](docs/themes/hinoki.png) |
| **Sumi**<br>![Sumi theme](docs/themes/sumi.png) | **High contrast**<br>![High contrast theme](docs/themes/contrast.png) |
| **Aizome**<br>![Aizome theme](docs/themes/aizome.png) | **Sekitei**<br>![Sekitei theme](docs/themes/sekitei.png) |
| **Sentō**<br>![Sentō theme](docs/themes/sento.png) | **Gomi no hi**<br>![Gomi no hi theme](docs/themes/gomi.png) |

All screenshots show made-up programs.

## What it never touches

- Windows itself, drivers, and the parts other programs need, such as Visual C++ and .NET.
- A folder another installed program lives in.
- Whole places like a drive, your user folder, Documents or Downloads, and other people's accounts.
- Antivirus programs. They can only be removed with their own uninstaller.

These rules are checked again right before every change, in the one small part that can change anything.

If the power goes in the middle, the next start finishes the job or takes it back. We cut it at hundreds of different moments in tests, and nothing was lost. Still, no program is perfect: keep a backup of what matters to you.

## Administrator rights

The window runs without them. The first time you remove something that needs them, Windows asks, and that counts until you close Shimatsu. Deleting something for good from the administrator's part of the box is asked again each time.

## If your antivirus says something

**Some antivirus programs flag Shimatsu. We believe they are wrong.** On 23 December 2026, 6 of the 68 scanners on VirusTotal flagged version 1.3.3:

| Scanner | What it says |
|---|---|
| Kaspersky | `HEUR:Exploit.Win32.PolarBear.f` |
| Avast, AVG | `Win64:MalwareX-gen [Expl]` |
| Avira, F-Secure | `EXP/W64.MalwareX` |
| APEX | `Malicious` |

- **Why it happens:** an uninstaller does things that malware does too. It deletes files, changes the registry, services and scheduled tasks, and watches what new programs change if you turn that on. Names like these mostly stand for a guess from how a program looks, and Shimatsu is new and has no paid certificate.
- **What we did about it:** we built it again and again with different parts left out, to find what sets the scanners off. Kaspersky's warning began when Shimatsu learned to watch by itself (1.2.0), but none of the parts we left out made it go away.
- **What you can do:** the whole code is here, so you can read it and [build it yourself](#building-it). Only get Shimatsu from [this page's releases](https://github.com/invictus-1/Shimatsu/releases). Each release lists a SHA-256 code, and `Get-FileHash` with that file in PowerShell should show the same one.
- **Never turn your antivirus off for it.** If yours blocks Shimatsu, or you're unsure, don't run it.

## Your privacy

Shimatsu goes online for one thing only: to ask GitHub whether there's a newer Shimatsu. It does that once a day while its window is open, and when you press **Check now** in Settings. In Settings you can make it **Only when I ask**. It only tells you: an update is downloaded only when you click, and opened only if it's signed with the suite's key. Watching never goes online. Shimatsu has no account, no ads and no statistics.

The lists of what programs brought stay in Shimatsu's folder on this PC. Remove Shimatsu with **Also empty the box** and they go, too. The last list of your programs is kept there as well, only so the window can show it at once the next time. What gets removed is always decided by a fresh look, and that list goes whenever Shimatsu is removed.

Settings, Problems lists what went wrong in Shimatsu. It never contains the names of programs, files or folders, and it's only sent if you copy it yourself.

## Building it

You need Windows and [Rust](https://www.rust-lang.org/tools/install).

```
cd app
cargo build --release
```

| Folder | What's in it |
|---|---|
| `core` | The only part that changes anything: the rules, the box, undo |
| `list` | Finds programs and leftovers, watches setups. Only reads |
| `remove` | Runs uninstallers, and the helper with administrator rights |
| `app` | The window, the setup and the themes |

The programs in the `src/bin` folders are tests. They only run inside Windows Sandbox, and refuse anywhere else.

## Licence

[GPL 3](LICENSE) with [additional terms](ADDITIONAL-TERMS.md): you may use, study, change and share it, but not pass it off as your own. Parts by others are listed in [docs/third-party.txt](docs/third-party.txt).

Found a security hole? Please read [SECURITY.md](SECURITY.md).

## Part of the 生活 Suite

<a href="https://github.com/invictus-1/Seikatsu/releases/latest"><img src="https://raw.githubusercontent.com/invictus-1/Seikatsu/main/docs/banner.svg" width="100%" alt="Seikatsu, one home for the whole suite"></a>

[Seikatsu](https://github.com/invictus-1/Seikatsu) lets you choose, install and update the suite's apps in one place.
