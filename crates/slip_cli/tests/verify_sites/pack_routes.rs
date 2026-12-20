//! Exercise the verdict on both images without launching a transform for
//! each refusal. The declared change in each case is a single argument swap.
use super::{Decided, decided_with};

fn swapped(std: &str, lib: &str, user: &str, includes: &[(&str, &str)]) -> Decided {
    let (from, to) =
        [("foo(a, b)", "bar(b, a)"), ("foo(a, 2)", "bar(2, a)"), ("foo(1, 2)", "bar(2, 1)")]
            .into_iter()
            .find(|(call, _)| lib.contains(call))
            .expect("one declared call");
    let pre = format!("namespace lib {{ int foo(int,int); int bar(int,int);\n{lib}}}\n{user}");
    let post = pre.replacen(from, to, 1);
    decided_with(std, &pre, from, &post, to, includes)
}

fn refused(name: &str, d: &Decided) {
    assert!(d.accepted.is_empty(), "{name}: {d:?}");
    assert_eq!(d.refused.get("pack"), Some(&1), "{name}: {d:?}");
}

fn assert_pack(name: &str, std: &str, lib: &str, user: &str) {
    refused(name, &swapped(std, lib, user, &[]));
}

const CALL: &str = "int ua() { return lib::each<int, long>(1); }\n";
const FRAGMENT: &str = "template <class... T> int each(int a) {\n  \
                       int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
                       r +=\n#include \"frag.inc\"\n  ;\n  return r + a;\n}\n";

#[test]
fn wp291_pack_named_in_an_included_fragment() {
    let d = swapped("c++17", FRAGMENT, CALL, &[("frag.inc", "int(sizeof...(T))\n")]);
    refused("name in fragment", &d);
}

#[test]
fn wp291_pack_declared_in_an_included_fragment() {
    let lib = "int sink(int, int);\ntemplate <class U> int each(U u) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n\
               #include \"frag.inc\"\n  return r;\n}\n";
    let d = swapped(
        "c++26",
        lib,
        "int ua() { return lib::each(1); }\n",
        &[("frag.inc", "  [](auto...) { return 0; }(1, 2);\n")],
    );
    refused("declaration in fragment", &d);
}

#[test]
fn wp291_nested_fragment_and_macro_expansion() {
    let lib = format!("#define COUNT(X) int(sizeof...(X))\n{FRAGMENT}");
    let includes = [
        ("frag.inc", "#include \"middle.inc\"\n"),
        ("middle.inc", "#include \"last.inc\"\n"),
        ("last.inc", "COUNT(T)\n"),
    ];
    refused("three inclusions", &swapped("c++17", &lib, CALL, &includes));
}

#[test]
fn wp291_pack_in_unrelated_header_and_outside_hull() {
    let includes = [
        ("before.inc", "#include \"p.inc\"\n"),
        ("p.inc", "template<class... U> int other() { return sizeof...(U); }\n"),
        ("frag.inc", "int(sizeof(int))\n"),
        ("after.inc", "template<class... V> struct box {};\n"),
    ];
    let lib = format!("#include \"before.inc\"\n{FRAGMENT}#include \"after.inc\"\n");
    let d = swapped("c++17", &lib, CALL, &includes);
    assert_eq!(d.accepted.len(), 1, "{d:?}");
    assert!(!d.refused.contains_key("pack"), "{d:?}");
}

#[test]
fn wp291_repeated_inclusion_has_two_distinct_entry_points() {
    let lib = "void elsewhere() {\n#include \"frag.inc\"\n}\n\
               template <class U> int each(U u) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n\
               #include \"frag.inc\"\n  return r;\n}\n";
    let d = swapped(
        "c++26",
        lib,
        "int ua() { return lib::each(1); }\n",
        &[("frag.inc", "  [](auto...) { return 0; }(1, 2);\n")],
    );
    refused("same fragment before and inside the hull", &d);
}
