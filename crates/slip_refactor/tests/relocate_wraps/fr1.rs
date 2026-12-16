//! The fixture tables from `relocate_wraps_fr1.rs` at `624f011ed`.

use crate::wraps_driver::{Variant, f, f_if};

const A_VARIANTS: &[Variant] = &[
    // F1 (`zz_f1`): `inline` written by a read-only macro, the stayer first. The
    // opening is `09` §9.3 row 2: `macro_body`, pinning the mover.
    Variant {
        class: "A",
        name: "a1-ro-inline-macro-stayer-first",
        policy: "stay legacy::s()\n",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define INL inline\n"),
            (
                "a.h",
                "#pragma once\n#include <cfg.h>\nINL namespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],

        pre_ill_formed: false,
    },
    // `p04b`: the same, the stayer last.
    Variant {
        class: "A",
        name: "a2-ro-inline-macro-stayer-last",
        policy: "stay legacy::s()\n",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define INL inline\n"),
            (
                "a.h",
                "#pragma once\n#include <cfg.h>\nINL namespace legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],

        pre_ill_formed: false,
    },
    // `p04c`: `inline` written by an OWNED macro: no M4 (the header is not the
    // file's bytes alone), the full wrap copies `INL namespace legacy {`.
    Variant {
        class: "A",
        name: "a3-owned-inline-macro-stayer-first",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define INL inline\nINL namespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],

        pre_ill_formed: false,
    },
    // A read-only macro writes only the closing brace.
    Variant {
        class: "A",
        name: "a4-ro-macro-closing-brace",
        policy: "stay legacy::s()\n",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define END_NS }\n"),
            (
                "a.h",
                "#pragma once\n#include <cfg.h>\nnamespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],

        pre_ill_formed: false,
    },
    // A nested opening written by a read-only macro inside a renamed root: the wrap
    // through it refuses `macro_body`.
    Variant {
        class: "A",
        name: "a5-ro-inline-macro-nested-opening",
        policy: "stay legacy::v1::s\n",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define INL inline\n"),
            (
                "a.h",
                "#pragma once\n#include <cfg.h>\nnamespace legacy {\ninline int m0() { return 0; }\nINL namespace v1 {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m"), f("legacy::m0()", "m0")],

        pre_ill_formed: false,
    },
    // The read-only `INL` is `inline` under `-DA` and empty otherwise: two views,
    // two writers (macro in one, file in the other).
    Variant {
        class: "A",
        name: "a6-ro-inline-macro-one-view",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "dep/cfg.h",
                "#pragma once\n#ifdef A\n#define INL inline\n#else\n#define INL\n#endif\n",
            ),
            (
                "h.h",
                "#pragma once\n#include <cfg.h>\nINL namespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
        // The two views open the block at two offsets (`INL` or `namespace`): the
        // fold reads two openings of one block and refuses the root, pinning the
        // mover (`include_split`, its reason for an opening that differs by view).
        pre_ill_formed: false,
    },
    // An owned macro writes the whole opening (`BEGIN_NS`), the stayer first: no M4,
    // the full wrap respells `namespace legacy {`.
    Variant {
        class: "A",
        name: "a7-owned-begin-ns-stayer-first",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\nBEGIN_NS\ninline int s() { return 0; }\ninline int m() { return 0; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],

        pre_ill_formed: false,
    },
    // A read-only `INL` on a root with no stayer: no header is respelled, so the
    // name (a file token) is renamed (`AllMovers` is not refused).
    Variant {
        class: "A",
        name: "a8-ro-inline-macro-all-movers",
        policy: "",
        files: &[
            ("dep/cfg.h", "#pragma once\n#define INL inline\n"),
            (
                "a.h",
                "#pragma once\n#include <cfg.h>\nINL namespace legacy {\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::m()", "m")],

        pre_ill_formed: false,
    },
    // Ruling 1, the invocation half of the chain: an owned macro invoked from a
    // read-only macro's body. Every token is spelled in an owned file, but the
    // opening is written through a read-only body, so it is not owned: the fold
    // refuses `macro_body` (a wrap could not be written there).
    Variant {
        class: "A",
        name: "a9-owned-macro-invoked-by-read-only-macro",
        policy: "stay legacy::s()\n",
        files: &[
            ("dep/ro.h", "#pragma once\n#define RO_OPEN BEGIN_NS\n"),
            (
                "a.h",
                "#pragma once\n#include <ro.h>\n#define BEGIN_NS namespace legacy {\nRO_OPEN\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],

        pre_ill_formed: false,
    },
];

const B_VARIANTS: &[Variant] = &[
    // WP-5217 R1: MAYBE expands to a declaration only under -DA.
    // The two views read both arms, so the macro-written opening has no
    // certified wrap across the conditional member run.
    Variant {
        class: "B",
        name: "b1-owned-macro-runs-two-views",
        policy: "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\n",
        files: &[
            (
                "h.h",
                "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n#ifdef A\n#define MAYBE inline int s2() { return 2; }\n#else\n#define MAYBE\n#endif\nBEGIN_NS\ninline int s1() { return 1; }\nMAYBE\ninline int s3() { return 3; }\nEND_NS\nBEGIN_NS\ninline int m() { return 0; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h"],
        checks: &[
            f("legacy::s1()", "s1"),
            f_if("legacy::s2()", "s2", "A"),
            f("legacy::s3()", "s3"),
            f("legacy::m()", "m"),
        ],

        pre_ill_formed: false,
    },
    // WP-5217 R1: the three views disagree on which optional members MID
    // and FIRST contribute. Both macro-written runs stay unedited.
    Variant {
        class: "B",
        name: "b2-owned-macro-runs-three-views-middle-member",
        policy: "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\nstay legacy::s4()\n",
        files: &[
            (
                "h.h",
                "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n#ifdef B\n#define MID inline int s2() { return 2; }\n#else\n#define MID\n#endif\n#ifdef A\n#define FIRST inline int s4() { return 4; }\n#else\n#define FIRST\n#endif\nBEGIN_NS\ninline int s1() { return 1; }\nMID\ninline int s3() { return 3; }\nFIRST\nEND_NS\nBEGIN_NS\ninline int m() { return 0; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
            ("c.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &["-DB"]), ("c.cpp", &[])]),
        include: &["h.h"],
        checks: &[
            f("legacy::s1()", "s1"),
            f_if("legacy::s2()", "s2", "B"),
            f("legacy::s3()", "s3"),
            f_if("legacy::s4()", "s4", "A"),
            f("legacy::m()", "m"),
        ],

        pre_ill_formed: false,
    },
    // WP-5217 R1: the file-written opening still has a conditional member
    // from MID. Strict placement refuses the cut after it.
    Variant {
        class: "B",
        name: "b3-mixed-runs-three-views-middle-member",
        policy: "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\n",
        files: &[
            (
                "h.h",
                "#pragma once\n#ifdef B\n#define MID inline int s2() { return 2; }\n#else\n#define MID\n#endif\nnamespace legacy {\ninline int m0() { return 0; }\ninline int s1() { return 1; }\nMID\ninline int s3() { return 3; }\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
            ("c.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &["-DB"]), ("c.cpp", &[])]),
        include: &["h.h"],
        checks: &[
            f("legacy::s1()", "s1"),
            f_if("legacy::s2()", "s2", "B"),
            f("legacy::s3()", "s3"),
            f("legacy::m0()", "m0"),
            f("legacy::m()", "m"),
        ],

        pre_ill_formed: false,
    },
    // WP-5217 R1: X names a stayer in one compile view and a mover in the
    // other. The cut after X remains unproved in the macro-written block.
    Variant {
        class: "B",
        name: "b4-owned-macro-member-stayer-or-mover-by-view",
        policy: "stay legacy::s1()\nstay legacy::s2()\n",
        files: &[
            (
                "h.h",
                "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n#ifdef A\n#define X inline int s2() { return 2; }\n#else\n#define X inline int m2() { return 2; }\n#endif\nBEGIN_NS\ninline int s1() { return 1; }\nX\nEND_NS\nBEGIN_NS\ninline int m() { return 0; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h"],
        checks: &[f("legacy::s1()", "s1"), f_if("legacy::s2()", "s2", "A"), f("legacy::m()", "m")],

        pre_ill_formed: false,
    },
];

const C_VARIANTS: &[Variant] = &[
    // F3 (`zz_f3`, `p22`): a block of stayers, mixed only for a skipped group, with
    // a stayer crossing a macro boundary: no mover to pin, so the root is kept whole.
    Variant {
        class: "C",
        name: "c1-no-mover-crossing-stayer",
        policy: "stay legacy::s()\nstay legacy::t()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\ninline int t() { return 0; }\n#ifdef NEVER\ninline int u() { return 0; }\n#endif\nPRE s() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::t()", "t")],

        pre_ill_formed: false,
    },
    // The same with a mover in the root: the crossing stayer pins it, and cures.
    Variant {
        class: "C",
        name: "c2-crossing-stayer-pins-root-mover",
        policy: "stay legacy::in::s()\nstay legacy::in::t()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\ninline int m() { return 0; }\nnamespace in {\ninline int t() { return 0; }\nPRE s() { return 0; }\n}\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[
            f("legacy::in::s()", "in::s"),
            f("legacy::in::t()", "in::t"),
            f("legacy::m()", "m"),
        ],

        pre_ill_formed: false,
    },
    // `move-conditional-split-refused` (fixture), until it converges.
    Variant {
        class: "C",
        name: "c3-conditional-split-fixture",
        policy: "stay legacy::s()\n",
        files: &[(
            "a.cpp",
            "#define FLAG 1\nnamespace legacy {\nconstexpr int m1() { return 0; }\nconstexpr int s() {\n#if FLAG\n  return 1;\n}\n#else\n  return 2;\n}\n#endif\nconstexpr int m2() { return 3; }\n}\n",
        )],
        views: None,
        include: &["a.cpp"],
        checks: &[f("legacy::s()", "s"), f("legacy::m1()", "m1"), f("legacy::m2()", "m2")],

        pre_ill_formed: false,
    },
    // An owned-macro expansion of stayers no wrap can serve, while another expansion
    // renames: the refusal pins that expansion's mover (from the basis).
    Variant {
        class: "C",
        name: "c4-owned-macro-unwrappable-expansion",
        policy: "stay legacy::s()\n",
        files: &[
            ("ns.h", "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n"),
            ("a.cpp", "#include \"ns.h\"\nBEGIN_NS\nint m() { return 1; }\nEND_NS\n"),
            (
                "b.cpp",
                "#include \"ns.h\"\nBEGIN_NS\n#if 1\nint s() {\n#else\nint other() {\n#endif\n  return 2;\n}\nEND_NS\n",
            ),
        ],
        views: None,
        include: &["a.cpp", "b.cpp"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],

        pre_ill_formed: false,
    },
    // The same where the movers of the renaming expansions are in two other TUs.
    Variant {
        class: "C",
        name: "c5-owned-macro-unwrappable-two-renaming-expansions",
        policy: "stay legacy::s()\n",
        files: &[
            ("ns.h", "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n"),
            ("a.cpp", "#include \"ns.h\"\nBEGIN_NS\nint m() { return 1; }\nEND_NS\n"),
            (
                "c.cpp",
                "#include \"ns.h\"\nBEGIN_NS\nint m3() { return 1; }\nint s3() { return 3; }\nEND_NS\n",
            ),
            (
                "b.cpp",
                "#include \"ns.h\"\nBEGIN_NS\n#if 1\nint s() {\n#else\nint other() {\n#endif\n  return 2;\n}\nEND_NS\n",
            ),
        ],
        views: None,
        include: &["a.cpp", "c.cpp", "b.cpp"],
        checks: &[
            f("legacy::s()", "s"),
            f("legacy::m()", "m"),
            f("legacy::m3()", "m3"),
            f("legacy::s3()", "s3"),
        ],

        pre_ill_formed: false,
    },
    // Ruling 3 in the fold: an inexact owned macro with one expansion of movers
    // (it renames) and one of stayers, mixed only for a skipped group (no mover to
    // pin). That root is kept whole, and the basis holds no refusal that pins
    // nothing (the driver checks every basis refusal).
    Variant {
        class: "C",
        name: "c6-inexact-macro-no-mover-expansion",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define BEGIN_NS namespace __attribute__((visibility(\"default\"))) legacy {\n#define END_NS }\nBEGIN_NS\ninline int m() { return 1; }\nEND_NS\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nBEGIN_NS\ninline int s() { return 2; }\n#ifdef NEVER\ninline int t() { return 3; }\n#endif\nEND_NS\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],

        pre_ill_formed: false,
    },
];

const D_VARIANTS: &[Variant] = &[
    // F4 (`zz_f4`): an owned macro writes an attribute into the header: `macro_body`.
    Variant {
        class: "D",
        name: "d1-owned-macro-header-attribute",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define BEGIN_NS namespace __attribute__((visibility(\"hidden\"))) legacy {\n#define END_NS }\nBEGIN_NS\nint m() { return 1; }\nint s() { return 2; }\nint m2() { return 3; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],

        pre_ill_formed: false,
    },
    // The attribute after the name (GNU form).
    Variant {
        class: "D",
        name: "d2-owned-macro-header-attribute-after-name",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define BEGIN_NS namespace legacy __attribute__((visibility(\"hidden\"))) {\n#define END_NS }\nBEGIN_NS\nint m() { return 1; }\nint s() { return 2; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],

        pre_ill_formed: false,
    },
    // An inexact header in one expansion of the macro, the stayers in another: every
    // renaming expansion refuses (the macro would need respelling where it wraps).
    Variant {
        class: "D",
        name: "d3-owned-macro-inexact-stayers-elsewhere",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "ns.h",
                "#pragma once\n#define BEGIN_NS namespace __attribute__((visibility(\"default\"))) legacy {\n#define END_NS }\n",
            ),
            ("a.cpp", "#include \"ns.h\"\nBEGIN_NS\nint m() { return 1; }\nEND_NS\n"),
            ("b.cpp", "#include \"ns.h\"\nBEGIN_NS\nint s() { return 2; }\nEND_NS\n"),
        ],
        views: None,
        include: &["a.cpp", "b.cpp"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],

        pre_ill_formed: false,
    },
    // N3: an exact owned header with `inline` keeps it in both halves.
    Variant {
        class: "D",
        name: "d4-owned-macro-inline-header",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define BEGIN_NS inline namespace legacy {\n#define END_NS }\nBEGIN_NS\ninline int m() { return 1; }\ninline int s() { return 2; }\ninline int m2() { return 3; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],

        pre_ill_formed: false,
    },
    // F5 (`zz_f5`): a directive inside the copied header range: `directive`.
    Variant {
        class: "D",
        name: "d5-directive-in-header",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define X 1\nnamespace legacy\n#pragma push_macro(\"X\")\n#undef X\n#define X 2\n{\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#pragma pop_macro(\"X\")\nstatic_assert(X == 1);\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],

        pre_ill_formed: false,
    },
    // `_Pragma` in the header range: a directive written inline.
    Variant {
        class: "D",
        name: "d6-pragma-operator-in-header",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy _Pragma(\"clang diagnostic push\") {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n_Pragma(\"clang diagnostic pop\")\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],

        pre_ill_formed: false,
    },
    // A directive only in a nested opening's header.
    Variant {
        class: "D",
        name: "d7-directive-in-nested-header",
        policy: "stay legacy::in::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int m0() { return 0; }\nnamespace in\n#define Y 1\n{\ninline int m() { return 0; }\ninline int s() { return Y; }\n}\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[
            f("legacy::in::s()", "in::s"),
            f("legacy::in::m()", "in::m"),
            f("legacy::m0()", "m0"),
        ],

        pre_ill_formed: false,
    },
    // A `#` in a comment or string of the header is no directive: copied.
    Variant {
        class: "D",
        name: "d8-hash-in-header-comment",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace /* not a # directive */ [[deprecated(\"#x\")]] legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],

        pre_ill_formed: false,
    },
    // A comment line of the header that begins with `#`: `slip_kiln`'s interim
    // directive test (`ranges::touches_directive`, WP-084) reads it as a directive
    // line and refuses the name token's site, conservatively and curably.
    Variant {
        class: "D",
        name: "d8b-hash-starting-a-comment-line",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace /* not a\n# directive */ legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],

        pre_ill_formed: false,
    },
    // An owned macro writing a nested-form header `namespace legacy::in {`.
    Variant {
        class: "D",
        name: "d9-owned-macro-nested-form-header",
        policy: "stay legacy::in::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define BEGIN_NS namespace legacy::in {\n#define END_NS }\nBEGIN_NS\ninline int m() { return 1; }\ninline int s() { return 2; }\ninline int m2() { return 3; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::in::s()", "in::s"), f("legacy::in::m()", "in::m")],

        pre_ill_formed: false,
    },
    // An owned macro writing only the name (`#define NSNAME legacy`): the header is
    // copied, the invocation respelled.
    Variant {
        class: "D",
        name: "d10-owned-name-macro-mixed",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define NSNAME legacy\nnamespace [[deprecated]] NSNAME {\ninline int m() { return 1; }\ninline int s() { return 2; }\ninline int m2() { return 3; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],

        pre_ill_formed: false,
    },
    // The same macro writing an attribute after the name: `macro_body`.
    Variant {
        class: "D",
        name: "d11-owned-name-macro-with-attribute",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define NSNAME legacy __attribute__((visibility(\"hidden\")))\nnamespace NSNAME {\ninline int m() { return 1; }\ninline int s() { return 2; }\ninline int m2() { return 3; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],

        pre_ill_formed: false,
    },
    // Ruling 4, a header token that is a macro: `SEP` expands to `::`, so the
    // owned macro writes `namespace legacy::v1 {` through a second macro. The
    // header is not exactly `[inline] namespace name {` as the macro spells it
    // (respelling it without `SEP` would write `namespace acme v1 {`): refused.
    Variant {
        class: "D",
        name: "d12-owned-macro-header-through-a-separator-macro",
        policy: "stay legacy::v1::s\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define SEP ::\n#define BEGIN_NS namespace legacy SEP v1 {\n#define END_NS }\nBEGIN_NS\ninline int s() { return 1; }\ninline int m() { return 2; }\nEND_NS\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::v1::s()", "v1::s"), f("legacy::v1::m()", "v1::m")],

        pre_ill_formed: false,
    },
];

const F6_VARIANTS: &[Variant] = &[
    // `zz_f6`: the `inline` opening is owned and stays, the plain one moves.
    Variant {
        class: "F6",
        name: "f6a-inline-owned-stays",
        policy: "stay legacy::v1::s\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],

        pre_ill_formed: false,
    },
    // The `inline` opening in a read-only file.
    Variant {
        class: "F6",
        name: "f6b-inline-readonly",
        policy: "",
        files: &[
            (
                "dep/a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int d() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include <a.h>\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::m()", "m")],

        pre_ill_formed: false,
    },
    // The `inline` opening in a dependency the migration owns none of (another
    // root directory, read-only).
    Variant {
        class: "F6",
        name: "f6c-inline-in-dependency-tree",
        policy: "",
        files: &[
            (
                "dep/lib/v.h",
                "#pragma once\nnamespace legacy { inline namespace v1 { struct D {}; } }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include <lib/v.h>\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::m()", "m")],

        pre_ill_formed: false,
    },
    // Nested two levels deep: `legacy::a::v1`.
    Variant {
        class: "F6",
        name: "f6d-nested-two-levels",
        policy: "stay legacy::a::v1::s\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { namespace a { inline namespace v1 {\ninline int s() { return 1; }\n} } }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace a { namespace v1 {\ninline int m() { return 2; }\n} } }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::a::v1::s()", "a::s"), f("legacy::a::v1::m()", "a::m")],

        pre_ill_formed: false,
    },
    // The `inline` opening moves and the plain one stays (the reversed shape).
    Variant {
        class: "F6",
        name: "f6e-inline-moves-plain-stays",
        policy: "stay legacy::v1::s\n",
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

        pre_ill_formed: false,
    },
    // The `inline` opening after the plain one: ill-formed C++ before Slip runs.
    Variant {
        class: "F6",
        name: "f6f-inline-after-plain",
        policy: "stay legacy::v1::s\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { namespace v1 {\ninline int s() { return 1; }\n} }\n",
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

        pre_ill_formed: true,
    },
    // `inline` only in one `-D` view.
    Variant {
        class: "F6",
        name: "f6g-inline-in-one-view",
        policy: "stay legacy::v1::s\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#ifdef A\n#define INL inline\n#else\n#define INL\n#endif\nnamespace legacy { INL namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "v1::s"), f("legacy::v1::m()", "v1::m")],
        // WP-193 K3 reading guard catches the inline-flag disagreement across views at the fold.
        pre_ill_formed: false,
    },
];

pub(super) fn cases() -> impl Iterator<Item = &'static Variant<'static>> {
    [A_VARIANTS, B_VARIANTS, C_VARIANTS, D_VARIANTS, F6_VARIANTS, DIRECT].into_iter().flatten()
}

const PLAIN_FILES: &[(&str, &str)] = &[
    (
        "h.h",
        "#pragma once\n#ifdef A\n#define MAYBE inline int s2() { return 2; }\n#else\n#define MAYBE\n#endif\nnamespace legacy {\ninline int s1() { return 1; }\nMAYBE\ninline int s3() { return 3; }\ninline int m() { return 0; }\n}\n",
    ),
    ("a.cpp", "#include \"h.h\"\n"),
    ("b.cpp", "#include \"h.h\"\n"),
];

const PLAIN_INLINE: &[(&str, &str)] = &[
    (
        "a.h",
        "#pragma once\ninline namespace legacy {\ninline int m() { return 1; }\ninline int s() { return 2; }\ninline int m2() { return 3; }\n}\n",
    ),
    ("a.cpp", "#include \"a.h\"\n"),
];

const DIRECT: &[Variant] = &[
    Variant {
        class: "FR1",
        name: "fr1-p04c-exact",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define INL inline\nINL namespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "F2",
        // WP-5217 R1 applies to the conditional member even with a spelled opening.
        name: "fr1-f2-plain-two-views",
        policy: B_VARIANTS[0].policy,
        files: PLAIN_FILES,
        views: B_VARIANTS[0].views,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "N3",
        name: "fr1-n3-plain-inline",
        policy: D_VARIANTS[3].policy,
        files: PLAIN_INLINE,
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "FR1",
        name: "fr1-p08",
        policy: "stay legacy::s()\n",
        files: &[
            ("dep/ro.def", "inline int d1() { return 1; }\n"),
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#include <ro.def>\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "FR1",
        name: "fr1-p08b",
        policy: "",
        files: &[
            ("dep/ro1.def", "inline int d1() { return 1; }\n"),
            ("dep/ro2.def", "inline int d2() { return 2; }\n"),
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#include <ro1.def>\n#include <ro2.def>\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
];
