//! The fixture tables from `relocate_wraps_fr5.rs` at `624f011ed`.

use crate::wraps_driver::{Variant, f, f_if, observe, observe_terminal_refusal, observe_with};
use slip_model::migrate::MigrateRule;

const A_H: &str =
    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n";

const C_H: &str =
    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n";

const D_H: &str =
    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n";

const ORD_A: &str = "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n";

const ORD_B: &str = "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n";

const CHK_AB: &str = "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n";

const ORD_DEP_FIRST: &str = "#include \"a.h\"\n#include <d.h>\n#include \"b.h\"\n";

const ORD_DEP_LAST: &str = "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n";

const CHK_DEP: &str =
    "#include \"a.h\"\n#ifdef A\n#include <d.h>\n#endif\n#include \"b.h\"\n#include <d.h>\n";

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

        pre_ill_formed: false,
    },
];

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

        pre_ill_formed: false,
    },
];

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

        pre_ill_formed: false,
    },
];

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
    },
];

const READ_WITHOUT_EDIT: Variant<'static> = Variant {
    class: "I",
    name: "i-no-edit-in-twice-read-file",
    policy: "",
    files: &[
        ("t.h", "inline int twice_t = 0;\n"),
        ("b.h", "#pragma once\nnamespace legacy { inline int m() { return 1; } }\n"),
        (
            "a.cpp",
            "namespace p {\n#include \"t.h\"\n}\nnamespace q {\n#include \"t.h\"\n}\n#include \"b.h\"\n",
        ),
    ],
    views: None,
    include: &["b.h"],
    checks: &[f("legacy::m()", "m")],
    pre_ill_formed: false,
};

/// The three W2 inline-root and observer cases replayed with the default
/// one-component destination. This carries re-check 1's
/// `zz_w2_shapes_under_single_component_rule`. Vary only the
/// destination rule and fixture label; the archived policy, files, and views
/// are shared with the multi-component control.
pub(super) fn w2_single_component_rows() -> impl Iterator<Item = String> {
    W2_VARIANTS[..3].iter().map(|case| {
        let name = format!("{}-single", case.name);
        observe(&Variant { name: &name, ..*case })
    })
}

pub(super) fn rows() -> impl Iterator<Item = String> {
    let multi_target = MigrateRule::parse("legacy", "acme::v2").unwrap();
    let nested = W2_VARIANTS.iter().map(move |v| observe_with(v, &multi_target, None));
    let reads = I_PROBES.iter().map(|probe| {
        let v = Variant {
            class: "I",
            name: probe.name,
            policy: probe.policy,
            files: probe.files,
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        };
        let rule = MigrateRule::parse(probe.rule.0, probe.rule.1).unwrap();
        let terminal = match probe.name {
            "i1d-two-inclusions-two-prefixes" => Some("refuse(spell_rejected) a.cpp:5:68 pin none"),
            "i1f-first-inclusion-is-a-class" | "i1g-first-inclusion-is-a-class-stay" => {
                Some("refuse(spell_rejected) a.cpp:7:68 pin none")
            }
            _ => None,
        };
        if let Some(refusal) = terminal {
            observe_terminal_refusal(&v, &rule, Some(probe.check), refusal)
        } else {
            observe_with(&v, &rule, Some(probe.check))
        }
    });
    [E_VARIANTS, N3_VARIANTS, &[READ_WITHOUT_EDIT]]
        .into_iter()
        .flatten()
        .map(observe)
        .chain(nested)
        .chain(w2_single_component_rows())
        .chain(reads)
}
