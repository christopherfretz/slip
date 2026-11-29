//! WP-208 review (untracked, `zz_`): a clean key re-walked deep (memo
//! miss, then abort) must leave rule use as it was.

mod common;

use std::fmt::Write as _;

use slip_digest::{Detail, Input, Options, ReadOnly};
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};

fn rule_use_of(src: &str, rules: &RuleTable) -> String {
    let src = src.to_owned();
    let rules = rules.clone();
    common::on_walk_stack(move || {
        let files = [("main.cpp", src.as_str())];
        let snippet = slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            let opts = Options {
                rules: &rules,
                read_only: ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                detail: Detail::All,
                names: true,
                rule_use: true,
                owned_lists: false,
            };
            let d = slip_digest::digest(&input, &opts);
            let deep = d.causes.iter().filter(|(_, c)| format!("{c:?}").contains("walk/depth")).count();
            format!("{:?} deep={deep}", d.rule_use)
        })
        .expect("parses")
    })
}

fn ns_rule(from: &str, to: &str) -> Rule {
    Rule {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(to.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(from.as_bytes().to_vec()),
    }
}

#[test]
fn zz_rewalk_keeps_rule_use() {
    let rules = RuleTable::new(vec![ns_rule("legacy", "acme")]).unwrap();
    let base = "template <class T> struct W {};\nnamespace acme { struct S {}; void a(S); template <class T> struct U {}; }\n";
    let mut fails = Vec::new();
    for k in 60..=68 {
        let mut t = String::from("acme::S");
        for _ in 0..k {
            t = format!("W<{t}>");
        }
        let mut with = base.to_owned();
        writeln!(with, "void deep_use({t});").unwrap();
        let mut without = base.to_owned();
        writeln!(without, "void deep_use(int);").unwrap();
        let a = rule_use_of(&with, &rules);
        let b = rule_use_of(&without, &rules);
        eprintln!("ZZACC k={k}: with {a} | without {b}");
        if a.split(" deep=").next() != b.split(" deep=").next() {
            fails.push(k);
        }
    }
    assert!(fails.is_empty(), "rule use differs at k = {fails:?}");
}
