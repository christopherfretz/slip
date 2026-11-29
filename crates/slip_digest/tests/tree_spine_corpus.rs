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

#![allow(clippy::unwrap_used, reason = "corpus regression assertions")]

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use slip_digest::tree::{EntityTree, Hole, TreeContext, TreeError, TreeNode, locate_in_tree};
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
    let extra =
        Extra { args: &args, target: head.target.as_deref(), defines: &defines, undefines: &[] };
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
                        detail: Detail::All,
                        names: true,
                        rule_use: false,
                        reach_net: false,
                        owned_lists: false,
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
