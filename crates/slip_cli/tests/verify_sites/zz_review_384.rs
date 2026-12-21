//! Review probes: more start-side variants of a split dependent expression whose
//! first written token is a macro expansion holding (or preceding) the site.
use super::{Decided, decided_with};

fn case(defs: &str, expr_head: &str, split: bool) -> Decided {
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

fn both(defs: &str, head: &str) {
    let s = case(defs, head, true);
    assert!(s.accepted.is_empty(), "split accepted: {s:?}");
    assert_eq!(s.refused.get("no_node"), Some(&1), "split: {s:?}");
    let p = case(defs, head, false);
    assert!(p.accepted.is_empty(), "in place accepted: {p:?}");
    assert_eq!(p.refused.get("under_dependent"), Some(&1), "in place: {p:?}");
}

// Refused earlier, before the place check: the macro body adds tokens around
// the argument and the split image is refused `unaligned` (never accepted).
fn refused_unaligned(defs: &str, head: &str) {
    let s = case(defs, head, true);
    assert!(s.accepted.is_empty(), "split accepted: {s:?}");
    assert_eq!(s.refused.get("unaligned"), Some(&1), "split: {s:?}");
}

const ID: &str = "#define LIB_ID(x) (x)";

#[test]
fn zz_384_first_token_from_macro_body() {
    refused_unaligned("#define LIB_WRAP(x) int(0) + (x)", "LIB_WRAP(foo(1, 2))");
}

#[test]
fn zz_384_site_in_first_arg_body_swaps_args() {
    refused_unaligned("#define LIB_SWAP(a, b) (b) + (a)", "LIB_SWAP(foo(1, 2), 0)");
}

#[test]
fn zz_384_variadic_argument() {
    both("#define LIB_VA(...) (__VA_ARGS__)", "LIB_VA(foo(1, 2))");
}

#[test]
fn zz_384_same_macro_nested_invocation() {
    both(ID, "LIB_ID(LIB_ID(foo(1, 2)))");
}

#[test]
fn zz_384_inner_macro_before_site_inside_outer_argument() {
    both(ID, "LIB_ID(LIB_ID(0) + foo(1, 2))");
}

#[test]
fn zz_384_earlier_invocation_then_site_invocation() {
    both(ID, "LIB_ID(0) + LIB_ID(foo(1, 2))");
}

#[test]
fn zz_384_invocation_spans_lines() {
    both(ID, "LIB_ID(\n        foo(1, 2)\n    )");
}

#[test]
fn zz_384_first_token_is_the_site_itself_from_the_argument() {
    refused_unaligned("#define LIB_FIRST(x) x + 0", "LIB_FIRST(foo(1, 2))");
}
