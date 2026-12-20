//! Review probe (WP-484): the linkage fallback with a DIRECT parameter type
//! and other written parts of a redeclaration's signature, next to the
//! nested prototype the PR's own test covers.
use super::*;
use crate::case_scratch::Scratch;
use slip_kiln::{ParseOptions, tree::Tree};
use slip_model::{edits::Piece, transform::Ownership};

fn moving(source: &str, fname: &str) -> Vec<String> {
    let scratch = Scratch::in_test_root_or_temp("zz484-linkage").unwrap();
    let tree = Tree::new(&scratch, "roots", &[("a.cpp", source.as_bytes())]).unwrap();
    let observer = tree.observer("a.cpp", "c++17", &[]);
    let mut options = ParseOptions::default();
    options.written = true;
    options.pp_record = true;
    let mut names = Vec::new();
    let (_, ran) = tree
        .parse(&observer, &options, |unit| {
            assert_eq!(unit.errors(), 0);
            let ast = unit.ast();
            let file = unit.main_file().unwrap();
            let input = &unit.inputs()[0];
            let own = Ownership { owned: vec![input.path.clone()], readonly: vec![], rebuilt: vec![] };
            let rule = MigrateRule::parse("legacy", "acme").unwrap();
            let mut builder = MigrateClaimBuilder::new();
            let lo = source.find("legacy").unwrap() as u64;
            builder
                .push_replace(file, lo, lo + 6, vec![Piece::Literal(b"acme".to_vec())], Vec::new(),
                    tiers::T0, None, &|id| (id == file).then(|| input.clone()))
                .unwrap();
            let mut world = World::build(unit, &rule, &own, &builder).unwrap();
            let first = ast
                .decls
                .ids()
                .find(|&d| ast.decls.get(d).kind().is_function()
                    && display_name(ast, d).starts_with(&format!("legacy::{fname}(")))
                .map(|d| ast.first(d))
                .unwrap();
            names = moving_written_targets(ast, &mut world, first)
                .into_iter()
                .map(|d| display_name(ast, d))
                .collect();
        })
        .unwrap();
    ran.unwrap();
    names
}

#[test]
fn zz484_linkage_direct_parameter_type() {
    let direct = moving("namespace legacy { struct Tag {}; void take(Tag); }", "take");
    let nested = moving("namespace legacy { struct Tag {}; void take(void (*)(Tag)); }", "take");
    let ret = moving("namespace legacy { struct Tag {}; Tag take(int); }", "take");
    let refp = moving("namespace legacy { struct Tag {}; void take(const Tag &); }", "take");
    eprintln!("ZZ direct {direct:?}\nZZ nested {nested:?}\nZZ return {ret:?}\nZZ ref {refp:?}");
    assert!(nested.iter().any(|n| n == "legacy::Tag"), "nested {nested:?}");
    assert!(direct.iter().any(|n| n == "legacy::Tag"), "direct parameter type missed: {direct:?}");
}
