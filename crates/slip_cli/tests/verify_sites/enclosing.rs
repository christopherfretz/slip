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

// The declaration outside the guard makes Kiln enter lib.h again on a
// second include. The call site then has no unique translation-unit location.
fn split_header(includes: &str) -> Decided {
    use super::{Sites, decide, derived_parts, parsed_files, post_sides, pre_sites, site};
    use slip_digest::tree::DeclaredSite;

    let pre = format!(
        "#ifndef LIB_H
#define LIB_H
namespace lib {{ int foo(int,int); int bar(int,int);
{GENERIC}#include \"tail.inc\"
}}
#endif
int sink(int);
"
    );
    let post = pre.replace("foo(1, 2)", "bar(2, 1)");
    let main = format!("{includes}{CALL}\n");
    let in_header = |text, call| DeclaredSite { file: b"lib.h".to_vec(), ..site(text, call) };
    let sites = Sites {
        pre: vec![in_header(&pre, "foo(1, 2)")],
        post: vec![in_header(&post, "bar(2, 1)")],
        ..Sites::default()
    };
    let mut files = [("tail.inc", END), ("lib.h", pre.as_str()), ("main.cpp", main.as_str())];
    let before = parsed_files("c++20", &files, |input, tokens| {
        pre_sites(input, tokens, &derived_parts(input), &sites.pre)
    });
    files[1].1 = &post;
    let after =
        parsed_files("c++20", &files, |input, tokens| post_sides(input, tokens, &before, &sites));
    decide(&before, Some(&after), 0)
}

#[test]
fn wp291_split_generic_lambda_in_a_header_entered_twice() {
    let d = split_header("#include \"lib.h\"\n#include \"lib.h\"\n");
    refuses(&d, "no_node", 2);
}

#[test]
fn wp291_split_generic_lambda_in_a_header_entered_once() {
    let d = split_header("#include \"lib.h\"\n");
    refuses(&d, "no_node", 2);
}

// The last token expands across the invocation containing the site.
// Its expansion begins before the site but ends after it.
fn macro_argument(split: bool) -> Decided {
    let pre = "#define LIB_ID(x) (x)
namespace lib { int foo(int,int); int bar(int,int);
template<class U> int each(U a) {
    return int(sizeof(U)) +
        LIB_ID(foo(1, 2));
}
}
int ua() { return lib::each(1); }
";
    let includes = [("first.inc", "int(sizeof(U)) +\n")];
    let pre = if split {
        pre.replace(" int(sizeof(U)) +", "\n#include \"first.inc\"")
    } else {
        pre.to_owned()
    };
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

#[test]
fn wp291_split_dependent_expression_ending_in_a_macro_argument() {
    refuses(&macro_argument(true), "no_node", 1);
}

#[test]
fn wp291_dependent_expression_ending_in_a_macro_argument_in_place() {
    refuses(&macro_argument(false), "under_dependent", 1);
}

// Start-side mirror of `macro_argument`: a dependent expression that BEGINS in
// a macro expansion holding (or preceding) the site and ends in an included
// file. Comparing the site with the END of the first token's expansion instead
// of the token's own location would skip the expression (mutant M6).
fn starts_in_macro_case(defs: &str, expr_head: &str, split: bool) -> Decided {
    let pre = format!(
        "{defs}
namespace lib {{ int foo(int,int); int bar(int,int);
template<class U> int each(U a) {{
    return {expr_head} +
        int(sizeof(U));
}}
}}
int ua() {{ return lib::each(1); }}
"
    );
    let includes = [("rest.inc", "        int(sizeof(U));\n")];
    let pre = if split {
        pre.replace("        int(sizeof(U));\n", "#include \"rest.inc\"\n")
    } else {
        pre
    };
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

#[test]
fn wp291_split_dependent_expression_starting_in_a_macro_argument() {
    refuses(
        &starts_in_macro_case("#define LIB_ID(x) (x)", "LIB_ID(foo(1, 2))", true),
        "no_node",
        1,
    );
}

#[test]
fn wp291_dependent_expression_starting_in_a_macro_argument_in_place() {
    refuses(
        &starts_in_macro_case("#define LIB_ID(x) (x)", "LIB_ID(foo(1, 2))", false),
        "under_dependent",
        1,
    );
}

#[test]
fn wp291_split_dependent_expression_starting_in_a_nested_macro() {
    let defs = "#define LIB_INNER(x) (x)\n#define LIB_OUTER(x) LIB_INNER(x)";
    refuses(&starts_in_macro_case(defs, "LIB_OUTER(foo(1, 2))", true), "no_node", 1);
    refuses(&starts_in_macro_case(defs, "LIB_OUTER(foo(1, 2))", false), "under_dependent", 1);
}

#[test]
fn wp291_split_dependent_expression_starting_at_object_like_macro() {
    let defs = "#define LIB_ZERO 0";
    refuses(&starts_in_macro_case(defs, "LIB_ZERO + foo(1, 2)", true), "no_node", 1);
    refuses(&starts_in_macro_case(defs, "LIB_ZERO + foo(1, 2)", false), "under_dependent", 1);
}

#[test]
fn wp291_split_dependent_expression_starting_with_site_in_second_macro_arg() {
    let defs = "#define LIB_SECOND(a, b) (b)";
    refuses(&starts_in_macro_case(defs, "LIB_SECOND(0, foo(1, 2))", true), "no_node", 1);
    refuses(&starts_in_macro_case(defs, "LIB_SECOND(0, foo(1, 2))", false), "under_dependent", 1);
}
