//! Second-round reviewer probes for WP-185 FR1 (untracked, `zz_`).

#![allow(clippy::all, clippy::pedantic, clippy::unwrap_used, reason = "review probes")]
#![allow(dead_code, unused)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use slip_digest::tree::{
    ByteRange, EntityTree, ExprHoleInfo, Hole, MerkleT, NodeFlags, RelExtent, Sl2, Spine,
    SpineBody, SpineMerkle, SpineNode, TreeContext, TreeError, TreeNode, ValueCategoryTag, check,
    copy_source_from_spine, copy_source_from_tree, holed, holed_at_places, holed_from_spine,
    locate_in_spine, locate_in_tree, spine,
};
use slip_digest::{Detail, Input, Options};
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind};
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::snippet::{Extra, Parsed, Snippet, parse, parse_with, parse_with_tables};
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

fn on_stack<R: Send>(bytes: usize, f: impl FnOnce() -> R + Send) -> std::thread::Result<R> {
    std::thread::scope(|scope| {
        std::thread::Builder::new().stack_size(bytes).spawn_scoped(scope, f).expect("spawn").join()
    })
}

fn vm_hwm_kb() -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for l in s.lines() {
        if let Some(r) = l.strip_prefix("VmHWM:") {
            return r.trim().trim_end_matches(" kB").trim().parse().unwrap_or(0);
        }
    }
    0
}
fn vm_rss_kb() -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for l in s.lines() {
        if let Some(r) = l.strip_prefix("VmRSS:") {
            return r.trim().trim_end_matches(" kB").trim().parse().unwrap_or(0);
        }
    }
    0
}

/// Parses `files` (first is main) with or without Kiln's decl-extent table.
fn parse_files<R>(
    files: &[(&str, &str)],
    std: &str,
    tables: bool,
    f: impl FnOnce(&Parsed<'_>) -> R,
) -> Result<R, String> {
    let snippet = Snippet { files, main: files[0].0, include: &[""], std };
    let extra = Extra { args: &[], target: None };
    let g = |p: &Parsed<'_>| {
        if p.errors > 0 {
            return Err(format!("parse errors:\n{}", p.diagnostics));
        }
        Ok(f(p))
    };
    if tables { parse_with_tables(&snippet, &extra, g)? } else { parse_with(&snippet, &extra, g)? }
}

fn with_ctx<R>(p: &Parsed<'_>, f: impl FnOnce(&mut TreeContext<'_>) -> R) -> R {
    let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
    let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
    let rules = RuleTable::empty();
    let mut ctx = TreeContext::new(&input, p.unit().tokens(), &rules);
    f(&mut ctx)
}

fn decl_name(ast: &Ast, d: DeclId) -> String {
    match ast.names.view(ast.decls.get(d).name()) {
        DeclNameView::Identifier(sym) => ast.symbols().as_str(sym).to_owned(),
        DeclNameView::Constructor(_) => "ctor".to_owned(),
        _ => String::new(),
    }
}

/// The entity tree of the first entity named `name` (optionally of `kind`).
fn tree_named(src: &str, name: &str, tables: bool) -> EntityTree {
    parse_files(&[("main.cpp", src)], "c++20", tables, |p| {
        with_ctx(p, |c| {
            for e in c.entities() {
                if decl_name(p.ast, e) == name {
                    return c.entity_tree(e);
                }
            }
            panic!("entity {name} not found")
        })
    })
    .unwrap()
}

fn rel(src: &str, tree: &EntityTree, needle: &str, nth: usize) -> ByteRange {
    let base = tree.base_offset as usize;
    let abs = src[base..].match_indices(needle).nth(nth).unwrap_or_else(|| panic!("{needle}")).0
        as u32;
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

// ===========================================================================
// Spine mutation helpers.

enum Visit<'a> {
    Node(&'a mut SpineNode, usize),
    Merkle(&'a mut SpineMerkle, usize),
}

fn walk_node(n: &mut SpineNode, depth: usize, f: &mut dyn FnMut(Visit<'_>)) {
    f(Visit::Node(n, depth));
    if let Some(m) = n.children.as_deref_mut() {
        walk_merkle(m, depth, f);
    }
}

fn walk_merkle(m: &mut SpineMerkle, depth: usize, f: &mut dyn FnMut(Visit<'_>)) {
    f(Visit::Merkle(m, depth));
    match m {
        SpineMerkle::Branch { left, right } => {
            walk_merkle(left, depth, f);
            walk_merkle(right, depth, f);
        }
        SpineMerkle::Leaf(c) => walk_node(c, depth + 1, f),
        SpineMerkle::Pruned { .. } => {}
    }
}

fn count_items(root: &mut SpineNode) -> (usize, usize, usize, usize) {
    let (mut nodes, mut pruned, mut branches, mut leaves) = (0, 0, 0, 0);
    walk_node(root, 0, &mut |v| match v {
        Visit::Node(..) => nodes += 1,
        Visit::Merkle(SpineMerkle::Pruned { .. }, _) => pruned += 1,
        Visit::Merkle(SpineMerkle::Branch { .. }, _) => branches += 1,
        Visit::Merkle(SpineMerkle::Leaf(_), _) => leaves += 1,
    });
    (nodes, pruned, branches, leaves)
}

/// Whether the `k`th merkle visited is the whole children merkle of its node.
fn whole_merkle_flags(root: &mut SpineNode) -> Vec<bool> {
    // Pruned blocks in visit order; true if the Pruned is directly a node's children.
    let mut out = Vec::new();
    fn wn(n: &mut SpineNode, out: &mut Vec<bool>) {
        if let Some(m) = n.children.as_deref_mut() {
            if matches!(m, SpineMerkle::Pruned { .. }) {
                out.push(true);
            } else {
                wm(m, out);
            }
        }
    }
    fn wm(m: &mut SpineMerkle, out: &mut Vec<bool>) {
        match m {
            SpineMerkle::Pruned { .. } => out.push(false),
            SpineMerkle::Branch { left, right } => {
                wm(left, out);
                wm(right, out);
            }
            SpineMerkle::Leaf(c) => wn(c, out),
        }
    }
    wn(root, &mut out);
    out
}

const P127: u128 = (1u128 << 127) - 1;

fn flip(d: &Digest) -> Digest {
    let mut x = *d;
    x.0[0] ^= 1;
    x
}

fn other_sl2() -> Sl2 {
    Sl2::from_digest(&Digest([9; 32]))
}

/// All mutations of one honest pruned spine. Returns (label, mutated spine).
fn mutations(sp: &Spine) -> Vec<(String, Spine)> {
    let mut out = Vec::new();
    let SpineBody::Pruned(root0) = &sp.body else { return out };
    let mut probe = root0.clone();
    let (nodes, pruned, branches, leaves) = count_items(&mut probe);
    let whole = whole_merkle_flags(&mut probe);

    // Pruned field mutations.
    for k in 0..pruned {
        let variants: Vec<(&str, Box<dyn Fn(&mut SpineMerkle)>)> = vec![
            (
                "t",
                Box::new(|m: &mut SpineMerkle| {
                    if let SpineMerkle::Pruned { t, .. } = m {
                        *t = match t {
                            MerkleT::Hash(h) => MerkleT::Hash(flip(h)),
                            MerkleT::Sl2(s) => MerkleT::Sl2(s.mul(&other_sl2())),
                        }
                    }
                }),
            ),
            (
                "a",
                Box::new(|m: &mut SpineMerkle| {
                    if let SpineMerkle::Pruned { a, .. } = m {
                        *a = flip(a)
                    }
                }),
            ),
            (
                "bounds=None",
                Box::new(|m: &mut SpineMerkle| {
                    if let SpineMerkle::Pruned { bounds, .. } = m {
                        *bounds = None
                    }
                }),
            ),
            (
                "bounds.lo+1",
                Box::new(|m: &mut SpineMerkle| {
                    if let SpineMerkle::Pruned { bounds: Some((lo, hi)), .. } = m {
                        if *lo < *hi {
                            *lo += 1
                        }
                    }
                }),
            ),
            (
                "bounds.hi-1",
                Box::new(|m: &mut SpineMerkle| {
                    if let SpineMerkle::Pruned { bounds: Some((lo, hi)), .. } = m {
                        if *lo < *hi {
                            *hi -= 1
                        }
                    }
                }),
            ),
            (
                "bounds.lo-1",
                Box::new(|m: &mut SpineMerkle| {
                    if let SpineMerkle::Pruned { bounds: Some((lo, _)), .. } = m {
                        if *lo > 0 {
                            *lo -= 1
                        }
                    }
                }),
            ),
            (
                "bounds.hi+1",
                Box::new(|m: &mut SpineMerkle| {
                    if let SpineMerkle::Pruned { bounds: Some((_, hi)), .. } = m {
                        *hi += 1
                    }
                }),
            ),
            (
                "bounds=empty@lo",
                Box::new(|m: &mut SpineMerkle| {
                    if let SpineMerkle::Pruned { bounds: Some((lo, hi)), .. } = m {
                        *hi = *lo
                    }
                }),
            ),
            (
                "any_unknown",
                Box::new(|m: &mut SpineMerkle| {
                    if let SpineMerkle::Pruned { any_unknown, .. } = m {
                        *any_unknown = !*any_unknown
                    }
                }),
            ),
            (
                "count+1",
                Box::new(|m: &mut SpineMerkle| {
                    if let SpineMerkle::Pruned { count, .. } = m {
                        *count += 1
                    }
                }),
            ),
            (
                "count-1",
                Box::new(|m: &mut SpineMerkle| {
                    if let SpineMerkle::Pruned { count, .. } = m {
                        if *count > 1 {
                            *count -= 1
                        }
                    }
                }),
            ),
        ];
        for (label, f) in &variants {
            let mut r = root0.clone();
            let mut i = 0usize;
            let mut changed = false;
            walk_node(&mut r, 0, &mut |v| {
                if let Visit::Merkle(m @ SpineMerkle::Pruned { .. }, _) = v {
                    if i == k {
                        let before = m.clone();
                        f(m);
                        changed = *m != before;
                    }
                    i += 1;
                }
            });
            if changed {
                let w = if whole.get(k).copied().unwrap_or(false) { "whole" } else { "inner" };
                out.push((
                    format!("pruned#{k}({w}).{label}"),
                    Spine { places: sp.places.clone(), body: SpineBody::Pruned(r) },
                ));
            }
        }
    }
    // Node field mutations.
    for k in 0..nodes {
        let mut variants: Vec<(String, Box<dyn Fn(&mut SpineNode)>)> = vec![
            ("shallow".into(), Box::new(|n: &mut SpineNode| n.shallow = flip(&n.shallow))),
            (
                "extent=None".into(),
                Box::new(|n: &mut SpineNode| n.extent = None),
            ),
            (
                "extent.off+1".into(),
                Box::new(|n: &mut SpineNode| {
                    if let Some(e) = &mut n.extent {
                        e.offset += 1
                    }
                }),
            ),
            (
                "extent.len+1".into(),
                Box::new(|n: &mut SpineNode| {
                    if let Some(e) = &mut n.extent {
                        e.len += 1
                    }
                }),
            ),
            (
                "extent.macro".into(),
                Box::new(|n: &mut SpineNode| {
                    if let Some(e) = &mut n.extent {
                        e.macro_expanded = !e.macro_expanded
                    }
                }),
            ),
            (
                "expr.ty".into(),
                Box::new(|n: &mut SpineNode| {
                    if let Some(e) = &mut n.expr_info {
                        e.ty = flip(&e.ty)
                    }
                }),
            ),
            (
                "expr.vc".into(),
                Box::new(|n: &mut SpineNode| {
                    if let Some(e) = &mut n.expr_info {
                        e.value_category = match e.value_category {
                            ValueCategoryTag::PrValue => ValueCategoryTag::LValue,
                            _ => ValueCategoryTag::PrValue,
                        }
                    }
                }),
            ),
            (
                "child_count+1".into(),
                Box::new(|n: &mut SpineNode| n.child_count += 1),
            ),
        ];
        for bit in 0..7u8 {
            variants.push((
                format!("flag{bit}"),
                Box::new(move |n: &mut SpineNode| n.flags = NodeFlags(n.flags.0 ^ (1 << bit))),
            ));
        }
        for (label, f) in &variants {
            let mut r = root0.clone();
            let mut i = 0usize;
            let mut changed = false;
            walk_node(&mut r, 0, &mut |v| {
                if let Visit::Node(n, _) = v {
                    if i == k {
                        let before = n.clone();
                        f(n);
                        changed = *n != before;
                    }
                    i += 1;
                }
            });
            if changed {
                out.push((
                    format!("node#{k}.{label}"),
                    Spine { places: sp.places.clone(), body: SpineBody::Pruned(r) },
                ));
            }
        }
    }
    // Swap the halves of every branch (sibling order).
    for k in 0..branches {
        let mut r = root0.clone();
        let mut i = 0usize;
        walk_node(&mut r, 0, &mut |v| {
            if let Visit::Merkle(SpineMerkle::Branch { left, right }, _) = v {
                if i == k {
                    std::mem::swap(left, right);
                }
                i += 1;
            }
        });
        out.push((
            format!("branch#{k}.swap"),
            Spine { places: sp.places.clone(), body: SpineBody::Pruned(r) },
        ));
    }
    // Move a subtree to another parent at the same depth: swap two leaves.
    let mut leaf_nodes: Vec<(usize, SpineNode)> = Vec::new();
    {
        let mut r = root0.clone();
        walk_node(&mut r, 0, &mut |v| {
            if let Visit::Merkle(SpineMerkle::Leaf(c), d) = v {
                leaf_nodes.push((d, (**c).clone()));
            }
        });
    }
    for a in 0..leaf_nodes.len() {
        for b in a + 1..leaf_nodes.len() {
            if leaf_nodes[a].0 != leaf_nodes[b].0 || leaf_nodes[a].1 == leaf_nodes[b].1 {
                continue;
            }
            let mut r = root0.clone();
            let mut i = 0usize;
            let (na, nb) = (leaf_nodes[a].1.clone(), leaf_nodes[b].1.clone());
            walk_node(&mut r, 0, &mut |v| {
                if let Visit::Merkle(SpineMerkle::Leaf(c), _) = v {
                    if i == a {
                        **c = nb.clone();
                    } else if i == b {
                        **c = na.clone();
                    }
                    i += 1;
                }
            });
            out.push((
                format!("leaf#{a}<->leaf#{b}.swap"),
                Spine { places: sp.places.clone(), body: SpineBody::Pruned(r) },
            ));
        }
    }
    out
}

fn probe_ranges(t: &EntityTree) -> Vec<ByteRange> {
    let mut out = BTreeSet::new();
    let mut st = vec![&t.root];
    while let Some(n) = st.pop() {
        if let Some(e) = n.extent {
            out.insert(ByteRange::new(e.offset, e.len));
            out.insert(ByteRange::new(e.offset, 0));
            out.insert(ByteRange::new(e.end(), 0));
            if e.len > 1 {
                out.insert(ByteRange::new(e.offset, 1));
                out.insert(ByteRange::new(e.offset + 1, e.len - 1));
                out.insert(ByteRange::new(e.offset + 1, 0));
            }
        }
        for c in &n.children {
            st.push(c);
        }
    }
    out.into_iter().collect()
}

#[test]
fn zz_b_wa1_field_sweep() {
    let cases: Vec<(&str, &str, Vec<(&str, usize)>)> = vec![
        (
            "int g(int); int g2(...);\nint f(int x, int y) {\n  g(x + 1);\n  if (x) { g(2); }\n  g2(12);\n  return x < y ? x : y;\n}\n",
            "f",
            vec![("1", 0), ("g(2)", 0), ("12", 0), ("x < y", 0)],
        ),
        (
            "int g(int);\nstruct S { int a = 1; int b; S(int v) : b(v + 2) { g(3); } int m() { return a + b; } };\n",
            "S",
            vec![("2", 0), ("g(3)", 0), ("a + b", 0)],
        ),
        (
            "int g(int);\nint f(int x) { g(1); g(2); g(3); g(4); g(5); g(6); g(7); return [x](int v) { return v + x; }(4); }\n",
            "f",
            vec![("g(4)", 0), ("v + x", 0), ("4", 1)],
        ),
    ];
    on_walk_stack(|| {
        let mut total = 0usize;
        let mut accepted: BTreeMap<String, usize> = BTreeMap::new();
        let mut changed: Vec<String> = Vec::new();
        for (src, name, sites) in &cases {
            let t = tree_named(src, name, true);
            let ranges = probe_ranges(&t);
            for &(needle, nth) in sites {
                let site = rel(src, &t, needle, nth);
                let sp = spine(&t, &[site]).unwrap();
                if sp.is_full_tree() {
                    eprintln!("  {name} site `{needle}`: FullTree, skipped");
                    continue;
                }
                let honest_loc: Vec<_> = ranges.iter().map(|&r| locate_in_spine(&sp, r)).collect();
                let honest_holed: Vec<_> =
                    ranges.iter().map(|&r| holed_from_spine(&sp, t.t_root, t.a_root, &[r])).collect();
                for (label, m) in mutations(&sp) {
                    total += 1;
                    let Ok(dec) = Spine::decode(&m.encode()) else { continue };
                    if check(&dec, t.t_root, t.a_root).is_err() {
                        continue;
                    }
                    let key = label.split('.').skip(1).collect::<Vec<_>>().join(".");
                    let kind = if label.contains("(whole)") { "whole" } else if label.contains("(inner)") { "inner" } else { "node" };
                    *accepted.entry(format!("{kind}:{key}")).or_default() += 1;
                    for (i, &r) in ranges.iter().enumerate() {
                        let l = locate_in_spine(&dec, r);
                        let h = holed_from_spine(&dec, t.t_root, t.a_root, &[r]);
                        if l != honest_loc[i] || h != honest_holed[i] {
                            if changed.len() < 40 {
                                changed.push(format!(
                                    "{name} site `{needle}` {label}: range {:?} `{}`: locate {:?} -> {:?}; holed same {}",
                                    r,
                                    text_of(src, &t, r.offset, r.end()),
                                    honest_loc[i],
                                    l,
                                    h == honest_holed[i]
                                ));
                            }
                        }
                    }
                }
            }
        }
        eprintln!("WA1 sweep: {total} mutations; accepted by check: {accepted:?}");
        eprintln!("accepted mutations that change locate/holed ({}):", changed.len());
        for c in &changed {
            eprintln!("  {c}");
        }
    });
}

/// Minimal reproduction: the bounds of a node's whole-children `Pruned` block
/// are not committed when the node's extent contains them.
#[test]
fn zz_b_wa1_whole_merkle_bounds_forgery() {
    on_walk_stack(|| {
        // (1) A call whose children are one pruned block.
        let src = "int g(int);\nvoid f() { g(12); }\n";
        let t = tree_named(src, "f", true);
        let call = rel(src, &t, "g(12)", 0);
        let lit = rel(src, &t, "12", 0);
        let sp = Spine::decode(&spine(&t, &[call]).unwrap().encode()).unwrap();
        eprintln!("honest spine for `g(12)`, site `12`: {:?}", holed_from_spine(&sp, t.t_root, t.a_root, &[lit]));
        let mut forged = sp.clone();
        let SpineBody::Pruned(root) = &mut forged.body else { panic!("full") };
        let mut done = 0;
        walk_node(root, 0, &mut |v| {
            if let Visit::Node(n, _) = v {
                if n.extent.map(|e| e.range()) == Some(call) {
                    if let Some(SpineMerkle::Pruned { bounds, count, .. }) = n.children.as_deref_mut() {
                        eprintln!("  call children: one Pruned block, count {count}, bounds {bounds:?}");
                        *bounds = None;
                        done += 1;
                    }
                }
            }
        });
        assert_eq!(done, 1);
        let forged = Spine::decode(&forged.encode()).unwrap();
        let chk = check(&forged, t.t_root, t.a_root);
        let loc = locate_in_spine(&forged, lit);
        eprintln!("forged (bounds None): check {chk:?}; locate(`12`) {loc:?}; honest tree locate {:?}", locate_in_tree(&t, lit));
        eprintln!("  holed_from_spine(forged, `12`) == holed_at_places(tree, `g(12)`): {}",
            holed_from_spine(&forged, t.t_root, t.a_root, &[lit]) == holed_at_places(&t, &[call]));

        // (2) The verdict flips: `g2(12)` -> `g2(2, 3)` on a variadic callee.
        let pre = "void g2(...);\nvoid f() { g2(12); }\n";
        let post = "void g2(...);\nvoid f() { g2(2, 3); }\n";
        let tp = tree_named(pre, "f", true);
        let tq = tree_named(post, "f", true);
        let s_pre = rel(pre, &tp, "12", 0);
        let s_post = rel(post, &tq, "2, 3", 0);
        let h_post = holed_at_places(&tq, &[s_post]).unwrap();
        let honest = holed_at_places(&tp, &[s_pre]).unwrap();
        // A spine whose argument list is expanded but whose one argument is pruned:
        // the honest spine for the insertion point `g2(12|)`.
        let gap = ByteRange::new(s_pre.end(), 0);
        let sp = Spine::decode(&spine(&tp, &[gap]).unwrap().encode()).unwrap();
        let honest_via = holed_from_spine(&sp, tp.t_root, tp.a_root, &[s_pre]);
        let mut forged = sp.clone();
        let SpineBody::Pruned(root) = &mut forged.body else { panic!("full") };
        let mut done = 0;
        walk_node(root, 0, &mut |v| {
            if let Visit::Node(n, _) = v {
                if n.flags.synthetic_list() {
                    if let Some(SpineMerkle::Pruned { bounds: Some((lo, hi)), count, .. }) = n.children.as_deref_mut() {
                        eprintln!("  arg list children: one Pruned block, count {count}, bounds ({lo}, {hi})");
                        *hi = *lo + 1; // strictly inside `12`
                        done += 1;
                    }
                }
            }
        });
        assert_eq!(done, 1);
        let forged = Spine::decode(&forged.encode()).unwrap();
        let chk = check(&forged, tp.t_root, tp.a_root);
        let got = holed_from_spine(&forged, tp.t_root, tp.a_root, &[s_pre]);
        eprintln!(
            "variadic: honest direct == post {}; honest via spine {:?} == post {}; forged check {chk:?}, locate {:?}, holed == post {}",
            honest == h_post,
            honest_via.as_ref().map(|_| ()),
            honest_via == Ok(h_post),
            locate_in_spine(&forged, s_pre),
            got == Ok(h_post)
        );
    });
}

// ===========================================================================
// Attribution pairs outside the differ corpus.

const PRE: &str = "int g(int);\n";

fn pairs() -> Vec<(&'static str, &'static str, String, String, &'static str)> {
    let p = |a: &str| format!("{PRE}{a}");
    let coro = "namespace std { template <class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };\n\
template <class P = void> struct coroutine_handle { static coroutine_handle from_address(void*); void* address(); static coroutine_handle from_promise(P&); operator coroutine_handle<>() const; };\n\
template <> struct coroutine_handle<void> { static coroutine_handle from_address(void*); void* address(); }; }\n\
struct sus { bool await_ready() noexcept { return true; } void await_suspend(std::coroutine_handle<>) noexcept {} void await_resume() noexcept {} };\n\
struct T;\n\
struct P1 { T get_return_object(); sus initial_suspend(); sus final_suspend() noexcept; void return_void(); void unhandled_exception(); };\n\
struct P2 { T get_return_object(); sus initial_suspend(); sus final_suspend() noexcept; void return_void(); void unhandled_exception(); };\n\
struct T { using promise_type = P1; };\n";
    vec![
        ("noexcept(expr)", "f", p("void f() noexcept(sizeof(int) == 4) { g(1); }\n"), p("void f() noexcept(sizeof(char) == 1) { g(1); }\n"), "c++20"),
        ("explicit(expr)", "ctor", p("struct S { explicit(sizeof(int) == 4) S(int) { g(1); } };\n"), p("struct S { explicit(sizeof(char) == 1) S(int) { g(1); } };\n"), "c++20"),
        ("explicit(expr) value", "ctor", p("struct S { explicit(sizeof(int) == 4) S(int) { g(1); } };\n"), p("struct S { explicit(sizeof(int) == 8) S(int) { g(1); } };\n"), "c++20"),
        ("noexcept(expr) value", "f", p("void f() noexcept(sizeof(int) == 4) { g(1); }\n"), p("void f() noexcept(sizeof(int) == 8) { g(1); }\n"), "c++20"),
        ("noexcept(expr) dependent", "f", p("template <class T> void f(T) noexcept(sizeof(T) == 4) { g(1); }\n"), p("template <class T> void f(T) noexcept(sizeof(T) == 8) { g(1); }\n"), "c++20"),
        ("explicit(expr) dependent", "ctor", p("template <class T> struct S { explicit(sizeof(T) == 4) S(T) { g(1); } };\n"), p("template <class T> struct S { explicit(sizeof(T) == 8) S(T) { g(1); } };\n"), "c++20"),
        ("local class DMI", "f", p("int f() { g(1); struct L { int m = 1; }; return L().m; }\n"), p("int f() { g(1); struct L { int m = 2; }; return L().m; }\n"), "c++20"),
        ("structured binding by ref", "f", p("int f() { g(1); int arr[2] = {1, 2}; auto [a, b] = arr; return a; }\n"), p("int f() { g(1); int arr[2] = {1, 2}; auto& [a, b] = arr; return a; }\n"), "c++20"),
        ("structured binding names", "f", p("int f() { g(1); int arr[2] = {1, 2}; auto [a, b] = arr; return a; }\n"), p("int f() { g(1); int arr[2] = {1, 2}; auto [b, a] = arr; return a; }\n"), "c++20"),
        ("static_assert message", "f", p("void f() { g(1); static_assert(sizeof(int) == 4, \"x\"); }\n"), p("void f() { g(1); static_assert(sizeof(int) == 4, \"y\"); }\n"), "c++20"),
        ("static_assert message (local class)", "f", p("void f() { g(1); struct L { static_assert(sizeof(int) == 4, \"x\"); }; }\n"), p("void f() { g(1); struct L { static_assert(sizeof(int) == 4, \"y\"); }; }\n"), "c++20"),
        ("asm label (block-scope extern)", "f", p("int f() { g(1); extern int q asm(\"lab1\"); return q; }\n"), p("int f() { g(1); extern int q asm(\"lab2\"); return q; }\n"), "c++20"),
        ("asm label (block-scope function)", "f", p("int f() { g(1); int k() asm(\"lab1\"); return k(); }\n"), p("int f() { g(1); int k() asm(\"lab2\"); return k(); }\n"), "c++20"),
        ("asm goto labels", "f", p("void f() { g(1); asm goto(\"jmp %l0\" :::: A); A:; B:; }\n"), p("void f() { g(1); asm goto(\"jmp %l0\" :::: B); A:; B:; }\n"), "c++20"),
        ("asm operand", "f", p("int f(int x) { g(1); asm(\"\" : \"+r\"(x)); return x; }\n"), p("int f(int x) { g(1); asm(\"\" : \"+m\"(x)); return x; }\n"), "c++20"),
        ("[[assume]]", "f", p("int f(int x) { g(1); [[assume(x > 0)]]; return x; }\n"), p("int f(int x) { g(1); [[assume(x > 1)]]; return x; }\n"), "c++23"),
        ("coroutine promise type", "f", format!("{PRE}{coro}T f(int) {{ g(1); co_return; }}\n"), format!("{PRE}{coro}template <> struct std::coroutine_traits<T, int> {{ using promise_type = P2; }};\nT f(int) {{ g(1); co_return; }}\n"), "c++20"),
        ("nested lambda in default argument", "f", p("int f(int a = [] { return 1; }()) { g(1); return a; }\n"), p("int f(int a = [] { return 2; }()) { g(1); return a; }\n"), "c++20"),
        ("lambda in block-scope fn default arg", "f", p("void f() { g(1); void k(int = [] { return 1; }()); }\n"), p("void f() { g(1); void k(int = [] { return 2; }()); }\n"), "c++20"),
        ("requires nested requirement (fn)", "f", p("template <class T> int f(T) requires requires { requires sizeof(T) == 4; } { return g(1); }\n"), p("template <class T> int f(T) requires requires { requires sizeof(T) == 8; } { return g(1); }\n"), "c++20"),
        ("requires nested requirement (concept)", "C", p("template <class T> concept C = requires { requires sizeof(T) == 4; };\n"), p("template <class T> concept C = requires { requires sizeof(T) == 8; };\n"), "c++20"),
        ("requires simple requirement (concept)", "C", p("template <class T> concept C = requires (T t) { t + 1; };\n"), p("template <class T> concept C = requires (T t) { t - 1; };\n"), "c++20"),
        ("requires compound requirement noexcept", "C", p("template <class T> concept C = requires (T t) { { t + 1 } noexcept; };\n"), p("template <class T> concept C = requires (T t) { { t + 1 }; };\n"), "c++20"),
        ("decltype(auto) return", "f", p("decltype(auto) f(int& x) { g(1); return x; }\n"), p("decltype(auto) f(int& x) { g(1); return (x); }\n"), "c++20"),
        ("decltype(auto) local", "f", p("int f(int x) { g(1); decltype(auto) y = x; return y; }\n"), p("int f(int x) { g(1); decltype(auto) y = (x); return y; }\n"), "c++20"),
        ("decltype((x)) vs decltype(x)", "f", p("int f(int x) { g(1); return sizeof(decltype(x)); }\n"), p("int f(int x) { g(1); return sizeof(decltype((x))); }\n"), "c++20"),
        ("lambda template param default", "f", p("int f() { g(1); return []<int N = 1>() { return N; }(); }\n"), p("int f() { g(1); return []<int N = 2>() { return N; }(); }\n"), "c++20"),
        ("lambda template requires", "f", p("int f() { g(1); return []<class T> requires (sizeof(T) == 4) (T v) { return 0; }(1); }\n"), p("int f() { g(1); return []<class T> requires (sizeof(T) >= 4) (T v) { return 0; }(1); }\n"), "c++20"),
        ("lambda template param kind", "f", p("int f() { g(1); return []<class T>(T v) { return 0; }(1); }\n"), p("int f() { g(1); return []<typename T, class U = int>(T v) { return 0; }(1); }\n"), "c++20"),
        ("capture init", "f", p("int f() { g(1); return [v = 1] { return v; }(); }\n"), p("int f() { g(1); return [v = 2] { return v; }(); }\n"), "c++20"),
        ("capture init by ref", "f", p("int f(int x, int y) { g(1); return [&v = x] { return v; }(); }\n"), p("int f(int x, int y) { g(1); return [&v = y] { return v; }(); }\n"), "c++20"),
        ("capture default", "f", p("int f(int x) { g(1); return [=] { return x; }(); }\n"), p("int f(int x) { g(1); return [&] { return x; }(); }\n"), "c++20"),
        ("local class method body", "f", p("int f() { g(1); struct L { int m() { return 1; } }; return L().m(); }\n"), p("int f() { g(1); struct L { int m() { return 2; } }; return L().m(); }\n"), "c++20"),
        ("local class method default arg", "f", p("int f() { g(1); struct L { static int m(int a = 1) { return a; } }; return L::m(); }\n"), p("int f() { g(1); struct L { static int m(int a = 2) { return a; } }; return L::m(); }\n"), "c++20"),
        ("local enum value", "f", p("int f() { g(1); enum E { A = 1 }; return A; }\n"), p("int f() { g(1); enum E { A = 2 }; return A; }\n"), "c++20"),
        ("local using alias", "f", p("int f() { g(1); using T = int; return sizeof(T); }\n"), p("int f() { g(1); using T = long; return sizeof(T); }\n"), "c++20"),
        ("lambda default param", "f", p("int f() { g(1); return [](int v = 1) { return v; }(); }\n"), p("int f() { g(1); return [](int v = 2) { return v; }(); }\n"), "c++20"),
        ("lambda trailing return", "f", p("long f() { g(1); return [](int v) -> int { return v; }(1); }\n"), p("long f() { g(1); return [](int v) -> long { return v; }(1); }\n"), "c++20"),
        ("lambda noexcept", "f", p("bool f() { g(1); auto l = []() noexcept(true) {}; return noexcept(l()); }\n"), p("bool f() { g(1); auto l = []() noexcept(false) {}; return noexcept(l()); }\n"), "c++20"),
        ("lambda mutable", "f", p("int f() { g(1); auto l = [v = 1]() mutable { return v; }; return l(); }\n"), p("int f() { g(1); auto l = [v = 1]() { return v; }; return l(); }\n"), "c++20"),
        ("lambda attribute", "f", p("int f() { g(1); auto l = [] [[nodiscard]] () { return 1; }; return l(); }\n"), p("int f() { g(1); auto l = [] () { return 1; }; return l(); }\n"), "c++23"),
        ("alignas local", "f", p("int f() { g(1); alignas(8) int v = 0; return v; }\n"), p("int f() { g(1); alignas(16) int v = 0; return v; }\n"), "c++20"),
        ("local class base", "f", p("struct B1 { int a; }; struct B2 { int a; };\nint f() { g(1); struct L : B1 {}; return sizeof(L); }\n"), p("struct B1 { int a; }; struct B2 { int a; };\nint f() { g(1); struct L : B2 {}; return sizeof(L); }\n"), "c++20"),
        ("block-scope fn noexcept", "f", p("void f() { g(1); void k() noexcept(true); }\n"), p("void f() { g(1); void k() noexcept(false); }\n"), "c++20"),
        ("block-scope fn return type", "f", p("void f() { g(1); int k(); }\n"), p("void f() { g(1); long k(); }\n"), "c++20"),
        ("goto target", "f", p("void f(int x) { g(1); if (x) goto A; A:; B:; }\n"), p("void f(int x) { g(1); if (x) goto B; A:; B:; }\n"), "c++20"),
        ("static local init", "f", p("int f() { g(1); static int s = 1; return s; }\n"), p("int f() { g(1); static int s = 2; return s; }\n"), "c++20"),
        ("thread_local", "f", p("int f() { g(1); static int s = 1; return s; }\n"), p("int f() { g(1); thread_local int s = 1; return s; }\n"), "c++20"),
        ("local class member type", "f", p("int f() { g(1); struct L { int m; }; return sizeof(L); }\n"), p("int f() { g(1); struct L { long m; }; return sizeof(L); }\n"), "c++20"),
        ("local class bitfield width", "f", p("int f() { g(1); struct L { int m : 3; }; return sizeof(L); }\n"), p("int f() { g(1); struct L { int m : 4; }; return sizeof(L); }\n"), "c++20"),
        ("local class access", "f", p("int f() { g(1); struct L { int m; }; return sizeof(L); }\n"), p("int f() { g(1); struct L { private: int m; }; return sizeof(L); }\n"), "c++20"),
        ("local class final", "f", p("int f() { g(1); struct L { }; return sizeof(L); }\n"), p("int f() { g(1); struct L final { }; return sizeof(L); }\n"), "c++20"),
        ("local class virtual", "f", p("int f() { g(1); struct L { void m() {} }; return sizeof(L); }\n"), p("int f() { g(1); struct L { virtual void m() {} }; return sizeof(L); }\n"), "c++20"),
        ("local class implicit ctor (DMI vs none)", "f", p("int f() { g(1); struct L { int m = 0; }; L l; return l.m; }\n"), p("int f() { g(1); struct L { int m{}; }; L l; return l.m; }\n"), "c++20"),
        ("generic lambda auto param", "f", p("int f() { g(1); return [](auto v) { return 0; }(1); }\n"), p("int f() { g(1); return [](const auto& v) { return 0; }(1); }\n"), "c++20"),
        ("new placement", "f", p("void* operator new(decltype(sizeof 0), void*) noexcept;\nint f(int* p) { g(1); return *new (p) int(1); }\n"), p("void* operator new(decltype(sizeof 0), void*) noexcept;\nint f(int* p) { g(1); return *new (p) int(2); }\n"), "c++20"),
        ("if constexpr discarded", "f", p("int f() { g(1); if constexpr (true) { return 1; } else { return 2; } }\n"), p("int f() { g(1); if constexpr (true) { return 1; } else { return 3; } }\n"), "c++20"),
        ("consteval if", "f", p("int f() { g(1); if consteval { return 1; } else { return 2; } }\n"), p("int f() { g(1); if !consteval { return 1; } else { return 2; } }\n"), "c++23"),
        ("unused label name", "f", p("void f() { g(1); A:; }\n"), p("void f() { g(1); B:; }\n"), "c++20"),
        ("case range", "f", p("int f(int x) { g(1); switch (x) { case 1 ... 3: return 1; } return 0; }\n"), p("int f(int x) { g(1); switch (x) { case 1 ... 4: return 1; } return 0; }\n"), "c++20"),
        ("try catch type", "f", p("int f() { g(1); try { g(2); } catch (int) { return 1; } return 0; }\n"), p("int f() { g(1); try { g(2); } catch (long) { return 1; } return 0; }\n"), "c++20"),
        ("function-try ctor", "ctor", p("struct S { int m; S() try : m(1) { g(1); } catch (...) {} };\n"), p("struct S { int m; S() try : m(2) { g(1); } catch (...) {} };\n"), "c++20"),
        ("vla bound", "f", p("int f(int n) { g(1); int a[n + 1]; return sizeof(a); }\n"), p("int f(int n) { g(1); int a[n + 2]; return sizeof(a); }\n"), "c++20"),
        ("function-try free fn", "f", p("int f() try { g(1); return 1; } catch (int) { return 2; }\n"), p("int f() try { g(1); return 1; } catch (long) { return 2; }\n"), "c++20"),
        ("typeid", "f", p("namespace std { class type_info; }\nconst std::type_info& f() { g(1); return typeid(int); }\n"), p("namespace std { class type_info; }\nconst std::type_info& f() { g(1); return typeid(long); }\n"), "c++20"),
    ]
}

fn flat_units(p: &Parsed<'_>) -> BTreeMap<Digest, Vec<(GroupClass, Digest, String)>> {
    let paths: Vec<Vec<u8>> =
        p.sm.file_ids().map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default()).collect();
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
    common::index(&output)
        .into_iter()
        .map(|(k, v)| (k, v.into_iter().map(|u| (u.class, u.digest, u.name)).collect()))
        .collect()
}

struct SideInfo {
    per: BTreeMap<Digest, (String, Vec<(GroupClass, Digest)>, Digest, Option<String>, Result<Digest, TreeError>, Option<Digest>)>,
}

fn side_info(src: &str, std: &str, name: &str) -> Result<SideInfo, String> {
    parse_files(&[("main.cpp", src)], std, true, |p| {
        let units = flat_units(p);
        with_ctx(p, |c| {
            let mut per = BTreeMap::new();
            for e in c.entities() {
                let n = decl_name(p.ast, e);
                if n != name {
                    continue;
                }
                let Some(k) = c.entity_key(e) else { continue };
                let t = c.entity_tree(e);
                let def_t = c.definition_tree(e).map(|d| d.t_root);
                let base = t.base_offset as usize;
                let h = match src[base..].find("g(1)") {
                    Some(o) => holed_at_places(&t, &[ByteRange::new(o as u32, 4)]),
                    None => Err(TreeError::OutOfBounds),
                };
                let us: Vec<_> = units
                    .get(&k)
                    .into_iter()
                    .flatten()
                    .filter(|u| u.0 != GroupClass::Derived)
                    .map(|u| (u.0, u.1))
                    .collect();
                per.insert(
                    k,
                    (format!("{:?}", p.ast.decls.get(e).kind()), us, t.t_root, t.cause.map(|c| c.to_string()), h, def_t),
                );
            }
            SideInfo { per }
        })
    })
}

#[test]
fn zz_b_attribution_pairs() {
    let dir = std::path::Path::new("/Volumes/AgentWork/slip-helper/.build/review-185/b/pairs");
    let _ = std::fs::create_dir_all(dir);
    on_walk_stack(|| {
        let mut misses = Vec::new();
        for (i, (what, name, a, b, std)) in pairs().into_iter().enumerate() {
            let d = dir.join(format!("{i:02}"));
            let _ = std::fs::create_dir_all(&d);
            let _ = std::fs::write(d.join("a.cpp"), &a);
            let _ = std::fs::write(d.join("b.cpp"), &b);
            let _ = std::fs::write(d.join("std.txt"), std);
            let _ = std::fs::write(d.join("what.txt"), what);
            let sa = side_info(&a, std, name);
            let sb = side_info(&b, std, name);
            let (sa, sb) = match (sa, sb) {
                (Ok(x), Ok(y)) => (x, y),
                (ea, eb) => {
                    eprintln!("[{i:02}] {what}: PARSE {:?} / {:?}", ea.err().map(|e| e.lines().take(3).collect::<Vec<_>>().join(" ")), eb.err().map(|e| e.lines().take(3).collect::<Vec<_>>().join(" ")));
                    continue;
                }
            };
            for (k, (kind, ua, ta, ca, ha, da)) in &sa.per {
                let Some((_, ub, tb, cb, hb, db)) = sb.per.get(k) else {
                    eprintln!("[{i:02}] {what}: {name} ({kind}) key only on side A");
                    continue;
                };
                let flat_eq = ua == ub;
                let t_eq = ta == tb;
                let h_eq = ha.is_ok() && ha == hb;
                let verdict = if !flat_eq && t_eq && ca.is_none() && cb.is_none() { "MISS(t)" } else if !flat_eq && h_eq && ca.is_none() && cb.is_none() { "MISS(holed)" } else { "ok" };
                eprintln!(
                    "[{i:02}] {what}: {name} ({kind}) flat_eq {flat_eq} t_eq {t_eq} holed_eq {h_eq} def_t_eq {} cause {:?}/{:?} holed {:?}/{:?} -> {verdict}",
                    da == db, ca, cb, ha.as_ref().map(|_| ()), hb.as_ref().map(|_| ())
                );
                if verdict != "ok" {
                    misses.push(format!("{what}"));
                }
            }
            if sa.per.is_empty() {
                eprintln!("[{i:02}] {what}: no entity named {name}");
            }
        }
        eprintln!("attribution pair misses: {misses:?}");
    });
}

// ===========================================================================
// WA6: boundary sweep with and without decl extents, macros and includes.

fn covers(e: (u32, u32), r: ByteRange) -> bool {
    if r.is_empty() { e.0 < r.offset && r.offset < e.1 } else { e.0 <= r.offset && r.end() <= e.1 }
}

/// Written strict descendants of `n` whose own extent covers `r` and is smaller than `n`'s.
fn smaller_written_cover(n: &TreeNode, r: ByteRange) -> Option<(u32, u32)> {
    let own = n.extent.map(|e| (e.offset, e.end()));
    let mut st: Vec<&TreeNode> = n.children.iter().collect();
    while let Some(c) = st.pop() {
        if c.flags.written() && !c.flags.synthetic_list() {
            if let Some(e) = c.extent {
                let ce = (e.offset, e.end());
                if covers(ce, r) && Some(ce) != own {
                    return Some(ce);
                }
            }
        }
        st.extend(c.children.iter());
    }
    None
}

#[test]
fn zz_b_wa6_boundary_sweep() {
    let inc = "  g(10);\n  g(11);\n";
    let cases: Vec<(&str, Vec<(&str, &str)>, &str)> = vec![
        ("plain", vec![("main.cpp", "int g(int); int h(int, int);\nstruct R { int* begin(); int* end(); };\nint f(int x, R v) {\n  g(x + 1);\n  for (int e : v) g(e);\n  if (int q = x) g(q);\n  int a = 1, b = 2;\n  x = h(a, b) + g((x));\n  return x < 2 ? (int)x : g(-x);\n}\n")], "f"),
        ("ctor", vec![("main.cpp", "int g(int);\nstruct S { int a = 1; int b; S(int v) noexcept : b(v + 2) { g(3); } int m() const { return a + b; } };\n")], "S"),
        ("macros", vec![("main.cpp", "int g(int);\n#define CALL(x) g(x)\n#define TWO g(1); g(2);\n#define ARG 7\n#define ID(x) x\nint f(int x) {\n  CALL(x + 1);\n  TWO\n  g(ARG);\n  g(ID(x) + ID(2));\n  return ID(x);\n}\n")], "f"),
        ("include", vec![("main.cpp", "int g(int);\nint f(int x) {\n  g(1);\n#include \"body.inc\"\n  g(2);\n  return x;\n}\n"), ("body.inc", inc)], "f"),
        ("lambda", vec![("main.cpp", "int g(int);\nint f(int x) { auto l = [x, y = x + 1](int v) mutable -> int { return v + x + y; }; return l(2) + [](auto w) { return w; }(3); }\n")], "f"),
        ("template", vec![("main.cpp", "int g(int);\ntemplate <class T> int f(T x) { g(1); return x + T(2); }\nint u = f(1);\n")], "f"),
    ];
    on_walk_stack(|| {
        for (label, files, name) in &cases {
            for tables in [true, false] {
                let src = files[0].1;
                let r = parse_files(files, "c++20", tables, |p| {
                    with_ctx(p, |c| {
                        let mut out = Vec::new();
                        for e in c.entities() {
                            if decl_name(p.ast, e) != *name {
                                continue;
                            }
                            out.push(c.entity_tree(e));
                            if let Some(d) = c.definition_tree(e) {
                                out.push(d);
                            }
                        }
                        out
                    })
                });
                let trees = match r {
                    Ok(t) => t,
                    Err(e) => {
                        eprintln!("{label}: parse error {e}");
                        continue;
                    }
                };
                for t in &trees {
                    if t.cause.is_some() {
                        eprintln!("{label} tables={tables}: cause {:?}", t.cause);
                        continue;
                    }
                    let mut bounds_set = BTreeSet::new();
                    let mut st = vec![&t.root];
                    while let Some(n) = st.pop() {
                        if let Some(e) = n.extent {
                            bounds_set.insert(e.offset);
                            bounds_set.insert(e.end());
                        }
                        st.extend(n.children.iter());
                    }
                    let mut ranges = BTreeSet::new();
                    for &b in &bounds_set {
                        ranges.insert(ByteRange::new(b, 0));
                        ranges.insert(ByteRange::new(b, 1));
                        if b > 0 {
                            ranges.insert(ByteRange::new(b - 1, 1));
                        }
                    }
                    let (mut n_node, mut n_run, mut n_unal, mut n_oob, mut n_shallow, mut larger, mut spine_dis, mut other) = (0, 0, 0, 0, 0, Vec::new(), Vec::new(), 0);
                    for &r in &ranges {
                        let loc = locate_in_tree(t, r);
                        match &loc {
                            Ok(Hole::Node { path }) => {
                                n_node += 1;
                                let h = node_at(&t.root, &path.0);
                                if let Some(s) = smaller_written_cover(h, r) {
                                    larger.push(format!("{r:?} `{}` -> Node `{}` but `{}` covers", text_of(src, t, r.offset, r.end()), h.extent.map(|e| text_of(src, t, e.offset, e.end())).unwrap_or_default(), text_of(src, t, s.0, s.1)));
                                }
                            }
                            Ok(Hole::ListRun { path, start, end }) => {
                                n_run += 1;
                                let h = node_at(&t.root, &path.0);
                                for i in *start..*end {
                                    let c = &h.children[i as usize];
                                    if end - start == 1 {
                                        if c.flags.written() && c.extent.is_some_and(|e| covers((e.offset, e.end()), r)) {
                                            larger.push(format!("{r:?} `{}` -> run [{start}..{end}) but child covers", text_of(src, t, r.offset, r.end())));
                                        }
                                    }
                                }
                                for c in &h.children {
                                    if let Some(s) = smaller_written_cover(c, r) {
                                        larger.push(format!("{r:?} `{}` -> run [{start}..{end}) in `{}` but `{}` covers", text_of(src, t, r.offset, r.end()), h.extent.map(|e| text_of(src, t, e.offset, e.end())).unwrap_or_default(), text_of(src, t, s.0, s.1)));
                                        break;
                                    }
                                }
                            }
                            Err(TreeError::Unaligned) => n_unal += 1,
                            Err(TreeError::OutOfBounds) => n_oob += 1,
                            Err(_) => other += 1,
                        }
                        // Spine agreement.
                        if let Ok(sp) = spine(t, &[r]) {
                            let d = Spine::decode(&sp.encode()).unwrap();
                            let via = holed_from_spine(&d, t.t_root, t.a_root, &[r]);
                            let direct = holed_at_places(t, &[r]);
                            if via != direct {
                                if matches!(via, Err(TreeError::SpineTooShallow)) { n_shallow += 1; }
                                if spine_dis.len() < 5 {
                                    spine_dis.push(format!("{r:?} `{}` direct {:?} via {:?}", text_of(src, t, r.offset, r.end()), direct.as_ref().map(|_| ()), via.as_ref().map(|_| ())));
                                }
                            }
                        }
                    }
                    eprintln!("{label} tables={tables}: {} ranges: node {n_node} run {n_run} unaligned {n_unal} oob {n_oob} other {other}; LARGER {}; spine disagreements {} (too shallow {n_shallow})", ranges.len(), larger.len(), spine_dis.len());
                    for l in larger.iter().take(12) {
                        eprintln!("    LARGER {l}");
                    }
                    for l in &spine_dis {
                        eprintln!("    SPINE {l}");
                    }
                }
            }
        }
    });
}

/// `decl_extents` on vs off: does the tree digest itself change?
#[test]
fn zz_b_decl_extents_stability() {
    let srcs = [
        ("int g(int);\n[[nodiscard]] int f(int x) { int y = x; g(y); return y; }\n", "f"),
        ("int g(int);\ntemplate <class T> int f(T x) { T y = x; g(y); return y; }\nint u = f(1);\n", "f"),
        ("int g(int);\nstatic inline int f(int x) { for (int e = 0; e < x; ++e) g(e); return x; }\n", "f"),
        ("int g(int);\nstruct S { int m; explicit S(int v) : m(v) { int w = v; g(w); } };\n", "S"),
    ];
    on_walk_stack(|| {
        for (src, name) in srcs {
            let on = tree_named(src, name, true);
            let off = tree_named(src, name, false);
            eprintln!(
                "{}: base {} vs {}; t equal {}; a equal {}",
                src.lines().nth(1).unwrap_or(""),
                on.base_offset,
                off.base_offset,
                on.t_root == off.t_root,
                on.a_root == off.a_root
            );
        }
    });
}

// ===========================================================================
// WA7: adversarial sizes.

fn deep_chain_bytes(levels: usize) -> Vec<u8> {
    use slip_model::wire::Encoder;
    let mut e = Encoder::new();
    e.u8(1).count(0).count(0).u8(0);
    for i in 0..levels {
        e.digest(&Digest([1; 32])).u8(0).bool(false);
        if i + 1 == levels {
            e.uv(0);
        } else {
            e.uv(1);
            e.u8(2);
        }
    }
    e.into_bytes()
}

#[test]
fn zz_b_wa7_ten_million_levels() {
    // On the default test thread (2 MiB), not the walk stack.
    let t0 = Instant::now();
    let bytes = deep_chain_bytes(10_000_000);
    let made = t0.elapsed();
    let h0 = vm_hwm_kb();
    let t1 = Instant::now();
    let r = Spine::decode(&bytes);
    eprintln!(
        "10M-level spine: {} bytes made in {made:?}; decode {:?} in {:?}; HWM {} -> {} kB",
        bytes.len(),
        r.as_ref().map(|_| ()),
        t1.elapsed(),
        h0,
        vm_hwm_kb()
    );
    drop(r);
    // Just under the limit: 65_536 / 2 levels of node+leaf.
    for levels in [32_000usize, 32_768, 32_769] {
        let bytes = deep_chain_bytes(levels);
        let t1 = Instant::now();
        let r = Spine::decode(&bytes);
        let dec = t1.elapsed();
        let c = r.as_ref().map(|s| check(s, Digest([0; 32]), Digest([0; 32])));
        let l = r.as_ref().map(|s| locate_in_spine(s, ByteRange::new(0, 1)));
        eprintln!("{levels}-level spine: decode {:?} in {dec:?}; check {c:?}; locate {l:?} in {:?}", r.as_ref().map(|_| ()), t1.elapsed());
    }
}

/// A FullTree head claiming `MAX_DECODE_ITEMS` children, repeated `k` times.
fn child_count_bomb(k: usize) -> Vec<u8> {
    use slip_model::wire::Encoder;
    let mut e = Encoder::new();
    e.u8(1).count(0).count(0).u8(1);
    for _ in 0..k {
        e.digest(&Digest([1; 32])).u8(0).bool(false).uv(2_000_000);
    }
    e.into_bytes()
}

#[test]
fn zz_b_wa7_child_count_bomb() {
    for k in [1usize, 2, 4] {
        let bytes = child_count_bomb(k);
        let before = vm_rss_kb();
        let h0 = vm_hwm_kb();
        let t0 = Instant::now();
        let r = Spine::decode(&bytes);
        eprintln!(
            "FullTree child-count bomb k={k}: {} input bytes -> {:?} in {:?}; RSS before {before} kB, HWM {h0} -> {} kB",
            bytes.len(),
            r.as_ref().map(|_| ()),
            t0.elapsed(),
            vm_hwm_kb()
        );
    }
}

#[test]
fn zz_b_wa7_long_sibling_list() {
    use slip_model::wire::Encoder;
    let n = 1_999_999usize;
    let mut e = Encoder::new();
    e.u8(1).count(0).count(0).u8(1);
    e.digest(&Digest([1; 32])).u8(NodeFlags::IS_LIST).bool(false).uv(n as u64);
    for i in 0..n {
        e.digest(&Digest([(i % 251) as u8; 32])).u8(0).bool(true).uv(i as u64).uv(1).bool(false).uv(0);
    }
    let bytes = e.into_bytes();
    let h0 = vm_hwm_kb();
    let t0 = Instant::now();
    let r = Spine::decode(&bytes).unwrap();
    let dec = t0.elapsed();
    let SpineBody::FullTree(root) = &r.body else { panic!() };
    let (t, a) = (root.t_digest, root.a_digest);
    let t1 = Instant::now();
    let c = check(&r, t, a);
    let chk = t1.elapsed();
    let t2 = Instant::now();
    let h = holed_from_spine(&r, t, a, &[ByteRange::new(1_000_000, 1), ByteRange::new(5, 0)]);
    eprintln!(
        "FullTree list of {n}: {} bytes, decode {dec:?}, check {c:?} {chk:?}, holed {:?} {:?}; HWM {h0} -> {} kB",
        bytes.len(),
        h.as_ref().map(|_| ()),
        t2.elapsed(),
        vm_hwm_kb()
    );
}

/// A synthetic deep FullTree chain (each node strictly inside its parent),
/// honest by construction: decode recomputes its caches and roots.
fn deep_tree_bytes(levels: usize) -> Vec<u8> {
    use slip_model::wire::Encoder;
    let mut e = Encoder::new();
    e.u8(1).count(0).count(0).u8(1);
    let width = (levels as u32) * 2 + 2;
    for i in 0..levels {
        let off = i as u32;
        let len = width - 2 * off;
        e.digest(&Digest([2; 32])).u8(NodeFlags::WRITTEN).bool(true).uv(u64::from(off)).uv(u64::from(len)).bool(false);
        e.uv(if i + 1 == levels { 0 } else { 1 });
    }
    e.into_bytes()
}

#[test]
fn zz_b_wa7_deep_honest_fulltree_on_small_stacks() {
    for levels in [10_000usize, 30_000, 65_000] {
        let bytes = deep_tree_bytes(levels);
        for stack in [2usize << 20, 8 << 20] {
            let b = bytes.clone();
            let r = on_stack(stack, move || {
                let s = Spine::decode(&b).unwrap();
                let SpineBody::FullTree(root) = &s.body else { panic!() };
                let (t, a) = (root.t_digest, root.a_digest);
                let site = ByteRange::new(levels as u32 - 1, 1);
                let t0 = Instant::now();
                let h = holed_from_spine(&s, t, a, &[site]);
                let el = t0.elapsed();
                (h.is_ok(), el)
            });
            eprintln!("deep FullTree {levels} levels, stack {} MiB: {:?}", stack >> 20, r.map_err(|_| "PANIC/abort"));
        }
    }
}

#[test]
fn zz_b_wa7_wide_trie_and_deep_pruned() {
    on_walk_stack(|| {
        // Many places in one 10k-statement block.
        let mut src = String::from("void g(int);\nvoid f() {\n");
        for i in 0..10_000 {
            src.push_str(&format!("  g({});\n", 100_000 + i));
        }
        src.push_str("}\n");
        let t = tree_named(&src, "f", true);
        for k in [100usize, 1_000, 5_000] {
            let places: Vec<ByteRange> = (0..k).map(|i| rel(&src, &t, &format!("{}", 100_000 + i * (10_000 / k)), 0)).collect();
            let t0 = Instant::now();
            let sp = spine(&t, &places).unwrap();
            let built = t0.elapsed();
            let enc = sp.encode();
            let d = Spine::decode(&enc).unwrap();
            let t1 = Instant::now();
            let h = holed_from_spine(&d, t.t_root, t.a_root, &places);
            let v = t1.elapsed();
            let t2 = Instant::now();
            let direct = holed_at_places(&t, &places);
            eprintln!("10k block, {k} places: spine {} B full={} built {built:?}; holed_from_spine {v:?} ok={} ; direct {:?}", enc.len(), sp.is_full_tree(), h == direct, t2.elapsed());
        }
        // Adversarial hole sets through the public `holed`.
        if std::env::var("ZZ_DEEP_PATH").is_ok() {
            let deep = Hole::Node { path: slip_digest::tree::NodePath(vec![0; 200_000]) };
            let r = holed(&t, &[deep]);
            eprintln!("holed with a 200k-deep nonexistent path: {:?}", r.map(|_| ()));
        }
        let runs: Vec<Hole> = (0..200_000u32).map(|i| Hole::Node { path: slip_digest::tree::NodePath(vec![1, i % 10_000, 0, 1, 0]) }).collect();
        let t0 = Instant::now();
        let r = holed(&t, &runs);
        eprintln!("holed with 200k node holes (dup) over 10k statements: {:?} in {:?}", r.map(|_| ()), t0.elapsed());
        let mixed: Vec<Hole> = (0..10_000u32).flat_map(|i| [Hole::Node { path: slip_digest::tree::NodePath(vec![1, i]) }, Hole::Node { path: slip_digest::tree::NodePath(vec![1, i, 0, 1, 0]) }, Hole::ListRun { path: slip_digest::tree::NodePath(vec![1]), start: i, end: i }]).collect();
        let t0 = Instant::now();
        let r = holed(&t, &mixed);
        eprintln!("holed with nested node holes + gap runs at every statement: {:?} in {:?}", r.map(|_| ()), t0.elapsed());
        let runs: Vec<Hole> = (0..200_000u32).map(|i| Hole::ListRun { path: slip_digest::tree::NodePath(vec![1]), start: i % 9_000, end: i % 9_000 + 3 }).collect();
        let t0 = Instant::now();
        let r = holed(&t, &runs);
        eprintln!("holed with 200k overlapping runs: {:?} in {:?}", r.map(|_| ()), t0.elapsed());
    });
}

#[test]
fn zz_b_wa7_deep_hole_trie_drop_small_stack() {
    // Build a 20k-term chain on the walk stack, then compute holed on 2 / 8 MiB threads.
    let n = 20_000usize;
    let body: String = (0..n).map(|i| if i == 0 { "x".to_string() } else { " + x".to_string() }).collect();
    let src = format!("int f(int x) {{ return {body}; }}\n");
    let (t, site) = on_walk_stack(|| {
        let t = tree_named(&src, "f", true);
        let site = rel(&src, &t, "x", 1);
        (t, site)
    });
    let full = Spine { places: vec![site], body: SpineBody::FullTree(on_walk_stack(|| t.root.clone())) };
    let bytes = on_walk_stack(|| full.encode());
    on_walk_stack(move || drop(full));
    for stack in [2usize << 20, 8 << 20] {
        let b = bytes.clone();
        let (tr, ar) = (t.t_root, t.a_root);
        let r = on_stack(stack, move || {
            let s = Spine::decode(&b).unwrap();
            let h = holed_from_spine(&s, tr, ar, &[site]);
            h.is_ok()
        });
        eprintln!("20k chain FullTree holed_from_spine on {} MiB: {:?}", stack >> 20, r.map_err(|_| "PANIC"));
    }
    on_walk_stack(move || drop(t));
}

// ===========================================================================
// SF1, SF2, SF3, SF4.

#[test]
fn zz_b_sf1_fulltree_caches() {
    on_walk_stack(|| {
        let src = "int g(int);\nint f(int x) { g(x + 1); return x; }\n";
        let t = tree_named(src, "f", true);
        let site = rel(src, &t, "1", 0);
        let paths: Vec<Vec<u32>> = vec![vec![], vec![1], vec![1, 0], vec![1, 0, 0]];
        for p in paths {
            for field in ["t", "a", "bounds", "bounds_none", "any_unknown"] {
                let mut root = t.root.clone();
                let mut cur = &mut root;
                for &i in &p {
                    cur = &mut cur.children[i as usize];
                }
                match field {
                    "t" => cur.t_digest = flip(&cur.t_digest),
                    "a" => cur.a_digest = flip(&cur.a_digest),
                    "bounds" => cur.bounds = cur.bounds.map(|(l, h)| (l, h + 1)),
                    "bounds_none" => cur.bounds = None,
                    _ => cur.any_unknown = !cur.any_unknown,
                }
                let s = Spine { places: vec![site], body: SpineBody::FullTree(root) };
                eprintln!("SF1 path {p:?} {field}: check {:?}; holed {:?}", check(&s, t.t_root, t.a_root), holed_from_spine(&s, t.t_root, t.a_root, &[site]).map(|_| ()));
            }
        }
    });
}

#[test]
fn zz_b_sf2_any_unknown() {
    on_walk_stack(|| {
        let main = "int g(int);\nint f(int x) {\n  g(1);\n#include \"body.inc\"\n  g(2);\n  return x;\n}\n";
        let inc = "  g(10);\n  g(11);\n";
        let t = parse_files(&[("main.cpp", main), ("body.inc", inc)], "c++20", true, |p| {
            with_ctx(p, |c| {
                let e = c.entities().into_iter().find(|&e| decl_name(p.ast, e) == "f").unwrap();
                c.entity_tree(e)
            })
        })
        .unwrap();
        eprintln!("include entity: cause {:?}, root any_unknown {}", t.cause, t.root.any_unknown);
        let body = node_at(&t.root, &[1]);
        for (i, c) in body.children.iter().enumerate() {
            eprintln!("  stmt {i}: ext {:?} bounds {:?} written {} any_unknown {}", c.extent.map(|e| e.bounds()), c.bounds, c.flags.written(), c.any_unknown);
        }
        let inc_line = rel(main, &t, "#include \"body.inc\"", 0);
        for r in [inc_line, ByteRange::new(inc_line.offset, 0), ByteRange::new(inc_line.end(), 0), rel(main, &t, "g(2)", 0), rel(main, &t, "1", 0)] {
            let d = locate_in_tree(&t, r);
            let sp = spine(&t, &[r]);
            let via = sp.as_ref().map(|s| holed_from_spine(s, t.t_root, t.a_root, &[r]).map(|_| ()));
            eprintln!("  range {r:?} `{}`: tree {:?}; spine {:?}", text_of(main, &t, r.offset, r.end()), d, via);
        }
        // A spine built for `g(2)` with the included statements pruned: forge their any_unknown to false.
        let sp = spine(&t, &[rel(main, &t, "1", 0)]).unwrap();
        if let SpineBody::Pruned(root) = &sp.body {
            let mut r = root.clone();
            let mut n = 0;
            walk_node(&mut r, 0, &mut |v| {
                if let Visit::Merkle(SpineMerkle::Pruned { any_unknown, .. }, _) = v {
                    if *any_unknown {
                        n += 1;
                    }
                }
            });
            eprintln!("  spine for `1`: pruned blocks with any_unknown {n}");
            for r in [inc_line, ByteRange::new(inc_line.offset, 0), ByteRange::new(inc_line.end(), 0), ByteRange::new(inc_line.offset + 3, 2)] {
                eprintln!("    locate_in_spine(spine for `1`, {r:?}) = {:?}; holed_from_spine {:?}", locate_in_spine(&sp, r), holed_from_spine(&sp, t.t_root, t.a_root, &[r]).map(|_| ()));
            }
        }
    });
}

#[test]
fn zz_b_sf3_places_flip() {
    on_walk_stack(|| {
        let src = "int g(int);\nint f(int x) { g(x + 1); g(2); return x; }\n";
        let t = tree_named(src, "f", true);
        let s1 = rel(src, &t, "1", 0);
        let sp = spine(&t, &[s1]).unwrap();
        let ranges = probe_ranges(&t);
        let mut diffs = 0;
        for places in [vec![], vec![ByteRange::new(0, 1)], vec![rel(src, &t, "g(2)", 0)], vec![ByteRange::new(0, 0), ByteRange::new(9999, 3)]] {
            let mut alt = sp.clone();
            alt.places = places.clone();
            let alt = Spine::decode(&alt.encode()).unwrap();
            for &r in &ranges {
                if locate_in_spine(&alt, r) != locate_in_spine(&sp, r)
                    || holed_from_spine(&alt, t.t_root, t.a_root, &[r]) != holed_from_spine(&sp, t.t_root, t.a_root, &[r])
                    || copy_source_from_spine(&alt, t.t_root, t.a_root, r) != copy_source_from_spine(&sp, t.t_root, t.a_root, r)
                {
                    diffs += 1;
                }
            }
            eprintln!("SF3 places {places:?}: check {:?}; key changes {}", check(&alt, t.t_root, t.a_root), alt.key(t.t_root, t.a_root) != sp.key(t.t_root, t.a_root));
        }
        eprintln!("SF3: {diffs} differing locate/holed/copy results over {} ranges x 4 place sets", ranges.len());
    });
}

#[test]
fn zz_b_sf4_paren_casts() {
    on_walk_stack(|| {
        let cases = [
            ("((x))", "x", "((42))", "42"),
            ("((short)(x))", "x", "((short)(42))", "42"),
            ("(short)((x))", "x", "(short)((42))", "42"),
            ("static_cast<int>((x))", "x", "static_cast<int>((42))", "42"),
            ("(+(x))", "x", "(+(42))", "42"),
            ("((x))", "(x)", "((42))", "(42)"),
            ("((x))", "((x))", "((42))", "((42))"),
            ("((r))", "r", "((42))", "42"),
            ("((v))", "v", "((42))", "42"),
            ("((x))", "x", "((y))", "y"),
            ("((x))", "x", "((l))", "l"),
        ];
        for (a, sa, b, sb) in cases {
            let mk = |e: &str| format!("int g(int); int y; long l;\nint f(int x, int& r, volatile int v) {{ return g({e}); }}\n");
            let (pa, pb) = (mk(a), mk(b));
            let ta = tree_named(&pa, "f", true);
            let tb = tree_named(&pb, "f", true);
            let base_a = pa[ta.base_offset as usize..].find("g(").unwrap() as u32 + 2;
            let base_b = pb[tb.base_offset as usize..].find("g(").unwrap() as u32 + 2;
            let ra = ByteRange::new(base_a + a.find(sa).unwrap() as u32 + if sa == "x" || sa == "r" || sa == "v" { a[a.find(sa).unwrap()..].find(sa).unwrap() as u32 } else { 0 }, sa.len() as u32);
            let ra = { let off = pa[ta.base_offset as usize..].find(&format!("g({a})")).unwrap() as u32 + 2; let i = a.rfind(sa).unwrap() as u32; if sa.starts_with('(') { ByteRange::new(off + a.find(sa).unwrap() as u32, sa.len() as u32) } else { ByteRange::new(off + i, sa.len() as u32) } };
            let rb = { let off = pb[tb.base_offset as usize..].find(&format!("g({b})")).unwrap() as u32 + 2; let i = b.rfind(sb).unwrap() as u32; if sb.starts_with('(') { ByteRange::new(off + b.find(sb).unwrap() as u32, sb.len() as u32) } else { ByteRange::new(off + i, sb.len() as u32) } };
            let ha = holed_at_places(&ta, &[ra]);
            let hb = holed_at_places(&tb, &[rb]);
            let spa = spine(&ta, &[ra]).map(|s| holed_from_spine(&Spine::decode(&s.encode()).unwrap(), ta.t_root, ta.a_root, &[ra]));
            eprintln!(
                "SF4 g({a}) site `{}` vs g({b}) site `{}`: holed equal {} ({:?}/{:?}); spine agrees {}",
                text_of(&pa, &ta, ra.offset, ra.end()),
                text_of(&pb, &tb, rb.offset, rb.end()),
                ha.is_ok() && ha == hb,
                ha.as_ref().map(|_| ()),
                hb.as_ref().map(|_| ()),
                spa.as_ref().ok() == Some(&ha)
            );
        }
    });
}

// ===========================================================================
// SF6 / SF7: fallback rule and timings.

#[test]
fn zz_b_sf6_sf7_chains() {
    for n in [5_000usize, 10_000, 20_000, 50_000] {
        let body: String = (0..n).map(|i| if i == 0 { "x".to_string() } else { " + x".to_string() }).collect();
        let src = format!("int f(int x) {{ return {body}; }}\n");
        on_walk_stack(|| {
            parse_files(&[("main.cpp", &src)], "c++20", true, |p| {
                // Kiln's extents alone, for every expression.
                let toks = p.unit().tokens();
                let t0 = Instant::now();
                let ee = slip_kiln::kiln::parse::ExprExtents::new(p.ast, p.sm, toks.interner(), toks.lex_options());
                let mut some = 0usize;
                for e in (1..=p.ast.exprs.len()).filter_map(|i| slip_kiln::kiln::ast::ExprId::try_new(i as u32)) {
                    if ee.written_extent(e).is_some() {
                        some += 1;
                    }
                }
                let kiln_time = t0.elapsed();
                let t1 = Instant::now();
                let t = with_ctx(p, |c| {
                    let e = c.entities().into_iter().find(|&e| decl_name(p.ast, e) == "f").unwrap();
                    c.entity_tree(e)
                });
                let tree_time = t1.elapsed();
                let full_len = Spine { places: vec![], body: SpineBody::FullTree(t.root.clone()) }.encode().len();
                let mut line = format!("chain {n}: Kiln written_extent over {} exprs ({some} some) {kiln_time:?}; entity_tree {tree_time:?}; full tree {full_len} B;", p.ast.exprs.len());
                for (label, needle, nth) in [("innermost", "x", 1usize), ("middle", "x", n / 2), ("outermost", "x", n)] {
                    let site = rel(&src, &t, needle, nth);
                    let t2 = Instant::now();
                    let sp = spine(&t, &[site]).unwrap();
                    let st = t2.elapsed();
                    let enc = sp.encode();
                    let ok_rule = sp.is_full_tree() || enc.len() < full_len;
                    let t3 = Instant::now();
                    let dec = Spine::decode(&enc);
                    let h = dec.as_ref().map(|d| holed_from_spine(d, t.t_root, t.a_root, &[site]).is_ok());
                    line.push_str(&format!(" [{label}: {} {} B, rule ok {ok_rule}, spine {st:?}, decode+holed {:?} in {:?}]", if sp.is_full_tree() { "full" } else { "pruned" }, enc.len(), h.map_err(|e| e.to_string()), t3.elapsed()));
                }
                eprintln!("{line}");
                drop(t);
            })
            .unwrap();
        });
    }
}

// ===========================================================================
// Indeterminate trees on every path.

#[test]
fn zz_b_indeterminate_paths() {
    on_walk_stack(|| {
        // Find an entity with a cause in a few candidates.
        let cands = [
            "int g(int);\nint f(int n) { g(1); int a[n + 1]; return sizeof(a); }\n",
            "int g(int);\nvoid f() { g(1); void k(int = [] { return 1; }()); }\n",
            "int g(int);\ntemplate <class T> struct S { int m; S(T v) : m(v) { g(1); } };\nS<int> s(1);\n",
            "int g(int);\nint f() { g(1); return ({ 1; }); }\n",
        ];
        for src in cands {
            let r = parse_files(&[("main.cpp", src)], "c++20", true, |p| {
                with_ctx(p, |c| {
                    let e = c.entities().into_iter().find(|&e| { let n = decl_name(p.ast, e); n == "f" || n == "ctor" }).unwrap();
                    c.entity_tree(e)
                })
            });
            let t = match r { Ok(t) => t, Err(e) => { eprintln!("indeterminate candidate does not parse: {}", e.lines().take(3).collect::<Vec<_>>().join(" ")); continue; } };
            let Some(cause) = t.cause else {
                eprintln!("no cause: {}", src.lines().nth(1).unwrap());
                continue;
            };
            let site = ByteRange::new(src[t.base_offset as usize..].find("g(1)").unwrap() as u32, 4);
            let full = Spine { places: vec![site], body: SpineBody::FullTree(t.root.clone()) };
            let full_dec = Spine::decode(&full.encode()).unwrap();
            // Strip the flag (a spine that hides indeterminacy): does check still refuse?
            let mut stripped = t.root.clone();
            stripped.flags = NodeFlags(stripped.flags.0 & !NodeFlags::INDETERMINATE);
            let strip = Spine { places: vec![site], body: SpineBody::FullTree(stripped) };
            let strip_dec = Spine::decode(&strip.encode()).unwrap();
            eprintln!(
                "cause {cause}: locate {:?} holed {:?} at_places {:?} spine {:?} copy {:?} | FullTree check {:?} holed_from_spine {:?} copy_from_spine {:?} locate_in_spine {:?} | flag stripped: check {:?}",
                locate_in_tree(&t, site).map(|_| ()),
                holed(&t, &[]).map(|_| ()),
                holed_at_places(&t, &[site]).map(|_| ()),
                spine(&t, &[site]).map(|_| ()),
                copy_source_from_tree(&t, site).map(|_| ()),
                check(&full_dec, t.t_root, t.a_root),
                holed_from_spine(&full_dec, t.t_root, t.a_root, &[site]).map(|_| ()),
                copy_source_from_spine(&full_dec, t.t_root, t.a_root, site).map(|_| ()),
                locate_in_spine(&full_dec, site).map(|_| ()),
                check(&strip_dec, t.t_root, t.a_root),
            );
        }
    });
}

/// Parameterised by env: ZZ_LEVELS, ZZ_STACK_KB, ZZ_STEP (decode|check|locate|holed|copy|spine_drop|all).
#[test]
fn zz_b_wa7_deep_step() {
    let Ok(levels) = std::env::var("ZZ_LEVELS") else { return };
    let levels: usize = levels.parse().unwrap();
    let stack: usize = std::env::var("ZZ_STACK_KB").unwrap().parse::<usize>().unwrap() * 1024;
    let step = std::env::var("ZZ_STEP").unwrap();
    let bytes = deep_tree_bytes(levels);
    // Decode on the big stack unless the step is decode.
    let dec_on = |b: Vec<u8>| Spine::decode(&b).unwrap();
    let s = if step == "decode" {
        let r = on_stack(stack, move || { let t0 = Instant::now(); let s = Spine::decode(&bytes).map(|_| ()); (s, t0.elapsed()) });
        eprintln!("STEP decode levels {levels} stack {} KiB: {:?}", stack / 1024, r.map_err(|_| "panic"));
        return;
    } else {
        on_walk_stack(move || dec_on(bytes))
    };
    let SpineBody::FullTree(root) = &s.body else { panic!() };
    let (t, a) = (root.t_digest, root.a_digest);
    let site = ByteRange::new(levels as u32 - 1, 1);
    if step == "spine_drop" {
        let r = on_stack(stack, move || { let t0 = Instant::now(); drop(s); t0.elapsed() });
        eprintln!("STEP spine_drop levels {levels} stack {} KiB: {:?}", stack / 1024, r.map_err(|_| "panic"));
        return;
    }
    let sr = &s;
    let r = on_stack(stack, move || {
        let s = sr;
        let t0 = Instant::now();
        let out = match step.as_str() {
            "check" => format!("{:?}", check(&s, t, a)),
            "locate" => format!("{:?}", locate_in_spine(&s, site).map(|h| match h { Hole::Node { path } => path.0.len(), _ => 0 })),
            "holed" => format!("{:?}", holed_from_spine(&s, t, a, &[site]).map(|_| ())),
            "copy" => format!("{:?}", copy_source_from_spine(&s, t, a, site).map(|_| ())),
            _ => unreachable!(),
        };
        (out, t0.elapsed())
    });
    eprintln!("STEP levels {levels} stack {} KiB: {:?}", stack / 1024, r.map_err(|_| "panic"));
    on_walk_stack(move || drop(s));
}

/// Parameterised by env: ZZ_N (terms), ZZ_STEP.
#[test]
fn zz_b_chain_step() {
    let Ok(n) = std::env::var("ZZ_N") else { return };
    let n: usize = n.parse().unwrap();
    let step = std::env::var("ZZ_STEP").unwrap();
    let body: String = (0..n).map(|i| if i == 0 { "x".to_string() } else { " + x".to_string() }).collect();
    let src = format!("int f(int x) {{ return {body}; }}\n");
    eprintln!("STEP {step} n {n}: parsing");
    on_walk_stack(|| {
        parse_files(&[("main.cpp", &src)], "c++20", true, |p| {
            eprintln!("STEP {step} n {n}: parsed");
            if step == "kiln" {
                let toks = p.unit().tokens();
                let t0 = Instant::now();
                let ee = slip_kiln::kiln::parse::ExprExtents::new(p.ast, p.sm, toks.interner(), toks.lex_options());
                let mut some = 0usize;
                for e in (1..=p.ast.exprs.len()).filter_map(|i| slip_kiln::kiln::ast::ExprId::try_new(i as u32)) {
                    if ee.written_extent(e).is_some() {
                        some += 1;
                    }
                }
                eprintln!("STEP kiln n {n}: {some} in {:?}", t0.elapsed());
                return;
            }
            let t0 = Instant::now();
            let t = with_ctx(p, |c| {
                let e = c.entities().into_iter().find(|&e| decl_name(p.ast, e) == "f").unwrap();
                c.entity_tree(e)
            });
            eprintln!("STEP {step} n {n}: entity_tree {:?}, cause {:?}", t0.elapsed(), t.cause);
            let mut depth = 0;
            let mut cur = &t.root;
            while let Some(c) = cur.children.iter().max_by_key(|c| c.children.len()) { depth += 1; cur = c; if c.children.is_empty() { break; } }
            eprintln!("STEP {step} n {n}: approx depth {depth}");
            let t1 = Instant::now();
            match step.as_str() {
                "tree" => {}
                "clone" => { let c = t.root.clone(); eprintln!("STEP clone ok {:?}", t1.elapsed()); std::mem::forget(c); }
                "eq" => { eprintln!("STEP eq {}", t.root == t.root); }
                "encode_full" => {
                    // Clone-free FullTree encode is impossible through the public API; use spine() on the outermost site instead.
                }
                "spine_inner" | "spine_outer" | "spine_mid" => {
                    let nth = match step.as_str() { "spine_inner" => 1, "spine_mid" => n / 2, _ => n };
                    let site = rel(&src, &t, "x", nth);
                    let sp = spine(&t, &[site]);
                    eprintln!("STEP {step}: spine {:?} in {:?}", sp.as_ref().map(|s| s.is_full_tree()), t1.elapsed());
                    let sp = sp.unwrap();
                    let enc = sp.encode();
                    eprintln!("STEP {step}: encoded {} B", enc.len());
                    let t2 = Instant::now();
                    let d = Spine::decode(&enc);
                    eprintln!("STEP {step}: decode {:?} in {:?}", d.as_ref().map(|_| ()), t2.elapsed());
                    if let Ok(d) = d {
                        let t3 = Instant::now();
                        let l = locate_in_spine(&d, site);
                        eprintln!("STEP {step}: locate {:?} in {:?}", l.as_ref().map(|_| ()), t3.elapsed());
                        let t4 = Instant::now();
                        let h = holed_from_spine(&d, t.t_root, t.a_root, &[site]);
                        eprintln!("STEP {step}: holed {:?} in {:?}", h.as_ref().map(|_| ()), t4.elapsed());
                    }
                }
                "holed_direct" => {
                    let site = rel(&src, &t, "x", 1);
                    let h = holed_at_places(&t, &[site]);
                    eprintln!("STEP holed_direct {:?} in {:?}", h.as_ref().map(|_| ()), t1.elapsed());
                }
                _ => unreachable!(),
            }
            eprintln!("STEP {step} n {n}: dropping tree");
            drop(t);
            eprintln!("STEP {step} n {n}: done");
        })
        .unwrap();
    });
}


#[test]
fn zz_b_wa1_root_and_single_child_forgery() {
    on_walk_stack(|| {
        let src = "int g(int);\nvoid f() { g(12); }\n";
        let t = tree_named(src, "f", true);
        for (label, places) in [("no places", vec![]), ("whole body", vec![rel(src, &t, "{ g(12); }", 0)])] {
            let sp = spine(&t, &places).unwrap();
            if sp.is_full_tree() { eprintln!("{label}: FullTree"); continue; }
            let SpineBody::Pruned(root) = &sp.body else { unreachable!() };
            let mut r = root.clone();
            let mut n = 0;
            walk_node(&mut r, 0, &mut |v| {
                if let Visit::Node(node, d) = v {
                    if let Some(SpineMerkle::Pruned { bounds, any_unknown, count, .. }) = node.children.as_deref_mut() {
                        eprintln!("  {label}: depth {d} node with whole-children Pruned count {count} bounds {bounds:?} unk {any_unknown}");
                        *bounds = None;
                        *any_unknown = false;
                        n += 1;
                    }
                }
            });
            let forged = Spine::decode(&Spine { places: sp.places.clone(), body: SpineBody::Pruned(r) }.encode()).unwrap();
            let c = check(&forged, t.t_root, t.a_root);
            eprintln!("{label}: forged {n} blocks -> check {c:?}");
            let other = tree_named("int h();\nvoid f() { h(); h(); h(); }\n", "f", true);
            let lit = rel(src, &t, "12", 0);
            eprintln!("    holed_from_spine(forged, `12`) == holed(other entity, root hole): {}", holed_from_spine(&forged, t.t_root, t.a_root, &[lit]) == holed(&other, &[Hole::Node { path: slip_digest::tree::NodePath(vec![]) }]));
            for needle in ["12", "g(12)", "g", "{ g(12); }"] {
                let rr = rel(src, &t, needle, 0);
                eprintln!("    `{needle}`: honest {:?} forged {:?}", locate_in_spine(&sp, rr), locate_in_spine(&forged, rr));
            }
        }
    });
}

#[test]
fn zz_b_wa7_sibling_list_scaling() {
    use slip_model::wire::Encoder;
    for n in [250_000usize, 500_000] {
        let mut e = Encoder::new();
        e.u8(1).count(0).count(0).u8(1);
        e.digest(&Digest([1; 32])).u8(NodeFlags::IS_LIST).bool(false).uv(n as u64);
        for i in 0..n {
            e.digest(&Digest([(i % 251) as u8; 32])).u8(0).bool(true).uv(i as u64).uv(1).bool(false).uv(0);
        }
        let bytes = e.into_bytes();
        let t0 = Instant::now();
        let r = Spine::decode(&bytes).unwrap();
        eprintln!("list {n}: decode {:?}", t0.elapsed());
        drop(r);
    }
}
