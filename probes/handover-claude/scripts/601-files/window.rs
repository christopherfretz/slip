// how long the check takes: listing /proc until nothing is new, a stat of every open file. argv1: a file nobody has open; argv2: rounds
use std::{collections::HashSet, fs, os::unix::fs::MetadataExt, time::Instant};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m = fs::metadata(&a[1]).unwrap(); let key = (m.dev(), m.ino());
    let mut v = vec![]; let (mut procs, mut files, mut hit, mut lists) = (0, 0, 0, 0);
    for _ in 0..a[2].parse::<usize>().unwrap() {
        let t = Instant::now(); let mut looked = HashSet::new(); files = 0;
        loop {
            lists += 1;
            let new: Vec<u32> = fs::read_dir("/proc").unwrap().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).filter(|p| !looked.contains(p)).collect();
            if new.is_empty() { break }
            for p in new { looked.insert(p); if let Ok(d) = fs::read_dir(format!("/proc/{p}/fd")) { for f in d.flatten() { files += 1;
                if fs::metadata(f.path()).is_ok_and(|m| (m.dev(), m.ino()) == key) { hit += 1 } } } }
        }
        procs = looked.len(); v.push(t.elapsed().as_micros());
    }
    v.sort(); println!("{procs} processes, {files} open files, listings per check {:.2}, hits {hit}: median {} us, 99% {} us, worst {} us", lists as f64 / v.len() as f64, v[v.len()/2], v[v.len()*99/100], v[v.len()-1]);
}
