//! Re-check 2 of WP-249: `comment_in_name` by length (row 110): over-refusal hunt.

use super::*;

#[test]
fn zz_review_249r2_comment_in_name_shapes() {
    let src = |name: &str| {
        format!(
            "namespace legacy {{ namespace a {{ template <class T = int> inline int f() {{ return 1; }} struct S {{ static int g() {{ return 1; }} template <class U> struct N {{ static int h() {{ return 1; }} }}; }}; inline int operator+(S, S) {{ return 1; }} }} }}\n#define CC ::\n#define NSA legacy::a\nint main() {{ legacy::a::S s; return ({name}) - 1; }}\n"
        )
    };
    for (tag, name) in [
        ("zz249r2-cin-plain", "legacy::a::f()"),
        ("zz249r2-cin-global", "::legacy::a::f()"),
        ("zz249r2-cin-member", "legacy::a::S::g()"),
        ("zz249r2-cin-nested-tmpl", "legacy::a::S::N<int>::h()"),
        ("zz249r2-cin-targs", "legacy::a::f<int>()"),
        ("zz249r2-cin-op", "legacy::a::operator+(s, s)"),
        ("zz249r2-cin-macro-sep", "legacy CC a::f()"),
        ("zz249r2-cin-macro-head", "NSA::f()"),
        ("zz249r2-cin-utf8", "legacy::a::f() + 0 /* é */"),
        ("zz249r2-cin-paren", "(legacy::a::f)()"),
        ("zz249r2-cin-tmpl-member", "legacy::a::S::template N<int>::h()"),
    ] {
        let s = one(tag, &[("a.cpp", &src(name))], None, "");
        let got: Vec<String> = s
            .claims()
            .iter()
            .filter(|c| c.text.contains("legacy") || c.text.contains("NSA") || c.text.contains("::a"))
            .map(|c| format!("{:?} {:?} {:?} {:?} pins={:?}", c.text, c.stance, c.reason, c.image, c.pins))
            .collect();
        eprintln!("ZZR2 {tag}: {:?} -> {got:?}", name);
    }
}
