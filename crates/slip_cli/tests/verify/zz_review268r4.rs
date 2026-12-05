//! zz review-268r4 probes (not for merge): dump every evidence shape's
//! sources, and replay Slip's verdict for every shape against the TSV.

use super::*;

fn rows() -> Vec<(String, String)> {
    // (key, slip letter) for every evidence row x target.
    let mut out = Vec::new();
    for line in EVIDENCE.lines() {
        if line.starts_with('#') || line.starts_with("shape\t") {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        for (i, t) in TARGETS.iter().enumerate() {
            out.push((format!("{}-{t}", cols[0]), cols[2][i..=i].to_owned()));
        }
    }
    out
}

#[test]
#[ignore = "zz review probe"]
fn zz_r4_dump_sources() {
    let root = std::path::PathBuf::from("/build/slip-helper/zz-review-268r4/shapes");
    let rows = rows();
    for (key, _) in &rows {
        let shape = Shape::parse(key);
        let d = root.join(key);
        std::fs::create_dir_all(d.join("pre")).unwrap();
        std::fs::create_dir_all(d.join("post")).unwrap();
        std::fs::write(d.join("pre/m.cpp"), shape.source("legacy", false)).unwrap();
        std::fs::write(d.join("post/m.cpp"), shape.source("acme", true)).unwrap();
        std::fs::write(d.join("flags"), format!("--target={}\n", shape.triple())).unwrap();
    }
    println!("dumped {}", rows.len());
}

#[test]
#[ignore = "zz review probe"]
fn zz_r4_slip_column() {
    let rows = rows();
    let results = std::sync::Mutex::new(Vec::new());
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((key, want)) = rows.get(i) else { break };
                    let shape = Shape::parse(key);
                    let (out, report) = shape.verify();
                    let verdict = str_at(&report, "verdict").to_owned();
                    let got = if verdict == "verified" { "V" } else { "N" };
                    let g = groups(&report);
                    results.lock().unwrap().push(format!(
                        "{key}\t{got}\t{want}\t{}\t{:?}\t{g:?}",
                        if got == want { "ok" } else { "MISMATCH" },
                        out.code()
                    ));
                }
            });
        }
    });
    let mut r = results.into_inner().unwrap();
    r.sort();
    std::fs::write("/build/slip-helper/zz-review-268r4/slip-column.tsv", r.join("\n") + "\n").unwrap();
    let bad: Vec<_> = r.iter().filter(|l| l.contains("MISMATCH")).collect();
    println!("{} rows, {} mismatches", r.len(), bad.len());
    for b in &bad {
        println!("{b}");
    }
}
