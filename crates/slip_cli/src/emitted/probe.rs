//! PROBE: every reason that the pass-free compile gives, from dumped texts.

use std::fs;
use std::path::PathBuf;

use slip_model::keys::KeyKind;

use super::compare::{compare, probe};
use super::judge::demangle;
use super::names::{Entity, Moved};
use super::tests::filter;

#[test]
#[ignore = "a probe"]
fn table() {
    let dir = PathBuf::from(std::env::var_os("SLIP_PROBE_SECOND").unwrap());
    let mut dirs: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    dirs.sort();
    let filter = filter();
    for dir in dirs {
        let read = |name: &str| fs::read_to_string(dir.join(name));
        let Ok(entities) = read("entities") else { continue };
        let entities = entities.lines().filter_map(|line| {
            let f: Vec<&str> = line.split('\u{1}').collect();
            let [kind, path, display, moved] = f[..] else { return None };
            let kind = KeyKind::from_code(kind.parse().ok()?)?;
            Some(Entity { kind, path, display, moved: moved == "true" })
        });
        let moved = Moved::new("clang", "llvm", entities);
        println!("## {}", dir.file_name().unwrap().to_string_lossy());
        for (what, a, b) in
            [("optimised", "source.s", "image.s"), ("plain", "plain-source.s", "plain-image.s")]
        {
            let (Ok(a), Ok(b)) = (read(a), read(b)) else {
                println!("{what}: no compile");
                continue;
            };
            let verdict = compare(&a, &b, &moved, |names| demangle(&filter, names));
            println!("{what}: verdict {:?}", verdict.map(|c| c.verdict));
            let (n, holders, rows) = probe(&a, &b, &moved, |names| demangle(&filter, names));
            println!("{what}: {n} entities, {} with a changed text, {} reasons", holders.len(), rows.len());
            for h in &holders {
                println!("  TEXT\t{h}");
            }
            for r in &rows {
                println!("  ROW\t{}\ttext={}\treferred={}\t{}\t{}", r.reason, r.text, r.referred, r.function, r.detail);
            }
        }
    }
}
