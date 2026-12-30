//! Review probe: which declared-only instances of a function template have a
//! row in the front end's record.
use super::*;
use crate::case_scratch::Scratch;
use slip_kiln::{ParseOptions, tree::Tree};

#[test]
fn zz_a_declared_only_instance_has_a_row() {
    let source = "namespace legacy {
        struct Arg {};
        template <class T> T dv();
        using R = decltype(dv<Arg>());
        template <class T> void vis(T);
    }
    void u() { legacy::vis(legacy::Arg{}); }";
    let scratch = Scratch::in_test_root_or_temp("zz-wp1004-instance").unwrap();
    let tree = Tree::new(&scratch, "roots", &[("a.cpp", source.as_bytes())]).unwrap();
    let observer = tree.observer("a.cpp", "c++20", &[]);
    let mut options = ParseOptions::default();
    options.written = true;
    let (_, ran) = tree
        .parse(&observer, &options, |unit| {
            assert_eq!(unit.errors(), 0);
            let (ast, sm) = (unit.ast(), unit.sm());
            let arg = ast.decls.ids().find(|&d| display_name(ast, d) == "legacy::Arg").unwrap();
            let asked = Asked::new(ast, sm, &[arg]);
            let record = unit.name_dependencies().unwrap();
            let mut said = Vec::new();
            for d in ast.decls.ids() {
                let shown = display_name(ast, d);
                if ast.spec_info(d).is_some()
                    && (shown.starts_with("legacy::dv") || shown.starts_with("legacy::vis"))
                {
                    let row = record.named(ast.first(d), &asked).map(|n| n.spelled.len());
                    said.push(format!("{shown}: {row:?}"));
                }
            }
            eprintln!("zz rows: {said:#?}");
            assert!(said.iter().all(|s| s.ends_with("Ok(1)")), "{said:#?}");
        })
        .unwrap();
    ran.unwrap()
}
