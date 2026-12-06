//! Review of WP-313: Kiln records behind the NTTP-type wrong image (p11) and
//! the multi-hop delegation completeness probe.

use slip_digest::{Detail, Input, Options, ReadOnly, digest};
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::written_refs::{SpecUnkeyedKind, SubstKind};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::keys::RuleTable;

const P11_PRE: &str = "struct Base0 {};\ntemplate <class T> T mk();\n\
namespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\n\
namespace n2 { struct C : Base0 {}; int f(Base0); }\n\
template <class T, decltype(f(mk<T>())) N> struct NT { static constexpr int n = sizeof(N); };\n\
NT<n1::A, 0> a; NT<n1::D, 0> d; NT<n2::C, 0> c;\n";

fn census(src: &str) -> String {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let ast: &Ast = p.ast;
        let refs = &ast.written_refs;
        let mut out = String::new();
        for kind in SpecUnkeyedKind::ALL {
            let n = refs.specs().filter(|(_, row)| row.was_unkeyed(kind)).count();
            out.push_str(&format!("unkeyed.{} {n}\n", kind.spelling()));
        }
        for kind in SubstKind::ALL {
            let n = refs.subst_keys().filter(|(_, k)| k.kind == kind).count();
            out.push_str(&format!("keys.{} {n}\n", kind.spelling()));
        }
        let path = |f| p.sm.file_name(f).as_bytes().to_vec();
        let input = Input { ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let rules = RuleTable::empty();
        let opts = Options {
            rules: &rules,
            read_only: ReadOnly::new(&|_| false),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            owned_lists: false,
        };
        let o = digest(&input, &opts);
        out.push_str(&format!("causes {:?}\n", o.causes));
        for c in &o.counters {
            if c.name.starts_with("digest.substitution") {
                out.push_str(&format!("{} {}\n", c.name, c.value));
            }
        }
        out
    })
    .expect("parsed")
}

#[test]
fn zz313_p11_records() {
    println!("ZZ313-P11\n{}", census(P11_PRE));
}

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::written_refs::{SubstAccountCommit, SubstDelegation, SubstOutcome};

const CHAIN: &str = "template<int N> struct Box {};\n\
    template<class T> using R = Box<sizeof(T)>;\n\
    template<class T> using Mid = Box<sizeof(T)>;\n\
    template<class T> using Outer = Box<sizeof(T)>;\n\
    template<class T> using Missing = Box<sizeof(typename T::Y)>;\n\
    R<int> r;";

fn name_of(ast: &Ast, d: DeclId) -> String {
    match ast.names.view(ast.decls.get(d).name()) {
        DeclNameView::Identifier(s) => ast.symbols().as_str(s).to_owned(),
        _ => String::new(),
    }
}

/// Outer -> Mid -> last; `last` is "Missing" (no key, nontrivial) or "R" (complete key).
fn chain(last: &str) -> String {
    let files = [("main.cpp", CHAIN)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let bytes = slip_kiln::kiln::snap::to_bytes(p.ast);
        let mut ast: Ast = slip_kiln::kiln::snap::from_bytes(&bytes).expect("decode AST");
        ast.written_refs = p.ast.written_refs.clone();
        let alias = |ast: &Ast, n: &str| {
            ast.decls
                .ids()
                .filter(|&d| ast.decls.get(d).kind() == DeclKind::TypeAliasTemplate)
                .find(|&d| name_of(ast, d) == n)
                .expect("alias")
        };
        let (rid, rkey) = {
            let v: Vec<_> = ast.written_refs.subst_keys().map(|(i, k)| (i, *k)).collect();
            assert_eq!(v.len(), 1, "one R key");
            v[0]
        };
        let args = rkey.args;
        let root = ast.written_refs.subst_root(rid).to_vec();
        let last_t = if last == "R" { rkey.template } else { alias(&ast, last) };
        let last_edge = SubstDelegation { kind: SubstKind::Alias, template: last_t, args, extra: 0 };
        let mid_t = alias(&ast, "Mid");
        let outer_t = alias(&ast, "Outer");
        let ast_ro = &ast;
        let trivial = ast_ro.written_refs.is_delegation_trivial(ast_ro, last_edge);
        let has_key = ast_ro.written_refs.subst_delegation_key(last_edge).is_some();
        let mid_edge = SubstDelegation { kind: SubstKind::Alias, template: mid_t, args, extra: 0 };
        let refs = &mut ast.written_refs;
        let edges1 = [last_edge];
        refs.commit_subst_with_account(
            SubstKind::Alias, SubstOutcome::Substituted, mid_t, args, 0, &[], &root,
            SubstAccountCommit { unaccounted: 0, delegations: &edges1, ..SubstAccountCommit::default() },
        )
        .expect("Mid key");
        let edges2 = [mid_edge];
        refs.commit_subst_with_account(
            SubstKind::Alias, SubstOutcome::Substituted, outer_t, args, 0, &[], &root,
            SubstAccountCommit { unaccounted: 0, delegations: &edges2, ..SubstAccountCommit::default() },
        )
        .expect("Outer key");
        let path = |f| p.sm.file_name(f).as_bytes().to_vec();
        let input = Input { ast: &ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let rules = RuleTable::empty();
        let opts = Options {
            rules: &rules,
            read_only: ReadOnly::new(&|_| false),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            owned_lists: false,
        };
        let o = digest(&input, &opts);
        let mut out = format!("last={last} trivial={trivial} has_key={has_key}\n");
        let names: std::collections::HashMap<_, _> = o.names.iter().cloned().collect();
        for g in o.digests.groups.iter() {
            let _ = g;
        }
        out.push_str(&format!("causes {:?}\n", o.causes));
        let _ = names;
        for c in &o.counters {
            if c.name.starts_with("digest.substitution") {
                out.push_str(&format!("{} {}\n", c.name, c.value));
            }
        }
        out
    })
    .expect("parsed")
}

#[test]
fn zz313_multi_hop_delegation() {
    println!("ZZ313-CHAIN\n{}\n{}", chain("Missing"), chain("R"));
}

use slip_kiln::kiln::ast::written_refs::{DeductionExtra, DeductionStep, FailReason, SubstFail};

/// Inject a `Failed` Alias key, and separately a `Rejected` Deduction key.
fn injected(which: &str) -> String {
    let files = [("main.cpp", CHAIN)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let bytes = slip_kiln::kiln::snap::to_bytes(p.ast);
        let mut ast: Ast = slip_kiln::kiln::snap::from_bytes(&bytes).expect("decode AST");
        ast.written_refs = p.ast.written_refs.clone();
        let mid_t = ast
            .decls
            .ids()
            .filter(|&d| ast.decls.get(d).kind() == DeclKind::TypeAliasTemplate)
            .find(|&d| name_of(&ast, d) == "Mid")
            .expect("Mid");
        let (rid, rkey) = ast.written_refs.subst_keys().map(|(i, k)| (i, *k)).next().unwrap();
        let root = ast.written_refs.subst_root(rid).to_vec();
        let refs = &mut ast.written_refs;
        match which {
            "failed" => {
                refs.commit_subst_with_account(
                    SubstKind::Alias, SubstOutcome::Failed, mid_t, rkey.args, 0, &[], &root,
                    SubstAccountCommit {
                        unaccounted: 0,
                        failure: Some(SubstFail { entry: None, child: SubstFail::NO_CHILD, reason: FailReason::MISMATCH }),
                        ..SubstAccountCommit::default()
                    },
                )
                .expect("failed key");
            }
            _ => {
                let extra = DeductionExtra::new(DeductionStep::Post, 0, 0).encode();
                refs.commit_subst_with_account(
                    SubstKind::Deduction, SubstOutcome::Rejected, mid_t, rkey.args, extra, &[], &[],
                    SubstAccountCommit { unaccounted: 0, ..SubstAccountCommit::default() },
                )
                .expect("deduction key");
            }
        }
        let path = |f| p.sm.file_name(f).as_bytes().to_vec();
        let input = Input { ast: &ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let rules = RuleTable::empty();
        let opts = Options {
            rules: &rules,
            read_only: ReadOnly::new(&|_| false),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            owned_lists: false,
        };
        let o = digest(&input, &opts);
        format!("{which}: causes {:?}\n", o.causes)
    })
    .expect("parsed")
}

#[test]
fn zz313_new_variants_fail_closed() {
    let f = injected("failed");
    let d = injected("deduction");
    println!("ZZ313-VARIANTS\n{f}{d}");
    assert!(f.contains("substitution/outcome"), "{f}");
    assert!(d.contains("substitution/kind"), "{d}");
}
