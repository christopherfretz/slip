//! Review 194f's unique probes at `5d58a99e6`.
//!
//! FR6 carries Q3 and the tiling probes. The disk suite carries q2f and q2g.

use crate::wraps_driver::{Files, Variant, f, observe, observe_with, rule};

const Q8: &[Variant] = &[
    Variant {
        class: "Q8",
        name: "q8a-macro-braces-file-header",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define LB {\n#define RB }\nnamespace legacy LB\ninline int m() { return 0; }\ninline int s() { return 0; }\nRB\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],

        pre_ill_formed: false,
    },
    Variant {
        class: "Q8",
        name: "q8b-macro-close-brace-only",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#define RB }\nnamespace legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\nRB\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
        ],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],

        pre_ill_formed: false,
    },
];

const B_I1H: &str =
    "X\n#undef X\n#define X namespace\nlegacy { constexpr int g() { return 2; } }\n";

struct Q2Probe {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    views: Option<&'static [(&'static str, &'static [&'static str])]>,
    /// The original Clang witness.
    check: &'static str,
}

const Q2: &[Q2Probe] = &[
    // control: two `#include "b.h"` (i1h).
    Q2Probe {
        name: "q2-control-two-includes",
        files: &[
            ("b.h", B_I1H),
            (
                "a.cpp",
                "namespace other { struct legacy {}; struct acme {};\n#define X struct S :\n#include \"b.h\"\n; static_assert(__is_base_of(legacy, S)); }\n#include \"b.h\"\nstatic_assert(legacy::g() == 2);\n",
            ),
        ],
        views: None,
        check: "#include \"a.cpp\"\n",
    },
    // `#include "b.h"` then `#include "./b.h"`.
    Q2Probe {
        name: "q2b-dot-slash-spelling",
        files: &[
            ("b.h", B_I1H),
            (
                "a.cpp",
                "namespace other { struct legacy {}; struct acme {};\n#define X struct S :\n#include \"b.h\"\n; static_assert(__is_base_of(legacy, S)); }\n#include \"./b.h\"\nstatic_assert(legacy::g() == 2);\n",
            ),
        ],
        views: None,
        check: "#include \"a.cpp\"\n",
    },
    // `#include "b.h"` then `#include "sub/../b.h"`.
    Q2Probe {
        name: "q2c-dotdot-spelling",
        files: &[
            ("b.h", B_I1H),
            ("sub/x.h", "\n"),
            (
                "a.cpp",
                "namespace other { struct legacy {}; struct acme {};\n#define X struct S :\n#include \"b.h\"\n; static_assert(__is_base_of(legacy, S)); }\n#include \"sub/../b.h\"\nstatic_assert(legacy::g() == 2);\n",
            ),
        ],
        views: None,
        check: "#include \"a.cpp\"\n",
    },
    // `#include "inc/b.h"`, then `inc/c.h`'s `#include "b.h"` (found beside it).
    Q2Probe {
        name: "q2d-relative-spelling",
        files: &[
            ("inc/b.h", B_I1H),
            ("inc/c.h", "#include \"b.h\"\n"),
            (
                "a.cpp",
                "namespace other { struct legacy {}; struct acme {};\n#define X struct S :\n#include \"inc/b.h\"\n; static_assert(__is_base_of(legacy, S)); }\n#include \"inc/c.h\"\nstatic_assert(legacy::g() == 2);\n",
            ),
        ],
        views: None,
        check: "#include \"a.cpp\"\n",
    },
    // forced include then `#include`.
    Q2Probe {
        name: "q2a-forced-include-then-include",
        files: &[
            (
                "pre.h",
                "namespace other { struct legacy {}; struct acme {}; }\n#define X struct S : other::\n",
            ),
            ("b.h", B_I1H),
            (
                "a.cpp",
                ";\nstatic_assert(__is_base_of(other::legacy, S));\n#include \"b.h\"\nstatic_assert(legacy::g() == 2);\n",
            ),
        ],
        views: Some(&[("a.cpp", &["-include", "@ROOT@/pre.h", "-include", "@ROOT@/b.h"])]),
        check: "#include \"pre.h\"\n#include \"b.h\"\n#include \"a.cpp\"\n",
    },
    // `#include` then `#import` (no guard): clang skips the import.
    Q2Probe {
        name: "q2e-include-then-import",
        files: &[
            ("b.h", "namespace legacy { inline int m() { return 1; } }\n"),
            ("a.cpp", "#include \"b.h\"\n#import \"b.h\"\n"),
        ],
        views: None,
        check: "#include \"a.cpp\"\n",
    },
];
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::openings::{WrittenInline, written_inline};
use slip_kiln::snippet::{self, Extra, Snippet};

fn answers(files: &[(&str, &str)], name: &str) -> (Vec<Option<WrittenInline>>, u32) {
    let snip = Snippet { files, main: "main.cpp", include: &[], std: "c++20" };
    snippet::parse_with_tables(&snip, &Extra::default(), |p| {
        let ast: &Ast = p.ast;
        let ds: Vec<DeclId> = ast
            .decls
            .ids()
            .filter(|&d| ast.decls.get(d).kind() == DeclKind::Namespace)
            .filter(|&d| {
                let mut s = String::new();
                ast.write_decl_name(d, false, &mut s);
                s == name
            })
            .collect();
        (ds.into_iter().map(|d| written_inline(ast, d)).collect(), p.errors)
    })
    .unwrap()
}

const OPENINGS: &[(&str, Files<'_>, &str)] = &[
    // Two files, include order a then b: query both written openings.
    (
        "two-files-a-first",
        &[
            ("a.h", "namespace o { inline namespace v { int x; } }\n"),
            ("b.h", "namespace o { namespace v { int y; } }\n"),
            ("main.cpp", "#include \"a.h\"\n#include \"b.h\"\n"),
        ],
        "v",
    ),
    // order b then a: b's plain opening first, a's inline extension: error
    (
        "two-files-b-first",
        &[
            ("a.h", "namespace o { inline namespace v { int x; } }\n"),
            ("b.h", "namespace o { namespace v { int y; } }\n"),
            ("main.cpp", "#include \"b.h\"\n#include \"a.h\"\n"),
        ],
        "v",
    ),
    // header included in one TU only: b.h alone -> Plain
    (
        "b-only",
        &[("b.h", "namespace o { namespace v { int y; } }\n"), ("main.cpp", "#include \"b.h\"\n")],
        "v",
    ),
    // macro opening, first declaration
    (
        "macro-first",
        &[(
            "main.cpp",
            "#define OPEN inline namespace v {\nnamespace o { OPEN int x; } }\nnamespace o { namespace v { int y; } }\n",
        )],
        "v",
    ),
    // `inline` from a macro of its own
    (
        "macro-inl-kw",
        &[(
            "main.cpp",
            "#define INL inline\nnamespace o { INL namespace v { int x; } }\nnamespace o { INL namespace v { int y; } }\n",
        )],
        "v",
    ),
    // nested form with a macro for the whole name
    (
        "macro-nested",
        &[(
            "main.cpp",
            "#define NS o::inline v\nnamespace NS { int x; }\nnamespace o::v { int y; }\n",
        )],
        "v",
    ),
    // a::inline b after plain a { inline namespace b }
    (
        "nested-after",
        &[(
            "main.cpp",
            "namespace a { inline namespace b { int x; } }\nnamespace a::inline b { int y; }\nnamespace a::b::c { int z; }\n",
        )],
        "b",
    ),
    // a::inline b::c, c new and plain
    (
        "nested-c",
        &[(
            "main.cpp",
            "namespace a::inline b::c { int x; }\nnamespace a::b::inline c { int y; }\n",
        )],
        "c",
    ),
    // first declared inline in a dependency header
    (
        "dep-first",
        &[
            ("dep/d.h", "#pragma once\nnamespace legacy { inline namespace v1 { int s(); } }\n"),
            ("b.h", "namespace legacy { inline namespace v1 { int m(); } }\n"),
            ("main.cpp", "#include \"dep/d.h\"\n#include \"b.h\"\n"),
        ],
        "v1",
    ),
    // reopening found through an inline namespace set
    (
        "inline-set-extends",
        &[(
            "main.cpp",
            "namespace o { inline namespace i { inline namespace v { int x; } } namespace v { int y; } }\n",
        )],
        "v",
    ),
    // the reverse: plain in the inline set, `inline` reopening in o (clang: error)
    (
        "inline-set-reverse",
        &[(
            "main.cpp",
            "namespace o { inline namespace i { namespace v { int x; } } inline namespace v { int y; } }\n",
        )],
        "v",
    ),
    // anonymous inline namespace reopened
    (
        "anon",
        &[("main.cpp", "namespace o { inline namespace { int x; } namespace { int y; } }\n")],
        "",
    ),
    // extern "C++" around the first declaration
    (
        "extern-cxx",
        &[(
            "main.cpp",
            "extern \"C++\" { namespace o { inline namespace v { int x; } } }\nnamespace o { namespace v { int y; } }\n",
        )],
        "v",
    ),
    // clang's libstdc++ __atomic hack shape (not a system header here)
    (
        "atomic-hack",
        &[(
            "main.cpp",
            "namespace std { namespace __atomic0 { int x; } inline namespace __atomic0 { int y; } }\n",
        )],
        "__atomic0",
    ),
    // libc++'s shape
    (
        "libcxx",
        &[(
            "main.cpp",
            "#define _LIBCPP_ABI_NAMESPACE __1\n#define B namespace std { inline namespace _LIBCPP_ABI_NAMESPACE {\n#define E } }\nB int x; E\nB int y; E\n",
        )],
        "__1",
    ),
];

fn opening_rows() -> impl Iterator<Item = String> {
    OPENINGS.iter().map(|(tag, files, name)| {
        let (openings, errors) = answers(files, name);
        format!("Q1\t{tag}\tcompiler-query\t{openings:?}\t{errors}")
    })
}

pub(super) fn rows() -> impl Iterator<Item = String> {
    let reads = Q2.iter().map(|probe| {
        let v = Variant {
            class: "Q2",
            name: probe.name,
            policy: "",
            files: probe.files,
            views: probe.views,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        };
        // The forced-include observer already contains the complete witness in
        // a.cpp. Its two forced headers must be read only once per invocation.
        let extra = probe.views.is_none().then_some(probe.check);
        observe_with(&v, &rule(), extra)
    });
    Q8.iter().map(observe).chain(reads).chain(opening_rows())
}
