//! Compare a split enclosing expression with its in-place twin.
use super::{Decided, decided_with};

const GENERIC: &str = "template <class U> int each(U a) {
  return [](auto v) {
    int n = 3;
    int r = foo(1, 2);
    return r + n + int(v);
";
const PACK: &str = "template <class... T> int each(int a) {
  return [](auto v) {
    int n = int(sizeof...(T));
    int r = foo(1, 2);
    return r + n + int(v);
";
const END: &str = "  }(a);\n}\n";
const CALL: &str = "int ua() { return lib::each(1); }";
const PACK_CALL: &str = "int ua() { return lib::each<int, long>(1); }";

fn swap(head: &str, tail: &str, user: &str, split: bool) -> Decided {
    let includes = [("tail.inc", tail)];
    let end = if split { "#include \"tail.inc\"\n" } else { tail };
    let pre =
        format!("namespace lib {{ int foo(int,int); int bar(int,int);\n{head}{end}}}\n{user}");
    let post = pre.replace("foo(1, 2)", "bar(2, 1)");
    decided_with(
        "c++20",
        &pre,
        "foo(1, 2)",
        &post,
        "bar(2, 1)",
        if split { &includes } else { &[] },
    )
}

fn refuses(d: &Decided, reason: &str, count: u64) {
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get(reason), Some(&count), "{d:?}");
}

#[test]
fn wp291_generic_lambda_tail_names_the_enclosing_pack() {
    for (split, reason) in [(false, "generic_lambda"), (true, "no_node")] {
        let d = swap(PACK, END, PACK_CALL, split);
        refuses(&d, "pack", 1);
        refuses(&d, reason, 1);
    }
}

#[test]
fn wp291_generic_lambda_tail_without_a_pack() {
    refuses(&swap(GENERIC, END, CALL, false), "generic_lambda", 2);
    refuses(&swap(GENERIC, END, CALL, true), "no_node", 2);
}

#[test]
fn wp291_dependent_enclosing_expression_ends_in_an_included_file() {
    let head = "template <class U> int each(U a) {
  int r = [](int x) {
    return foo(1, 2) +
";
    let tail = "    int(sizeof(U)) + x; }(1);\n  return r;\n}\n";
    refuses(&swap(head, tail, CALL, false), "under_dependent", 1);
    refuses(&swap(head, tail, CALL, true), "no_node", 1);
}

#[test]
fn wp291_unrelated_split_expressions_do_not_block_the_site() {
    let head = "template<class T> int before(T a) { return a +
#include \"before.inc\"
template<class U> int each(U a) { return foo(1, 2); }
template<class T> int after(T a) { return a +
#include \"after.inc\"
";
    let pre = format!("namespace lib {{ int foo(int,int); int bar(int,int);\n{head}}}\n{CALL}");
    let post = pre.replace("foo(1, 2)", "bar(2, 1)");
    let includes = [("before.inc", "  1; }\n"), ("after.inc", "  2; }\n")];
    let d = decided_with("c++20", &pre, "foo(1, 2)", &post, "bar(2, 1)", &includes);
    assert_eq!(d.accepted.len(), 1, "{d:?}");
    assert!(d.refused.is_empty(), "{d:?}");
}

#[test]
fn wp291_dependent_enclosing_expression_begins_in_an_included_file() {
    let pre = "namespace lib { int foo(int,int); int bar(int,int);
template<class U> int each(U a) {
    return
#include \"first.inc\"
        foo(1, 2);
}
}
int ua() { return lib::each(1); }";
    let post = pre.replace("foo(1, 2)", "bar(2, 1)");
    let includes = [("first.inc", "int(sizeof(U)) +\n")];
    let d = decided_with("c++20", pre, "foo(1, 2)", &post, "bar(2, 1)", &includes);
    refuses(&d, "no_node", 1);
}
