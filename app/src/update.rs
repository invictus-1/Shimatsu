// SPDX-License-Identifier: GPL-3.0-only

//! "Check for updates": the only time Shimatsu goes online. It asks GitHub for Shimatsu's newest release, on a click and,
//! if Settings says so, once a day while the window is open. It only tells: nothing is downloaded without a click. Then
//! it downloads the setup with its signature, from Shimatsu's own releases only, and opens it only if the suite's key
//! signed it and it is a newer Shimatsu setup. The part beside the clock never goes online.
//! Windows' own WinHTTP does the talking, with Windows' own certificates and proxy settings.
use std::path::PathBuf;
use windows_sys::Win32::Networking::WinHttp::*;

pub const REPO: &str = "invictus-1/Shimatsu";
/// The suite's key, the one every app of the suite is signed with. Its other half never leaves the maintainer's PC.
const KEY: &str = "untrusted comment: minisign public key: 8DB87FD0887F5AEF\nRWTvWn+I0H+4jU0AK8kQllyIqMUQRXg/QL2jwxh4LCdH7JDIxERoRXyL\n";
/// Far more than Shimatsu's setup needs. A download that goes past it is stopped.
const MOST: usize = 64 << 20;

/// What GitHub says about the newest release.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Release {
    pub version: String,
    /// What's new, as its page says it.
    pub notes: String,
    pub page: String,
    /// The setup and its signature, if the release has them.
    pub setup: Option<(String, String)>,
    pub sig: Option<String>,
}
impl Release {
    pub fn newer(&self) -> bool { parse(&self.version) > parse(crate::setup::VERSION) }
}

/// "v1.2.3-beta" as (1, 2, 3). Anything else counts as 0.
pub fn parse(v: &str) -> (u64, u64, u64) {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let mut it = v.split(['-', '+']).next().unwrap_or("").split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

// ---- a little JSON, only as much as GitHub's answer needs ----

#[derive(Debug, PartialEq)]
pub(crate) enum J { Null, Bool, Num(f64), Str(String), List(Vec<J>), Map(Vec<(String, J)>) }
impl J {
    pub(crate) fn get(&self, k: &str) -> Option<&J> { if let J::Map(m) = self { m.iter().find(|(n, _)| n == k).map(|(_, v)| v) } else { None } }
    pub(crate) fn str(&self, k: &str) -> Option<&str> { if let Some(J::Str(s)) = self.get(k) { Some(s) } else { None } }
}
struct Reader<'a> { b: &'a [u8], i: usize, depth: usize }
impl Reader<'_> {
    fn ws(&mut self) { while self.b.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) { self.i += 1; } }
    fn eat(&mut self, c: u8) -> Option<()> { self.ws(); (self.b.get(self.i) == Some(&c)).then(|| self.i += 1) }
    fn value(&mut self) -> Option<J> {
        self.ws();
        self.depth += 1;
        if self.depth > 64 { return None; }
        let v = match *self.b.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut m = vec![];
                if self.eat(b'}').is_none() {
                    loop {
                        self.ws();
                        let J::Str(k) = self.string()? else { return None };
                        self.eat(b':')?;
                        m.push((k, self.value()?));
                        if self.eat(b',').is_none() { self.eat(b'}')?; break; }
                    }
                }
                J::Map(m)
            }
            b'[' => {
                self.i += 1;
                let mut l = vec![];
                if self.eat(b']').is_none() { loop { l.push(self.value()?); if self.eat(b',').is_none() { self.eat(b']')?; break; } } }
                J::List(l)
            }
            b'"' => self.string()?,
            b't' if self.b[self.i..].starts_with(b"true") => { self.i += 4; J::Bool }
            b'f' if self.b[self.i..].starts_with(b"false") => { self.i += 5; J::Bool }
            b'n' if self.b[self.i..].starts_with(b"null") => { self.i += 4; J::Null }
            _ => {
                let s = self.i;
                while self.b.get(self.i).is_some_and(|c| b"+-.eE0123456789".contains(c)) { self.i += 1; }
                J::Num(std::str::from_utf8(&self.b[s..self.i]).ok()?.parse().ok()?)
            }
        };
        self.depth -= 1;
        Some(v)
    }
    fn string(&mut self) -> Option<J> {
        if self.b.get(self.i) != Some(&b'"') { return None; }
        self.i += 1;
        let mut out: Vec<u16> = vec![];
        let hex = |r: &mut Self| -> Option<u16> { let h = std::str::from_utf8(r.b.get(r.i..r.i + 4)?).ok()?; r.i += 4; u16::from_str_radix(h, 16).ok() };
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    match e { b'n' => out.push(10), b't' => out.push(9), b'r' => out.push(13), b'b' => out.push(8), b'f' => out.push(12), b'/' | b'\\' | b'"' => out.push(e as u16), b'u' => out.push(hex(self)?), _ => return None }
                }
                c if c < 0x20 => return None,
                _ => {
                    // A whole letter of UTF-8 at once.
                    let n = match c { 0..=0x7f => 1, 0xc0..=0xdf => 2, 0xe0..=0xef => 3, 0xf0..=0xf7 => 4, _ => return None };
                    let s = std::str::from_utf8(self.b.get(self.i - 1..self.i - 1 + n)?).ok()?;
                    out.extend(s.encode_utf16());
                    self.i += n - 1;
                }
            }
        }
        Some(J::Str(String::from_utf16_lossy(&out)))
    }
}
pub(crate) fn json(b: &[u8]) -> Option<J> { let mut r = Reader { b, i: 0, depth: 0 }; let v = r.value()?; r.ws(); (r.i == b.len()).then_some(v) }

/// GitHub's answer about the newest release.
pub fn release_of(b: &[u8]) -> Option<Release> {
    let j = json(b)?;
    let version = j.str("tag_name")?.trim_start_matches(['v', 'V']).to_string();
    let mut r = Release { version, notes: j.str("body").unwrap_or_default().replace("\r\n", "\n"), page: j.str("html_url").unwrap_or_default().to_string(), ..Release::default() };
    if let Some(J::List(assets)) = j.get("assets") {
        for a in assets {
            let (Some(name), Some(url)) = (a.str("name"), a.str("browser_download_url")) else { continue };
            if !download_ok(url) { continue; }
            let low = name.to_ascii_lowercase();
            if low.starts_with("shimatsu-setup-") && low.ends_with(".exe") { r.setup = Some((name.into(), url.into())); }
            if low.starts_with("shimatsu-setup-") && low.ends_with(".exe.sig") { r.sig = Some(url.into()); }
        }
    }
    // The page is shown and opened: only Shimatsu's own.
    if !r.page.starts_with(&format!("https://github.com/{REPO}/releases/")) { r.page = format!("https://github.com/{REPO}/releases/latest"); }
    Some(r)
}

// ---- where downloads may come from ----

/// https, a host and a path, nothing else: no other port, no name and password.
fn split(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_at(rest.find('/')?);
    (!host.is_empty() && host.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')).then_some((host, path))
}
/// Exactly https://github.com/<REPO>/releases/download/<tag>/<file>.
pub fn download_ok(url: &str) -> bool {
    let Some(("github.com", path)) = split(url) else { return false };
    let s: Vec<&str> = path[1..].split('/').collect();
    let (owner, repo) = REPO.split_once('/').unwrap();
    s.len() == 6 && s[0].eq_ignore_ascii_case(owner) && s[1].eq_ignore_ascii_case(repo) && s[2] == "releases" && s[3] == "download"
        && s[4..].iter().all(|p| !p.is_empty() && *p != "." && *p != ".." && !p.contains('%') && !p.contains('?') && !p.contains('#'))
}
/// GitHub sends downloads on to its file servers. Only those, over https.
fn hop_ok(url: &str) -> bool { split(url).is_some_and(|(h, _)| { let h = h.to_ascii_lowercase(); h == "github.com" || h == "api.github.com" || h.ends_with(".githubusercontent.com") }) }

// ---- the signature ----

fn base64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> { Some(match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => return None } as u32) };
    let s: Vec<u8> = s.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    let s = s.strip_suffix(b"==").or_else(|| s.strip_suffix(b"=")).unwrap_or(&s);
    let mut out = vec![];
    for chunk in s.chunks(4) {
        let mut n = 0u32;
        for (k, &c) in chunk.iter().enumerate() { n |= val(c)? << (18 - 6 * k); }
        let bytes = n.to_be_bytes();
        match chunk.len() { 4 => out.extend(&bytes[1..4]), 3 => out.extend(&bytes[1..3]), 2 => out.push(bytes[1]), _ => return None }
    }
    Some(out)
}
/// The name of the file the suite's key signed, if `sig` (as the release page has it) is its signature of `data`.
pub fn signed(data: &[u8], sig: &[u8]) -> Option<String> {
    let key = minisign_verify::PublicKey::decode(KEY).ok()?;
    let text = String::from_utf8(base64(std::str::from_utf8(sig).ok()?)?).ok()?;
    let s = minisign_verify::Signature::decode(&text).ok()?;
    key.verify(data, &s, false).ok()?;
    s.trusted_comment().split('\t').find_map(|p| p.strip_prefix("file:")).map(String::from)
}
/// A setup of Shimatsu, newer than this one: an older one, or another file the key signed, is refused, too.
pub fn newer_setup(name: &str) -> bool {
    name.strip_prefix("Shimatsu-Setup-").and_then(|v| v.strip_suffix(".exe")).is_some_and(|v| {
        v.split('.').count() == 3 && v.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u64>().is_ok())
            && parse(v) > parse(crate::setup::VERSION)
    })
}

// ---- talking to GitHub ----

#[derive(Debug, PartialEq)]
pub enum Fail { Reach, Limit, Http(u32), Answer, Sent, Big }
impl Fail {
    pub fn words(&self) -> String {
        match self {
            Fail::Reach => "Couldn't reach GitHub. Check your internet connection.".into(),
            Fail::Limit => "GitHub is limiting update checks right now. Try again in a little while.".into(),
            Fail::Http(c) => format!("GitHub answered with an error ({c}). Try again later."),
            Fail::Answer => "GitHub sent something unexpected. Try again later.".into(),
            Fail::Sent => "The download was sent somewhere other than GitHub, so it was stopped.".into(),
            Fail::Big => "The download was far bigger than Shimatsu's setup, so it was stopped.".into(),
        }
    }
}
struct H(*mut core::ffi::c_void);
impl Drop for H { fn drop(&mut self) { if !self.0.is_null() { unsafe { WinHttpCloseHandle(self.0); } } } }
fn wz(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// One file from GitHub, following its hops only to GitHub.
fn get(url: &str, most: usize) -> Result<Vec<u8>, Fail> {
    let agent = wz(&format!("Shimatsu/{}", crate::setup::VERSION));
    let s = H(unsafe { WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0) });
    if s.0.is_null() { return Err(Fail::Reach); }
    unsafe { WinHttpSetTimeouts(s.0, 10_000, 10_000, 30_000, 30_000); }
    let mut next = url.to_string();
    for _ in 0..6 {
        if !hop_ok(&next) { return Err(Fail::Sent); }
        let (host, path) = split(&next).ok_or(Fail::Sent)?;
        let c = H(unsafe { WinHttpConnect(s.0, wz(host).as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0) });
        if c.0.is_null() { return Err(Fail::Reach); }
        let (verb, p) = (wz("GET"), wz(path));
        let r = H(unsafe { WinHttpOpenRequest(c.0, verb.as_ptr(), p.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), WINHTTP_FLAG_SECURE) });
        if r.0.is_null() { return Err(Fail::Reach); }
        let off = WINHTTP_DISABLE_REDIRECTS;
        let headers = wz("Accept: application/vnd.github+json, application/octet-stream\r\nX-GitHub-Api-Version: 2022-11-28\r\n");
        let sent = unsafe {
            WinHttpSetOption(r.0, WINHTTP_OPTION_DISABLE_FEATURE, &off as *const u32 as _, 4) != 0
                && WinHttpSendRequest(r.0, headers.as_ptr(), u32::MAX, std::ptr::null(), 0, 0, 0) != 0
                && WinHttpReceiveResponse(r.0, std::ptr::null_mut()) != 0
        };
        if !sent { return Err(Fail::Reach); }
        let (mut code, mut n) = (0u32, 4u32);
        if unsafe { WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, std::ptr::null(), &mut code as *mut u32 as _, &mut n, std::ptr::null_mut()) } == 0 { return Err(Fail::Answer); }
        match code {
            200 => {}
            301 | 302 | 303 | 307 | 308 => {
                let mut b = vec![0u16; 4096];
                let mut n = (b.len() * 2) as u32;
                if unsafe { WinHttpQueryHeaders(r.0, WINHTTP_QUERY_LOCATION, std::ptr::null(), b.as_mut_ptr() as _, &mut n, std::ptr::null_mut()) } == 0 { return Err(Fail::Answer); }
                next = String::from_utf16_lossy(&b[..n as usize / 2]);
                continue;
            }
            403 | 429 => return Err(Fail::Limit),
            c => return Err(Fail::Http(c)),
        }
        let mut out = vec![];
        loop {
            let mut have = 0u32;
            if unsafe { WinHttpQueryDataAvailable(r.0, &mut have) } == 0 { return Err(Fail::Reach); }
            if have == 0 { return Ok(out); }
            if out.len() + have as usize > most { return Err(Fail::Big); }
            let at = out.len();
            out.resize(at + have as usize, 0);
            let mut got = 0u32;
            if unsafe { WinHttpReadData(r.0, out[at..].as_mut_ptr() as _, have, &mut got) } == 0 { return Err(Fail::Reach); }
            out.truncate(at + got as usize);
        }
    }
    Err(Fail::Sent)
}

/// Asks GitHub. `None`: there's no release at all.
pub fn latest() -> Result<Option<Release>, Fail> {
    match get(&format!("https://api.github.com/repos/{REPO}/releases/latest"), 1 << 20) {
        Ok(b) => release_of(&b).map(Some).ok_or(Fail::Answer),
        Err(Fail::Http(404)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Downloads the setup and its signature, and keeps the setup only if the suite's key signed it and it's newer.
pub fn fetch(r: &Release) -> Result<Receipt, String> {
    let (Some((name, url)), Some(sig)) = (&r.setup, &r.sig) else { return Err("This release has no signed setup. Its page has the download.".into()) };
    if !download_ok(url) || !download_ok(sig) { return Err(Fail::Sent.words()); }
    let data = get(url, MOST).map_err(|e| e.words())?;
    let s = get(sig, 4096).map_err(|e| e.words())?;
    let Some(file) = signed(&data, &s) else { return Err("This update's signature doesn't match, so it wasn't opened.".into()) };
    if !newer_setup(&file) || !file.eq_ignore_ascii_case(name) { return Err("This download isn't a newer Shimatsu, so it wasn't opened.".into()); }
    let tmp = std::env::temp_dir();
    let _parents = hold_dirs(&tmp).map_err(|_| "The update folder couldn't be checked.")?;
    let dir = (0..64).map(|n| tmp.join(format!("shimatsu-update-{}-{n}", std::process::id())))
        .find(|p| std::fs::create_dir(p).is_ok()).ok_or("Couldn't make a fresh update folder.")?;
    let _held = hold_dirs(&dir).map_err(|_| "The update folder changed.")?;
    // Its own name, as signed, and nothing a page could choose.
    let to = dir.join(&file);
    use std::io::Write;
    let mut out = std::fs::File::create_new(&to).map_err(|_| "Couldn't reserve a new setup file.")?;
    out.write_all(&data).and_then(|_| out.sync_all()).map_err(|_| "Couldn't finish saving the update.")?;
    drop(out);
    Ok(Receipt { path: to, signature: s })
}

/// Takes away the setups of earlier updates, a day after they were downloaded. Only a folder of the kind `fetch` makes, with
/// nothing in it but such a setup. One that still runs can't be removed and stays for the next time.
pub fn sweep(tmp: &std::path::Path, older: std::time::Duration) {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let ours = |n: &str| n.strip_prefix("shimatsu-update-").and_then(|s| s.split_once('-')).is_some_and(|(a, b)| number(a) && number(b));
    let setup = |n: &str| n.strip_prefix("Shimatsu-Setup-").and_then(|s| s.strip_suffix(".exe")).is_some_and(|v| v.split('.').count() == 3 && v.split('.').all(number));
    for e in std::fs::read_dir(tmp).into_iter().flatten().flatten() {
        // A link isn't a folder here, wherever it leads.
        if !ours(&e.file_name().to_string_lossy()) || !e.file_type().is_ok_and(|t| t.is_dir()) { continue; }
        if !e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|t| t > older)) { continue; }
        let Ok(inside) = std::fs::read_dir(e.path()) else { continue };
        let inside: Vec<_> = inside.collect();
        if inside.len() > 1 || !inside.iter().all(|f| f.as_ref().is_ok_and(|f| setup(&f.file_name().to_string_lossy()) && f.file_type().is_ok_and(|t| t.is_file()))) { continue; }
        for f in inside.into_iter().flatten() { let _ = std::fs::remove_file(f.path()); }
        // Only if it's empty now.
        let _ = std::fs::remove_dir(e.path());
    }
}
#[test]
fn only_old_setups_of_updates_are_swept() {
    use std::{fs, time::Duration};
    let tmp = std::env::temp_dir().join(format!("shimatsu sweep {}", std::process::id()));
    let put = |d: &str, files: &[&str]| { let d = tmp.join(d); fs::create_dir_all(&d).unwrap(); for f in files { fs::write(d.join(f), "x").unwrap(); } };
    put("shimatsu-update-12-0", &["Shimatsu-Setup-1.4.0.exe"]);
    put("shimatsu-update-12-1", &[]);
    let stay = ["shimatsu-update-12-2", "shimatsu-update-12-3", "shimatsu-update-x-0", "shimatsu-update-12", "other"];
    put(stay[0], &["Shimatsu-Setup-1.4.0.exe", "notes.txt"]);
    put(stay[1], &["notes.txt"]);
    for s in &stay[2..] { put(s, &["Shimatsu-Setup-1.4.0.exe"]); }
    sweep(&tmp, Duration::from_secs(3600));
    assert_eq!(fs::read_dir(&tmp).unwrap().count(), 7, "all of them are fresh");
    std::thread::sleep(Duration::from_millis(30));
    sweep(&tmp, Duration::from_millis(1));
    let mut left: Vec<String> = fs::read_dir(&tmp).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    left.sort();
    let mut want = stay.map(String::from);
    want.sort();
    assert_eq!(left, want);
    assert!(tmp.join(stay[0]).join("Shimatsu-Setup-1.4.0.exe").exists());
    fs::remove_dir_all(tmp).unwrap();
}

#[derive(Clone, Debug, PartialEq)]
pub struct Receipt { path: PathBuf, signature: Vec<u8> }

fn hold_dirs(dir: &std::path::Path) -> std::io::Result<Vec<std::fs::File>> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use windows_sys::Win32::Storage::FileSystem::*;
    if !dir.is_absolute() { return Err(std::io::ErrorKind::InvalidInput.into()); }
    let mut held = vec![];
    let mut path = PathBuf::new();
    for c in dir.components() {
        path.push(c);
        match c {
            std::path::Component::Prefix(_) | std::path::Component::RootDir => continue,
            std::path::Component::Normal(_) => {}
            _ => return Err(std::io::ErrorKind::InvalidInput.into()),
        }
        let f = std::fs::OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE).open(&path)?;
        let m = f.metadata()?;
        if !m.is_dir() || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        held.push(f);
    }
    Ok(held)
}

impl Receipt {
    #[cfg(test)]
    pub fn sample() -> Self { Self { path: std::env::temp_dir().join("Shimatsu-Setup-9.0.0.exe"), signature: vec![] } }
    fn checked(&self) -> Option<(Vec<std::fs::File>, std::fs::File)> {
        use std::{io::Read, os::windows::fs::{MetadataExt, OpenOptionsExt}};
        use windows_sys::Win32::Storage::FileSystem::*;
        let parents = hold_dirs(self.path.parent()?).ok()?;
        let f = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(&self.path).ok()?;
        let m = f.metadata().ok()?;
        if !m.is_file() || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || m.len() > MOST as u64 { return None; }
        let mut data = Vec::new();
        (&f).take(MOST as u64 + 1).read_to_end(&mut data).ok()?;
        let name = signed(&data, &self.signature)?;
        (newer_setup(&name) && self.path.file_name()?.to_str()? == name).then_some((parents, f))
    }
    pub fn launch(&self) -> Result<(), String> {
        let _held = self.checked().ok_or("The setup could not be verified again. Nothing was opened.")?;
        std::process::Command::new(&self.path).spawn().map(|_| ()).map_err(|_| "Windows couldn't open the verified setup.".into())
    }
}

#[test]
fn a_substituted_file_is_never_ready() {
    let fake = Receipt { path: std::env::current_exe().unwrap(), signature: vec![3, 4] };
    assert!(fake.checked().is_none());
    assert!(hold_dirs(std::path::Path::new("relative")).is_err());
}

/// Once a day at most, and only if Settings says so. `checked`: when it last asked, in seconds since 1970.
pub fn due(daily: bool, checked: u64, now: u64) -> bool { daily && (now < checked || now - checked >= 24 * 3600) }

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
