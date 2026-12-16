//! Unique review b inputs. Source locators refer to Git object `4aaaf074e`.

use super::{Variant, f, pin, pin_with_bound};

// crates/slip_refactor/tests/zz_review194b.rs:241
#[test]
fn wp194_b_q2a_owned_begin_uses_ro_inline_two_blocks() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q2a-owned-begin-uses-ro-inline-two-blocks",
            policy: "stay legacy::s()\n",
            files: &[
                ("dep/cfg.h", "#pragma once\n#define RO_INL inline\n"),
                (
                    "a.h",
                    "#pragma once\n#include <cfg.h>\n#define BEGIN_NS RO_INL namespace legacy {\n#define END_NS }\nBEGIN_NS\ninline int m() { return 0; }\nEND_NS\nBEGIN_NS\ninline int s() { return 0; }\nEND_NS\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:258
#[test]
fn wp194_b_q2a2_owned_begin_uses_ro_namespace_kw() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q2a2-owned-begin-uses-ro-namespace-kw",
            policy: "stay legacy::s()\n",
            files: &[
                ("dep/cfg.h", "#pragma once\n#define RO_NS namespace\n"),
                (
                    "a.h",
                    "#pragma once\n#include <cfg.h>\n#define BEGIN_NS RO_NS legacy {\n#define END_NS }\nBEGIN_NS\ninline int m() { return 0; }\nEND_NS\nBEGIN_NS\ninline int s() { return 0; }\nEND_NS\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:275
#[test]
fn wp194_b_q2a3_owned_begin_uses_ro_inline_mixed() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q2a3-owned-begin-uses-ro-inline-mixed",
            policy: "stay legacy::s()\n",
            files: &[
                ("dep/cfg.h", "#pragma once\n#define RO_INL inline\n"),
                (
                    "a.h",
                    "#pragma once\n#include <cfg.h>\n#define BEGIN_NS RO_INL namespace legacy {\n#define END_NS }\nBEGIN_NS\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\nEND_NS\n",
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

// crates/slip_refactor/tests/zz_review194b.rs:348
#[test]
fn wp194_b_q2c_nested_owned_macros() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q2c-nested-owned-macros",
            policy: "stay legacy::s()\nstay legacy::s2()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define NS namespace\n#define BEGIN_NS NS legacy {\n#define END_NS }\nBEGIN_NS\ninline int s() { return 0; }\ninline int m() { return 0; }\nEND_NS\nBEGIN_NS\ninline int s2() { return 0; }\nEND_NS\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::s2()", "s2"), f("legacy::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// WP-5217 R2: the live CAT(name, space) paste forms a scope keyword.
// Both macro-written namespace openings require placement that Kiln
// cannot certify across the pasted token.
#[test]
fn wp194_b_q2d_paste_forms_namespace() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q2d-paste-forms-namespace",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define CAT(a, b) a##b\n#define BEGIN_NS CAT(name, space) legacy {\nBEGIN_NS\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\nBEGIN_NS\ninline int s2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:384
#[test]
fn wp194_b_q2e_paste_forms_name() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q2e-paste-forms-name",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define CAT(a, b) a##b\nnamespace CAT(leg, acy) {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:400
#[test]
fn wp194_b_q2f_va_args_name() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q2f-va-args-name",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define BEGIN_NS(...) namespace __VA_ARGS__ {\nBEGIN_NS(legacy)\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\nBEGIN_NS(legacy)\ninline int s2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:416
#[test]
fn wp194_b_q2g_va_opt_inline() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q2g-va-opt-inline",
            policy: "stay legacy::s()\nstay legacy::s2()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define BEGIN_NS(...) __VA_OPT__(inline) namespace legacy {\nBEGIN_NS(x)\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\nBEGIN_NS(x)\ninline int s2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::s2()", "s2"), f("legacy::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:436
#[test]
fn wp194_b_q2h_object_to_function_like() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q2h-object-to-function-like",
            policy: "stay legacy::s()\nstay legacy::s2()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define BEGIN_IMPL(n) namespace n {\n#define BEGIN BEGIN_IMPL\n#define LEG legacy\nBEGIN(LEG)\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\nBEGIN(LEG)\ninline int s2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::s2()", "s2"), f("legacy::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:456
#[test]
fn wp194_b_q2i_owned_inl_one_view() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q2i-owned-inl-one-view",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "h.h",
                    "#pragma once\n#ifdef A\n#define INL inline\n#else\n#define INL\n#endif\nINL namespace legacy {\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["h.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:473
#[test]
fn wp194_b_q2j_begin_owned_or_ro_by_view() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q2j-begin-owned-or-ro-by-view",
            policy: "stay legacy::s()\n",
            files: &[
                ("dep/cfg.h", "#pragma once\n#define RO_INL inline\n"),
                (
                    "h.h",
                    "#pragma once\n#include <cfg.h>\n#ifdef A\n#define BEGIN_NS namespace legacy {\n#else\n#define BEGIN_NS RO_INL namespace legacy {\n#endif\nBEGIN_NS\ninline int m() { return 0; }\n}\nBEGIN_NS\ninline int s() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["h.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:491
#[test]
fn wp194_b_q2k_sep_file_nested_form() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q2k-sep-file-nested-form",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define SEP ::\nnamespace legacy SEP v1 {\ninline int s() { return 1; }\ninline int m() { return 2; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::v1::s()", "v1::s"), f("legacy::v1::m()", "v1::m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:507
#[test]
fn wp194_b_q2l_sep_inline_file_nested_form() {
    pin_with_bound(
        &Variant {
            class: "raw-b",
            name: "q2l-sep-inline-file-nested-form",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define SEP ::\nnamespace legacy SEP inline v1 {\ninline int s() { return 1; }\ninline int m() { return 2; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::v1::s()", "v1::s"), f("legacy::v1::m()", "v1::m")],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:523
#[test]
fn wp194_b_q2m_ro_inline_in_nested_form() {
    pin_with_bound(
        &Variant {
            class: "raw-b",
            name: "q2m-ro-inline-in-nested-form",
            policy: "stay legacy::v1::s()\n",
            files: &[
                ("dep/cfg.h", "#pragma once\n#define INL inline\n"),
                (
                    "a.h",
                    "#pragma once\n#include <cfg.h>\nnamespace legacy::INL v1 {\ninline int s() { return 1; }\ninline int m() { return 2; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::v1::s()", "v1::s"), f("legacy::v1::m()", "v1::m")],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:540
#[test]
fn wp194_b_q2n_root_nested_form_stayer_first() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q2n-root-nested-form-stayer-first",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy::v1 {\ninline int s() { return 1; }\ninline int m() { return 2; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::v1::s()", "v1::s"), f("legacy::v1::m()", "v1::m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:555
#[test]
fn wp194_b_q2o_root_nested_form_stayer_last() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q2o-root-nested-form-stayer-last",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 2; }\ninline int s() { return 1; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::v1::s()", "v1::s"), f("legacy::v1::m()", "v1::m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:572
#[test]
fn wp194_b_q2p_owned_begin_sep_ro_inline() {
    pin_with_bound(
        &Variant {
            class: "raw-b",
            name: "q2p-owned-begin-sep-ro-inline",
            policy: "stay legacy::v1::s()\n",
            files: &[
                ("dep/cfg.h", "#pragma once\n#define RO_INL inline\n"),
                (
                    "a.h",
                    "#pragma once\n#include <cfg.h>\n#define SEP ::\n#define BEGIN_NS namespace legacy SEP RO_INL v1 {\nBEGIN_NS\ninline int s() { return 1; }\ninline int m() { return 2; }\n}\nBEGIN_NS\ninline int s2() { return 1; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::v1::s()", "v1::s"), f("legacy::v1::m()", "v1::m")],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:831
#[test]
fn wp194_b_q4e_comment_and_splice_in_header() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q4e-comment-and-splice-in-header",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace /* c { */ leg\\\nacy // x {\n{\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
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

// crates/slip_refactor/tests/zz_review194b.rs:851
#[test]
fn wp194_b_q4f_attrs_both_positions() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q4f-attrs-both-positions",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace [[deprecated]] legacy __attribute__((visibility(\"hidden\"))) {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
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

// crates/slip_refactor/tests/zz_review194b.rs:871
#[test]
fn wp194_b_q4g_header_spans_if() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q4g-header-spans-if",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "h.h",
                    "#pragma once\nnamespace legacy\n#ifdef A\n__attribute__((visibility(\"hidden\")))\n#endif\n{\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["h.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194b.rs:892
#[test]
fn wp194_b_q4h_hash_in_block_comment_line() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q4h-hash-in-block-comment-line",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy /*\n# not a directive\n*/ {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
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

// crates/slip_refactor/tests/zz_review194b.rs:913
#[test]
fn wp194_b_q4i_owned_begin_with_owned_inl() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q4i-owned-begin-with-owned-inl",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define INL inline\n#define BEGIN_NS INL namespace legacy {\nBEGIN_NS\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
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
