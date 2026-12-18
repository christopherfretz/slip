//! Review probe: a unit whose preprocessing stopped early (a fatal missing
//! include) reaches Slip as Kiln's `NoRecord` on the placement path and as
//! an `Unknown` external-macro neutrality verdict, never as an admitted
//! position or a neutral macro. Control: the same unit without the fatal
//! include is admitted.

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
mod common;

use slip_kiln::ParseOptions;
use slip_kiln::openings::{PlacementReason, PlacementRefusal};
use slip_kiln::tree::Tree;
use slip_model::Phase;

const HEAD: &[u8] = b"#define LEGACY_M 1\nnamespace legacy {\nint m1();\n}\n";

/// Parses `a.cpp` = `HEAD` + `tail` with the record on; returns the error
/// count, the placement answer at the end of `HEAD` (file scope, after
/// the namespace) and the neutrality verdict of `LEGACY_M`.
fn probe(tag: &str, tail: &[u8]) -> (u64, Result<(), PlacementRefusal>, String) {
    let parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let mut src = HEAD.to_vec();
    src.extend_from_slice(tail);
    let tree = Tree::new(&parent, &format!("zz-se-{tag}"), &[("a.cpp", &src)]).unwrap();
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let (shard, r) = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |unit| {
        let f = unit.main_file().unwrap();
        let at = u32::try_from(HEAD.len()).unwrap();
        let placed = unit.placement_admissible(f, at).map(|_| ());
        let neutral = format!("{:?}", unit.external_macro_neutrality_with_a6("LEGACY_M").verdict);
        (placed, neutral)
    })
    .unwrap();
    let (placed, neutral) = r.unwrap();
    eprintln!("{tag}: errors={} placed={placed:?} neutral={neutral}", shard.outcome.errors);
    (shard.outcome.errors, placed, neutral)
}

#[test]
fn zz_stopped_early_is_no_record() {
    let (errors, placed, neutral) =
        probe("fatal", b"#include \"zz_missing_header.h\"\nnamespace legacy { int m2(); }\n");
    assert!(errors > 0, "the missing include must be an error");
    assert_eq!(placed, Err(PlacementRefusal::Kiln(PlacementReason::NoRecord)));
    assert!(neutral.starts_with("Unknown("), "{neutral}");
}

#[test]
fn zz_stopped_early_control_is_admitted() {
    let (errors, placed, neutral) = probe("control", b"namespace legacy { int m2(); }\n");
    assert_eq!(errors, 0);
    assert_eq!(placed, Ok(()));
    assert!(!neutral.starts_with("Unknown("), "{neutral}");
}
