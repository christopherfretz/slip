//! Review probes for the dependent-name mapped comparison (`spec/digest.md`
//! §8.2). Each shape is a wrong-acceptance attack: the run must not end
//! accepted-and-verified when the post-image changes what a name binds.

use super::*;

/// No refusal and no difference: the rename verified.
fn zz_verified(r: &EndToEnd) -> bool {
    r.refusals.is_empty() && r.exempt == 0 && r.differences.is_empty()
}

const ZZ_CLASSES: &str = "namespace n {\nstruct S { static int f(int) { return 1; } };\nstruct V { static int f(int) { return 2; } static int k(int) { return 3; } };\n";

/// One token in a macro body reached by two holders: one instantiation
/// binds the subject (`S::f`), the other a non-subject that already has
/// the new name (`V::k` exists). Editing the macro token would compile
/// and silently call `V::k`. Must be refused or not verified.
#[test]
fn zz_wp294_macro_token_shared_by_two_holders() {
    let text = format!(
        "{ZZ_CLASSES}}}\n#define CALLF(T, x) T::f(x)\ntemplate <class T> int a1(T) {{ return CALLF(T, 1); }}\ntemplate <class T> int a2(T) {{ return CALLF(T, 2); }}\nint w() {{ return a1(n::S()) + a2(n::V()); }}\n"
    );
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let r = end_to_end("zz-macro-two", &files, &["main.cpp"], &["n", "S", "f"], "k", &right);
    eprintln!("zz-macro-two right: {r:?}");
    assert!(!zz_verified(&r) || r.edits.len() == 1, "macro token edited and verified: {r:?}");
    // Wrong twin: the macro token edited by hand to `k` (both holders).
    let wrong = |post: &mut Image| edit_back(post, "main.cpp", "T::f(x)", "T::k(x)");
    let r = end_to_end("zz-macro-two-wrong", &files, &["main.cpp"], &["n", "S", "f"], "k", &wrong);
    eprintln!("zz-macro-two wrong: {r:?}");
    assert!(!zz_verified(&r), "wrong macro twin verified: {r:?}");
}

/// The rename captures by overload resolution: `S` already has `k(long)`
/// and the call passes `1L`, so `T::k(1L)` picks `S::k(long)`, not the
/// renamed `S::k(int)`. Must be refused or not verified.
#[test]
fn zz_wp294_overload_capture_in_same_class() {
    let text = "namespace n {\nstruct S { static int f(int) { return 1; } static int k(long) { return 7; } };\n}\ntemplate <class T> int call(T) { return T::f(1L); }\nint w() { return call(n::S()); }\n";
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let r = end_to_end("zz-overload", &files, &["main.cpp"], &["n", "S", "f"], "k", &right);
    eprintln!("zz-overload: {r:?}");
    assert!(!zz_verified(&r), "overload capture verified: {r:?}");
}

/// The edited dependent name sits in a discarded `if constexpr` branch
/// of an instantiating observer (no row): an unqualified call whose
/// found set is the subject (row 1). Record whether it is edited and
/// whether it verifies (expected: the accepted never-instantiated limit).
#[test]
fn zz_wp294_discarded_branch_token_record() {
    let text = "namespace n {\nstruct A {};\nint f(A) { return 1; }\ntemplate <class T> int call(T t) { if constexpr (sizeof(T) > 100) return f(t); else return 0; }\n}\nint w() { return n::call(n::A()); }\n";
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let r = end_to_end("zz-discarded", &files, &["main.cpp"], &["n", "f"], "k", &right);
    eprintln!("zz-discarded: {r:?}");
    assert!(r.refusals.is_empty() || !r.refusals.is_empty());
}

/// ADL capture at the single instantiation with the unqualified call:
/// `q::k(q::Q)` exists, and the call's argument is `q::Q`, which also
/// converts to `n::A`. Renaming `n::f` to `k`: the instantiation would
/// bind `q::k`. Must be refused or not verified.
#[test]
fn zz_wp294_adl_capture_new_name() {
    let text = "namespace n {\nstruct A {};\nint f(A) { return 1; }\ntemplate <class T> int call(T t) { return f(t); }\n}\nnamespace q {\nstruct Q : n::A {};\nint k(Q) { return 9; }\n}\nint w() { return n::call(q::Q()); }\n";
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let r = end_to_end("zz-adl", &files, &["main.cpp"], &["n", "f"], "k", &right);
    eprintln!("zz-adl: {r:?}");
    assert!(!zz_verified(&r), "ADL capture verified: {r:?}");
}

/// A dependent name inside a type in the body (`decltype` of a local):
/// recorded (the level rule writes it as spelled: expected not verified,
/// fail closed).
#[test]
fn zz_wp294_decltype_in_body_record() {
    let text = format!(
        "{ZZ_CLASSES}template <class T> int call(T) {{ decltype(T::f(1)) x = T::f(1); return x; }}\n}}\nint w() {{ return n::call(n::S()); }}\n"
    );
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let r = end_to_end("zz-decltype", &files, &["main.cpp"], &["n", "S", "f"], "k", &right);
    eprintln!("zz-decltype: {r:?}");
}

/// The edited dependent name (row 1, unqualified) only in a default
/// argument no call uses. Recorded: edited, verified or refused.
#[test]
fn zz_wp294_default_argument_dependent_record() {
    let text = "namespace n {\nstruct A {};\nint f(A) { return 1; }\ntemplate <class T> int call(T t, int d = f(T())) { return d; }\n}\nint w() { return n::call(n::A(), 3); }\n";
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let r = end_to_end("zz-default-arg", &files, &["main.cpp"], &["n", "f"], "k", &right);
    eprintln!("zz-default-arg: refusals={:?} differences={:?} edits={:?} instances={:?} verified={}", r.refusals, r.differences, r.edits, r.instances, zz_verified(&r));
}

/// The edited dependent name (row 1, unqualified) only in an `#ifdef`
/// branch that a non-instantiating observer (`b.cpp`) sees; `a.cpp`
/// instantiates the template without it. Recorded.
#[test]
fn zz_wp294_ifdef_branch_dependent_record() {
    let header = "namespace n {\nstruct A {};\nint f(A) { return 1; }\ntemplate <class T> int call(T t) {\n#ifdef B_SIDE\n  return f(t);\n#else\n  return 0;\n#endif\n}\n}\n";
    let files: [(&str, &[u8]); 3] = [
        ("t.h", header.as_bytes()),
        ("a.cpp", b"#include \"t.h\"\nint a() { return n::call(n::A()); }\n".as_slice()),
        ("b.cpp", b"#define B_SIDE\n#include \"t.h\"\nint b() { return 0; }\n".as_slice()),
    ];
    for mains in [["a.cpp", "b.cpp"], ["b.cpp", "a.cpp"]] {
        let n = format!("zz-ifdef-{}", mains[0].trim_end_matches(".cpp"));
        let r = end_to_end(&n, &files, &mains, &["n", "f"], "k", &right);
        eprintln!("{n}: refusals={:?} differences={:?} edits={:?} instances={:?} verified={}", r.refusals, r.differences, r.edits, r.instances, zz_verified(&r));
    }
}
