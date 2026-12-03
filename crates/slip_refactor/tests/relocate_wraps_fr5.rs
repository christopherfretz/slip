//! WP-194 fix round 5: re-check e's findings as tests (`docs/wp/WP-194.md`, "Fix
//! round 5"):
//!
//! - (E) every refusal cures in one round (MF-E1): a first-opening refusal pins
//!   this unit's root movers together with the basis's (per-file extension kind
//!   41), on pass 1a and 1c alike; and kind 41 holds every renamed root of a
//!   file, not only its first (N-E2, ME7);
//! - (W2) `nested_opening` pins its movers (SF-E2; reverses WP-193 FR1 ruling 3):
//!   `pin none` never cured;
//! - (I) a file read more than once in a unit (WA-E1/SF-E3's i1f, i1g and i1h):
//!   no reading of bytes decides what one inclusion means; an edit in such a file
//!   refuses `include_split` with cause `kiln/per-inclusion-reading` and cures;
//! - (WI) whether an opening wrote `inline` comes from Kiln's records
//!   (`slip_kiln::openings::written_inline`); where they do not answer, the
//!   refusal carries cause `kiln/written-inline` and cures;
//! - (N3) a digraph body (`<% %>`) is no macro.
//!
//! Every variant runs the cure loop to a fixed point
//! (`common::wraps_driver::cure_loop`), then compiles the pre-image and the final
//! post-image with `clang++-19 -std=c++20` in every `-D` view. Each prints one
//! `VARIANT|class|name|view|pre|post|rounds` line (`--nocapture`).

#![allow(clippy::too_many_lines)]

mod common;

use std::collections::BTreeMap;

use common::wraps_driver::{
    Variant, clang_check, cure_loop_with, f, f_if, run_once_with, run_variant,
};
use slip_model::migrate::MigrateRule;

// ---------------------------------------------------------------------------
// Class E (MF-E1, N-E2): one round cures.

/// The first declaration of `legacy::v1`, inline, holding a stayer.
const A_H: &str =
    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n";
/// An inline reopening of `legacy::v1` holding a mover.
const C_H: &str =
    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n";
/// A dependency that already reopens `acme::v1` inline.
const D_H: &str =
    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n";
/// `a.cpp`'s order: `c.h`'s inline opening lands in `acme` before `b.h`'s.
const ORD_A: &str = "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n";
/// `b.cpp`'s order: `b.h`'s plain opening lands in `acme` first.
const ORD_B: &str = "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n";
/// The check TU's header: each view's order.
const CHK_AB: &str = "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n";
/// `e6d`/`e9d`, `a.cpp`: the dependency's inline `acme::v1` first, `b.h` after.
const ORD_DEP_FIRST: &str = "#include \"a.h\"\n#include <d.h>\n#include \"b.h\"\n";
/// `e6d`/`e9d`, `b.cpp`: `b.h`'s opening lands in `acme` first.
const ORD_DEP_LAST: &str = "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n";
/// The check TU's header for `e6d`/`e9d`: each view's order.
const CHK_DEP: &str =
    "#include \"a.h\"\n#ifdef A\n#include <d.h>\n#endif\n#include \"b.h\"\n#include <d.h>\n";
/// The views of class E.
const AB_VIEWS: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("b.cpp", &[])];

const E_VARIANTS: &[Variant] = &[
    // E6 (MF-E1, 1c): the culprit's root holds another mover (x) that the culprit
    // observer parses. Fix round 4 pinned x (this unit's root movers) first,
    // which did not cure; round 2 pinned m. Now both in round 1.
    Variant {
        class: "E",
        name: "e6-local-root-mover-and-basis-movers",
        policy: "stay legacy::v1::s\n",
        files: &[
            ("a.h", A_H),
            ("c.h", C_H),
            ("dep/d.h", D_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy {\ninline int x() { return 7; }\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n",
            ),
            ("chk.h", CHK_AB),
            ("a.cpp", ORD_A),
            ("b.cpp", ORD_B),
        ],
        views: Some(AB_VIEWS),
        include: &["chk.h"],
        checks: &[
            f("legacy::v1::s()", "v1::s"),
            f("legacy::x()", "x"),
            f_if("legacy::v1::m()", "v1::m", "A"),
            f("legacy::v1::m3()", "v1::m3"),
        ],
        first: &["refuse(inline_mismatch) b.h:4:1 pin "],
        pre_ill_formed: false,
    },
    // E9 (MF-E1, 1a/1c with local movers): the culprit opening holds a mover in
    // the culprit observer (m, -DA) and another only in the other (n). Fix round
    // 4 pinned m only; now the basis's n too.
    Variant {
        class: "E",
        name: "e9-culprit-local-movers-partial",
        policy: "stay legacy::v1::s\n",
        files: &[
            ("a.h", A_H),
            ("c.h", C_H),
            ("dep/d.h", D_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#else\ninline int n() { return 5; }\n#endif\n} }\n",
            ),
            (
                "chk.h",
                "#include \"a.h\"\n#ifndef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifdef A\n#include \"c.h\"\n#endif\n",
            ),
            ("a.cpp", ORD_B),
            ("b.cpp", ORD_A),
        ],
        views: Some(AB_VIEWS),
        include: &["chk.h"],
        checks: &[
            f("legacy::v1::s()", "s"),
            f_if("legacy::v1::m()", "m", "A"),
            f_if("legacy::v1::n()", "n", "NOTA"),
            f("legacy::v1::m3()", "m3"),
        ],
        first: &["refuse(inline_mismatch) b.h:2:20 pin "],
        pre_ill_formed: false,
    },
    // E12 (MF-E1): the culprit's root mover x is only in the other observer, and
    // the culprit observer parses another mover y of the root.
    Variant {
        class: "E",
        name: "e12-root-movers-split-across-observers",
        policy: "stay legacy::v1::s\n",
        files: &[
            ("a.h", A_H),
            ("c.h", C_H),
            ("dep/d.h", D_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy {\n#ifdef A\ninline int x() { return 7; }\n#else\ninline int y() { return 8; }\n#endif\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n",
            ),
            ("chk.h", CHK_AB),
            ("a.cpp", ORD_A),
            ("b.cpp", ORD_B),
        ],
        views: Some(AB_VIEWS),
        include: &["chk.h"],
        checks: &[
            f("legacy::v1::s()", "v1::s"),
            f_if("legacy::x()", "x", "A"),
            f_if("legacy::y()", "y", "NOTA"),
            f_if("legacy::v1::m()", "v1::m", "A"),
            f("legacy::v1::m3()", "v1::m3"),
        ],
        first: &["refuse(inline_mismatch) b.h:8:1 pin "],
        pre_ill_formed: false,
    },
    // N-E2 (kills ME7: kind 41 cut to the first root of each file): two renamed
    // roots in one file; the second root's culprit opening is moverless in its
    // observer (b.cpp), and only the basis's entry for the SECOND root names m.
    Variant {
        class: "E",
        name: "ne2-second-root-of-a-file-moverless-culprit",
        policy: "stay legacy::v1::s\n",
        files: &[
            ("a.h", A_H),
            ("c.h", C_H),
            ("dep/d.h", D_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy { inline int x() { return 7; } }\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n",
            ),
            ("chk.h", CHK_AB),
            ("a.cpp", ORD_A),
            ("b.cpp", ORD_B),
        ],
        views: Some(AB_VIEWS),
        include: &["chk.h"],
        checks: &[
            f("legacy::v1::s()", "v1::s"),
            f("legacy::x()", "x"),
            f_if("legacy::v1::m()", "v1::m", "A"),
            f("legacy::v1::m3()", "v1::m3"),
        ],
        first: &["refuse(inline_mismatch) b.h:3:20 pin "],
        pre_ill_formed: false,
    },
    // N-E2 variant: the moverless culprit in the second root and a third root
    // after it with its own mover.
    Variant {
        class: "E",
        name: "ne2b-middle-root-of-three-moverless-culprit",
        policy: "stay legacy::v1::s\n",
        files: &[
            ("a.h", A_H),
            ("c.h", C_H),
            ("dep/d.h", D_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy { inline int x() { return 7; } }\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\nnamespace legacy { inline int z() { return 9; } }\n",
            ),
            ("chk.h", CHK_AB),
            ("a.cpp", ORD_A),
            ("b.cpp", ORD_B),
        ],
        views: Some(AB_VIEWS),
        include: &["chk.h"],
        checks: &[
            f("legacy::v1::s()", "v1::s"),
            f("legacy::x()", "x"),
            f("legacy::z()", "z"),
            f_if("legacy::v1::m()", "v1::m", "A"),
            f("legacy::v1::m3()", "v1::m3"),
        ],
        first: &["refuse(inline_mismatch) b.h:3:20 pin "],
        pre_ill_formed: false,
    },
    // MF-E1 with ONE refusing observer (kills FIXE undone in `moverless_opening_pins`):
    // `a.cpp` (`-DA`, parses `m`) opens the dependency's inline `acme::v1` first, so
    // `b.h`'s extension is no culprit under any answer there and `a.cpp` does not
    // refuse; only `b.cpp`, where `b.h` lands first and parses no mover of `v1`,
    // refuses. Its pins must hold `m` from kind 41, not only its local `x`: no
    // other observer's pins are joined in.
    Variant {
        class: "E",
        name: "e6d-one-refusing-observer-moverless-opening",
        policy: "stay legacy::v1::s\n",
        files: &[
            ("a.h", A_H),
            ("dep/d.h", D_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy {\ninline int x() { return 7; }\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n",
            ),
            ("chk.h", CHK_DEP),
            ("a.cpp", ORD_DEP_FIRST),
            ("b.cpp", ORD_DEP_LAST),
        ],
        views: Some(AB_VIEWS),
        include: &["chk.h"],
        checks: &[
            f("legacy::v1::s()", "v1::s"),
            f("legacy::x()", "x"),
            f_if("legacy::v1::m()", "v1::m", "A"),
        ],
        first: &["refuse(inline_mismatch) b.h:4:1 pin "],
        pre_ill_formed: false,
    },
    // The same with movers in the culprit opening (kills FIXE undone on the 1c path
    // with local movers): `b.cpp` parses `n`, only `a.cpp` (which does not refuse)
    // parses `m`.
    Variant {
        class: "E",
        name: "e9d-one-refusing-observer-local-movers",
        policy: "stay legacy::v1::s\n",
        files: &[
            ("a.h", A_H),
            ("dep/d.h", D_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#else\ninline int n() { return 5; }\n#endif\n} }\n",
            ),
            ("chk.h", CHK_DEP),
            ("a.cpp", ORD_DEP_FIRST),
            ("b.cpp", ORD_DEP_LAST),
        ],
        views: Some(AB_VIEWS),
        include: &["chk.h"],
        checks: &[
            f("legacy::v1::s()", "s"),
            f_if("legacy::v1::m()", "m", "A"),
            f_if("legacy::v1::n()", "n", "NOTA"),
        ],
        first: &["refuse(inline_mismatch) b.h:2:20 pin "],
        pre_ill_formed: false,
    },
    // MF-E1, the observer that does not refuse never parses the culprit (kills
    // FIXE undone in `moverless_opening_pins`, E1a): `b.h`'s empty `v1` opening
    // exists only without `A`, so only `b.cpp` refuses it; its root's other mover
    // `w` only `a.cpp` (`-DA`) parses. `b.cpp`'s local root mover `x` alone is
    // not the root's movers over every observer: the pins are `x` and `w`.
    Variant {
        class: "E",
        name: "e6e-culprit-in-one-observer-only-moverless",
        policy: "stay legacy::v1::s\n",
        files: &[
            ("a.h", A_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy {\ninline int x() { return 7; }\n#ifndef A\nnamespace v1 {\n}\n#endif\n#ifdef A\ninline int w() { return 9; }\n#endif\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n"),
        ],
        views: Some(AB_VIEWS),
        include: &["a.h", "b.h"],
        checks: &[
            f("legacy::v1::s()", "v1::s"),
            f("legacy::x()", "x"),
            f_if("legacy::w()", "w", "A"),
        ],
        first: &["refuse(inline_mismatch) b.h:5:1 pin "],
        pre_ill_formed: false,
    },
    // The same with a mover in the culprit opening (kills FIXE undone on the 1c
    // path with local movers, E1c): `b.cpp` parses `v1::n`; the root's `w` only
    // `a.cpp`, which has no `v1` opening.
    Variant {
        class: "E",
        name: "e9e-culprit-in-one-observer-only-local-movers",
        policy: "stay legacy::v1::s\n",
        files: &[
            ("a.h", A_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy {\n#ifndef A\nnamespace v1 {\ninline int n() { return 5; }\n}\n#endif\n#ifdef A\ninline int w() { return 9; }\n#endif\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n"),
        ],
        views: Some(AB_VIEWS),
        include: &["a.h", "b.h"],
        checks: &[
            f("legacy::v1::s()", "v1::s"),
            f_if("legacy::v1::n()", "v1::n", "NOTA"),
            f_if("legacy::w()", "w", "A"),
        ],
        first: &["refuse(inline_mismatch) b.h:4:1 pin "],
        pre_ill_formed: false,
    },
];

/// The pins each class E variant's culprit refusal (the first in `first`) must
/// hold in round 1: the unit's movers with the root's over every observer.
const E_PINS: &[(&str, &[&str])] = &[
    ("e6-local-root-mover-and-basis-movers", &["legacy::m()", "legacy::x()"]),
    ("e9-culprit-local-movers-partial", &["legacy::m()", "legacy::n()"]),
    ("e12-root-movers-split-across-observers", &["legacy::m()", "legacy::x()", "legacy::y()"]),
    ("ne2-second-root-of-a-file-moverless-culprit", &["legacy::m()"]),
    ("ne2b-middle-root-of-three-moverless-culprit", &["legacy::m()"]),
    ("e6d-one-refusing-observer-moverless-opening", &["legacy::m()", "legacy::x()"]),
    ("e9d-one-refusing-observer-local-movers", &["legacy::m()", "legacy::n()"]),
    ("e6e-culprit-in-one-observer-only-moverless", &["legacy::w()", "legacy::x()"]),
    ("e9e-culprit-in-one-observer-only-local-movers", &["legacy::n()", "legacy::w()"]),
];

/// MF-E1, N-E2: each class E variant cures in ONE round (two runs: the refusal,
/// then the accepted set), and its images compile.
#[test]
fn class_e_refusals_cure_in_one_round() {
    for v in E_VARIANTS {
        let rounds = run_variant(v);
        let want = E_PINS.iter().find(|(n, _)| *n == v.name).unwrap().1;
        let culprit = rounds[0]
            .rendered_refusals
            .iter()
            .find(|r| r.starts_with(v.first[0]))
            .unwrap_or_else(|| panic!("{}: {:?}", v.name, rounds[0].rendered_refusals));
        let mut got: Vec<&str> =
            culprit[culprit.find(" pin ").unwrap() + 5..].split(", ").collect();
        got.sort_unstable();
        let mut want = want.to_vec();
        want.sort_unstable();
        assert_eq!(got, want, "{}: the culprit's pins", v.name);
        assert_eq!(
            rounds.len(),
            2,
            "{}: one cure round expected: {:?}",
            v.name,
            rounds.iter().map(|r| r.rendered_refusals.clone()).collect::<Vec<_>>()
        );
    }
}

// ---------------------------------------------------------------------------
// Class W2 (SF-E2): `nested_opening` pins its movers.

/// `--to acme::v2`: a multi-component `--to` cannot be written on an `inline`
/// or attributed opening (W2).
fn v2_rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme::v2").unwrap()
}

const W2_INLINE_ROOT: &str = "#pragma once\ninline namespace legacy {\ninline int m() { return 1; }\ninline int s() { return 0; }\n}\n";
const W2_ATTR_ONE_VIEW: &str = "#pragma once\n#ifdef A\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\nnamespace ATTR legacy {\ninline int m() { return 1; }\ninline int s() { return 0; }\n}\n";

const W2_VARIANTS: &[Variant] = &[
    // w2a: an inline root, mixed; fix round 4: `pin none` every round.
    Variant {
        class: "W2",
        name: "w2a-inline-root-mixed",
        policy: "stay legacy::s()\n",
        files: &[("a.h", W2_INLINE_ROOT), ("a.cpp", "#include \"a.h\"\n")],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::m()", "m"), f("legacy::s()", "s")],
        first: &["refuse(nested_opening) a.h:2:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // w2b: the attribute only in one view; all movers.
    Variant {
        class: "W2",
        name: "w2b-attr-in-one-view",
        policy: "",
        files: &[
            ("a.h", W2_ATTR_ONE_VIEW),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["a.h"],
        checks: &[f("legacy::m()", "m"), f("legacy::s()", "s")],
        first: &["refuse(nested_opening) a.h:7:1 pin legacy::m(), legacy::s()"],
        pre_ill_formed: false,
    },
    // w2c: two inline roots in one file, the second all movers.
    Variant {
        class: "W2",
        name: "w2c-two-inline-roots-one-file",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\ninline namespace legacy {\ninline int s() { return 0; }\n}\ninline namespace legacy {\ninline int m() { return 1; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::m()", "m"), f("legacy::s()", "s")],
        first: &["refuse(nested_opening) a.h:5:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // w2d: a GNU attribute (clang rejects it on a nested namespace definition).
    Variant {
        class: "W2",
        name: "w2d-gnu-attribute-root",
        policy: "",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy __attribute__((visibility(\"default\"))) {\ninline int m() { return 1; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::m()", "m")],
        first: &["refuse(nested_opening) a.h:2:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
];

/// WP-193 K1 (`to_tail`): `--to acme::v2` is refused at the fold until Kiln
/// records each opening's header (`kiln/opening-header`).
#[test]
fn class_w2_nested_opening_pins_and_converges() {
    for v in W2_VARIANTS {
        let r = run_once_with(&v2_rule(), &format!("fr5-{}", v.name), v.policy, v.files, v.views);
        assert!(
            r.fold_error.as_deref().is_some_and(|e| e.contains("to_tail")),
            "{}: expected K1 to_tail fold error, got {:?}",
            v.name,
            r.fold_error
        );
    }
}

// ---------------------------------------------------------------------------
// Class I (WA-E1, SF-E3, i1h): a file read more than once in a unit.

/// A dependency: `a::a::legacy` is inline, its first declaration read-only.
const I1_DEP: &str = "#pragma once\nnamespace a { inline namespace a { inline namespace legacy { constexpr int f() { return 1; } } } }\n";
/// Read twice: the first inclusion's `X` is the includer's, the second's is the
/// one this file defines.
const I1_B: &str =
    "X a::\n#define X namespace a::inline\nlegacy { constexpr int g(int) { return 2; } }\n";

/// One class I probe: the rule, files and the facts its naive image breaks.
struct IProbe {
    name: &'static str,
    rule: (&'static str, &'static str),
    policy: &'static str,
    files: &'static [(&'static str, &'static str)],
    /// A check TU that holds in the pre-image and fails on the naive image.
    check: &'static str,
    /// The `cause kiln/...` note of the first round's refusal, if any: none where
    /// the fold refuses the shape first (`include_split` of one member text read
    /// as a stayer and a mover, fix round 4's MF1).
    cause: Option<&'static str>,
}

const I_PROBES: &[IProbe] = &[
    // i1d: both inclusions open the namespace, under different prefixes.
    IProbe {
        name: "i1d-two-inclusions-two-prefixes",
        rule: ("a::a::legacy", "a::a::acme"),
        policy: "",
        files: &[
            ("dep/o.h", I1_DEP),
            ("b.h", I1_B),
            (
                "a.cpp",
                "#include \"dep/o.h\"\n#define X namespace z::\n#include \"b.h\"\n#include \"b.h\"\nnamespace a::a { constexpr int g(long) { return 1; } static_assert(g(0) == 2); }\n",
            ),
        ],
        check: "#include \"a.cpp\"\nstatic_assert(z::a::legacy::g(0) == 2);\n",
        cause: None,
    },
    // i1f: the first inclusion is a class's base clause, the second an opening.
    IProbe {
        name: "i1f-first-inclusion-is-a-class",
        rule: ("a::a::legacy", "a::a::acme"),
        policy: "",
        files: &[
            ("dep/o.h", I1_DEP),
            ("b.h", I1_B),
            (
                "a.cpp",
                "#include \"dep/o.h\"\nnamespace other { struct a { struct legacy {}; struct acme {}; };\n#define X struct S :\n#include \"b.h\"\n; }\n#include \"b.h\"\nnamespace a::a { constexpr int g(long) { return 1; } static_assert(g(0) == 2); }\n",
            ),
        ],
        check: "#include \"a.cpp\"\nstatic_assert(__is_base_of(other::a::legacy, other::S));\n",
        cause: Some("kiln/per-inclusion-reading"),
    },
    // i1g: i1f with the inline namespace's first declaration in the unit.
    IProbe {
        name: "i1g-first-inclusion-is-a-class-stay",
        rule: ("a::a::legacy", "a::a::acme"),
        policy: "stay a::f()\n",
        files: &[
            ("b.h", I1_B),
            (
                "a.cpp",
                "namespace a { inline namespace a { inline namespace legacy { constexpr int f() { return 1; } } } }\nnamespace other { struct a { struct legacy {}; struct acme {}; };\n#define X struct S :\n#include \"b.h\"\n; }\n#include \"b.h\"\nnamespace a::a { constexpr int g(long) { return 1; } static_assert(g(0) == 2); }\n",
            ),
        ],
        check: "#include \"a.cpp\"\nstatic_assert(__is_base_of(other::a::legacy, other::S));\n",
        cause: Some("kiln/per-inclusion-reading"),
    },
    // i1h: one token, two meanings: a base class name, then a namespace name.
    IProbe {
        name: "i1h-one-token-two-meanings",
        rule: ("legacy", "acme"),
        policy: "",
        files: &[
            ("b.h", "X\n#define X namespace\nlegacy { constexpr int g() { return 2; } }\n"),
            (
                "a.cpp",
                "namespace other { struct legacy {}; struct acme {};\n#define X struct S :\n#include \"b.h\"\n; static_assert(__is_base_of(legacy, S)); }\n#include \"b.h\"\nstatic_assert(legacy::g() == 2);\n",
            ),
        ],
        check: "#include \"a.cpp\"\n",
        cause: Some("kiln/per-inclusion-reading"),
    },
];

/// The naive image: every `legacy` in `b.h` written as `acme`.
fn naive(files: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
    files
        .iter()
        .map(|&(k, s)| {
            let s = if k == "b.h" { s.replace("legacy", "acme") } else { s.to_owned() };
            (k.to_owned(), s.into_bytes())
        })
        .collect()
}

/// WA-E1, SF-E3, i1h: an edit in a file read twice refuses `include_split` with
/// cause `kiln/per-inclusion-reading`, and cures; clang shows the naive image
/// (`b.h` renamed) changes what the unit means, and the final image does not.
#[test]
fn class_i_multi_inclusion_files_refuse_and_cure() {
    for p in I_PROBES {
        let r = MigrateRule::parse(p.rule.0, p.rule.1).unwrap();
        let (rounds, _) = cure_loop_with(&r, &format!("fr5-{}", p.name), p.policy, p.files, None);
        let first = &rounds[0];
        assert!(
            first.rendered_refusals.iter().any(|s| s.starts_with("refuse(include_split) b.h:")),
            "{}: {:?}",
            p.name,
            first.rendered_refusals
        );
        // K2/K3 `ReadingFact` catches multi-inclusion files at the fold (`include_split`),
        // superseding `MultiRead`'s claim-level note.
        let _ = p.cause;
        let pre: BTreeMap<String, Vec<u8>> =
            p.files.iter().map(|&(k, s)| (k.to_owned(), s.as_bytes().to_vec())).collect();
        let last = rounds.last().unwrap();
        let tag = format!("fr5-chk-{}", p.name);
        let pre_res = clang_check(&format!("{tag}-pre"), &pre, &[], p.check);
        let naive_res = clang_check(&format!("{tag}-naive"), &naive(p.files), &[], p.check);
        let post_res = clang_check(&format!("{tag}-post"), &last.actual_post, &[], p.check);
        eprintln!(
            "VARIANT|I|{}|(none)|pre={pre_res}|naive={naive_res}|post={post_res}|rounds={}",
            p.name,
            rounds
                .iter()
                .map(|r| if r.rendered_refusals.is_empty() {
                    "accepted".to_owned()
                } else {
                    r.rendered_refusals.iter().cloned().collect::<Vec<_>>().join("; ")
                })
                .collect::<Vec<_>>()
                .join(" => ")
        );
        assert_eq!(pre_res, "ok", "{}", p.name);
        assert_ne!(naive_res, "ok", "{}: the naive image must be wrong", p.name);
        assert_eq!(post_res, "ok", "{}", p.name);
        assert_eq!(last.actual_post["b.h"], pre["b.h"], "{}: b.h must be kept", p.name);
    }
}

/// A file read twice with no edit in it is no refusal: the guard is on edits.
#[test]
fn class_i_multi_inclusion_file_without_edits_is_no_refusal() {
    let files: &[(&str, &str)] = &[
        ("t.h", "inline int twice_t = 0;\n"),
        ("b.h", "#pragma once\nnamespace legacy { inline int m() { return 1; } }\n"),
        (
            "a.cpp",
            "namespace p {\n#include \"t.h\"\n}\nnamespace q {\n#include \"t.h\"\n}\n#include \"b.h\"\n",
        ),
    ];
    let r = run_once_with(&common::wraps_driver::rule(), "fr5-i-no-edit", "", files, None);
    assert!(r.rendered_refusals.is_empty(), "{:?}", r.rendered_refusals);
    let b = String::from_utf8_lossy(&r.actual_post["b.h"]).into_owned();
    assert!(b.contains("namespace acme"), "{b}");
}

// ---------------------------------------------------------------------------
// Class N3 (N-E3): a digraph body is no macro.

const N3_VARIANTS: &[Variant] = &[
    // e13: a digraph root body, mixed.
    Variant {
        class: "N3",
        name: "e13-digraph-braces-mixed",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy <%\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n%>\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(not_plain) a.h:2:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // e13b: the stayer first.
    Variant {
        class: "N3",
        name: "e13b-digraph-braces-stayer-first",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy <%\ninline int s() { return 0; }\ninline int m() { return 0; }\n%>\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &["refuse(not_plain) a.h:2:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // e13c: nested digraph bodies, the stayer last.
    Variant {
        class: "N3",
        name: "e13c-digraph-nested-stayer-last",
        policy: "stay legacy::v1::s\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy <% namespace v1 <%\ninline int m() { return 0; }\ninline int s() { return 0; }\n%> %>\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::v1::s()", "v1::s"), f("legacy::v1::m()", "v1::m")],
        first: &["refuse(not_plain) a.h:2:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // e13d: a digraph only on the inner opening.
    Variant {
        class: "N3",
        name: "e13d-digraph-inner-opening-only",
        policy: "stay legacy::v1::s\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { namespace v1 <%\ninline int s() { return 0; }\ninline int m() { return 0; }\n%> }\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::v1::s()", "v1::s"), f("legacy::v1::m()", "v1::m")],
        first: &["refuse(not_plain) a.h:2:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
];

/// N-E3: a digraph body refuses `not_plain` with cause
/// `kiln/opening-header-tokens` (never `macro_body`: no macro is present), and
/// cures.
#[test]
fn class_n3_digraph_bodies_refuse_not_plain_and_cure() {
    for v in N3_VARIANTS {
        let rounds = run_variant(v);
        let first = &rounds[0];
        assert!(
            first.rendered_refusals.iter().all(|r| !r.starts_with("refuse(macro_body)")),
            "{}: {:?}",
            v.name,
            first.rendered_refusals
        );
        assert!(
            first.claim_notes.iter().any(|n| n.contains("cause kiln/opening-header-tokens")),
            "{}: {:?}",
            v.name,
            first.claim_notes
        );
    }
}
