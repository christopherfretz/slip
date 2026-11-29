//! Reviewer probe (WP-172 FR1 re-check), not for commit: neon's
//! hidden-friend `existing` scenario, digests compared with the pre-image.
mod common;
use slip_digest::{Detail, Input, Options, ReadOnly};
use slip_model::Digest;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};

#[test]
fn zz_neon_scenario() {
    let snippet = slip_kiln::snippet::Snippet {
        files: &[(
            "main.cpp",
            "namespace acme {\n\
             template <class T> struct S { friend void hf(S) {} };\n\
             S<int> si;\n\
             void use() { hf(si); }\n\
             }\n",
        )],
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None };
    slip_kiln::snippet::parse_with(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0);
        let paths: Vec<Vec<u8>> = p.sm.file_ids()
            .map(|f| p.path(f).map(|s: &str| format!("/case/{s}").into_bytes()).unwrap_or_default())
            .collect();
        let (ast, sm) = (p.ast, p.sm);
        common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| paths.get(f.index()).cloned().unwrap_or_default();
            let input = Input { ast, sm, subject_path: &path };
            let run = |rules: &RuleTable, existing: &[Digest]| {
                slip_digest::digest(&input, &Options {
                    rules, read_only: ReadOnly::NO_FILE, existing, existing_local: &[],
                    detail: Detail::All, names: true, rule_use: true,
                    owned_lists: false, // ZZ_HEAD
                })
            };
            let pre = run(&RuleTable::empty(), &[]);
            let key = |want: &str| pre.names.iter().find(|(_, n)| n == want).unwrap_or_else(|| panic!("{want}")).0;
            let (acme, s, si, us, hf) = (key("acme"), key("acme::S"), key("acme::si"), key("acme::use()"), key("acme::hf(acme::S<int>)"));
            let rules = RuleTable::new(vec![Rule { parent: Parent::Root, kind: KeyKind::Namespace,
                name: Name::Identifier(b"acme".to_vec()), disc: None, to_parent: Parent::Root,
                to_name: Name::Identifier(b"legacy".to_vec()) }]).unwrap();
            for (label, mut ex) in [
                ("whole acme", vec![acme]),
                ("S si use", vec![s, si, us]),
                ("S si use hf", vec![s, si, us, hf]),
            ] {
                ex.sort();
                let post = run(&rules, &ex);
                let hf_idx = ex.binary_search(&hf).ok().map(|i| i as u64);
                let ind: Vec<_> = post.causes.iter().map(|(k, c)| format!("{} {c:?}", pre.names.iter().chain(post.names.iter()).find(|(x, _)| x == k).map_or("?", |(_, n)| n.as_str()))).collect();
                eprintln!("ZZ {label}: tu_equal={} used={:?} hf_idx={hf_idx:?} hf_used={} causes={ind:?}",
                    post.digests.tu == pre.digests.tu, post.existing_use.existing,
                    hf_idx.is_some_and(|i| post.existing_use.existing.contains(&i)));
            }
        });
    }).unwrap();
}
