//! WP-208 re-check d, SF-D2: the `in_type` fix (`98b1bdc73`) pinned at the
//! public API. A consteval block whose content reaches a specialisation on its
//! own closure (`S<decltype([] {})>`) must not leak the block's `local.in_type`
//! state into the type digest: on main every unit got the spurious cause
//! `Unsupported("local/lambda-in-type")`; every unit must be determinate.

mod common;

use std::collections::BTreeMap;

use slip_digest::{Cause, Detail, Input, Options, ReadOnly};
use slip_model::Digest;
use slip_model::keys::RuleTable;

fn units(files: Vec<(String, String)>, std: &'static str) -> Vec<String> {
    common::on_walk_stack(move || {
        let refs: Vec<(&str, &str)> = files.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let snippet =
            slip_kiln::snippet::Snippet { files: &refs, main: "main.cpp", include: &[""], std };
        let mut lines = Vec::new();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "parse errors:\n{}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let rules = RuleTable::empty();
                let opts = Options {
                    rules: &rules,
                    read_only: ReadOnly::NO_FILE,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names: true,
                    rule_use: false,
                    owned_lists: false,
                    symbols: false,
                    reach_net: false,
                    tokens: &[],
                };
                let out = slip_digest::digest(&input, &opts);
                let causes: BTreeMap<Digest, Cause> = out.causes.iter().copied().collect();
                let name_map: BTreeMap<Digest, &str> =
                    out.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
                for g in &out.digests.groups {
                    for u in g.units.iter().flatten() {
                        let nm = name_map.get(&u.key).copied().unwrap_or("?");
                        if nm.starts_with("<order>") {
                            continue;
                        }
                        lines.push(format!("{nm} {:?} {:?}", u.digest, causes.get(&u.key)));
                    }
                }
            },
        )
        .expect("parses");
        lines.sort();
        lines
    })
}

#[test]
fn block_specialisation_on_its_closure_is_determinate() {
    let srcs = [
        "template <class T> struct S { T t; };\nconsteval { S<decltype([] {})> s; (void)s; }\n",
        "template <class T> struct S { T* t; static constexpr int v = 0; };\nconsteval { (void)S<decltype([] {})>::v; }\n",
    ];
    for (i, s) in srcs.iter().enumerate() {
        let lines = units(vec![("main.cpp".to_owned(), (*s).to_owned())], "c++26");
        assert!(!lines.is_empty(), "source {i}: no units");
        let caused: Vec<&String> = lines.iter().filter(|l| l.contains("Some(")).collect();
        assert!(caused.is_empty(), "source {i}: units with a cause:\n{caused:#?}");
    }
}
