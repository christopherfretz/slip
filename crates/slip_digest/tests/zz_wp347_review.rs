//! Review probes for the Kiln 8b8494046 pin move (miss path fixtures).
//! Prints the facts each re-fixtured miss case sees, so exact counts can be
//! compared with what the re-fixtured tests assert.

#![allow(dead_code, reason = "shared fixture modules")]

#[path = "common/head231r_cases.rs"]
mod cases;
#[path = "common/head231r.rs"]
mod head231r;

use cases::{Case, HOLE_MISSES, MISSES};
use head231r::{ORDER_OPERANDS, SPEC_MISS, pair};

fn case<'a>(set: &'a [Case<'a>], name: &str) -> &'a Case<'a> {
    set.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no case {name}"))
}

/// The facts of every miss-path fixture, old and new.
#[test]
fn zz_wp347_miss_path_facts() {
    let mut lines = Vec::new();
    for (set, names) in [
        (
            MISSES,
            &[
                "r3a_macro_explicit",
                "pm3",
                "miss_other_file",
                "miss_read_only_file",
                "miss_fn_body",
            ][..],
        ),
        (
            HOLE_MISSES,
            &["hole_member", "hole_other_file", "hole_read_only_file", "hole_fn_body"][..],
        ),
    ] {
        for name in names {
            let p = pair(case(set, name));
            let paid: Vec<_> = p
                .pre_causes
                .iter()
                .filter(|(_, c)| *c == SPEC_MISS)
                .map(|(u, _)| u.clone())
                .collect();
            lines.push(format!(
                "{name}: verdict={:?} misses={} x_rows={} order_pays={} paid_by={paid:?} findings={:?}",
                p.verdict,
                p.facts.misses,
                p.facts.x_rows,
                p.pre_has(ORDER_OPERANDS, SPEC_MISS),
                p.findings
            ));
        }
    }
    for l in &lines {
        println!("FACTS {l}");
    }
}

/// Each `HOLE_MISSES` fixture has exactly one miss (the nested parameter's
/// array bound) and one row (the outer parameter's `T::X`). The re-fixtured
/// miss-path tests assert `misses >= 1`, where the old fixtures asserted
/// `== 1`: a second miss (the outer row regressing to a miss) would pass them.
#[test]
fn zz_wp347_hole_misses_exact_counts() {
    for c in HOLE_MISSES {
        let p = pair(c);
        assert_eq!((p.facts.misses, p.facts.x_rows), (1, 1), "{}: {p:#?}", c.name);
    }
}
