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
            ("a.h", "#pragma once\n#include \"own.h\"\nOWN_BEGIN\ninline int m() { return 0; }\n}\n"),
            ("b.h", "#pragma once\n#include \"own.h\"\n#include <cfg.h>\nRO_BEGIN\ninline int s() { return 0; }\n}\n"),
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
            ("a.h", "#pragma once\n#define NSNAME legacy\nnamespace NSNAME {\ninline int m() { return 0; }\n}\n"),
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
/// serve and no mover: no pin cures it. The refusal is `pin none` with the user
/// action in its note (ruling 3: "a different refusal that names the user action"),
/// never a driver error and never a silent wrong answer.
#[test]
fn hidden_group_with_crossing_stayer_names_the_user_action() {
    let r = run_once(
        "fr2-hidden-group-crossing",
        "stay legacy::s()\n",
        &[
            (
                "h.h",
                "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\n#if 0\ninline int hidden() { return 0; }\n#endif\nPRE s() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
        ],
        None,
    );
    assert!(r.fold_error.is_none(), "{:?}", r.fold_error);
    assert_eq!(
        r.rendered_refusals.iter().cloned().collect::<Vec<_>>(),
        vec!["refuse(crossing) h.h:7:1 pin none".to_owned()],
        "{}",
        r.summary()
    );
    assert!(
        r.claim_notes.iter().any(|n| n.contains("no observer parses")),
        "{:?}",
        r.claim_notes
    );
    // Nothing is written.
    assert_eq!(r.actual_post["h.h"].as_slice(), b"#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\n#if 0\ninline int hidden() { return 0; }\n#endif\nPRE s() { return 0; }\n}\n".as_slice());
}
