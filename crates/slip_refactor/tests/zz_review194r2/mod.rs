//! Review probes (round 2): placement refusals at the new Kiln pin.
use super::*;
use slip_model::edits::Stance;

fn refusals(fx: &Fixture, main: &str, args: &[&str], out: &FoldOutput) -> Vec<String> {
    let plan = fx.plan_observer(main, args, &out.basis, &out.parts_bytes).expect("plan");
    let v: Vec<String> = plan
        .edits
        .claims
        .iter()
        .filter(|c| c.stance == Stance::Refuse)
        .map(|c| {
            let notes: Vec<String> =
                c.notes.iter().map(|n| String::from_utf8_lossy(n).into_owned()).collect();
            format!("{:?} notes={notes:?}", c.reason)
        })
        .collect();
    eprintln!("ZZ {main} {args:?}: refusals={v:?} insertions={}", plan.edits.insertions.len());
    v
}

/// Main's w1 fixture: the macro named `namespace` is defined in an `#ifdef A`
/// arm after the namespace closes. Observer B (-DB) wrapped on main.
#[test]
fn zz_w1_original_fixture_b_wraps() {
    let fx = Fixture::build(
        "zz_w1_orig",
        &[(
            "a.cpp",
            "namespace legacy {\nint s() { return 0; }\n#ifdef A\nint ma() { return 1; }\n\
             #endif\n#ifdef B\nint mb() { return 2; }\n#endif\n}\n\
             #ifdef A\n#define namespace namespace\n#endif\n",
        )],
        &[("a.cpp", &["-DA"]), ("a.cpp", &["-DB"])],
    );
    let mut opts = fx.opts();
    opts.policy = Policy::parse("stay legacy::s()\n").unwrap();
    let out = fx.fold_with(&mut opts).expect("fold");
    let _ = refusals(&fx, "a.cpp", &["-DA"], &out);
    let b = refusals(&fx, "a.cpp", &["-DB"], &out);
    assert!(b.is_empty(), "B refuses: {b:?}");
}

/// raw-d q4a: one conditional mover in a header read by two views.
#[test]
fn zz_q4a_conditional_mover_two_views() {
    let fx = Fixture::build(
        "zz_q4a",
        &[
            (
                "h.h",
                "#pragma once\nnamespace legacy {\n#ifdef A\ninline int m() { return 0; }\n#endif\ninline int s() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        &[("a.cpp", &["-DA"]), ("b.cpp", &[])],
    );
    let mut opts = fx.opts();
    opts.policy = Policy::parse("stay legacy::s()\n").unwrap();
    let out = fx.fold_with(&mut opts).expect("fold");
    let a = refusals(&fx, "a.cpp", &["-DA"], &out);
    let b = refusals(&fx, "b.cpp", &[], &out);
    assert!(a.is_empty() && b.is_empty(), "refusals A={a:?} B={b:?}");
}

/// raw-a p09: #ifdef A / #else stayers between two movers, two views.
#[test]
fn zz_p09_two_d() {
    let fx = Fixture::build(
        "zz_p09",
        &[
            (
                "h.h",
                "#pragma once\nnamespace legacy {\ninline int m1() { return 0; }\n#ifdef A\ninline int s() { return 0; }\n#else\ninline int t() { return 0; }\n#endif\ninline int m2() { return 0; }\n}\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        &[("a.cpp", &["-DA"]), ("b.cpp", &[])],
    );
    let mut opts = fx.opts();
    opts.policy = Policy::parse("stay legacy::s()\nstay legacy::t()\n").unwrap();
    let out = fx.fold_with(&mut opts).expect("fold");
    let a = refusals(&fx, "a.cpp", &["-DA"], &out);
    let b = refusals(&fx, "b.cpp", &[], &out);
    assert!(a.is_empty() && b.is_empty(), "refusals A={a:?} B={b:?}");
}
