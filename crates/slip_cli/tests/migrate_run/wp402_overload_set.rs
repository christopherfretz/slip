//! An overload set moves or stays whole, end to end (WP-402,
//! `spec/landed/migrate/WP-402.md`). A declared-only overload stays by S2, and
//! the tie holds every other member of its set: each call keeps every
//! candidate, so the checks of the candidates it does not pick are in both
//! images, and the observer verifies. Split, the moved overload's call is
//! qualified to `acme`, the stayer is no candidate of it, and the failed
//! conversion check of the stayer is in the pre-image only (verify's R4).
use super::*;

/// `llvm::function_ref`'s shape without the standard library (the K1 repro of
/// `docs/wp/WP-386.md`): `ref<R()>`'s constructor template is constrained on
/// `is_convertible<decltype(c()), R>`.
const WP402_REF: &str = "#pragma once\n\
    template <bool B> struct bool_constant { static constexpr bool value = B; };\n\
    template <class F, class T> struct is_convertible : bool_constant<__is_convertible(F, T)> {};\n\
    template <class A, class B> struct is_same : bool_constant<false> {};\n\
    template <class A> struct is_same<A, A> : bool_constant<true> {};\n\
    template <bool B, class T = void> struct enable_if {};\n\
    template <class T> struct enable_if<true, T> { using type = T; };\n\
    template <class T> T &&declval();\n\
    template <class T> struct remove_ref { using type = T; };\n\
    template <class T> struct remove_ref<T &> { using type = T; };\n\
    struct Str { Str(const char *); };\n\
    template <class F> struct ref;\n\
    template <class R> struct ref<R()> {\n\
    \x20 template <class C>\n\
    \x20 ref(C &&c,\n\
    \x20     typename enable_if<!is_same<typename remove_ref<C>::type, ref>::value>::type * = nullptr,\n\
    \x20     typename enable_if<is_convertible<decltype(declval<C>()()), R>::value>::type * = nullptr) {}\n\
    \x20 Str operator()() const;\n\
    };\n";

/// Runs `legacy` to `acme` over `ref.h` and `a.cpp`, where `legacy::moved()`
/// moves; asserts that the observer is verified or `verified-by-outcome` (the
/// failed conversion check is an indeterminate key both images have), that `moved` is the only mover
/// whose name the patch qualifies, and that `begin` is never qualified to
/// `acme`; returns the patch.
fn wp402_verified(tag: &str, a: &str) -> String {
    let (patch, report) = wp343_run(tag, &[("ref.h", WP402_REF), ("a.cpp", a)], &["a.cpp"]);
    let observers = get_field(&report, "observers").unwrap();
    let selected = get_u64(observers, "selected");
    let verified = get_u64(observers, "verified").unwrap_or(0)
        + get_u64(observers, "verified_by_outcome").unwrap_or(0);
    assert_eq!(Some(verified), selected, "{tag}: {report:?}\n{patch}");
    assert!(patch.contains("acme::moved()"), "{tag}: {patch}");
    assert!(!patch.contains("acme::begin"), "{tag}: {patch}");
    patch
}

/// The minimal shape of `FileOutputBuffer.cpp`'s finding: the declared-only
/// overload taking `ref<Meta()>` holds the defined one, which the call picks;
/// trying `ref<Meta()>` forms the failed `is_convertible<Str, Meta>`. Both stay.
#[test]
fn wp402_failed_conversion_candidate_keeps_its_set_together() {
    let a = "#include \"ref.h\"\nnamespace legacy {\nstruct Meta { int d; };\n\
        int begin(ref<Str()>) { return 1; }\nint begin(ref<Meta()>);\n\
        int moved() { return 4; }\n}\n\
        int use(ref<Str()> d) { return legacy::begin(d) + legacy::moved(); }\n";
    let patch = wp402_verified("wp402-failed", a);
    assert!(patch.contains("\n int begin(ref<Str()>) { return 1; }\n"), "{patch}");
}

/// The viable-candidate mutation: `Meta` converts from `Str`, so `ref<Meta()>`
/// is a viable candidate that loses on the second argument. The set is not
/// split either.
#[test]
fn wp402_viable_candidate_keeps_its_set_together() {
    let a = "#include \"ref.h\"\nnamespace legacy {\nstruct Meta { Meta(Str); };\n\
        int begin(ref<Str()>, int) { return 1; }\nint begin(ref<Meta()>, long);\n\
        int moved() { return 4; }\n}\n\
        int use(ref<Str()> d) { return legacy::begin(d, 0) + legacy::moved(); }\n";
    let patch = wp402_verified("wp402-viable", a);
    assert!(patch.contains("\n int begin(ref<Str()>, int) { return 1; }\n"), "{patch}");
}

/// A using-declarator joins the set of its name in its namespace: the
/// declared-only overload holds it and the defined one.
#[test]
fn wp402_using_declarator_stays_with_its_set() {
    let a = "#include \"ref.h\"\nnamespace other {\nint begin(double) { return 3; }\n}\n\
        namespace legacy {\nusing other::begin;\nint begin(int) { return 1; }\nint begin(long);\n\
        int moved() { return 4; }\n}\n\
        int use() { return legacy::begin(0.5) + legacy::begin(0) + legacy::moved(); }\n";
    let patch = wp402_verified("wp402-using", a);
    assert!(
        patch
            .contains("+} namespace legacy { using other::begin;\n int begin(int) { return 1; }\n"),
        "{patch}"
    );
}

/// A friend-first function is in the set of its namespace: the declared-only
/// overload holds the class that writes the hidden friend.
#[test]
fn wp402_friend_first_holds_its_class_with_the_set() {
    let a = "#include \"ref.h\"\nnamespace legacy {\nstruct S {\n  friend int begin(S) { return 2; }\n};\n\
        int begin(int) { return 1; }\nint begin(long);\n\
        int moved() { return 4; }\n}\n\
        int use() { return begin(legacy::S{}) + legacy::begin(0) + legacy::moved(); }\n";
    let patch = wp402_verified("wp402-friend", a);
    assert!(!patch.contains("acme::S"), "{patch}");
}
