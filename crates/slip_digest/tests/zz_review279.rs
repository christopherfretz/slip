//! Review of WP-279 (independent reviewer): `dependent_libraries` shapes,
//! side A only. Prints, per shape, whether `<order>` is refused with
//! `unsupported Ast/dependent_libraries`, or the side's error.

mod common;

use common::{Digested, Side, digest_side};

fn flagged(d: &Digested) -> Vec<(String, Option<slip_digest::Cause>)> {
    let mut out: Vec<_> = d
        .units
        .values()
        .flatten()
        .filter(|u| u.flags & 1 != 0)
        .map(|u| (u.name.clone(), u.cause))
        .collect();
    out.sort();
    out
}

#[test]
fn zz_review279_shapes() {
    let root = common::manifest().join("tests").join("zz_review279");
    let mut names: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    let mut lines = Vec::new();
    for n in names {
        let dir = root.join(&n);
        let r = std::panic::catch_unwind(|| digest_side(&dir, Side::A));
        let line = match r {
            Ok(Ok(d)) => format!("{n} | ok | {:?}", flagged(&d)),
            Ok(Err(e)) => format!("{n} | ERR | {}", e.lines().take(3).collect::<Vec<_>>().join(" / ")),
            Err(_) => format!("{n} | PANIC"),
        };
        lines.push(line);
    }
    eprintln!("ZZ279\n{}", lines.join("\n"));
}
