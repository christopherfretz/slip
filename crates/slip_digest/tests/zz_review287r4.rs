//! Review 287 r4 probe: dump every crossed cell (name, outcome, body).
#[path = "head_coverage/k7-partial/cross.rs"]
#[allow(dead_code)]
mod cross;

#[test]
fn zz_review287r4_dump_cells() {
    use std::fmt::Write as _;
    let mut out = String::new();
    for (name, body, outcome) in cross::cells() {
        writeln!(out, "=== {name} {outcome:?}\n{body}").unwrap();
    }
    let path = std::env::var("ZZ_DUMP").expect("ZZ_DUMP");
    std::fs::write(path, out).unwrap();
}
