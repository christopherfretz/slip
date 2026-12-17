//! Unique review a inputs. Source locators refer to Git object `84ac5333e`.

use super::{Variant, pin, pin_with_bound};

// crates/slip_refactor/tests/zz_review194.rs:166
#[test]
fn wp194_a_p01_runs_comments() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p01-runs-comments",
            policy: "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\nstay legacy::s4()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { // c\n/* lead */ inline int s1() { return 0; } // trailing\n// between\ninline int s2() { return 0; }\ninline int m1() { return 0; }\ninline int s3() { return 0; } /* x */ inline int s4() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:176
#[test]
fn wp194_a_p02_nested_inline() {
    pin_with_bound(
        &Variant {
            class: "raw-a",
            name: "p02-nested-inline",
            policy: "stay legacy::a::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { namespace a::inline v1 {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n} }\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::a::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194.rs:186
#[test]
fn wp194_a_p03_attrs() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p03-attrs",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace __attribute__((visibility(\"hidden\"))) legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:195
#[test]
fn wp194_a_p03b_deprecated() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p03b-deprecated",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace [[deprecated(\"x\")]] legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:267
// Each view skips one `#ifdef A`/`#else` arm holding a plain inline function
// definition. Kiln WP-5400 (Kiln -1883) certifies such arms, so survey
// `wrap_directives::checked_cuts` certifies the cuts around the chain without A6
// and the row wraps in round 1. Before it, Kiln WP-5350's `DeclarationBraces`
// check refused the cut at `#endif`, the survey recorded a plain conditional
// barrier, and `stay_not_honoured` fired without a direct placement note.
#[test]
fn wp194_a_p09_two_d() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p09-two-d",
            policy: "stay legacy::s()\nstay legacy::t()\n",
            files: &[
                (
                    "h.h",
                    "#pragma once\nnamespace legacy {\ninline int m1() { return 0; }\n#ifdef A\ninline int s() { return 0; }\n#else\ninline int t() { return 0; }\n#endif\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:278
#[test]
fn wp194_a_p10_include_nested_opening() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p10-include-nested-opening",
            policy: "stay legacy::detail::s()\n",
            files: &[
                (
                    "inner.inc",
                    "namespace detail {\ninline int s() { return 0; }\ninline int m3() { return 0; }\n}\n",
                ),
                (
                    "a.h",
                    "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#include \"inner.inc\"\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:299
// The identity cure compiles; verify rejects the exact kept static function.
#[test]
fn wp194_a_p12_leading_attrs() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p12-leading-attrs",
            policy: "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\nstay legacy::sc()\nstay legacy::sv\nstay legacy::ST\n",
            files: &[
                (
                    "dep/abi.h",
                    "#pragma once\n#define LLVM_ABI __attribute__((visibility(\"default\")))\n",
                ),
                (
                    "a.h",
                    "#pragma once\n#include <abi.h>\nnamespace legacy {\ninline int m1() { return 0; }\n[[nodiscard]] inline int s1() { return 0; }\ninline int m2() { return 0; }\nLLVM_ABI inline int s2() { return 0; }\ninline int m3() { return 0; }\n__attribute__((used)) inline int s3() { return 3; }\ninline int m4() { return 0; }\nextern \"C\" inline int sc() { return 0; }\ninline int m5() { return 0; }\nalignas(16) inline int sv = 0;\ninline int m6() { return 0; }\ntemplate <class T>\nstruct ST {};\ninline int m7() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:310
#[test]
fn wp194_a_p13_trailing() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p13-trailing",
            policy: "stay legacy::sf()\nstay legacy::sa\nstay legacy::sb\nstay legacy::SS\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy {\ninline int m1() { return 0; }\ninline void sf() {};\ninline int m2() { return 0; }\ninline int sa = 1, sb = 2;\ninline int m3() { return 0; }\nstruct SS { } ;\ninline int m4() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:320
#[test]
fn wp194_a_p14_empty_macro_first() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p14-empty-macro-first",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define EMPTY\nnamespace legacy {\nEMPTY\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:329
#[test]
fn wp194_a_p14b_pragma_op_first() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p14b-pragma-op-first",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy {\n_Pragma(\"clang diagnostic push\")\ninline int s() { return 0; }\ninline int m() { return 0; }\n_Pragma(\"clang diagnostic pop\")\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:338
#[test]
fn wp194_a_p14c_pragma_dir_first() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p14c-pragma-dir-first",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy {\n#pragma pack(push, 1)\ninline int s() { return 0; }\ninline int m() { return 0; }\n#pragma pack(pop)\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:348
#[test]
fn wp194_a_p16_hidden_friend() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p16-hidden-friend",
            policy: "stay legacy::S\nstay legacy::adl(legacy::S)\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\nstruct S { friend int hf(S) { return 1; } };\ninline int adl(S) { return 2; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:358
#[test]
fn wp194_a_p17_deep_first_last() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p17-deep-first-last",
            policy: "stay legacy::a::s1()\nstay legacy::a::s2()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy {\nnamespace a {\ninline int s1() { return 0; }\ninline int m() { return 0; }\ninline int s2() { return 0; }\n}\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:368
#[test]
fn wp194_a_p19_alias_inside() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p19-alias-inside",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace other { inline int v = 1; }\nnamespace legacy {\nnamespace al = other;\ninline int m() { return 0; }\ninline int s() { return al::v; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:378
#[test]
fn wp194_a_p20_macro_member_run() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p20-macro-member-run",
            policy: "stay legacy::s1()\nstay legacy::s2()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define DECL(n) inline int n() { return 0; }\nnamespace legacy {\ninline int m() { return 0; }\nDECL(s1)\ninline int s2() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:388
#[test]
fn wp194_a_p21_ifndef_member_first() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p21-ifndef-member-first",
            policy: "stay legacy::S\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy {\nstruct S {\n#ifndef NDEBUG\n  int dbg;\n#endif\n  int x;\n};\ninline int m() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// WP-5217 R1: MAYBE contributes a member only under -DA. No one
// arm can be waived across both views, so the run holds m0 and m.
#[test]
fn wp194_a_p24b_mixed_runs_by_observer() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p24b-mixed-runs-by-observer",
            policy: "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\n",
            files: &[
                (
                    "h.h",
                    "#pragma once\n#ifdef A\n#define MAYBE inline int s2() { return 2; }\n#else\n#define MAYBE\n#endif\nnamespace legacy {\ninline int m0() { return 0; }\ninline int s1() { return 1; }\nMAYBE\ninline int s3() { return 3; }\ninline int m() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:473
#[test]
fn wp194_a_cure_macro_body_ro() {
    pin(
        &Variant {
            class: "raw-a",
            name: "cure-macro-body-ro",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "dep/ns.h",
                    "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n",
                ),
                (
                    "a.h",
                    "#pragma once\n#include <ns.h>\nBEGIN_NS\ninline int m() { return 0; }\ninline int s() { return 0; }\nEND_NS\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:485
#[test]
fn wp194_a_cure_crossing() {
    pin(
        &Variant {
            class: "raw-a",
            name: "cure-crossing",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\ninline int m() { return 0; }\nPRE s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194.rs:496
#[test]
fn wp194_a_cure_macro_body_member() {
    pin(
        &Variant {
            class: "raw-a",
            name: "cure-macro-body-member",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define TWO inline int m0() { return 0; } inline int s() { return 0; }\nnamespace legacy {\ninline int m() { return 0; }\nTWO\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}
