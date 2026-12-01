//! WP-194 fix round 2: re-check b's findings as tests, and the variants of the
//! four bug classes the round names (`docs/wp/WP-194.md`, "Fix round 2"):
//!
//! - (A) one writer predicate: every decision about who writes an opening goes
//!   through `OpeningWriter` (WB1, N-B1);
//! - (B) the basis decides keep-whole, runs and mixedness (WB2);
//! - (C) every refusal cures (WB3, WB4, MF-B1);
//! - (D) a copied header means what its source meant (WB5, MF-B2).
//!
//! Every variant runs the cure loop to a fixed point
//! (`common::wraps_driver::cure_loop`), then compiles the pre-image and the final
//! post-image with `clang++-19 -std=c++20` in every `-D` view. Each prints one
//! `VARIANT|class|name|view|pre|post|rounds` line (`--nocapture`).

#![allow(clippy::too_many_lines)]

mod common;

use common::wraps_driver::{Variant, f, f_if, run_once, run_variant};

// ---------------------------------------------------------------------------
// Class A: the owned-macro-body rename asks the writer predicate (WB1), and an
// owned macro expanded anywhere but as an opening's name is not renamed (N-B1).

const A_VARIANTS: &[Variant] = &[
    // q2b (WB1): a read-only `RO_BEGIN` expands the owned `OWN_BEGIN` for a block of
    // stayers, while `OWN_BEGIN` directly opens a block of movers. Renaming
    // `OWN_BEGIN` would move the stayers; the refusal pins the mover whose expansion
    // renames it.
    Variant {
        class: "A",
        name: "q2b-ro-begin-uses-owned-begin-two-blocks",
        policy: "stay legacy::s()\n",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define RO_BEGIN OWN_BEGIN\n"),
            (
                "a.h",
                "#pragma once\n#define OWN_BEGIN namespace legacy {\n#include <cfg.h>\nOWN_BEGIN\ninline int m() { return 0; }\n}\nRO_BEGIN\ninline int s() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &["refuse(macro_body) a.h:4:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // q2b2: q2b reversed (movers through the read-only path).
    Variant {
        class: "A",
        name: "q2b2-ro-begin-movers-owned-begin-stayers",
        policy: "stay legacy::s()\n",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define RO_BEGIN OWN_BEGIN\n"),
            (
                "a.h",
                "#pragma once\n#define OWN_BEGIN namespace legacy {\n#include <cfg.h>\nRO_BEGIN\ninline int m() { return 0; }\n}\nOWN_BEGIN\ninline int s() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &["refuse(macro_body) a.h:4:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // q2b3 (WB1): the read-only path opens a mixed block. Both the mover of the
    // direct expansion (which renames the macro) and the mixed block's mover are
    // pinned.
    Variant {
        class: "A",
        name: "q2b3-ro-begin-uses-owned-begin-mixed-and-movers",
        policy: "stay legacy::s()\n",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define RO_BEGIN OWN_BEGIN\n"),
            (
                "a.h",
                "#pragma once\n#define OWN_BEGIN namespace legacy {\n#include <cfg.h>\nOWN_BEGIN\ninline int m() { return 0; }\n}\nRO_BEGIN\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &[
            "refuse(macro_body) a.h:4:1 pin legacy::m()",
            "refuse(macro_body) a.h:7:1 pin legacy::m2()",
        ],
        pre_ill_formed: false,
    },
    // q2b4: the read-only path is the only expansion in another observer (b.cpp);
    // the fold sees it through that observer's facts.
    Variant {
        class: "A",
        name: "q2b4-ro-begin-in-another-observer",
        policy: "stay legacy::s()\n",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define RO_BEGIN OWN_BEGIN\n"),
            ("own.h", "#pragma once\n#define OWN_BEGIN namespace legacy {\n"),
            (
                "a.h",
                "#pragma once\n#include \"own.h\"\nOWN_BEGIN\ninline int m() { return 0; }\n}\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"own.h\"\n#include <cfg.h>\nRO_BEGIN\ninline int s() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["a.h", "b.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &["refuse(macro_body) a.h:3:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // q4j (N-B1): `NSNAME` names the opening and qualifies `NSNAME::s()`; renaming
    // its body would move the use to `acme::s`. Refused, pinning the movers.
    Variant {
        class: "A",
        name: "q4j-owned-nsname-macro-two-uses",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define NSNAME legacy\nnamespace NSNAME {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\ninline int use() { return NSNAME::s() + NSNAME::m(); }\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(macro_body) a.h:3:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // q4j2: the qualifier use is in another observer only.
    Variant {
        class: "A",
        name: "q4j2-nsname-qualifier-in-another-observer",
        policy: "",
        files: &[
            (
                "a.h",
                "#pragma once\n#define NSNAME legacy\nnamespace NSNAME {\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"a.h\"\ninline int use() { return NSNAME::m(); }\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::m()", "m")],
        first: &["refuse(macro_body) a.h:3:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // q4j3: the other expansion is an argument's, stringized: renaming the body
    // would turn `"legacy"` into `"acme"`.
    Variant {
        class: "A",
        name: "q4j3-nsname-stringized",
        policy: "",
        files: &[
            (
                "a.h",
                "#pragma once\n#define NSNAME legacy\n#define STR_(x) #x\n#define STR(x) STR_(x)\nnamespace NSNAME {\ninline int m() { return 0; }\n}\ninline const char* n() { return STR(NSNAME); }\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::m()", "m")],
        first: &["refuse(macro_body) a.h:5:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // Control: `NSNAME` used only as opening names is renamed (no over-refusal).
    Variant {
        class: "A",
        name: "q4j-control-nsname-only-openings",
        policy: "",
        files: &[
            (
                "a.h",
                "#pragma once\n#define NSNAME legacy\nnamespace NSNAME {\ninline int m() { return 0; }\n}\nnamespace NSNAME {\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &[],
        pre_ill_formed: false,
    },
];

#[test]
fn class_a_owned_macro_rename_asks_the_writer() {
    for v in A_VARIANTS {
        let rounds = run_variant(v);
        if v.name.contains("control") {
            assert!(rounds.len() == 1 && rounds[0].rendered_refusals.is_empty(), "{}", v.name);
            assert!(
                String::from_utf8_lossy(&rounds[0].actual_post["a.h"])
                    .contains("#define NSNAME acme"),
                "{}",
                v.name
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Classes B and C: keep-whole and mixedness come from the basis (WB2), and every
// refusal cures (WB3).

/// `PRE` declares a `static_assert` and starts the next declaration: a stayer
/// written through it can be wrapped by no insertion (`crossing`).
const PRE: &str = "#define PRE static_assert(true); inline int\n";

const B_VARIANTS: &[Variant] = &[
    // q3a (WB2): the crossing stayer exists only in view B, the mover only in view
    // A. View B, with no local mover, pins the root's movers over every observer
    // (basis kind 41); once pinned, the root has no mover and the skipped groups
    // hide nothing (each is parsed by one view), so the basis keeps it whole.
    Variant {
        class: "B",
        name: "q3a-keep-whole-in-one-view-rename-in-other",
        policy: "stay legacy::s()\nstay legacy::t()\n",
        files: &[
            (
                "h.h",
                "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\ninline int t() { return 0; }\n#ifdef A\ninline int m() { return 0; }\n#else\nPRE s() { return 0; }\n#endif\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h"],
        checks: &[
            f("legacy::t()", "t"),
            f_if("legacy::m()", "m", "A"),
            f_if("legacy::s()", "s", "B"),
        ],
        first: &["refuse(crossing) h.h:8:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // q3b (WB3): a conditional_split stayer run in view B only.
    Variant {
        class: "C",
        name: "q3b-keep-whole-conditional-split-one-view",
        policy: "stay legacy::s()\nstay legacy::t()\n",
        files: &[
            (
                "h.h",
                "#pragma once\nnamespace legacy {\n#ifdef A\ninline int m() { return 0; }\n#else\ninline int t() { return 0; }\n#endif\n#define PRE static_assert(true); inline int\n#ifndef A\nPRE s() { return 0; }\n#endif\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h"],
        checks: &[f_if("legacy::m()", "m", "A")],
        first: &["refuse(crossing) h.h:10:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // q3a with the crossing stayer in both views: both pin the mover.
    Variant {
        class: "B",
        name: "q3a2-crossing-in-both-views-mover-in-one",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "h.h",
                "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\n#ifdef A\ninline int m() { return 0; }\n#endif\nPRE s() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h"],
        checks: &[f_if("legacy::m()", "m", "A")],
        first: &["refuse(crossing) h.h:7:1 pin legacy::m()"],
        pre_ill_formed: false,
    },
    // Control: no crossing; the stayer in view B only is wrapped, the mover in view
    // A only moves (a plan correct in both views, no refusal).
    Variant {
        class: "B",
        name: "q3a-control-wrappable-stayer-one-view",
        policy: "stay legacy::s()\nstay legacy::t()\n",
        files: &[
            (
                "h.h",
                "#pragma once\nnamespace legacy {\ninline int t() { return 0; }\n#ifdef A\ninline int m() { return 0; }\n#else\ninline int s() { return 0; }\n#endif\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h"],
        checks: &[
            f("legacy::t()", "t"),
            f_if("legacy::m()", "m", "A"),
            f_if("legacy::s()", "s", "B"),
        ],
        first: &[],
        pre_ill_formed: false,
    },
];

#[test]
fn class_b_c_keep_whole_comes_from_the_basis() {
    let _ = PRE;
    for v in B_VARIANTS {
        let rounds = run_variant(v);
        if v.name.contains("control") {
            assert!(rounds.len() == 1 && rounds[0].rendered_refusals.is_empty(), "{}", v.name);
        } else {
            // Once the mover is pinned, nothing moves: the crossing stayer `s` (not
            // checked by name: it is declared only without `-DA`) stays in `legacy`.
            let last = rounds.last().unwrap();
            for &(k, text) in v.files {
                assert_eq!(last.actual_post[k], text.as_bytes(), "{}: {k}", v.name);
            }
        }
    }
}

/// A block mixed only by a group no observer parses, holding a stayer no wrap can
/// serve (written through a macro: `crossing`, or split by a conditional:
/// `conditional_split`) and no mover: the fold keeps the root whole, read on the
/// members fact (ruling 3). Nothing is written and nothing is refused.
#[test]
fn hidden_group_with_unservable_stayer_keeps_the_root_whole() {
    let cases: &[(&str, &str)] = &[
        (
            "fr2-hidden-group-crossing",
            "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\n#if 0\ninline int hidden() { return 0; }\n#endif\nPRE s() { return 0; }\n}\n",
        ),
        (
            "fr2-hidden-group-conditional-split",
            "#pragma once\nnamespace legacy {\n#if 0\ninline int hidden() { return 0; }\n#endif\ninline int s() {\n#if 1\n  return 1;\n}\n#else\n  return 2;\n}\n#endif\n}\n",
        ),
    ];
    for &(name, h) in cases {
        let files: &'static [(&str, &str)] =
            Box::leak(Box::new([("h.h", h), ("a.cpp", "#include \"h.h\"\n")]));
        let r = run_once(name, "stay legacy::s()\n", files, None);
        assert!(r.fold_error.is_none(), "{name}: {:?}", r.fold_error);
        assert!(r.rendered_refusals.is_empty(), "{name}: {}", r.summary());
        assert_eq!(r.actual_post["h.h"].as_slice(), h.as_bytes(), "{name}");
    }
}

/// A block mixed only by a group no observer parses, no mover, and a stayer whose
/// wrap would copy a header holding a directive. Fix round 2 refused it `pin none`;
/// since fix round 3 (ruling 3, MF-C1/SF-C1) a root where no entity moves in any
/// observer is kept whole: nothing is written and nothing is refused, whatever its
/// hidden groups and directives.
#[test]
fn hidden_group_with_unwrappable_header_and_no_mover_is_untouched() {
    let h = "#pragma once\nnamespace legacy\n#define X 1\n{\n#if 0\ninline int hidden() { return 0; }\n#endif\ninline int s() { return 0; }\n}\n";
    let files: &'static [(&str, &str)] =
        Box::leak(Box::new([("h.h", h), ("a.cpp", "#include \"h.h\"\n")]));
    let r = run_once("fr2-hidden-group-directive", "stay legacy::s()\n", files, None);
    assert!(r.fold_error.is_none(), "{:?}", r.fold_error);
    assert!(r.rendered_refusals.is_empty(), "{}", r.summary());
    assert_eq!(r.actual_post["h.h"].as_slice(), h.as_bytes());
}

// ---------------------------------------------------------------------------
// Class C: the first-opening rule for inline namespaces (WB4, MF-B1). In each
// target namespace the first opening in TU order that lands there must write
// `inline` ([namespace.def]); an empty opening counts (spec row 35). A violation
// pins the openings that land before the first good one, and the loop converges.

const F6_VARIANTS: &[Variant] = &[
    // q3c: one inline opening that stays, two plain that move, a sibling that is
    // not inline. `acme::v1` would open plain first: both plain openings are pinned.
    Variant {
        class: "C",
        name: "q3c-f6-three-openings",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\nnamespace legacy { inline int other() { return 3; } }\n",
            ),
            (
                "c.h",
                "#pragma once\n#include \"b.h\"\nnamespace legacy { namespace v1 {\ninline int m3() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"c.h\"\n"),
        ],
        views: None,
        include: &["c.h"],
        checks: &[
            f("legacy::v1::s()", "s"),
            f("legacy::v1::m()", "m"),
            f("legacy::v1::m3()", "m3"),
            f("legacy::other()", "other"),
        ],
        first: &[
            "refuse(inline_mismatch) b.h:3:20 pin legacy::v1::m()",
            "refuse(inline_mismatch) c.h:3:20 pin legacy::v1::m3()",
        ],
        pre_ill_formed: false,
    },
    // q3d (MF-B1): the inline opening is mixed; it lands in both targets, first in
    // each, so the plain opening after it is no violation: no pin, and the movers
    // move in the first round.
    Variant {
        class: "C",
        name: "q3d-f6-mixed-inline-opening",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\ninline int a1() { return 1; }\ninline int a2() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[
            f("legacy::v1::s()", "s"),
            f("legacy::v1::a1()", "a1"),
            f("legacy::v1::a2()", "a2"),
            f("legacy::v1::m()", "m"),
        ],
        first: &[],
        pre_ill_formed: false,
    },
    // q3g (WB4): an EMPTY first `inline` opening in a block of stayers stays in
    // `legacy`; the plain opening of `v1` in `acme` would come first there: pinned.
    Variant {
        class: "C",
        name: "q3g-f6-empty-inline-first-opening-stays",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int s() { return 1; }\ninline namespace v1 {}\n}\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_mismatch) b.h:3:20 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // q3g2: the empty inline opening alone in its block; everything moves.
    Variant {
        class: "C",
        name: "q3g2-f6-empty-inline-opening-alone",
        policy: "",
        files: &[
            ("a.h", "#pragma once\nnamespace legacy { inline namespace v1 {} }\n"),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::m()", "m")],
        first: &[],
        pre_ill_formed: false,
    },
    // q3e: every opening writes `inline`: the namespace splits with no refusal.
    // Fix round 5 (ruling 1): `b.h`'s is an extension's `inline`, which Kiln's
    // records do not give (WP-3850): refused `inline_mismatch` (cause
    // `kiln/written-inline`), cured in one round.
    Variant {
        class: "C",
        name: "q3e-all-inline-split",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { inline namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_mismatch) b.h:3:20 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // q3f: the empty inline opening is first in each TU; the inline opening of the
    // stayer is read in one TU only. Fix round 5 (ruling 1): `b.h`'s empty
    // `inline namespace v1 {}` is an extension (`a.cpp` reads `a.h`'s first), so
    // whether it writes `inline` is unknown (`kiln/written-inline`, WP-3850); its
    // root declares nothing, so no pin cures it (`pin none`): refused, not run in
    // the cure loop (see `class_c_first_opening_rule_cures`).
    Variant {
        class: "C",
        name: "q3f-inline-opening-in-one-tu",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {} }\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["a.h", "b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &[
            "refuse(inline_mismatch) b.h:2:20 pin none",
            "refuse(inline_mismatch) b.h:3:20 pin legacy::v1::m()",
        ],
        pre_ill_formed: false,
    },
    // q3h: the inline opening moves and a plain opening stays: `legacy::v1` would
    // be opened plain first. The pin is the mover of the acme-landing inline opening
    // before the first legacy-landing one.
    Variant {
        class: "C",
        name: "q3h-f6-inline-opening-moves-plain-stays",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int s() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_mismatch)"],
        pre_ill_formed: false,
    },
];

#[test]
fn class_c_first_opening_rule_cures() {
    for v in F6_VARIANTS {
        if v.first.iter().any(|f| f.ends_with("pin none")) {
            // No pin cures it until Kiln WP-3850 (q3f): one run, refused with
            // the cause, nothing written.
            let r = run_once(v.name, v.policy, v.files, v.views);
            let got: Vec<&str> = r.rendered_refusals.iter().map(String::as_str).collect();
            assert_eq!(got, v.first, "{}", v.name);
            assert!(
                r.claim_notes.iter().any(|n| n.contains("cause kiln/written-inline")),
                "{}: {:?}",
                v.name,
                r.claim_notes
            );
            for &(k, text) in v.files {
                assert_eq!(r.actual_post[k], text.as_bytes(), "{}: {k}", v.name);
            }
            continue;
        }
        let rounds = run_variant(v);
        if v.first.is_empty() {
            assert!(
                rounds[0].rendered_refusals.is_empty(),
                "{}: {:?}",
                v.name,
                rounds[0].rendered_refusals
            );
        }
        // Something moves in the final round (MF-B1: a cure keeps the movers it can),
        // except in q3g and q3h, whose only mover is the pinned one, and q3e since
        // fix round 5 (ruling 1: its only mover is pinned until Kiln WP-3850).
        let last = rounds.last().unwrap();
        let moved = v.files.iter().any(|&(k, text)| last.actual_post[k] != text.as_bytes());
        assert_eq!(
            moved,
            !(v.name.starts_with("q3g-")
                || v.name.starts_with("q3h-")
                || v.name.starts_with("q3e-")),
            "{}",
            v.name
        );
    }
}

// ---------------------------------------------------------------------------
// Class D: a header copied from the file means at the copy point what it means
// where it is written (WB5, MF-B2). Every expansion in it expands a definition
// still in effect there (no `#define`, `#undef` or `pop_macro` of its name in
// between, in the file or in a header it includes there), and none is a
// builtin's (`_Pragma`). Read from Kiln's preprocessing record. A refusal pins
// the block's movers; once pinned, nothing is written.

const D_VARIANTS: &[Variant] = &[
    // q4a: `_Pragma("push_macro")` produced by a macro in the header.
    Variant {
        class: "D",
        name: "q4a-pragma-from-macro-in-header",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define X 1\n#define PUSHX _Pragma(\"push_macro(\\\"X\\\")\")\nnamespace legacy PUSHX {\n#undef X\n#define X 2\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#pragma pop_macro(\"X\")\nstatic_assert(X == 1);\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(directive) a.h:4:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // q4b: a `%:` digraph directive in the header (still refused).
    Variant {
        class: "D",
        name: "q4b-digraph-directive-in-header",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define X 1\nnamespace legacy\n%:pragma push_macro(\"X\")\n%:undef X\n%:define X 2\n{\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#pragma pop_macro(\"X\")\nstatic_assert(X == 1);\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(directive) a.h:3:1"],
        pre_ill_formed: false,
    },
    // q4c: a header macro (`SEP`, the nested form's `::`) redefined in the body.
    Variant {
        class: "D",
        name: "q4c-header-macro-redefined-in-body",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define SEP ::\nnamespace legacy SEP v1 {\n#undef SEP\n#define SEP\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[
            f("legacy::v1::s()", "v1::s"),
            f("legacy::v1::m()", "v1::m"),
            f("legacy::v1::m2()", "v1::m2"),
        ],
        first: &["refuse(directive) a.h:3:1 pin legacy::v1::m(), legacy::v1::m2()"],
        pre_ill_formed: false,
    },
    // q4d: an attribute macro (`VIS`) redefined in the body (the ABI changes).
    Variant {
        class: "D",
        name: "q4d-attr-macro-redefined-in-body",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define VIS __attribute__((visibility(\"hidden\")))\nnamespace VIS legacy {\n#undef VIS\n#define VIS __attribute__((deprecated))\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(directive) a.h:3:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // q4i: the same redefinition made by a header the body includes before `s`.
    Variant {
        class: "D",
        name: "q4i-attr-macro-redefined-in-included-header",
        policy: "stay legacy::s()\n",
        files: &[
            ("redef.h", "#undef VIS\n#define VIS __attribute__((deprecated))\n"),
            (
                "a.h",
                "#pragma once\n#define VIS __attribute__((visibility(\"hidden\")))\nnamespace VIS legacy {\ninline int m() { return 0; }\n#include \"redef.h\"\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(directive) a.h:3:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // q4k: `pop_macro` of a header macro in the body.
    Variant {
        class: "D",
        name: "q4k-header-macro-popped-in-body",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define VIS\n#pragma push_macro(\"VIS\")\n#undef VIS\n#define VIS __attribute__((visibility(\"hidden\")))\nnamespace VIS legacy {\ninline int m() { return 0; }\n#pragma pop_macro(\"VIS\")\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(directive) a.h:6:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // control: an unchanged header macro is copied; an unrelated macro redefined
    // in the body does not matter.
    Variant {
        class: "D",
        name: "control-unchanged-header-macro-copies",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define VIS __attribute__((visibility(\"hidden\")))\n#define OTHER 1\nnamespace VIS legacy {\ninline int m() { return 0; }\n#undef OTHER\n#define OTHER 2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &[],
        pre_ill_formed: false,
    },
];

#[test]
fn class_d_copied_header_means_the_same() {
    for v in D_VARIANTS {
        let rounds = run_variant(v);
        let last = rounds.last().unwrap();
        if v.name.contains("control") {
            assert!(rounds.len() == 1 && rounds[0].rendered_refusals.is_empty(), "{}", v.name);
            let post = String::from_utf8_lossy(&last.actual_post["a.h"]).into_owned();
            assert!(post.contains("} namespace VIS legacy {"), "{}: {post}", v.name);
        } else {
            for &(k, text) in v.files {
                assert_eq!(last.actual_post[k], text.as_bytes(), "{}: {k}", v.name);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// SF-B1: the mutants re-check b saw survive (B1, B2, B5, B6), each killed here.

const SF_B1_VARIANTS: &[Variant] = &[
    // B1: the writer predicate reads the closing brace. A file opening closed by a
    // read-only macro's `}` is not written by the file: its wrap refuses
    // `macro_body` (`08` §4.9 rule 4) and the refusal cures. (Another check refuses
    // this shape too; `b1b` below, an owned `}`, is the one that kills B1.)
    Variant {
        class: "A",
        name: "b1-read-only-closing-brace",
        policy: "stay legacy::s()\n",
        files: &[
            ("dep/end.h", "#pragma once\n#define END_NS }\n"),
            (
                "a.h",
                "#pragma once\n#include <end.h>\nnamespace legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(macro_body)"],
        pre_ill_formed: false,
    },
    // B2: nested-form components share one brace pair; the merged opening's writer
    // is the least trusted of theirs. `v1` spelled by a read-only macro makes the
    // whole `namespace legacy::V {` header not the file's: `macro_body`.
    Variant {
        class: "A",
        name: "b2-nested-form-read-only-component",
        policy: "stay legacy::v1::s()\n",
        files: &[
            ("dep/ver.h", "#pragma once\n#define V v1\n"),
            (
                "a.h",
                "#pragma once\n#include <ver.h>\nnamespace legacy::V {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[
            f("legacy::v1::s()", "v1::s"),
            f("legacy::v1::m()", "v1::m"),
            f("legacy::v1::m2()", "v1::m2"),
        ],
        first: &["refuse(macro_body)"],
        pre_ill_formed: false,
    },
    // B5: an owned `NSNAME` invoked with a line splice inside the invocation: the
    // invocation's bytes are not the macro's name, so a copy that respells the
    // name over them is not taken (`name_copy_range`).
    Variant {
        class: "A",
        name: "b5-spliced-name-macro-invocation",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define NSNAME legacy\nnamespace NS\\\nNAME {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(macro_body) a.h:3:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // B6: an opening in a file that is not owned lands in `legacy` (it is never
    // renamed). The read-only inline opening of `v1` is first in `legacy`; the
    // owned plain one would be first in `acme`: refused, pinned, cured.
    Variant {
        class: "C",
        name: "b6-read-only-inline-opening-stays",
        policy: "",
        files: &[
            (
                "dep/v.h",
                "#pragma once\nnamespace legacy { inline namespace v1 { inline int d() { return 0; } } }\n",
            ),
            (
                "a.h",
                "#pragma once\n#include <v.h>\nnamespace legacy { namespace v1 {\ninline int m() { return 1; }\n} }\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::v1::m()", "m"), f("legacy::v1::d()", "d")],
        first: &["refuse(inline_mismatch) a.h:3:20 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
];

#[test]
fn sf_b1_surviving_mutants_are_killed() {
    for v in SF_B1_VARIANTS {
        // Each refuses in the first round and, once its movers are pinned, nothing
        // is written.
        let rounds = run_variant(v);
        let last = rounds.last().unwrap();
        for &(k, text) in v.files {
            assert_eq!(last.actual_post[k], text.as_bytes(), "{}: {k}", v.name);
        }
    }
}

// ---------------------------------------------------------------------------
// Mutants the variants above did not kill, each killed here: K4, K7e, re-check
// b's B1 and B3, and K1 together with the kind-40 gate K1m (alone, K1 is caught by
// that gate: the refusal and its pins are the same).

const KILL_VARIANTS: &[Variant] = &[
    // K1 (ruling 1): a read-only `RO_BEGIN` expanding the owned `OWN_BEGIN` is the
    // only path to the owned body. The writer is `OtherMacro`: the owned body is
    // not a rename point (`09` §9.3 row 2), whatever else the block holds.
    Variant {
        class: "A",
        name: "k1-ro-begin-only-path-to-owned-body",
        policy: "",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define RO_BEGIN OWN_BEGIN\n"),
            (
                "a.h",
                "#pragma once\n#define OWN_BEGIN namespace legacy {\n#include <cfg.h>\nRO_BEGIN\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::m()", "m")],
        first: &[],
        pre_ill_formed: false,
    },
    // K4 (ruling 4): a nested block of stayers whose conditional groups each view
    // parses hides nothing: it is `AllStayers`, a stayer member of its root.
    Variant {
        class: "C",
        name: "k4-nested-stayers-groups-parsed-by-each-view",
        policy: "stay legacy::in::s1()\nstay legacy::in::s2()\n",
        files: &[
            (
                "h.h",
                "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\nnamespace in {\n#ifdef A\ninline int s1() { return 0; }\n#else\ninline int s2() { return 0; }\n#endif\n}\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h"],
        checks: &[
            f("legacy::m()", "m"),
            f_if("legacy::in::s1()", "in::s1", "A"),
            f_if("legacy::in::s2()", "in::s2", "B"),
        ],
        first: &[],
        pre_ill_formed: false,
    },
    // K4 at the root: a root of stayers whose conditional groups each view parses
    // hides nothing; it is `AllStayers` and its file is not touched, while a mover
    // in another file moves.
    Variant {
        class: "C",
        name: "k4b-root-stayers-groups-parsed-by-each-view",
        policy: "stay legacy::s1()\nstay legacy::s2()\n",
        files: &[
            (
                "h.h",
                "#pragma once\nnamespace legacy {\n#ifdef A\ninline int s1() { return 0; }\n#else\ninline int s2() { return 0; }\n#endif\n}\n",
            ),
            ("m.h", "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n}\n"),
            ("a.cpp", "#include \"h.h\"\n#include \"m.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n#include \"m.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h", "m.h"],
        checks: &[
            f("legacy::m()", "m"),
            f_if("legacy::s1()", "s1", "A"),
            f_if("legacy::s2()", "s2", "B"),
        ],
        first: &[],
        pre_ill_formed: false,
    },
    // B3: a refusal in a nested block with no mover pins its root's movers in this
    // unit first (`m0`), and only with none there the basis's (kind 41, `mA`, seen
    // by the other view): the spec's order (`09` §5.3, "A refusal pins something").
    Variant {
        class: "C",
        name: "b3-nested-refusal-pins-local-root-movers-first",
        policy: "stay legacy::in::s()\n",
        files: &[
            (
                "h.h",
                "#pragma once\nnamespace legacy {\ninline int m0() { return 0; }\n#ifdef A\ninline int mA() { return 0; }\n#else\nnamespace in\n#define X 1\n{\ninline int s() { return 0; }\n}\n#endif\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h"],
        checks: &[
            f("legacy::m0()", "m0"),
            f_if("legacy::mA()", "mA", "A"),
            f_if("legacy::in::s()", "in::s", "B"),
        ],
        first: &["refuse(directive) h.h:7:1 pin legacy::m0()"],
        pre_ill_formed: false,
    },
    // K7e (ruling 7): a header macro `#undef`ined in the body (no redefinition).
    Variant {
        class: "D",
        name: "q4l-header-macro-undefined-in-body",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define VIS __attribute__((visibility(\"hidden\")))\nnamespace VIS legacy {\ninline int m() { return 0; }\n#undef VIS\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(directive) a.h:3:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // B1: an owned `#define END_NS }` closes a file opening. The writer reads the
    // closing brace: the opening is the owned macro's, so M4 relies on no brace and
    // the wrap is written in full.
    Variant {
        class: "A",
        name: "b1b-owned-closing-brace",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define END_NS }\nnamespace legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        first: &[],
        pre_ill_formed: false,
    },
];

#[test]
fn fr2_mutant_kills() {
    for v in KILL_VARIANTS {
        let rounds = run_variant(v);
        let last = rounds.last().unwrap();
        let post = |k: &str| String::from_utf8_lossy(&last.actual_post[k]).into_owned();
        let unchanged =
            |k: &str| v.files.iter().any(|&(f, t)| f == k && last.actual_post[k] == t.as_bytes());
        match v.name {
            // K1/K1m: refused and cured; the owned definition is not renamed.
            "k1-ro-begin-only-path-to-owned-body" => {
                assert_eq!(
                    rounds[0].rendered_refusals.iter().cloned().collect::<Vec<_>>(),
                    vec!["refuse(macro_body) a.h:4:1 pin legacy::m()".to_owned()],
                    "{}",
                    v.name
                );
                assert!(unchanged("a.h") && unchanged("dep/cfg.h"), "{}: {}", v.name, post("a.h"));
            }
            // `M3`'s nested rule: a nested block of stayers in a mixed root is mixed.
            "k4-nested-stayers-groups-parsed-by-each-view" => {
                assert_eq!(rounds.len(), 1, "{}", v.name);
            }
            // K4: nothing in `h.h` changes; `m.h` moves.
            "k4b-root-stayers-groups-parsed-by-each-view" => {
                assert_eq!(rounds.len(), 1, "{}", v.name);
                assert!(unchanged("h.h"), "{}: {}", v.name, post("h.h"));
                assert_eq!(
                    post("m.h"),
                    "#pragma once\nnamespace acme {\ninline int m() { return 0; }\n}\n",
                    "{}",
                    v.name
                );
            }
            // B3: local root movers first, then the basis's.
            "b3-nested-refusal-pins-local-root-movers-first" => {
                let r: Vec<Vec<String>> =
                    rounds.iter().map(|r| r.rendered_refusals.iter().cloned().collect()).collect();
                assert_eq!(
                    r,
                    vec![
                        vec!["refuse(directive) h.h:7:1 pin legacy::m0()".to_owned()],
                        vec!["refuse(directive) h.h:7:1 pin legacy::mA()".to_owned()],
                        vec![],
                    ],
                    "{}",
                    v.name
                );
                assert!(unchanged("h.h"), "{}", v.name);
            }
            // K7e: refused (first round, above) and cured with nothing written.
            "q4l-header-macro-undefined-in-body" => {
                assert!(unchanged("a.h"), "{}: {}", v.name, post("a.h"));
            }
            // B1: an owned closing-brace macro makes the opening the owned macro's:
            // the full wrap, no M4 omission and no refusal.
            "b1b-owned-closing-brace" => {
                assert_eq!(rounds.len(), 1, "{}", v.name);
                assert_eq!(
                    post("a.h"),
                    "#pragma once\n#define END_NS }\nnamespace acme {\ninline int m() { return 0; }\n} namespace legacy {\ninline int s() { return 0; }\n} namespace acme {\nEND_NS\n",
                    "{}",
                    v.name
                );
            }
            other => panic!("unexpected variant {other}"),
        }
    }
}
