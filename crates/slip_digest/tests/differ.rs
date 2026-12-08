//! Must-differ pairs (`spec/digest.md` §14, `spec/digest-kinds.md` §1.5,
//! `spec/landed/harness/WP-047.md`): over declared and `tu` units, the
//! keys whose units differ between the sides are exactly the `changed`,
//! `added` and `removed` lines; derived units are free unless a
//! `derived-*` line names one, or all of them are named under the
//! directive `exact derived` (`common::pairs::differ`).
//!
//! With `SLIP_DIGEST_DERIVED=report` the runner also prints, per
//! directory, the derived units that differ and no line names, as the
//! lines that would name them, and their count by kind; it still passes.

mod common;

use common::pairs;

#[test]
fn differ() {
    let report = pairs::report_mode(std::env::var_os("SLIP_DIGEST_DERIVED").as_deref());
    let outcome = common::run_collect("differ", |dir| pairs::differ_noted(dir, report));
    if report {
        eprint!("{}", pairs::report_summary(&outcome));
    }
    outcome.finish();
}

/// Kiln WP-4670 PR4 records the discarded deduction on both sides. Under
/// the relocation rule that is one aligned attempt, with no other declared,
/// derived or name findings. Kiln WP-4742 places its entries in the
/// pattern (Kiln §18.14.12), so the attempt compares equal.
#[test]
fn wp314_relocated_failed_substitution_retains_the_same_deduction_attempt() {
    let dir = common::manifest().join("tests/differ/wp314-subst-failed-relocated");
    let expect = common::expect(&dir).unwrap();
    let before = common::digest_side(&dir, common::Side::A).unwrap();
    let after = common::digest_side(&dir, common::Side::B).unwrap();
    for side in [&before, &after] {
        let attempts: Vec<_> = side
            .output
            .names
            .iter()
            .filter(|(_, name)| name.starts_with("bindings in deduction of "))
            .collect();
        assert_eq!(attempts.len(), 1, "{attempts:?}");
        assert!(side.output.causes.is_empty(), "{:?}", side.output.causes);
    }
    pairs::judge_differ(&expect, true, &before, &after).unwrap();
}

/// The fixtures of the two rows WP-349 decides `out` (digest-kinds
/// `TemplateTables::dependent_using_owner`, Kiln WP-4773; `DeclExtent`
/// `order_exempt`, Kiln WP-4760) differ in the field itself, so their
/// expected digests are evidence about the row. `dependent-using-owner-*`:
/// `fn()`'s owner is `O` on side A and `Mid` on side B; the `moved` pair's
/// binding differs and is seen in the instantiation's definition, the
/// `same-binding` pair's does not and its `N::f` units are equal.
/// `order-exempt-*`: the flags of `h`'s declarations in source order; the
/// first declaration of `h(S)` (`hidden-friend`) or `h` (`friend-first`) is
/// exempt on side A only. `hidden-friend` resolves `::h(s)` differently and
/// differs in `g(S)`; `friend-first` resolves `h(1)` the same and is equal.
#[test]
fn wp349_out_row_fixtures_exercise_the_field() {
    use common::Side::{A, B};
    use slip_kiln::kiln::ast::names::DeclNameView;
    use slip_kiln::kiln::ast::{Ast, DeclId};
    fn name(ast: &Ast, d: DeclId) -> &str {
        match ast.names.view(ast.decls.get(d).name()) {
            DeclNameView::Identifier(s) => ast.symbols().as_str(s),
            _ => "",
        }
    }
    let read = |root: &str, slug: &str, side| {
        let dir = common::manifest().join(format!("tests/{root}/_/{slug}"));
        common::parse_side(&dir, side, |p| {
            let ast = p.ast;
            let owners: Vec<String> = ast
                .templates
                .dependent_using_owner
                .iter()
                .map(|(_, &owner)| name(ast, owner).to_owned())
                .collect();
            let exempt: Vec<bool> = ast
                .decls
                .ids()
                .filter(|&d| name(ast, d) == "h")
                .map(|d| ast.decl_extents.rows_of(d).next().expect("h's row").order_exempt)
                .collect();
            (owners, exempt)
        })
        .unwrap()
    };
    for slug in ["dependent-using-owner-moved", "dependent-using-owner-same-binding"] {
        assert_eq!(read("differ", slug, A).0, ["O"], "{slug} side A");
        assert_eq!(read("differ", slug, B).0, ["Mid"], "{slug} side B");
    }
    assert_eq!(read("differ", "order-exempt-hidden-friend", A).1, [false, true]);
    assert_eq!(read("differ", "order-exempt-hidden-friend", B).1, [false, false, true]);
    assert_eq!(read("equal", "order-exempt-friend-first", A).1, [true, false]);
    assert_eq!(read("equal", "order-exempt-friend-first", B).1, [false, true]);
}
