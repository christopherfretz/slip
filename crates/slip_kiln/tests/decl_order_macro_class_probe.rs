//! Run with `cargo test -p slip_kiln --test decl_order_macro_class_probe -- --nocapture`.
//! Kiln spec/ast.md §4.6 exempts every declaration written in a class body.

use slip_kiln::ParseOptions;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::written_refs::RefRole;
use slip_kiln::tree::Tree;

#[test]
fn class_body_exemption_disappears_in_one_macro_expansion() {
    let scratch = std::env::temp_dir().join(format!("kiln-order-probe-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    for (file, source, contains) in [
        ("whole.cpp", include_bytes!("support/decl-order-macro-class/whole.cpp").as_slice(), true),
        ("real-close.cpp", include_bytes!("support/decl-order-macro-class/real-close.cpp"), false),
    ] {
        let tree = Tree::new(&scratch, file, &[(file, source)]).unwrap();
        let observer = tree.observer(file, "c++20", &[]);
        let mut options = ParseOptions::default();
        options.written = true;
        options.pp_record = true;
        let (_, result) = tree
            .parse(&observer, &options, |unit| {
                let ast = unit.ast();
                let sm = unit.sm();
                let row = ast
                    .written_refs
                    .iter()
                    .find(|(_, row)| row.role == RefRole::UsingDirective)
                    .unwrap()
                    .1;
                let decl = row.enclosing.unwrap();
                let mut context = ast.decls.lexical_ctx(decl);
                let record = loop {
                    let d = context.expect("the directive is in a member function of C");
                    if ast.decls.get(d).kind() == DeclKind::CXXRecord {
                        break d;
                    }
                    context = ast.decls.lexical_ctx(d);
                };
                let body = ast.decl_extent(record).unwrap().body;
                let collapsed = sm.expansion_loc(body.lo) == sm.expansion_loc(body.hi);
                let ordered = ast.decl_order(sm).contains(decl);
                println!("{file}: class body collapsed={collapsed}, DeclOrder::contains={ordered}");
                assert_eq!((collapsed, ordered), (contains, contains));
            })
            .unwrap();
        result.expect("Kiln parsed the source");
    }
    std::fs::remove_dir_all(scratch).unwrap();
}
