//! Re-check 2 of WP-297 FR2 probes (review-297r2). Not for landing as-is.

#[path = "../../slip_refactor/tests/common/mod.rs"]
mod common;
#[path = "../../../tests/common/wraps_driver.rs"]
mod wraps_driver;

use slip_model::migrate::MigrateRule;
use wraps_driver::{Variant, cure_loop_with, f, observe, observe_with, rule};

const W2_INLINE_ROOT: &str = "#pragma once\ninline namespace legacy {\ninline int m() { return 1; }\ninline int s() { return 0; }\n}\n";
const W2_ATTR_ONE_VIEW: &str = "#pragma once\n#ifdef A\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\nnamespace ATTR legacy {\ninline int m() { return 1; }\ninline int s() { return 0; }\n}\n";
const W2C: &str = "#pragma once\ninline namespace legacy {\ninline int s() { return 0; }\n}\ninline namespace legacy {\ninline int m() { return 1; }\n}\n";
const W2D: &str = "#pragma once\nnamespace legacy __attribute__((visibility(\"default\"))) {\ninline int m() { return 1; }\n}\n";

fn out_dir() -> std::path::PathBuf {
    std::path::PathBuf::from("/build/slip-helper/zz-review-297r2/images")
}

/// Dump the cured image of `v` under `r` (pre and post) for an outside clang run.
fn dump(v: &Variant<'_>, r: &MigrateRule) -> String {
    let (rounds, policy) = cure_loop_with(r, &format!("r2dump-{}", v.name), v.policy, v.files, v.views);
    let last = rounds.last().unwrap();
    let base = out_dir().join(v.name);
    for (tag, map) in [
        ("pre", v.files.iter().map(|(n, b)| ((*n).to_owned(), b.as_bytes().to_vec())).collect()),
        ("post", last.actual_post.clone()),
    ] {
        let map: std::collections::BTreeMap<String, Vec<u8>> = map;
        for (name, bytes) in &map {
            let p = base.join(tag).join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, bytes).unwrap();
        }
    }
    std::fs::write(base.join("policy"), &policy).unwrap();
    let states: Vec<_> = rounds
        .iter()
        .map(|round| format!("{:?}:{:?}", round.edit_set.as_ref().map(|s| s.state), round.rendered_refusals))
        .collect();
    format!("{}\t{states:?}\t{policy:?}", v.name)
}

#[test]
fn zz_r2_dump_w2_single_images() {
    let a = &[("a.h", W2_INLINE_ROOT), ("a.cpp", "#include \"a.h\"\n")][..];
    let b = &[("a.h", W2_ATTR_ONE_VIEW), ("a.cpp", "#include \"a.h\"\n"), ("b.cpp", "#include \"a.h\"\n")][..];
    let c = &[("a.h", W2C), ("a.cpp", "#include \"a.h\"\n")][..];
    let checks = &[f("legacy::m()", "m"), f("legacy::s()", "s")][..];
    let views_ab: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("b.cpp", &[])];
    let mk = |name: &'static str, policy: &'static str, files, views| Variant {
        class: "R2",
        name,
        policy,
        files,
        views,
        include: &["a.h"],
        checks,
        pre_ill_formed: false,
    };
    let cases = [
        mk("w2a-single", "stay legacy::s()\n", a, None),
        mk("w2b-single", "", b, Some(views_ab)),
        mk("w2c-single", "stay legacy::s()\n", c, None),
        mk("w2a-pinned-single", "stay legacy::s()\nstay legacy::m()\n", a, None),
        mk("w2b-pinned-single", "stay legacy::s()\nstay legacy::m()\n", b, Some(views_ab)),
    ];
    for v in &cases {
        eprintln!("DUMP {}", dump(v, &rule()));
    }
}

/// V2: w2d, the explained absence, under the one-component rule.
#[test]
fn zz_r2_w2d_single_component() {
    let v = Variant {
        class: "R2",
        name: "w2d-single",
        policy: "",
        files: &[("a.h", W2D), ("a.cpp", "#include \"a.h\"\n")],
        views: None,
        include: &["a.h"],
        checks: &[f("legacy::m()", "m")],
        pre_ill_formed: false,
    };
    eprintln!("ROW {}", observe(&v));
    eprintln!("DUMP {}", dump(&v, &rule()));
}

/// V1: fr6-placement-multi-inst stops on its ill-formed input (an unguarded
/// header of inline definitions read twice). A well-formed twin that still reads
/// the root's file twice: declarations only.
#[test]
fn zz_r2_placement_multi_inst_well_formed() {
    let v = Variant {
        class: "R2",
        name: "multi-inst-decls",
        policy: "stay legacy::s()\n",
        files: &[
            ("h.h", "namespace legacy {\nint m();\nint s();\n}\n"),
            ("a.cpp", "#include \"h.h\"\n#include \"h.h\"\n"),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    };
    eprintln!("ROW {}", observe(&v));
    let v2 = Variant {
        name: "multi-inst-decls-nopolicy",
        policy: "",
        ..v
    };
    eprintln!("ROW {}", observe(&v2));
    // Same under the multi-component rule (control: to_tail).
    let multi = MigrateRule::parse("legacy", "acme::v2").unwrap();
    eprintln!("ROW {}", observe_with(&v, &multi, None));
}

/// V1b: what the declarations-only twin's empty plan is, and well-formed
/// multi-instance shapes with something to move.
#[test]
fn zz_r2_multi_inst_more() {
    let cases: &[(&str, &str, &[(&str, &str)])] = &[
        ("decls-twice", "", &[("h.h", "namespace legacy {\nint m();\nint s();\n}\n"), ("a.cpp", "#include \"h.h\"\n#include \"h.h\"\n")]),
        ("decls-once", "", &[("h.h", "namespace legacy {\nint m();\nint s();\n}\n"), ("a.cpp", "#include \"h.h\"\n")]),
        ("decls-twice-defs", "stay legacy::s()\n", &[("h.h", "namespace legacy {\nint m();\nint s();\n}\n"), ("a.cpp", "#include \"h.h\"\n#include \"h.h\"\nnamespace legacy { int m() { return 1; } int s() { return 2; } }\n")]),
        ("typedefs-twice", "stay legacy::s\n", &[("h.h", "namespace legacy {\ntypedef int m;\ntypedef long s;\n}\n"), ("a.cpp", "#include \"h.h\"\n#include \"h.h\"\n")]),
        ("typedefs-twice-nopolicy", "", &[("h.h", "namespace legacy {\ntypedef int m;\ntypedef long s;\n}\n"), ("a.cpp", "#include \"h.h\"\n#include \"h.h\"\n")]),
        ("inline-defs-guarded", "stay legacy::s()\n", &[("h.h", "#pragma once\nnamespace legacy {\ninline int m() { return 1; }\ninline int s() { return 2; }\n}\n"), ("a.cpp", "#include \"h.h\"\n#include \"h.h\"\n")]),
    ];
    for (name, policy, files) in cases {
        let r = wraps_driver::run_once(&format!("r2more-{name}"), policy, files, None);
        let state = r.edit_set.as_ref().map(|s| s.state);
        let refs: Vec<String> = r
            .edit_set
            .as_ref()
            .map(|s| s.refusals.iter().map(|x| format!("{:?}", x)).collect())
            .unwrap_or_default();
        let changed: Vec<_> = files
            .iter()
            .filter(|(n, b)| r.actual_post.get(*n).map(|p| p.as_slice()) != Some(b.as_bytes()))
            .map(|(n, _)| *n)
            .collect();
        eprintln!(
            "MORE {name}\tfold_err={:?}\tstate={state:?}\trendered={:?}\tchanged={changed:?}\trefusals={}",
            r.fold_error,
            r.rendered_refusals,
            refs.join(" | ").chars().take(1500).collect::<String>()
        );
    }
}
