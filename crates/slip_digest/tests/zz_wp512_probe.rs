//! Review probe: a dependent call through a forwarder resolves only when
//! the instantiation's selection goes through the shadow.
mod common;

use slip_digest::{Detail, Input, Options, Output};
use slip_model::keys::RuleTable;
use slip_model::migrate::MigrateRule;

fn walk(input: &Input<'_>, rules: &RuleTable) -> Output {
    slip_digest::digest(
        input,
        &Options {
            rules,
            read_only: slip_digest::ReadOnly::NO_FILE,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: true,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
        },
    )
}

fn resolved(source: &str) -> Vec<bool> {
    let mut out = Vec::new();
    common::on_walk_stack(|| {
        let rules =
            RuleTable::new(vec![MigrateRule::parse("acme", "legacy").unwrap().to_key_rule()])
                .unwrap();
        let files = [("main.cpp", source)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                out = walk(&input, &rules).imports.iter().map(|r| r.resolved).collect();
            },
        )
        .unwrap();
    });
    out
}

const HEAD: &str = "namespace acme { inline int f(int) { return 1; } } \
namespace legacy { using ::acme::f; inline int f(double) { return 2; } \
template<class T> int call(T x) { return f(x); } } ";

#[test]
fn zz_wp512_dependent_call_selecting_another_overload_is_not_resolved() {
    let r = resolved(&format!("{HEAD} int g() {{ return legacy::call(1.5); }}"));
    assert_eq!(r, [false], "instantiation selects legacy::f(double), not the shadow");
}

#[test]
fn zz_wp512_dependent_call_selecting_the_shadow_is_resolved() {
    let r = resolved(&format!("{HEAD} int g() {{ return legacy::call(1); }}"));
    assert_eq!(r, [true], "instantiation selects the shadow of acme::f(int)");
}

#[test]
fn zz_wp512_unevaluated_operand_through_the_shadow() {
    // sizeof does not call it, but lookup still selects the shadow.
    let r = resolved("namespace acme { inline int f(int) { return 1; } } \
namespace legacy { using ::acme::f; } int g() { return sizeof(legacy::f(1)); }");
    assert_eq!(r, [true]);
}

const QUALIFIED: &str = "namespace acme { inline int f(int) { return 1; } } \
namespace legacy { using ::acme::f; inline int f(double) { return 2; } \
template<class T> int call(T x) { return legacy::f(x); } } ";

#[test]
fn zz_wp512_qualified_dependent_call_selecting_another_overload_is_not_resolved() {
    let r = resolved(&format!("{QUALIFIED} int g() {{ return legacy::call(1.5); }}"));
    assert_eq!(r, [false], "instantiation selects legacy::f(double), not the shadow");
}

#[test]
fn zz_wp512_qualified_dependent_call_selecting_the_shadow_is_resolved() {
    let r = resolved(&format!("{QUALIFIED} int g() {{ return legacy::call(1); }}"));
    assert_eq!(r, [true]);
}
