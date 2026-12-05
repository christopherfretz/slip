//! Re-check 1 of WP-297 fix round 1: reviewer probes (not for landing as-is).

#[path = "../../slip_refactor/tests/common/mod.rs"]
mod common;
#[path = "../../../tests/common/wraps_driver.rs"]
mod wraps_driver;

use std::collections::BTreeMap;
use wraps_driver::{Variant, clang_observers, f, observe, observe_with, rule};

const W2_INLINE_ROOT: &str = "#pragma once\ninline namespace legacy {\ninline int m() { return 1; }\ninline int s() { return 0; }\n}\n";
const W2_ATTR_ONE_VIEW: &str = "#pragma once\n#ifdef A\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\nnamespace ATTR legacy {\ninline int m() { return 1; }\ninline int s() { return 0; }\n}\n";

/// R-1: the W2 shapes (archive w2a/w2b, raw w2a/w2b-pinned) only ever run under
/// `legacy -> acme::v2`, which stops at `to_tail`. Does the same input reach
/// planning under the single-component rule?
#[test]
fn zz_w2_shapes_under_single_component_rule() {
    let a = Variant {
        class: "zz",
        name: "zz-w2a-single",
        policy: "stay legacy::s()\n",
        files: &[("a.h", W2_INLINE_ROOT), ("a.cpp", "#include \"a.h\"\n")],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::m()", "m"), f("legacy::s()", "s")],
        pre_ill_formed: false,
    };
    let a_pinned = Variant {
        name: "zz-w2a-pinned-single",
        policy: "stay legacy::s()\nstay legacy::m()\n",
        ..a
    };
    let b = Variant {
        class: "zz",
        name: "zz-w2b-single",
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
    };
    let b_pinned = Variant {
        name: "zz-w2b-pinned-single",
        policy: "stay legacy::s()\nstay legacy::m()\n",
        ..b
    };
    let c = Variant {
        class: "zz",
        name: "zz-w2c-single",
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
    };
    let mut out = Vec::new();
    for v in [&a, &a_pinned, &b, &b_pinned, &c] {
        let row = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| observe(v)))
            .unwrap_or_else(|e| {
                format!(
                    "{}\tPANIC {}",
                    v.name,
                    e.downcast_ref::<String>().cloned().unwrap_or_default()
                )
            });
        out.push(row);
    }
    // And under the archive's own rule, to show the stop.
    let v2 = slip_model::migrate::MigrateRule::parse("legacy", "acme::v2").unwrap();
    out.push(observe_with(&a, &v2, None));
    eprintln!("ZZW2\n{}", out.join("\n"));
}

/// R-2: Clang reuse must not treat a renamed file with identical bytes as
/// unchanged (the map comparison must include paths, not only contents).
#[test]
fn zz_clang_reuse_sees_a_moved_file() {
    let files = &[
        ("a.cpp", "#include \"api.h\"\n"),
        ("api.h", "namespace legacy { int x; }\n"),
    ];
    let case = Variant {
        class: "zz",
        name: "zz-moved",
        policy: "",
        files,
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    };
    let pre: BTreeMap<_, _> =
        files.iter().map(|&(name, body)| (name.to_owned(), body.as_bytes().to_vec())).collect();
    let mut post = pre.clone();
    let body = post.remove("api.h").unwrap();
    post.insert("moved.h".to_owned(), body);
    let got = clang_observers(&case, &pre, &post, &[("a.cpp", &[])], &[], None);
    assert_eq!(got[0].1, "ok");
    assert!(got[0].2.starts_with("ERR("), "{got:?}");
    // Same bytes, same paths, different observer flags between runs is not a
    // thing the harness can express: pre and post share one `flags` slice.
    let strict = &[("a.cpp", &["-DX=1"][..])];
    let same = clang_observers(&case, &pre, &pre, strict, &[], None);
    assert_eq!(same[0].1, same[0].2);
    let _ = rule();
}
