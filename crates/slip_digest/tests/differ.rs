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

/// The fixtures of two rows WP-349 decided `out` (digest-kinds
/// `TemplateTables::dependent_using_owner`, Kiln WP-4773, `in` since
/// WP-353; `DeclExtent` `order_exempt`, Kiln WP-4760) differ in the field
/// itself, so their expected digests are evidence about the row.
/// `dependent-using-owner-*`: `fn()`'s owner is `O` on side A and `Mid` on
/// side B; the `moved` pair's binding differs in the instantiation's
/// definition, the `same-binding` pair's does not, and both differ in the
/// pattern `N::f` by the owner.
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

/// The owners of the `dependent_using_owner` fixtures of WP-353, by
/// side: the member order moves the owner where the name is in no
/// complete-class context (`differ/...`), and does not where it is in one
/// (`equal/...`). The field itself differs or is equal, so each expected
/// digest is evidence about the row.
#[test]
fn wp353_owner_fixtures_exercise_the_field() {
    use common::Side::{A, B};
    use slip_kiln::kiln::ast::names::DeclNameView;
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
    for slug in [
        "differ/TemplateTables/dependent_using_owner",
        "differ/_/dependent-using-owner-member-order-inst",
        "differ/_/dependent-using-owner-nested-class",
        "differ/_/dependent-using-owner-member-template-default",
        "differ/_/dependent-using-owner-variable-template",
        "differ/_/dependent-using-owner-function-template",
    ] {
        assert_eq!(owners(slug, A), ["Mid"], "{slug} side A");
        assert_eq!(owners(slug, B), ["O"], "{slug} side B");
    }
    for slug in [
        "equal/_/dependent-using-owner-complete-class-body",
        "equal/_/dependent-using-owner-complete-class-dmi",
        "equal/_/dependent-using-owner-complete-class-default-arg",
    ] {
        assert_eq!(owners(slug, A), ["Mid"], "{slug} side A");
        assert_eq!(owners(slug, B), ["Mid"], "{slug} side B");
    }
}

/// Kiln's values for the `dependent_using_owner` fixtures of WP-353 agree
/// with clang 19's: each fixture's source, with a `static_assert` of the
/// value clang 19 gives on that side appended, parses without errors, and
/// with the other side's value it does not (so the assertion is evaluated).
#[test]
fn wp353_owner_fixture_values_agree_with_clang() {
    use common::Side::{A, B};
    // (fixture, expression, clang 19 on side A, on side B)
    let cases = [
        (
            "differ/TemplateTables/dependent_using_owner",
            "O<BaseFn>::Mid<MidFn>::N<OtherFn>::v",
            7,
            6,
        ),
        ("differ/_/dependent-using-owner-nested-class", "O<BaseFn>::Mid<MidFn>::N::v", 7, 6),
        (
            "differ/_/dependent-using-owner-member-template-default",
            "O<BaseFn>::Mid<MidFn>::N<OtherFn>::I<int>::v",
            7,
            6,
        ),
        (
            "differ/_/dependent-using-owner-variable-template",
            "O<BaseFn>::Mid<MidFn>::N<OtherFn>::v<char>",
            7,
            6,
        ),
        ("differ/_/dependent-using-owner-function-template", "g<BaseFn, MidFn>()", 7, 6),
        (
            "differ/_/dependent-using-owner-same-binding",
            "O<BaseFn>::Mid<BaseFn>::N<OtherFn>::f()",
            6,
            6,
        ),
        ("differ/_/dependent-using-owner-moved", "O<BaseFn>::Mid<MidFn>::N<OtherFn>::f()", 6, 7),
        (
            "equal/_/dependent-using-owner-complete-class-body",
            "O<BaseFn>::Mid<MidFn>::N<OtherFn>::f()",
            7,
            7,
        ),
        (
            "equal/_/dependent-using-owner-complete-class-dmi",
            "O<BaseFn>::Mid<MidFn>::N<OtherFn>{}.m",
            7,
            7,
        ),
        (
            "equal/_/dependent-using-owner-complete-class-default-arg",
            "O<BaseFn>::Mid<MidFn>::N<OtherFn>::f()",
            7,
            7,
        ),
    ];
    let errors = |slug: &str, side, expr: &str, value: i32| {
        let path = common::manifest().join(format!("tests/{slug}/t.cpp"));
        let src = std::fs::read_to_string(&path).unwrap();
        let src = format!("{src}static_assert({expr} == {value});\n");
        let files = [("t.cpp", src.as_str()), ("side.h", "")];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "t.cpp",
            include: &[""],
            std: "c++20",
        };
        let defines: &[&str] = if side == B { &["B=1"] } else { &[] };
        let extra = slip_kiln::snippet::Extra { defines, ..Default::default() };
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            (p.errors, p.diagnostics.clone())
        })
        .unwrap()
    };
    for (slug, expr, a, b) in cases {
        for (side, value, other) in [(A, a, b), (B, b, a)] {
            let (n, d) = errors(slug, side, expr, value);
            assert_eq!(n, 0, "{slug} side {side:?}: Kiln disagrees with clang 19 ({value}):\n{d}");
            if other != value {
                assert_ne!(
                    errors(slug, side, expr, other).0,
                    0,
                    "{slug} side {side:?}: {other} accepted"
                );
            }
        }
        if a == b {
            // The negative control for a pair whose sides agree.
            assert_ne!(errors(slug, A, expr, a + 1).0, 0, "{slug}: {} accepted", a + 1);
        }
    }
}

/// The controls of `dependent_member_found` (WP-362): the reference to `fn`
/// in `N::v` has one recorded found set on each side, the dependent
/// `using M::fn;` and a shadow of `MidFn::fn`. In
/// `differ/_/dependent-member-found-other-using` the shadow is of
/// `using MidFn::fn;` on side A and of `using QFn::fn;` on side B, and in
/// `equal/_/dependent-member-found-alias-using` of `using MidFn::fn;` and
/// `using MidAlias::fn;`: the using-declarations differ, their target does
/// not, and the using-declaration's spelling is not in the key, so `N::v` is
/// in neither pair's lines. (Both shadows are members of `Mid`, and a
/// shadow's key is its parent and its target, so this holds whether the row
/// writes the shadow or its target.)
#[test]
fn wp362_found_set_through_another_using_declaration() {
    use common::Side::{A, B};
    use slip_kiln::kiln::ast::decl::DeclKind;
    for slug in [
        "differ/_/dependent-member-found-other-using",
        "equal/_/dependent-member-found-alias-using",
    ] {
        for side in [A, B] {
            let dir = common::manifest().join(format!("tests/{slug}"));
            let sets = common::parse_side(&dir, side, |p| {
                let ast = p.ast;
                ast.templates
                    .dependent_member_found
                    .iter()
                    .map(|(e, _)| {
                        let mut v: Vec<(DeclKind, String)> = ast
                            .dependent_member_found(e)
                            .into_iter()
                            .map(|d| {
                                (ast.decls.get(d).kind(), {
                                    slip_digest::display_name(ast, ast.strip_shadow(d))
                                })
                            })
                            .collect();
                        v.sort_by(|a, b| a.1.cmp(&b.1));
                        v
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap();
            assert_eq!(
                sets,
                [vec![
                    (DeclKind::UnresolvedUsingValue, "Mid::fn".to_owned()),
                    (DeclKind::UsingShadow, "MidFn::fn(int)".to_owned()),
                ]],
                "{slug} side {side:?}"
            );
        }
    }
}

/// WP-353's known limit, closed by Kiln WP-4869 (WP-362). In
/// `differ/_/dependent-member-found-*` the owner is `Mid` on both sides, but
/// a second declaration of `fn` in `Mid` is before `N` on side A and after it
/// on side B; in `differ/TemplateTables/dependent_member_found` the same holds
/// of `U`'s own `fn(int)` and `w`. The name is in no complete-class context,
/// so clang 19 binds the set found at the definition (8 on side A, 7 on side
/// B). Kiln records that set (`dependent_member_found`: two declarations on
/// side A, one on side B) and instantiates from it, so it agrees with clang
/// on each side, and the pairs differ. Before WP-4869 Kiln looked the name up
/// again in the owner's specialization and gave 8 on both sides, and the
/// pairs digested equal.
#[test]
fn wp362_same_owner_member_order_agrees_with_clang() {
    use common::Side::{A, B};
    use slip_kiln::kiln::ast::names::DeclNameView;
    // (fixture, expression, owner, clang 19 on side A, on side B)
    let cases = [
        (
            "differ/_/dependent-member-found-two-usings",
            "O<BaseFn>::Mid<MidFn, PFn>::N<OtherFn>::v",
            "Mid",
            8,
            7,
        ),
        ("differ/_/dependent-member-found-two-usings-inst", "w", "Mid", 8, 7),
        ("differ/_/dependent-member-found-using-and-member", "w", "Mid", 8, 7),
        ("differ/TemplateTables/dependent_member_found", "U<BaseM>::w", "U", 8, 7),
    ];
    let errors = |slug: &str, side, expr: &str, value: i32| {
        let path = common::manifest().join(format!("tests/{slug}/t.cpp"));
        let src = std::fs::read_to_string(&path).unwrap();
        let src = format!("{src}static_assert({expr} == {value});\n");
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
    // The owners, and the size of each recorded found set.
    let records = |slug: &str, side| {
        let dir = common::manifest().join(format!("tests/{slug}"));
        common::parse_side(&dir, side, |p| {
            let ast = p.ast;
            let mut owners: Vec<String> = ast
                .templates
                .dependent_using_owner
                .iter()
                .map(|(_, &o)| match ast.names.view(ast.decls.get(o).name()) {
                    DeclNameView::Identifier(s) => ast.symbols().as_str(s).to_owned(),
                    _ => String::new(),
                })
                .collect();
            owners.sort();
            owners.dedup();
            let mut found: Vec<usize> = ast
                .templates
                .dependent_member_found
                .iter()
                .map(|(e, _)| ast.dependent_member_found(e).len())
                .collect();
            found.sort_unstable();
            (owners, found)
        })
        .unwrap()
    };
    for (slug, expr, owner, clang_a, clang_b) in cases {
        assert_ne!(clang_a, clang_b, "{slug}: a member-order difference");
        for (side, clang, found) in [(A, clang_a, 2), (B, clang_b, 1)] {
            assert_eq!(
                records(slug, side),
                (vec![owner.to_owned()], vec![found]),
                "{slug} side {side:?}: the owner is the same, the found set is not"
            );
            assert_eq!(
                errors(slug, side, expr, clang),
                0,
                "{slug} side {side:?}: Kiln does not give clang 19's {clang}"
            );
            // The negative control: the assertion is evaluated.
            let other = if clang == clang_a { clang_b } else { clang_a };
            assert_ne!(
                errors(slug, side, expr, other),
                0,
                "{slug} side {side:?}: {other} accepted"
            );
        }
    }
}
