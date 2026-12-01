//! WP-194 fix round 4: re-check d's findings as tests (`docs/wp/WP-194.md`, "Fix
//! round 4"):
//!
//! - (C) every refusal cures (MF-D1, SF-D4): a refusal's claim that no pin cures
//!   it is global, so it is decided from the basis (every observer), never from
//!   one observer's parse. A first-opening refusal of an opening that holds no
//!   mover in its observer pins its root's movers over every observer (per-file
//!   extension kind 41), and `pin none` is left only where the basis lists no
//!   mover of the root at all;
//! - (D) a copy means what its source meant (SF-D1 to SF-D3): the identifiers of
//!   a depth-2 expansion's body, a middle component of a nested opening, and the
//!   parenthesized tokens of an attribute Kiln drops.
//!
//! Every variant runs the cure loop to a fixed point
//! (`common::wraps_driver::cure_loop`), then compiles the pre-image and the final
//! post-image with `clang++-19 -std=c++20` in every `-D` view. Each prints one
//! `VARIANT|class|name|view|pre|post|rounds` line (`--nocapture`).

#![allow(clippy::too_many_lines)]

mod common;

use common::wraps_driver::{Variant, check_tu, clang_check, f, f_if, run_once, run_variant};

// ---------------------------------------------------------------------------
// Class C (MF-D1): "this observer parsed no mover" is not "no pin cures".

/// The first declaration of `legacy::v1`, inline, holding a stayer.
const A_H: &str =
    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n";
/// An inline reopening of `legacy::v1` whose mover moves it into `acme` first in
/// one order and after a plain reopening in another.
const C_H: &str =
    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n";
/// A dependency that already reopens `acme::v1` inline.
const D_H: &str =
    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n";
/// A plain reopening of `legacy::v1` whose only mover only `-DA` parses.
const B_H_IFDEF: &str = "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n";
/// The check TU's header: each view's order of `a.cpp` and `b.cpp`.
const CHK_AB: &str = "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n";

const MF_D1_VARIANTS: &[Variant] = &[
    // q4g (MF-D1, SF-D4): `b.h`'s plain reopening lands in `acme` first only in
    // `b.cpp`, which parses no mover of it; `a.cpp` parses the mover and sees
    // `c.h`'s inline opening land in `acme` first. Fix round 3: `pin none` every
    // round, never converging; with the refusal dropped (Q4a), `b.cpp`'s post
    // fails (`non-inline namespace cannot be reopened as inline`).
    Variant {
        class: "C",
        name: "q4g-culprit-only-in-moverless-observer",
        policy: "stay legacy::v1::s()\n",
        files: &[
            ("a.h", A_H),
            ("c.h", C_H),
            ("b.h", B_H_IFDEF),
            ("dep/d.h", D_H),
            ("chk.h", CHK_AB),
            ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
            ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["chk.h"],
        checks: &[
            f("legacy::v1::s()", "s"),
            f_if("legacy::v1::m()", "m", "A"),
            f("legacy::v1::m3()", "m3"),
        ],
        first: &["refuse(inline_mismatch) b.h:2:20 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // q4d2 (MF-D1): both observers see the culprit; `a.cpp` pins `m`, and fix
    // round 3's `b.cpp` `pin none` absorbed that pin in the join.
    Variant {
        class: "C",
        name: "q4d2-plain-reopening-only-mover-in-one-observer",
        policy: "stay legacy::v1::s()\n",
        files: &[
            ("a.h", A_H),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f_if("legacy::v1::m()", "m", "A")],
        first: &["refuse(inline_mismatch) b.h:3:20 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // v1 (own): the mover hidden by an `#if` on a value (`-DLEVEL=2` against
    // `-DLEVEL=1`), the q4g order.
    Variant {
        class: "C",
        name: "v1-mover-hidden-by-if-value",
        policy: "stay legacy::v1::s()\n",
        files: &[
            ("a.h", A_H),
            ("c.h", C_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy { namespace v1 {\n#if LEVEL > 1\ninline int m() { return 2; }\n#endif\n} }\n",
            ),
            ("dep/d.h", D_H),
            (
                "chk.h",
                "#include \"a.h\"\n#if LEVEL > 1\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#if LEVEL <= 1\n#include \"c.h\"\n#endif\n",
            ),
            ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
            ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DLEVEL=2"]), ("b.cpp", &["-DLEVEL=1"])]),
        include: &["chk.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m3()", "m3")],
        first: &["refuse(inline_mismatch) b.h:2:20 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // v2 (own): the mover's declaration is a command-line macro's replacement
    // list (`-DMDECL=...` in one view, `-DMDECL=` in the other).
    Variant {
        class: "C",
        name: "v2-mover-from-command-line-macro",
        policy: "stay legacy::v1::s()\n",
        files: &[
            ("a.h", A_H),
            ("c.h", C_H),
            ("b.h", "#pragma once\nnamespace legacy { namespace v1 {\nMDECL\n} }\n"),
            ("dep/d.h", D_H),
            (
                "chk.h",
                "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n",
            ),
            ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
            ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
        ],
        views: Some(&[
            ("a.cpp", &["-DA", "-DMDECL=inline int m() { return 2; }"]),
            ("b.cpp", &["-DMDECL="]),
        ]),
        include: &["chk.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m3()", "m3")],
        first: &["refuse(inline_mismatch) b.h:2:20"],
        pre_ill_formed: false,
    },
    // v3 (own): the mover's guard is defined by a header only `a.cpp` includes;
    // no `-D` at all.
    Variant {
        class: "C",
        name: "v3-mover-guard-from-header-one-tu-includes",
        policy: "stay legacy::v1::s()\n",
        files: &[
            ("a.h", A_H),
            ("c.h", C_H),
            ("cfg.h", "#pragma once\n#define HAVE_M 1\n"),
            (
                "b.h",
                "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef HAVE_M\ninline int m() { return 2; }\n#endif\n} }\n",
            ),
            ("dep/d.h", D_H),
            ("chk.h", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
            (
                "a.cpp",
                "#include \"cfg.h\"\n#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n",
            ),
            ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
        ],
        views: None,
        include: &["chk.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m3()", "m3")],
        first: &["refuse(inline_mismatch) b.h:2:20 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // v4 (own): two culprit openings, each in the observer that parses no mover
    // of it: `e.h` in `a.cpp` (its mover is `#ifndef A`), `b.h` in `b.cpp`.
    Variant {
        class: "C",
        name: "v4-two-culprits-in-different-observers",
        policy: "stay legacy::v1::s()\n",
        files: &[
            ("a.h", A_H),
            ("c.h", C_H),
            ("b.h", B_H_IFDEF),
            (
                "e.h",
                "#pragma once\nnamespace legacy { namespace v1 {\n#ifndef A\ninline int n() { return 5; }\n#endif\n} }\n",
            ),
            ("dep/d.h", D_H),
            (
                "chk.h",
                "#include \"a.h\"\n#ifdef A\n#include \"e.h\"\n#include \"c.h\"\n#include \"b.h\"\n#else\n#include \"b.h\"\n#include \"c.h\"\n#include \"e.h\"\n#endif\n#include <d.h>\n",
            ),
            (
                "a.cpp",
                "#include \"a.h\"\n#include \"e.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n",
            ),
            (
                "b.cpp",
                "#include \"a.h\"\n#include \"b.h\"\n#include \"c.h\"\n#include \"e.h\"\n#include <d.h>\n",
            ),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["chk.h"],
        checks: &[
            f("legacy::v1::s()", "s"),
            f_if("legacy::v1::m()", "m", "A"),
            f("legacy::v1::m3()", "m3"),
        ],
        first: &[
            "refuse(inline_mismatch) b.h:2:20 pin legacy::v1::m()",
            "refuse(inline_mismatch) e.h:2:20 pin legacy::v1::n()",
        ],
        pre_ill_formed: false,
    },
    // v5 (own): three observers; only `c.cpp`, which parses no mover of `b.h`,
    // sees `b.h` land in `acme` first. Its pins are the root's movers over every
    // observer (`m` from `-DA`, `n` from `-DB`).
    Variant {
        class: "C",
        name: "v5-three-observers-culprit-in-the-moverless-one",
        policy: "stay legacy::v1::s()\n",
        files: &[
            ("a.h", A_H),
            ("c.h", C_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n#ifdef B\ninline int n() { return 5; }\n#endif\n} }\n",
            ),
            ("dep/d.h", D_H),
            (
                "chk.h",
                "#include \"a.h\"\n#if defined(A) || defined(B)\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#if !defined(A) && !defined(B)\n#include \"c.h\"\n#endif\n",
            ),
            ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
            ("b.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
            ("c.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &["-DB"]), ("c.cpp", &[])]),
        include: &["chk.h"],
        checks: &[
            f("legacy::v1::s()", "s"),
            f_if("legacy::v1::m()", "m", "A"),
            f_if("legacy::v1::n()", "n", "B"),
            f("legacy::v1::m3()", "m3"),
        ],
        first: &["refuse(inline_mismatch) b.h:2:20 pin legacy::v1::m(), legacy::v1::n()"],
        pre_ill_formed: false,
    },
    // v6 (own): three observers, the q4d2 shape: each of two observers parses one
    // mover of the culprit, the third none; every observer's refusal pins, the
    // third's from the basis, and the join is their union.
    Variant {
        class: "C",
        name: "v6-three-observers-each-pins-the-join-unions",
        policy: "stay legacy::v1::s()\n",
        files: &[
            ("a.h", A_H),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n#ifdef B\ninline int n() { return 5; }\n#endif\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
            ("c.cpp", "#include \"b.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &["-DB"]), ("c.cpp", &[])]),
        include: &["b.h"],
        checks: &[
            f("legacy::v1::s()", "s"),
            f_if("legacy::v1::m()", "m", "A"),
            f_if("legacy::v1::n()", "n", "B"),
        ],
        first: &["refuse(inline_mismatch) b.h:3:20 pin legacy::v1::m(), legacy::v1::n()"],
        pre_ill_formed: false,
    },
    // v7 (own, control): a root with a mover in neither observer: nothing in `b.h`
    // moves, its root is kept, and nothing is refused or written there. Fix round
    // 5 (ruling 1): `c.h`'s inline extension is unknown (`kiln/written-inline`),
    // a culprit under one answer: it pins `m3`, which cures.
    Variant {
        class: "C",
        name: "v7-root-with-no-mover-in-any-observer",
        policy: "stay legacy::v1::s()\nstay legacy::v1::t()\n",
        files: &[
            ("a.h", A_H),
            ("c.h", C_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int t() { return 2; }\n#endif\n} }\n",
            ),
            ("dep/d.h", D_H),
            ("chk.h", CHK_AB),
            ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
            ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["chk.h"],
        checks: &[
            f("legacy::v1::s()", "s"),
            f_if("legacy::v1::t()", "t", "A"),
            f("legacy::v1::m3()", "m3"),
        ],
        first: &["refuse(inline_mismatch) c.h:2:20 pin legacy::v1::m3()"],
        pre_ill_formed: false,
    },
];

/// MF-D1 and its variants: the first round pins the culprit's movers over every
/// observer, and the loop converges with clang ok in every view.
#[test]
fn class_c_moverless_observer_pins_from_the_basis() {
    for v in MF_D1_VARIANTS {
        let rounds = run_variant(v);
        assert!(rounds.len() <= 2, "{}: {} rounds", v.name, rounds.len());
        if v.first.is_empty() {
            assert_eq!(rounds.len(), 1, "{}", v.name);
            assert!(rounds[0].rendered_refusals.is_empty(), "{}", v.name);
            assert_eq!(rounds[0].actual_post["b.h"], v.files[2].1.as_bytes(), "{}", v.name);
        }
    }
}

const Q7_CHECKS: &[common::wraps_driver::Chk] =
    &[f("legacy::v1::s()", "s"), f_if("legacy::v1::m()", "m", "A")];

/// The user action of a first-opening `pin none` (`inline` written on `b.h`'s
/// opening, q4d2's shape) is valid on its own (re-check d, Q7).
#[test]
fn class_c_user_action_cures() {
    let v = Variant {
        class: "C",
        name: "q7-q4d2-user-action-applied",
        policy: "stay legacy::v1::s()\n",
        files: &[
            ("a.h", A_H),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { inline namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["b.h"],
        checks: Q7_CHECKS,
        first: &[],
        pre_ill_formed: false,
    };
    let rounds = run_variant(&v);
    // Fix round 5 (ruling 1): `b.h`'s `inline` is an extension's, which Kiln's
    // records do not give (WP-3850): refused `inline_mismatch` (cause
    // `kiln/written-inline`), cured in one round.
    assert_eq!(rounds.len(), 2, "{:?}", rounds[0].rendered_refusals);
    assert!(
        rounds[0].claim_notes.iter().any(|n| n.contains("cause kiln/written-inline")),
        "{:?}",
        rounds[0].claim_notes
    );
}

// ---------------------------------------------------------------------------
// Class D (SF-D1 to SF-D3): re-check d's mutant shapes. Each first round refuses
// `directive`; with the refusal dropped (D1, D2, D5) the post-image fails clang.

const SF_D_VARIANTS: &[Variant] = &[
    // q2f2b (SF-D1): an identifier of a depth-2 expansion's body (`INNER`'s
    // `visibility`) becomes a macro before the copy point. D1 (top-level bodies
    // only): accepted, post `expected ')'`.
    Variant {
        class: "D",
        name: "q2f2b-depth2-body-ident-becomes-macro",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define INNER visibility(\"default\")\n#define VIS __attribute__((INNER))\nnamespace VIS legacy {\ninline int m() { return 0; }\n#define visibility )\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef visibility\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(directive) a.h:4:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // q2mb (SF-D2): a middle component of a nested opening becomes a macro. D2
    // (only `op.decl`'s name in the set): accepted, post `no member named 'mid'`.
    Variant {
        class: "D",
        name: "q2mb-middle-component-becomes-macro",
        policy: "stay legacy::mid::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy::mid::v1 {\ninline int m() { return 0; }\n#define mid zz\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef mid\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[
            f("legacy::mid::v1::s()", "mid::v1::s"),
            f("legacy::mid::v1::m()", "mid::v1::m"),
            f("legacy::mid::v1::m2()", "mid::v1::m2"),
        ],
        first: &["refuse(directive) a.h:2:1 pin legacy::mid::v1::m(), legacy::mid::v1::m2()"],
        pre_ill_formed: false,
    },
    // q2n (SF-D3): an unknown GNU attribute, parentheses only, whose argument
    // becomes a macro; Kiln drops it unrecorded, and only `header_bytes_plain`
    // (ledger row 60) sees it. D5 (`(` and `)` plain): accepted, post `expected
    // identifier or '{'`.
    Variant {
        class: "D",
        name: "q2n-unknown-gnu-attribute-parens-only",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace __attribute__((frob(X))) legacy {\ninline int m() { return 0; }\n#define X )\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef X\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
        first: &["refuse(directive) a.h:2:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
];

#[test]
fn class_d_mutant_shapes_refuse_then_cure() {
    for v in SF_D_VARIANTS {
        let rounds = run_variant(v);
        let last = rounds.last().unwrap();
        // Once the movers are pinned, nothing is written.
        for &(k, text) in v.files {
            assert_eq!(last.actual_post[k], text.as_bytes(), "{}: {k}", v.name);
        }
    }
}

// ---------------------------------------------------------------------------
// `pin none` where it is right: the basis lists no mover of the root in any
// observer, yet the root is renamed (it declares nothing at all, so the fold
// calls it `AllMovers`) and its plain reopening lands in `acme` before an inline
// one. No pin cures it; the note names the user action, which cures it.

const NONE_FILES: &[(&str, &str)] = &[
    ("a.h", A_H),
    (
        "b.h",
        "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef NEVER\ninline int h() { return 2; }\n#endif\n} }\n",
    ),
    ("c.h", C_H),
    ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include \"c.h\"\n"),
];
const NONE_FILES_USER: &[(&str, &str)] = &[
    ("a.h", A_H),
    (
        "b.h",
        "#pragma once\nnamespace legacy { inline namespace v1 {\n#ifdef NEVER\ninline int h() { return 2; }\n#endif\n} }\n",
    ),
    ("c.h", C_H),
    ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include \"c.h\"\n"),
];

const NONE_CHECKS: &[common::wraps_driver::Chk] =
    &[f("legacy::v1::s()", "s"), f("legacy::v1::m3()", "m3")];

#[test]
fn class_c_pin_none_only_without_a_mover_in_the_basis() {
    let r = run_once("fr4-none", "stay legacy::v1::s()\n", NONE_FILES, None);
    assert!(r.fold_error.is_none(), "{:?}", r.fold_error);
    assert!(
        r.rendered_refusals
            .iter()
            .any(|s| s.starts_with("refuse(inline_mismatch) b.h:2:20") && s.ends_with("pin none")),
        "{}",
        r.summary()
    );
    assert!(
        r.claim_notes.iter().any(|n| n.contains("write `inline` on this opening")),
        "{:?}",
        r.claim_notes
    );
    // Nothing is written while the refusal stands.
    for &(k, text) in NONE_FILES {
        assert_eq!(r.actual_post[k], text.as_bytes(), "{k}");
    }
    // The user action (`inline` written on `b.h`'s opening) is valid C++ (clang
    // accepts the pre-image with it), but since WP-194 fix round 5 (ruling 1)
    // Slip cannot see it: whether an extension of an inline namespace writes
    // `inline` is not in Kiln's records (WP-3850), so `b.h` is unknown and still
    // refused, `pin none`, with the cause `kiln/written-inline`; and `c.h`, a
    // culprit under one answer, pins its mover. Nothing is written.
    let u = run_once("fr4-none-user", "stay legacy::v1::s()\n", NONE_FILES_USER, None);
    assert_eq!(
        u.rendered_refusals.iter().cloned().collect::<Vec<_>>(),
        vec![
            "refuse(inline_mismatch) b.h:2:20 pin none".to_owned(),
            "refuse(inline_mismatch) c.h:2:20 pin legacy::v1::m3()".to_owned(),
        ],
        "{}",
        u.summary()
    );
    assert!(
        u.claim_notes.iter().any(|n| n.contains("cause kiln/written-inline")),
        "{:?}",
        u.claim_notes
    );
    for &(k, text) in NONE_FILES_USER {
        assert_eq!(u.actual_post[k], text.as_bytes(), "{k}");
    }
    let v = Variant {
        class: "C",
        name: "none-user",
        policy: "",
        files: NONE_FILES_USER,
        views: None,
        include: &["a.h", "b.h", "c.h"],
        checks: NONE_CHECKS,
        first: &[],
        pre_ill_formed: false,
    };
    let pre: std::collections::BTreeMap<String, Vec<u8>> =
        NONE_FILES_USER.iter().map(|&(k, t)| (k.to_owned(), t.as_bytes().to_vec())).collect();
    let res = clang_check("fr4-none-user-pre", &pre, &[], &check_tu(&v, &[], &[], "legacy"));
    assert_eq!(res, "ok");
}

// ---------------------------------------------------------------------------
// Pass 1 (`inline_mismatch`, `inline_reopening` with a read-only first opening):
// an opening that holds no mover in its observer.

const PASS1_VARIANTS: &[Variant] = &[
    // v8 (own): `legacy::v1` is not inline, a dependency declares `acme::v1`
    // inline; `b.h`'s `namespace v1` is empty in every observer, inside a root
    // that is renamed for `x`. Fix round 3: accepted, post `non-inline namespace
    // cannot be reopened as inline` (pass 1 skipped an opening with no mover).
    Variant {
        class: "C",
        name: "v8-mismatch-empty-opening-in-renamed-root",
        policy: "stay legacy::s()\n",
        files: &[
            ("a.h", "#pragma once\nnamespace legacy {\ninline int s() { return 1; }\n}\n"),
            (
                "b.h",
                "#pragma once\nnamespace legacy {\ninline int x() { return 0; }\nnamespace v1 {\n}\n}\n",
            ),
            ("dep/d.h", D_H),
            ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n"),
        ],
        views: None,
        include: &["a.h", "b.h", "d.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::x()", "x")],
        first: &["refuse(inline_mismatch) b.h:4:1 pin legacy::x()"],
        pre_ill_formed: false,
    },
    // v9 (own): the same, the mover of `b.h`'s `namespace v1` only in `-DA`, and
    // `b.cpp` (no mover there) the observer whose order puts `d.h` after it.
    Variant {
        class: "C",
        name: "v9-mismatch-mover-only-in-other-observer",
        policy: "stay legacy::s()\n",
        files: &[
            ("a.h", "#pragma once\nnamespace legacy {\ninline int s() { return 1; }\n}\n"),
            (
                "b.h",
                "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n",
            ),
            ("dep/d.h", D_H),
            ("a.cpp", "#include \"a.h\"\n#include <d.h>\n#include \"b.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["a.h", "b.h", "d.h"],
        checks: &[f("legacy::s()", "s"), f_if("legacy::v1::m()", "v1::m", "A")],
        first: &["refuse(inline_mismatch) b.h:2:20 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
];

#[test]
fn pass1_moverless_opening_refuses_where_it_lands_in_acme() {
    for v in PASS1_VARIANTS {
        let rounds = run_variant(v);
        assert_eq!(rounds.len(), 2, "{}", v.name);
    }
}

/// v10 (own): the v8 shape in a root that declares no entity in any observer:
/// `pin none`, the note naming the user action, which cures it.
#[test]
fn pass1_pin_none_only_without_a_mover_in_the_basis() {
    const FILES: &[(&str, &str)] = &[
        ("a.h", "#pragma once\nnamespace legacy {\ninline int s() { return 1; }\n}\n"),
        ("b.h", "#pragma once\nnamespace legacy { namespace v1 {\n} }\n"),
        ("dep/d.h", D_H),
        ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n"),
    ];
    const USER: &[(&str, &str)] = &[
        ("a.h", "#pragma once\nnamespace legacy {\ninline int s() { return 1; }\n}\n"),
        ("b.h", "#pragma once\nnamespace legacy {\n}\n"),
        ("dep/d.h", D_H),
        ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n"),
    ];
    let r = run_once("fr4-p1-none", "stay legacy::s()\n", FILES, None);
    assert!(r.fold_error.is_none(), "{:?}", r.fold_error);
    assert!(
        r.rendered_refusals
            .iter()
            .any(|s| s.starts_with("refuse(inline_mismatch) b.h:2:20") && s.ends_with("pin none")),
        "{}",
        r.summary()
    );
    assert!(r.claim_notes.iter().any(|n| n.contains("remove this opening")), "{:?}", r.claim_notes);
    for &(k, text) in FILES {
        assert_eq!(r.actual_post[k], text.as_bytes(), "{k}");
    }
    let v = Variant {
        class: "C",
        name: "v10-user-action",
        policy: "stay legacy::s()\n",
        files: USER,
        views: None,
        include: &["a.h", "b.h", "d.h"],
        checks: S_CHECKS,
        first: &[],
        pre_ill_formed: false,
    };
    let rounds = run_variant(&v);
    assert_eq!(rounds.len(), 1, "{:?}", rounds[0].rendered_refusals);
}

const S_CHECKS: &[common::wraps_driver::Chk] = &[f("legacy::s()", "s")];
