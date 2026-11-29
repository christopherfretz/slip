//! Third-round reviewer probes for WP-185 FR2 (untracked, `zz_`).

#![allow(clippy::all, clippy::pedantic, clippy::unwrap_used, reason = "review probes")]
#![allow(dead_code, unused)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use slip_digest::tree::{
    ByteRange, EntityTree, ExprHoleInfo, Hole, MerkleT, NodeFlags, RelExtent, Sl2, Spine,
    SpineBody, SpineMerkle, SpineNode, TreeContext, TreeError, TreeNode, ValueCategoryTag, check,
    copy_source_from_spine, copy_source_from_tree, holed, holed_at_places, holed_from_spine,
    locate_in_spine, locate_in_tree, spine, spine_key,
};
use slip_digest::{Cause, Input};
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::snippet::{Extra, Parsed, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::hash::tagged_digest;
use slip_model::keys::RuleTable;
use slip_model::wire::Encoder;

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

// ---------------------------------------------------------------------------
// Replicated hash formulas (spec/digest.md §15.3), so a test can build ANY
// pruning of an honest tree. `check` validates them: a wrong replica fails.

fn enc_mt(e: &mut Encoder, t: &MerkleT) {
    match t {
        MerkleT::Hash(h) => {
            e.u8(0).digest(h);
        }
        MerkleT::Sl2(m) => {
            e.u8(1);
            m.encode(e);
        }
    }
}
fn enc_b(e: &mut Encoder, b: Option<(u32, u32)>) {
    match b {
        Some((lo, hi)) => {
            e.bool(true).uv(lo as u64).uv(hi as u64);
        }
        None => {
            e.bool(false);
        }
    }
}
fn a_leaf(t: &MerkleT, a: &Digest, b: Option<(u32, u32)>, u: bool) -> Digest {
    let mut e = Encoder::new();
    enc_mt(&mut e, t);
    e.digest(a);
    enc_b(&mut e, b);
    e.bool(u);
    tagged_digest("slip.auth.leaf.v1", e.as_bytes())
}
fn union(a: Option<(u32, u32)>, b: Option<(u32, u32)>) -> Option<(u32, u32)> {
    match (a, b) {
        (None, x) | (x, None) => x,
        (Some((a0, a1)), Some((b0, b1))) => Some((a0.min(b0), a1.max(b1))),
    }
}
#[derive(Clone, Copy)]
struct Sum {
    t: MerkleT,
    a: Digest,
    b: Option<(u32, u32)>,
    u: bool,
}
fn leaf_sum(c: &TreeNode, is_list: bool) -> Sum {
    let t = if is_list { MerkleT::Sl2(Sl2::from_digest(&c.t_digest)) } else { MerkleT::Hash(c.t_digest) };
    Sum { t, a: a_leaf(&t, &c.a_digest, c.bounds, c.any_unknown), b: c.bounds, u: c.any_unknown }
}
fn merge(l: &Sum, lc: usize, r: &Sum, rc: usize) -> Sum {
    let t = match (l.t, r.t) {
        (MerkleT::Hash(a), MerkleT::Hash(b)) => {
            let mut e = Encoder::new();
            e.digest(&a).digest(&b);
            MerkleT::Hash(tagged_digest("slip.tree.merkle.v1", e.as_bytes()))
        }
        (MerkleT::Sl2(a), MerkleT::Sl2(b)) => MerkleT::Sl2(a.mul(&b)),
        _ => unreachable!(),
    };
    let mut e = Encoder::new();
    enc_mt(&mut e, &l.t);
    enc_mt(&mut e, &r.t);
    e.digest(&l.a).digest(&r.a);
    enc_b(&mut e, l.b);
    enc_b(&mut e, r.b);
    e.bool(l.u).bool(r.u);
    e.uv(lc as u64).uv(rc as u64);
    Sum { t, a: tagged_digest("slip.auth.merkle.v1", e.as_bytes()), b: union(l.b, r.b), u: l.u || r.u }
}
fn range_sum(ch: &[TreeNode], is_list: bool) -> Sum {
    if ch.len() == 1 {
        return leaf_sum(&ch[0], is_list);
    }
    let mid = ch.len() / 2;
    let l = range_sum(&ch[..mid], is_list);
    let r = range_sum(&ch[mid..], is_list);
    merge(&l, mid, &r, ch.len() - mid)
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn pct(&mut self, p: u64) -> bool {
        self.next() % 100 < p
    }
}

fn meets(b: Option<(u32, u32)>, p: ByteRange) -> bool {
    b.is_some_and(|(lo, hi)| lo <= p.end() && p.offset <= hi)
}

/// A random pruning of `n`: subtrees whose bounds meet `focus` are
/// expanded with probability `pin`, others with `pout`.
fn prune(n: &TreeNode, rng: &mut Rng, focus: &[ByteRange], pin: u64, pout: u64) -> SpineNode {
    SpineNode {
        shallow: n.shallow,
        flags: n.flags,
        extent: n.extent,
        expr_info: n.expr_info,
        child_count: n.children.len() as u32,
        children: if n.children.is_empty() {
            None
        } else {
            Some(Box::new(prune_m(&n.children, n.flags.is_list(), rng, focus, pin, pout)))
        },
    }
}
fn prune_m(ch: &[TreeNode], is_list: bool, rng: &mut Rng, focus: &[ByteRange], pin: u64, pout: u64) -> SpineMerkle {
    let s = range_sum(ch, is_list);
    let p = if focus.iter().any(|&f| meets(s.b, f)) || s.b.is_none() { pin } else { pout };
    if !rng.pct(p) {
        return SpineMerkle::Pruned { count: ch.len() as u32, t: s.t, a: s.a, bounds: s.b, any_unknown: s.u };
    }
    if ch.len() == 1 {
        return SpineMerkle::Leaf(Box::new(prune(&ch[0], rng, focus, pin, pout)));
    }
    let mid = ch.len() / 2;
    SpineMerkle::Branch {
        left: Box::new(prune_m(&ch[..mid], is_list, rng, focus, pin, pout)),
        right: Box::new(prune_m(&ch[mid..], is_list, rng, focus, pin, pout)),
    }
}

/// Every candidate place of `t`: node extents, their boundaries as gaps,
/// list child runs and partial runs.
fn places_of(t: &EntityTree, rng: &mut Rng, cap: usize) -> Vec<ByteRange> {
    let mut set = BTreeSet::new();
    let mut stack = vec![&t.root];
    let mut cuts = BTreeSet::new();
    while let Some(n) = stack.pop() {
        if let Some(e) = n.extent {
            if e.len > 0 {
                set.insert(e.range());
            }
            cuts.insert(e.offset);
            cuts.insert(e.end());
            set.insert(ByteRange::new(e.offset, 0));
            set.insert(ByteRange::new(e.end(), 0));
        }
        if n.flags.is_list() && n.children.len() >= 2 {
            let k = n.children.len();
            for _ in 0..4 {
                let i = (rng.next() as usize) % k;
                let j = i + (rng.next() as usize) % (k - i);
                if let (Some((a, _)), Some((_, b))) = (n.children[i].bounds, n.children[j].bounds) {
                    if a < b {
                        set.insert(ByteRange::new(a, b - a));
                        if b - a > 2 {
                            set.insert(ByteRange::new(a + 1, b - a - 2));
                        }
                    }
                }
            }
        }
        for c in &n.children {
            stack.push(c);
        }
    }
    let cuts: Vec<u32> = cuts.into_iter().collect();
    for _ in 0..20 {
        if cuts.len() < 2 {
            break;
        }
        let a = cuts[(rng.next() as usize) % cuts.len()];
        let b = cuts[(rng.next() as usize) % cuts.len()];
        let (a, b) = (a.min(b), a.max(b));
        set.insert(ByteRange::new(a, b - a));
        if b > a + 1 {
            set.insert(ByteRange::new(a + 1, b - a - 1));
        }
    }
    let mut v: Vec<ByteRange> = set.into_iter().collect();
    // shuffle and cap
    for i in (1..v.len()).rev() {
        let j = (rng.next() as usize) % (i + 1);
        v.swap(i, j);
    }
    v.truncate(cap);
    v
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

fn with_side_parsed<R>(dir: &Path, side: common::Side, f: impl FnOnce(&Parsed<'_>) -> R) -> Result<R, String> {
    let all = read_dir_files(dir);
    let (list, head) = common::side_files(&all, side)?;
    if !head.modules.is_empty() {
        return Err("modules".into());
    }
    let refs: Vec<(&str, &str)> = list.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let snippet = Snippet { files: &refs, main: "main.cpp", include: &[""], std: &head.std };
    let args: Vec<&str> = head.args.iter().map(String::as_str).collect();
    let extra = Extra { args: &args, target: head.target.as_deref() };
    let errors_ok = head.errors;
    parse_with_tables(&snippet, &extra, |p| {
        if p.errors > 0 && !errors_ok {
            return Err("errors".to_owned());
        }
        Ok(f(p))
    })?
}

fn for_each_corpus_tree(mut f: impl FnMut(&str, &EntityTree)) {
    let mut dirs = common::dirs("differ");
    dirs.extend(common::dirs("equal"));
    let only = std::env::var("ZZ_ONLY").ok();
    for dir in &dirs {
        if dir.join("relocate.txt").exists() {
            continue;
        }
        if let Some(o) = &only {
            if !dir.to_string_lossy().contains(o.as_str()) {
                continue;
            }
        }
        for side in [common::Side::A, common::Side::B] {
            let _ = with_side_parsed(dir, side, |p| {
                let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
                let rules = RuleTable::empty();
                let mut ctx = TreeContext::new(&input, p.unit().tokens(), &rules);
                let label = format!("{}:{side:?}", dir.display());
                for ent in ctx.entities() {
                    let tree = ctx.entity_tree(ent);
                    if tree.cause.is_some() {
                        continue;
                    }
                    f(&label, &tree);
                    if let Some(dt) = ctx.definition_tree(ent) {
                        if dt.cause.is_none() {
                            f(&label, &dt);
                        }
                    }
                }
            });
        }
    }
}

fn count_nodes(t: &TreeNode) -> usize {
    let mut n = 0;
    let mut st = vec![t];
    while let Some(x) = st.pop() {
        n += 1;
        st.extend(x.children.iter());
    }
    n
}

fn tree_node_at<'a>(root: &'a TreeNode, path: &[u32]) -> Option<&'a TreeNode> {
    let mut cur = root;
    for &i in path {
        cur = cur.children.get(i as usize)?;
    }
    Some(cur)
}

/// Q1 / MF1 class, the strongest form: ANY pruning of the honest tree that
/// `check` accepts must give the tree's answer or an error, for every place,
/// in locate, holed and copy-source. Also: zero-length extents census.
#[test]
fn zz_c_any_pruning_agrees_with_tree() {
    on_walk_stack(|| {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        let max_nodes: usize = std::env::var("ZZ_MAX_NODES").ok().and_then(|s| s.parse().ok()).unwrap_or(600);
        let per: usize = std::env::var("ZZ_PER").ok().and_then(|s| s.parse().ok()).unwrap_or(24);
        let mut trees = 0usize;
        let mut cmp = 0usize;
        let mut ok_same = 0usize;
        let mut spine_err_tree_ok = 0usize;
        let mut wrong: Vec<String> = Vec::new();
        let mut zero_len = 0usize;
        let mut zero_len_list_child_with_lower_bounds = 0usize;
        let start = Instant::now();
        for_each_corpus_tree(|label, t| {
            // census
            let mut st = vec![&t.root];
            while let Some(n) = st.pop() {
                for c in &n.children {
                    if let Some(e) = c.extent {
                        if e.len == 0 {
                            zero_len += 1;
                            if n.flags.is_list() && c.bounds.is_some_and(|(lo, _)| lo < e.offset) {
                                zero_len_list_child_with_lower_bounds += 1;
                            }
                        }
                    }
                    st.push(c);
                }
            }
            if count_nodes(&t.root) > max_nodes {
                return;
            }
            trees += 1;
            let places = places_of(t, &mut rng, per);
            for &p in &places {
                let want = locate_in_tree(t, p);
                for (pin, pout) in [(90u64, 10u64), (70, 30), (100, 0), (50, 50)] {
                    let sp = Spine { places: vec![p], body: SpineBody::Pruned(prune(&t.root, &mut rng, &[p], pin, pout)) };
                    if let Err(e) = check(&sp, t.t_root, t.a_root) {
                        panic!("replica pruning refused by check: {e:?} at {label}");
                    }
                    cmp += 1;
                    let got = locate_in_spine(&sp, p);
                    match (&got, &want) {
                        (Ok(g), Ok(w)) if g == w => {
                            ok_same += 1;
                            let hs = holed_from_spine(&sp, t.t_root, t.a_root, &[p]);
                            let ht = holed_at_places(t, &[p]);
                            if hs.is_ok() && hs != ht {
                                wrong.push(format!("{label}: holed differs at {p:?}: spine {hs:?} tree {ht:?}"));
                            }
                            let cs = copy_source_from_spine(&sp, t.t_root, t.a_root, p);
                            let ct = copy_source_from_tree(t, p);
                            if cs.is_ok() && cs != ct {
                                wrong.push(format!("{label}: copy source differs at {p:?}: spine {cs:?} tree {ct:?}"));
                            }
                        }
                        (Ok(g), _) => {
                            wrong.push(format!("{label}: locate {p:?} spine {g:?} tree {want:?} (pin {pin})"));
                        }
                        (Err(_), Ok(_)) => spine_err_tree_ok += 1,
                        (Err(_), Err(_)) => {}
                    }
                    // a holed from a spine that locate refused must be refused too
                    if got.is_err() {
                        if let Ok(h) = holed_from_spine(&sp, t.t_root, t.a_root, &[p]) {
                            wrong.push(format!("{label}: holed Ok {h:?} while locate {got:?} at {p:?}"));
                        }
                    }
                }
            }
        });
        eprintln!(
            "ANY-PRUNING: trees {trees} comparisons {cmp} ok_same {ok_same} spine_err_tree_ok {spine_err_tree_ok} wrong {} ({:.1}s)",
            wrong.len(),
            start.elapsed().as_secs_f64()
        );
        eprintln!("ZERO-LEN extents {zero_len}; zero-len list children with bounds.lo < extent.lo {zero_len_list_child_with_lower_bounds}");
        for w in wrong.iter().take(40) {
            eprintln!("WRONG {w}");
        }
        assert!(wrong.is_empty());
    });
}

/// Q2: honest multi-place spines. `spine()` for a set of places must let
/// its own `locate` reach every place exactly as the tree does, and
/// `holed_from_spine` must equal `holed_at_places`.
#[test]
fn zz_c_honest_multi_place_spines() {
    on_walk_stack(|| {
        let mut rng = Rng(0x1234_5678_9abc_def1);
        let mut trees = 0usize;
        let mut sets = 0usize;
        let mut too_shallow = Vec::new();
        let mut other = Vec::new();
        let mut single = 0usize;
        let mut single_bad = Vec::new();
        for_each_corpus_tree(|label, t| {
            if count_nodes(&t.root) > 3000 {
                return;
            }
            trees += 1;
            let cand: Vec<ByteRange> =
                places_of(t, &mut rng, 64).into_iter().filter(|&p| locate_in_tree(t, p).is_ok()).collect();
            if cand.is_empty() {
                return;
            }
            // single-place spines for list-run candidates
            for &p in cand.iter().take(12) {
                single += 1;
                let sp = spine(t, &[p]).unwrap();
                let got = locate_in_spine(&sp, p);
                if got != locate_in_tree(t, p) {
                    single_bad.push(format!("{label}: single {p:?}: spine {got:?} tree {:?}", locate_in_tree(t, p)));
                }
            }
            for _ in 0..4 {
                let k = 2 + (rng.next() as usize) % 5;
                let mut ps: Vec<ByteRange> = (0..k).map(|_| cand[(rng.next() as usize) % cand.len()]).collect();
                ps.sort();
                ps.dedup();
                let Ok(sp) = spine(t, &ps) else {
                    other.push(format!("{label}: spine() refused {ps:?}"));
                    continue;
                };
                sets += 1;
                let bytes = sp.encode();
                let back = Spine::decode(&bytes).unwrap();
                assert_eq!(back, sp);
                for &p in &ps {
                    let got = locate_in_spine(&back, p);
                    let want = locate_in_tree(t, p);
                    if got != want {
                        if got == Err(TreeError::SpineTooShallow) {
                            too_shallow.push(format!("{label}: {p:?} in {ps:?}: tree {want:?}"));
                        } else {
                            other.push(format!("{label}: {p:?} in {ps:?}: spine {got:?} tree {want:?}"));
                        }
                    }
                }
                // holed over subsets of the places
                let hs = holed_from_spine(&back, t.t_root, t.a_root, &ps);
                let ht = holed_at_places(t, &ps);
                if hs != ht {
                    other.push(format!("{label}: holed {ps:?}: spine {hs:?} tree {ht:?}"));
                }
                if ps.len() > 2 {
                    let sub = &ps[..2];
                    let hs = holed_from_spine(&back, t.t_root, t.a_root, sub);
                    let ht = holed_at_places(t, sub);
                    if hs != ht {
                        other.push(format!("{label}: holed subset {sub:?}: spine {hs:?} tree {ht:?}"));
                    }
                }
            }
        });
        eprintln!(
            "MULTI: trees {trees} single {single} single_bad {} sets {sets} too_shallow {} other {}",
            single_bad.len(),
            too_shallow.len(),
            other.len()
        );
        for w in single_bad.iter().chain(too_shallow.iter()).chain(other.iter()).take(40) {
            eprintln!("BAD {w}");
        }
        assert!(single_bad.is_empty() && too_shallow.is_empty() && other.is_empty());
    });
}

// ---------------------------------------------------------------------------
// Snippet helpers

fn parse_files<R>(files: &[(&str, &str)], std: &str, f: impl FnOnce(&Parsed<'_>) -> R) -> Result<R, String> {
    let snippet = Snippet { files, main: files[0].0, include: &[""], std };
    let extra = Extra { args: &[], target: None };
    parse_with_tables(&snippet, &extra, |p| {
        if p.errors > 0 {
            return Err(format!("parse errors:\n{}", &p.diagnostics[..p.diagnostics.len().min(600)]));
        }
        Ok(f(p))
    })?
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
        _ => String::new(),
    }
}

fn tree_named(src: &str, name: &str) -> Result<EntityTree, String> {
    parse_files(&[("main.cpp", src)], "c++20", |p| {
        with_ctx(p, |c| {
            for e in c.entities() {
                if decl_name(p.ast, e) == name {
                    return Some(c.entity_tree(e));
                }
            }
            None
        })
    })?
    .ok_or_else(|| format!("entity {name} not found"))
}

fn depth_of(t: &TreeNode) -> usize {
    let mut best = 0;
    let mut st = vec![(t, 0usize)];
    while let Some((n, d)) = st.pop() {
        best = best.max(d);
        for c in &n.children {
            st.push((c, d + 1));
        }
    }
    best
}

fn nest(n: usize, open: &str, mid: &str, close: &str) -> String {
    let mut s = String::new();
    for _ in 0..n {
        s.push_str(open);
    }
    s.push_str(mid);
    for _ in 0..n {
        s.push_str(close);
    }
    s
}

/// Q1 / MF3: builder nesting. One construct and depth per process:
/// `ZZ_CONSTRUCT`, `ZZ_DEPTH`.
#[test]
fn zz_c_nesting_step() {
    let Ok(c) = std::env::var("ZZ_CONSTRUCT") else { return };
    let n: usize = std::env::var("ZZ_DEPTH").unwrap().parse().unwrap();
    let src = match c.as_str() {
        "lambda" => format!("int f() {{ return {}; }}\n", nest(n, "[]{ return ", "1", "; }()")),
        "stmtexpr" => format!("int f() {{ return {}; }}\n", nest(n, "({ ", "1;", " });")).replace(";;", ";"),
        "requires" => format!(
            "template <class T> concept C = {};\nint f() {{ return C<int>; }}\n",
            nest(n, "requires { requires ", "true", "; }")
        ),
        "localclass" => format!("void f() {{ {} }}\n", nest(n, "struct S { void g() { ", "", " } };")),
        "elseif" => {
            let mut s = String::from("int f(int x) { ");
            for i in 0..n {
                s.push_str(&format!("if (x == {i}) return {i}; else "));
            }
            s.push_str("return -1; }\n");
            s
        }
        "try" => format!("void f() {{ {} }}\n", nest(n, "try { ", "", " } catch (...) {}")),
        "condvar" => format!("int f(int x) {{ {} return 0; }}\n", nest(n, "if (int y = x) { ", "", " }")),
        "initlist" => format!("struct S {{ int a; }};\nint f() {{ int v[1] = {}; return v[0]; }}\n", nest(n, "{", "1", "}")),
        "paren" => format!("int f(int x) {{ return {}; }}\n", nest(n, "(", "x", ")")),
        "ternary" => {
            let mut s = String::from("int f(int x) { return ");
            for i in 0..n {
                s.push_str(&format!("x == {i} ? {i} : "));
            }
            s.push_str("-1; }\n");
            s
        }
        "blockfn" => {
            // nested block-scope function declarations inside lambdas
            format!("void f() {{ {} }}\n", nest(n, "[]{ void h(int); ", "", " }();"))
        }
        "staticassert" => format!(
            "constexpr bool f = {};\n",
            nest(n, "[]{ static_assert(", "true", "); return true; }()")
        ),
        "rangefor" => format!(
            "struct R {{ int* begin(); int* end(); }};\nvoid f(R r) {{ {} }}\n",
            nest(n, "for (int x : r) { ", "", " }")
        ),
        "tryhandler" => format!("void f() {{ {} }}\n", nest(n, "try {} catch (...) { ", "", " }")),
        "lambdaparam" => format!("int f() {{ return {}; }}\n", nest(n, "[](int a){ return ", "1", "; }(0)")),
        "requiresC" => format!(
            "template <class T> concept f = {};\n",
            nest(n, "requires { requires ", "true", "; }")
        ),
        "rangeforinit" => format!(
            "struct R {{ int* begin(); int* end(); }};\nR r;\nauto f() {{ return {}; }}\n",
            nest(n, "[]{ for (int x : (", "r", ")) {} return r; }()")
        ),
        "rangedesig" => format!("int f() {{ int v[1][1] = {}; return 0; }}\n", nest(n, "{[0 ... 0] = ", "1", "}")),
        other => panic!("unknown construct {other}"),
    };
    let t0 = Instant::now();
    let r = on_walk_stack(|| {
        tree_named(&src, "f").map(|t| (t.cause, depth_of(&t.root), count_nodes(&t.root)))
    });
    match r {
        Ok((cause, d, nodes)) => eprintln!(
            "NEST {c} depth {n}: cause {cause:?} tree depth {d} nodes {nodes} ({:.2}s)",
            t0.elapsed().as_secs_f64()
        ),
        Err(e) => eprintln!("NEST {c} depth {n}: parse failed: {}", e.lines().take(3).collect::<Vec<_>>().join(" | ")),
    }
}

// ---------------------------------------------------------------------------
// MF2: memory per input byte. One case per process: `ZZ_BOMB`, `ZZ_N`.

fn head(e: &mut Encoder, seed: u32, flags: u8, k: u64) {
    let mut d = [0u8; 32];
    d[..4].copy_from_slice(&seed.to_le_bytes());
    e.digest(&Digest(d)).u8(flags).bool(false).uv(k);
}

fn pruned(e: &mut Encoder, seed: u32) {
    let mut d = [0u8; 32];
    d[..4].copy_from_slice(&seed.to_le_bytes());
    e.u8(0).uv(1).digest(&Digest(d)).digest(&Digest(d)).bool(false).bool(false);
}

/// A balanced Merkle over `n` leaves; each leaf is either a `Leaf` of a
/// childless node (`leaf_nodes`) or a `Pruned` block.
fn merkle(e: &mut Encoder, n: u64, leaf_nodes: bool, seed: &mut u32) {
    if n == 1 {
        *seed += 1;
        if leaf_nodes {
            e.u8(2);
            head(e, *seed, 0, 0);
        } else {
            pruned(e, *seed);
        }
        return;
    }
    e.u8(1);
    let l = n / 2;
    merkle(e, l, leaf_nodes, seed);
    merkle(e, n - l, leaf_nodes, seed);
}

#[test]
fn zz_c_mem_bomb_step() {
    let Ok(kind) = std::env::var("ZZ_BOMB") else { return };
    let n: u64 = std::env::var("ZZ_N").unwrap().parse().unwrap();
    let mut e = Encoder::new();
    e.u8(1);
    match kind.as_str() {
        "places" => {
            e.count(n as usize);
            for i in 0..n {
                e.uv(i).uv(0);
            }
            e.count(0).u8(0);
            head(&mut e, 0, 0, 0);
        }
        "types" => {
            e.count(0).count(n as usize);
            for i in 0..n {
                let mut d = [0u8; 32];
                d[24..].copy_from_slice(&i.to_be_bytes());
                e.digest(&Digest(d));
            }
            e.u8(0);
            head(&mut e, 0, 0, 0);
        }
        "pruned_leafnodes" | "pruned_blocks" => {
            e.count(0).count(0).u8(0);
            head(&mut e, 0, 0, n);
            let mut seed = 0;
            merkle(&mut e, n, kind == "pruned_leafnodes", &mut seed);
        }
        "full_wide" => {
            e.count(0).count(0).u8(1);
            head(&mut e, 0, 0, n);
            for i in 0..n {
                head(&mut e, i as u32 + 1, 0, 0);
            }
        }
        "full_binary" => {
            // complete binary tree, n nodes
            e.count(0).count(0).u8(1);
            let mut stack = vec![0u64];
            let mut count = 0u64;
            while let Some(i) = stack.pop() {
                let l = 2 * i + 1;
                let r = 2 * i + 2;
                let k = (l < n) as u64 + (r < n) as u64;
                head(&mut e, i as u32, 0, k);
                count += 1;
                if r < n {
                    stack.push(r);
                }
                if l < n {
                    stack.push(l);
                }
            }
        }
        "full_bomb_nested" => {
            // n heads, each announcing 2M children, nested.
            e.count(0).count(0).u8(1);
            for i in 0..n {
                head(&mut e, i as u32, 0, 2_000_000);
            }
        }
        other => panic!("{other}"),
    }
    let bytes = e.as_bytes().to_vec();
    let len = bytes.len();
    let before = vm_hwm_kb();
    let t0 = Instant::now();
    let r = on_stack(2 << 20, move || {
        let r = Spine::decode(&bytes).map(|s| s.is_full_tree());
        let mid = vm_hwm_kb();
        drop(bytes);
        (r, mid)
    })
    .unwrap();
    let after = vm_hwm_kb();
    eprintln!(
        "BOMB {kind} n {n}: input {len} B, result {:?}, {:.3}s, VmHWM {before} -> {after} kB, delta {} kB, ratio {:.2} x input",
        r.0,
        t0.elapsed().as_secs_f64(),
        after.saturating_sub(before),
        (after.saturating_sub(before) as f64 * 1024.0) / len as f64
    );
}

// ---------------------------------------------------------------------------
// SF-A, SF-B timings.

fn chain_src(n: usize) -> String {
    let mut s = String::from("int f(int x) { return x");
    for _ in 1..n {
        s.push_str(" + x");
    }
    s.push_str("; }\n");
    s
}

#[test]
fn zz_c_sf_b_timings() {
    let Ok(sizes) = std::env::var("ZZ_SFB") else { return };
    for n in sizes.split(',').map(|s| s.parse::<usize>().unwrap()) {
        let src = chain_src(n);
        let (t, build) = on_walk_stack(|| {
            let t0 = Instant::now();
            let t = tree_named(&src, "f").unwrap();
            (t, t0.elapsed())
        });
        assert!(t.cause.is_none());
        // innermost `x` (the first one)
        let first = src.find("return x").unwrap() as u32 + 7 - t.base_offset;
        let p = ByteRange::new(first, 1);
        let r = on_stack(8 << 20, || {
            let t0 = Instant::now();
            let sp = spine(&t, &[p]).unwrap();
            let ts = t0.elapsed();
            let bytes = sp.encode();
            let t1 = Instant::now();
            let back = Spine::decode(&bytes).unwrap();
            let td = t1.elapsed();
            let t2 = Instant::now();
            let l = locate_in_spine(&back, p);
            let tl = t2.elapsed();
            let t3 = Instant::now();
            let h = holed_from_spine(&back, t.t_root, t.a_root, &[p]);
            let th = t3.elapsed();
            let want = holed_at_places(&t, &[p]);
            (sp.is_full_tree(), bytes.len(), ts, td, tl, th, l.is_ok(), h == want)
        })
        .unwrap();
        eprintln!(
            "SFB chain {n}: entity_tree {:.2}s; full {} bytes {} spine {:.3}s decode {:.3}s locate {:.3}s holed_from_spine {:.3}s locate_ok {} holed_eq {}",
            build.as_secs_f64(), r.0, r.1, r.2.as_secs_f64(), r.3.as_secs_f64(), r.4.as_secs_f64(), r.5.as_secs_f64(), r.6, r.7
        );
        // block of n statements, n/10 places
        let mut b = String::from("void g(int);\nvoid f() {\n");
        for i in 0..n {
            b.push_str(&format!("  g({i});\n"));
        }
        b.push_str("}\n");
        let t = on_walk_stack(|| tree_named(&b, "f").unwrap());
        let mut places = Vec::new();
        let mut at = 0usize;
        let mut i = 0usize;
        while let Some(off) = b[at..].find("g(") {
            let abs = at + off;
            if i % 10 == 0 && abs > 20 {
                let close = b[abs..].find(')').unwrap();
                places.push(ByteRange::new(abs as u32 + 2 - t.base_offset, (close - 2) as u32));
            }
            at = abs + 2;
            i += 1;
        }
        let r = on_stack(8 << 20, || {
            let t0 = Instant::now();
            let sp = spine(&t, &places).unwrap();
            let ts = t0.elapsed();
            let t1 = Instant::now();
            let h = holed_from_spine(&sp, t.t_root, t.a_root, &places);
            let th = t1.elapsed();
            (ts, th, h == holed_at_places(&t, &places), sp.is_full_tree())
        })
        .unwrap();
        eprintln!(
            "SFB block {n} stmts, {} places: spine {:.3}s holed_from_spine {:.3}s eq {} full {}",
            places.len(), r.0.as_secs_f64(), r.1.as_secs_f64(), r.2, r.3
        );
    }
}

// ---------------------------------------------------------------------------
// Places: a forged `places` changes nothing but the key.

#[test]
fn zz_c_places_forgery() {
    on_walk_stack(|| {
        let src = "int g(int, int);\nint f(int a) { int x = g(a, 2); return x + g(3, a); }\n";
        let t = tree_named(src, "f").unwrap();
        let base = t.base_offset as usize;
        let rel = |needle: &str| ByteRange::new((src.find(needle).unwrap() - base) as u32, needle.len() as u32);
        let p1 = rel("2");
        let p2 = rel("3");
        let sp = spine(&t, &[p1, p2]).unwrap();
        let k0 = sp.key(t.t_root, t.a_root);
        let mut changed = 0;
        let mut keys_same = 0;
        let variants: Vec<Vec<ByteRange>> = vec![
            vec![],
            vec![p1],
            vec![ByteRange::new(0, 1)],
            vec![p2, p1],
            vec![ByteRange::new(0, 10_000)],
            vec![p1, p2, ByteRange::new(1, 0)],
        ];
        for v in variants {
            let mut f = sp.clone();
            f.places = v.clone();
            for q in [p1, p2] {
                if locate_in_spine(&f, q) != locate_in_spine(&sp, q) {
                    changed += 1;
                }
                if holed_from_spine(&f, t.t_root, t.a_root, &[q]) != holed_from_spine(&sp, t.t_root, t.a_root, &[q]) {
                    changed += 1;
                }
                if copy_source_from_spine(&f, t.t_root, t.a_root, q) != copy_source_from_spine(&sp, t.t_root, t.a_root, q) {
                    changed += 1;
                }
            }
            if check(&f, t.t_root, t.a_root) != check(&sp, t.t_root, t.a_root) {
                changed += 1;
            }
            let mut sorted = v.clone();
            sorted.sort();
            sorted.dedup();
            let mut orig = vec![p1, p2];
            orig.sort();
            if f.key(t.t_root, t.a_root) == k0 && sorted != orig {
                keys_same += 1;
            }
            // wire round trip of the forged places
            let back = Spine::decode(&f.encode()).unwrap();
            let mut fs = f.places.clone();
            fs.sort();
            fs.dedup();
            assert_eq!(back.places, fs);
        }
        eprintln!("PLACES: results changed {changed}; keys equal for different places {keys_same}");
        assert_eq!(changed, 0);
        assert_eq!(keys_same, 0);
    });
}

// ---------------------------------------------------------------------------
// Q2: lexical_ctx and the leaf rule spot checks.

#[test]
fn zz_c_leaf_rule_every_depth() {
    on_walk_stack(|| {
        // a block of 64 statements nested in blocks 6 deep, with gaps and
        // runs at every depth whose ends sit inside a would-be pruned block.
        let mut body = String::new();
        for i in 0..64 {
            body.push_str(&format!("g({i}); "));
        }
        let mut src = String::from("void g(int);\nvoid f() { ");
        for d in 0..6 {
            src.push_str(&format!("{{ g({d}); {body} "));
        }
        for _ in 0..6 {
            src.push_str("} ");
        }
        src.push_str("}\n");
        let t = tree_named(&src, "f").unwrap();
        assert!(t.cause.is_none());
        let mut rng = Rng(77);
        let mut cand = Vec::new();
        let mut st = vec![&t.root];
        while let Some(n) = st.pop() {
            if n.flags.is_list() && n.children.len() > 4 {
                let k = n.children.len();
                for _ in 0..40 {
                    let i = (rng.next() as usize) % k;
                    let j = i + (rng.next() as usize) % (k - i);
                    if let (Some((a, _)), Some((_, b))) = (n.children[i].bounds, n.children[j].bounds) {
                        cand.push(ByteRange::new(a, b - a));
                        cand.push(ByteRange::new(a, 0));
                        cand.push(ByteRange::new(b, 0));
                        cand.push(ByteRange::new(a + 1, (b - a).saturating_sub(2)));
                    }
                }
            }
            st.extend(n.children.iter());
        }
        let mut bad = Vec::new();
        let mut ok = 0;
        for &p in &cand {
            let want = locate_in_tree(&t, p);
            if want.is_err() {
                continue;
            }
            let sp = spine(&t, &[p]).unwrap();
            let got = locate_in_spine(&sp, p);
            if got != want {
                bad.push(format!("{p:?}: spine {got:?} tree {want:?}"));
            } else {
                ok += 1;
            }
        }
        // multi-place: all candidates at once and in random groups of 8
        let goods: Vec<ByteRange> = cand.iter().copied().filter(|&p| locate_in_tree(&t, p).is_ok()).collect();
        for chunk in goods.chunks(8) {
            let sp = spine(&t, chunk).unwrap();
            for &p in chunk {
                if locate_in_spine(&sp, p) != locate_in_tree(&t, p) {
                    bad.push(format!("multi {p:?}"));
                }
            }
            if holed_from_spine(&sp, t.t_root, t.a_root, chunk) != holed_at_places(&t, chunk) {
                bad.push(format!("multi holed {chunk:?}"));
            }
        }
        eprintln!("LEAF-RULE: ok {ok} bad {} of {} candidates", bad.len(), cand.len());
        for b in bad.iter().take(20) {
            eprintln!("BAD {b}");
        }
        assert!(bad.is_empty());
    });
}

#[test]
fn zz_c_blockfn_timing() {
    let Ok(ds) = std::env::var("ZZ_BF") else { return };
    let construct = std::env::var("ZZ_BFC").unwrap_or_else(|_| "blockfn".into());
    for d in ds.split(',').map(|x| x.parse::<usize>().unwrap()) {
        let src = match construct.as_str() {
            "blockfn" => format!("void f() {{ {} }}\n", nest(d, "[]{ void h(int); ", "", " }();")),
            "flatfn" => {
                let mut s = String::from("void f() { ");
                for _ in 0..d {
                    s.push_str("[]{ void h(int); }();");
                }
                s.push_str(" }\n");
                s
            }
            "lambda" => format!("void f() {{ {} }}\n", nest(d, "[]{ ", "", " }();")),
            "block" => {
                let mut b = String::from("void g(int);\nvoid f() {\n");
                for i in 0..d {
                    b.push_str(&format!("  g({i});\n"));
                }
                b.push_str("}\n");
                b
            }
            "chain" => chain_src(d),
            "blockq" => {
                let mut b = String::from("void g(int);\nvoid f() {\n");
                for i in 0..d {
                    b.push_str(&format!("  g({i}); // ?\n"));
                }
                b.push_str("}\n");
                b
            }
            "initarr" => {
                let mut b = String::from("extern const int f[];\nconst int f[] = {");
                for i in 0..d {
                    b.push_str(&format!("{i},"));
                }
                b.push_str("};\n");
                b
            }
            "manylocals" => {
                let mut b = String::from("void f() {\n");
                for i in 0..d {
                    b.push_str(&format!("  int v{i} = {i};\n"));
                }
                b.push_str("}\n");
                b
            }
            "manyexprs" => {
                let mut b = String::from("int g;\nvoid f() {\n");
                for i in 0..d {
                    b.push_str(&format!("  g = {i};\n"));
                }
                b.push_str("}\n");
                b
            }
            "lambdavar" => format!("void f() {{ {} }}\n", nest(d, "[]{ int v = 0; (void)v; ", "", " }();")),
            "lambdaextern" => format!("void f() {{ {} }}\n", nest(d, "[]{ extern int ev; ", "", " }();")),
            "lambdarf" => format!("struct R {{ int* begin(); int* end(); }};\nR r;\nvoid f() {{ {} }}\n", nest(d, "[]{ for (int x : r) {} ", "", " }();")),
            "blockfn1" => format!("void f() {{ {} void h(int); {} }}\n", "[]{ ".repeat(d), " }();".repeat(d)),
            _ => panic!(),
        };
        on_walk_stack(|| {
            let t0 = Instant::now();
            let r = parse_files(&[("main.cpp", &src)], "c++20", |p| {
                let t1 = Instant::now();
                if std::env::var("ZZ_FLAT").is_ok() {
                    let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                    let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
                    let rules = RuleTable::empty();
                    let options = slip_digest::Options {
                        rules: &rules,
                        read_only: slip_digest::ReadOnly::NO_FILE,
                        existing: &[],
                        existing_local: &[],
                        detail: slip_digest::Detail::All,
                        names: false,
                        rule_use: false,
                        owned_lists: false,
                    };
                    let tf = Instant::now();
                    let o = slip_digest::digest(&input, &options);
                    println!("FLAT {d}: {:.2}s causes {:?}", tf.elapsed().as_secs_f64(), o.causes.iter().map(|c| format!("{:?}", c.1)).collect::<Vec<_>>());
                }
                let t1 = Instant::now();
                let out = with_ctx(p, |c| {
                    let t2 = Instant::now();
                    let es = c.entities();
                    let t3 = Instant::now();
                    let mut tt = 0.0;
                    let mut cause = None;
                    for e in es {
                        if decl_name(p.ast, e) == "f" {
                            let t4 = Instant::now();
                            let t = c.entity_tree(e);
                            tt = t4.elapsed().as_secs_f64();
                            cause = t.cause;
                        }
                    }
                    (t2.duration_since(t1).as_secs_f64(), t3.duration_since(t2).as_secs_f64(), tt, cause)
                });
                (t1.duration_since(t0).as_secs_f64(), out)
            })
            .unwrap();
            println!(
                "BF {construct} {d}: parse {:.2}s ctx {:.2}s entities {:.2}s tree {:.2}s cause {:?}",
                r.0, r.1.0, r.1.1, r.1.2, r.1.3
            );
        });
    }
}

#[test]
fn zz_c_sf_b2() {
    let Ok(cfg) = std::env::var("ZZ_SFB2") else { return };
    for item in cfg.split(',') {
        let (n, k) = item.split_once('/').unwrap();
        let (n, k): (usize, usize) = (n.parse().unwrap(), k.parse().unwrap());
        let mut b = String::from("void g(int);\nvoid f() {\n");
        for i in 0..n {
            b.push_str(&format!("  g({i});\n"));
        }
        b.push_str("}\n");
        let (t, tb) = on_walk_stack(|| {
            let t0 = Instant::now();
            let t = tree_named(&b, "f").unwrap();
            (t, t0.elapsed())
        });
        let mut all = Vec::new();
        let mut at = 0usize;
        while let Some(off) = b[at..].find("g(") {
            let abs = at + off;
            if abs > 20 {
                let close = b[abs..].find(')').unwrap();
                all.push(ByteRange::new(abs as u32 + 2 - t.base_offset, (close - 2) as u32));
            }
            at = abs + 2;
        }
        let step = (all.len() / k.max(1)).max(1);
        let places: Vec<ByteRange> = all.iter().step_by(step).take(k).copied().collect();
        let r = on_stack(8 << 20, || {
            let t0 = Instant::now();
            let sp = spine(&t, &places).unwrap();
            let ts = t0.elapsed();
            let t1 = Instant::now();
            let h = holed_from_spine(&sp, t.t_root, t.a_root, &places);
            let th = t1.elapsed();
            let t2 = Instant::now();
            let w = holed_at_places(&t, &places);
            let tw = t2.elapsed();
            (ts, th, tw, h == w, sp.is_full_tree())
        })
        .unwrap();
        eprintln!(
            "SFB2 n {n} k {}: tree+parse {:.2}s spine {:.3}s holed_from_spine {:.3}s holed_at_places {:.3}s eq {} full {}",
            places.len(), tb.as_secs_f64(), r.0.as_secs_f64(), r.1.as_secs_f64(), r.2.as_secs_f64(), r.3, r.4
        );
    }
}

#[test]
fn zz_c_token_end_scaling() {
    let Ok(ns) = std::env::var("ZZ_TE") else { return };
    for q in [false, true] {
        for n in ns.split(',').map(|x| x.parse::<usize>().unwrap()) {
            let mut b = String::from("void g(int);\nvoid f() {\n");
            for i in 0..n {
                b.push_str(&format!("  g({i});{}\n", if q { " // ?" } else { "" }));
            }
            b.push_str("}\n");
            let offs: Vec<u32> = b.match_indices("  g(").map(|(i, _)| i as u32 + 2).collect();
            parse_files(&[("main.cpp", &b)], "c++20", |p| {
                let fid = p.sm.file_ids().find(|&f| p.path(f).is_some_and(|s| s.ends_with("main.cpp"))).unwrap();
                let toks = p.unit().tokens();
                let t0 = Instant::now();
                let mut ok = 0;
                for &o in &offs {
                    let loc = p.sm.loc(fid, o);
                    if slip_kiln::kiln::lex::token_end(p.sm, toks.interner(), loc, toks.lex_options()).is_some() {
                        ok += 1;
                    }
                }
                println!("TE q={q} n={n}: {} token_end calls ({ok} ok) in {:.3}s", offs.len(), t0.elapsed().as_secs_f64());
            })
            .unwrap();
        }
    }
}
