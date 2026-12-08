//! Kiln's declaration order (`Ast::decl_order`, Kiln `spec/ast.md` §4.6)
//! as Slip parses it. Every declaration written in a class body is exempt
//! from the order, also when both braces of the body come from one macro
//! expansion (Kiln WP-4756).

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
mod common;

use slip_kiln::ParseOptions;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::written_refs::RefRole;
use slip_kiln::tree::Tree;
use slip_model::Phase;

/// A using-directive in a member function of a class whose body a macro
/// writes. In `whole.cpp` the macro writes both braces of the body; in
/// `real-close.cpp` the closing brace follows the invocation. Kiln before
/// WP-4756 ordered the directive in `whole.cpp` and exempted it in
/// `real-close.cpp`.
#[test]
fn class_body_written_by_one_macro_expansion_stays_exempt() {
    let parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    for (file, source, one_expansion) in [
        ("whole.cpp", include_bytes!("support/decl-order-macro-class/whole.cpp").as_slice(), true),
        ("real-close.cpp", include_bytes!("support/decl-order-macro-class/real-close.cpp"), false),
    ] {
        let tree = Tree::new(&parent, &format!("decl-order-{file}"), &[(file, source)]).unwrap();
        let observer = tree.observer(file, "c++20", &[]);
        let mut options = ParseOptions::default();
        options.written = true;
        options.pp_record = true;
        let (shard, result) =
            slip_kiln::parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                let ast = unit.ast();
                let sm = unit.sm();
                let (_, row) = ast
                    .written_refs
                    .iter()
                    .find(|(_, row)| row.role == RefRole::UsingDirective)
                    .expect("the using-directive's written reference");
                let directive = row.enclosing.expect("the directive's holder");
                let mut context = ast.decls.lexical_ctx(directive);
                let record = loop {
                    let d = context.expect("the directive is in a member function of C");
                    if ast.decls.get(d).kind() == DeclKind::CXXRecord {
                        break d;
                    }
                    context = ast.decls.lexical_ctx(d);
                };
                let body = ast.decl_extent(record).expect("C's extent").body;
                let collapsed = sm.expansion_loc(body.lo) == sm.expansion_loc(body.hi);
                (collapsed, ast.decl_order(sm).contains(directive))
            })
            .unwrap();
        assert_eq!(shard.outcome.errors, 0, "{file}: {}", shard.outcome.message);
        let (collapsed, ordered) = result.unwrap();
        assert_eq!(collapsed, one_expansion, "{file}: the class body's expansion");
        assert!(!ordered, "{file}: a declaration in a class body is exempt");
    }
}
