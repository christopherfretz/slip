//! Review probes for WP-353: same owner, other member order. `Mid` is the
//! owner of `fn` on both sides, but a second declaration of `fn` in `Mid`
//! (another using-declaration, or `Mid`'s own `fn(int)`) is before `N` on
//! side A and after it on side B. At `N::v`'s initializer (no
//! complete-class context) clang 19 binds the set found at the definition:
//! 8 on side A, 7 on side B. Kiln re-looks the name up in the owner's
//! specialization and gives 8 on both, and the digest is equal on both
//! (`differ/_/zz-review-353-two-usings*`, `-using-and-member`).
//! Run: cargo test -p slip_digest --test zz_review_353_values

mod common;

/// Review probe (WP-353): Kiln's values for the same-owner member-order
/// probes against clang 19's, and the owners Kiln records.
#[test]
fn zz_review_353_same_owner_values() {
    use common::Side::{A, B};
    use slip_kiln::kiln::ast::names::DeclNameView;
    let cases = [
        ("differ/_/zz-review-353-two-usings-inst", "w", 8, 7),
        ("differ/_/zz-review-353-using-and-member", "w", 8, 7),
    ];
    let value = |slug: &str, side, v: i32| {
        let path = common::manifest().join(format!("tests/{slug}/t.cpp"));
        let src = std::fs::read_to_string(&path).unwrap();
        let src = format!("{src}static_assert(w == {v});\n");
        let files = [("t.cpp", src.as_str()), ("side.h", "")];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "t.cpp",
            include: &[""],
            std: "c++20",
        };
        let defines: &[&str] = if side == B { &["B=1"] } else { &[] };
        let extra = slip_kiln::snippet::Extra { defines, ..Default::default() };
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| p.errors).unwrap()
    };
    let owners = |slug: &str, side| {
        let dir = common::manifest().join(format!("tests/{slug}"));
        common::parse_side(&dir, side, |p| {
            let ast = p.ast;
            let mut v: Vec<String> = ast
                .templates
                .dependent_using_owner
                .iter()
                .map(|(_, &o)| match ast.names.view(ast.decls.get(o).name()) {
                    DeclNameView::Identifier(s) => ast.symbols().as_str(s).to_owned(),
                    _ => String::new(),
                })
                .collect();
            v.sort();
            v.dedup();
            v
        })
        .unwrap()
    };
    let mut report = String::new();
    for (slug, a, b) in cases.iter().map(|&(s, _, a, b)| (s, a, b)) {
        for (side, want) in [(A, a), (B, b)] {
            let ok: Vec<i32> = [6, 7, 8].into_iter().filter(|&v| value(slug, side, v) == 0).collect();
            report += &format!(
                "{slug} side {side:?}: owners {:?}, Kiln accepts w == {ok:?}, clang 19 {want}\n",
                owners(slug, side)
            );
        }
    }
    eprintln!("{report}");
    for (slug, a, b) in cases.iter().map(|&(s, _, a, b)| (s, a, b)) {
        assert_eq!(value(slug, A, a), 0, "{slug} side A: Kiln disagrees with clang 19 ({a})\n{report}");
        assert_eq!(value(slug, B, b), 0, "{slug} side B: Kiln disagrees with clang 19 ({b})\n{report}");
    }
}
