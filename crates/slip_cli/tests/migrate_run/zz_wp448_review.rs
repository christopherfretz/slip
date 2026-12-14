//! Review probes for WP-448 (Kiln pin through WP-5160). Not for landing as is.
use super::*;

/// The former negative control of WP-351 (main's fixture): a class member's
/// operator `Big detail::Big::operator+` defined through the pair. WP-5160
/// now lets the split keep the pair and certify a retained spelling, so this
/// shape must still converge in the first round with Clang and Verify both
/// accepting every image (`static_assert` makes a wrong binding a Clang error).
#[test]
fn zz_wp448_member_operator_through_a_pair_keeps_its_binding() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; Big operator+(long b) const; };\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace detail { int moving_detail(); }\n}\n";
    let (patch, report, summary) = wp343_run_summary(
        "zz-member-operator",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace detail { int moving_detail() { return 2; } } }\n\
                 Big detail::Big::operator+(long b) const { return Big{v + int(b)}; }\n\
                 static_assert(sizeof(legacy::detail::Big) == sizeof(int));\n\
                 int user() { return owned_fn() + dep_anchor() + moving_detail() + (Big{1} + 2).v; }\n",
            ),
        ],
        &["a.cpp"],
    );
    eprintln!("ZZ-PATCH-BEGIN\n{patch}\nZZ-PATCH-END\n{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}\n{patch}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    wp343_verified("zz-member-operator", &report, &patch);
}

/// The header shape on main (`HDR_DEP`'s member operator): both directives in
/// `uses.h`, `a.cpp` defines the member operator through the pair, `b.cpp`
/// only uses the movers. Every edited image must pass Clang and Verify.
#[test]
fn zz_wp448_header_member_operator_through_a_pair_keeps_its_binding() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; Big operator+(long b) const; };\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace detail { int moving_detail(); }\n}\n";
    let uses = "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n";
    let a = "#include \"uses.h\"\nnamespace legacy { int owned_fn() { return 1; } \
        namespace detail { int moving_detail() { return 2; } } }\n\
        Big detail::Big::operator+(long b) const { return Big{v + int(b)}; }\n\
        int user() { return owned_fn() + dep_anchor() + moving_detail() + (Big{1} + 2).v; }\n";
    let b = "#include \"uses.h\"\nint user2() { return owned_fn() + moving_detail() + dep_anchor(); }\n";
    let (patch, report, summary) = wp343_run_summary(
        "zz-hdr-member-operator",
        &[("dep/keep.h", dep), ("own.h", own), ("uses.h", uses), ("a.cpp", a), ("b.cpp", b)],
        &["a.cpp", "b.cpp"],
    );
    eprintln!("ZZ-PATCH-BEGIN\n{patch}\nZZ-PATCH-END\n{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}\n{patch}");
    wp343_verified("zz-hdr-member-operator", &report, &patch);
}
