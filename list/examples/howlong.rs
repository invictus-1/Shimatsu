// SPDX-License-Identifier: GPL-3.0-only

//! How long does getting ready take on this PC? Only reads. Says numbers, no names.
use shimatsu_core::World;
use shimatsu_list::{find::{self, Scan, Who}, From};
use std::time::Instant;
fn main() {
    let a = Instant::now();
    let t = World::here().unwrap();
    println!("the rules            {:?}", a.elapsed());
    for round in 1..=2 {
        println!("round {round}");
        let a = Instant::now(); let c = shimatsu_list::classic::list(&t); println!("  classic list       {:?} {}", a.elapsed(), c.len());
        let a = Instant::now(); let s = shimatsu_list::store::list(); println!("  store list         {:?} {}", a.elapsed(), s.len());
        let a = Instant::now(); let mut l = shimatsu_list::all(&t); println!("  everything         {:?} {}", a.elapsed(), l.len());
        l.retain(|p| !matches!(p.from, From::Store(..)) || p.home.is_some());
        let a = Instant::now(); let o: Vec<Who> = l.iter().map(Who::light).collect(); println!("  the others         {:?}", a.elapsed());
        let a = Instant::now(); let s = Scan::new(&t); println!("  scan               {:?}: dirs {} keys {} refs {} open-with {} links {} tasks {} services {}", a.elapsed(), s.dirs.len(), s.keys.len(), s.refs.len(), s.open_with.len(), s.links.len(), s.tasks.len(), s.services.len());
        let a = Instant::now(); let k = find::scan::tasks(); println!("    tasks alone      {:?} {}", a.elapsed(), k.len());
        let mut ms: Vec<u128> = vec![];
        for p in l.iter().filter(|p| p.home.is_some()).step_by(12) {
            let w = Who::of(p);
            let a = Instant::now(); let _ = find::find(&w, &o, &s, &t); ms.push(a.elapsed().as_millis());
        }
        ms.sort();
        println!("  find, {} programs  middle {} ms, worst {} ms", ms.len(), ms[ms.len() / 2], ms[ms.len() - 1]);
    }
}
