//! WP-194 fix round 3: re-check c's findings as tests, and the variants of the
//! three bug classes the round closes (`docs/wp/WP-194.md`, "Fix round 3"):
//!
//! - (A) who wrote a token is decided from Kiln's records, never from bytes: the
//!   written `inline` of an opening (WA-C2, SF-C3's C4);
//! - (C) every refusal cures, and a root with nothing to move is never edited or
//!   refused (MF-C1, SF-C1);
//! - (D) a copy means what its source meant: no `#define`, `#undef` or
//!   `pop_macro` between the header and the copy point names an identifier the
//!   copied header spells (WA-C1, SF-C2, SF-C3's C2, N-C1).
//!
//! Every variant runs the cure loop to a fixed point
//! (`common::wraps_driver::cure_loop`), then compiles the pre-image and the final
//! post-image with `clang++-19 -std=c++20` in every `-D` view. Each prints one
//! `VARIANT|class|name|view|pre|post|rounds` line (`--nocapture`).

#![allow(clippy::too_many_lines)]

mod common;

use common::wraps_driver::{Variant, f, f_if, run_once, run_variant};

const V1: &[common::wraps_driver::Chk] = &[
    f("legacy::v1::s()", "v1::s"),
    f("legacy::v1::m()", "v1::m"),
    f("legacy::v1::m2()", "v1::m2"),
];
const PLAIN: &[common::wraps_driver::Chk] =
    &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")];

// ---------------------------------------------------------------------------
// Class D (ruling 1, WA-C1): an identifier the copied header spells, directly,
// through a macro argument or through the replacement list of a macro it
// expands, that a `#define`, `#undef` or `pop_macro` between the header and the
// copy point names. Read from Kiln's records (AST names, expansion and definition
// records); where they do not give every identifier, any such event refuses.

const D_VARIANTS: &[Variant] = &[
    // d1 (WA-C1): a name of the nested form becomes a macro; no expansion in it.
    Variant {
        class: "D",
        name: "d1-ident-becomes-macro-nested-form",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 0; }\n#define v1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: V1,
        first: &["refuse(directive) a.h:2:1 pin legacy::v1::m(), legacy::v1::m2()"],
        pre_ill_formed: false,
    },
    // d1b (WA-C1): the same with a nested `namespace v1 {` opening.
    Variant {
        class: "D",
        name: "d1b-ident-becomes-macro-nested-opening",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy {\nnamespace v1 {\ninline int m() { return 0; }\n#define v1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: V1,
        first: &["refuse(directive) a.h:3:1 pin legacy::v1::m(), legacy::v1::m2()"],
        pre_ill_formed: false,
    },
    // d2 (WA-C1): a header macro's argument token becomes a macro (Kiln records the
    // argument's locations, not what it spells: fail closed).
    Variant {
        class: "D",
        name: "d2-arg-token-becomes-macro",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define NM(x) x\nnamespace legacy::NM(v1) {\ninline int m() { return 0; }\n#define v1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: V1,
        first: &["refuse(directive) a.h:3:1 pin legacy::v1::m(), legacy::v1::m2()"],
        pre_ill_formed: false,
    },
    // d7 (WA-C1): a name in a header macro's replacement list becomes a macro.
    Variant {
        class: "D",
        name: "d7-replacement-ident-becomes-macro",
        policy: "stay legacy::NS1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define NSX NS1\nnamespace legacy::NSX {\ninline int m() { return 0; }\n#define NS1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef NS1\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[
            f("legacy::NS1::s()", "NS1::s"),
            f("legacy::NS1::m()", "NS1::m"),
            f("legacy::NS1::m2()", "NS1::m2"),
        ],
        first: &["refuse(directive) a.h:3:1 pin legacy::NS1::m(), legacy::NS1::m2()"],
        pre_ill_formed: false,
    },
    // d9 (own): the name the wrap writes in a renamed header (`acme`) becomes a
    // macro before the trailing copy point.
    Variant {
        class: "D",
        name: "d9-new-name-becomes-macro",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#define acme zz\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef acme\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: PLAIN,
        first: &["refuse(directive) a.h:2:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // d10 (own): the kept root name becomes a macro before the trailing copy point.
    Variant {
        class: "D",
        name: "d10-root-name-becomes-macro",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#define legacy zz\ninline int s() { return 0; }\n#undef legacy\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: PLAIN,
        first: &["refuse(directive) a.h:2:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // d11 (own): an attribute token of the header becomes a macro. Kiln records no
    // attribute tokens: any event in the window refuses (fail closed).
    Variant {
        class: "D",
        name: "d11-attribute-token-becomes-macro",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace [[deprecated(\"x\")]] legacy {\ninline int m() { return 0; }\n#define deprecated maybe_unused\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef deprecated\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: PLAIN,
        first: &["refuse(directive) a.h:2:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // d12 (own, over-refusal): the same attribute header with an event naming an
    // identifier it does not spell; Kiln's records cannot show that, so it refuses.
    Variant {
        class: "D",
        name: "d12-attribute-header-unrelated-define-over-refusal",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace [[deprecated(\"x\")]] legacy {\ninline int m() { return 0; }\n#define UNRELATED 1\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: PLAIN,
        first: &["refuse(directive) a.h:2:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // d13 (own, SF-C3 C2): a redefinition of a header identifier after the last
    // copy point (after the stayer's trailing wrap) changes nothing: accepted.
    Variant {
        class: "D",
        name: "d13-redefinition-after-copy-point-accepted",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#define v1 v2\n#undef v1\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: V1,
        first: &[],
        pre_ill_formed: false,
    },
    // d14 (own, control): an event naming an identifier the header does not spell,
    // the header's identifiers all known: accepted (the rule is not "any event").
    Variant {
        class: "D",
        name: "d14-unrelated-define-control",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define NSX v1\nnamespace legacy::NSX {\ninline int m() { return 0; }\n#define UNRELATED 1\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: V1,
        first: &[],
        pre_ill_formed: false,
    },
    // d15 (own): an attribute Kiln drops unrecorded (unknown: "ignored") spells an
    // identifier that becomes a macro before the copy point. No record names its
    // tokens, so the header's bytes holding other than identifier characters,
    // colons and blanks make its identifiers unknown: any event refuses.
    Variant {
        class: "D",
        name: "d15-unrecorded-attribute-token-becomes-macro",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace [[gnu::frob(X)]] legacy {\ninline int m() { return 0; }\n#define X )\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef X\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: PLAIN,
        first: &["refuse(directive) a.h:2:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // d16 (own, over-refusal): a comment in the header with an unrelated event:
    // the comment's bytes make the identifiers unknown, so it refuses.
    Variant {
        class: "D",
        name: "d16-comment-in-header-unrelated-define-over-refusal",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy /* the root */ {\ninline int m() { return 0; }\n#define UNRELATED 1\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: PLAIN,
        first: &["refuse(directive) a.h:2:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // d17 (own): an identifier of a header macro's replacement list that is no
    // namespace name (the attribute token `visibility`) becomes a macro: Kiln's
    // definition tokens name it, so it refuses.
    Variant {
        class: "D",
        name: "d17-replacement-attribute-token-becomes-macro",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define VIS __attribute__((visibility(\"default\")))\nnamespace VIS legacy {\ninline int m() { return 0; }\n#define visibility )\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef visibility\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: PLAIN,
        first: &["refuse(directive) a.h:3:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // d18 (own): an argument token of a header macro, an unknown attribute Kiln
    // drops, becomes a macro: argument tokens make the identifiers unknown (and so
    // do the header's bytes), so it refuses.
    Variant {
        class: "D",
        name: "d18-macro-argument-unrecorded-attribute-becomes-macro",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define ATTR(x) __attribute__((x))\nnamespace ATTR(frob) legacy {\ninline int m() { return 0; }\n#define frob )\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef frob\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: PLAIN,
        first: &["refuse(directive) a.h:3:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // d4e (N-C1): `_Pragma("push_macro")` written in the header's bytes refuses
    // from Kiln's record (the builtin row), with no text match on `_Pragma`.
    Variant {
        class: "D",
        name: "d4e-pragma-operator-in-header",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define X 1\nnamespace legacy _Pragma(\"push_macro(\\\"X\\\")\") {\n#undef X\n#define X 2\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#pragma pop_macro(\"X\")\nstatic_assert(X == 1);\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: PLAIN,
        first: &["refuse(directive) a.h:3:1 pin legacy::m(), legacy::m2()"],
        pre_ill_formed: false,
    },
    // d4d (N-C1, own): `_Pragma("pop_macro")` in the body: Kiln's stack event.
    Variant {
        class: "D",
        name: "d4d-pragma-operator-pop-in-body",
        policy: "stay legacy::v2::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define NS1 v1\n#pragma push_macro(\"NS1\")\n#undef NS1\n#define NS1 v2\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n_Pragma(\"pop_macro(\\\"NS1\\\")\")\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[
            f("legacy::v2::s()", "v2::s"),
            f("legacy::v2::m()", "v2::m"),
            f("legacy::v2::m2()", "v2::m2"),
        ],
        first: &["refuse(directive) a.h:6:1 pin legacy::v2::m(), legacy::v2::m2()"],
        pre_ill_formed: false,
    },
];

#[test]
fn class_d_header_identifiers_redefined_refuse() {
    for v in D_VARIANTS {
        let rounds = run_variant(v);
        let last = rounds.last().unwrap();
        if v.first.is_empty() {
            assert!(rounds.len() == 1 && rounds[0].rendered_refusals.is_empty(), "{}", v.name);
            assert_ne!(last.actual_post["a.h"], v.files[0].1.as_bytes(), "{}", v.name);
        } else {
            // Once the movers are pinned, nothing is written.
            for &(k, text) in v.files {
                assert_eq!(last.actual_post[k], text.as_bytes(), "{}: {k}", v.name);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Class A (ruling 2, WA-C2): an opening wrote `inline` only where WP-193 fix
// round 7's whitelist reads it (`opening_inline`: the four [namespace.def] forms,
// the words its own names, agreeing with the AST on a first declaration); anything
// else is unclear. An unclear first declaration is the AST flag (its own keyword);
// another unclear opening is checked both ways, and refused `inline_mismatch`
// where its `inline` decides.

const A_VARIANTS: &[Variant] = &[
    // f1 (WA-C2): a `#define FI inline` line right before a plain opening.
    Variant {
        class: "A",
        name: "f1-directive-line-ends-in-inline",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#define FI inline\nnamespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_reopening) b.h:5:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // f1b (own): the same through a skipped group holding `inline`.
    Variant {
        class: "A",
        name: "f1b-skipped-group-holds-inline",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\ninline\n#endif\nnamespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_reopening) b.h:7:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // f1c (WA-C2): pass 1, the first opening read-only and inline.
    Variant {
        class: "A",
        name: "f1c-readonly-first-directive-inline",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "dep/ro.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include <ro.h>\nnamespace legacy {\n#define FI inline\nnamespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_reopening) b.h:5:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // f7 (WA-C2, C4): the first opening writes `inline` through a macro in the
    // nested form: unclear to the whitelist, so the first declaration's AST flag
    // (its own keyword) answers; the plain reopening would become the first
    // `legacy::v1`: `inline_reopening`, and the pin keeps `legacy::v1` inline.
    Variant {
        class: "A",
        name: "f7-nested-form-macro-inline",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define INL inline\nnamespace legacy::INL v1 {\ninline int m() { return 1; }\n}\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy::v1 {\ninline int s() { return 2; }\n}\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_reopening) a.h:3:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // f6 (own): `namespace legacy::inline v1` first and staying, a plain
    // nested-form reopening moving: both forms are read, `inline_reopening`.
    Variant {
        class: "A",
        name: "f6-nested-form-inline-stays",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy::inline v1 {\ninline int s() { return 1; }\n}\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy::v1 {\ninline int m() { return 2; }\n}\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_reopening) b.h:3:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // f8 (own): a reopening whose `namespace` a macro writes: not a whitelisted
    // form, so `inline_mismatch` at the opening that lands in `acme`.
    Variant {
        class: "A",
        name: "f8-macro-writes-namespace-keyword",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\n#define NSKW namespace\nnamespace legacy {\nNSKW v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_mismatch) b.h:5:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // f9 (own): `inline` in a comment right before a plain reopening.
    Variant {
        class: "A",
        name: "f9-inline-in-comment",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { /* inline */ namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_reopening) b.h:3:33 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // f10 (own, over-refusal): a reopening that writes `inline` through a macro is
    // not a whitelisted form: `inline_mismatch` (WP-193 fix round 7's rule).
    Variant {
        class: "A",
        name: "f10-macro-writes-inline-on-reopening",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\n#define INL inline\nnamespace legacy {\nINL namespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_mismatch) b.h:5:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // f11 (own): pass 1 (read-only inline first opening) with a nested-form owned
    // plain reopening: read `Plain`, `inline_reopening`.
    Variant {
        class: "A",
        name: "f11-readonly-first-nested-form-reopening",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "dep/ro.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include <ro.h>\nnamespace legacy::v1 {\ninline int m() { return 2; }\n}\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_reopening) b.h:3:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // f12 (own): a reopening that is not a whitelisted form (an attribute) lands
    // first in `acme`: its `inline` decides, `inline_mismatch`.
    Variant {
        class: "A",
        name: "f12-attribute-reopening-unclear",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace [[deprecated]] v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_mismatch) b.h:3:20 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // f14 (HA1, WP-193 re-check h): `#define inline` (empty), then a nested-form
    // reopening `namespace legacy::inline v1` written plain; the bytes say
    // `inline`. A word of the run names a macro of the unit: unclear, checked both
    // ways, `inline_mismatch` (once read `Inline`, `acme::v1` lost `inline`).
    Variant {
        class: "A",
        name: "f14-ha1-empty-inline-macro-nested-form",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\n#define inline\nnamespace legacy::inline v1 {\nstatic int m() { return 2; }\n}\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_mismatch) b.h:4:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // f15 (HA1, own): the same with the first declaration read-only (pass 1).
    Variant {
        class: "A",
        name: "f15-ha1-readonly-first",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "dep/ro.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include <ro.h>\n#define inline\nnamespace legacy::inline v1 {\nstatic int m() { return 2; }\n}\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_mismatch) b.h:4:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // f17 (HA1, own): `inline` empty from the command line (`-Dinline=`); the first
    // declaration undefines it around itself (push, undef, pop), so `legacy::v1`
    // is inline, and the nested-form reopening is written plain. Only the
    // command-line definition names `inline`: unclear, `inline_mismatch`.
    Variant {
        class: "A",
        name: "f17-ha1-command-line-inline-macro",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#pragma push_macro(\"inline\")\n#undef inline\nnamespace legacy { inline namespace v1 {\nstatic int s() { return 1; }\n} }\n#pragma pop_macro(\"inline\")\n",
            ),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy::inline v1 {\nstatic int m() { return 2; }\n}\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-Dinline="])]),
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_mismatch) b.h:3:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // f16 (own, read-only first, pass 1): a reopening outside the whitelisted forms
    // (an attribute): unclear, `inline_mismatch`.
    Variant {
        class: "A",
        name: "f16-readonly-first-attribute-reopening",
        policy: "stay legacy::v1::s()\n",
        files: &[
            (
                "dep/ro.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "b.h",
                "#pragma once\n#include <ro.h>\nnamespace legacy { namespace [[deprecated]] v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_mismatch) b.h:3:20 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
];

#[test]
fn class_a_written_inline_one_predicate() {
    for v in A_VARIANTS {
        run_variant(v);
    }
}

// ---------------------------------------------------------------------------
// Class C (ruling 3, MF-C1, SF-C1): a root where no entity moves in any observer
// is kept whole, whatever its hidden groups and directives: no edit, no refusal,
// no `inconsistent basis`.

const H_A: &str =
    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n";

const C_VARIANTS: &[Variant] = &[
    // h1 (MF-C1): nothing moves; a hidden group and a plain reopening of an inline
    // namespace.
    Variant {
        class: "C",
        name: "h1-hidden-group-plain-reopening-nothing-moves",
        policy: "stay legacy::v1::s()\nstay legacy::v1::t()\n",
        files: &[
            ("a.h", H_A),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\nint hidden;\n#endif\nnamespace v1 {\ninline int t() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::t()", "t")],
        first: &[],
        pre_ill_formed: false,
    },
    // h2 (MF-C1): the same reached by the cure loop.
    Variant {
        class: "C",
        name: "h2-hidden-group-plain-reopening-cure",
        policy: "stay legacy::v1::s()\n",
        files: &[
            ("a.h", H_A),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\nint hidden;\n#endif\nnamespace v1 {\ninline int m() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
        first: &["refuse(inline_reopening) b.h:7:1 pin legacy::v1::m()"],
        pre_ill_formed: false,
    },
    // h3 (MF-C1): a root mover, a plain reopening holding a stayer, a hidden group.
    Variant {
        class: "C",
        name: "h3-hidden-group-root-mover-plain-reopening-stayer",
        policy: "stay legacy::v1::s()\nstay legacy::v1::t()\n",
        files: &[
            ("a.h", H_A),
            (
                "b.h",
                "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\nint hidden;\n#endif\ninline int x() { return 3; }\nnamespace v1 {\ninline int t() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::t()", "t"), f("legacy::x()", "x")],
        first: &["refuse(inline_reopening) b.h:8:1 pin legacy::x()"],
        pre_ill_formed: false,
    },
    // h4 (MF-C1 control): a plain namespace, a hidden group, nothing moves: no
    // rewrite (fix round 2 rewrote the file).
    Variant {
        class: "C",
        name: "h4-hidden-group-plain-nothing-moves",
        policy: "stay legacy::v1::t()\n",
        files: &[
            (
                "b.h",
                "#pragma once\nnamespace legacy {\n#if 0\nint hidden;\n#endif\nnamespace v1 {\ninline int t() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"b.h\"\n"),
        ],
        views: None,
        include: &["b.h"],
        checks: &[f("legacy::v1::t()", "v1::t")],
        first: &[],
        pre_ill_formed: false,
    },
    // k4 (SF-C1): a header holding a directive, an empty `#if 0` group, only
    // stayers: no refusal (fix round 2: `pin none` every round).
    Variant {
        class: "C",
        name: "k4-empty-if0-only-stayers",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "h.h",
                "#pragma once\nnamespace legacy\n#define X 1\n{\n#if 0\n// nothing\n#endif\ninline int s() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
        ],
        views: None,
        include: &["h.h"],
        checks: &[f("legacy::s()", "s")],
        first: &[],
        pre_ill_formed: false,
    },
    // k3b (own): a group one view parses holding only a `#define`, a header with a
    // directive, only stayers.
    Variant {
        class: "C",
        name: "k3b-parsed-group-only-define-only-stayers",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "h.h",
                "#pragma once\nnamespace legacy\n#define X 1\n{\n#ifdef A\n#define Y 1\n#endif\ninline int s() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h"],
        checks: &[f("legacy::s()", "s")],
        first: &[],
        pre_ill_formed: false,
    },
    // k6 (own): a hidden group holding an `inline namespace v1` and a plain
    // `namespace v1` holding only stayers, nothing moves.
    Variant {
        class: "C",
        name: "k6-hidden-inline-opening-nothing-moves",
        policy: "stay legacy::v1::t()\n",
        files: &[
            (
                "h.h",
                "#pragma once\nnamespace legacy {\n#if 0\ninline namespace v1 { int hidden; }\n#endif\nnamespace v1 {\ninline int t() { return 2; }\n} }\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
        ],
        views: None,
        include: &["h.h"],
        checks: &[f("legacy::v1::t()", "v1::t")],
        first: &[],
        pre_ill_formed: false,
    },
    // k7 (own): a mover in one view only; the other view's root parses nothing that
    // moves, a hidden group too.
    Variant {
        class: "C",
        name: "k7-mover-in-one-view-hidden-group",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "h.h",
                "#pragma once\nnamespace legacy {\n#if 0\nint hidden;\n#endif\n#ifdef A\ninline int m() { return 0; }\n#endif\ninline int s() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["h.h"],
        checks: &[f("legacy::s()", "s"), f_if("legacy::m()", "m", "A")],
        first: &[],
        pre_ill_formed: false,
    },
];

#[test]
fn class_c_nothing_to_move_is_never_edited_or_refused() {
    for v in C_VARIANTS {
        let rounds = run_variant(v);
        let last = rounds.last().unwrap();
        if v.name.starts_with("k7") {
            continue;
        }
        // Nothing moves in the final round: every file is as written.
        for &(k, text) in v.files {
            assert_eq!(last.actual_post[k], text.as_bytes(), "{}: {k}", v.name);
        }
        if v.first.is_empty() {
            assert_eq!(rounds.len(), 1, "{}", v.name);
            assert!(rounds[0].rendered_refusals.is_empty(), "{}", v.name);
        }
    }
}

/// MF-C1: no round of h1 aborts with `inconsistent basis`; nothing is refused.
#[test]
fn mf_c1_no_inconsistent_basis_when_nothing_moves() {
    let files: &'static [(&str, &str)] = &[
        ("a.h", H_A),
        (
            "b.h",
            "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\nint hidden;\n#endif\nnamespace v1 {\ninline int t() { return 2; }\n} }\n",
        ),
        ("a.cpp", "#include \"b.h\"\n"),
    ];
    let r = run_once("fr3-mf-c1", "stay legacy::v1::s()\nstay legacy::v1::t()\n", files, None);
    assert!(r.fold_error.is_none(), "{:?}", r.fold_error);
    assert!(r.rendered_refusals.is_empty(), "{}", r.summary());
    for &(k, text) in files {
        assert_eq!(r.actual_post[k], text.as_bytes(), "{k}");
    }
}
