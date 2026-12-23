//! Forms that the kept list of WP-585 names too widely.
use super::*;

/// The ordinary run respells the argument in these forms, and the program that
/// reads the text changes its value: a class with a converting constructor, an
/// aggregate and `g += E(...)` are not kept as such.
#[test]
fn zz_wp585_classes_and_a_class_compound_assignment_are_respelled() {
    let callee = "int check(int v, const char *s) { return s[0] == 'd' ? v : v + 5; }";
    let class = "struct W { int v; W(int x) : v(x) {} };";
    let aggregate = "struct P { int a, b; };";
    for (name, callee, statement) in [
        ("cast", format!("{class}\n{callee}"), "W w = W(@); return w.v;"),
        (
            "class_result",
            format!(
                "{class}\nW check(int v, const char *s) {{ return W(s[0] == 'd' ? v : v + 5); }}"
            ),
            "W w = @; return w.v;",
        ),
        (
            "aggregate_result",
            format!(
                "{aggregate}\nP check(int v, const char *s) {{ return P{{s[0] == 'd' ? v : v + 5, 0}}; }}"
            ),
            "P p = @; return p.a;",
        ),
        (
            "class_compound_assignment",
            format!("struct G {{ int v = 0; void operator+=(int x) {{ v += x; }} }};\n{callee}"),
            "G g; g += @; return g.v;",
        ),
    ] {
        wp585_one_use(name, &callee, statement, (1, 6));
    }
}
