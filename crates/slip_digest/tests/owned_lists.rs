//! Fixtures for WP-172 item 5 (`tests/owned_lists/<case>/`) and Probe P3
//! (`tests/rules/existing/`).
//!
//! Each directory under `tests/owned_lists/` contains C++ source files
//! (`main.cpp` and any headers), an optional `owned.txt` (default: `/case`
//! owned), and `expect.txt`.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use common::Side;
use slip_digest::{Detail, Input, Options, Output, ReadOnly, ReadOnlyFiles};
use slip_model::Digest;
use slip_model::keys::{Name, Parent, RuleTable};
use slip_model::owned_lists::{OwnedList, Space, decode, encode};
use slip_model::transform::Ownership;

const ROOT: &str = "/case";

fn fixture_dirs(root: &str) -> Vec<PathBuf> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(root);
    let mut dirs = Vec::new();
    for entry in std::fs::read_dir(&base).unwrap_or_else(|e| panic!("{}: {e}", base.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() && path.join("main.cpp").exists() {
            dirs.push(path);
        }
    }
    dirs.sort();
    dirs
}

fn read_ownership(dir: &Path) -> Ownership {
    let path = dir.join("owned.txt");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ownership {
            owned: vec![ROOT.as_bytes().to_vec()],
            readonly: Vec::new(),
            rebuilt: Vec::new(),
        };
    };
    let mut owned = Vec::new();
    let mut readonly = Vec::new();
    let mut rebuilt = Vec::new();
    for line in text.lines() {
        let l = line.split('#').next().unwrap_or("").trim();
        if l.is_empty() {
            continue;
        }
        let Some((kw, rest)) = l.split_once(' ') else {
            panic!("{}: bad line `{l}`", path.display());
        };
        let rest = rest.trim();
        let full = if rest.starts_with('/') {
            rest.as_bytes().to_vec()
        } else {
            format!("{ROOT}/{rest}").into_bytes()
        };
        match kw {
            "owned" => owned.push(full),
            "readonly" => readonly.push(full),
            "rebuilt" => rebuilt.push(full),
            other => panic!("{}: unknown keyword `{other}`", path.display()),
        }
    }
    owned.sort();
    owned.dedup();
    readonly.sort();
    readonly.dedup();
    rebuilt.sort();
    rebuilt.dedup();
    Ownership { owned, readonly, rebuilt }
}

fn collect_files(base: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
    let mut entries: Vec<PathBuf> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_files(base, &p, out);
        } else {
            let rel = p.strip_prefix(base).unwrap().to_str().unwrap().to_owned();
            if matches!(rel.as_str(), "owned.txt" | "expect.txt") {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            out.push((rel, text));
        }
    }
}

fn format_space_name(space: &Space, by_id: &BTreeMap<Digest, &Space>) -> String {
    let own = match &space.space.name {
        Name::Identifier(b) => String::from_utf8_lossy(b).into_owned(),
        Name::Anonymous => "(anonymous)".to_owned(),
        other => format!("{other:?}"),
    };
    match space.space.parent {
        Parent::Root => own,
        Parent::Unit(p) => {
            let parent = by_id.get(&p).expect("closed under parents");
            format!("{}::{own}", format_space_name(parent, by_id))
        }
        other => format!("{other:?}::{own}"),
    }
}

fn format_lists(lists: &[OwnedList], unkeyed: u64) -> String {
    let mut lines = Vec::new();
    for list in lists {
        let file = String::from_utf8_lossy(&list.file);
        lines.push(format!("file {file}"));
        let by_id: BTreeMap<Digest, &Space> =
            list.spaces.iter().map(|s| (s.space.id(), s)).collect();
        let mut spaces: Vec<(String, &Space)> =
            list.spaces.iter().map(|s| (format_space_name(s, &by_id), s)).collect();
        spaces.sort_by(|(a, _), (b, _)| a.cmp(b));
        for (sname, sp) in spaces {
            let state = if sp.opened { "opened" } else { "closed" };
            lines.push(format!("  space {sname} {state}"));
            let mut wide: Vec<_> = sp.wide.iter().collect();
            wide.sort_by(|a, b| (&a.name, a.line, a.column).cmp(&(&b.name, b.line, b.column)));
            for e in wide {
                lines.push(format!("    wide {} {}:{}", e.name, e.line, e.column));
            }
            let mut local: Vec<_> = sp.local.iter().collect();
            local.sort_by(|a, b| (&a.name, a.line, a.column).cmp(&(&b.name, b.line, b.column)));
            for e in local {
                lines.push(format!("    local {} {}:{}", e.name, e.line, e.column));
            }
        }
    }
    if unkeyed > 0 {
        lines.push(format!("unkeyed {unkeyed}"));
    }
    if lines.is_empty() { String::new() } else { format!("{}\n", lines.join("\n")) }
}

#[allow(clippy::too_many_lines, reason = "runs and compares plain and owned-lists walks")]
fn run_case(dir: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    collect_files(dir, dir, &mut files);
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let ownership = read_ownership(dir);
    let snippet = slip_kiln::snippet::Snippet {
        files: &refs,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
    let (out_with, out_without, out_every) =
        slip_kiln::snippet::parse_with(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "{}: parse errors:\n{}", dir.display(), p.diagnostics);
            let paths: Vec<Vec<u8>> = p
                .sm
                .file_ids()
                .map(|f| {
                    p.path(f).map(|s: &str| format!("{ROOT}/{s}").into_bytes()).unwrap_or_default()
                })
                .collect();
            let (ast, sm, inclusions) = (p.ast, p.sm, p.inclusions());
            common::on_walk_stack(|| {
                let path = |f: slip_kiln::kiln::source::FileId| {
                    paths.get(f.index()).cloned().unwrap_or_default()
                };
                let input = Input { ast, sm, subject_path: &path, inclusions: Some(inclusions) };
                let ro_files = ReadOnlyFiles::new(Some(&ownership), sm, &path);
                let rules = RuleTable::empty();
                let with = slip_digest::digest(
                    &input,
                    &Options {
                        rules: &rules,
                        read_only: ReadOnly::files(&ro_files),
                        existing: &[],
                        existing_local: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: false,
                        reach_net: false,
                        owned_lists: true,
                    },
                );
                let without = slip_digest::digest(
                    &input,
                    &Options {
                        rules: &rules,
                        read_only: ReadOnly::files(&ro_files),
                        existing: &[],
                        existing_local: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: false,
                        reach_net: false,
                        owned_lists: false,
                    },
                );
                let every = slip_digest::digest(
                    &input,
                    &Options {
                        rules: &rules,
                        read_only: ReadOnly::EVERY_FILE,
                        existing: &[],
                        existing_local: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: false,
                        reach_net: false,
                        owned_lists: false,
                    },
                );
                (with, without, every)
            })
        })
        .map_err(|e| format!("{}: {e}", dir.display()))?;

    // Probe P1 & inertness on every owned_lists fixture.
    if out_without != out_every {
        return Err(format!("{}: P1 violated (ReadOnly::files != EVERY_FILE)", dir.display()));
    }
    let stripped = Output {
        owned_lists: Vec::new(),
        owned_unkeyed: 0,
        owned_causes: Vec::new(),
        ..out_with.clone()
    };
    if stripped != out_without {
        return Err(format!("{}: inertness violated (owned_lists changed Output)", dir.display()));
    }
    if out_with.owned_lists_incomplete() {
        return Err(format!(
            "{}: owned_lists unexpectedly incomplete: unkeyed={}, causes={:?}",
            dir.display(),
            out_with.owned_unkeyed,
            out_with.owned_causes
        ));
    }

    check_roundtrip(dir, &out_with.owned_lists)?;

    let got = format_lists(&out_with.owned_lists, out_with.owned_unkeyed);
    let expect_path = dir.join("expect.txt");
    if std::env::var_os("SLIP_BLESS").is_some() {
        std::fs::write(&expect_path, &got).unwrap();
        return Ok(());
    }
    let want = std::fs::read_to_string(&expect_path)
        .map_err(|e| format!("{}: {e}", expect_path.display()))?;
    if got != want {
        return Err(format!("{}: mismatch\n--- got ---\n{got}--- want ---\n{want}", dir.display()));
    }
    Ok(())
}

fn check_roundtrip(dir: &Path, lists: &[OwnedList]) -> Result<(), String> {
    for list in lists {
        list.validate().map_err(|e| format!("{}: invalid list: {e}", dir.display()))?;
        let bin = encode(list);
        let back = decode(&bin).map_err(|e| format!("{}: binary decode: {e}", dir.display()))?;
        if back != *list {
            return Err(format!("{}: binary round-trip mismatch", dir.display()));
        }
        let json = list.to_json();
        let jback = OwnedList::from_json(&json)
            .map_err(|e| format!("{}: json decode: {e}", dir.display()))?;
        if jback != *list {
            return Err(format!("{}: json round-trip mismatch", dir.display()));
        }
    }
    Ok(())
}

#[test]
fn wp172_owned_lists_fixtures() {
    let dirs = fixture_dirs("owned_lists");
    assert!(!dirs.is_empty(), "no owned_lists fixtures found");
    let mut failures = Vec::new();
    for dir in &dirs {
        if let Err(e) = run_case(dir) {
            failures.push(e);
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} owned_lists fixtures failed:\n\n{}",
        failures.len(),
        dirs.len(),
        failures.join("\n\n")
    );
}

/// Entries of `tests/rules/existing/` that no owned list carries, on
/// purpose: instantiated hidden friends, which the lists leave out and
/// `existing_res` decides by their class template (WP-172 S1), listed to
/// show that such an entry changes nothing
/// (`rules.rs::wp172_instantiated_friend_entries_unused`).
const P3_UNLISTED: &[(&str, &str)] = &[
    (
        "rules/existing/hidden-friend-of-existing-template-instances-listed",
        "acme::hf(acme::S<int>)",
    ),
    (
        "rules/existing/hidden-friend-of-existing-template-instances-listed",
        "acme::operator==(acme::S<int>, acme::S<int>)",
    ),
];

/// WP-172 Probe P3: in `tests/rules/existing/`, for every fixture whose
/// `existing.txt` names pre-image entities, the key the pre-image walk
/// memoised (and placed into its owned lists / digests) equals the key
/// `existing.txt` resolves to.
#[allow(clippy::too_many_lines, reason = "Probe P3 sweeps every existing fixture end-to-end")]
#[test]
fn probe_p3_existing_fixtures_pre_image_keys_match() {
    let dirs: Vec<PathBuf> = common::dirs("rules")
        .into_iter()
        .filter(|d| common::rel(d).starts_with("rules/existing/"))
        .collect();
    assert!(!dirs.is_empty(), "no rules/existing fixtures found");
    let mut checked_fixtures = 0usize;
    let mut checked_entries = 0usize;
    let mut failures = Vec::new();

    for dir in &dirs {
        let existing_path = dir.join("existing.txt");
        let Ok(text) = std::fs::read_to_string(&existing_path) else {
            continue;
        };
        let rel = common::rel(dir);
        let pre_lines: Vec<String> = text
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim())
            .filter(|l| !l.is_empty() && !l.starts_with("post "))
            .filter(|l| !P3_UNLISTED.contains(&(rel.as_str(), *l)))
            .map(str::to_owned)
            .collect();
        if pre_lines.is_empty() {
            continue;
        }
        checked_fixtures += 1;

        let res = common::with_side(dir, Side::A, |input| -> Result<usize, String> {
            let empty = RuleTable::empty();
            let pre_recs =
                slip_digest::records::records(input, &empty, ReadOnly::EVERY_FILE, &[], &[])?;
            // Walk the pre-image under empty rules with `owned_lists: true`
            // and `ReadOnly::NO_FILE` (every file owned) so every entity in a
            // namespace whose key was memoised in `Walk::keys` lands in
            // `output.owned_lists` with that exact memoised key.
            let out = slip_digest::digest(
                input,
                &Options {
                    rules: &empty,
                    read_only: ReadOnly::NO_FILE,
                    existing: &[],
                    existing_local: &[],
                    detail: Detail::All,
                    names: false,
                    rule_use: false,
                    reach_net: false,
                    owned_lists: true,
                },
            );
            let mut space_keys = BTreeSet::new();
            let mut wide_keys = BTreeSet::new();
            let mut local_pairs = BTreeSet::new();
            for list in &out.owned_lists {
                for sp in &list.spaces {
                    space_keys.insert(sp.space.id());
                    for e in &sp.wide {
                        wide_keys.insert(e.key);
                    }
                    for e in &sp.local {
                        local_pairs.insert((e.key, list.file.clone()));
                    }
                }
            }
            let unit_keys: BTreeSet<Digest> = out
                .digests
                .groups
                .iter()
                .flat_map(|g| g.units.iter().flatten())
                .map(|u| u.key)
                .collect();

            let resolve = |name: &str| -> Result<(Digest, slip_model::keys::KeyKind), String> {
                let matches: Vec<_> = pre_recs.iter().filter(|r| r.name == name).collect();
                let ids: BTreeSet<_> = matches.iter().map(|r| r.id).collect();
                match ids.len() {
                    1 => Ok((matches[0].id, matches[0].kind)),
                    0 => Err(format!("`{name}` names no pre-image record")),
                    n => Err(format!("`{name}` names {n} pre-image keys")),
                }
            };

            let mut count = 0usize;
            for line in &pre_lines {
                if let Some((name, file)) = line.split_once(" @ ") {
                    let (key, _kind) = resolve(name.trim())?;
                    let file_bytes = file.trim().as_bytes().to_vec();
                    if !unit_keys.contains(&key) {
                        return Err(format!("local `{line}`: key {key} not in pre-image digests"));
                    }
                    // If the listed file is one of the pre-image's own files,
                    // the owned list for that file must hold `(key, file)`.
                    let has_file = out.owned_lists.iter().any(|l| l.file == file_bytes);
                    if has_file && !local_pairs.contains(&(key, file_bytes.clone())) {
                        // A fixture may intentionally test a wrong file or
                        // non-local entity; verify at least `key` is in `wide`
                        // or `local` or `space` of some pre-image list.
                        let anywhere = space_keys.contains(&key)
                            || wide_keys.contains(&key)
                            || local_pairs.iter().any(|(k, _)| *k == key);
                        if !anywhere {
                            return Err(format!(
                                "local `{line}`: key {key} not in any pre-image owned list"
                            ));
                        }
                    }
                    count += 1;
                } else {
                    let (key, kind) = resolve(line)?;
                    if !unit_keys.contains(&key) {
                        return Err(format!("`{line}`: key {key} not in pre-image digests"));
                    }
                    let found = if kind == slip_model::keys::KeyKind::Namespace {
                        space_keys.contains(&key)
                    } else {
                        wide_keys.contains(&key) || local_pairs.iter().any(|(k, _)| *k == key)
                    };
                    if !found {
                        return Err(format!(
                            "`{line}` ({kind:?}): key {key} was in digests but not in pre-image owned_lists"
                        ));
                    }
                    count += 1;
                }
            }
            Ok(count)
        });

        match res {
            Ok(Ok(n)) => checked_entries += n,
            Ok(Err(e)) => failures.push(format!("{}: {e}", common::rel(dir))),
            Err(e) => failures.push(format!("{}: parse: {e}", common::rel(dir))),
        }
    }

    eprintln!(
        "Probe P3: checked {checked_fixtures} fixtures, {checked_entries} pre-image existing.txt entries, {} failures",
        failures.len()
    );
    assert!(failures.is_empty(), "Probe P3 failures:\n{}", failures.join("\n"));
    assert!(checked_fixtures > 0 && checked_entries > 0);
}

/// WP-172 FR1 addendum: instantiated hidden friends (every declaration in the
/// chain made by instantiation) are excluded from individual `existing`
/// matching via the same shared `Walk::candidate_namespace` predicate as
/// `owned_lists`, while whole-namespace listing (`listed(n)`) still covers
/// them so whole-listed namespaces verify without mismatches.
#[test]
fn wp172_instantiated_hidden_friend_excluded_from_individual_existing_but_covered_by_whole_ns() {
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
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
    slip_kiln::snippet::parse_with(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "parse errors:\n{}", p.diagnostics);
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| {
                    p.path(f).map(|s: &str| format!("{ROOT}/{s}").into_bytes()).unwrap_or_default()
                })
                .collect();
        let (ast, sm, inclusions) = (p.ast, p.sm, p.inclusions());
        common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let input = Input { ast, sm, subject_path: &path, inclusions: Some(inclusions) };
            let run =
                |rules: &RuleTable, existing: &[Digest], rule_use: bool, owned_lists: bool| {
                    slip_digest::digest(
                        &input,
                        &Options {
                            rules,
                            read_only: ReadOnly::NO_FILE,
                            existing,
                            existing_local: &[],
                            detail: Detail::All,
                            names: true,
                            rule_use,
                            reach_net: false,
                            owned_lists,
                        },
                    )
                };
            let pre = run(&RuleTable::empty(), &[], false, true);
            let key_named = |want: &str| -> Digest {
                pre.names
                    .iter()
                    .find(|(_, name)| name == want)
                    .unwrap_or_else(|| panic!("missing `{want}` in {:?}", pre.names))
                    .0
            };
            let (acme_id, s_id, hf_int_id) =
                (key_named("acme"), key_named("acme::S"), key_named("acme::hf(acme::S<int>)"));

            let listed_wide: BTreeSet<Digest> = pre
                .owned_lists
                .iter()
                .flat_map(|l| l.spaces.iter())
                .flat_map(|sp| sp.wide.iter())
                .map(|e| e.key)
                .collect();
            assert!(listed_wide.contains(&s_id), "acme::S must be in owned_lists");
            assert!(
                !listed_wide.contains(&hf_int_id),
                "instantiated hidden friend must NOT be in owned_lists"
            );

            let rules = RuleTable::new(vec![slip_model::keys::Rule {
                parent: Parent::Root,
                kind: slip_model::keys::KeyKind::Namespace,
                name: Name::Identifier(b"acme".to_vec()),
                disc: None,
                to_parent: Parent::Root,
                to_name: Name::Identifier(b"legacy".to_vec()),
            }])
            .unwrap();

            // 1. Passing `hf_int_id` directly in `Declared.existing` MUST NOT match in `existing_res`.
            let mut indiv = vec![s_id, hf_int_id];
            indiv.sort();
            let hf_idx = indiv.binary_search(&hf_int_id).unwrap() as u64;
            let s_idx = indiv.binary_search(&s_id).unwrap() as u64;
            let post_indiv = run(&rules, &indiv, true, false);
            assert!(post_indiv.existing_use.existing.contains(&s_idx));
            assert!(
                !post_indiv.existing_use.existing.contains(&hf_idx),
                "instantiated hidden friend must NOT match individual Declared.existing"
            );

            // 2. Whole-listing `acme` MUST still cover `hf(S<int>)`.
            let post_whole = run(&rules, &[acme_id], true, false);
            assert!(post_whole.names.iter().any(|(k, _)| *k == hf_int_id));
            assert_eq!(post_whole.digests.tu, pre.digests.tu);
        });
    })
    .unwrap();
}

const INSTANTIATED_VARIANTS_HDR: &str = r"
#define HIDDEN_FRIEND(C, fn_name) friend int fn_name(C) { return 1; }
namespace ns {
template <class T> struct S;
void both_before(S<int>);
template <class T>
struct S {
    friend void hf(S) {}
    friend void both_before(S);
    friend void both_after(S);
};
template <>
struct S<char> {
    friend int explicit_spec_friend(S<char>) { return 3; }
};
template <class T>
struct MacroTmpl {
    HIDDEN_FRIEND(MacroTmpl, macro_hf)
};
template <class T>
struct Outer {
    struct Inner {
        friend int nested_hf(Inner) { return 2; }
    };
};
template <class T> struct Partial {};
template <class T>
struct Partial<T*> {
    friend int partial_hf(Partial<T*>) { return 4; }
};
inline namespace v1 {
template <class T>
struct InlineTmpl {
    friend int inline_hf(InlineTmpl) { return 5; }
};
}
namespace {
template <class T>
struct UnnTmpl {
    friend int unnamed_hf(UnnTmpl) { return 6; }
};
}
}
";

const INSTANTIATED_VARIANTS_MAIN: &str = r#"
#include "h.h"
namespace ns {
S<int> si;
S<double> sd;
S<char> sc;
void both_after(S<double>);
MacroTmpl<int> mi;
MacroTmpl<double> md;
Outer<int>::Inner oi;
Outer<double>::Inner od;
Partial<int*> pi;
Partial<double*> pd;
v1::InlineTmpl<int> vi;
v1::InlineTmpl<double> vd;
UnnTmpl<int> ui;
UnnTmpl<double> ud;
int use() {
    hf(si);
    hf(sd);
    both_before(si);
    both_after(sd);
    int r = explicit_spec_friend(sc);
    r += macro_hf(mi) + macro_hf(md);
    r += nested_hf(oi) + nested_hf(od);
    r += partial_hf(pi) + partial_hf(pd);
    r += inline_hf(vi) + inline_hf(vd);
    r += unnamed_hf(ui) + unnamed_hf(ud);
    return r;
}
}
"#;

/// Adversarial variants of the instantiated hidden-friend finding across
/// `#include`, macro expansion, nested class in template, partial vs explicit
/// specialisation, unnamed/inline namespaces, and both declaration orders.
#[test]
fn wp172_instantiated_hidden_friend_variants() {
    let files = [("h.h", INSTANTIATED_VARIANTS_HDR), ("main.cpp", INSTANTIATED_VARIANTS_MAIN)];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    slip_kiln::snippet::parse(&snippet, |p| {
        assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| {
                    p.path(f).map(|s: &str| format!("{ROOT}/{s}").into_bytes()).unwrap_or_default()
                })
                .collect();
        let (ast, sm, inclusions) = (p.ast, p.sm, p.inclusions());
        common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let input = Input { ast, sm, subject_path: &path, inclusions: Some(inclusions) };
            let out = slip_digest::digest(
                &input,
                &Options {
                    rules: &RuleTable::empty(),
                    read_only: ReadOnly::NO_FILE,
                    existing: &[],
                    existing_local: &[],
                    detail: Detail::All,
                    names: true,
                    rule_use: false,
                    reach_net: false,
                    owned_lists: true,
                },
            );
            let names: BTreeSet<String> = out
                .owned_lists
                .iter()
                .flat_map(|l| l.spaces.iter())
                .flat_map(|sp| sp.wide.iter().chain(sp.local.iter()))
                .map(|e| e.name.clone())
                .collect();
            for forbidden in [
                "hf(",
                "macro_hf(",
                "nested_hf(",
                "partial_hf(",
                "inline_hf(",
                "unnamed_hf(",
            ] {
                assert!(
                    !names.iter().any(|n| n.contains(forbidden)),
                    "instantiated hidden friend matching `{forbidden}` leaked into owned_lists: {names:#?}"
                );
            }
            for expected in [
                "ns::explicit_spec_friend(ns::S<char>)",
                "ns::both_before(ns::S<int>)",
                "ns::both_after(ns::S<double>)",
            ] {
                assert!(
                    names.contains(expected),
                    "non-instantiated candidate `{expected}` missing from owned_lists: {names:#?}"
                );
            }
        });
    })
    .unwrap();
}
