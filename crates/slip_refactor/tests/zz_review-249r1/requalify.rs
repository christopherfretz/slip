//! Re-check 1 of WP-249: `comment_in_name` (row 110) on more gap shapes.

use super::*;

#[test]
fn zz_review_249r1_comment_in_name_shapes() {
    let src = |name: &str| {
        format!(
            "namespace legacy {{ namespace a {{ template <class T = int> inline int f() {{ return 1; }} }} }}\nint main() {{ return {name}() - 1; }}\n"
        )
    };
    for (tag, name) in [
        ("zz249r1-cin-splice", "legacy::\\\n a::f"),
        ("zz249r1-cin-splice-mid", "legacy:\\\n:a::f"),
        ("zz249r1-cin-template-kw", "legacy::a::template f<int>"),
        ("zz249r1-cin-vtab", "legacy\x0b::a::f"),
        ("zz249r1-cin-ff", "legacy\x0c::a::f"),
        ("zz249r1-cin-global-space", ":: legacy::a::f"),
        ("zz249r1-cin-tab-nl", "legacy\t::\n\ta::f"),
    ] {
        let s = one(tag, &[("a.cpp", &src(name))], None, "");
        let got: Vec<String> = s
            .claims()
            .iter()
            .filter(|c| c.text.contains("legacy"))
            .map(|c| format!("{:?} {:?} {:?} pins={:?}", c.stance, c.reason, c.image, c.pins))
            .collect();
        eprintln!("ZZR1 {tag}: {:?} -> {got:?}", name);
    }
}
