//! Review probes for WP-400 (guard-opened namespaces in P0's view). Each test
//! states the behaviour the review expects; a failing test is a finding.

use super::*;

fn zz_report(tag: &str, done: &Done, files: &[(&str, &str)]) -> String {
    let run = engine(done);
    let mut s = format!(
        "ZZ {tag}: accepted={} edited={} clang_ok={} pin_none={} verified={:?} refusals={:?} subjects={:?} pins={:?}\n{}",
        run.accepted,
        run.edited,
        run.clang_ok,
        run.pin_none,
        run.verified,
        run.refusals,
        run.refusal_subjects,
        run.pins,
        done.summary()
    );
    for (rel, _) in files {
        s.push_str(&format!("--- {rel}\n{}\n", engine_text(done, rel)));
    }
    eprintln!("{s}");
    s
}

/// Runs `files` (plus WP-400's `h.h` and `m.cpp`) under WP-400's two policies and
/// expects: no pin_none, an accepted set compiles and exits as the pre image.
fn zz_case(tag: &str, files: &[(&str, &str)], extra_policy: &str) -> Vec<String> {
    let mut all = vec![("h.h", WP400_H), ("m.cpp", WP400_M)];
    all.extend_from_slice(files);
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..])];
    let stay = format!("stay legacy::remarks::Magic\nstay legacy::yaml::remarks::Deep{extra_policy}");
    let mut texts = Vec::new();
    for (i, policy) in [stay.clone(), format!("{stay}\nstay legacy::mm")].iter().enumerate() {
        let t = format!("{tag}_{i}");
        let done = converge(&t, &all, &obs, policy);
        let s = zz_report(&t, &done, files);
        let run = engine(&done);
        assert_eq!(run.pin_none, 0, "{s}");
        assert!(!run.accepted || run.clang_ok, "accepted, clang rejects:\n{s}");
        if run.accepted && run.clang_ok {
            assert_eq!(case_exits(&done, &["a.cpp", "m.cpp"]), (Some(0), Some(0)), "{s}");
        }
        texts.push(s);
    }
    texts
}

/// A namespace alias whose target is the leader the guard makes ambiguous.
#[test]
fn zz160_alias_target_leader() {
    let a = "#include \"h.h\"
using namespace legacy;
using namespace legacy::remarks;
namespace R = remarks;
int g() { return R::Magic; }
";
    zz_case("zz160_alias", &[("a.cpp", a)], "");
}

/// A using-declaration whose nested-name-specifier is the leader.
#[test]
fn zz160_using_declaration_leader() {
    let a = "#include \"h.h\"
using namespace legacy;
using namespace legacy::remarks;
using remarks::Magic;
int g() { return Magic; }
";
    zz_case("zz160_usingdecl", &[("a.cpp", a)], "");
}

/// The kept root directive at block scope; the guarded one at file scope.
#[test]
fn zz160_block_scope_root_directive() {
    let a = "#include \"h.h\"
using namespace legacy::remarks;
int g() { using namespace legacy; return remarks::Magic; }
";
    zz_case("zz160_block", &[("a.cpp", a)], "");
}

/// The leader written in a macro body: refused with pins, or respelled; never
/// accepted with an image clang rejects, never pin_none.
#[test]
fn zz160_leader_in_macro_body() {
    let a = "#include \"h.h\"
using namespace legacy;
using namespace legacy::remarks;
#define ZZ_MAGIC remarks::Magic
int g() { return ZZ_MAGIC; }
";
    zz_case("zz160_macro", &[("a.cpp", a)], "");
}

/// A second, relative directive `using namespace remarks;` read after a header
/// that holds the guarded pair: its target is the ambiguous leader.
#[test]
fn zz160_relative_directive_after_header_guard() {
    let u = "#pragma once
#include \"h.h\"
using namespace legacy;
using namespace legacy::remarks;
";
    let a = "#include \"u.h\"
using namespace remarks;
int g() { return Magic; }
";
    zz_case("zz160_reldir", &[("u.h", u), ("a.cpp", a)], "");
}

/// The leader as a type's qualifier at namespace scope (a declaration, not an
/// expression).
#[test]
fn zz160_leader_in_a_file_scope_declaration() {
    let a = "#include \"h.h\"
using namespace legacy;
using namespace legacy::remarks;
static const int k = remarks::Magic;
decltype(remarks::Magic) j = 0;
int g() { return k + j; }
";
    zz_case("zz160_decl", &[("a.cpp", a)], "");
}

/// The leader written before the guarded directive (the guard does not reach
/// it; P0 respells it anyway, which must still compile).
#[test]
fn zz160_leader_before_the_guard() {
    let a = "#include \"h.h\"
using namespace legacy;
int g();
int g2() { return remarks::Magic; }
using namespace legacy::remarks;
int g() { return g2(); }
";
    zz_case("zz160_before", &[("a.cpp", a)], "");
}

/// A leader read inside a staying function of the root (lookup finds
/// `legacy::remarks` in `legacy` before the global directives): not ambiguous;
/// the guard must not refuse it.
#[test]
fn zz160_leader_inside_the_root_not_ambiguous() {
    let a = "#include \"h.h\"
using namespace legacy;
using namespace legacy::remarks;
namespace legacy { int s() { return remarks::Magic; } }
int g() { return legacy::s(); }
";
    let texts = zz_case("zz160_inroot", &[("a.cpp", a)], "\nstay legacy::s");
    for t in texts {
        assert!(t.contains("accepted=true"), "refused:\n{t}");
    }
}

/// The directives inside a namespace of the unit (not the root): the guard is
/// written inside `other`.
#[test]
fn zz160_directives_inside_another_namespace() {
    let a = "#include \"h.h\"
namespace other {
using namespace legacy;
using namespace legacy::remarks;
int g2() { return remarks::Magic; }
}
int g() { return other::g2(); }
";
    zz_case("zz160_other", &[("a.cpp", a)], "");
}

/// Two guards: the nested guard opens `acme::yaml` and the plain one
/// `acme::remarks`; both leaders read in one expression.
#[test]
fn zz160_two_guards_two_leaders() {
    let a = "#include \"h.h\"
using namespace legacy;
using namespace legacy::remarks;
using namespace legacy::yaml::remarks;
int g() { return remarks::Magic + yaml::remarks::Deep - 9; }
";
    zz_case("zz160_two", &[("a.cpp", a)], "");
}

/// A directive one level below the root (`using namespace legacy::yaml;`) beside
/// the nested guard of `legacy::yaml::remarks`: the leader `remarks` of
/// `remarks::Deep` is found through the mid-level directive.
#[test]
fn zz160_mid_level_directive_leader() {
    let a = "#include \"h.h\"
using namespace legacy::yaml;
using namespace legacy::yaml::remarks;
int g() { return remarks::Deep - 2; }
";
    zz_case("zz160_mid", &[("a.cpp", a)], "");
}

/// A header read by two units: in `a.cpp` after a guarded directive, in `c.cpp`
/// without one. The leader in the header is ambiguous only in `a.cpp`'s image;
/// the header's one image must compile in both.
#[test]
fn zz160_shared_header_leader_two_views() {
    let l = "#pragma once
#include \"h.h\"
inline int lead() { return remarks::Magic; }
";
    let a = "#include \"h.h\"
using namespace legacy;
using namespace legacy::remarks;
#include \"l.h\"
int g() { return lead(); }
";
    let c = "#include \"h.h\"
namespace legacy { int mm(); }
using namespace legacy;
#include \"l.h\"
int c() { return lead() - 7 + legacy::mm(); }
";
    let files = [("h.h", WP400_H), ("m.cpp", WP400_M), ("l.h", l), ("a.cpp", a), ("c.cpp", c)];
    let obs: Vec<(&str, &[&str])> =
        vec![("a.cpp", &[][..]), ("m.cpp", &[][..]), ("c.cpp", &[][..])];
    let stay = "stay legacy::remarks::Magic\nstay legacy::yaml::remarks::Deep";
    for (i, policy) in [stay.to_string(), format!("{stay}\nstay legacy::mm")].iter().enumerate() {
        let t = format!("zz160_shared_{i}");
        let done = converge(&t, &files, &obs, policy);
        let s = zz_report(&t, &done, &[("l.h", l), ("a.cpp", a), ("c.cpp", c)]);
        let run = engine(&done);
        assert_eq!(run.pin_none, 0, "{s}");
        assert!(!run.accepted || run.clang_ok, "accepted, clang rejects:\n{s}");
    }
}

/// The shared-header shape through the in-process migrate driver: the set's
/// `contested` site must pin something (WD4, `spec/migrate.md` §8.3, §11.8);
/// a site that pins none is `pin none`, which stops a corpus run.
#[test]
fn zz160_shared_header_contested_site_pins() {
    let l = "#pragma once
#include \"h.h\"
inline int lead() { return remarks::Magic; }
";
    let a = "#include \"h.h\"
using namespace legacy;
using namespace legacy::remarks;
#include \"l.h\"
int g() { return lead(); }
";
    let c = "#include \"h.h\"
namespace legacy { int mm(); }
using namespace legacy;
#include \"l.h\"
int c() { return lead() - 7 + legacy::mm(); }
";
    let files = [("h.h", WP400_H), ("m.cpp", WP400_M), ("l.h", l), ("a.cpp", a), ("c.cpp", c)];
    let obs: &[(&str, &[&str])] = &[("a.cpp", &[]), ("m.cpp", &[]), ("c.cpp", &[])];
    let stay = "stay legacy::remarks::Magic\nstay legacy::yaml::remarks::Deep\n";
    for (i, policy) in [stay.to_string(), format!("{stay}stay legacy::mm\n")].iter().enumerate() {
        let res = common::migrate_driver::run_inline_case(
            &format!("zz160_wd4_{i}"),
            rule(),
            policy,
            &files,
            &[],
            "refused",
            &[],
            Some(obs),
        );
        match res {
            Ok(r) => eprintln!(
                "ZZ zz160_wd4_{i}: state={:?} refusals={:?}",
                r.edit_set.as_ref().map(|e| e.state),
                r.rendered_refusals
            ),
            Err(e) => panic!("ZZ zz160_wd4_{i}: driver error: {e}"),
        }
    }
}
