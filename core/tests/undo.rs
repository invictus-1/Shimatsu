// SPDX-License-Identifier: GPL-3.0-only

//! "Put the newer one into the box": whatever fails, one of the two stays in its place. In a made-up folder.
use shimatsu_core::{names::{show, w}, vault::{Clash, Vault}, Item, No, State, What, World};
use std::{cell::{Cell, RefCell}, fs, os::windows::fs::OpenOptionsExt, path::{Path, PathBuf}, rc::Rc};

struct Room(PathBuf);
impl Room {
    fn new(n: &str) -> Room {
        let p = std::env::current_exe().unwrap().parent().unwrap().join(format!("made-up-undo-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(p.join("Lantern")).unwrap();
        Room(p)
    }
}
impl Drop for Room { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
/// What happens when Shimatsu looks at the PC for the n-th time.
type Then = Rc<dyn Fn(u32) -> Result<(), No>>;
fn vault(home: &Path, then: Rc<RefCell<Then>>, looks: Rc<Cell<u32>>) -> Vault {
    Vault::open(&w(&home.to_string_lossy()), false, Box::new(move || { looks.set(looks.get() + 1); let f = then.borrow().clone(); f(looks.get())?; Ok(World::usual("Q:", "Mika", "S-1-5-21-1-2-3-1001")) })).unwrap()
}
fn read(p: &Path) -> String { fs::read_to_string(p).unwrap_or_else(|_| "nothing".into()) }

/// Two files in the box, and newer ones in their places.
fn case(n: &str) -> (Room, Vault, String, [PathBuf; 2], Rc<RefCell<Then>>, Rc<Cell<u32>>) {
    let r = Room::new(n);
    let files = ["a.ini", "b.ini"].map(|f| r.0.join("Lantern").join(f));
    for f in &files { fs::write(f, "old").unwrap(); }
    let then: Rc<RefCell<Then>> = Rc::new(RefCell::new(Rc::new(|_| Ok(()))));
    let looks = Rc::new(Cell::new(0));
    let mut v = vault(&r.0.join("Box"), then.clone(), looks.clone());
    let items = files.iter().map(|f| Item::new(What::File(w(&f.to_string_lossy())), true, "made up")).collect();
    let j = v.remove("Lantern", None, items, 1000).unwrap();
    assert!(v.jobs[j].items.iter().all(|i| i.state == State::Boxed), "{:?}", v.jobs[j].items);
    let id = v.jobs[j].id.clone();
    for f in &files { fs::write(f, "new").unwrap(); }
    looks.set(0);
    (r, v, id, files, then, looks)
}
#[test]
fn the_newer_one_comes_back_if_the_old_one_can_not() {
    let (_r, mut v, id, files, then, _) = case("held");
    let old = PathBuf::from(show(&v.jobs[0].items[1].place));
    let held: Rc<RefCell<Option<fs::File>>> = Default::default();
    let h = held.clone();
    // Once the newer one is about to go into the box, something opens the old one there and lets nobody else at it.
    *then.borrow_mut() = Rc::new(move |n| { if n == 2 { *h.borrow_mut() = Some(fs::OpenOptions::new().read(true).share_mode(0).open(&old).unwrap()); } Ok(()) });
    let out = v.undo(&id, Some(&[1]), Clash::Swap, 2000).unwrap();
    assert!(out.len() == 1 && out[0].1.is_err(), "{out:?}");
    assert_eq!(read(&files[1]), "new", "one of the two is in its place");
    held.borrow_mut().take();
    let out = v.undo(&id, None, Clash::Swap, 3000).unwrap();
    assert!(out.iter().all(|r| r.1.is_ok()), "{out:?}");
    assert_eq!(files.each_ref().map(|f| read(f)), ["old", "old"], "and later it all works");
}
#[test]
fn trouble_with_one_thing_does_not_end_the_whole_undo() {
    let (_r, mut v, id, files, then, _) = case("one");
    // Shimatsu can't look at the PC just as the first of the two is to make way.
    *then.borrow_mut() = Rc::new(|n| if n == 2 { Err(No::Denied) } else { Ok(()) });
    let out = v.undo(&id, None, Clash::Swap, 2000).unwrap();
    assert_eq!(out.len(), 2, "each is reported: {out:?}");
    assert_eq!(out.iter().filter(|r| r.1.is_ok()).count(), 1, "{out:?}");
    let mut now = files.each_ref().map(|f| read(f));
    now.sort();
    assert_eq!(now, ["new", "old"]);
}
