//! Corpus-wide attribution and `locate` regression suite for WP-185 FR1
//! (`spec/digest.md` §15, WA2–WA6).
//!
//! - `attribution_differ_corpus_zero_misses`: across every `differ` fixture,
//!   every key whose non-`Derived` entity unit digest differs between sides
//!   MUST have a differing tree digest `t_root` or a named `cause`.
//! - `locate_corpus_smallest_node_zero_larger`: across every `differ` and
//!   `equal` fixture, for every written non-synthetic AST node with a non-empty
//!   extent, `locate_in_tree(tree, ext.range())` MUST never return a node with
//!   a larger extent than `ext`.
//! - `determinacy_flat_indeterminate_tree_indeterminate` (WP-185 FR4, SF-d1):
//!   across every `differ`, `equal` and `indeterminate` fixture, every key
//!   whose flat unit is indeterminate has an indeterminate entity tree, every
//!   flat-indeterminate `definition` unit an indeterminate definition tree
//!   (fix round 5, SF-E1), and in a TU the flat walk refuses whole
//!   (`VAR_CTAD_UNDEDUCED`, `NEW_CTAD_UNDEDUCED`, an `error` unit) every
//!   entity and definition tree is
//!   indeterminate.
//!
//! These are gate tests (WP-185 fix round 6, the audit's ruling 8): none
//! is `#[ignore]`d, and they read only the repository's fixtures
//! (`crates/slip_digest/tests/{differ,equal,indeterminate}/`), not the
//! pinned corpus, so `cargo xtask ci` runs them in its `kiln` step with
//! every other test of `slip_digest` (a crate of `KILN_CRATES`). Keep them
//! un-ignored.

#![allow(clippy::unwrap_used, reason = "corpus regression assertions")]

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use slip_digest::tree::{
    EntityTree, FlatUnits, Hole, TreeContext, TreeError, TreeNode, locate_in_tree,
};
use slip_digest::{Detail, Input, Options};
use slip_kiln::snippet::{Extra, Parsed, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::keys::RuleTable;

fn on_walk_stack<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn_scoped(scope, f)
            .expect("spawn")
            .join()
            .expect("thread panicked")
    })
}

fn read_dir_files(dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_file() {
            let name = e.file_name().to_string_lossy().into_owned();
            if let Ok(t) = std::fs::read_to_string(e.path()) {
                out.insert(name, t);
            }
        }
    }
    out
}

fn with_side_parsed<R>(
    dir: &Path,
    side: common::Side,
    f: impl FnOnce(&Parsed<'_>) -> R,
) -> Result<R, String> {
    let all = read_dir_files(dir);
    let (list, head) = common::side_files(&all, side)?;
    if !head.modules.is_empty() {
        return Err("modules".into());
    }
    let refs: Vec<(&str, &str)> = list.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let snippet = Snippet { files: &refs, main: "main.cpp", include: &[""], std: &head.std };
    let args: Vec<&str> = head.args.iter().map(String::as_str).collect();
    let defines: Vec<&str> = head.defines.iter().map(String::as_str).collect();
    let extra = Extra {
        args: &args,
        target: head.target.as_deref(),
        defines: &defines,
        undefines: &[],
        subst_keys_off: false,
        odr_uses: false,
    };
    let errors_ok = head.errors;
    let r = parse_with_tables(&snippet, &extra, |p| {
        if p.errors > 0 && !errors_ok {
            return Err("errors".to_owned());
        }
        Ok(f(p))
    });
    // A panic in the callback (the tree builder's debug-build checks among
    // them, WP-185 FR3 part b) fails the test; it is not a skipped fixture.
    if let Err(m) = &r
        && m.starts_with("the callback panicked")
    {
        panic!("{}: {m}", dir.display());
    }
    r?
}

fn node_at<'a>(root: &'a TreeNode, path: &[u32]) -> &'a TreeNode {
    let mut cur = root;
    for &i in path {
        cur = &cur.children[i as usize];
    }
    cur
}

fn all_corpus_dirs() -> Vec<PathBuf> {
    let mut d = common::dirs("differ");
    d.extend(common::dirs("equal"));
    d
}

/// SF-E1's fixture (fix round 5): flat-indeterminate `Derived` and
/// definition units under trees that were determinate before the round.
const PIN: &str = "indeterminate/_/lambda-in-lambda-requires-clause";

/// Known exceptions to `determinacy_flat_indeterminate_tree_indeterminate`:
/// `(fixture directory suffix, entity name, reason)`. Each entry is a
/// flat-indeterminate unit whose tree is allowed to stay determinate, with
/// the reason that is sound. Empty: the tree mirrors every flat refusal.
const DETERMINACY_EXCEPTIONS: &[(&str, &str, &str)] = &[];

/// SF-d1 (WP-185 FR4): the tree builder twins every flat-walk refusal.
/// Across EVERY `differ`, `equal` and `indeterminate` fixture:
///
/// 1. every key whose flat unit is indeterminate (flag bit 0; `Derived` units
///    too since fix round 5, SF-E1) has an indeterminate entity tree (a named
///    `cause`), unless it is listed in [`DETERMINACY_EXCEPTIONS`]; and every
///    definition tree has a flat `definition` unit, indeterminate only under
///    an indeterminate tree (SF-E1, pinned by
///    `indeterminate/_/lambda-in-lambda-requires-clause`);
/// 2. in a TU whose flat output holds a whole-TU cause
///    (`kiln/var-template-ctad-undeduced`, `kiln/new-ctad-undeduced`, ledger
///    rows 80 and 81; `k9-tu` and `k6-tu` before the Kiln pin `49015a109`)
///    or an `error` cause,
///    every entity tree and every definition tree is indeterminate (N-d1,
///    WA-d1: the flat walk refuses the TU, so no tree of it may be trusted).
#[test]
#[allow(clippy::too_many_lines)]
fn determinacy_flat_indeterminate_tree_indeterminate() {
    on_walk_stack(|| {
        let mut dirs = common::dirs("differ");
        dirs.extend(common::dirs("equal"));
        dirs.extend(common::dirs("indeterminate"));
        let mut misses: Vec<String> = Vec::new();
        let mut excepted = 0usize;
        let mut trees = 0usize;
        let mut flat_indet = 0usize;
        let mut gated_sides = 0usize;
        let (mut flat_derived, mut pinned) = (0usize, 0usize);
        let mut def_indet: Vec<(String, String)> = Vec::new();
        for dir in &dirs {
            let shown = dir.display().to_string();
            for side in [common::Side::A, common::Side::B] {
                let r = with_side_parsed(dir, side, |p| {
                    let path =
                        |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                    let input = Input {
                        ast: p.ast,
                        sm: p.sm,
                        subject_path: &path,
                        inclusions: Some(p.inclusions()),
                    };
                    let rules = RuleTable::empty();
                    let options = Options {
                        rules: &rules,
                        read_only: slip_digest::ReadOnly::NO_FILE,
                        existing: &[],
                        existing_local: &[],
                        existing_openings: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: false,
                        reach_net: false,
                        tokens: &[],
                        owned_lists: false,
                        symbols: None,
                    };
                    let (flat, output) = FlatUnits::walk(&input, &options);
                    let units = common::index(&output);
                    let tu_gate: Option<String> =
                        output.causes.iter().map(|(_, c)| c.to_string()).find(|c| {
                            c == "error"
                                || c.ends_with("var-template-ctad-undeduced")
                                || c.ends_with("new-ctad-undeduced")
                        });
                    let mut ctx = TreeContext::new(&input, p.unit().tokens(), &rules);
                    let mut out =
                        (Vec::new(), 0usize, 0usize, 0usize, tu_gate.is_some(), 0usize, Vec::new());
                    for ent in ctx.entities() {
                        let Some(k) = ctx.entity_key(ent) else { continue };
                        let tree = ctx.entity_tree(ent);
                        out.1 += 1;
                        // Every unit of the key, `Derived` ones too (a local
                        // entity's specialisation, SF-E1).
                        let us: Vec<&common::UnitInfo> =
                            units.get(&k).into_iter().flatten().collect();
                        let name = us.first().map(|u| u.name.clone()).unwrap_or_default();
                        if us.iter().any(|u| u.flags & 1 != 0) {
                            if flat.is_derived(k) {
                                out.5 += 1;
                            }
                            out.2 += 1;
                            if tree.cause.is_none() {
                                let c = us
                                    .iter()
                                    .find_map(|u| u.cause.map(|c| c.to_string()))
                                    .unwrap_or_default();
                                let known = DETERMINACY_EXCEPTIONS
                                    .iter()
                                    .any(|(d, n, _)| shown.ends_with(d) && *n == name);
                                if known {
                                    out.3 += 1;
                                } else {
                                    out.0.push(format!(
                                        "{shown}:{side:?}: `{name}` flat `{c}`, tree determinate"
                                    ));
                                }
                            }
                        }
                        // The definition tree: its flat `definition` unit
                        // exists, and if that is indeterminate so is the tree
                        // (SF-E1).
                        let dt = ctx.definition_tree(ent);
                        if let Some(dt) = &dt {
                            match flat.definition(k) {
                                None => out.0.push(format!(
                                    "{shown}:{side:?}: `{name}` definition tree without a flat \
                                     definition unit"
                                )),
                                Some(fd) => {
                                    if let Some(c) = flat.unit_cause(fd.key()) {
                                        out.6.push(format!("{name}: {c}"));
                                        if dt.cause.is_none() {
                                            out.0.push(format!(
                                                "{shown}:{side:?}: `{name}` flat definition `{c}`, \
                                                 definition tree determinate"
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(g) = &tu_gate {
                            if tree.cause.is_none() {
                                out.0.push(format!(
                                    "{shown}:{side:?}: `{name}` entity tree determinate in a TU \
                                     the flat walk refuses ({g})"
                                ));
                            }
                            if let Some(dt) = &dt
                                && dt.cause.is_none()
                            {
                                out.0.push(format!(
                                    "{shown}:{side:?}: `{name}` definition tree determinate in \
                                     a TU the flat walk refuses ({g})"
                                ));
                            }
                        }
                    }
                    out
                });
                // A side that does not parse cleanly (modules, unexpected
                // errors) is not digested by the corpus suites either.
                if let Ok((m, n, f, e, gated, fd, dd)) = r {
                    if shown.ends_with(PIN) && fd + dd.len() > 0 {
                        pinned += 1;
                    }
                    flat_derived += fd;
                    let fixture = shown.split_once("/tests/").unwrap().1;
                    def_indet.extend(dd.into_iter().map(|name| (fixture.to_owned(), name)));
                    misses.extend(m);
                    trees += n;
                    flat_indet += f;
                    excepted += e;
                    gated_sides += usize::from(gated);
                }
            }
        }
        assert!(trees > 40_000, "expected the full corpus (got {trees} entity trees)");
        assert!(flat_indet > 500, "expected many flat-indeterminate keys (got {flat_indet})");
        assert!(gated_sides > 50, "expected many TU-refused sides (got {gated_sides})");
        println!(
            "{trees} entity trees, {flat_indet} flat-indeterminate keys ({flat_derived} Derived), \
             {} flat-indeterminate definitions, {gated_sides} TU-refused sides",
            def_indet.len()
        );
        assert!(flat_derived > 0, "expected flat-indeterminate Derived entity units");
        // Kiln WP-3880 & WP-3912 (pin 7445c40de) cleared the whole-TU CTAD
        // refusals (rows 80 & 81) that previously made every definition unit
        // in the 6 `indeterminate/_/` + 9 `# pending` CTAD fixtures (30 sides)
        // indeterminate (>50 total). What is left, over both sides of a fixture:
        let of_c_linkage = |name| {
            ("indeterminate/_/reflected-c-linkage", name, "unsupported kiln/reflected-c-linkage")
        };
        let expected = [
            (PIN, "f()::local(0)::operator()<int>(int) const", "undeclared_local"),
            // Each reflects a function or a variable with C language linkage
            // (WP-772).
            of_c_linkage("dependent<int>()"),
            of_c_linkage("q<^^block>"),
            of_c_linkage("q<^^function>"),
            of_c_linkage("q<^^n::alone>"),
            of_c_linkage("q<^^once>"),
            of_c_linkage("q<^^variable>"),
        ];
        def_indet.sort();
        let expected = (expected.iter()).flat_map(|(fixture, name, cause)| {
            vec![((*fixture).to_owned(), format!("{name}: {cause}")); 2]
        });
        assert_eq!(def_indet, expected.collect::<Vec<_>>());
        assert_eq!(
            pinned, 2,
            "both sides of `{PIN}` hold an indeterminate Derived or definition unit"
        );
        assert!(
            DETERMINACY_EXCEPTIONS.is_empty() || excepted > 0,
            "no listed exception occurs any more: prune DETERMINACY_EXCEPTIONS"
        );
        assert!(
            misses.is_empty(),
            "{} determinacy misses ({flat_indet} flat-indeterminate keys, {trees} trees):\n{}",
            misses.len(),
            misses.join("\n")
        );
    });
}

type SideEntry = (Digest, Option<String>, String, Vec<(GroupClass, Digest)>);

/// WA2–WA5 attribution audit: for EVERY `differ` fixture, every entity key
/// whose non-`Derived` entity digest differs between sides A and B MUST have a
/// differing `t_root` or a named `cause` (0 misses!).
#[test]
fn attribution_differ_corpus_zero_misses() {
    on_walk_stack(|| {
        let dirs = common::dirs("differ");
        let mut compared = 0usize;
        let mut misses = Vec::new();
        for dir in &dirs {
            if dir.join("relocate.txt").exists() {
                continue;
            }
            let mut sides: Vec<BTreeMap<Digest, SideEntry>> = Vec::new();
            let mut ok = true;
            for side in [common::Side::A, common::Side::B] {
                let r = with_side_parsed(dir, side, |p| {
                    let paths: Vec<Vec<u8>> = p
                        .sm
                        .file_ids()
                        .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                        .collect();
                    let path = |f: slip_kiln::kiln::source::FileId| {
                        paths.get(f.index()).cloned().unwrap_or_default()
                    };
                    let input = Input {
                        ast: p.ast,
                        sm: p.sm,
                        subject_path: &path,
                        inclusions: Some(p.inclusions()),
                    };
                    let rules = RuleTable::empty();
                    let options = Options {
                        rules: &rules,
                        read_only: slip_digest::ReadOnly::NO_FILE,
                        existing: &[],
                        existing_local: &[],
                        existing_openings: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: false,
                        reach_net: false,
                        tokens: &[],
                        owned_lists: false,
                        symbols: None,
                    };
                    let output = slip_digest::digest(&input, &options);
                    let units = common::index(&output);
                    let mut ctx = TreeContext::new(&input, p.unit().tokens(), &rules);
                    let mut m = BTreeMap::new();
                    for ent in ctx.entities() {
                        let Some(k) = ctx.entity_key(ent) else { continue };
                        let tree = ctx.entity_tree(ent);
                        let us: Vec<_> = units
                            .get(&k)
                            .into_iter()
                            .flatten()
                            .filter(|u| u.class != GroupClass::Derived)
                            .map(|u| (u.class, u.digest))
                            .collect();
                        let name = units
                            .get(&k)
                            .and_then(|v| v.first())
                            .map(|u| u.name.clone())
                            .unwrap_or_default();
                        m.insert(k, (tree.t_root, tree.cause.map(|c| c.to_string()), name, us));
                    }
                    m
                });
                if let Ok(m) = r {
                    sides.push(m);
                } else {
                    ok = false;
                    break;
                }
            }
            if !ok || sides.len() != 2 {
                continue;
            }
            for (k, (ta, ca, na, ua)) in &sides[0] {
                let Some((tb, cb, nb, ub)) = sides[1].get(k) else { continue };
                if ua.is_empty() || ub.is_empty() {
                    continue;
                }
                compared += 1;
                if ua != ub && ta == tb && ca.is_none() && cb.is_none() {
                    misses.push(format!("{}: {na} / {nb}", dir.display()));
                }
            }
        }
        assert!(compared > 5_000, "expected full differ corpus (got {compared} keys)");
        assert!(
            misses.is_empty(),
            "attribution misses ({} of {compared} keys):\n{}",
            misses.len(),
            misses.join("\n")
        );
    });
}

/// WA6 corpus `locate` probe: across EVERY `differ` and `equal` fixture, for
/// every written non-synthetic AST node with a non-empty extent, `locate_in_tree`
/// MUST never return a node with a larger extent than that node's own extent
/// (0 larger-than-smallest-written-node results!).
#[test]
fn locate_corpus_smallest_node_zero_larger() {
    on_walk_stack(|| {
        let dirs = all_corpus_dirs();
        let mut entities = 0usize;
        let mut nodes = 0usize;
        let mut larger = Vec::new();
        for dir in &dirs {
            if dir.join("relocate.txt").exists() {
                continue;
            }
            for side in [common::Side::A, common::Side::B] {
                let _ = with_side_parsed(dir, side, |p| {
                    let path =
                        |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                    let input = Input {
                        ast: p.ast,
                        sm: p.sm,
                        subject_path: &path,
                        inclusions: Some(p.inclusions()),
                    };
                    let rules = RuleTable::empty();
                    let mut ctx = TreeContext::new(&input, p.unit().tokens(), &rules);
                    for ent in ctx.entities() {
                        let tree: EntityTree = ctx.entity_tree(ent);
                        if tree.cause.is_some() {
                            continue;
                        }
                        entities += 1;
                        let mut stack: Vec<(&TreeNode, Vec<u32>)> = vec![(&tree.root, Vec::new())];
                        while let Some((n, path_idx)) = stack.pop() {
                            for (i, c) in n.children.iter().enumerate().rev() {
                                let mut next = path_idx.clone();
                                next.push(i as u32);
                                stack.push((c, next));
                            }
                            if path_idx.is_empty() || !n.flags.written() || n.flags.synthetic_list()
                            {
                                continue;
                            }
                            let Some(ext) = n.extent else { continue };
                            if ext.len == 0 {
                                continue;
                            }
                            nodes += 1;
                            match locate_in_tree(&tree, ext.range()) {
                                Ok(Hole::Node { path: hp }) => {
                                    let hn = node_at(&tree.root, &hp.0);
                                    if hn.extent.map(slip_digest::tree::RelExtent::range)
                                        != Some(ext.range())
                                        && larger.len() < 100
                                    {
                                        larger.push(format!(
                                            "{}:{side:?}: node {:?} ext {:?} -> hole {:?} ext {:?}",
                                            dir.display(),
                                            path_idx,
                                            ext.range(),
                                            hp.0,
                                            hn.extent.map(slip_digest::tree::RelExtent::range)
                                        ));
                                    }
                                }
                                Ok(Hole::ListRun { .. })
                                | Err(TreeError::Unaligned | TreeError::OutOfBounds) => {}
                                Err(other) => {
                                    larger.push(format!(
                                        "{}:{side:?}: unexpected err {other:?}",
                                        dir.display()
                                    ));
                                }
                            }
                        }
                    }
                });
            }
        }
        assert!(entities > 10_000, "expected full corpus (got {entities} entities)");
        assert!(nodes > 15_000, "expected full corpus nodes (got {nodes} nodes)");
        assert!(
            larger.is_empty(),
            "locate returned larger-than-smallest node in {} cases (of {nodes} nodes across {entities} entities):\n{}",
            larger.len(),
            larger.join("\n")
        );
    });
}
