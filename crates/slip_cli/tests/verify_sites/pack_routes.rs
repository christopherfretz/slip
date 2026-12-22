//! Exercise the verdict on both images without launching a transform for
//! each refusal. The declared change in each case is a single argument swap.
use super::{Decided, decided_with};

fn swapped(std: &str, lib: &str, user: &str, includes: &[(&str, &str)]) -> Decided {
    let (from, to) = ("foo(a, b)", "bar(b, a)");
    let decls = "int foo(int,int); int bar(int,int);";
    let pre = format!("namespace lib {{ {decls}\n{lib}}}\n{user}");
    let post = pre.replacen(from, to, 1);
    decided_with(std, &pre, from, &post, to, includes)
}

fn refused(name: &str, d: &Decided) {
    assert!(d.accepted.is_empty(), "{name}: {d:?}");
    assert_eq!(d.refused.len(), 1, "{name}: {d:?}");
    assert_eq!(d.refused.get("pack"), Some(&1), "{name}: {d:?}");
    assert_eq!(d.pack_unplaced, 0, "{name}: {d:?}");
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
fn wp291_pack_held_by_an_unrelated_declaration() {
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
fn wp291_repeated_fragment_has_two_holders() {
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
    refused("same fragment with two holders", &d);
}

const INDEX_LIB: &str = "constexpr int foo(int a, int b) { return a; }\n\
                         constexpr int bar(int a, int b) { return a; }\n\
                         template <class U> int each(U u) {\n  \
                         constexpr int i = foo(0, 1);\n\
                         #include \"frag.inc\"\n}\n";

const INDEX_BODY: &str =
    "  int arr[2] = {int(u), int(u) + 1};\n  auto [...xs] = arr;\n  return xs...[i];\n";

fn check_index(lib: &str, includes: &[(&str, &str)]) {
    let pre = format!("namespace lib {{ {lib}}}\nint ua() {{ return lib::each(5); }}\n");
    let post = pre.replace("foo(0, 1)", "bar(1, 0)");
    let d = decided_with("c++26", &pre, "foo(0, 1)", &post, "bar(1, 0)", includes);
    refused("binding pack index", &d);
}

/// The change selects element 1 (6) in place of element 0 (5).
#[test]
fn wp291_included_binding_pack_index_moved_by_the_site() {
    check_index(INDEX_LIB, &[("frag.inc", INDEX_BODY)]);
}

#[test]
fn wp291_control_binding_pack_index_in_the_same_file() {
    check_index(&INDEX_LIB.replace("#include \"frag.inc\"\n", INDEX_BODY), &[]);
}

/// The included file closes the definition itself. The site remains in
/// the main file on both sides, even when the only pack is in the tail.
#[test]
fn wp291_pack_named_in_an_included_body_tail() {
    let lib = "template <class... T> int each(int a) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n\
               #include \"tail.inc\"\n";
    let with = [("tail.inc", "  return r + a + int(sizeof...(T));\n}\n")];
    refused("name in tail", &swapped("c++17", lib, CALL, &with));
    let without = [("tail.inc", "  return r + a;\n}\n")];
    let d = swapped("c++17", lib, CALL, &without);
    assert_eq!(d.accepted.len(), 1, "{d:?}");
    assert!(d.refused.is_empty(), "{d:?}");
}

#[test]
fn wp291_pack_declared_in_an_included_body_tail() {
    let lib = "template <class U> int each(U u) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n\
               #include \"tail.inc\"\n";
    let user = "int ua() { return lib::each(1); }\n";
    let tail = [("tail.inc", "  r += [](auto... v) { return 0; }(1, 2);\n  return r;\n}\n")];
    refused("declaration in tail", &swapped("c++26", lib, user, &tail));
}

#[test]
fn wp291_binding_pack_index_moved_by_the_site_in_an_included_body_tail() {
    let lib = INDEX_LIB.strip_suffix("}\n").unwrap();
    let tail = format!("{INDEX_BODY}}}\n");
    check_index(lib, &[("frag.inc", &tail)]);
}

/// A repeated site in a fold already fails alignment. Giving the pack
/// precedence must keep the refusal and must not add a consequence label.
#[test]
fn wp291_pack_refusal_precedes_unaligned() {
    use super::{Sites, decide, derived_parts, parsed, post_sides, pre_sites, site};
    use slip_digest::tree::{Refusal, TreeError, Verdict, site_verdict};

    let pre = "int foo(int,int); int bar(int,int);
        template <class... T> int fold(T... x) {
            return (0 + ... + (foo(1, 2) * int(x)));
        }
        int ua_fold() { return fold(1, 2); }";
    let post = pre.replace("foo(1, 2)", "bar(2, 1)");
    let sites = Sites {
        pre: vec![site(pre, "foo(1, 2)")],
        post: vec![site(&post, "bar(2, 1)")],
        ..Sites::default()
    };
    let p =
        parsed(pre, |input, tokens| pre_sites(input, tokens, &derived_parts(input), &sites.pre));
    let q = parsed(&post, |input, tokens| post_sides(input, tokens, &p, &sites));
    let [(key, Ok(after))] = q.0.as_slice() else {
        panic!("expected a single definition");
    };
    let before = p.sides.iter().find(|(k, _)| k == key).unwrap().1.as_ref().unwrap();
    assert_eq!(site_verdict(before, after), Verdict::Refused(Refusal::Tree(TreeError::Unaligned)));
    let d = decide(&p, Some(&q), 0);
    refused("fold", &d);
    assert!(d.consequences.is_empty(), "{d:?}");
}

/// The enclosing class template and its member both hold this site. A
/// change outside it that selects another element must remain refused.
#[test]
fn wp291_member_template_param_index() {
    let pre = "int foo(int,int); int bar(int,int);
        template <class U> struct C {
          template <class... T> int each(T... ts) {
            return [](int a, int b) { return foo(a, b); }(1, 2) + ts...[0];
          }
        };
        int ua() { return C<int>{}.each(1, 2); }";
    let post = pre.replace("foo(a, b)", "bar(b, a)");
    let twin = post.replace("ts...[0]", "ts...[1]");
    for image in [&post, &twin] {
        let d = decided_with("c++26", pre, "foo(a, b)", image, "bar(b, a)", &[]);
        assert!(d.accepted.is_empty(), "{d:?}");
        assert_eq!(d.refused.len(), 1, "{d:?}");
        assert_eq!(d.refused.get("pack"), Some(&2), "{d:?}");
        assert_eq!(d.pack_unplaced, 0, "{d:?}");
    }
}

/// A lambda in another template's head can make either image unplaceable.
/// The plain specialisation contributes one pack refusal, even when both
/// images are affected. The extra counter is a subset of those refusals.
#[test]
fn wp291_unplaced_pack_count_is_per_key() {
    use super::{LAMBDA, decided};
    use slip_cli::verify_sites::counters;

    let head = "template <class U, int N = [](auto... w) { return 0; }(1)>
                int other(U u) { return N; }";
    for (left, right) in [(head, ""), ("", head), (head, head)] {
        let pre = format!("{LAMBDA}{left}");
        let post = format!("{LAMBDA}{right}").replace("foo(a, b)", "bar(b, a)");
        let d = decided(&pre, "foo(a, b)", &post, "bar(b, a)");
        assert!(d.accepted.is_empty(), "{d:?}");
        assert_eq!(d.refused.len(), 1, "{d:?}");
        assert_eq!(d.refused.get("pack"), Some(&1), "{d:?}");
        assert_eq!(d.pack_unplaced, 1, "{d:?}");
        let rows = counters(0, &d);
        assert_eq!(rows.len(), 2);
        for name in ["verify.sites.refused.pack", "verify.sites.pack_unplaced"] {
            assert!(rows.iter().any(|row| row.name == name && row.value == 1), "{rows:?}");
        }
    }
}
