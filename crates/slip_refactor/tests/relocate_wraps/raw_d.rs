//! Unique review d inputs. Source locators refer to Git object `a6b168eee`.

use super::{Variant, f, f_if, pin, pin_with_bound};

// crates/slip_refactor/tests/zz_review194d.rs:312
#[test]
fn wp194_d_q2a1_arg_macro_undefined() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2a1-arg-macro-undefined",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define NM(x) x\n#define V v1\nnamespace legacy::NM(V) {\ninline int m() { return 0; }\n#undef V\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:317
#[test]
fn wp194_d_q2a2_empty_arg_funclike_redefined() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2a2-empty-arg-funclike-redefined",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define NM() v1\nnamespace legacy::NM() {\ninline int m() { return 0; }\n#undef NM\n#define NM() v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef NM\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:323
#[test]
fn wp194_d_q2b1_depth2_body_ident_becomes_macro() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2b1-depth2-body-ident-becomes-macro",
            policy: "stay legacy::C::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define A B\n#define B C\nnamespace legacy::A {\ninline int m() { return 0; }\n#define C v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef C\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::C::s()", "C::s"),
                f("legacy::C::m()", "C::m"),
                f("legacy::C::m2()", "C::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:327
#[test]
fn wp194_d_q2b2_depth1_undefined_intermediate_defined() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2b2-depth1-undefined-intermediate-defined",
            policy: "stay legacy::B::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define A B\nnamespace legacy::A {\ninline int m() { return 0; }\n#define B v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef B\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::B::s()", "B::s"),
                f("legacy::B::m()", "B::m"),
                f("legacy::B::m2()", "B::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:333
#[test]
fn wp194_d_q2b3_uninvoked_funclike_in_body_redefined() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2b3-uninvoked-funclike-in-body-redefined",
            policy: "stay legacy::F::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define F(x) x\n#define A F\nnamespace legacy::A {\ninline int m() { return 0; }\n#undef F\n#define F v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef F\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::F::s()", "F::s"),
                f("legacy::F::m()", "F::m"),
                f("legacy::F::m2()", "F::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:338
#[test]
fn wp194_d_q2b4_depth3_innermost_redefined() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2b4-depth3-innermost-redefined",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define A B\n#define B C\n#define C v1\nnamespace legacy::A {\ninline int m() { return 0; }\n#undef C\n#define C v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef C\n#define C v1\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:343
#[test]
fn wp194_d_q2c1_push_define_pop_around_stayer() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2c1-push-define-pop-around-stayer",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 0; }\n#pragma push_macro(\"v1\")\n#define v1 v2\ninline int s() { return 0; }\n#pragma pop_macro(\"v1\")\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:348
#[test]
fn wp194_d_q2c2_directive_pop_restores_older() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2c2-directive-pop-restores-older",
            policy: "stay legacy::v2::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define NS1 v1\n#pragma push_macro(\"NS1\")\n#undef NS1\n#define NS1 v2\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#pragma pop_macro(\"NS1\")\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n",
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
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:353
#[test]
fn wp194_d_q2c3_push_pop_nothing_between() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2c3-push-pop-nothing-between",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 0; }\n#pragma push_macro(\"v1\")\n#pragma pop_macro(\"v1\")\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:358
#[test]
fn wp194_d_q2k_undef_header_macro() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2k-undef-header-macro",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define NS1 v1\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#undef NS1\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:363
#[test]
fn wp194_d_q2i_ro_member_include_redefines() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2i-ro-member-include-redefines",
            policy: "stay legacy::v1::s()\n",
            files: &[
                ("dep/redef.h", "#define v1 v2\n"),
                (
                    "a.h",
                    "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 0; }\n#include <redef.h>\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:369
#[test]
fn wp194_d_q2h_owned_macro_opening_name_redefined() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2h-owned-macro-opening-name-redefined",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define OPEN_V1 namespace v1 {\nnamespace legacy {\nOPEN_V1\ninline int m() { return 0; }\n#define v1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:374
#[test]
fn wp194_d_q2e1_nested_opening_in_member_include() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2e1-nested-opening-in-member-include",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "inner.h",
                    "namespace v1 {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                (
                    "a.h",
                    "#pragma once\nnamespace legacy {\ninline int x() { return 0; }\n#include \"inner.h\"\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
                f("legacy::x()", "x"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:380
#[test]
fn wp194_d_q2e2_root_stayer_member_include_movers() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2e2-root-stayer-member-include-movers",
            policy: "stay legacy::s()\n",
            files: &[
                ("inner.h", "namespace v1 {\ninline int m() { return 0; }\n}\n"),
                (
                    "a.h",
                    "#pragma once\nnamespace legacy {\ninline int x() { return 0; }\ninline int s() { return 0; }\n#include \"inner.h\"\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::x()", "x"), f("legacy::v1::m()", "v1::m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:386
#[test]
fn wp194_d_q2f1_attr_expansion_nested_string_macro_redefined() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2f1-attr-expansion-nested-string-macro-redefined",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define STR \"default\"\n#define VIS __attribute__((visibility(STR)))\nnamespace VIS legacy {\ninline int m() { return 0; }\n#undef STR\n#define STR \"hidden\"\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef STR\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:394
#[test]
fn wp194_d_q2f3_attr_expansion_nested_funclike_redefined() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2f3-attr-expansion-nested-funclike-redefined",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define VISF(x) visibility(x)\n#define VIS __attribute__((VISF(\"default\")))\nnamespace VIS legacy {\ninline int m() { return 0; }\n#undef VISF\n#define VISF(x) )\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef VISF\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:399
#[test]
fn wp194_d_q2g1_file_builtin_in_attribute() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2g1-file-builtin-in-attribute",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace [[deprecated(__FILE__)]] legacy {\ninline int m() { return 0; }\n#line 40 \"other.h\"\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:404
#[test]
fn wp194_d_q2g2_has_cpp_attribute_in_header() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2g2-has-cpp-attribute-in-header",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define HC __has_cpp_attribute(nodiscard)\nnamespace [[gnu::aligned(HC ? 8 : 8)]] legacy {\ninline int m() { return 0; }\n#define nodiscard zz\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef nodiscard\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:409
#[test]
fn wp194_d_q2l_define_undef_before_run() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2l-define-undef-before-run",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 0; }\n#define v1 v2\n#undef v1\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:424
#[test]
fn wp194_d_q2m2_middle_opening_becomes_macro() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2m2-middle-opening-becomes-macro",
            policy: "stay legacy::mid::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { namespace mid { namespace v1 {\ninline int m() { return 0; }\n#define mid zz\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef mid\n} } }\n",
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
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:440
#[test]
fn wp194_d_q2d1_redefinition_through_guarded_include_one_view() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2d1-redefinition-through-guarded-include-one-view",
            policy: "stay legacy::v1::s()\n",
            files: &[
                ("redef.h", "#define v1 v2\n"),
                (
                    "a.h",
                    "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 0; }\n#ifdef B\n#include \"redef.h\"\n#endif\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
                ("b.cpp", "#include \"a.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DB"]), ("b.cpp", &[])]),
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:447
#[test]
fn wp194_d_q2d2_command_line_macro_undefined_in_one_view() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2d2-command-line-macro-undefined-in-one-view",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#ifdef B\n#undef NS1\n#endif\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
                ("b.cpp", "#include \"a.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DB", "-DNS1=v1"]), ("b.cpp", &["-DNS1=v1"])]),
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:466
#[test]
fn wp194_d_q3a_command_line_inline_one_view() {
    pin_with_bound(
        &Variant {
            class: "raw-d",
            name: "q3a-command-line-inline-one-view",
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
                ("b.cpp", "#include \"b.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-Dinline="]), ("b.cpp", &[])]),
            include: &["b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:473
#[test]
fn wp194_d_q3c_empty_inline_in_one_tu_only() {
    pin_with_bound(
        &Variant {
            class: "raw-d",
            name: "q3c-empty-inline-in-one-tu-only",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                ("def.h", "#define inline\n"),
                (
                    "b.h",
                    "#pragma once\nnamespace legacy::inline v1 {\nstatic int m() { return 2; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"def.h\"\n#include \"b.h\"\n"),
                ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n"),
            ],
            views: None,
            include: &["a.h", "b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:481
#[test]
fn wp194_d_q3b_inline_macro_defined_after() {
    pin_with_bound(
        &Variant {
            class: "raw-d",
            name: "q3b-inline-macro-defined-after",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy::inline v1 {\ninline int m() { return 2; }\n}\n#define inline inline\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &["b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:490
#[test]
fn wp194_d_q3d_ha1_ro_first_unqualified_call() {
    pin_with_bound(
        &Variant {
            class: "raw-d",
            name: "q3d-ha1-ro-first-unqualified-call",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "dep/ro.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 { inline int s() { return 1; } } }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include <ro.h>\n#define inline\nnamespace legacy::inline v1 {\nstatic int m() { return 2; }\n}\n#undef inline\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &["b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:512
// View B skips `#ifdef A` holding the plain inline function definition
// `inline int m() { return 0; }`. Kiln WP-5400 (Kiln -1883) certifies such arms,
// so H2 admits the cut after `#endif` without A6 and the row wraps in round 1
// (Kiln WP-5350's `DeclarationBraces` check refused that cut before it).
#[test]
fn wp194_d_q4a_mover_in_one_observer_only() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q4a-mover-in-one-observer-only",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "h.h",
                    "#pragma once\nnamespace legacy {\n#ifdef A\ninline int m() { return 0; }\n#endif\ninline int s() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["h.h"],
            checks: &[f("legacy::s()", "s"), f_if("legacy::m()", "m", "A")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:519
#[test]
fn wp194_d_q4b_hidden_group_only_mover() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q4b-hidden-group-only-mover",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "h.h",
                    "#pragma once\nnamespace legacy {\n#ifdef NEVER\ninline int m() { return 0; }\n#endif\ninline int s() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
            ],
            views: None,
            include: &["h.h"],
            checks: &[f("legacy::s()", "s")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:524
#[test]
fn wp194_d_q4d_plain_reopening_mover_in_one_observer() {
    pin_with_bound(
        &Variant {
            class: "raw-d",
            name: "q4d-plain-reopening-mover-in-one-observer",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\ninline int t() { return 3; }\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
                ("b.cpp", "#include \"b.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["b.h"],
            checks: &[
                f("legacy::v1::s()", "s"),
                f_if("legacy::v1::m()", "m", "A"),
                f("legacy::v1::t()", "t"),
            ],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:540
#[test]
fn wp194_d_q4e_directive_header_mover_in_one_observer() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q4e-directive-header-mover-in-one-observer",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "h.h",
                    "#pragma once\nnamespace legacy\n#define X 1\n{\n#ifdef A\ninline int m() { return 0; }\n#endif\ninline int s() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["h.h"],
            checks: &[f("legacy::s()", "s"), f_if("legacy::m()", "m", "A")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:547
#[test]
fn wp194_d_q4f_mover_only_in_tu_that_skips_inline_first() {
    pin_with_bound(
        &Variant {
            class: "raw-d",
            name: "q4f-mover-only-in-tu-that-skips-inline-first",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n"),
                ("b.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &["a.h", "b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:580
#[test]
fn wp194_d_dbg_q4d2_a_only() {
    pin_with_bound(
        &Variant {
            class: "raw-d",
            name: "dbg-q4d2-a-only",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
                ("b.cpp", "#include \"b.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"])]),
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:582
#[test]
fn wp194_d_dbg_q4d2_both_pinned() {
    pin_with_bound(
        &Variant {
            class: "raw-d",
            name: "dbg-q4d2-both-pinned",
            policy: "stay legacy::v1::s()\nstay legacy::v1::m()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
                ("b.cpp", "#include \"b.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\nstay legacy::v1::m\n",
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:660
#[test]
fn wp194_d_dbg_q4g_a_only() {
    pin_with_bound(
        &Variant {
            class: "raw-d",
            name: "dbg-q4g-a-only",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "c.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
                ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"])]),
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194d.rs:668
#[test]
fn wp194_d_q4g_pinned_m() {
    pin_with_bound(
        &Variant {
            class: "raw-d",
            name: "q4g-pinned-m",
            policy: "stay legacy::v1::s()\nstay legacy::v1::m()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "c.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                (
                    "chk.h",
                    "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n",
                ),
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
        None,
        "stay legacy::v1::s\nstay legacy::v1::m\n",
    );
}
