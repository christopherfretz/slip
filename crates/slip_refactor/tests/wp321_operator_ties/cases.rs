use super::{Done, StayReason, case_exits, converge, engine, one, verify_target};

fn assert_verified_edit(done: &Done, main: &str) {
    let e = engine(done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    assert_eq!(case_exits(done, &[main]), (Some(0), Some(0)), "{}", done.summary());
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", done.summary());
    }
}

/// The observer leaves isEqual uninstantiated. An external client's
/// instantiation still needs the operator from the retained definition set.
#[test]
fn wp321_staying_holder_keeps_its_operator_for_an_external_client() {
    let files = [
        (
            "h.h",
            "#pragma once
namespace legacy {
template<class T> struct Ref {
    const T *p;
    bool equals(Ref o) const { return p == o.p; }
};
template<class T> inline bool operator==(Ref<T> a, Ref<T> b) { return a.equals(b); }
template<class T> struct Info;
template<class T> struct Info<Ref<T>> {
    static bool isEqual(Ref<T> a, Ref<T> b) { return a == b; }
};
inline int unrelated() { return 0; }
}
",
        ),
        ("m.cpp", "#include \"h.h\"\nint main() { return legacy::unrelated(); }\n"),
        (
            "client.cpp",
            "#include \"h.h\"\nint main() { int x = 0; legacy::Ref<int> r{&x};\n  return legacy::Info<legacy::Ref<int>>::isEqual(r, r) ? 0 : 1; }\n",
        ),
    ];
    let done =
        converge("wp321_arrayref", &files, &one("m.cpp"), "stay legacy::Ref\nstay legacy::Info");
    assert_eq!(done.reasons("legacy::operator=="), [StayReason::S6Pin], "{}", done.summary());
    assert!(!done.stays("legacy::unrelated()"), "{}", done.summary());
    assert_verified_edit(&done, "client.cpp");
}

#[test]
fn wp321_staying_operator_keeps_its_dependent_caller() {
    let files = [
        (
            "h.h",
            "#pragma once
namespace legacy {
struct Pinned { int v; };
inline bool operator==(Pinned a, Pinned b) { return a.v == b.v; }
template<class T> inline bool differ(T a, T b) { return !(a == b); }
inline int unrelated() { return 0; }
}
",
        ),
        (
            "m.cpp",
            "#include \"h.h\"\nint main() { legacy::Pinned a{1}, b{1};\n  return legacy::differ(a, b) ? 1 : legacy::unrelated(); }\n",
        ),
    ];
    let done = converge(
        "wp321_operator_pins_caller",
        &files,
        &one("m.cpp"),
        "stay legacy::Pinned\nstay legacy::operator==",
    );
    assert_eq!(done.reasons("legacy::differ"), [StayReason::S6Pin], "{}", done.summary());
    assert_verified_edit(&done, "m.cpp");
}

/// A candidate can be needed by the pattern even when the observed
/// instantiation selects a built-in operator.
#[test]
fn wp321_builtin_instance_keeps_the_patterns_non_member_candidate() {
    let files = [
        (
            "h.h",
            "#pragma once
namespace legacy {
struct Moving { int v; };
inline bool operator!=(Moving a, Moving b) { return a.v != b.v; }
struct Stays {
    template<class T> bool narrows(long long v) const { return static_cast<T>(v) != v; }
};
inline int unrelated() { return 0; }
}
",
        ),
        (
            "m.cpp",
            "#include \"h.h\"\nint main() { legacy::Stays s; legacy::Moving a{1}, b{1};\n  return s.narrows<int>(5) || (a != b) ? 1 : legacy::unrelated(); }\n",
        ),
    ];
    let done = converge("wp321_builtin_instance", &files, &one("m.cpp"), "stay legacy::Stays");
    assert_eq!(done.reasons("legacy::operator!="), [StayReason::S6Pin], "{}", done.summary());
    assert_verified_edit(&done, "m.cpp");
}
