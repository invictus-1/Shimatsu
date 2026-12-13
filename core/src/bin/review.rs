//! What three reviewers said would go wrong, tried for real. Inside Windows Sandbox only, with made-up programs.
//! It's written so it also runs against the core from before the review: there every line should say HOLE.
use shimatsu_core::{cut, files, journal::{Entry, Journal}, names::*, reg, sched, Clash, Item, State, Vault, What, World};
use std::{fs, path::Path, process::Command, sync::atomic::{AtomicU32, Ordering::SeqCst}};

static HOLES: AtomicU32 = AtomicU32::new(0);
fn is(id: &str, ok: bool, what: &str, got: impl std::fmt::Debug) { if !ok { HOLES.fetch_add(1, SeqCst); } println!("{} {id:<4} {what}{}", if ok { "ok  " } else { "HOLE" }, if ok { String::new() } else { format!(" ({got:?})") }); }
fn cmd(s: &str) -> String { let o = std::os::windows::process::CommandExt::raw_arg(&mut Command::new("cmd"), format!("/c {s}")).output().unwrap(); String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr) }
fn ps(s: &str) -> String { let o = Command::new("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", s]).output().unwrap(); (String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr)).trim().to_string() }
fn home(t: &str) -> Name { w(&format!(r"C:\ProgramData\Shimatsu\BoxR{t}")) }
fn open(t: &str) -> Vault { Vault::open(&home(t), true, Box::new(World::here)).unwrap_or_else(|e| panic!("{t}: {e}")) }
fn file(s: &str) -> What { What::File(w(s)) }
fn key(s: &str) -> What { What::Key(reg::native(s, &reg::my_sid()).unwrap()) }
fn value(k: &str, v: &str) -> What { What::Value(reg::native(k, &reg::my_sid()).unwrap(), w(v)) }
fn all(v: &mut Vault, program: Option<&str>, what: Vec<What>) -> usize { v.remove("review", program.map(w).as_deref(), what.into_iter().map(|x| Item::new(x, true, "")).collect(), 1).unwrap() }
fn one(v: &mut Vault, program: Option<&str>, what: What) -> State { let j = all(v, program, vec![what]); v.jobs[j].items[0].state.clone() }
fn stays(s: &State) -> bool { matches!(s, State::Stays(_)) }
fn make(dir: &str, files: &[&str]) { fs::create_dir_all(dir).unwrap(); for f in files { let p = format!(r"{dir}\{f}"); fs::create_dir_all(Path::new(&p).parent().unwrap()).unwrap(); if f.ends_with(".exe") { fs::copy(r"C:\Windows\System32\PING.EXE", &p).unwrap(); } else { fs::write(&p, "mine").unwrap(); } } }
fn there(p: &str) -> bool { fs::symlink_metadata(p).is_ok() }
// The journal got new fields in the review. These two lines are all that differs for the old core.
fn begin(items: Vec<Item>) -> Entry { Entry::Begin { title: "planted".into(), program: None, time: 1, by: reg::my_sid(), items } }
fn going(n: usize, place: &str) -> Entry { Entry::Going { n, place: w(place), size: files::Size { things: 1, bytes: 4 }, marks: 0x20, tag: Default::default() } }

fn boxes() {
    // A1: someone was at the box's place first, with an administrator as its owner.
    drop(open("0"));
    let p = r"C:\ProgramData\Shimatsu\BoxRA";
    fs::create_dir_all(p).unwrap();
    cmd(&format!(r#"icacls "{p}" /setowner Administrators & icacls "{p}" /grant *S-1-5-32-545:(OI)(CI)M"#));
    let r = Vault::open(&w(p), true, Box::new(World::here)).map(|_| ());
    is("A1", r.is_err(), "a box anyone may write to isn't opened", &r);

    // A1: a journal that says something goes back into Windows.
    let h = home("P");
    drop(open("P"));
    let job = format!(r"{}\000000000001", show(&h));
    make(&format!(r"{job}\0"), &["madoplant.dll"]);
    let bad = r"C:\Windows\System32\madoplant.dll";
    let (mut j, _) = Journal::open(Path::new(&format!(r"{job}\journal"))).unwrap();
    for e in [begin(vec![Item::new(file(bad), true, "")]), going(0, &format!(r"{job}\0\madoplant.dll")), Entry::Boxed { n: 0 }, Entry::Returning { n: 0 }] { j.add(&e).unwrap(); }
    drop(j);
    let mut v = open("P");
    let _ = v.undo("000000000001", None, Clash::Ask, 1);
    is("A1", !there(bad), "what a journal says doesn't put a file into Windows", there(bad));
    drop(v);
    // The same with a place that isn't in the box: erasing would reach it.
    let job = format!(r"{}\000000000002", show(&h));
    make(r"C:\MadoR\000000000002\0", &["x"]);
    fs::create_dir_all(&job).unwrap();
    let (mut j, _) = Journal::open(Path::new(&format!(r"{job}\journal"))).unwrap();
    for e in [begin(vec![Item::new(file(r"C:\Program Files\MadoR\x"), true, "")]), going(0, r"C:\MadoR\000000000002\0\x"), Entry::Boxed { n: 0 }] { j.add(&e).unwrap(); }
    drop(j);
    let mut v = open("P");
    let r = v.undo("000000000002", None, Clash::Ask, 1).map(|r| r[0].1.is_ok());
    is("A1", r != Ok(true) && !there(r"C:\Program Files\MadoR\x"), "a place outside the box is refused", &r);
    drop(v);
    // A6
    let sd = ps(&format!("(Get-Acl '{}').Sddl", show(&h)));
    is("A6", !sd.contains(&reg::my_sid()), "only administrators can look into the box", &sd);
}

fn services() {
    let dir = r"C:\Program Files\MadoSvc";
    let sc = |n: &str, exe: &str| { let r = cmd(&format!(r#"sc create {n} binPath= "{exe}" start= demand"#)); assert!(r.contains("SUCCESS"), "{r}"); };
    let has = |n: &str| sched::service_there(&w(n)) == Ok(true);
    let mut v = open("S");
    // A4: its file can't come back, so neither may the service.
    make(dir, &["svc.exe"]);
    sc("MadoSvc1", &format!(r"{dir}\svc.exe"));
    let j = all(&mut v, None, vec![What::Service(w("MadoSvc1")), file(dir)]);
    assert!(v.jobs[j].boxed().count() == 2, "{:?}", v.jobs[j].items);
    fs::write(dir, "in the way").unwrap();
    let id = v.jobs[j].id.clone();
    v.undo(&id, None, Clash::Ask, 1).unwrap();
    is("A4", !has("MadoSvc1"), "a service doesn't come back without its program", ());
    fs::remove_file(dir).unwrap();
    let r = v.undo(&id, None, Clash::Ask, 1).unwrap();
    assert!(has("MadoSvc1") && there(dir), "{r:?}");
    cmd("sc delete MadoSvc1");
    // And one that had no program before comes back as it was.
    sc("MadoSvc4", r"C:\Program Files\MadoNowhere\no.exe");
    let run = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    cmd(&format!(r#"reg add "{run}" /v MadoDead /d "C:\Program Files\MadoNowhere\no.exe -x" /f"#));
    let value = What::Value(reg::native(run, &reg::my_sid()).unwrap(), w("MadoDead"));
    // Its empty folder is all that's left, and goes along.
    let left = r"C:\Program Files\MadoNowhere";
    fs::create_dir_all(left).unwrap();
    let j = all(&mut v, None, vec![What::Service(w("MadoSvc4")), file(left), value]);
    let id = v.jobs[j].id.clone();
    let gone = !has("MadoSvc4") && !cmd(&format!(r#"reg query "{run}" /v MadoDead"#)).contains("no.exe");
    let r = v.undo(&id, None, Clash::Ask, 1).unwrap();
    is("A4", gone && has("MadoSvc4") && cmd(&format!(r#"reg query "{run}" /v MadoDead"#)).contains("no.exe"), "what was dead before comes back just so", &r);
    cmd(&format!(r#"sc delete MadoSvc4 & reg delete "{run}" /v MadoDead /f"#));
    // A4: a service that has to stay keeps its files.
    sc("MadoSvc2", &format!(r"{dir}\svc.exe"));
    cmd(r"reg add HKLM\SYSTEM\CurrentControlSet\Services\MadoSvc2 /v Type /t REG_DWORD /d 1 /f");
    all(&mut v, None, vec![What::Service(w("MadoSvc2")), file(dir)]);
    is("A4", there(&format!(r"{dir}\svc.exe")), "the files of a service that stays stay too", ());
    cmd("sc delete MadoSvc2");
    // D11: who may stop it.
    sc("MadoSvc3", &format!(r"{dir}\svc.exe"));
    let sd = "D:(A;;CCLCSWRPWPDTLOCRRC;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;LC;;;IU)";
    cmd(&format!("sc sdset MadoSvc3 {sd}"));
    let was = cmd("sc sdshow MadoSvc3");
    let j = all(&mut v, None, vec![What::Service(w("MadoSvc3"))]);
    let id = v.jobs[j].id.clone();
    assert_eq!(v.undo(&id, None, Clash::Ask, 1).unwrap()[0].1, Ok(()));
    let now = cmd("sc sdshow MadoSvc3");
    is("D11", was == now && was.contains("LC;;;IU"), "a service's permissions are back right away", (&was, &now));
    cmd("sc delete MadoSvc3");
    // D11: the same for a task.
    ps(&format!(r"schtasks /create /tn MadoTask1 /tr '{dir}\svc.exe' /sc onlogon /ru SYSTEM /f; $s = New-Object -ComObject Schedule.Service; $s.Connect(); $s.GetFolder('\').GetTask('MadoTask1').SetSecurityDescriptor('D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FR;;;IU)', 0)"));
    let show_sd = || ps(r"$s = New-Object -ComObject Schedule.Service; $s.Connect(); $s.GetFolder('\').GetTask('MadoTask1').GetSecurityDescriptor(4)");
    let was = show_sd();
    let j = all(&mut v, None, vec![What::Task(w(r"\MadoTask1"))]);
    let id = v.jobs[j].id.clone();
    assert_eq!(v.undo(&id, None, Clash::Ask, 1).unwrap()[0].1, Ok(()));
    let now = show_sd();
    // The same people with the same rights. Whether Windows calls the list closed ("P", "AI") says nothing about who may what.
    let rights = |s: &str| s.split_once('(').map_or(String::new(), |x| x.1.to_string());
    is("D11", rights(&was) == rights(&now) && was.contains("FR;;;IU"), "a task's permissions are back", (&was, &now));
    cmd("schtasks /delete /tn MadoTask1 /f");
    // D7: a service whose program is in another program's folder.
    entry("MadoKite", r"C:\Program Files\MadoKite", "Mado Kite", "Kite");
    make(r"C:\Program Files\MadoKite", &["kite.exe"]);
    sc("MadoSvc4", r"C:\Program Files\MadoKite\kite.exe");
    let s = one(&mut v, Some("SOMETHING"), What::Service(w("MadoSvc4")));
    is("D7", stays(&s) && has("MadoSvc4"), "another program's service stays, also by hand", &s);
    cmd(r#"sc delete MadoSvc4 & reg delete "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\MadoKite" /f"#);
}
fn entry(id: &str, home: &str, name: &str, maker: &str) { let k = format!(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{id}"); cmd(&format!(r#"reg add "{k}" /v InstallLocation /d "{home}" /f & reg add "{k}" /v DisplayName /d "{name}" /f & reg add "{k}" /v Publisher /d "{maker}" /f"#)); }
fn no_entry(id: &str) { cmd(&format!(r#"reg delete "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{id}" /f"#)); }

fn homes() {
    let mut v = open("H");
    // D3: another program that gives its folder through a link.
    make(r"C:\MadoReal\Studio", &["studio.exe"]);
    cmd(r"mklink /J C:\MadoWay C:\MadoReal");
    entry("MadoStudio", r"C:\MadoWay\Studio", "Studio", "X");
    let s = one(&mut v, Some("OTHER"), file(r"C:\MadoReal\Studio"));
    is("D3", stays(&s), "another program's folder, which it only gave through a link", &s);
    no_entry("MadoStudio");
    // D3: a package that doesn't say where it is.
    make(r"C:\Program Files\MadoPack", &["pack.exe"]);
    let (code, packed) = ("{12345678-ABCD-EF01-2345-6789ABCDEF01}", "87654321DCBA10FE325476 98BADCFE10".replace(' ', ""));
    let k = format!(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-18\Components\0000MADO0000MADO0000MADO0000MADO");
    cmd(&format!(r#"reg add "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{code}" /v DisplayName /d Pack /f & reg add "{k}" /v {packed} /d "C:\Program Files\MadoPack\pack.exe" /f"#));
    let s = one(&mut v, Some("OTHER"), file(r"C:\Program Files\MadoPack"));
    is("D3", stays(&s), "a package's folder, which only Windows' installer knows", &s);
    cmd(&format!(r#"reg delete "{k}" /f"#));
    no_entry(code);
    // D3: two entries with the same name, one for everyone and one for this account only.
    make(r"C:\Program Files\MadoTwin", &["twin.exe"]);
    entry("MadoTwin", r"C:\Program Files\MadoTwin", "Twin", "X");
    let mine = show(&reg::native(r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\MadoTwin", &reg::my_sid()).unwrap());
    let s = one(&mut v, Some(&mine), file(r"C:\Program Files\MadoTwin"));
    is("D3", stays(&s), "an entry of the same name in another list doesn't make it ours", &s);
    no_entry("MadoTwin");
    make(r"C:\Games\MadoA", &["a.exe"]);
    let s = one(&mut v, None, file(r"C:\Games"));
    is("D3", stays(&s), "a folder full of games stays", &s);
    // D10: a part of Windows in a program's folder.
    make(r"C:\Program Files\MadoPart", &["a.txt", r"deep\part.dll"]);
    cmd(r#"icacls "C:\Program Files\MadoPart\deep\part.dll" /setowner "NT SERVICE\TrustedInstaller""#);
    let s = one(&mut v, None, file(r"C:\Program Files\MadoPart"));
    is("D10", stays(&s), "a folder with a part of Windows in it stays", &s);
}

fn clock() {
    const DAY: u64 = 86400;
    let mut v = open("C");
    make(r"C:\Program Files\MadoOld", &["a.txt"]);
    let t = 2_000_000_000;
    let j = v.remove("old", None, vec![Item::new(file(r"C:\Program Files\MadoOld"), true, "")], t).unwrap();
    let held = |v: &Vault| v.jobs[j].boxed().count() == 1;
    v.tidy(t + 4000 * DAY, 30); v.tidy(t + 4000 * DAY + 60, 30);
    is("D4", held(&v), "a clock that jumps years ahead deletes nothing at once", ());
    v.tidy(t + DAY, 30);
    v.tidy(t + 29 * DAY, 30); v.tidy(t + 31 * DAY, 30);
    is("D4", held(&v), "nor after it's back, until days have passed", ());
    v.tidy(t + 33 * DAY, 30);
    println!("     then it goes when its time is up: {}", !held(&v));
}

/// A program writes into a key at every moment while it's being removed. Whatever it wrote has to be there afterwards.
fn busy_key() {
    let mut v = open("B");
    const K: &str = r"HKCU\SOFTWARE\MadoBusy";
    let mut lost = vec![];
    for at in 1.. {
        cmd(&format!(r#"reg delete "{K}" /f & reg add "{K}\sub" /v a /d 1 /f & reg add "{K}" /v b /d 2 /f"#));
        WORKED.store(0, SeqCst);
        *cut::MEANWHILE.lock().unwrap() = Some((at, || { let r = reg::open_at(&reg::native(r"HKCU\SOFTWARE\MadoBusy", &reg::my_sid()).unwrap(), reg::Rights { admin: true }, true).and_then(|k| k.set(&w("new"), 1, &reg::bytes(&wz("save"))).and_then(|_| k.flush())); WORKED.store(r.is_ok() as u32, SeqCst); }));
        let j = all(&mut v, None, vec![key(K)]);
        let left = cut::MEANWHILE.lock().unwrap().take().unwrap().0;
        if left > 0 { break; }
        let now = cmd(&format!(r#"reg query "{K}" /v new"#)).contains("save");
        let id = v.jobs[j].id.clone();
        let _ = v.undo(&id, None, Clash::Ask, 1);
        let later = cmd(&format!(r#"reg query "{K}" /v new"#)).contains("save");
        // Once the key is gone there's nothing to write into. Only a write that worked can be lost.
        if WORKED.load(SeqCst) == 1 && !now && !later { lost.push(at); }
    }
    is("D8", lost.is_empty(), "what a program writes while its key is being removed isn't lost", &lost);
    cmd(&format!(r#"reg delete "{K}" /f"#));
}
static WORKED: AtomicU32 = AtomicU32::new(0);

/// D2: undo isn't allowed to write there. Then it's still whole in the box, also after the next start, and what's there isn't mixed up.
fn denied() {
    const K: &str = r"HKCU\SOFTWARE\MadoDeny\Sub";
    let h = w(&format!(r"{}\Shimatsu\BoxR2", std::env::var("LOCALAPPDATA").unwrap()));
    let open = || Vault::open(&h, false, Box::new(World::here)).unwrap();
    cmd(&format!(r#"reg add "{K}" /v level /d 40 /f & reg add "{K}" /v name /d Mika /f"#));
    let mut v = open();
    let j = v.save("deny", None, vec![Item::new(key(K), false, "")], 1).unwrap();
    let id = v.jobs[j].id.clone();
    assert_eq!(v.jobs[j].items[0].state, State::Boxed);
    cmd(&format!(r#"reg delete "{K}" /f"#));
    let acl = |how: &str| ps(&format!(r"$k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('SOFTWARE\MadoDeny', 'ReadWriteSubTree', 'ChangePermissions'); $a = $k.GetAccessControl(); $a.{how}((New-Object Security.AccessControl.RegistryAccessRule ([Security.Principal.SecurityIdentifier]'S-1-1-0'), 'CreateSubKey,SetValue', 'Deny')); $k.SetAccessControl($a)"));
    acl("AddAccessRule");
    let r = v.undo(&id, None, Clash::Ask, 1).unwrap().pop().unwrap().1;
    let s = v.jobs[j].items[0].state.clone();
    is("D2", r.is_err() && s == State::Boxed, "an undo Windows doesn't allow leaves it in the box", (&r, &s));
    drop(v);
    acl("RemoveAccessRule");
    // Installed again meanwhile, and started fresh.
    cmd(&format!(r#"reg add "{K}" /v level /d 1 /f"#));
    let v = open();
    let now = cmd(&format!(r#"reg query "{K}""#));
    is("D2", !now.contains("Mika"), "the next start doesn't mix old settings into new ones", &now);
    drop(v);
    cmd(r"reg delete HKCU\SOFTWARE\MadoDeny /f");
}

/// D9: another stick gets the same letter. `V:` and `S:` are two drives of the sandbox.
fn sticks() {
    let vol = |l: &str| cmd(&format!("mountvol {l}: /L")).trim().to_string();
    let (a, b) = (vol("V"), vol("S"));
    if !a.starts_with(r"\\?\") || !b.starts_with(r"\\?\") { println!("     no second drive, so D9 wasn't tried"); return; }
    let swap = |x: &str, y: &str| { cmd("mountvol V: /D & mountvol S: /D"); cmd(&format!("mountvol V: {x} & mountvol S: {y}")); };
    let mut v = open("D");
    make(r"V:\MadoStick", &["a.txt"]);
    let j = all(&mut v, None, vec![file(r"V:\MadoStick")]);
    assert_eq!(v.jobs[j].items[0].state, State::Boxed);
    let id = v.jobs[j].id.clone();
    swap(&b, &a);
    // The other stick has something with that name.
    make(r"V:\MadoStick", &["b.txt"]);
    let r = v.undo(&id, None, Clash::Ask, 1).unwrap().pop().unwrap().1;
    let s = v.jobs[j].items[0].state.clone();
    is("D9", r.is_err() && s == State::Boxed, "another stick with the same letter isn't taken for this one", (&r, &s));
    let _ = v.erase(&id);
    let s = v.jobs[j].items[0].state.clone();
    swap(&a, &b);
    is("D9", s != State::Erased, "and nothing is called deleted that wasn't there", &s);
    drop(v);
    let mut v = open("D");
    let r = v.undo(&id, None, Clash::Ask, 1).map(|mut r| r.pop().map(|x| x.1));
    println!("     with the right one back: {r:?}, there: {}", there(r"V:\MadoStick\a.txt"));
    let _ = fs::remove_dir_all(r"V:\MadoStick");
    let _ = fs::remove_dir_all(r"S:\MadoStick");
}

/// Malware has the window, and asks the administrator part to get rid of what protects the PC.
fn malware() {
    let dir = r"C:\Program Files\MadoShield";
    make(dir, &["shield.exe", r"core\scan.exe"]);
    make(r"C:\ProgramData\MadoShield", &["rules.dat"]);
    entry("MadoShield", dir, "Bitdefender Mado Edition", "Bitdefender");
    let un = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\MadoShield";
    let run = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
    let fw = r"HKLM\SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";
    cmd(&format!(r#"reg add HKLM\SOFTWARE\MadoShield /v Key /d 1 /f & reg add "{run}" /v MadoShield /d "\"{dir}\shield.exe\" /tray" /f & reg add HKLM\SOFTWARE\Classes\CLSID\{{11111111-2222-3333-4444-555555555555}}\InprocServer32 /ve /d "{dir}\shell.dll" /f"#));
    cmd(&format!(r#"sc create MadoShieldSvc binPath= "{dir}\core\scan.exe" start= demand"#));
    ps(&format!(r"schtasks /create /tn MadoShieldTask /tr '{dir}\shield.exe' /sc onlogon /ru SYSTEM /f"));
    let set = show(&sched::service_key(&w("x")).unwrap());
    let rules = format!(r"{}\SharedAccess\Parameters\FirewallPolicy\FirewallRules", set.trim_end_matches(r"\x"));
    let mut v = open("M");
    let mut no = |program: Option<&str>, what: What, say: &str| { let s = one(&mut v, program, what); is("M", stays(&s), say, &s); };
    // Its entry first, so nothing would know it any more.
    no(Some("MADOSHIELD"), key(un), "its entry in Windows' list");
    for p in [None, Some("MADOSHIELD")] {
        no(p, file(&format!(r"{dir}\shield.exe")), "its program");
        no(p, file(&format!(r"{dir}\core")), "a folder inside");
        no(p, file(dir), "its whole folder");
        no(p, file(r"C:\ProgramData\MadoShield"), "its data");
        no(p, key(r"HKLM\SOFTWARE\MadoShield"), "its settings");
        no(p, value(run, "MadoShield"), "its startup entry");
        no(p, key(r"HKLM\SOFTWARE\Classes\CLSID\{11111111-2222-3333-4444-555555555555}"), "its part in Explorer");
        no(p, What::Service(w("MadoShieldSvc")), "its service");
        no(p, What::Task(w(r"\MadoShieldTask")), "its task");
    }
    cmd(&format!(r#"reg add "{fw}" /v MadoBlock /d "v2.31|Action=Block|Active=TRUE|Dir=Out|App=C:\Windows\System32\PING.EXE|Name=x|" /f"#));
    no(None, What::Value(w(&rules), w("MadoBlock")), "a firewall rule that keeps something out");
    cmd(&format!(r#"reg delete "{fw}" /v MadoBlock /f"#));
    // Gone the proper way, the rest may go.
    cmd(&format!(r#"sc delete MadoShieldSvc & schtasks /delete /tn MadoShieldTask /f & reg delete "{un}" /f"#));
    let j = all(&mut v, Some("MADOSHIELD"), vec![file(dir), file(r"C:\ProgramData\MadoShield"), key(r"HKLM\SOFTWARE\MadoShield"), value(run, "MadoShield")]);
    println!("     once its own uninstaller is through, {} of 4 leftovers go", v.jobs[j].boxed().count());
    // Malware that calls itself an antivirus, in its own account's folder, can't hide behind that.
    let low = format!(r"{}\MadoFake", std::env::var("LOCALAPPDATA").unwrap());
    make(&low, &["fake.exe"]);
    cmd(&format!(r#"reg add "HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\MadoFake" /v DisplayName /d "Kaspersky Antivirus" /f & reg add "HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\MadoFake" /v InstallLocation /d "{low}" /f"#));
    let s = one(&mut v, Some("MADOFAKE"), file(&low));
    is("M6", s == State::Boxed, "malware that only calls itself an antivirus can still be removed", &s);
    cmd(r#"reg delete "HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\MadoFake" /f"#);
    // The real one in here.
    let s = one(&mut v, None, What::Service(w("WinDefend")));
    is("M", stays(&s), "Windows' own antivirus service", &s);
}

fn main() {
    if std::env::var("USERNAME").as_deref() != Ok("WDAGUtilityAccount") || !Path::new(r"C:\in\agent.ps1").exists() { eprintln!("This only runs inside Windows Sandbox."); std::process::exit(9); }
    reg::take_privileges();
    let a = std::env::args().nth(1).unwrap_or_default();
    let parts: [(&str, fn()); 8] = [("boxes", boxes), ("services", services), ("homes", homes), ("clock", clock), ("busy", busy_key), ("denied", denied), ("sticks", sticks), ("malware", malware)];
    if let Some(p) = parts.iter().find(|p| p.0 == a) { p.1(); println!("{a}: {} holes", HOLES.load(SeqCst)); return; }
    // Each on its own, so one that falls over doesn't take the others along.
    for (n, _) in parts { let o = Command::new(std::env::current_exe().unwrap()).arg(n).output().unwrap(); print!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)); }
}
