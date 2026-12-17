//! The fixture tables from `relocate_wraps_fr6.rs` at `624f011ed`.

use crate::wraps_driver::{Chk, Variant, f, f_if};

const O_H: &str =
    "#pragma once\nnamespace legacy { inline namespace v1 { inline int s() { return 1; } } }\n";

const PASS1_RESIDUAL_VARIANTS: &[Variant] = &[
    // p1ra: A (o.h first) sees b.h's `inline namespace v1` as an extension
    // (Unknown) holding m; B (no o.h) sees it as the first declaration (Inline)
    // holding n, and does not refuse. Before FIXP1 this took 3 rounds; now 1 cure round.
    Variant {
        class: "E",
        name: "p1ra-readonly-first-local-movers-other-observer-silent",
        policy: "",
        files: &[
            ("dep/o.h", O_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#else\ninline int n() { return 5; }\n#endif\n} }\n",
            ),
            ("chk.h", "#ifdef A\n#include <o.h>\n#endif\n#include \"b.h\"\n"),
            ("a.cpp", "#include <o.h>\n#include \"b.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["chk.h"],
        checks: &[f_if("legacy::v1::m()", "v1::m", "A"), f_if("legacy::v1::n()", "v1::n", "NOTA")],

        pre_ill_formed: false,
    },
    // p1rb: the root's other mover w only in B; A's opening local mover m.
    // Before FIXP1 this took 3 rounds; now 1 cure round.
    Variant {
        class: "E",
        name: "p1rb-readonly-first-root-mover-other-observer",
        policy: "",
        files: &[
            ("dep/o.h", O_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy {\n#ifdef A\ninline namespace v1 { inline int m() { return 2; } }\n#else\ninline int w() { return 9; }\n#endif\n}\n",
            ),
            ("chk.h", "#ifdef A\n#include <o.h>\n#endif\n#include \"b.h\"\n"),
            ("a.cpp", "#include <o.h>\n#include \"b.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["chk.h"],
        checks: &[f_if("legacy::v1::m()", "v1::m", "A"), f_if("legacy::w()", "w", "NOTA")],

        pre_ill_formed: false,
    },
    // p1rc: both observers include o.h; the opening holds m in A, n in B, and a
    // second opening of v1 in another file holds q in B only.
    // Before FIXP1 this took 2 cure rounds; now 1 cure round.
    Variant {
        class: "E",
        name: "p1rc-readonly-first-two-openings",
        policy: "",
        files: &[
            ("dep/o.h", O_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#else\ninline int n() { return 5; }\n#endif\n} }\n",
            ),
            (
                "c.h",
                "#pragma once\nnamespace legacy { namespace v1 { inline int q() { return 6; } } }\n",
            ),
            ("chk.h", "#include <o.h>\n#include \"b.h\"\n#include \"c.h\"\n"),
            ("a.cpp", "#include <o.h>\n#include \"b.h\"\n"),
            ("b.cpp", "#include <o.h>\n#include \"b.h\"\n#include \"c.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["chk.h"],
        checks: &[
            f_if("legacy::v1::m()", "v1::m", "A"),
            f_if("legacy::v1::n()", "v1::n", "NOTA"),
            f_if("legacy::v1::q()", "v1::q", "NOTA"),
        ],

        pre_ill_formed: false,
    },
];

const CROSS_OBSERVER_TILING: &[Variant] = &[
    // k1a: a stayer under `#ifdef A`, between two movers.
    // View B skips `#ifdef A` holding the plain inline function definition
    // `inline int s() { return 3; }`. Kiln WP-5400 (Kiln -1883) certifies such arms,
    // so H2 admits the cut after `#endif` without A6 and the row wraps in round 1
    // (Kiln WP-5350's `DeclarationBraces` check refused that cut before it).
    Variant {
        class: "Q10",
        name: "k1a-ifdef-stayer-between-movers",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int m() { return 1; }\n#ifdef A\ninline int s() { return 3; }\n#endif\ninline int n() { return 4; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["a.h"],
        checks: &[f("legacy::m()", "m"), f_if("legacy::s()", "s", "A"), f("legacy::n()", "n")],

        pre_ill_formed: false,
    },
    // k1b: `#ifdef A` / `#else`, with a stayer in one branch and a mover in the other.
    // Each view skips one arm holding a plain inline function definition, which
    // Kiln WP-5400 (Kiln -1883) certifies, so the cuts around the chain are
    // checked without A6. View B's skipped `#ifdef A` arm holds the stayer `s`, so
    // `s` is in no member run and its smallest checked enclosing span is the whole
    // `#ifdef A`/`#else`/`#endif` chain. That chain also holds the mover `t` in its
    // `#else` arm, so rule H-F refuses `stay_not_honoured` once, pinning only
    // `legacy::t()`; with `t` kept, the chain is a run of stayers and round 2 wraps.
    Variant {
        class: "Q10",
        name: "k1b-ifdef-else-stayer-vs-mover",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int m() { return 1; }\n#ifdef A\ninline int s() { return 3; }\n#else\ninline int t() { return 2; }\n#endif\ninline int n() { return 4; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["a.h"],
        checks: &[f("legacy::m()", "m"), f_if("legacy::s()", "s", "A"), f("legacy::n()", "n")],

        pre_ill_formed: false,
    },
    // WP-5217 R1: TWO emits two members (including a stayer) under -DA
    // and one member otherwise. The cut after TWO requires a proof for
    // both arms, so the reducer holds m, m2 and n together.
    Variant {
        class: "Q10",
        name: "k1c-macro-two-members-vs-one",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#ifdef A\n#define TWO inline int m2() { return 2; } inline int s() { return 3; }\n#else\n#define TWO inline int m2() { return 2; }\n#endif\nnamespace legacy {\ninline int m() { return 1; }\nTWO\ninline int n() { return 4; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["a.h"],
        checks: &[
            f("legacy::m()", "m"),
            f("legacy::m2()", "m2"),
            f_if("legacy::s()", "s", "A"),
            f("legacy::n()", "n"),
        ],

        pre_ill_formed: false,
    },
    // WP-5217 R1 also refuses after a macro-written linkage block when
    // the two arms contribute different members.
    Variant {
        class: "Q10",
        name: "k1d-macro-linkage-block-two-vs-one",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#ifdef A\n#define BLK extern \"C++\" { inline int m2() { return 2; } inline int s() { return 3; } }\n#else\n#define BLK extern \"C++\" { inline int m2() { return 2; } }\n#endif\nnamespace legacy {\ninline int m() { return 1; }\nBLK\ninline int n() { return 4; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["a.h"],
        checks: &[
            f("legacy::m()", "m"),
            f("legacy::m2()", "m2"),
            f_if("legacy::s()", "s", "A"),
            f("legacy::n()", "n"),
        ],

        pre_ill_formed: false,
    },
    // k1e: a written linkage block whose second member is under `#ifdef A` (a stayer).
    Variant {
        class: "Q10",
        name: "k1e-linkage-block-ifdef-stayer",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int m() { return 1; }\nextern \"C++\" {\ninline int m2() { return 2; }\n#ifdef A\ninline int s() { return 3; }\n#endif\n}\ninline int n() { return 4; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["a.h"],
        checks: &[
            f("legacy::m()", "m"),
            f("legacy::m2()", "m2"),
            f_if("legacy::s()", "s", "A"),
            f("legacy::n()", "n"),
        ],

        pre_ill_formed: false,
    },
];

pub(super) fn rows() -> impl Iterator<Item = String> {
    [PASS1_RESIDUAL_VARIANTS, CROSS_OBSERVER_TILING, DIRECT, HM_SHAPES, PLACEMENT]
        .into_iter()
        .flatten()
        .map(crate::wraps_driver::observe)
        .chain(REBUILT.iter().map(|(case, rebuilt)| {
            if case.name == "fr6-rebuilt-unjudged" {
                unjudged_row(case, rebuilt)
            } else {
                crate::wraps_driver::observe_rebuilt(case, rebuilt)
            }
        }))
}

fn unjudged_row(case: &Variant<'_>, rebuilt: &[&str]) -> String {
    crate::wraps_driver::assert_pre_clang(case);
    let error = crate::common::migrate_driver::run_inline_case_wraps(
        case.name,
        crate::wraps_driver::rule(),
        case.policy,
        case.files,
        &[],
        "verified",
        &[],
        case.views,
        slip_reduce::fold::Wraps::Unwired,
        rebuilt,
    )
    .expect_err("the earlier H-M guard must refuse this keyless rebuilt unit");
    let message = error.to_string();
    let (diagnostic, location) = message.split_once("root opening at ").unwrap();
    let (scratch, detail) = location.split_once("/gen/u.h:2:1").unwrap();
    let root = error.input_root().expect("the failed pipeline retains its input tree");
    assert_eq!(std::path::Path::new(scratch), root, "the diagnostic names this run's input tree");
    format!(
        "{}\t{}\tmap-refused\t{diagnostic}root opening at gen/u.h:2:1{detail}",
        case.class, case.name,
    )
}

const RA_A1: &str = concat!(
    "namespace legacy {\n",
    "int m1() { return 1; }\n",
    "int s1() { return 2; }\n",
    "int m2() { return 3; }\n",
    "#if 1\n",
    "int s2() {\n",
    "#else\n",
    "int other() {\n",
    "#endif\n",
    "  return 4;\n",
    "}\n",
    "}\n",
    "namespace legacy {\n",
    "int good() { return 9; }\n",
    "}\n",
);

const RA_A2: &str = concat!(
    "namespace legacy {\n",
    "int m0() { return 0; }\n",
    "int s1() { return 1; }\n",
    "extern \"C++\" {\n",
    "  int s2() { return 2; }\n",
    "  int m1() { return 3; }\n",
    "}\n",
    "}\n",
);

const RA_A3: &str = concat!(
    "#define VIS __attribute__((visibility(\"hidden\")))\n",
    "namespace VIS legacy {\n",
    "int m1() { return 1; }\n",
    "#undef VIS\n",
    "#define VIS __attribute__((deprecated))\n",
    "int s1() { return 2; }\n",
    "int m2() { return 3; }\n",
    "}\n",
);

const RA_A4: &str = concat!(
    "namespace legacy {\n",
    "int m0() { return 0; }\n",
    "int s0() { return 1; }\n",
    "namespace sub {\n",
    "int m1() { return 2; }\n",
    "#if 1\n",
    "int s1() {\n",
    "#else\n",
    "int other() {\n",
    "#endif\n",
    "  return 3;\n",
    "}\n",
    "}\n",
    "}\n",
);

const RA_A5: &str = concat!(
    "namespace legacy {\n",
    "int s1() { return 1; }\n",
    "int m1() { return 2; }\n",
    "#if 1\n",
    "int s2() {\n",
    "#else\n",
    "int other() {\n",
    "#endif\n",
    "  return 3;\n",
    "}\n",
    "}\n",
);

const RA_A6: &str = concat!(
    "#include <d.h>\n",
    "namespace legacy {\n",
    "int m0() { return 0; }\n",
    "int s() { return 1; }\n",
    "namespace v1 {\n",
    "int m1() { return 2; }\n",
    "}\n",
    "}\n",
);

const RA_DEP6: &str = "#pragma once\nnamespace acme { inline namespace v1 { int d(); } }\n";

const RA_A7: &str = concat!(
    "#include <d.h>\n",
    "namespace legacy {\n",
    "int m0() { return 0; }\n",
    "int s() { return 1; }\n",
    "int m1() { return 2; }\n",
    "}\n",
);

const RA_DEP7: &str = "#pragma once\ninline namespace acme { int d(); }\n";

const RA_H8: &str = concat!(
    "#pragma once\n",
    "#define PAIR inline int s2() { return 2; } inline int m2() { return 3; }\n",
    "namespace legacy {\n",
    "inline int m0() { return 0; }\n",
    "inline int s1() { return 1; }\n",
    "#ifdef A\n",
    "PAIR\n",
    "#endif\n",
    "inline int m1() { return 4; }\n",
    "}\n",
);

const WIRED_MACRO: &[(&str, &str)] = &[
    ("dep/u.h", "#pragma once\ninline int use_stayers() { return legacy::s1() + legacy::s2(); }\n"),
    (
        "a.cpp",
        concat!(
            "#define PAIR inline int s2() { return 2; } inline int m1() { return 10; }\n",
            "namespace legacy {\n",
            "inline int m0() { return 0; }\n",
            "inline int s1() { return 1; }\n",
            "inline int m2() { return 20; }\n",
            "PAIR\n",
            "inline int m3() { return 30; }\n",
            "}\n",
            "#include \"dep/u.h\"\n",
            "int main_check() { return use_stayers(); }\n",
        ),
    ),
];

const WIRED_INCLUDE: &[(&str, &str)] = &[
    ("dep/u.h", "#pragma once\ninline int use_stayers() { return legacy::s1() + legacy::s2(); }\n"),
    ("inc.h", "inline int s2() { return 2; }\ninline int m1() { return 10; }\n"),
    (
        "a.cpp",
        concat!(
            "namespace legacy {\n",
            "inline int m0() { return 0; }\n",
            "inline int s1() { return 1; }\n",
            "inline int m2() { return 20; }\n",
            "#include \"inc.h\"\n",
            "inline int m3() { return 30; }\n",
            "}\n",
            "#include \"dep/u.h\"\n",
            "int main_check() { return use_stayers(); }\n",
        ),
    ),
];

const WIRED_INCLUDE_R2: &[(&str, &str)] = &[
    ("dep/u.h", "#pragma once\ninline int use_stayers() { return legacy::s1() + legacy::s2(); }\n"),
    ("inc.h", "inline int s2() { return 2; }\ninline int m1() { return 10; }\n"),
    (
        "a.cpp",
        concat!(
            "namespace legacy {\n",
            "inline int m0() { return 0; }\n",
            "inline int s1() { return 1; }\n",
            "inline int m2() { return 20; }\n",
            "#include \"inc.h\"\n",
            "inline int m3() { return 30; }\n",
            "}\n",
            "#include \"dep/u.h\"\n",
            "int main_check() { return use_stayers(); }\n",
        ),
    ),
];

const WP250_H: &str = "namespace a::b {\ninline int x() { return 0; }\n}\n";
const WP250_A: &str = "#include \"h.h\"\n\
        namespace legacy {\nnamespace a { namespace b { inline int t() { return 1; } } }\n}\n\
        namespace legacy {\n#include \"h.h\"\ninline int m() { return 2; }\n}\n";
const WP250: &[(&str, &str)] = &[("h.h", WP250_H), ("a.cpp", WP250_A)];

const HM_INCLUDE: &[(&str, &str)] = &[
    ("inc.h", "inline int s() { return 1; }\n"),
    (
        "a.cpp",
        "namespace legacy {\ninline int m1() { return 0; }\n#include \"inc.h\"\ninline int m2() { return 2; }\n}\n",
    ),
];

const PLACEMENT_LINKAGE: &[(&str, &str)] = &[(
    "a.cpp",
    "extern \"C\" {\nnamespace legacy {\ninline int m() { return 1; }\ninline int s() { return 2; }\n}\n}\n",
)];

const DIRECT: &[Variant] = &[
    Variant {
        class: "RA",
        name: "fr6-ra1-cond-split",
        policy: "stay legacy::s1()\nstay legacy::s2()\n",
        files: &[("a.cpp", RA_A1)],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "RA",
        name: "fr6-ra2-linkage",
        policy: "stay legacy::s1()\nstay legacy::s2()\n",
        files: &[("a.cpp", RA_A2)],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "RA",
        name: "fr6-ra3-directive",
        policy: "stay legacy::s1()\n",
        files: &[("a.cpp", RA_A3)],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "RA",
        name: "fr6-ra4-nested",
        policy: "stay legacy::s0()\nstay legacy::sub::s1()\n",
        files: &[("a.cpp", RA_A4)],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "RA",
        name: "fr6-ra5-m4-first-partial",
        policy: "stay legacy::s1()\nstay legacy::s2()\n",
        files: &[("a.cpp", RA_A5)],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "RA",
        name: "fr6-ra6-pass1a-inline",
        policy: "stay legacy::s()\n",
        files: &[("dep/d.h", RA_DEP6), ("a.cpp", RA_A6)],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "RA",
        name: "fr6-ra7-blocks-refusal",
        policy: "stay legacy::s()\n",
        files: &[("dep/d.h", RA_DEP7), ("a.cpp", RA_A7)],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "RA",
        name: "fr6-ra8-skipped-group",
        policy: "stay legacy::s1()\nstay legacy::s2()\n",
        files: &[("h.h", RA_H8), ("a.cpp", "#include \"h.h\"\n"), ("b.cpp", "#include \"h.h\"\n")],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "FR6",
        name: "fr6-wired-macro-loop",
        policy: "stay legacy::s1()\nstay legacy::s2()\n",
        files: WIRED_MACRO,
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "FR6",
        name: "fr6-wired-inc-loop",
        policy: "stay legacy::s1()\nstay legacy::s2()\n",
        files: WIRED_INCLUDE,
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "FR6",
        name: "fr6-wired-inc-r2",
        policy: "stay legacy::s1()\nstay legacy::s2()\n",
        files: WIRED_INCLUDE_R2,
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "FR6",
        name: "fr6-hm-gap-wp250-loop",
        policy: "",
        files: WP250,
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "FR6",
        name: "fr6-hm-member-include-stayer",
        policy: "stay legacy::s()\n",
        files: HM_INCLUDE,
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "FR6",
        name: "fr6-placement-linkage",
        policy: "stay legacy::s()\n",
        files: PLACEMENT_LINKAGE,
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "P2-2",
        name: "fr6-p2-2-directive-only-control",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace ext { constexpr int E = 7; }\nnamespace legacy { using namespace ::ext; }\nnamespace legacy { constexpr int M = E; }\n",
        )],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
];

const HM_SHAPES: &[Variant] = &[
    Variant {
        class: "H-M",
        name: "fr6-hm-m3-middle",
        policy: "stay legacy::s()\n",
        files: &[(
            "a.cpp",
            "namespace legacy {\nint m1() { return 1; }\nint s() { return 2; }\nint m2() { return 3; }\n}\n",
        )],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "H-M",
        name: "fr6-hm-m4-first",
        policy: "stay legacy::s()\n",
        files: &[(
            "a.cpp",
            "namespace legacy {\nint s() { return 1; }\nint m() { return 2; }\n}\n",
        )],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "H-M",
        name: "fr6-hm-m4-last",
        policy: "stay legacy::s()\n",
        files: &[(
            "a.cpp",
            "namespace legacy {\nint m() { return 1; }\nint s() { return 2; }\n}\n",
        )],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "H-M",
        name: "fr6-hm-m4-first-mid-last",
        policy: "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\n",
        files: &[(
            "a.cpp",
            "namespace legacy {\nint s1() { return 1; }\nint m1() { return 2; }\nint s2() { return 3; }\nint m2() { return 4; }\nint s3() { return 5; }\n}\n",
        )],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "H-M",
        name: "fr6-hm-nested-chain",
        policy: "stay legacy::a::b::s()\n",
        files: &[(
            "a.cpp",
            "namespace legacy {\nnamespace a {\nnamespace b {\nint m1() { return 1; }\nint s() { return 2; }\nint m2() { return 3; }\n}\n}\n}\n",
        )],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "H-M",
        name: "fr6-hm-cpp17-nested-form",
        policy: "stay legacy::a::b::s()\n",
        files: &[(
            "a.cpp",
            "namespace legacy::a::b {\nint m1() { return 1; }\nint s() { return 2; }\nint m2() { return 3; }\n}\n",
        )],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "H-M",
        name: "fr6-hm-linkage-stayer",
        policy: "stay legacy::s()\n",
        files: &[(
            "a.cpp",
            "namespace legacy {\nextern \"C++\" {\nint s() { return 1; }\n}\nint m() { return 2; }\n}\n",
        )],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
];

type RebuiltFixture = (Variant<'static>, &'static [&'static str]);

const fn with_rebuilt_gen(case: Variant<'static>) -> RebuiltFixture {
    (case, &["gen"])
}

const REBUILT: &[RebuiltFixture] = &[
    with_rebuilt_gen(Variant {
        class: "rebuilt",
        name: "fr6-rebuilt-ok",
        policy: "",
        files: &[
            ("gen/g.h", "#pragma once\nnamespace legacy {\nint gen_m();\n}\n"),
            (
                "a.cpp",
                "#include \"gen/g.h\"\nnamespace legacy {\ninline int own_m() { return 3; }\nint gen_m() { return 2; }\ninline int own_m2() { return 5; }\n}\n",
            ),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    }),
    with_rebuilt_gen(Variant {
        class: "rebuilt",
        name: "fr6-rebuilt-macro-ok",
        policy: "",
        files: &[
            ("gen/m.h", "#pragma once\n#define REBUILT_OPEN namespace legacy {\n"),
            (
                "a.cpp",
                "#include \"gen/m.h\"\nREBUILT_OPEN\nint gen_macro_m();\n}\n\
             namespace legacy {\ninline int own_m() { return 2; }\nint gen_macro_m() { return 1; }\ninline int own_m2() { return 4; }\n}\n",
            ),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    }),
    with_rebuilt_gen(Variant {
        class: "rebuilt",
        name: "fr6-rebuilt-unjudged",
        policy: "stay legacy::own_s()\n",
        files: &[
            (
                "gen/u.h",
                "#pragma once\nnamespace legacy {\ntemplate <class T> requires ([] { return true; }()) struct KR {};\n}\n",
            ),
            (
                "a.cpp",
                "#include \"gen/u.h\"\nnamespace legacy {\ninline int own_m() { return 2; }\ninline int own_s() { return 3; }\ninline int own_m2() { return 4; }\n}\n",
            ),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    }),
    with_rebuilt_gen(Variant {
        class: "rebuilt",
        name: "fr6-rebuilt-beside-stayer",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "gen/g.h",
                "#pragma once\nnamespace legacy {\ninline int g1() { return 10; }\ninline int g2() { return 20; }\n}\n",
            ),
            (
                "a.cpp",
                "#include \"gen/g.h\"\nnamespace legacy {\ninline int m1() { return 1; }\ninline int s() { return 2; }\ninline int m2() { return 3; }\n}\n",
            ),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    }),
    with_rebuilt_gen(Variant {
        class: "rebuilt",
        name: "fr6-rebuilt-beside-inc-stayer",
        policy: "stay legacy::inc_s()\n",
        files: &[
            ("gen/g.h", "#pragma once\nnamespace legacy {\ninline int g1() { return 10; }\n}\n"),
            ("inc.h", "inline int inc_s() { return 2; }\n"),
            (
                "a.cpp",
                "#include \"gen/g.h\"\nnamespace legacy {\ninline int m1() { return 1; }\n#include \"inc.h\"\ninline int m2() { return 3; }\n}\n",
            ),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    }),
    with_rebuilt_gen(Variant {
        class: "rebuilt",
        name: "fr6-hm-gap-c01",
        policy: "",
        files: &[
            ("api.h", "#pragma once\nnamespace legacy { int q(); int mv(); }\n"),
            ("gen/m.h", "#pragma once\n#define DEF_Q int legacy::q() { return 1; }\n"),
            (
                "a.cpp",
                "#include \"api.h\"\n#include \"gen/m.h\"\nDEF_Q\n\
             namespace legacy { int mv() { return 2; } }\n",
            ),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    }),
    with_rebuilt_gen(Variant {
        class: "rebuilt",
        name: "fr6-hm-gap-d04-macro-refuse",
        policy: "",
        files: &[
            ("n.h", "#pragma once\n#define LNAME legacy\n#define OPEN_LEG namespace legacy {\n"),
            ("gen/x.h", "#pragma once\n#include \"n.h\"\nnamespace LNAME { int h2(); }\n"),
            (
                "a.cpp",
                "#include \"gen/x.h\"\nOPEN_LEG int h2() { return 1; } int mv() { return 2; } }\n",
            ),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    }),
    with_rebuilt_gen(Variant {
        class: "rebuilt",
        name: "fr6-hm-gap-d04-owned",
        policy: "",
        files: &[
            ("n.h", "#pragma once\n#define LNAME legacy\n"),
            ("gen/x.h", "#pragma once\n#include \"n.h\"\nnamespace LNAME { int h2(); }\n"),
            (
                "a.cpp",
                "#include \"gen/x.h\"\nnamespace legacy { int h2() { return 1; } int mv() { return 2; } }\n",
            ),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    }),
    with_rebuilt_gen(Variant {
        class: "rebuilt",
        name: "fr6-hm-gap-d04-readonly",
        policy: "",
        files: &[
            ("dep/n.h", "#pragma once\n#define LNAME legacy\n"),
            ("gen/x.h", "#pragma once\n#include \"dep/n.h\"\nnamespace LNAME { int h2(); }\n"),
            (
                "a.cpp",
                "#include \"gen/x.h\"\nnamespace legacy { int h2() { return 1; } int mv() { return 2; } }\n",
            ),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    }),
];

// The repeated typedefs are well-formed and leave a movable declaration in
// the header. Both policies see both inclusions of the same root.
const PLACEMENT_MULTI_INST_TYPES: Variant<'_> = Variant {
    class: "placement",
    name: "fr6-placement-multi-inst-types",
    policy: "stay legacy::s\n",
    files: &[
        ("h.h", "namespace legacy {\ntypedef int m;\ntypedef long s;\n}\n"),
        ("a.cpp", "#include \"h.h\"\n#include \"h.h\"\n"),
    ],
    views: None,
    include: &["h.h"],
    checks: &[
        Chk { display: "legacy::m", rel: "m", ty: true, only_with: None },
        Chk { display: "legacy::s", rel: "s", ty: true, only_with: None },
    ],
    pre_ill_formed: false,
};

const PLACEMENT: &[Variant] = &[
    // The original repeated definitions stop at the input error.
    Variant {
        class: "placement",
        name: "fr6-placement-multi-inst",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "h.h",
                "namespace legacy {\ninline int m() { return 1; }\ninline int s() { return 2; }\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n#include \"h.h\"\n"),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: true,
    },
    PLACEMENT_MULTI_INST_TYPES,
    Variant {
        name: "fr6-placement-multi-inst-types-no-policy",
        policy: "",
        ..PLACEMENT_MULTI_INST_TYPES
    },
    Variant {
        class: "placement",
        name: "fr6-placement-outside-guard",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "h.h",
                "#ifdef FIRST\nnamespace legacy {\ninline int m() { return 1; }\ninline int s() { return 2; }\n}\n#endif\n",
            ),
            ("a.cpp", "#define FIRST\n#include \"h.h\"\n#undef FIRST\n#include \"h.h\"\n"),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "placement",
        name: "fr6-placement-no-rec",
        policy: "stay legacy::s()\n",
        files: &[(
            "a.cpp",
            "namespace legacy {\nint m() { return 1; }\nint s() { return 2; }\n}\n",
        )],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "placement",
        name: "fr6-placement-reasons",
        policy: "stay legacy::before\n",
        files: &[(
            "a.cpp",
            concat!(
                "#define WRAP(x) x\n",
                "namespace legacy {\n",
                "int before;\n",
                "/* block comment */\n",
                "// line comment\n",
                "#pragma clang diagnostic push\n",
                "#if 0\n",
                "int dead;\n",
                "#endif\n",
                "WRAP(int a; int b;)\n",
                "int after = 1;\n",
                "}\n",
                "namespace other { int o; }\n",
            ),
        )],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "placement",
        name: "fr6-placement-not-in-unit",
        policy: "",
        files: &[
            ("h.h", "namespace legacy { int x; }\n"),
            ("a.cpp", "#include \"h.h\"\nint main_x;\n"),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
    Variant {
        class: "placement",
        name: "fr6-placement-spans-files",
        policy: "stay legacy::inside_part\n",
        files: &[
            ("part.h", "int inside_part;\n"),
            ("a.cpp", "namespace legacy {\n#include \"part.h\"\n}\n"),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    },
];
