// SPDX-License-Identifier: GPL-3.0-only

//! What is never touched. These rules know nothing about the search or the window, and are asked right before
//! every single change. For files: everything is allowed except what's listed. For the registry the other way
//! round: nothing is allowed except what's listed.
use crate::{names::*, No, Res};

/// This PC's places. All in capitals, without a backslash at the end.
#[derive(Clone, Default, Debug)]
pub struct World {
    pub windows: Name,
    /// Can't go, and neither can anything they're in. What's inside them can.
    pub places: Vec<Name>,
    /// Can't go, with everything inside.
    pub closed: Vec<Name>,
    /// Inside a closed place, but what's inside these can go.
    pub open: Vec<Name>,
    /// Documents and the like: only what the person ticked by hand.
    pub personal: Vec<Name>,
    pub desktops: Vec<Name>,
    /// Where all accounts are, and which one is ours.
    pub users: Name,
    pub me: Name,
    pub sid: String,
    /// Other programs: the full name of their entry in the registry, and where they live.
    pub installed: Vec<(Name, Name)>,
    /// Programs that protect this PC: their folders, what those are called, their entries and their services.
    pub guard: Vec<Name>,
    pub guard_names: Vec<Name>,
    pub guard_keys: Vec<Name>,
    pub guard_services: Vec<Name>,
}

/// Folders people and stores keep whole collections of programs in. On any drive, right at the top.
const SHELVES: [&str; 20] = ["PROGRAM FILES", "PROGRAM FILES (X86)", "PROGRAMDATA", "USERS", "WINDOWSAPPS", "GAMES", "MY GAMES", "PROGRAMS", "APPS", "APPLICATIONS", "SOFTWARE", "TOOLS", "PORTABLE", "PORTABLEAPPS", "STEAM", "STEAMLIBRARY", "XBOXGAMES", "EPIC GAMES", "GOG GAMES", "BACKUP"];

/// Is this such a folder? Then what is in it says nothing about whose it is.
pub fn shelf(path: &[u16]) -> bool { split(path).is_ok_and(|s| s.len() == 2 && SHELVES.iter().any(|x| up(s[1]) == w(x))) }

/// Is this entry one of the program's own? `program` holds the full names of its entries with a zero between them,
/// or a single own name.
pub fn own(program: Option<&[u16]>, entry: &[u16]) -> bool {
    let Some(me) = program else { return false };
    let entry = up(entry);
    let last = entry.rsplit(|&c| c == b'\\' as u16).next().unwrap_or(&[]);
    up(me).split(|&c| c == 0).any(|m| !m.is_empty() && (m == entry || !m.contains(&(b'\\' as u16)) && m == last))
}
fn last(entry: &[u16]) -> String { show(entry.rsplit(|&c| c == b'\\' as u16).next().unwrap_or(&[])) }

const PERSONAL: [&str; 12] = ["CONTACTS", "LINKS", "SEARCHES", "DOCUMENTS", "DESKTOP", "DOWNLOADS", "PICTURES", "MUSIC", "VIDEOS", "SAVED GAMES", "ONEDRIVE", "FAVORITES"];

impl World {
    /// A PC with Windows in its usual places, seen from one account.
    pub fn usual(drive: &str, user: &str, sid: &str) -> World {
        let at = |s: &str| up(&w(&format!("{drive}\\{s}")));
        let many = |v: &[&str]| v.iter().map(|s| at(s)).collect::<Vec<_>>();
        let (me, data) = (at(&format!("Users\\{user}")), "ProgramData");
        let mut t = World { windows: at("Windows"), users: at("Users"), sid: sid.into(), ..Default::default() };
        t.places = many(&["Program Files", "Program Files (x86)", r"Program Files\Common Files", r"Program Files (x86)\Common Files", data, "Users", r"Users\Public", r"Users\Default",
            r"ProgramData\Microsoft", r"ProgramData\Microsoft\Windows\Start Menu\Programs", r"ProgramData\Microsoft\Windows\Start Menu\Programs\Startup", r"ProgramData\Microsoft\Windows\WER",
            r"ProgramData\Microsoft\Windows\WER\ReportArchive", r"ProgramData\Microsoft\Windows\WER\ReportQueue", r"ProgramData\Package Cache", r"ProgramData\Packages", r"Windows\Temp", r"Windows\Prefetch"]);
        t.closed = many(&["Windows", "Boot", "EFI", "Recovery", "System Volume Information", "$Recycle.Bin", "$WinREAgent", "$SysReset", "Windows.old", "PerfLogs", "Documents and Settings", "Config.Msi", "MSOCache",
            "pagefile.sys", "swapfile.sys", "hiberfil.sys", "bootmgr", "BOOTNXT", "DumpStack.log", "DumpStack.log.tmp",
            r"Users\Default", r"Users\All Users", r"Users\Default User",
            r"Program Files\WindowsApps", r"Program Files\ModifiableWindowsApps", r"Program Files\Windows Defender", r"Program Files\Windows Defender Advanced Threat Protection", r"Program Files\Windows Security", r"Program Files\Windows NT", r"Program Files\Windows Mail", r"Program Files\Windows Media Player", r"Program Files\Windows Photo Viewer", r"Program Files\Windows Portable Devices", r"Program Files\Windows Sidebar", r"Program Files\Internet Explorer", r"Program Files\WindowsPowerShell", r"Program Files\Uninstall Information", r"Program Files\Microsoft Update Health Tools", r"Program Files\dotnet", r"Program Files\Common Files\microsoft shared", r"Program Files\Common Files\Services", r"Program Files\Common Files\System",
            r"Program Files (x86)\Windows Defender", r"Program Files (x86)\Windows NT", r"Program Files (x86)\Windows Mail", r"Program Files (x86)\Windows Media Player", r"Program Files (x86)\Windows Photo Viewer", r"Program Files (x86)\Windows Portable Devices", r"Program Files (x86)\Windows Sidebar", r"Program Files (x86)\Internet Explorer", r"Program Files (x86)\WindowsPowerShell", r"Program Files (x86)\dotnet", r"Program Files (x86)\Common Files\microsoft shared", r"Program Files (x86)\Common Files\Services", r"Program Files (x86)\Common Files\System", r"Program Files (x86)\Microsoft\EdgeWebView", r"Program Files (x86)\Microsoft\EdgeUpdate", r"Program Files (x86)\Microsoft\EdgeCore",
            "inetpub", "sources", r"Program Files\desktop.ini", r"Program Files (x86)\desktop.ini", r"Program Files (x86)\Microsoft.NET",
            r"ProgramData\SoftwareDistribution", r"ProgramData\USOPrivate", r"ProgramData\USOShared", r"ProgramData\Whesvc", r"ProgramData\regid.1991-06.com.microsoft",
            r"ProgramData\Microsoft", r"ProgramData\Application Data", r"ProgramData\Desktop", r"ProgramData\Documents", r"ProgramData\Start Menu", r"ProgramData\Templates", r"ProgramData\ssh"]);
        t.open = many(&[r"Windows\Temp", r"Windows\Prefetch", r"ProgramData\Microsoft\Windows\Start Menu\Programs", r"ProgramData\Microsoft\Windows\WER\ReportArchive", r"ProgramData\Microsoft\Windows\WER\ReportQueue"]);
        t.personal = PERSONAL.iter().map(|p| at(&format!(r"Users\Public\{p}"))).collect();
        t.desktops = vec![at(r"Users\Public\Desktop")];
        t.account(&me);
        t
    }
    /// Adds the places of our own account, wherever it is.
    pub fn account(&mut self, me: &[u16]) {
        let me = up(me);
        let at = |s: &str| join(&me, &up(&w(s)));
        self.places.push(me.clone());
        for p in ["AppData", r"AppData\Local", r"AppData\LocalLow", r"AppData\Roaming", r"AppData\Local\Temp", r"AppData\Local\Programs", r"AppData\Local\Programs\Common", r"AppData\Local\Packages", r"AppData\Local\CrashDumps", r"AppData\Local\VirtualStore",
            r"AppData\Local\Microsoft", r"AppData\LocalLow\Microsoft", r"AppData\Roaming\Microsoft", r"AppData\Roaming\Microsoft\Internet Explorer", r"AppData\Roaming\Microsoft\Internet Explorer\Quick Launch", r"AppData\Roaming\Microsoft\Internet Explorer\Quick Launch\User Pinned", r"AppData\Roaming\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar", r"AppData\Roaming\Microsoft\Internet Explorer\Quick Launch\User Pinned\StartMenu",
            r"AppData\Roaming\Microsoft\Windows\Start Menu\Programs", r"AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup", r"AppData\Roaming\Microsoft\Windows\Recent", r"AppData\Roaming\Microsoft\Windows\Recent\AutomaticDestinations", r"AppData\Roaming\Microsoft\Windows\Recent\CustomDestinations", r"AppData\Local\Microsoft\Windows\WER\ReportArchive", r"AppData\Local\Microsoft\Windows\WER\ReportQueue"] { self.places.push(at(p)); }
        for p in [r"AppData\Local\Microsoft\Windows", r"AppData\Roaming\Microsoft\Windows", r"AppData\Local\Microsoft\WindowsApps", r"AppData\Local\Microsoft\Credentials", r"AppData\Roaming\Microsoft\Credentials", r"AppData\Local\Microsoft\Vault", r"AppData\Roaming\Microsoft\Vault", r"AppData\Roaming\Microsoft\Protect", r"AppData\Local\Microsoft\Protect", r"AppData\Roaming\Microsoft\Crypto", r"AppData\Local\Microsoft\Crypto", r"AppData\Roaming\Microsoft\SystemCertificates", r"AppData\Local\Microsoft\TokenBroker", r"AppData\Local\Microsoft\IdentityCache", r"AppData\Local\Microsoft\OneAuth", r"AppData\Local\Microsoft\Ngc", r"AppData\Local\ConnectedDevicesPlatform",
            r"AppData\Local\Application Data", r"AppData\Local\History", r"AppData\Local\Temporary Internet Files", r"AppData\Local\IconCache.db", r"AppData\Local\D3DSCache", r"AppData\Local\Microsoft\GameDVR", r"AppData\Local\Microsoft\IME", r"AppData\Local\Microsoft\PenWorkspace", r"AppData\Local\Microsoft\Windows Sidebar", r"AppData\Local\Microsoft\input", r"AppData\Roaming\Microsoft\IME", r"AppData\Roaming\Microsoft\Spelling",
            "Application Data", "Local Settings", "Cookies", "My Documents", "NetHood", "PrintHood", "Recent", "SendTo", "Start Menu", "Templates", ".ssh", ".gnupg"] { self.closed.push(at(p)); }
        for p in [r"AppData\Roaming\Microsoft\Windows\Start Menu\Programs", r"AppData\Roaming\Microsoft\Windows\Recent", r"AppData\Local\Microsoft\Windows\WER\ReportArchive", r"AppData\Local\Microsoft\Windows\WER\ReportQueue"] { self.open.push(at(p)); }
        for p in PERSONAL { self.personal.push(at(p)); }
        self.desktops.push(at("Desktop"));
        self.me = me;
    }

    /// May this file or folder go? `path` is where it really is, as Windows said.
    /// `back`: we're putting something back or making way for that, so programs installed since don't matter.
    pub fn path(&self, path: &[u16], by_hand: bool, program: Option<&[u16]>, back: bool) -> Res<()> {
        let parts = split(path)?;
        if parts.len() < 2 { return Err(No::Place); }
        let p = up(path);
        let name = up(parts[parts.len() - 1]);
        // It is one of them, or one of them is inside it.
        if self.places.iter().chain(&self.closed).chain(&self.open).chain(&self.personal).chain([&self.windows, &self.users, &self.me]).any(|q| within(q, &p)) { return Err(No::Place); }
        let deepest = |v: &[Name]| v.iter().filter(|q| within(&p, q)).map(|q| q.len()).max().unwrap_or(0);
        if deepest(&self.closed) > deepest(&self.open) || (within(&p, &self.windows) && deepest(&self.open) == 0) { return Err(No::Windows); }
        // Every drive has these at its top.
        if ["$RECYCLE.BIN", "SYSTEM VOLUME INFORMATION", "RECOVERY", "$WINREAGENT", "BOOT", "EFI", "WINDOWS"].iter().any(|s| up(parts[1]) == w(s)) && deepest(&self.open) == 0 { return Err(No::Windows); }
        if shelf(path) { return Err(No::Place); }
        if within(&p, &self.users) {
            let public = join(&self.users, &w("PUBLIC"));
            if !within(&p, &self.me) && !within(&p, &public) { return Err(No::OtherPerson); }
        }
        // Store apps that are part of Windows have this at the end of their name.
        if parts.windows(2).any(|w2| up(w2[0]) == w("PACKAGES") && { let n = up(w2[1]); n.ends_with(&w("_CW5N1H2TXYEWY")) || ["MICROSOFT.WINDOWS.", "MICROSOFTWINDOWS."].iter().any(|s| n.starts_with(&w(s))) }) { return Err(No::Windows); }
        // The account's own registry lives in these files.
        if ["NTUSER.", "USRCLASS.DAT"].iter().any(|s| name.starts_with(&w(s))) { return Err(No::Windows); }
        // Right in the account's own folder, other than AppData and the dot folders programs keep there, is the person's
        // own: Dropbox, Google Drive, iCloud, a projects folder. Those that sync files can't go at all, even by hand.
        // Documents, Desktop and the like have their own rule below.
        if p.len() > self.me.len() && within(&p, &self.me) && !self.personal.iter().any(|q| within(&p, q)) {
            let top = show(p[self.me.len() + 1..].split(|&c| c == b'\\' as u16).next().unwrap_or(&[]));
            let whole = p.len() == self.me.len() + 1 + top.encode_utf16().count();
            let sync = ["DROPBOX", "GOOGLE DRIVE", "MY DRIVE", "ICLOUDDRIVE", "ICLOUD DRIVE", "ICLOUDPHOTOS", "BOX", "BOX SYNC", "MEGA", "MEGASYNC DOWNLOADS", "NEXTCLOUD", "OWNCLOUD", "PCLOUD DRIVE", "SYNC", "TRESORIT", "SYNCTHING"].contains(&top.as_str())
                || ["ONEDRIVE", "CREATIVE CLOUD FILES", "DROPBOX (", "GOOGLE DRIVE ("].iter().any(|s| top.starts_with(s));
            if whole && sync { return Err(No::Place); }
            if !by_hand && !top.starts_with('.') && top != "APPDATA" { return Err(No::Personal); }
        }
        let shortcut = |q: &Name| p.len() > q.len() && !p[q.len() + 1..].contains(&(b'\\' as u16)) && (name.ends_with(&w(".LNK")) || name.ends_with(&w(".URL")));
        if !by_hand && self.personal.iter().any(|q| within(&p, q)) && !self.desktops.iter().any(|q| within(&p, q) && shortcut(q)) { return Err(No::Personal); }
        if back { return Ok(()); }
        // Whoever asks, and even by hand.
        if self.guards(&p) { return Err(No::Guarded); }
        for (id, home) in self.homes().filter(|h| !own(program, h.0)) {
            if within(home, &p) { return Err(No::Lives(last(id))); }
            if within(&p, home) && !by_hand { return Err(No::Lives(last(id))); }
        }
        Ok(())
    }
    /// Where programs live. Some write nonsense there, like the whole drive. That must not close everything.
    fn homes(&self) -> impl Iterator<Item = (&Name, &Name)> { self.installed.iter().filter(|(_, home)| split(home).is_ok_and(|s| s.len() > 1) && !self.places.iter().any(|q| within(q, home))).map(|h| (&h.0, &h.1)) }
    /// What a service or task starts may not be in another program's folder, not even by hand.
    pub fn starts(&self, file: &[u16], program: Option<&[u16]>) -> Res<()> {
        let p = up(file);
        self.path(&p, true, program, false)?;
        let deep = |mine: bool| self.homes().filter(|h| own(program, h.0) == mine && within(&p, h.1)).max_by_key(|h| h.1.len());
        match deep(false) { Some((id, home)) if deep(true).is_none_or(|m| m.1.len() <= home.len()) => Err(No::Lives(last(id))), _ => Ok(()) }
    }

    /// May this one value go?
    pub fn value(&self, path: &[u16], name: &[u16], program: Option<&[u16]>) -> Res<()> { self.key(path, true, program)?; if fresh(path, Some(name)) { Err(No::Windows) } else { Ok(()) } }
    /// May this registry key go, or, with `value`, some value in it? `path` is Windows' own name: `\REGISTRY\MACHINE\...`.
    pub fn key(&self, path: &[u16], value: bool, program: Option<&[u16]>) -> Res<()> {
        let text = show(&up(path));
        if text.contains(['\0', '/']) && text.split('\\').take(5).any(|p| p.contains('\0')) { return Err(No::OddName); }
        let Some(rest) = text.strip_prefix(r"\REGISTRY\") else { return Err(No::OddName) };
        let mut p: Vec<&str> = rest.split('\\').collect();
        if p.iter().any(|s| s.is_empty()) { return Err(No::OddName); }
        let sid = self.sid.to_uppercase();
        let mut classes = false;
        match p[0] {
            "MACHINE" => { p.remove(0); }
            "USER" if p.len() > 1 && p[1] == sid => { p.drain(..2); }
            "USER" if p.len() > 1 && p[1].strip_suffix("_CLASSES") == Some(&sid) => { p.drain(..2); classes = true; }
            "USER" => return Err(No::OtherPerson),
            _ => return Err(No::Windows),
        }
        let yes = |ok: bool| if ok { Ok(()) } else { Err(No::Windows) };
        if fresh(path, None) { return Err(No::Windows); }
        if self.guard_keys.iter().any(|g| within(&up(path), g)) { return Err(No::Guarded); }
        let named = |s: Option<&&str>| s.is_some_and(|s| self.guard_names.iter().any(|g| show(g) == **s));
        if !classes && p.first() == Some(&"SOFTWARE") && (named(p.get(1)) || p.get(1) == Some(&"WOW6432NODE") && named(p.get(2))) { return Err(No::Guarded); }
        if classes { return yes(class(&p, value)); }
        match p.first() {
            Some(&"SOFTWARE") => {}
            Some(&"SYSTEM") => return yes(value && p.len() == 7 && p[1].starts_with("CONTROLSET") && p[2..] == ["SERVICES", "SHAREDACCESS", "PARAMETERS", "FIREWALLPOLICY", "FIREWALLRULES"]),
            _ => return Err(No::Windows),
        }
        p.remove(0);
        if p.first() == Some(&"WOW6432NODE") { p.remove(0); }
        match p.first().copied() {
            None => Err(No::Place),
            Some("CLASSES") => yes(class(&p[1..], value)),
            Some("MICROSOFT") => {
                if let [_, "WINDOWS", "CURRENTVERSION", "UNINSTALL", id, ..] = p[..] { let depth = text.split('\\').count() - (p.len() - 5); let entry = w(&text.split('\\').take(depth).collect::<Vec<_>>().join("\\")); return if own(program, &entry) { Ok(()) } else { Err(No::Lives(id.into())) }; }
                let any = |list: &[&str], exact: bool| list.iter().any(|l| { let l: Vec<&str> = l.split('\\').collect(); (if exact { p.len() - 1 == l.len() } else { p.len() > l.len() }) && l.iter().zip(&p[1..]).all(|(a, b)| *a == "*" || a == b) });
                yes(any(&[r"WINDOWS\CURRENTVERSION\APP PATHS\*", r"WINDOWS\CURRENTVERSION\INSTALLER\USERDATA\*\PRODUCTS\*", r"WINDOWS\WINDOWS ERROR REPORTING\LOCALDUMPS\*", r"TRACING\*", r"RADAR\HEAPLEAKDETECTION\DIAGNOSEDAPPLICATIONS\*"], false)
                    || value && any(&[r"WINDOWS\CURRENTVERSION\RUN", r"WINDOWS\CURRENTVERSION\RUNONCE", r"WINDOWS\CURRENTVERSION\SHAREDDLLS", r"WINDOWS\CURRENTVERSION\INSTALLER\FOLDERS", r"WINDOWS\CURRENTVERSION\INSTALLER\USERDATA\*\COMPONENTS\*", r"WINDOWS\CURRENTVERSION\INSTALLER\UPGRADECODES\*",
                        r"WINDOWS\CURRENTVERSION\EXPLORER\STARTUPAPPROVED\*", r"WINDOWS\CURRENTVERSION\EXPLORER\FILEEXTS\*\OPENWITHPROGIDS", r"WINDOWS\CURRENTVERSION\EXPLORER\FILEEXTS\*\OPENWITHLIST", r"WINDOWS\CURRENTVERSION\EXPLORER\FEATUREUSAGE\*", r"WINDOWS\CURRENTVERSION\EXPLORER\USERASSIST\*\COUNT",
                        r"WINDOWS NT\CURRENTVERSION\APPCOMPATFLAGS\LAYERS", r"WINDOWS NT\CURRENTVERSION\APPCOMPATFLAGS\COMPATIBILITY ASSISTANT\STORE"], true))
            }
            Some("REGISTEREDAPPLICATIONS") => yes(value && p.len() == 1),
            Some("CLIENTS") => yes(p.len() > 2),
            Some("APPDATALOW") => yes(p.len() > 2 && p[1] == "SOFTWARE" && p[2] != "MICROSOFT"),
            Some("POLICIES" | "ODBC" | "KHRONOS" | "OPENSSH" | "PARTNER" | "WINDOWS" | "WINDOWS NT" | "DEFAULTUSERENVIRONMENT" | "SYSTEM" | "CVSM" | "SETUP") => Err(No::Windows),
            Some(_) => Ok(()),
        }
    }
}

/// Is this in a Windows nobody has installed anything on yet? The list was made in an empty Windows Sandbox, and only has
/// what the owner doesn't already give away. A menu line that a program hung under one of these is the program's.
fn fresh(path: &[u16], value: Option<&[u16]>) -> bool {
    static LIST: std::sync::OnceLock<std::collections::HashSet<&str>> = std::sync::OnceLock::new();
    let list = LIST.get_or_init(|| include_str!("fresh.txt").lines().collect());
    let p = short(path);
    if let Some(v) = value { return list.contains(format!("{}\\{}", p.join("\\"), show(&up(v))).as_str()); }
    (1..=p.len()).any(|n| list.contains(p[..n].join("\\").as_str()) && (n == p.len() || !hung(&p[n..].iter().map(|s| s.as_str()).collect::<Vec<_>>())))
}
/// A registry name without what only says whose it is: the PC's or the account's, for new or old programs.
pub fn short(path: &[u16]) -> Vec<String> {
    let t = show(&up(path));
    let mut p: Vec<&str> = t.split('\\').skip(2).collect();
    let classes = p.len() > 1 && p[0] == "USER" && p[1].ends_with("_CLASSES");
    p.drain(..p.len().min(if p.first() == Some(&"USER") { 2 } else { 1 }));
    if classes { p.insert(0, "CLASSES"); } else if p.first() == Some(&"SOFTWARE") { p.remove(0); }
    // Only in the two places where it means "for old programs". Deeper down these are ordinary names.
    if p.first() == Some(&"WOW6432NODE") { p.remove(0); }
    if p.first() == Some(&"CLASSES") && p.get(1) == Some(&"WOW6432NODE") { p.remove(1); }
    p.into_iter().map(|s| s.to_string()).collect()
}

/// Something a program hung under a thing that isn't its own: a line in a right-click menu.
pub fn hung(p: &[&str]) -> bool { matches!(p, ["SHELL", _, ..] | ["SHELLEX", _, _, ..] | ["BACKGROUND", "SHELL", _, ..] | ["BACKGROUND", "SHELLEX", _, _, ..]) }

/// What programs may leave among the file types and parts ("Classes").
fn class(p: &[&str], value: bool) -> bool {
    let p = if p.first() == Some(&"WOW6432NODE") { &p[1..] } else { p };
    let Some(&first) = p.first() else { return false };
    if first.starts_with('.') { return hung(&p[1..]) || value && (p.len() == 1 || p.len() == 2 && matches!(p[1], "OPENWITHPROGIDS" | "OPENWITHLIST")) || matches!(p, [_, "OPENWITHLIST", _, ..]); }
    match first {
        "*" | "DIRECTORY" | "FOLDER" | "DRIVE" | "ALLFILESYSTEMOBJECTS" | "DESKTOPBACKGROUND" | "LIBRARYFOLDER" | "SYSTEMFILEASSOCIATIONS" | "NETWORK" | "PRINTERS" => hung(&p[1..]) || first == "SYSTEMFILEASSOCIATIONS" && p.len() > 2 && hung(&p[2..]),
        "CLSID" | "INTERFACE" | "TYPELIB" | "APPID" | "APPLICATIONS" => p.len() > 1,
        "INSTALLER" => match p[1..] { ["PRODUCTS" | "FEATURES", _, ..] => true, ["UPGRADECODES" | "COMPONENTS", _] => value, _ => false },
        "LOCAL SETTINGS" => value && p[1..] == ["SOFTWARE", "MICROSOFT", "WINDOWS", "SHELL", "MUICACHE"],
        "EXEFILE" | "LNKFILE" | "BATFILE" | "CMDFILE" | "COMFILE" | "REGFILE" | "MSCFILE" | "PIFFILE" | "SCRFILE" | "TXTFILE" | "INFFILE" | "INIFILE" | "DLLFILE" | "SYSFILE" | "CPLFILE" | "JSFILE" | "JSEFILE" | "VBSFILE" | "VBEFILE" | "WSFFILE" | "CHM.FILE" | "HTMLFILE" | "XMLFILE" | "CATFILE" | "CERFILE" | "FONFILE" | "TTFFILE"
        | "INTERNETSHORTCUT" | "HTTP" | "HTTPS" | "FTP" | "FILE" | "MAILTO" | "PROTOCOLS" | "ACTIVATABLECLASSES" | "EXTENSIONS" | "UNKNOWN" | "MIME" | "MEDIA TYPE" | "RECORD" | "VIRTUALSTORE" | "PACKAGEDCOM" | "COMPUTER" | "CID" | "MSI.PACKAGE" | "MSI.PATCH" | "SEARCH" | "SEARCH-MS" | "WINDOWSTERMINAL" => false,
        n => !["MS-", "MICROSOFT.", "WINDOWS.", "APPX", "MSHELP", "EXPLORER."].iter().any(|s| n.starts_with(s)),
    }
}

/// Does this part or file type run something that belongs to Windows? Then it's Windows' own, whatever it's called.
pub fn runs_windows(windows: &[u16], key: &str, data: &str) -> bool {
    let key = key.to_uppercase();
    if !(key.ends_with("SERVER32") || key.ends_with("HANDLER32") || key.ends_with("COMMAND") || key.ends_with("SERVER")) { return false; }
    let win = show(windows);
    let d = data.trim_start_matches(['"', ' ']).to_uppercase().replace("%SYSTEMROOT%", &win).replace("%WINDIR%", &win).replace("%SYSTEMDRIVE%", &win[..2]);
    let program = d.split(['"', ',']).next().unwrap_or("").trim();
    let file = program.rsplit('\\').next().unwrap_or("");
    // Windows' helpers that programs use to start their own things.
    let helper = ["RUNDLL32", "MSIEXEC", "REGSVR32", "WSCRIPT", "CSCRIPT", "CMD", "POWERSHELL", "EXPLORER", "MSCOREE"].iter().any(|h| file.starts_with(h));
    !helper && (program.starts_with(&format!("{win}\\")) || !program.contains('\\') && !program.is_empty() && key.ends_with("SERVER32"))
}
