//! Review round 2 probes for the head-site package (WP-387): variants of
//! round 1's F1 (a `family_split` with no moving anchor). Each case states
//! the outcome a sound engine must give: never `pin_none`, and an accepted,
//! edited image only when clang accepts it, it exits as its pre image and
//! (in the verify target) `slip verify` accepts it.

use super::*;

fn zz_safe(tag: &str, done: &Done, mains: &[&str]) {
    let e = engine(done);
    let heads: BTreeMap<&String, &u64> =
        e.counters.iter().filter(|(k, _)| k.contains(".head.") || k.contains("pin_none")).collect();
    eprintln!(
        "ZZ {tag}: accepted={} edited={} clang_ok={} verified={:?} pin_none={} refusals={:?} subjects={:?} counters={heads:?}\n{}\n{}",
        e.accepted,
        e.edited,
        e.clang_ok,
        e.verified,
        e.pin_none,
        e.refusals,
        e.refusal_subjects,
        t1_images(done),
        done.summary()
    );
    assert_eq!(e.pin_none, 0, "{tag}: pin_none");
    if e.accepted && e.edited {
        assert_t1_verified(tag, done, mains);
    }
}

const SPLIT_HEAD: &str = "namespace legacy {\nnamespace a { namespace X86 { inline int get_A() { return 1; } } }\nnamespace b { namespace X86 { inline int get_A() { return 2; } } }\n#define GET(N) X86::get_##N()\n";

/// F1 with both holders moving (only the anchors stay): each landing needs
/// its own rooted head; pinning both holders keeps the head as written.
#[test]
fn zz_review_r2_split_both_holders_move() {
    let src = format!(
        "{SPLIT_HEAD}namespace a {{ inline int user() {{ return GET(A); }} }}\nnamespace b {{ inline int user() {{ return GET(A); }} }}\n}}\nint main() {{ return legacy::a::user() + legacy::b::user() - 3; }}\n"
    );
    let policy = "stay legacy::a::X86::get_A\nstay legacy::b::X86::get_A\n";
    let done = converge("zz_r2_both", &[("m.cpp", src.as_str())], &one("m.cpp"), policy);
    zz_safe("zz_r2_both", &done, &["m.cpp"]);
}

/// F1 with the moving holder a static member function of a class: the
/// holder's unit is the class.
#[test]
fn zz_review_r2_split_holder_is_a_member() {
    let src = format!(
        "{SPLIT_HEAD}namespace a {{ struct S {{ static int user() {{ return GET(A); }} }}; }}\nnamespace b {{ inline int user() {{ return GET(A); }} }}\n}}\nint main() {{ return legacy::a::S::user() + legacy::b::user() - 3; }}\n"
    );
    let policy = "stay legacy::a::X86::get_A\nstay legacy::b::X86::get_A\nstay legacy::b::user\n";
    let done = converge("zz_r2_member", &[("m.cpp", src.as_str())], &one("m.cpp"), policy);
    zz_safe("zz_r2_member", &done, &["m.cpp"]);
}

/// F1 with the moving holder a namespace-scope variable.
#[test]
fn zz_review_r2_split_holder_is_a_variable() {
    let src = format!(
        "{SPLIT_HEAD}namespace a {{ inline int v = GET(A); }}\nnamespace b {{ inline int user() {{ return GET(A); }} }}\n}}\nint main() {{ return legacy::a::v + legacy::b::user() - 3; }}\n"
    );
    let policy = "stay legacy::a::X86::get_A\nstay legacy::b::X86::get_A\nstay legacy::b::user\n";
    let done = converge("zz_r2_var", &[("m.cpp", src.as_str())], &one("m.cpp"), policy);
    zz_safe("zz_r2_var", &done, &["m.cpp"]);
}

/// One anchor moves (`a`'s `get_A`), the other stays, and the holders
/// differ too: the anchor's pin comes first; the run must still never pin
/// nothing.
#[test]
fn zz_review_r2_split_anchor_and_holder() {
    let src = format!(
        "{SPLIT_HEAD}namespace a {{ inline int user() {{ return GET(A); }} }}\nnamespace b {{ inline int user() {{ return GET(A); }} }}\n}}\nint main() {{ return legacy::a::user() + legacy::b::user() - 3; }}\n"
    );
    let policy = "stay legacy::b::X86::get_A\nstay legacy::b::user\n";
    let done = converge("zz_r2_mixed", &[("m.cpp", src.as_str())], &one("m.cpp"), policy);
    zz_safe("zz_r2_mixed", &done, &["m.cpp"]);
}

/// F1 where the holders are namespaces (an explicit instantiation declares
/// nothing, so Kiln's holder is the namespace): no unit to pin as holder.
#[test]
fn zz_review_r2_split_holder_is_a_namespace() {
    let src = "namespace legacy {\nnamespace a { namespace X86 { template <class T> int get_A() { return 1; } } }\nnamespace b { namespace X86 { template <class T> int get_A() { return 2; } } }\n#define INST(N) template int X86::get_##N<int>();\nnamespace a { INST(A) }\nnamespace b { INST(A) }\n}\nint main() { return legacy::a::X86::get_A<int>() + legacy::b::X86::get_A<int>() - 3; }\n";
    let policy = "stay legacy::a::X86::get_A\nstay legacy::b::X86::get_A\n";
    let done = converge("zz_r2_ns", &[("m.cpp", src)], &one("m.cpp"), policy);
    zz_safe("zz_r2_ns", &done, &["m.cpp"]);
}
