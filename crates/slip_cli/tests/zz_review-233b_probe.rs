//! Re-check b of PR #83 (WP-233 FR1), reviewer probes, not for merge.
//! The coordinator's merge-order note: fold unit id == records (`slip units`) unit id
//! for the explicit-function-specialization shape, TU-local and public.

use super::*;

const H: &str = "namespace legacy { template <class T> int f(T) { return 0; } inline int m() { return 2; } }\n";

fn show(tag: &str, fold: &[(String, Vec<slip_model::Digest>)]) {
    for (t, u) in fold {
        eprintln!("zz233b {tag}: {t} -> {} ids {:?}", u.len(), u.iter().map(|d| d.to_string()[..16].to_owned()).collect::<Vec<_>>());
    }
}

/// TU-local explicit specialisation `legacy::f<X>` in a.cpp and b.cpp.
#[test]
fn zz_review233b_units_parity_tu_local_fn_spec() {
    let a = "#include \"h.h\"\nnamespace { struct X {}; }\ntemplate <> int legacy::f<X>(X) { return 10; }\nint ca() { return legacy::f(X{}) + legacy::m(); }\n";
    let b = "#include \"h.h\"\nnamespace { struct X {}; }\ntemplate <> int legacy::f<X>(X) { return 2; }\nint cb() { return legacy::f(X{}); }\n";
    let files = [("h.h", H), ("a.cpp", a), ("b.cpp", b)];
    let obs: [(&str, &[&str]); 2] = [("a.cpp", &[]), ("b.cpp", &[])];
    let fold = assert_units_name_parity("zz233b_tu_local_fn_spec", &files, &obs, &["legacy::f"]);
    show("tu_local", &fold);
}

/// Public explicit specialisation `legacy::f<Y>` in a.cpp.
#[test]
fn zz_review233b_units_parity_public_fn_spec() {
    let a = "#include \"h.h\"\nstruct Y {};\ntemplate <> int legacy::f<Y>(Y) { return 10; }\nint ca() { return legacy::f(Y{}) + legacy::m(); }\n";
    let files = [("h.h", H), ("a.cpp", a)];
    let obs: [(&str, &[&str]); 1] = [("a.cpp", &[])];
    let fold = assert_units_name_parity("zz233b_public_fn_spec", &files, &obs, &["legacy::f"]);
    show("public", &fold);
}
