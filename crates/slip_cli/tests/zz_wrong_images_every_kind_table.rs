//! Review probe: `wrong_images_suites_invariant_under_non_matching_rule`
//! (verify_wrong_images.rs) under the other non-matching tables of
//! `slip_digest/tests/inert.rs`: one namespace rule, a rule of every kind,
//! and a rule of every kind under every parent the translation unit
//! declares (names no source declares). Every parseable TU of the
//! wrong-image and right-image suites must digest as under the empty table.

use std::path::{Path, PathBuf};

use slip_digest::{Detail, Options, ReadOnly};
use slip_kiln::ParseOptions;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("wrong-images")
}

fn observers(dir: &Path) -> Vec<(String, Vec<String>)> {
    if let Ok(text) = std::fs::read_to_string(dir.join("observers")) {
        return text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| {
                let mut words = l.split_whitespace().map(str::to_owned);
                let tu = words.next().expect("a non-empty line");
                (tu, words.collect())
            })
            .collect();
    }
    let mut tus: Vec<(String, Vec<String>)> = std::fs::read_dir(dir.join("pre"))
        .expect("pre/")
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| Path::new(n).extension().is_some_and(|e| e == "cpp"))
        .map(|n| (n, Vec::new()))
        .collect();
    tus.sort();
    tus
}

fn id(s: &str) -> Name {
    Name::Identifier(format!("zz_absent_{s}").into_bytes())
}
const ABSENT_DISC: Digest = Digest([0x5a; 32]);
fn rule(parent: Parent, kind: KeyKind, name: Name, disc: Option<Digest>, to: &str) -> Rule {
    Rule { parent, kind, name, disc, to_parent: parent, to_name: id(to) }
}
fn absent_class() -> Parent {
    Parent::Unit(
        Key { kind: KeyKind::Class, parent: Parent::Root, name: id("class"), disc: None }.id(),
    )
}
fn namespace_table() -> RuleTable {
    RuleTable::new(vec![rule(Parent::Root, KeyKind::Namespace, id("ns"), None, "ns_old")])
        .expect("a table")
}
fn every_kind_table() -> RuleTable {
    RuleTable::new(vec![
        rule(Parent::Root, KeyKind::Namespace, id("ns"), None, "ns_old"),
        rule(Parent::Root, KeyKind::Class, id("class"), None, "class_old"),
        rule(Parent::Root, KeyKind::Function, id("fn"), Some(ABSENT_DISC), "fn_old"),
        rule(
            absent_class(),
            KeyKind::Function,
            Name::Identifier(b"f".to_vec()),
            Some(ABSENT_DISC),
            "f_old",
        ),
        rule(Parent::Root, KeyKind::Variable, id("var"), None, "var_old"),
    ])
    .expect("a table")
}
fn declared_parent_table(base: &slip_digest::Output) -> RuleTable {
    let mut parents: Vec<Digest> =
        base.digests.groups.iter().flat_map(|g| g.units.iter().flatten()).map(|u| u.key).collect();
    parents.sort();
    parents.dedup();
    let mut rules = Vec::new();
    for p in parents {
        let p = Parent::Unit(p);
        rules.push(rule(p, KeyKind::Namespace, id("ns"), None, "ns_old"));
        rules.push(rule(p, KeyKind::Class, id("class"), None, "class_old"));
        rules.push(rule(p, KeyKind::Function, id("fn"), None, "fn_old"));
        rules.push(rule(p, KeyKind::Variable, id("var"), None, "var_old"));
    }
    RuleTable::new(rules).expect("a table")
}

fn check_tu(
    side_dir_real: &Path,
    tu: &str,
    cxx: &str,
    std_: &str,
    flags: &[String],
) -> Option<Vec<String>> {
    let main_path = side_dir_real.join(tu);
    if !main_path.is_file() {
        return None;
    }
    let mut argv = vec![
        cxx.as_bytes().to_vec(),
        format!("-std={std_}").into_bytes(),
        b"-I.".to_vec(),
        b"-Idep".to_vec(),
    ];
    for f in flags {
        argv.push(f.as_bytes().to_vec());
    }
    argv.push(b"-c".to_vec());
    argv.push(tu.as_bytes().to_vec());
    let command = Command {
        directory: side_dir_real.as_os_str().as_encoded_bytes().to_vec(),
        argv,
        env: Vec::new(),
    };
    let observer = Observer {
        id: command.observer_id(),
        command,
        language: Language::Cxx,
        main: FileRef {
            path: main_path.as_os_str().as_encoded_bytes().to_vec(),
            size: 0,
            content: Digest([0; 32]),
        },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let mut parse_opts = ParseOptions::default();
    parse_opts.pp_record = true;
    parse_opts.lookups = true;
    match slip_kiln::parse_observer_with(&observer, Phase::Verify, 0, parse_opts, |unit| {
        if unit.errors() != 0 {
            return None;
        }
        let identity = |p: &[u8]| p.to_vec();
        let opts = |rules, read_only, rule_use| Options {
            rules,
            read_only,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use,
            reach_net: false,
            owned_lists: false,
        };
        let empty = RuleTable::empty();
        let base =
            slip_digest::map::digest_unit(unit, &opts(&empty, ReadOnly::NO_FILE, false), &identity)
                .expect("digest empty");
        let tables = [
            ("namespace", namespace_table()),
            ("every_kind", every_kind_table()),
            ("declared_parent", declared_parent_table(&base)),
        ];
        let mut diffs = Vec::new();
        for (t, table) in &tables {
            for (ro_label, ro) in [("owned", ReadOnly::NO_FILE), ("ro", ReadOnly::EVERY_FILE)] {
                let got = slip_digest::map::digest_unit(unit, &opts(table, ro, true), &identity)
                    .expect("digest ruled");
                if base.digests != got.digests
                    || base.names != got.names
                    || base.causes != got.causes
                    || !got.rule_use.is_empty()
                {
                    diffs.push(format!(
                        "{t}/{ro_label}: digests_eq={} names_eq={} causes_eq={} rule_use={}",
                        base.digests == got.digests,
                        base.names == got.names,
                        base.causes == got.causes,
                        got.rule_use.len()
                    ));
                }
            }
        }
        Some(diffs)
    }) {
        Ok((_, res)) => res.flatten(),
        Err(e) => {
            assert!(!e.contains("panicked"), "{tu}: callback panicked: {e}");
            None
        }
    }
}

#[test]
fn zz_wrong_images_invariant_under_every_kind_tables() {
    let root = fixtures();
    let mut probe_dirs = Vec::new();
    for unit_entry in std::fs::read_dir(&root).expect("wrong-images root") {
        let unit_path = unit_entry.expect("unit dir").path();
        if !unit_path.is_dir() {
            continue;
        }
        for probe_entry in std::fs::read_dir(&unit_path).expect("unit dir entries") {
            let probe_path = probe_entry.expect("probe dir").path();
            if probe_path.join("pre").is_dir() {
                probe_dirs.push(probe_path);
            }
        }
    }
    probe_dirs.sort();
    let mut checked = 0usize;
    let mut failures = Vec::new();
    for dir in &probe_dirs {
        let std_ = std::fs::read_to_string(dir.join("std"))
            .map_or("c++20".to_owned(), |s| s.trim().to_owned());
        let cxx = std::fs::read_to_string(dir.join("compiler"))
            .map_or("clang++".to_owned(), |s| s.trim().to_owned());
        for side_name in ["pre", "post"] {
            let side_dir = dir.join(side_name);
            if !side_dir.is_dir() {
                continue;
            }
            let Ok(side_dir_real) = slip_spelling::real_path(&side_dir) else { continue };
            for (tu, flags) in &observers(dir) {
                let Some(diffs) = check_tu(&side_dir_real, tu, &cxx, &std_, flags) else {
                    continue;
                };
                checked += 1;
                if !diffs.is_empty() {
                    let rel = dir.strip_prefix(&root).unwrap_or(dir);
                    failures.push(format!(
                        "{}/{side_name}/{tu}: {}",
                        rel.display(),
                        diffs.join("; ")
                    ));
                }
            }
        }
    }
    eprintln!("checked {checked} TUs, {} differ", failures.len());
    assert!(checked >= 400, "checked {checked}");
    assert!(
        failures.is_empty(),
        "{} of {checked} differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
