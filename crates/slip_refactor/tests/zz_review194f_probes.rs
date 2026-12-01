//! Review 194f probes (not for merge): Q2 (MultiRead), Q3 (pass 1 residual).

#![allow(clippy::too_many_lines)]

mod common;

use std::collections::BTreeMap;

use common::wraps_driver::{
    Variant, clang_check, cure_loop_with, f_if, run_once_with, run_variant,
};
use slip_model::migrate::MigrateRule;

fn rounds_summary(rounds: &[common::migrate_driver::CaseResult]) -> String {
    rounds
        .iter()
        .map(|r| {
            if r.rendered_refusals.is_empty() {
                format!("accepted({:?})", r.edit_set.as_ref().map(|e| e.state))
            } else {
                r.rendered_refusals.iter().cloned().collect::<Vec<_>>().join("; ")
            }
        })
        .collect::<Vec<_>>()
        .join(" => ")
}

// ---------------------------------------------------------------------------
// Q3: pass 1 (read-only first declaration) with movers in the unit.

const O_H: &str =
    "#pragma once\nnamespace legacy { inline namespace v1 { inline int s() { return 1; } } }\n";

const Q3: &[Variant] = &[
    // p1ra: A (o.h first) sees b.h's `inline namespace v1` as an extension
    // (Unknown) holding m; B (no o.h) sees it as the first declaration (Inline)
    // holding n, and does not refuse.
    Variant {
        class: "Q3",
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
        first: &[],
        pre_ill_formed: false,
    },
    // p1rb: the root's other mover w only in B; A's opening local mover m.
    Variant {
        class: "Q3",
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
        first: &[],
        pre_ill_formed: false,
    },
    // p1rc: both observers include o.h; the opening holds m in A, n in B, and a
    // second opening of v1 in another file holds q in B only (A refuses
    // b.h with m; B refuses b.h with n and c.h with q).
    Variant {
        class: "Q3",
        name: "p1rc-readonly-first-two-openings",
        policy: "",
        files: &[
            ("dep/o.h", O_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#else\ninline int n() { return 5; }\n#endif\n} }\n",
            ),
            ("c.h", "#pragma once\nnamespace legacy { namespace v1 { inline int q() { return 6; } } }\n"),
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
        first: &[],
        pre_ill_formed: false,
    },
];

#[test]
fn zz_q3_pass1_residual() {
    for v in Q3 {
        let res = std::panic::catch_unwind(|| run_variant(v));
        match res {
            Ok(rounds) => {
                eprintln!("ZZQ3|{}|runs={}|{}", v.name, rounds.len(), rounds_summary(&rounds));
                for (i, r) in rounds.iter().enumerate() {
                    eprintln!("ZZQ3NOTES|{}|r{i}|{:?}", v.name, r.claim_notes);
                }
            }
            Err(_) => eprintln!("ZZQ3|{}|PANIC", v.name),
        }
    }
}

// ---------------------------------------------------------------------------
// Q2: MultiRead: every way a file is read twice.

/// i1h's b.h: the first reading is a base clause, the second an opening.
const B_I1H: &str = "X\n#undef X\n#define X namespace\nlegacy { constexpr int g() { return 2; } }\n";

struct Q2Probe {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    views: Option<&'static [(&'static str, &'static [&'static str])]>,
    /// clang flags for the check (relative to the tree root).
    check: &'static str,
    edited: &'static str,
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
        edited: "b.h",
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
        edited: "b.h",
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
        edited: "b.h",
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
        edited: "inc/b.h",
    },
    // forced include then `#include`.
    Q2Probe {
        name: "q2a-forced-include-then-include",
        files: &[
            ("pre.h", "namespace other { struct legacy {}; struct acme {}; }\n#define X struct S : other::\n"),
            ("b.h", B_I1H),
            ("a.cpp", ";\nstatic_assert(__is_base_of(other::legacy, S));\n#include \"b.h\"\nstatic_assert(legacy::g() == 2);\n"),
        ],
        views: Some(&[("a.cpp", &["-include", "@ROOT@/pre.h", "-include", "@ROOT@/b.h"])]),
        check: "#include \"pre.h\"\n#include \"b.h\"\n#include \"a.cpp\"\n",
        edited: "b.h",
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
        edited: "b.h",
    },
    // `#embed` of a file the unit also includes: the edit changes the data.
    Q2Probe {
        name: "q2f-embed-and-include",
        files: &[
            ("b.h", "#pragma once\nnamespace legacy { inline int m() { return 1; } }\n"),
            (
                "a.cpp",
                "#include \"b.h\"\nconstexpr unsigned char data[] = {\n#embed \"b.h\"\n};\nstatic_assert(sizeof(data) == 63);\n",
            ),
        ],
        views: None,
        check: "#include \"a.cpp\"\n",
        edited: "b.h",
    },
    // `#embed` in one TU of a header another TU includes: no unit reads it twice.
    Q2Probe {
        name: "q2g-embed-other-tu",
        files: &[
            ("b.h", "#pragma once\nnamespace legacy { inline int m() { return 1; } }\n"),
            (
                "a.cpp",
                "constexpr unsigned char data[] = {\n#embed \"b.h\"\n};\nstatic_assert(sizeof(data) == 63);\n",
            ),
            ("c.cpp", "#include \"b.h\"\nint use() { return legacy::m(); }\n"),
        ],
        views: None,
        check: "#include \"a.cpp\"\n",
        edited: "b.h",
    },
];

#[test]
fn zz_q2_multi_read() {
    let r = MigrateRule::parse("legacy", "acme").unwrap();
    for p in Q2 {
        let res = std::panic::catch_unwind(|| {
            cure_loop_with(&r, &format!("zzq2-{}", p.name), "", p.files, p.views)
        });
        let pre: BTreeMap<String, Vec<u8>> =
            p.files.iter().map(|&(k, s)| (k.to_owned(), s.as_bytes().to_vec())).collect();
        let flags: Vec<String> = Vec::new();
        let fl: Vec<&str> = flags.iter().map(String::as_str).collect();
        let pre_res = clang_check(&format!("zzq2-{}-pre", p.name), &pre, &fl, p.check);
        match res {
            Ok((rounds, _)) => {
                let last = rounds.last().unwrap();
                let post_res =
                    clang_check(&format!("zzq2-{}-post", p.name), &last.actual_post, &fl, p.check);
                let changed = last.actual_post.get(p.edited) != pre.get(p.edited);
                eprintln!(
                    "ZZQ2|{}|pre={pre_res}|post={post_res}|edited_changed={changed}|{}",
                    p.name,
                    rounds_summary(&rounds)
                );
                if changed {
                    eprintln!(
                        "ZZQ2POST|{}|{:?}",
                        p.name,
                        String::from_utf8_lossy(&last.actual_post[p.edited])
                    );
                }
            }
            Err(_) => {
                let one = run_once_with(&r, &format!("zzq2-{}-once", p.name), "", p.files, p.views);
                eprintln!(
                    "ZZQ2|{}|pre={pre_res}|PANIC|once: {:?} fold_error={:?}",
                    p.name, one.rendered_refusals, one.fold_error
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Q8: plan_blocks' N3 relabel (`macro_body` -> `not_plain` when the opening's
// writer is the file): braces a macro writes.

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
        checks: &[common::wraps_driver::f("legacy::s()", "s"), common::wraps_driver::f("legacy::m()", "m")],
        first: &[],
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
        checks: &[common::wraps_driver::f("legacy::s()", "s"), common::wraps_driver::f("legacy::m()", "m")],
        first: &[],
        pre_ill_formed: false,
    },
];

#[test]
fn zz_q8_macro_braces() {
    for v in Q8 {
        let res = std::panic::catch_unwind(|| run_variant(v));
        match res {
            Ok(rounds) => {
                eprintln!("ZZQ8|{}|runs={}|{}", v.name, rounds.len(), rounds_summary(&rounds));
                eprintln!("ZZQ8NOTES|{}|{:?}", v.name, rounds[0].claim_notes);
            }
            Err(_) => eprintln!("ZZQ8|{}|PANIC", v.name),
        }
    }
}

// ---------------------------------------------------------------------------
// Q10 (coordinator, WA-K1 design §7): cross-observer body tiling. One view
// reads two members where the other reads one.

use common::wraps_driver::f;

const Q10: &[Variant] = &[
    // The stayer exists in one view only, between two movers both views read.
    Variant {
        class: "Q10",
        name: "k1a-stayer-under-ifdef-between-movers",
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
        first: &[],
        pre_ill_formed: false,
    },
    // `#ifdef A` / `#else`: the stayer in one view, a mover in the other.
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
        checks: &[
            f("legacy::m()", "m"),
            f_if("legacy::s()", "s", "A"),
            f("legacy::n()", "n"),
        ],
        first: &[],
        pre_ill_formed: false,
    },
    // One macro token is two members (one a stayer) in view A, one member in
    // the other view.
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
        first: &[],
        pre_ill_formed: false,
    },
    // A macro-written linkage block: two members in view A, one in the other.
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
        first: &[],
        pre_ill_formed: false,
    },
    // A written linkage block whose second member is under `#ifdef A` (a stayer).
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
        first: &[],
        pre_ill_formed: false,
    },
];

#[test]
fn zz_q10_cross_observer_tiling() {
    for v in Q10 {
        let res = std::panic::catch_unwind(|| run_variant(v));
        match res {
            Ok(rounds) => {
                eprintln!("ZZQ10|{}|runs={}|{}", v.name, rounds.len(), rounds_summary(&rounds));
                let last = rounds.last().unwrap();
                for (k, b) in &last.actual_post {
                    if k == "a.h" {
                        eprintln!("ZZQ10POST|{}|{:?}", v.name, String::from_utf8_lossy(b));
                    }
                }
            }
            Err(_) => eprintln!("ZZQ10|{}|PANIC", v.name),
        }
    }
}
