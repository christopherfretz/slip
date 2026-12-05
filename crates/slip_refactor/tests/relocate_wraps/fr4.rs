//! The fixture tables from `relocate_wraps_fr4.rs` at `624f011ed`.

use crate::wraps_driver::{Variant, f, f_if};

const A_H: &str =
    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n";

const C_H: &str =
    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n";

const D_H: &str =
    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n";

const B_H_IFDEF: &str = "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n";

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
        policy: "stay legacy::v1::s\n",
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

        pre_ill_formed: false,
    },
    // q4d2 (MF-D1): both observers see the culprit; `a.cpp` pins `m`, and fix
    // round 3's `b.cpp` `pin none` absorbed that pin in the join.
    Variant {
        class: "C",
        name: "q4d2-plain-reopening-only-mover-in-one-observer",
        policy: "stay legacy::v1::s\n",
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

        pre_ill_formed: false,
    },
    // v1 (own): the mover hidden by an `#if` on a value (`-DLEVEL=2` against
    // `-DLEVEL=1`), the q4g order.
    Variant {
        class: "C",
        name: "v1-mover-hidden-by-if-value",
        policy: "stay legacy::v1::s\n",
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

        pre_ill_formed: false,
    },
    // v2 (own): the mover's declaration is a command-line macro's replacement
    // list (`-DMDECL=...` in one view, `-DMDECL=` in the other).
    Variant {
        class: "C",
        name: "v2-mover-from-command-line-macro",
        policy: "stay legacy::v1::s\n",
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

        pre_ill_formed: false,
    },
    // v3 (own): the mover's guard is defined by a header only `a.cpp` includes;
    // no `-D` at all.
    Variant {
        class: "C",
        name: "v3-mover-guard-from-header-one-tu-includes",
        policy: "stay legacy::v1::s\n",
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

        pre_ill_formed: false,
    },
    // v4 (own): two culprit openings, each in the observer that parses no mover
    // of it: `e.h` in `a.cpp` (its mover is `#ifndef A`), `b.h` in `b.cpp`.
    Variant {
        class: "C",
        name: "v4-two-culprits-in-different-observers",
        policy: "stay legacy::v1::s\n",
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

        pre_ill_formed: false,
    },
    // v5 (own): three observers; only `c.cpp`, which parses no mover of `b.h`,
    // sees `b.h` land in `acme` first. Its pins are the root's movers over every
    // observer (`m` from `-DA`, `n` from `-DB`).
    Variant {
        class: "C",
        name: "v5-three-observers-culprit-in-the-moverless-one",
        policy: "stay legacy::v1::s\n",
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

        pre_ill_formed: false,
    },
    // v6 (own): three observers, the q4d2 shape: each of two observers parses one
    // mover of the culprit, the third none; every observer's refusal pins, the
    // third's from the basis, and the join is their union.
    Variant {
        class: "C",
        name: "v6-three-observers-each-pins-the-join-unions",
        policy: "stay legacy::v1::s\n",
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

        pre_ill_formed: false,
    },
    // v7 (own, control): a root with a mover in neither observer: nothing in `b.h`
    // moves, its root is kept, and nothing is refused or written there. Fix round
    // 5 (ruling 1): `c.h`'s inline extension is unknown (`kiln/written-inline`),
    // a culprit under one answer: it pins `m3`, which cures.
    Variant {
        class: "C",
        name: "v7-root-with-no-mover-in-any-observer",
        policy: "stay legacy::v1::s\nstay legacy::v1::t\n",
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

        pre_ill_formed: false,
    },
];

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

        pre_ill_formed: false,
    },
    // q2mb (SF-D2): a middle component of a nested opening becomes a macro. D2
    // (only `op.decl`'s name in the set): accepted, post `no member named 'mid'`.
    Variant {
        class: "D",
        name: "q2mb-middle-component-becomes-macro",
        policy: "stay legacy::mid::v1::s\n",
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

        pre_ill_formed: false,
    },
];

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

        pre_ill_formed: false,
    },
];

pub(super) fn cases() -> impl Iterator<Item = &'static Variant<'static>> {
    [MF_D1_VARIANTS, SF_D_VARIANTS, PASS1_VARIANTS, DIRECT].into_iter().flatten()
}

const Q7_CHECKS: &[crate::wraps_driver::Chk] =
    &[f("legacy::v1::s()", "s"), f_if("legacy::v1::m()", "m", "A")];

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

const NONE_CHECKS: &[crate::wraps_driver::Chk] =
    &[f("legacy::v1::s()", "s"), f("legacy::v1::m3()", "m3")];

const S_CHECKS: &[crate::wraps_driver::Chk] = &[f("legacy::s()", "s")];

const P1_NONE_FILES: &[(&str, &str)] = &[
    ("a.h", "#pragma once\nnamespace legacy {\ninline int s() { return 1; }\n}\n"),
    ("b.h", "#pragma once\nnamespace legacy { namespace v1 {\n} }\n"),
    ("dep/d.h", D_H),
    ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n"),
];

const DIRECT: &[Variant] = &[
    Variant {
        class: "C",
        name: "q7-q4d2-user-action-applied",
        policy: "stay legacy::v1::s\n",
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

        pre_ill_formed: false,
    },
    Variant {
        class: "C",
        name: "fr4-none",
        policy: "stay legacy::v1::s\n",
        files: NONE_FILES,
        views: None,
        include: &["a.h", "b.h", "c.h"],
        checks: NONE_CHECKS,
        pre_ill_formed: false,
    },
    Variant {
        class: "C",
        name: "fr4-none-user",
        policy: "stay legacy::v1::s\n",
        files: NONE_FILES_USER,
        views: None,
        include: &["a.h", "b.h", "c.h"],
        checks: NONE_CHECKS,
        pre_ill_formed: false,
    },
    Variant {
        class: "C",
        name: "fr4-p1-none",
        policy: "stay legacy::s()\n",
        files: P1_NONE_FILES,
        views: None,
        include: &["a.h", "b.h", "d.h"],
        checks: S_CHECKS,

        pre_ill_formed: false,
    },
];
