//! WP-574. A tie can leave an overload behind. The directive lies in a block no cut can
//! split, so the overload beside it stays too, while its parameter type and the template
//! that calls it can move. Argument-dependent lookup then no longer finds the overload,
//! and the call means another function. No entity is split. With site ladders the run
//! publishes nothing, since verify does not accept the reader (WP-571). The ordinary run
//! keeps the type beside the overload. Each program runs as C++20 and C++23.
use super::wp571_split::{LADDERS, Run, migrate_at};
use super::*;

const DETAIL: &str = "using namespace detail;";
/// `f` stays by policy, and the copy of the directive beside it ties the other one.
const MAIN: &str = "#include \"dep/dep.h\"\n\
    namespace legacy { int f() { return 0; } using namespace detail; }\n\
    int g();\nint main() { return g(); }\n";
const G: &str = "int g() { return legacy::add(legacy::T{0}); }\n";
/// `add` calls the generic operator, which returns 1, unless lookup finds [`PLUS`].
const TYPES: &str = "template <class X> int operator+(X, long) { return 1; } \
    template <class X> int add(X x) { return x + 0; }";
const PLUS: &str = "inline int operator+(T, int) { return 4; }";

/// The stop of a run whose last image has a reader verify does not accept.
const UNACCEPTED: &str = "reader_not_accepted";

/// The type, the templates of `types`, and then a block written by `block`.
fn text(types: &str, block: &str) -> String {
    format!(
        "#include \"dep/dep.h\"\nnamespace legacy {{ struct T {{ int q; }}; {types} }}\n\
         // apart\n// apart\n{block}"
    )
}

/// `unit` and `overload` in a linkage block.
fn linkage(unit: &str, overload: &str) -> String {
    format!("namespace legacy {{\nextern \"C++\" {{\n{unit}\n{overload}\n}}\n}}\n")
}

/// Migrates in both standards, with ladders in one and in two passes and in an ordinary
/// run. Every image is linked and returns what the sources return: 4.
fn case(tag: &str, files: &[(&str, &str)], check: impl Fn(&str, bool, &Run)) {
    let files: Vec<_> = files.iter().copied().chain([("dep/dep.h", DEP)]).collect();
    let passes: &[&str] = &["--site-ladders", "--passes", "2"];
    for standard in ["c++20", "c++23"] {
        for (mode, options) in [("one", LADDERS), ("two", passes), ("ordinary", &[])] {
            let tag = format!("wp574-{tag}-{standard}-{mode}");
            let run = migrate_at(standard, &tag, MAIN, &files, STAY_F, options, None);
            assert_eq!(run.code, 4, "{tag}");
            check(&tag, options.is_empty(), &run);
        }
    }
}

/// The ladders tie the directive, publish nothing and stop for `reason`. The ordinary
/// run moves the templates and leaves the type beside its overload.
fn tied(tag: &str, reason: &str, files: &[(&str, &str)]) {
    case(tag, files, |tag, ordinary, run| {
        if ordinary {
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            assert!(run.patch.contains("acme::add(legacy::T{0})"), "{tag}: {}", run.patch);
            assert!(!run.patch.contains("acme::T"), "{tag}: {}", run.patch);
            return;
        }
        assert_eq!(run.stop(), reason, "{tag}: {:?}", run.summary);
        assert_eq!(run.patch, "", "{tag}");
        assert_eq!(run.declared.is_none(), reason == UNACCEPTED, "{tag}");
        assert!(run.side("movers").is_empty(), "{tag}: {:?}", run.summary);
        let ties = get_field(&run.summary, "directive_ties").unwrap();
        let counts = ["groups", "held_copies"].map(|name| get_u64(ties, name));
        assert_eq!(counts, [Some(1), Some(1)], "{tag}: {ties:?}");
    });
}

#[test]
fn wp574_a_tie_must_not_change_which_overload_an_instantiation_calls() {
    let b = text(TYPES, &linkage(DETAIL, PLUS)) + G;
    tied("overload", UNACCEPTED, &[("b.cpp", &b)]);
}

/// The same with the type, the templates and the block in an owned header.
#[test]
fn wp574_a_tie_in_a_header_must_not_change_the_called_overload() {
    let h = format!("#pragma once\n{}", text(TYPES, &linkage(DETAIL, PLUS)));
    let b = format!("#include \"h.h\"\n{G}");
    tied("overload-header", UNACCEPTED, &[("b.cpp", &b), ("h.h", &h)]);
}

/// The directive and the overload are the body of a macro, which no cut can split either.
#[test]
fn wp574_a_tie_in_a_macro_body_must_not_change_the_called_overload() {
    let block = format!("#define BODY {DETAIL} {PLUS}\nnamespace legacy {{ BODY }}\n");
    let b = text(TYPES, &block) + G;
    tied("overload-macro", UNACCEPTED, &[("b.cpp", &b)]);
}

/// The overload `hook` satisfies the concept that chooses `add`. Without it `g` names the
/// other `add`, and verify rejects that: the ladders undo the edit until none is left.
#[test]
fn wp574_a_tie_must_not_change_which_constraint_holds() {
    let types = "template <class X> concept Hooked = requires(X x) { hook(x); }; \
                 template <class X> int add(X) { return 1; } \
                 template <Hooked X> int add(X) { return 4; }";
    let b = text(types, &linkage(DETAIL, "inline void hook(T) {}")) + G;
    tied("overload-constraint", "base_verified", &[("b.cpp", &b)]);
}

/// The control: no directive in the block, so nothing is tied and all of it moves.
#[test]
fn wp574_without_the_directive_the_overload_moves() {
    let b = text(TYPES, &linkage("", PLUS)) + G;
    case("overload-control", &[("b.cpp", &b)], |tag, _, run| {
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert!(run.patch.contains("acme::add(acme::T{0})"), "{tag}: {}", run.patch);
    });
}
