//! Reviewer probes for WP-185 (untracked, `zz_`).

#![allow(clippy::unwrap_used, clippy::all, reason = "review probes")]
#![allow(dead_code, unused)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use slip_digest::tree::{
    ByteRange, EntityTree, Hole, MerkleT, NodeFlags, Sl2, Spine, SpineBody, SpineMerkle,
    SpineNode, TreeContext, TreeError, TreeNode, check, copy_source_from_spine,
    copy_source_from_tree, hole_digest, holed, holed_at_places, holed_from_spine,
    locate_in_spine, locate_in_tree, spine,
};
use slip_digest::{Detail, Input, Options};
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::snippet::{Parsed, Snippet, parse};
use slip_model::Digest;
use slip_model::keys::RuleTable;

const P: u128 = (1u128 << 127) - 1;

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

fn parse_cpp<R>(src: &str, std: &str, f: impl FnOnce(&Parsed<'_>) -> R) -> R {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std };
    parse(&snippet, |p| {
        assert_eq!(p.errors, 0, "parse errors:\n{}\nsource:\n{src}", p.diagnostics);
        f(p)
    })
    .expect("snippet parses")
}

fn find_fn(ast: &Ast, name: &str) -> DeclId {
    if name == "ctor" {
        return ast.decls.ids().find(|&d| ast.decls.get(d).kind() == DeclKind::CXXConstructor
            && !ast.decls.get(d).has(slip_kiln::kiln::ast::decl::DeclFlags::IMPLICIT)).unwrap();
    }
    ast.decls
        .ids()
        .find(|&d| {
            let n = ast.decls.get(d);
            matches!(n.kind(), DeclKind::Function | DeclKind::CXXMethod)
                && matches!(
                    ast.names.view(n.name()),
                    DeclNameView::Identifier(sym) if ast.symbols().as_str(sym) == name
                )
        })
        .unwrap_or_else(|| panic!("function `{name}` not found"))
}

fn with_ctx<R>(p: &Parsed<'_>, f: impl FnOnce(&mut TreeContext<'_>) -> R) -> R {
    let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
    let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
    let rules = RuleTable::empty();
    let mut ctx = TreeContext::new(&input, p.unit().tokens(), &rules);
    f(&mut ctx)
}

fn tree_of(src: &str, name: &str) -> EntityTree {
    parse_cpp(src, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, name))))
}

fn rel(src: &str, tree: &EntityTree, needle: &str, nth: usize) -> ByteRange {
    let base = tree.base_offset as usize;
    let abs = src[base..].match_indices(needle).nth(nth).unwrap_or_else(|| panic!("{needle}")).0 as u32;
    ByteRange::new(abs, needle.len() as u32)
}

fn node_at<'a>(root: &'a TreeNode, path: &[u32]) -> &'a TreeNode {
    let mut cur = root;
    for &i in path {
        cur = &cur.children[i as usize];
    }
    cur
}

fn text_of(src: &str, tree: &EntityTree, lo: u32, hi: u32) -> String {
    let a = (tree.base_offset + lo) as usize;
    let b = ((tree.base_offset + hi) as usize).min(src.len());
    src.get(a..b).unwrap_or("<oob>").replace('\n', "\\n")
}

// ---------------------------------------------------------------------------
// SL_2 helpers

fn neg(x: u128) -> u128 {
    if x == 0 { 0 } else { P - x }
}

fn inv(m: &Sl2) -> Sl2 {
    Sl2 { a: m.d, b: neg(m.b), c: neg(m.c), d: m.a }
}

fn prod(ms: &[Sl2]) -> Sl2 {
    ms.iter().fold(Sl2::IDENTITY, |acc, m| acc.mul(m))
}

/// Walks to the spine node at `path` (mutable).
fn spine_node_mut<'a>(root: &'a mut SpineNode, path: &[u32]) -> Option<&'a mut SpineNode> {
    let mut cur = root;
    for &idx in path {
        let m = cur.children.as_deref_mut()?;
        cur = leaf_mut(m, 0, idx)?;
    }
    Some(cur)
}

fn leaf_mut(m: &mut SpineMerkle, base: u32, target: u32) -> Option<&mut SpineNode> {
    match m {
        SpineMerkle::Pruned { .. } => None,
        SpineMerkle::Leaf(n) => (base == target).then_some(n),
        SpineMerkle::Branch { left, right } => {
            let lc = count(left);
            if target < base + lc { leaf_mut(left, base, target) } else { leaf_mut(right, base + lc, target) }
        }
    }
}

fn count(m: &SpineMerkle) -> u32 {
    match m {
        SpineMerkle::Pruned { count, .. } => *count,
        SpineMerkle::Leaf(_) => 1,
        SpineMerkle::Branch { left, right } => count(left) + count(right),
    }
}

/// Blocks of a list merkle in order: (lo, hi, is_pruned).
fn blocks(m: &SpineMerkle, base: u32, out: &mut Vec<(u32, u32, bool)>) {
    match m {
        SpineMerkle::Pruned { count, .. } => out.push((base, base + count, true)),
        SpineMerkle::Leaf(_) => out.push((base, base + 1, false)),
        SpineMerkle::Branch { left, right } => {
            let lc = count(left);
            blocks(left, base, out);
            blocks(right, base + lc, out);
        }
    }
}

/// Sets the SL_2 of the pruned block starting at `lo`.
fn set_block(m: &mut SpineMerkle, base: u32, lo: u32, v: Sl2) -> bool {
    match m {
        SpineMerkle::Pruned { t, .. } => {
            if base == lo {
                *t = MerkleT::Sl2(v);
                true
            } else {
                false
            }
        }
        SpineMerkle::Leaf(_) => false,
        SpineMerkle::Branch { left, right } => {
            let lc = count(left);
            set_block(left, base, lo, v) || set_block(right, base + lc, lo, v)
        }
    }
}

// ===========================================================================
// Q1/Q3: SL_2 pruned siblings are bound only through the list product.
#[test]
fn zz_sl2_pruned_siblings_malleable_forgery() {
    let pad: String = (0..40).map(|_| "  e();\n").collect();
    let pre = format!(
        "void a(); void a2(); void b(); void c(); void d(); void e();\nvoid f() {{\n  a();\n  b(); c();\n  d();\n{pad}}}\n"
    );
    // Post-image: the transform removed `b(); c();` (the site) AND changed
    // `a()` to `a2()` OUTSIDE the site.
    let post = format!(
        "void a(); void a2(); void b(); void c(); void d(); void e();\nvoid f() {{\n  a2();\n  d();\n{pad}}}\n"
    );
    on_walk_stack(|| {
        let tpre = tree_of(&pre, "f");
        let tpost = tree_of(&post, "f");
        let site = rel(&pre, &tpre, "b(); c();", 0);
        let post_gap = ByteRange::new(rel(&post, &tpost, "\n  d();", 0).offset + 3, 0);

        let hole = locate_in_tree(&tpre, site).unwrap();
        let Hole::ListRun { path, start, end } = hole.clone() else { panic!("{hole:?}") };
        eprintln!("pre hole: {hole:?}");
        let post_hole = locate_in_tree(&tpost, post_gap).unwrap();
        eprintln!("post hole: {post_hole:?}");

        let honest_pre = holed_at_places(&tpre, &[site]).unwrap();
        let honest_post = holed_at_places(&tpost, &[post_gap]).unwrap();
        assert_ne!(honest_pre, honest_post, "a() -> a2() outside the hole must differ");

        let sp = spine(&tpre, &[site]).unwrap();
        assert!(!sp.is_full_tree(), "need pruned spine");
        // Round trip, as verify would read it.
        let mut forged = Spine::decode(&sp.encode()).unwrap();
        assert_eq!(holed_from_spine(&forged, tpre.t_root, tpre.a_root, &[site]).unwrap(), honest_pre);

        // Genuine per-child matrices.
        let list_pre = node_at(&tpre.root, &path.0);
        let mpre: Vec<Sl2> = list_pre.children.iter().map(|c| Sl2::from_digest(&c.t_digest)).collect();
        let g0 = prod(&mpre);
        let list_post = node_at(&tpost.root, &match &post_hole {
            Hole::ListRun { path, .. } => path.0.clone(),
            Hole::Node { path } => path.0.clone(),
        });
        let mpost: Vec<Sl2> = list_post.children.iter().map(|c| Sl2::from_digest(&c.t_digest)).collect();
        let h = Sl2::from_digest(&hole_digest());
        // Target: the post-image's holed list product.
        let target = prod(&mpost[..1]).mul(&h).mul(&prod(&mpost[1..]));

        let SpineBody::Pruned(root) = &mut forged.body else { unreachable!() };
        let list = spine_node_mut(root, &path.0).unwrap();
        let merkle = list.children.as_deref_mut().unwrap();
        let mut bl = Vec::new();
        blocks(merkle, 0, &mut bl);
        eprintln!("blocks of the list: {bl:?} (run {start}..{end})");
        // Products of the genuine children per block.
        let genuine = |lo: u32, hi: u32| prod(&mpre[lo as usize..hi as usize]);
        let prefix: Vec<_> = bl.iter().filter(|b| b.1 <= start).copied().collect();
        let run: Vec<_> = bl.iter().filter(|b| b.0 >= start && b.1 <= end).copied().collect();
        let suffix: Vec<_> = bl.iter().filter(|b| b.0 >= end).copied().collect();
        let pp = prefix.iter().find(|b| b.2).copied().expect("a pruned prefix block");
        let rp = run.iter().find(|b| b.2).copied().expect("a pruned run block");
        let s_prod = genuine(end, list_pre.children.len() as u32);
        // A' = T S^-1 H^-1 ; R' = A'^-1 G0 S^-1.
        let a_new = target.mul(&inv(&s_prod)).mul(&inv(&h));
        let r_new = inv(&a_new).mul(&g0).mul(&inv(&s_prod));
        // Solve for the one pruned block in prefix and run (others genuine).
        let left_of = |blks: &[(u32, u32, bool)], b: (u32, u32, bool)| {
            prod(&blks.iter().filter(|x| x.0 < b.0).map(|x| genuine(x.0, x.1)).collect::<Vec<_>>())
        };
        let right_of = |blks: &[(u32, u32, bool)], b: (u32, u32, bool)| {
            prod(&blks.iter().filter(|x| x.0 > b.0).map(|x| genuine(x.0, x.1)).collect::<Vec<_>>())
        };
        let pblock = inv(&left_of(&prefix, pp)).mul(&a_new).mul(&inv(&right_of(&prefix, pp)));
        let rblock = inv(&left_of(&run, rp)).mul(&r_new).mul(&inv(&right_of(&run, rp)));
        assert!(pblock.is_valid() && rblock.is_valid());
        assert!(set_block(merkle, 0, pp.0, pblock));
        assert!(set_block(merkle, 0, rp.0, rblock));

        // Serialise the forged spine as map would store it, decode as verify.
        let forged = Spine::decode(&forged.encode()).unwrap();
        let chk = check(&forged, tpre.t_root, tpre.a_root);
        eprintln!("check(forged) = {chk:?}");
        let got = holed_from_spine(&forged, tpre.t_root, tpre.a_root, &[site]);
        eprintln!("holed_from_spine(forged) == honest_post: {}", got == Ok(honest_post));
        eprintln!("holed_from_spine(forged) == honest_pre: {}", got == Ok(honest_pre));
        // The wrong answer: the forged spine is accepted and its holed digest
        // equals the post-image's although `a()` became `a2()` outside the hole.
        assert_eq!(chk, Ok(()), "check accepts the forged spine");
        assert_eq!(got, Ok(honest_post), "forged holed digest equals the post-image's");
    });
}

// Same malleability through copy_source_from_spine on a list run.
#[test]
fn zz_sl2_copy_source_run_forgery() {
    let pad: String = (0..40).map(|_| "  e();\n").collect();
    let pre = format!(
        "void a(); void b(); void c(); void d(); void e(); void x();\nvoid f() {{\n  a();\n  b(); c();\n  d();\n{pad}}}\n"
    );
    on_walk_stack(|| {
        let tpre = tree_of(&pre, "f");
        let site = rel(&pre, &tpre, "b(); c();", 0);
        let honest = copy_source_from_tree(&tpre, site).unwrap();
        let Hole::ListRun { path, start, end } = honest.hole.clone() else { panic!() };
        let sp = spine(&tpre, &[site]).unwrap();
        assert!(!sp.is_full_tree());
        let mut forged = Spine::decode(&sp.encode()).unwrap();
        let list_pre = node_at(&tpre.root, &path.0);
        let mpre: Vec<Sl2> = list_pre.children.iter().map(|c| Sl2::from_digest(&c.t_digest)).collect();
        let genuine = |lo: u32, hi: u32| prod(&mpre[lo as usize..hi as usize]);
        let g0 = prod(&mpre);
        // Claim the run is `x(); x();` instead.
        let tx = tree_of("void x();\nvoid f() { x(); x(); }\n", "f");
        let mx = Sl2::from_digest(&tx.root.children.last().unwrap().children[0].t_digest);
        let fake_run = mx.mul(&mx);
        let SpineBody::Pruned(root) = &mut forged.body else { unreachable!() };
        let list = spine_node_mut(root, &path.0).unwrap();
        let merkle = list.children.as_deref_mut().unwrap();
        let mut bl = Vec::new();
        blocks(merkle, 0, &mut bl);
        let run: Vec<_> = bl.iter().filter(|b| b.0 >= start && b.1 <= end).copied().collect();
        let prefix: Vec<_> = bl.iter().filter(|b| b.1 <= start).copied().collect();
        if run.len() != 2 || !run.iter().all(|b| b.2) || !prefix.iter().any(|b| b.2) {
            eprintln!("layout {bl:?}: skipping");
            return;
        }
        let s_prod = genuine(end, list_pre.children.len() as u32);
        // Run blocks: x, x. Prefix fixes the product.
        let a_new = g0.mul(&inv(&s_prod)).mul(&inv(&fake_run));
        let pp = prefix.iter().find(|b| b.2).copied().unwrap();
        let lft = prod(&prefix.iter().filter(|x| x.0 < pp.0).map(|x| genuine(x.0, x.1)).collect::<Vec<_>>());
        let rgt = prod(&prefix.iter().filter(|x| x.0 > pp.0).map(|x| genuine(x.0, x.1)).collect::<Vec<_>>());
        assert!(set_block(merkle, 0, pp.0, inv(&lft).mul(&a_new).mul(&inv(&rgt))));
        assert!(set_block(merkle, 0, run[0].0, mx));
        assert!(set_block(merkle, 0, run[1].0, mx));
        let forged = Spine::decode(&forged.encode()).unwrap();
        let cs = copy_source_from_spine(&forged, tpre.t_root, tpre.a_root, site);
        eprintln!("copy source from forged spine: {:?}", cs.as_ref().map(|c| c.node_digest));
        eprintln!("honest: {:?}", honest.node_digest);
        let claimed = slip_model::hash::tagged_digest("slip.tree.run.v1", &fake_run.to_bytes());
        assert_eq!(cs.unwrap().node_digest, claimed, "forged run digest accepted");
    });
}

// ===========================================================================
// Q2: locate never returns a hole larger than the node whose extent the
// range is. Over the pair corpus: for every written node with an extent,
// locate(extent) must return that node (or an equal-extent ancestor).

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
    f: impl FnOnce(&Parsed<'_>, &str) -> R,
) -> Result<R, String> {
    let all = read_dir_files(dir);
    let (list, head) = common::side_files(&all, side)?;
    if !head.modules.is_empty() {
        return Err("modules".into());
    }
    let main_src = list.iter().find(|(n, _)| n == "main.cpp").map(|(_, s)| s.clone()).unwrap_or_default();
    let refs: Vec<(&str, &str)> = list.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let snippet = Snippet { files: &refs, main: "main.cpp", include: &[""], std: &head.std };
    let args: Vec<&str> = head.args.iter().map(String::as_str).collect();
    let extra = slip_kiln::snippet::Extra { args: &args, target: head.target.as_deref() };
    let errors_ok = head.errors;
    slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        if p.errors > 0 && !errors_ok {
            return Err("errors".to_owned());
        }
        Ok(f(p, &main_src))
    })?
}

fn all_dirs() -> Vec<PathBuf> {
    let mut d = common::dirs("differ");
    d.extend(common::dirs("equal"));
    d
}

#[derive(Default)]
struct LocStats {
    nodes: usize,
    exact: usize,
    larger: usize,
    unaligned: usize,
    oob: usize,
    run: usize,
    other: usize,
}

fn locate_walk(tree: &EntityTree, main: &str, main_is_base: bool, st: &mut LocStats, findings: &mut Vec<String>, tag: &str) {
    let mut stack: Vec<(&TreeNode, Vec<u32>)> = vec![(&tree.root, Vec::new())];
    while let Some((n, path)) = stack.pop() {
        for (i, c) in n.children.iter().enumerate().rev() {
            let mut p = path.clone();
            p.push(i as u32);
            stack.push((c, p));
        }
        if path.is_empty() || !n.flags.written() || n.flags.synthetic_list() {
            continue;
        }
        let Some(ext) = n.extent else { continue };
        if ext.len == 0 {
            continue;
        }
        st.nodes += 1;
        match locate_in_tree(tree, ext.range()) {
            Ok(Hole::Node { path: hp }) => {
                let hn = node_at(&tree.root, &hp.0);
                let he = hn.extent;
                if he.map(|e| e.range()) == Some(ext.range()) {
                    st.exact += 1;
                } else {
                    st.larger += 1;
                    if findings.len() < 400 {
                        let (lo, hi) = he.map(|e| e.bounds()).or(hn.bounds).unwrap_or((0, 0));
                        let s = if main_is_base {
                            format!(
                                "{tag}: range `{}` -> hole `{}` (hole path {:?}, node path {:?}, macro {})",
                                text_of(main, tree, ext.offset, ext.end()),
                                text_of(main, tree, lo, hi),
                                hp.0,
                                path,
                                ext.macro_expanded
                            )
                        } else {
                            format!("{tag}: (other file) range {:?} -> hole {:?}", ext, he)
                        };
                        findings.push(s);
                    }
                }
            }
            Ok(Hole::ListRun { .. }) => st.run += 1,
            Err(TreeError::Unaligned) => st.unaligned += 1,
            Err(TreeError::OutOfBounds) => st.oob += 1,
            Err(_) => st.other += 1,
        }
    }
}

#[test]
fn zz_locate_corpus_smallest_node() {
    on_walk_stack(zz_locate_corpus_inner);
}
fn zz_locate_corpus_inner() {
    let dirs = all_dirs();
    let mut st = LocStats::default();
    let mut findings = Vec::new();
    let mut entities = 0usize;
    for dir in &dirs {
        if dir.join("relocate.txt").exists() {
            continue;
        }
        for side in [common::Side::A, common::Side::B] {
            let r = with_side_parsed(dir, side, |p, main_src| {
                {
                    with_ctx(p, |ctx| {
                        let mut out = (LocStats::default(), Vec::new(), 0usize);
                        for ent in ctx.entities() {
                            let tree = ctx.entity_tree(ent);
                            if tree.cause.is_some() {
                                continue;
                            }
                            out.2 += 1;
                            let main_is_base = tree.base_file == Some(p.main_file);
                            let tag = format!("{}:{:?}", dir.display(), side);
                            locate_walk(&tree, main_src, main_is_base, &mut out.0, &mut out.1, &tag);
                        }
                        out
                    })
                }
            });
            if let Ok((s, f, n)) = r {
                st.nodes += s.nodes;
                st.exact += s.exact;
                st.larger += s.larger;
                st.unaligned += s.unaligned;
                st.oob += s.oob;
                st.run += s.run;
                st.other += s.other;
                entities += n;
                findings.extend(f);
            }
        }
    }
    eprintln!(
        "locate corpus: entities {entities}, nodes {}, exact {}, LARGER {}, run {}, unaligned {}, oob {}, other {}",
        st.nodes, st.exact, st.larger, st.run, st.unaligned, st.oob, st.other
    );
    for f in findings.iter().take(400) {
        eprintln!("LARGER {f}");
    }
}

// ===========================================================================
// Q1: attribution, differential over the must-differ corpus. Where a
// declared unit's digest differs between the sides, the entity's tree
// digest must differ too.
#[test]
fn zz_attribution_differ_corpus() {
    on_walk_stack(zz_attribution_inner);
}
fn zz_attribution_inner() {
    let dirs = common::dirs("differ");
    let mut compared = 0usize;
    let mut misses = Vec::new();
    for dir in &dirs {
        if dir.join("relocate.txt").exists() {
            continue;
        }
        let mut sides: Vec<BTreeMap<Digest, (Digest, Option<String>, Vec<(slip_model::digests::GroupClass, Digest)>)>> = Vec::new();
        let mut ok = true;
        for side in [common::Side::A, common::Side::B] {
            let r = with_side_parsed(dir, side, |p, _| {
                let paths: Vec<Vec<u8>> = p
                    .sm
                    .file_ids()
                    .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                    .collect();
                {
                    let path = |f: slip_kiln::kiln::source::FileId| paths.get(f.index()).cloned().unwrap_or_default();
                    let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
                    let rules = RuleTable::empty();
                    let options = Options {
                        rules: &rules,
                        read_only: slip_digest::ReadOnly::NO_FILE,
                        existing: &[],
                        existing_local: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: false,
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
                            .filter(|u| u.class != slip_model::digests::GroupClass::Derived)
                            .map(|u| (u.class, u.digest))
                            .collect();
                        let name = units.get(&k).and_then(|v| v.first()).map(|u| u.name.clone());
                        m.insert(k, (tree.t_root, tree.cause.map(|c| c.to_string()).or(Some(String::new())).filter(|s| !s.is_empty()), us));
                        let _ = name;
                    }
                    // Names for keys.
                    let mut named = BTreeMap::new();
                    for (k, v) in m {
                        let nm = units.get(&k).and_then(|v| v.first()).map(|u| u.name.clone()).unwrap_or_default();
                        named.insert(k, (v.0, v.1.map(|c| format!("cause {c}")).or(Some(nm.clone())).map(|s| if s.starts_with("cause") { format!("{nm} [{s}]") } else { s }), v.2));
                    }
                    named
                }
            });
            match r {
                Ok(m) => sides.push(m),
                Err(_) => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok || sides.len() != 2 {
            continue;
        }
        for (k, (ta, na, ua)) in &sides[0] {
            let Some((tb, nb, ub)) = sides[1].get(k) else { continue };
            if ua.is_empty() || ub.is_empty() {
                continue;
            }
            compared += 1;
            if ua != ub && ta == tb {
                misses.push(format!("{}: {:?} / {:?}", dir.display(), na, nb));
            }
        }
    }
    eprintln!("attribution: compared {compared} keys; {} with differing unit digests but equal t", misses.len());
    for m in &misses {
        eprintln!("MISS {m}");
    }
}

// ===========================================================================
// Q2: adversarial locate cases.
fn show(src: &str, tree: &EntityTree, r: ByteRange) -> String {
    match locate_in_tree(tree, r) {
        Ok(Hole::Node { path }) => {
            let n = node_at(&tree.root, &path.0);
            let (lo, hi) = n.extent.map(|e| e.bounds()).or(n.bounds).unwrap_or((0, 0));
            format!("Node `{}` written={} path={:?}", text_of(src, tree, lo, hi), n.flags.written(), path.0)
        }
        Ok(Hole::ListRun { path, start, end }) => {
            let n = node_at(&tree.root, &path.0);
            let (lo, hi) = n.extent.map(|e| e.bounds()).or(n.bounds).unwrap_or((0, 0));
            format!("ListRun [{start}..{end}) in `{}` path={:?}", text_of(src, tree, lo, hi), path.0)
        }
        Err(e) => format!("Err({e:?})"),
    }
}

#[test]
fn zz_locate_cases() {
    on_walk_stack(|| {
        let cases: Vec<(&str, &str, Vec<(&str, usize, Option<(u32, u32)>)>)> = vec![
            // (source, function, [(needle, nth, Some((dx,len)) to adjust)])
            ("void g(int);\nvoid f(int x) { g(x); }\n", "f", vec![("x", 1, None), ("g(x)", 0, None)]),
            ("struct Foo { Foo(int); };\nFoo f(int x) { return Foo(x); }\n", "f", vec![("Foo(x)", 0, None), ("x", 1, None)]),
            ("#define ID(v) v\nint f(int a, int b) { return ID(a + b); }\n", "f", vec![("ID(a + b)", 0, None), ("a + b", 0, None), ("a", 1, None)]),
            ("#define TWICE(v) ((v) + (v))\nint f(int a) { return TWICE(a); }\n", "f", vec![("TWICE(a)", 0, None), ("a", 1, None)]),
            ("#define CALLG(v) g(v)\nint g(int);\nint f(int a) { return CALLG(a); }\n", "f", vec![("a", 1, None), ("CALLG(a)", 0, None)]),
            ("void g(int, int);\nvoid f(int a, int b) { g(a, b); }\n", "f",
             vec![("a, b", 0, None), ("g(a, b)", 0, Some((2, 0))), ("g(a, b)", 0, Some((6, 0))), ("g(a, b)", 0, Some((3, 0))), ("g(a, b)", 0, Some((1, 0))), ("g(a, b)", 0, Some((7, 0)))]),
            ("void g(int, int);\nvoid f(int a, int b) { g(a /* c */, b); }\n", "f", vec![("/* c */", 0, Some((3, 1))), (" c ", 0, None)]),
            ("void g(int);\nvoid f(int a, int b) { g(a); g(b); }\n", "f", vec![("g(a); g(b);", 0, Some((4, 4))), (" g(b)", 0, Some((0, 1)))]),
            ("void f(int a) {\r\n  int y = a;\r\n  y = y + 1;\r\n}\r\n", "f", vec![("y + 1", 0, None), ("y = y + 1;", 0, None), ("a", 1, None)]),
            ("template <class T> struct A { A(int); };\nA<A<int>> f(int x) { return static_cast<A<A<int>>>(x); }\n", "f", vec![("static_cast<A<A<int>>>(x)", 0, None), ("x", 1, None), (">>>", 0, Some((0, 1))), (">>>", 0, Some((1, 0)))]),
            ("void g(const char*);\nvoid f() { g(\"hello\"); }\n", "f", vec![("ell", 0, None), ("\"hello\"", 0, None)]),
            ("void g(int);\nvoid f(int x) { g((x)); }\n", "f", vec![("(x)", 0, None), ("x", 1, None)]),
            ("int f(int x) { int y = (x) + 1; return y; }\n", "f", vec![("x", 1, None)]),
            ("struct R { int* begin(); int* end(); };\nvoid g(int);\nvoid f(R v) { for (int e : v) g(e); }\n", "f",
             vec![("v)", 1, Some((0, 1))), ("int e", 0, None), ("g(e)", 0, None), ("e", 1, None)]),
            ("struct R { int* begin(); int* end(); };\nR mk(int);\nvoid g(int);\nvoid f(int k) { for (int e : mk(k)) g(e); }\n", "f",
             vec![("mk(k)", 0, None), ("k", 1, None)]),
            ("void g(int);\nvoid f(int k) { switch (int q = k) { case 1: g(q); } }\n", "f", vec![("k", 1, None), ("int q = k", 0, None)]),
            ("void g(int);\nvoid f(int k) { if (int q = k) g(q); }\n", "f", vec![("k", 1, None), ("int q = k", 0, None)]),
            ("struct S { int m; S(int v) : m(v + 1) {} };\n", "ctor", vec![("v + 1", 0, None), ("m(v + 1)", 0, None)]),
            ("struct S { int bf : 3; };\nvoid f(S s) { s.bf = 1; }\n", "f", vec![("s.bf", 0, None)]),
            ("void g(int);\nvoid f(int a, int b) { int x = a, y = b; g(x + y); }\n", "f", vec![("b", 1, None), ("y = b", 0, None), ("a", 1, None)]),
            ("void f() { [](int v) { return v + 1; }(2); }\n", "f", vec![("v + 1", 0, None), ("2", 0, None)]),
            ("void g(int);\nvoid f(int x) { if (x) g(1); else g(2); }\n", "f", vec![("g(2)", 0, None), ("else", 0, None)]),
        ];
        for (src, fname, sites) in cases {
            let tree = tree_of(src, fname);
            eprintln!("== {}", src.replace('\n', " | "));
            for (needle, nth, adj) in sites {
                let mut r = rel(src, &tree, needle, nth);
                if let Some((dx, len)) = adj {
                    r = ByteRange::new(r.offset + dx, len);
                }
                eprintln!("   `{}` {:?} -> {}", text_of(src, &tree, r.offset, r.end()), r, show(src, &tree, r));
            }
        }
    });
}

// ===========================================================================
// Q3: malicious spines (beyond the forgery).
#[test]
fn zz_malicious_spines() {
    let pad: String = (0..40).map(|_| "  g(1);\n").collect();
    let src = format!("void g(int);\nvoid f(int x) {{\n  g(x + 0);\n  g(2);\n{pad}}}\n");
    let src2 = format!("void g(int);\nvoid f(int x) {{\n  g(x + 0);\n  g(3);\n{pad}}}\n");
    on_walk_stack(|| {
        let t = tree_of(&src, "f");
        let t2 = tree_of(&src2, "f");
        let site = rel(&src, &t, "0", 0);
        let call = rel(&src, &t, "g(x + 0)", 0);
        let sp = spine(&t, &[site]).unwrap();
        let bytes = sp.encode();
        eprintln!("spine {} bytes, full={}", bytes.len(), sp.is_full_tree());
        // Another entity's spine.
        let sp2 = spine(&t2, &[site]).unwrap();
        eprintln!("other entity: {:?}", check(&sp2, t.t_root, t.a_root));
        // Truncations at every length and every single byte flip.
        let mut accepted_flips = 0;
        let mut accepted_trunc = 0;
        for i in 0..bytes.len() {
            if let Ok(s) = Spine::decode(&bytes[..i]) {
                if check(&s, t.t_root, t.a_root).is_ok() {
                    accepted_trunc += 1;
                }
            }
            for bit in 0..8 {
                let mut b = bytes.clone();
                b[i] ^= 1 << bit;
                if let Ok(s) = Spine::decode(&b) {
                    if check(&s, t.t_root, t.a_root).is_ok() {
                        // Accepted: must give the same holed digest and the
                        // places must be the only difference.
                        let h = holed_from_spine(&s, t.t_root, t.a_root, &[site]);
                        let honest = holed_at_places(&t, &[site]);
                        if h.is_ok() && h != honest {
                            eprintln!("FLIP ACCEPTED WITH DIFFERENT HOLED at byte {i} bit {bit}");
                        }
                        accepted_flips += 1;
                    }
                }
            }
        }
        eprintln!("accepted truncations {accepted_trunc}, accepted flips {accepted_flips} of {}", bytes.len() * 8);
        // Padding.
        let mut padded = bytes.clone();
        padded.push(0);
        eprintln!("padded: {:?}", Spine::decode(&padded).map(|_| ()));
        // Spine that stops at the call (one level above `0`).
        let sp_call = spine(&t, &[call]).unwrap();
        eprintln!("stops above: {:?}", holed_from_spine(&sp_call, t.t_root, t.a_root, &[site]));
        // FullTree substituted for the spine.
        let full = Spine { places: sp.places.clone(), body: SpineBody::FullTree(t.root.clone()) };
        let fd = Spine::decode(&full.encode()).unwrap();
        eprintln!(
            "full tree substituted: check {:?}, holed equal {}",
            check(&fd, t.t_root, t.a_root),
            holed_from_spine(&fd, t.t_root, t.a_root, &[site]) == holed_at_places(&t, &[site])
        );
        // In-memory FullTree with forged cached digests / bounds: check reads
        // only shallow fields; holed reads the caches.
        let mut root = t.root.clone();
        fn first_leaf_mut(n: &mut TreeNode) -> &mut TreeNode {
            if n.children.is_empty() { n } else { first_leaf_mut(n.children.last_mut().unwrap()) }
        }
        let _ = first_leaf_mut;
        root.children[0].t_digest = Digest([7; 32]);
        root.children[0].bounds = Some((0, 100_000));
        let mem = Spine { places: sp.places.clone(), body: SpineBody::FullTree(root) };
        eprintln!(
            "in-memory FullTree with forged t cache: check {:?}, holed equal {}",
            check(&mem, t.t_root, t.a_root),
            holed_from_spine(&mem, t.t_root, t.a_root, &[site]) == holed_at_places(&t, &[site])
        );
        // Places list is not authenticated beyond the key; a spine with
        // different `places` but the same body is accepted.
        let mut other_places = sp.clone();
        other_places.places = vec![ByteRange::new(0, 1)];
        eprintln!("places altered: check {:?}", check(&other_places, t.t_root, t.a_root));
    });
}

// ===========================================================================
// Q4: bounds and timings.
#[test]
fn zz_bounds_measure() {
    on_walk_stack(|| {
        // 10 000 statements.
        let mut src = String::from("void f(int& x) {\n");
        for i in 0..10_000 {
            if i == 5_000 { src.push_str("  x += 999999;\n"); } else { src.push_str("  x += 1;\n"); }
        }
        src.push_str("}\n");
        let t0 = Instant::now();
        let tree = tree_of(&src, "f");
        let t_build = t0.elapsed();
        let site = rel(&src, &tree, "999999", 0);
        let t1 = Instant::now();
        let sp = spine(&tree, &[site]).unwrap();
        let enc = sp.encode();
        let t_spine = t1.elapsed();
        let t2 = Instant::now();
        let d = Spine::decode(&enc).unwrap();
        let h = holed_from_spine(&d, tree.t_root, tree.a_root, &[site]).unwrap();
        let t_verify = t2.elapsed();
        let full = Spine { places: sp.places.clone(), body: SpineBody::FullTree(tree.root.clone()) }.encode().len();
        eprintln!("10k block: parse+tree {t_build:?}, spine {} B (full tree {} B) in {t_spine:?}, decode+verify {t_verify:?}, pairs {}", enc.len(), full, sp.max_sibling_pairs_at_any_level());
        assert_eq!(h, holed_at_places(&tree, &[site]).unwrap());

        // 5 000 `+`.
        let mut src = String::from("int f(int x) { return x");
        for _ in 0..5_000 { src.push_str(" + 1"); }
        src.push_str("; }\n");
        let t0 = Instant::now();
        let tree = tree_of(&src, "f");
        let t_build = t0.elapsed();
        // Site: the innermost `x`.
        let site = rel(&src, &tree, "x", 1);
        let t1 = Instant::now();
        let sp = spine(&tree, &[site]).unwrap();
        let enc = sp.encode();
        let t_spine = t1.elapsed();
        let t2 = Instant::now();
        let d = Spine::decode(&enc).unwrap();
        let h = holed_from_spine(&d, tree.t_root, tree.a_root, &[site]).unwrap();
        let t_verify = t2.elapsed();
        eprintln!("5000 +: parse+tree {t_build:?}, spine {} B full={} in {t_spine:?}, decode+verify {t_verify:?}", enc.len(), sp.is_full_tree());
        assert_eq!(h, holed_at_places(&tree, &[site]).unwrap());
        // Site at the outermost `+ 1`: is the pruned spine smaller? fallback choice.
        let last = rel(&src, &tree, "1", 4_999);
        let sp = spine(&tree, &[last]).unwrap();
        let pruned_len = match &sp.body { SpineBody::Pruned(_) => sp.encode().len(), _ => 0 };
        let full_len = Spine { places: sp.places.clone(), body: SpineBody::FullTree(tree.root.clone()) }.encode().len();
        eprintln!("5000 + outermost site: chosen full={} encoded {} B, full tree {} B", sp.is_full_tree(), sp.encode().len(), full_len);
        let _ = pruned_len;

        // Deep nesting: 190 nested blocks and 190 nested parentheses.
        for depth in [150usize, 190, 199, 250] {
            let mut src = String::from("void g(int);\nvoid f(int x) ");
            for _ in 0..depth { src.push_str("{ "); }
            src.push_str("g(x);");
            for _ in 0..depth { src.push_str(" }"); }
            src.push('\n');
            let tree = tree_of(&src, "f");
            let site = rel(&src, &tree, "x", 1);
            let sp = spine(&tree, &[site]).unwrap();
            let enc = sp.encode();
            let d = Spine::decode(&enc).unwrap();
            let ok = holed_from_spine(&d, tree.t_root, tree.a_root, &[site]) == holed_at_places(&tree, &[site]);
            eprintln!("nested blocks {depth}: cause {:?}, spine {} B full={} ok={ok}", tree.cause, enc.len(), sp.is_full_tree());
            let mut src = String::from("int f(int x) { return ");
            for _ in 0..depth { src.push('('); }
            src.push('x');
            for _ in 0..depth { src.push(')'); }
            src.push_str("; }\n");
            let tree = tree_of(&src, "f");
            let site = rel(&src, &tree, "x", 1);
            let sp = spine(&tree, &[site]).unwrap();
            let enc = sp.encode();
            let d = Spine::decode(&enc).unwrap();
            let ok = holed_from_spine(&d, tree.t_root, tree.a_root, &[site]) == holed_at_places(&tree, &[site]);
            eprintln!("nested parens {depth}: cause {:?}, spine {} B full={} ok={ok}", tree.cause, enc.len(), sp.is_full_tree());
        }
    });
}

/// A hostile spine: a chain of `levels` single-child nodes (each a Leaf),
/// within the decode item ceiling.
fn deep_chain_bytes(levels: usize) -> Vec<u8> {
    use slip_model::wire::Encoder;
    let mut e = Encoder::new();
    e.u8(1); // version
    e.count(0); // places
    e.count(0); // types
    e.u8(0); // pruned
    for i in 0..levels {
        e.digest(&Digest([1; 32])).u8(0).bool(false);
        if i + 1 == levels {
            e.uv(0);
        } else {
            e.uv(1);
            e.u8(2); // Leaf
        }
    }
    e.into_bytes()
}

#[test]
fn zz_deep_spine_decode_drop() {
    for levels in [400_000usize] {
        let bytes = deep_chain_bytes(levels);
        let r = on_walk_stack(move || {
            let t0 = Instant::now();
            let s = Spine::decode(&bytes);
            let ok = s.is_ok();
            eprintln!("  {levels}: decoded {ok}");
            let c = format!("{:?}", s.as_ref().map(|s| check(s, Digest([0; 32]), Digest([0; 32]))));
            eprintln!("  {levels}: checked {c}");
            if let Ok(sp) = &s { eprintln!("  {levels}: holed {:?}", holed_from_spine(sp, Digest([0; 32]), Digest([0; 32]), &[ByteRange::new(0, 1)])); eprintln!("  {levels}: copy {:?}", copy_source_from_spine(sp, Digest([0; 32]), Digest([0; 32]), ByteRange::new(0, 1)).map(|_| ())); }
            if levels > 1_000_000 { if let Ok(sp) = s { std::mem::forget(sp); eprintln!("  {levels}: forgot"); return (ok, c, t0.elapsed()); } }
            drop(s);
            (ok, c, t0.elapsed())
        });
        eprintln!("deep chain {levels}: decoded {} check {} in {:?} (survived drop)", r.0, r.1, r.2);
    }
}

#[test]
fn zz_dump_children() {
    on_walk_stack(|| {
        for (src, f, path) in [
            ("struct R { int* begin(); int* end(); };\nvoid g(int);\nvoid f(R v) { for (int e : v) g(e); }\n", "f", vec![1u32, 0]),
            ("void g(int);\nvoid f(int k) { if (int q = k) g(q); }\n", "f", vec![1, 0]),
            ("int g(int);\nvoid f(int x) { g(1); g(2); g(3); g(4); g(5); }\n", "f", vec![]),
            ("int g(int);\nvoid f() { g(1); }\n", "f", vec![]),
        ] {
            let t = tree_of(src, f);
            let n = node_at(&t.root, &path);
            eprintln!("== {} node ext={:?} bounds={:?}", src.replace('\n', " | "), n.extent.map(|e| e.bounds()), n.bounds);
            for (i, c) in n.children.iter().enumerate() {
                let (lo, hi) = c.extent.map(|e| e.bounds()).or(c.bounds).unwrap_or((0, 0));
                eprintln!("  [{i}] ext={:?} bounds={:?} written={} synth? text=`{}`", c.extent.map(|e| e.bounds()), c.bounds, c.flags.written(), text_of(src, &t, lo, hi));
            }
        }
    });
}

fn named_tree(src: &str, name: &str) -> (EntityTree, String) {
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |c| {
            let ents = c.entities();
            for ent in ents {
                let n = p.ast.decls.get(ent);
                if matches!(p.ast.names.view(n.name()), DeclNameView::Identifier(sym) if p.ast.symbols().as_str(sym) == name) {
                    let t = c.entity_tree(ent);
                    return (t, format!("{:?}", n.kind()));
                }
            }
            panic!("entity {name} not found")
        })
    })
}

#[test]
fn zz_wrong_answers() {
    on_walk_stack(|| {
        let pairs: Vec<(&str, &str, &str, &str)> = vec![
            ("lambda body", "f",
             "int g(int);\nint f(int x) { g(1); return [&] { return x; }(); }\n",
             "int g(int);\nint f(int x) { g(1); return [&] { return x + 1; }(); }\n"),
            ("lambda body no capture", "f",
             "int g(int);\nint f() { g(1); return [] { return 1; }(); }\n",
             "int g(int);\nint f() { g(1); return [] { return 2; }(); }\n"),
            ("generic lambda body", "f",
             "int g(int);\nint f() { g(1); return [](auto v) { return v; }(1); }\n",
             "int g(int);\nint f() { g(1); return [](auto v) { return -v; }(1); }\n"),
            ("lambda capture", "f",
             "int g(int);\nint f(int a, int b) { g(1); return [a] { return 0; }(); }\n",
             "int g(int);\nint f(int a, int b) { g(1); return [b] { return 0; }(); }\n"),
            ("concept constraint", "C",
             "template <class T> concept C = sizeof(T) == 4;\n",
             "template <class T> concept C = sizeof(T) == 8;\n"),
            ("local class name read by __func__", "f",
             "int g(int);\nconst char *f() { g(1); struct X { const char *n; X() : n(__func__) {} }; return X().n; }\n",
             "int g(int);\nconst char *f() { g(1); struct Y { const char *n; Y() : n(__func__) {} }; return Y().n; }\n"),
            ("block-scope param attribute", "g",
             "void k(int *p);\nvoid g() { k(0); void k(int *p); }\n",
             "void k(int *p);\nvoid g() { k(0); void k(int *p __attribute__((nonnull))); }\n"),
        ];
        for (what, name, a, b) in pairs {
            let (ta, kind) = named_tree(a, name);
            let (tb, _) = named_tree(b, name);
            let site = |src: &str, t: &EntityTree| -> Option<ByteRange> {
                src[t.base_offset as usize..].find("g(1)").or_else(|| src[t.base_offset as usize..].find("k(0)")).map(|o| ByteRange::new(o as u32, 4))
            };
            let ha = site(a, &ta).map(|s| holed_at_places(&ta, &[s]));
            let hb = site(b, &tb).map(|s| holed_at_places(&tb, &[s]));
            eprintln!(
                "{what} ({kind}): t equal {} a equal {} holed equal {:?} cause A {:?} cause B {:?}",
                ta.t_root == tb.t_root, ta.a_root == tb.a_root,
                ha.zip(hb).map(|(x, y)| x.is_ok() && x == y), ta.cause.map(|c| c.to_string()), tb.cause.map(|c| c.to_string())
            );
        }
    });
}

#[test]
fn zz_genuine_deep_chain() {
    for n in [20_000usize, 120_000] {
        let body: String = (0..n).map(|i| if i == 0 { "x".to_string() } else { " + x".to_string() }).collect();
        let src = format!("int f(int x) {{ return {body}; }}\n");
        let r = on_walk_stack(move || {
            let t0 = Instant::now();
            let t = tree_of(&src, "f");
            let built = t0.elapsed();
            let cause = t.cause.map(|c| c.to_string());
            let sp = spine(&t, &[rel(&src, &t, "x", 1)]).map(|s| (s.is_full_tree(), s.encode().len()));
            let d = Spine::decode(&spine(&t, &[rel(&src, &t, "x", 1)]).unwrap().encode()).map(|s| check(&s, t.t_root, t.a_root));
            drop(t);
            (built, cause, sp, d.map(|x| x.is_ok()), t0.elapsed())
        });
        eprintln!("genuine + chain {n}: built {:?} cause {:?} spine {:?} decode+check {:?} total {:?} (survived drop)", r.0, r.1, r.2, r.3, r.4);
    }
}

#[test]
fn zz_chain_timing_split() {
    for n in [5_000usize, 10_000, 20_000] {
        let body: String = (0..n).map(|i| if i == 0 { "x".to_string() } else { " + x".to_string() }).collect();
        let src = format!("int f(int x) {{ return {body}; }}\n");
        let r = on_walk_stack(move || {
            parse_cpp(&src, "c++20", |p| {
                let d = find_fn(p.ast, "f");
                let t0 = Instant::now();
                let t = with_ctx(p, |c| c.entity_tree(d));
                let tree = t0.elapsed();
                let t1 = Instant::now();
                let sp = spine(&t, &[rel(&src, &t, "x", 1)]).unwrap();
                (tree, t1.elapsed(), sp.is_full_tree())
            })
        });
        eprintln!("chain {n}: entity_tree {:?} spine {:?} full {}", r.0, r.1, r.2);
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn gen_expr(r: &mut Rng, depth: u32) -> String {
    if depth == 0 {
        return ["x", "y", "1", "2", "*p", "a[1]"][r.below(6) as usize].to_string();
    }
    match r.below(6) {
        0 => format!("{} + {}", gen_expr(r, depth - 1), gen_expr(r, depth - 1)),
        1 => format!("g({})", gen_expr(r, depth - 1)),
        2 => format!("h({}, {})", gen_expr(r, depth - 1), gen_expr(r, depth - 1)),
        3 => format!("({})", gen_expr(r, depth - 1)),
        4 => format!("{} ? {} : {}", gen_expr(r, depth - 1), gen_expr(r, depth - 1), gen_expr(r, depth - 1)),
        _ => gen_expr(r, 0),
    }
}

fn gen_stmt(r: &mut Rng, depth: u32) -> String {
    match if depth == 0 { r.below(3) } else { r.below(6) } {
        0 => format!("x = {};", gen_expr(r, 2)),
        1 => format!("g({});", gen_expr(r, 2)),
        2 => format!("int v{} = {};", r.below(1000), gen_expr(r, 1)),
        3 => format!("if ({}) {{ {} }} else {}", gen_expr(r, 1), gen_stmt(r, depth - 1), gen_stmt(r, depth - 1)),
        4 => format!("while ({}) {{ {} {} }}", gen_expr(r, 1), gen_stmt(r, depth - 1), gen_stmt(r, depth - 1)),
        _ => format!("{{ {} {} }}", gen_stmt(r, depth - 1), gen_stmt(r, depth - 1)),
    }
}

fn collect_sites(n: &TreeNode, out: &mut Vec<ByteRange>) {
    if let Some(e) = n.extent {
        out.push(ByteRange::new(e.offset, e.len));
        out.push(ByteRange::new(e.offset, 0));
    }
    for c in &n.children {
        collect_sites(c, out);
    }
}

#[test]
fn zz_property_random_entities() {
    on_walk_stack(|| {
        let mut r = Rng(0x9e37_79b9_7f4a_7c15);
        let (mut cases, mut compared, mut mismatches, mut errs_differ) = (0, 0, 0, 0);
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for _ in 0..60 {
            let n = 1 + r.below(40);
            let body: String = (0..n).map(|_| gen_stmt(&mut r, 3) + "\n").collect();
            let src = format!("int g(int);\nint h(int, int);\nvoid f(int x, int y, int *p, int *a) {{\n{body}}}\n");
            let t = tree_of(&src, "f");
            let mut sites = Vec::new();
            collect_sites(&t.root, &mut sites);
            cases += 1;
            for _ in 0..25 {
                let k = 1 + r.below(4) as usize;
                let mut pick: Vec<ByteRange> = (0..k).map(|_| sites[r.below(sites.len() as u64) as usize]).collect();
                pick.sort();
                pick.dedup();
                let direct = holed_at_places(&t, &pick);
                let sp = spine(&t, &pick);
                let via = sp.and_then(|s| Spine::decode(&s.encode())).and_then(|s| holed_from_spine(&s, t.t_root, t.a_root, &pick));
                compared += 1;
                match (&direct, &via) {
                    (Ok(a), Ok(b)) if a != b => mismatches += 1,
                    (Ok(_), Err(_)) | (Err(_), Ok(_)) => { errs_differ += 1; if errs_differ < 6 { eprintln!("DISAGREE full: direct {direct:?} via {via:?} pick {pick:?}\n{}", &src[t.base_offset as usize..]); } }
                    _ => {}
                }
                // Every subset of the spine's places.
                if let Ok(s) = spine(&t, &pick) {
                    for mask in 1u32..(1 << pick.len()) {
                        let sub: Vec<ByteRange> = pick.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, p)| *p).collect();
                        let a = holed_at_places(&t, &sub);
                        let b = holed_from_spine(&s, t.t_root, t.a_root, &sub);
                        compared += 1;
                        if a.is_ok() && b.is_ok() && a != b {
                            mismatches += 1;
                        } else if a.is_ok() != b.is_ok() {
                            errs_differ += 1;
                            *kinds.entry(format!("{:?} / {:?}", a.as_ref().err(), b.as_ref().err())).or_insert(0usize) += 1;
                        }
                    }
                }
            }
        }
        eprintln!("property: {cases} entities, {compared} comparisons, {mismatches} mismatches, {errs_differ} ok/err disagreements {kinds:?}");
        assert_eq!(mismatches, 0);
    });
}

#[test]
fn zz_insertion_spine_too_shallow() {
    on_walk_stack(|| {
        for src in [
            "int g(int);\nvoid f(int x) { g(1); g(2); g(3); g(4); g(5); }\n",
            "int g(int);\nint h(int, int);\nvoid f(int x) { x = h(1, 2) + g(x); }\n",
        ] {
            let t = tree_of(src, "f");
            let body = &src[t.base_offset as usize..];
            for off in 0..body.len() as u32 {
                let p = ByteRange::new(off, 0);
                let direct = holed_at_places(&t, &[p]);
                let Ok(sp) = spine(&t, &[p]) else { continue };
                let via = holed_from_spine(&sp, t.t_root, t.a_root, &[p]);
                if direct.is_ok() != via.is_ok() {
                    eprintln!("insertion at {off} (`{}|{}`): direct {:?} spine {:?} full={} hole {:?}", &body[off.saturating_sub(6) as usize..off as usize], &body[off as usize..(off as usize + 6).min(body.len())], direct.as_ref().map(|_| ()), via.as_ref().map(|_| ()), sp.is_full_tree(), locate_in_tree(&t, p).map(|h| show(src, &t, p)));
                }
            }
        }
    });
}

#[test]
fn zz_empty_param_list_root_hole() {
    on_walk_stack(|| {
        for (a, b, needle) in [
            ("int g(int);\nvoid f() { g(1); }\n", "int g(int);\nvoid f() { g(2); }\n", "()"),
            ("int g(int);\nstruct S { void f() const { g(1); } };\n", "int g(int);\nstruct S { void f() const { g(2); } };\n", "()"),
        ] {
            let ta = tree_of(a, "f");
            let tb = tree_of(b, "f");
            let pa = ByteRange::new(a[ta.base_offset as usize..].find(needle).unwrap() as u32 + 1, 0);
            let pb = ByteRange::new(b[tb.base_offset as usize..].find(needle).unwrap() as u32 + 1, 0);
            let ha = holed_at_places(&ta, &[pa]);
            let hb = holed_at_places(&tb, &[pb]);
            let sp = spine(&ta, &[pa]).unwrap();
            let hs = holed_from_spine(&Spine::decode(&sp.encode()).unwrap(), ta.t_root, ta.a_root, &[pa]);
            eprintln!("{}: hole {} ; holed equal {} (spine {:?}, equals {})", a.replace('\n', " | "), show(a, &ta, pa), ha.is_ok() && ha == hb, hs.as_ref().map(|_| ()), hs == hb);
        }
    });
}

#[test]
fn zz_rewritten_operator_hole() {
    on_walk_stack(|| {
        let pre = "struct R { int r; };\nstruct X { int i; };\nbool operator<(R, int);\nR operator<=>(X, X);\nbool f(X a, X b, X z) { return a < b; }\n";
        let post = "struct R { int r; };\nstruct X { int i; };\nbool operator<(R, int);\nR operator<=>(X, X);\nbool f(X a, X b, X z) { return z < a; }\n";
        let ta = tree_of(pre, "f");
        let tb = tree_of(post, "f");
        let sa = rel(pre, &ta, "b", 1);
        let sb = rel(post, &tb, "a", 1);
        eprintln!("pre site `{}` -> {}", text_of(pre, &ta, sa.offset, sa.end()), show(pre, &ta, sa));
        eprintln!("post site `{}` -> {}", text_of(post, &tb, sb.offset, sb.end()), show(post, &tb, sb));
        let ha = holed_at_places(&ta, &[sa]);
        let hb = holed_at_places(&tb, &[sb]);
        eprintln!("rewritten: holed equal {} ({:?} / {:?})", ha.is_ok() && ha == hb, ha.as_ref().map(|_| ()), hb.as_ref().map(|_| ()));
        let n = node_at(&ta.root, &[1, 0, 0]);
        fn dump(src: &str, t: &EntityTree, n: &TreeNode, d: usize, path: &mut Vec<u32>) {
            let (lo, hi) = n.extent.map(|e| e.bounds()).unwrap_or((0, 0));
            eprintln!("{:w$}{:?} ext={:?} bounds={:?} written={} `{}`", "", path, n.extent.map(|e| e.bounds()), n.bounds, n.flags.written(), if n.extent.is_some() { text_of(src, t, lo, hi) } else { String::new() }, w = d * 2);
            for (i, c) in n.children.iter().enumerate() { path.push(i as u32); dump(src, t, c, d + 1, path); path.pop(); }
        }
        dump(pre, &ta, n, 0, &mut vec![1, 0, 0]);
    });
}
