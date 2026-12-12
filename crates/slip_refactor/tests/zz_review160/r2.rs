//! Review probes for WP-400, round 2: the contested shared-header site pins the
//! guard's movers. Each test states the behaviour the review expects.

use super::*;

/// Converges `files` under `policy`, staying every pin of a refused round, until
/// the set is accepted or `max` rounds pass. Asserts no round pins none. Returns
/// each round's (refusals, pins) and the last round's `Done`.
fn zz2_fold(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    policy: &str,
    max: usize,
) -> (Vec<(Vec<String>, Vec<String>)>, Done) {
    let mut policy = policy.to_string();
    let mut log = Vec::new();
    for r in 0..max {
        let done = converge(&format!("{tag}_r{r}"), files, obs, &policy);
        let run = engine(&done);
        eprintln!(
            "ZZ2 {tag} round {r}: accepted={} clang_ok={} pin_none={} refusals={:?} pins={:?}",
            run.accepted, run.clang_ok, run.pin_none, run.refusals, run.pins
        );
        assert_eq!(run.pin_none, 0, "{tag} round {r} pins none\n{}", done.summary());
        log.push((run.refusals.clone(), run.pins.clone()));
        if run.accepted || run.pins.is_empty() {
            for (f, _) in files {
                eprintln!("--- {f}\n{}", engine_text(&done, f));
            }
            return (log, done);
        }
        for p in &run.pins {
            policy.push_str(&format!("\nstay {}", p.trim_end_matches("()")));
        }
    }
    panic!("{tag}: not accepted in {max} rounds: {log:?}");
}

fn zz2_accepted_compiles(tag: &str, done: &Done, mains: &[&str]) {
    let run = engine(done);
    assert!(run.accepted && run.clang_ok, "{tag}: {:?}\n{}", run.refusals, done.summary());
    let (pre, post) = case_exits(done, mains);
    assert_eq!(pre, post, "{tag}: exits differ");
}

const POLICY: &str = "stay legacy::remarks::Magic\nstay legacy::yaml::remarks::Deep";

/// Attack 1, nested guard + another leader name in a shared header: `a.cpp`'s
/// guard of `legacy::yaml::remarks` opens `acme::yaml`; `c.cpp` has no guard.
/// The leader `yaml` of `yaml::remarks::Deep` in `l.h` is respelled by `a.cpp`
/// and kept by `c.cpp`: contested, must pin (the nested guard's mover), then
/// converge to an accepted image that compiles.
#[test]
fn zz160r2_nested_guard_shared_header() {
    let l = "#pragma once\n#include \"h.h\"\ninline int lead() { return yaml::remarks::Deep; }\n";
    let a = "#include \"h.h\"\nusing namespace legacy;\nusing namespace legacy::yaml::remarks;\n#include \"l.h\"\nint g() { return lead() - 2; }\n";
    let c = "#include \"h.h\"\nnamespace legacy { int mm(); }\nusing namespace legacy;\n#include \"l.h\"\nint c() { return lead() - 9 + legacy::mm(); }\n";
    let files = [("h.h", WP400_H), ("m.cpp", WP400_M), ("l.h", l), ("a.cpp", a), ("c.cpp", c)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..]), ("c.cpp", &[][..])];
    for (i, policy) in [POLICY.to_string(), format!("{POLICY}\nstay legacy::mm")].iter().enumerate() {
        let (log, done) = zz2_fold(&format!("zz160r2_nested_{i}"), &files, &obs, policy, 4);
        assert!(log[0].1.iter().any(|p| p == "legacy::yaml::remarks::deep()"), "{log:?}");
        zz2_accepted_compiles("nested", &done, &["a.cpp", "m.cpp"]);
    }
}

/// Attack 1, directive placement: the unguarded unit's `using namespace legacy;`
/// sits in a header `u.h`, and the guarded pair sits in another header `g.h`.
#[test]
fn zz160r2_directives_in_headers_shared_leader() {
    let l = "#pragma once\n#include \"h.h\"\ninline int lead() { return remarks::Magic; }\n";
    let u = "#pragma once\n#include \"h.h\"\nusing namespace legacy;\n";
    let gh = "#pragma once\n#include \"h.h\"\nusing namespace legacy;\nusing namespace legacy::remarks;\n";
    let a = "#include \"g.h\"\n#include \"l.h\"\nint g() { return lead(); }\n";
    let c = "#include \"h.h\"\nnamespace legacy { int mm(); }\n#include \"u.h\"\n#include \"l.h\"\nint c() { return lead() - 7 + legacy::mm(); }\n";
    let files = [
        ("h.h", WP400_H),
        ("m.cpp", WP400_M),
        ("l.h", l),
        ("u.h", u),
        ("g.h", gh),
        ("a.cpp", a),
        ("c.cpp", c),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..]), ("c.cpp", &[][..])];
    for (i, policy) in [POLICY.to_string(), format!("{POLICY}\nstay legacy::mm")].iter().enumerate() {
        let (_log, done) = zz2_fold(&format!("zz160r2_hdrs_{i}"), &files, &obs, policy, 4);
        zz2_accepted_compiles("hdrs", &done, &["a.cpp", "m.cpp"]);
    }
}

/// The guarded nominee has many movers (12, all in `m.cpp`): U1's keys for the
/// pair may be a sample. The contested site must pin something every round and
/// the fold must reach an accepted image that compiles.
#[test]
fn zz160r2_many_guard_movers() {
    let mut m = String::from("#include \"h.h\"\nint g();\nnamespace legacy { namespace remarks {\n");
    for k in 0..12 {
        m.push_str(&format!("int o{k}() {{ return 0; }}\n"));
    }
    m.push_str("} }\nnamespace legacy { int mm() { return 0; } }\nint main() { return g() - 7");
    for k in 0..12 {
        m.push_str(&format!(" + legacy::remarks::o{k}()"));
    }
    m.push_str("; }\n");
    let l = "#pragma once\n#include \"h.h\"\ninline int lead() { return remarks::Magic; }\n";
    let a = "#include \"h.h\"\nusing namespace legacy;\nusing namespace legacy::remarks;\n#include \"l.h\"\nint g() { return lead(); }\n";
    let c = "#include \"h.h\"\nnamespace legacy { int mm(); }\nusing namespace legacy;\n#include \"l.h\"\nint c() { return lead() - 7 + legacy::mm(); }\n";
    let files = [("h.h", WP400_H), ("m.cpp", m.as_str()), ("l.h", l), ("a.cpp", a), ("c.cpp", c)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..]), ("c.cpp", &[][..])];
    let (log, done) = zz2_fold("zz160r2_many", &files, &obs, POLICY, 6);
    eprintln!("ZZ2 many rounds={} first pins={}", log.len(), log[0].1.len());
    zz2_accepted_compiles("many", &done, &["a.cpp", "m.cpp"]);
}

/// The leader sits in a macro body defined in the shared header: the guarded
/// unit cannot respell it. Never pin none; an accepted image compiles.
#[test]
fn zz160r2_shared_header_macro_leader() {
    let l = "#pragma once\n#include \"h.h\"\n#define ZZ_LEAD remarks::Magic\ninline int lead() { return ZZ_LEAD; }\n";
    let a = "#include \"h.h\"\nusing namespace legacy;\nusing namespace legacy::remarks;\n#include \"l.h\"\nint g() { return lead(); }\n";
    let c = "#include \"h.h\"\nnamespace legacy { int mm(); }\nusing namespace legacy;\n#include \"l.h\"\nint c() { return lead() - 7 + legacy::mm(); }\n";
    let files = [("h.h", WP400_H), ("m.cpp", WP400_M), ("l.h", l), ("a.cpp", a), ("c.cpp", c)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..]), ("c.cpp", &[][..])];
    for (i, policy) in [POLICY.to_string(), format!("{POLICY}\nstay legacy::mm")].iter().enumerate() {
        let (_log, done) = zz2_fold(&format!("zz160r2_macro_{i}"), &files, &obs, policy, 4);
        zz2_accepted_compiles("macro", &done, &["a.cpp", "m.cpp"]);
    }
}

/// Both readers of the shared header are guarded: both respell, no contest,
/// accepted with the movers moving (the fallback must not fire).
#[test]
fn zz160r2_shared_header_both_guarded_no_pin() {
    let l = "#pragma once\n#include \"h.h\"\ninline int lead() { return remarks::Magic; }\n";
    let a = "#include \"h.h\"\nusing namespace legacy;\nusing namespace legacy::remarks;\n#include \"l.h\"\nint g() { return lead(); }\n";
    let c = "#include \"h.h\"\nusing namespace legacy;\nusing namespace legacy::remarks;\n#include \"l.h\"\nint c() { return lead() - 7; }\n";
    let files = [("h.h", WP400_H), ("m.cpp", WP400_M), ("l.h", l), ("a.cpp", a), ("c.cpp", c)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..]), ("c.cpp", &[][..])];
    let (log, done) = zz2_fold("zz160r2_both", &files, &obs, POLICY, 2);
    assert_eq!(log.len(), 1, "fallback pinned: {log:?}");
    zz2_accepted_compiles("both", &done, &["a.cpp", "m.cpp"]);
    assert!(!engine_text(&done, "l.h").contains("return remarks::Magic"));
}

/// The coordinator's preferred cure: a spelling valid in every view exists
/// (`::legacy::remarks::Magic`), so the F1 site should be accepted with the
/// rooted spelling and the guard's mover moving. Expected to fail at this head
/// (the fallback pins `legacy::remarks::other()`): records the moved-% cost.
#[test]
fn zz160r2_f1_rooted_respell_over_every_observer() {
    let l = "#pragma once\n#include \"h.h\"\ninline int lead() { return remarks::Magic; }\n";
    let a = "#include \"h.h\"\nusing namespace legacy;\nusing namespace legacy::remarks;\n#include \"l.h\"\nint g() { return lead(); }\n";
    let c = "#include \"h.h\"\nnamespace legacy { int mm(); }\nusing namespace legacy;\n#include \"l.h\"\nint c() { return lead() - 7 + legacy::mm(); }\n";
    let files = [("h.h", WP400_H), ("m.cpp", WP400_M), ("l.h", l), ("a.cpp", a), ("c.cpp", c)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..]), ("c.cpp", &[][..])];
    let done = converge("zz160r2_rooted", &files, &obs, POLICY);
    let run = engine(&done);
    assert!(
        run.accepted && run.clang_ok && run.pins.is_empty(),
        "fallback pins instead of a rooted respell: refusals={:?} pins={:?}",
        run.refusals,
        run.pins
    );
}
