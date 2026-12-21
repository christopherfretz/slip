//! Review probes for WP-507 (ladder ownership gate).
use super::*;

const LADDERS: &[&str] = &["--site-ladders", "--judge-rounds", "4"];

fn sides(summary: &Value) -> (usize, usize) {
    let s = summary.get("sides").unwrap();
    (rows(s, "movers").len(), rows(s, "stayers").len())
}

// A template with a different signature is a different entity: no refutation.
#[test]
fn zz_template_other_signature_is_not_refuted() {
    let (patch, summary) = compare(
        "zz-template-sig",
        "namespace legacy { template<class T> T id(T x){return x;} }\n",
        INCLUDE,
        "namespace acme { template<class T> T id(T, int); }\n",
        None,
        None,
        LADDERS,
    );
    eprintln!("ZZ template-sig stop={:?} sides={:?} refutations={:?}", get_str(&summary, "stop_reason"), sides(&summary), rows(&summary, "refutations"));
    published(&patch, &summary, 2, 0);
    assert!(rows(&summary, "refutations").is_empty());
    assert!(patch.contains("+namespace acme { template"), "{patch}");
}

// An overload neighbour in the same opening is not the refuted entity.
#[test]
fn zz_overload_neighbour_in_shared_opening_moves() {
    let a = "namespace legacy { int hook(int x){return x;} int hook(long x){return 2;} }\n";
    let (patch, summary) = compare("zz-overload-neighbour", a, INCLUDE, DEP, None, None, LADDERS);
    eprintln!("ZZ overload-neighbour stop={:?} sides={:?} refutations={:?}", get_str(&summary, "stop_reason"), sides(&summary), rows(&summary, "refutations").len());
    eprintln!("ZZ overload-neighbour patch:\n{patch}");
    published(&patch, &summary, 2, 1);
    let words = patch.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("namespace acme { int hook(long x)"), "{words}");
    assert!(!words.contains("namespace acme { int hook(int x)"), "{words}");
}
