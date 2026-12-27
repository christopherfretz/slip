// The real refill beside clients that open, take, return, close and repeat. Private fifo in the working directory.
// churn run <clients> <hold us> <away us> <tokens> <tries> | churn alone <tries>
use slip_exec::jobserver::refill;
use std::{collections::BTreeMap, fs, fs::OpenOptions, io::{Read, Write}, path::{Path, PathBuf}, process::Command, time::{Duration, Instant}};
fn rnd(x: &mut u64) -> f64 { *x ^= *x << 13; *x ^= *x >> 7; *x ^= *x << 17; 0.5 + (*x % 1000) as f64 / 1000. }
fn nap(us: u64, x: &mut u64) { if us > 0 { std::thread::sleep(Duration::from_micros((us as f64 * rnd(x)) as u64)) } }
fn client(fifo: &Path, hold: u64, away: u64) {
    let mut x = 0x9E3779B97F4A7C15 ^ u64::from(std::process::id()); let stop = fifo.with_extension("stop");
    while !stop.exists() {
        let mut f = OpenOptions::new().read(true).write(true).open(fifo).unwrap(); let mut b = [0]; f.read_exact(&mut b).unwrap();
        nap(hold, &mut x); f.write_all(&b).unwrap(); drop(f); nap(away, &mut x);
    }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect(); let n = |i: usize| a[i].parse::<u64>().unwrap();
    if a[0] == "client" { return client(Path::new(&a[1]), n(2), n(3)) }
    let alone = a[0] == "alone"; let me = std::process::id();
    let fifo: PathBuf = std::env::current_dir().unwrap().join(format!("churn-{me}.fifo")); let stop = fifo.with_extension("stop");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut hold = OpenOptions::new().read(true).write(true).open(&fifo).unwrap();
    let (clients, tok, tries) = if alone { (0, 3, n(1)) } else { (n(1), n(4) as usize, n(5)) };
    hold.write_all(&vec![b'+'; tok]).unwrap();
    let mut cs: Vec<_> = (0..clients).map(|_| Command::new(std::env::current_exe().unwrap()).args(["client".as_ref(), fifo.as_os_str(), a[2].as_ref(), a[3].as_ref()]).spawn().unwrap()).collect();
    std::thread::sleep(Duration::from_millis(50));
    let (mut went, mut wrong, mut why, t) = (0u64, 0u64, BTreeMap::<String, u64>::new(), Instant::now()); let mut times = vec![];
    for _ in 0..tries {
        let t = Instant::now();
        match refill(&fifo, tok, Some(me)) {
            // No client ever loses a token: adding one is wrong.
            Ok(r) => { went += 1; if r.added > 0 { wrong += 1; hold.read_exact(&mut vec![0; r.added]).unwrap() } }
            Err(e) => { let e = e.to_string(); let w = ["have the fifo open", "opened the fifo during", "keep starting"].iter().find(|w| e.contains(**w)).map_or(e.clone(), |w| (*w).to_owned()); *why.entry(w).or_default() += 1 }
        }
        times.push(t.elapsed().as_micros());
    }
    fs::write(&stop, "").unwrap(); for c in &mut cs { assert!(c.wait().unwrap().success()) }
    times.sort(); let left = slip_exec::jobserver::status(&fifo).unwrap();
    println!("{}: tries {tries}, went ahead {went}, WRONG {wrong}, refused {why:?}, tokens at the end {left} of {tok}, a try takes median {} us worst {} us, {:.0} s", a.join(" "), times[times.len() / 2], times[times.len() - 1], t.elapsed().as_secs_f64());
    fs::remove_file(&fifo).unwrap(); fs::remove_file(&stop).unwrap();
}
