//! review-265r2 probes (not for landing as is): clause 2 of `metered` reads
//! the crate root from `[lib]` + `path` only. Cargo reads the same key from
//! a quoted table header, an inline table and a dotted key; each moves the
//! crate root of a kernel's crate away from `src/lib.rs`, so the pinned,
//! mounted kernel need not be compiled at all (mutants ROOT-quoted,
//! ROOT-inline, ROOT-dotted: `cargo check -p slip_digest` compiles
//! `src/zz_lib.rs`). The permanent form: each spelling reports
//! "the kernel's crate root is `src/lib.rs`".

mod common;

use common::Fixture;

fn metered_lines(f: &Fixture) -> Vec<String> {
    xtask::lint::run(f.root())
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .filter(|l| l.contains(": metered: "))
        .collect()
}

#[test]
fn zz_review265r2_crate_root_spellings_evade_clause_2() {
    let tail = "[dependencies]\nslip_kiln = { workspace = true }\n";
    let cases = [
        ("control-lib-table", format!("[package]\nname = \"slip_digest\"\n\n[lib]\npath = \"src/other.rs\"\n\n{tail}"), 1),
        ("quoted-header", format!("[package]\nname = \"slip_digest\"\n\n[\"lib\"]\npath = \"src/other.rs\"\n\n{tail}"), 0),
        ("inline-table", format!("lib = {{ path = \"src/other.rs\" }}\n\n[package]\nname = \"slip_digest\"\n\n{tail}"), 0),
        ("dotted-key", format!("lib.path = \"src/other.rs\"\n\n[package]\nname = \"slip_digest\"\n\n{tail}"), 0),
    ];
    let mut report = Vec::new();
    for (tag, manifest, want) in cases {
        let f = Fixture::new(&format!("zz-r2-root-{tag}"));
        f.write("crates/slip_digest/Cargo.toml", &manifest);
        let got = metered_lines(&f);
        eprintln!("zz {tag}: {} metered violation(s): {got:?}", got.len());
        report.push((tag, got.len(), want));
    }
    for (tag, got, want) in report {
        assert_eq!(got, want, "{tag}");
    }
}
