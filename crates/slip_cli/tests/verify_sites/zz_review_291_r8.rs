//! Review probes, round 8: the start side of the split-expression check.
//! A dependent expression that BEGINS in a macro invocation holding the site
//! and ends in an included file. Mirror of the "ending in a macro argument"
//! pair: comparing the site with the END of the first token's expansion
//! (instead of the token's own location) would skip the expression.
use super::{Decided, decided_with};

fn starts_in_macro(split: bool) -> Decided {
    let pre = "#define LIB_ID(x) (x)
namespace lib { int foo(int,int); int bar(int,int);
template<class U> int each(U a) {
    return LIB_ID(foo(1, 2)) +
        int(sizeof(U));
}
}
int ua() { return lib::each(1); }
";
    let includes = [("rest.inc", "        int(sizeof(U));\n")];
    let pre = if split {
        pre.replace("        int(sizeof(U));\n", "#include \"rest.inc\"\n")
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

fn refuses(d: &Decided, reason: &str, count: u64) {
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get(reason), Some(&count), "{d:?}");
}

#[test]
fn zz_r291r8_split_dependent_expression_starting_in_a_macro_argument() {
    refuses(&starts_in_macro(true), "no_node", 1);
}

#[test]
fn zz_r291r8_control_dependent_expression_starting_in_a_macro_argument_in_place() {
    refuses(&starts_in_macro(false), "under_dependent", 1);
}
