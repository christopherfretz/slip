//! `spec/migrate.md` §2.2 kind 35 and §4.3: preserve the ordinary
//! definition-time lookup Kiln records for dependent operators.

use super::{
    BlockRefusalKind, Done, StayReason, assert_kiln_refused, case_exits, converge, engine,
    engine_text, one, verify_target,
};

fn assert_verified_edit(done: &Done, main: &str) {
    let e = engine(done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    assert_eq!(case_exits(done, &[main]), (Some(0), Some(0)), "{}", done.summary());
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", done.summary());
    }
}

#[test]
fn wp321_injected_base_mem_initializer_uses_class_lookup() {
    let cases = [
        ("both_retained", "Base", true, true, "Base"),
        ("base_retained", "Base", true, false, "Base"),
        ("holder_retained", "Base", false, true, "Base"),
        (
            "qualified_base_moving",
            "detail::Base<Derived>",
            false,
            true,
            "::acme::detail::Base<Derived>",
        ),
        (
            "qualified_base_retained",
            "detail::Base<Derived>",
            true,
            false,
            "::legacy::detail::Base<Derived>",
        ),
        ("qualified_injected_base", "Derived::Base", true, false, "Derived::Base"),
        ("both_moving", "Base", false, false, "Base"),
    ];
    let main =
        "#include \"h.h\"\nint main() { legacy::Derived obj{0}; return legacy::unrelated(); }\n";
    for (tag, before, stay_base, stay_derived, after) in cases {
        let header = format!(
            "namespace legacy {{
namespace detail {{ template<typename T> struct Base {{ Base(int) {{}} }}; }}
struct Derived : detail::Base<Derived> {{
  Derived(int n) : {before}(n) {{}}
}};
int unrelated() {{ return 0; }}
}}
"
        );
        let mut policy = String::new();
        if stay_base {
            policy.push_str("stay legacy::detail::Base\n");
        }
        if stay_derived {
            policy.push_str("stay legacy::Derived\n");
        }
        let done = converge(
            &format!("wp321_meminit_{tag}"),
            &[("h.h", &header), ("m.cpp", main)],
            &one("m.cpp"),
            &policy,
        );
        assert_eq!(done.stays("legacy::detail::Base"), stay_base, "{}", done.summary());
        assert_eq!(done.stays("legacy::Derived"), stay_derived, "{}", done.summary());
        if tag.starts_with("qualified_base_") {
            // WP-405: Kiln answers no spelling for the qualified template-id
            // mem-initializer (main wrote it rooted) (`kiln_unsupported_form`, a Kiln request).
            assert_kiln_refused(tag, &done, "kiln_unsupported_form");
            continue;
        }
        assert_verified_edit(&done, "m.cpp");
        let image = engine_text(&done, "h.h");
        assert!(image.contains(&format!("Derived(int n) : {after}(n)")), "{tag}:\n{image}");
    }
}

/// The position can differ even while the inherited injected name stays valid.
/// Qualifying it by namespace would lose the specialization's arguments.
#[test]
fn wp321_moving_element_count_keeps_its_injected_initializer() {
    let header = "namespace legacy {
namespace details {
template<class Leaf> struct Quantity {
  explicit Quantity(int n = 0) : value(n) {}
  int value;
};
}
struct ElementCount : details::Quantity<ElementCount> {
  ElementCount() : Quantity() {}
  explicit ElementCount(int n) : Quantity(n) {}
};
}
";
    let main = "#include \"h.h\"\nint main() { return legacy::ElementCount(7).value + legacy::ElementCount().value - 7; }\n";
    let done = converge(
        "wp321_moving_element_count",
        &[("h.h", header), ("m.cpp", main)],
        &one("m.cpp"),
        "stay legacy::details::Quantity",
    );
    assert!(done.stays("legacy::details::Quantity"), "{}", done.summary());
    assert!(!done.stays("legacy::ElementCount"), "{}", done.summary());
    assert_verified_edit(&done, "m.cpp");
    let image = engine_text(&done, "h.h");
    assert!(image.contains("ElementCount() : Quantity()"), "{image}");
    assert!(image.contains("ElementCount(int n) : Quantity(n)"), "{image}");
    assert!(
        image.contains("struct ElementCount : ::legacy::details::Quantity<ElementCount>"),
        "{image}"
    );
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
    // WP-346: `Ref<T>` names the staying class template `Ref`, which brings the
    // operator as well (kind 7 `h_op`).
    assert_eq!(
        done.reasons("legacy::operator=="),
        [StayReason::S4Adl, StayReason::S6Pin],
        "{}",
        done.summary()
    );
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
struct Other { int v; };
inline bool operator!=(Other a, Other b) { return a.v != b.v; }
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
    for candidate in [
        "legacy::operator!=(legacy::Moving, legacy::Moving)",
        "legacy::operator!=(legacy::Other, legacy::Other)",
    ] {
        assert_eq!(done.reasons(candidate), [StayReason::S6Pin], "{}", done.summary());
    }
    assert_verified_edit(&done, "m.cpp");
}

#[test]
fn wp321_member_only_operator_does_not_pin_its_holder() {
    let source = "
namespace legacy {
struct Seq { int operator[](int) const { return 7; } };
template<class T> int first(T t) { return t[0]; }
}
int main() { return legacy::first(legacy::Seq{}) - 7; }
";
    let done =
        converge("wp321_member_only", &[("m.cpp", source)], &one("m.cpp"), "stay legacy::Seq");
    assert!(done.stays("legacy::Seq"), "{}", done.summary());
    assert!(!done.stays("legacy::first"), "{}", done.summary());
    assert_verified_edit(&done, "m.cpp");
}

#[test]
fn wp321_adl_only_operator_does_not_create_an_ordinary_tie() {
    let source = "
namespace legacy {
namespace arg {
struct Num { int n; };
inline int operator+(Num a, Num b) { return a.n + b.n; }
}
template<class T> int sum(T a, T b) { return a + b; }
}
int main() { return legacy::sum(legacy::arg::Num{3}, legacy::arg::Num{4}) - 7; }
";
    let done = converge(
        "wp321_adl_only",
        &[("m.cpp", source)],
        &one("m.cpp"),
        "stay legacy::arg::Num\nstay legacy::arg::operator+",
    );
    assert!(!done.stays("legacy::sum"), "{}", done.summary());
    assert_verified_edit(&done, "m.cpp");
}

#[test]
fn wp321_non_dependent_operator_does_not_create_a_definition_tie() {
    let source = "
namespace legacy {
struct Num { int n; };
inline int operator+(Num a, Num b) { return a.n + b.n; }
template<class T> int sum(T) { return Num{3} + Num{4}; }
}
int main() { return legacy::sum(0) - 7; }
";
    let done = converge(
        "wp321_nondependent",
        &[("m.cpp", source)],
        &one("m.cpp"),
        "stay legacy::Num\nstay legacy::operator+",
    );
    assert!(!done.stays("legacy::sum"), "{}", done.summary());
    assert_verified_edit(&done, "m.cpp");
}

#[test]
fn wp321_range_begin_and_end_keep_their_adl_routes() {
    let source = "
namespace legacy {
namespace arg {
struct Values { int values[2]; };
inline int *begin(Values &x) { return x.values; }
inline int *end(Values &x) { return x.values + 2; }
}
template<class T> int sum(T &values) {
    int total = 0;
    for (int n : values) total += n;
    return total;
}
}
int main() {
    legacy::arg::Values values{{3, 4}};
    return legacy::sum(values) - 7;
}
";
    let done = converge(
        "wp321_range_adl",
        &[("m.cpp", source)],
        &one("m.cpp"),
        "stay legacy::arg::Values\nstay legacy::arg::begin\nstay legacy::arg::end",
    );
    assert!(!done.stays("legacy::sum"), "{}", done.summary());
    assert_verified_edit(&done, "m.cpp");
}

#[test]
fn wp321_decltype_template_argument_keeps_its_operator() {
    let files = [
        (
            "h.h",
            "#pragma once
namespace legacy {
struct Num { int n; };
inline int operator+(Num a, Num b) { return a.n + b.n; }
template<class T> struct Identity { using Type = T; };
template<class T> using Sum = Identity<decltype(T{} + T{})>;
inline int unrelated() { return 0; }
}
",
        ),
        ("m.cpp", "#include \"h.h\"\nint main() { return legacy::unrelated(); }\n"),
        (
            "client.cpp",
            "#include \"h.h\"\nint main() { legacy::Sum<legacy::Num>::Type n = 0; return n; }\n",
        ),
    ];
    // The external client names Sum and Num directly. Its operator is needed
    // through the retained alias's uninstantiated definition.
    let done =
        converge("wp321_decltype_arg", &files, &one("m.cpp"), "stay legacy::Sum\nstay legacy::Num");
    // The staying `Num` also brings the operator by ADL (kind 7 `h_op`, WP-346).
    assert_eq!(
        done.reasons("legacy::operator+"),
        [StayReason::S4Adl, StayReason::S6Pin],
        "{}",
        done.summary()
    );
    assert!(!done.stays("legacy::Identity"), "{}", done.summary());
    assert_verified_edit(&done, "client.cpp");
}

#[test]
fn wp321_rewritten_not_equal_keeps_its_equality_candidate() {
    let source = "
namespace legacy {
struct Num { int n; };
inline bool operator==(Num a, Num b) { return a.n == b.n; }
template<class T> bool differ(T a, T b) { return a != b; }
inline int unrelated() { return 0; }
}

int main() {
    legacy::Num a{1};
    return legacy::differ(a, a) ? 1 : legacy::unrelated();
}
";
    let done = converge(
        "wp321_rewritten_equality",
        &[("m.cpp", source)],
        &one("m.cpp"),
        "stay legacy::Num\nstay legacy::operator==",
    );
    assert_eq!(done.reasons("legacy::differ"), [StayReason::S6Pin], "{}", done.summary());
    assert_verified_edit(&done, "m.cpp");
}

const PROTOTYPE_HOLDER_HEADER: &str = "#pragma once
namespace helper { template<class T> T value(); }
namespace legacy { struct Num {}; }
namespace legacy { constexpr int operator*(Num) { return 5; } }
namespace legacy {
template<class T, class Pred = bool (*)(const decltype(*::helper::value<T>()) &)>
bool has() { return true; }
}
namespace legacy { inline int unrelated() { return 0; } }
";

/// Kiln records the prototype parameter's text owner as the `has` pattern.
/// A stay on either declaration retains the other through S6.
#[test]
fn wp321_retained_prototype_owner_and_operator_keep_each_other() {
    let files = [
        ("h.h", PROTOTYPE_HOLDER_HEADER),
        ("m.cpp", "#include \"h.h\"\nint main() { return legacy::unrelated(); }\n"),
        (
            "client.cpp",
            "#include \"h.h\"\nint main() { return legacy::has<legacy::Num>() ? 0 : 1; }\n",
        ),
    ];
    for (tag, stays, tied) in [
        ("wp321_stay_prototype_holder", "legacy::has", "legacy::operator*"),
        ("wp321_stay_prototype_operator", "legacy::operator*", "legacy::has"),
    ] {
        let policy = format!("stay legacy::Num\nstay {stays}");
        let done = converge(tag, &files, &one("m.cpp"), &policy);
        assert!(!done.refused(0, "h.h", BlockRefusalKind::UnkeyedUnit), "{}", done.summary());
        // The staying `Num` also brings the operator by ADL (kind 7 `h_op`, WP-346).
        let want: &[StayReason] = if tied == "legacy::operator*" {
            &[StayReason::S4Adl, StayReason::S6Pin]
        } else {
            &[StayReason::S6Pin]
        };
        assert_eq!(done.reasons(tied), want, "{}", done.summary());
        assert!(!done.stays("legacy::unrelated()"), "{}", done.summary());
        assert_verified_edit(&done, "client.cpp");
    }
}

#[test]
fn wp321_moving_prototype_owner_and_operator_move_together() {
    let files = [
        ("h.h", PROTOTYPE_HOLDER_HEADER),
        ("m.cpp", "#include \"h.h\"\nint main() { return legacy::unrelated(); }\n"),
    ];
    let done = converge("wp321_move_prototype_holder", &files, &one("m.cpp"), "");
    assert!(!done.refused(0, "h.h", BlockRefusalKind::UnkeyedUnit), "{}", done.summary());
    assert!(!done.stays("legacy::has"), "{}", done.summary());
    assert!(!done.stays("legacy::operator*"), "{}", done.summary());
    assert_verified_edit(&done, "m.cpp");
}
