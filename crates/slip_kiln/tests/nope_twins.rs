//! Design 231r class C2 (`docs/design/notes/231r-head-coverage.md` §2.1,
//! §9): the "Nope twin" of every head-coverage fixture. The twin replaces
//! the probed member `::X` with `::Nope`, which nothing declares; clang 19
//! rejects it, or SFINAE falls to another candidate. Where Kiln's verdict
//! differs, Kiln never substituted the construct, so no written-reference
//! row and no miss can exist for it: the digest's records are silent and
//! only this test sees the gap. Each divergence names the Kiln request
//! that closes it; when Kiln fixes one, its line here fails and flips.
//!
//! The fixtures are the digest's (`slip_digest/tests/common/
//! head231r_cases.rs`); the clang half of each verdict is checked by
//! `docs/design/notes/231r-cxx/fr1/fr1.py` (`fr1/results.txt`). The second
//! test is the position sweep of `k7sweep.py`: one instantiation-dependent
//! construct in 48 head positions, against `k7-results.txt`.

#[path = "../../slip_digest/tests/common/head231r_cases.rs"]
mod cases;

use cases::{
    ALIAS_CONTROLS, ALIAS_CTAD, ALIAS_CTAD_SITES, ALIAS_DEFAULT, ALIAS_DEFAULT_CONTROLS, Case,
    FRAMES, HEAD, K7, K7_CONTROLS, K7_PARTIAL, MISSES, Nope, PARTIAL,
};
use slip_kiln::snippet::{Extra, Snippet, parse_with};

/// Kiln's error count on `main` (after `#include "head.h"`) with `files`.
fn kiln_errors(main: &str, files: &[(&str, &str)], std: &str) -> (u32, String) {
    let mut all: Vec<(&str, &str)> = vec![("head.h", HEAD), ("main.cpp", main)];
    all.extend_from_slice(files);
    let snippet = Snippet { files: &all, main: "main.cpp", include: &[""], std };
    parse_with(&snippet, &Extra::default(), |p| (p.errors, p.diagnostics.clone()))
        .expect("the front end runs")
}

fn twin(c: &Case<'_>) -> (u32, String) {
    let main = format!("#include \"head.h\"\n{}", c.body.replace("::X", "::Nope"));
    let files: Vec<(String, String)> =
        c.files.iter().map(|(p, t)| ((*p).to_owned(), t.replace("::X", "::Nope"))).collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    kiln_errors(&main, &files, c.std)
}

/// Every fixture's twin: Kiln rejects where clang does, except the
/// divergences each case names (`KilnAccepts`: Kiln WP-4189 for alias
/// CTAD, WP-4191 for K7, WP-4210 for K7 in a partial specialisation's
/// head).
#[test]
fn every_fixture_twin_matches_clang_or_names_its_request() {
    let all = MISSES
        .iter()
        .chain(ALIAS_CTAD)
        .chain(ALIAS_CTAD_SITES)
        .chain(ALIAS_CONTROLS)
        .chain(K7)
        .chain(K7_CONTROLS)
        .chain(K7_PARTIAL)
        .chain(PARTIAL)
        .chain(FRAMES)
        .chain(ALIAS_DEFAULT_CONTROLS);
    let mut wrong = Vec::new();
    let mut n = 0;
    for c in all {
        let (errors, diags) = twin(c);
        let kiln_rejects = errors > 0;
        let want = match c.nope {
            Nope::Rejects | Nope::KilnRejects(_) => true,
            Nope::Accepts | Nope::KilnAccepts(_) => false,
        };
        if kiln_rejects != want {
            wrong.push(format!("{} ({:?}): Kiln {errors} errors\n{diags}", c.name, c.nope));
        }
        n += 1;
    }
    assert!(wrong.is_empty(), "twin verdicts changed (flip the case and its pin):\n{wrong:#?}");
    assert!(n >= 70, "{n} fixtures");
}

/// Fix round 3 (re-check d, F1): the twins of [`ALIAS_DEFAULT`] (K7
/// through an alias template's dependent default; d16, d26, d27, d28,
/// d31). clang 19 rejects each, and so does Kiln `d3d1d6964`; Kiln
/// `89a60edbe` (this branch's pin) accepts them. Ignored until WP-270's
/// pin move, which un-ignores it.
#[test]
#[ignore = "needs Kiln d3d1d6964 (WP-270 pin)"]
fn alias_default_twins_rejected() {
    let mut wrong = Vec::new();
    for c in ALIAS_DEFAULT {
        assert_eq!(c.nope, Nope::Rejects, "{}", c.name);
        let (errors, diags) = twin(c);
        if errors == 0 {
            wrong.push(format!("{}: Kiln accepts the twin\n{diags}", c.name));
        }
    }
    assert!(wrong.is_empty(), "Kiln accepts twins clang rejects:\n{wrong:#?}");
}

/// The images themselves parse without error in Kiln (the twin's
/// verdict is meaningful only beside a well-formed original).
#[test]
fn every_fixture_parses() {
    let all = MISSES
        .iter()
        .chain(ALIAS_CTAD)
        .chain(ALIAS_CTAD_SITES)
        .chain(ALIAS_CONTROLS)
        .chain(K7)
        .chain(K7_CONTROLS)
        .chain(K7_PARTIAL)
        .chain(PARTIAL)
        .chain(FRAMES)
        .chain(ALIAS_DEFAULT)
        .chain(ALIAS_DEFAULT_CONTROLS);
    for c in all {
        let main = format!("#include \"head.h\"\n{}", c.body);
        let (errors, diags) = kiln_errors(&main, c.files, c.std);
        assert_eq!(errors, 0, "{}: {diags}", c.name);
    }
}

/// The position sweep (`k7sweep.py`): `void_t<typename T::Nope>` in 48
/// head positions. Kiln's verdict on each equals `k7-results.txt`'s; the
/// 12 divergences are Kiln WP-4191 (KR-D: ten positions never
/// substituted, and `alignas_member`, `base_arg` rejected where clang
/// accepts).
#[test]
fn k7_position_sweep() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/notes/231r-cxx");
    let results = std::fs::read_to_string(format!("{dir}/k7-results.txt")).expect("results");
    let mut wrong = Vec::new();
    let mut diverging = 0;
    let mut n = 0;
    for line in results.lines().filter(|l| l.contains("clang=")) {
        let mut words = line.split_whitespace();
        let name = words.next().expect("a name");
        let clang = words.next().expect("clang's verdict");
        let kiln = words.next().expect("Kiln's verdict");
        let text = std::fs::read_to_string(format!("{dir}/k7/{name}.cpp")).expect("the sweep file");
        let body = text.strip_prefix("#include \"../head.h\"\n").expect("the sweep's include");
        let main = format!("#include \"head.h\"\n{body}");
        let (errors, diags) = kiln_errors(&main, &[], "c++20");
        let got = if errors > 0 { "kiln=rejects" } else { "kiln=accepts" };
        if got != kiln {
            wrong.push(format!("{name}: {got}, recorded {kiln}\n{diags}"));
        }
        if (clang == "clang=rejects") != (kiln == "kiln=rejects") {
            diverging += 1;
        }
        n += 1;
    }
    assert!(
        wrong.is_empty(),
        "the sweep changed (update k7-results.txt and the pins):\n{wrong:#?}"
    );
    assert_eq!((n, diverging), (48, 12), "positions and divergences (Kiln WP-4191)");
}
