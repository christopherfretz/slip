//! Verification suite for WP-185: tree digest, authentication tree, holed
//! digest, hole location, and spine (`spec/digest.md`, `08` §9.2).

#![allow(clippy::unwrap_used, reason = "integration test assertions")]

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;

use slip_digest::tree::{
    ByteRange, EntityTree, ExprHoleInfo, Hole, MAX_DECODE_DEPTH, MerkleT, NodeFlags, RelExtent,
    SPINE_WIRE_VERSION, Sl2, Spine, SpineBody, SpineMerkle, SpineNode, TreeContext, TreeError,
    TreeIdent, TreeKind, TreeNode, ValueCategoryTag, auth_root, check, copy_source_from_spine,
    copy_source_from_tree, expr_hole_digest, hole_digest, holed, holed_at_places, holed_from_spine,
    locate_in_spine, locate_in_tree, spine,
};
use slip_digest::tree::{
    FlatSide, FlatUnits, Image, Mispair, Refusal, Side, Verdict, edit_verdict, image_id,
};
use slip_digest::{Cause, Detail, Input, Options};
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind};
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::{Ast, DeclId, ExprId};
use slip_kiln::snippet::{Extra, Parsed, Snippet, parse_with, parse_with_tables};

use slip_model::Digest;
use slip_model::keys::RuleTable;

/// The identity of a hand-built tree (WP-185 fix round 6).
const ID0: TreeIdent = TreeIdent { owner: None, kind: TreeKind::Entity };

/// Runs `f` on a thread with [`slip_digest::STACK_SIZE`] stack.
fn on_walk_stack<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn_scoped(scope, f)
            .expect("spawn test thread")
            .join()
            .expect("test thread panicked")
    })
}

fn parse_cpp<R>(src: &str, std: &str, f: impl FnOnce(&Parsed<'_>) -> R) -> R {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std };
    // Trees need Kiln's declaration extents (SF-C, WP-185 FR2).
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "parse errors:\n{}\nsource:\n{src}", p.diagnostics);
        f(p)
    })
    .expect("snippet parses")
}

fn parse_files<R>(
    files: &[(&str, &str)],
    main: &str,
    std: &str,
    f: impl FnOnce(&Parsed<'_>) -> R,
) -> R {
    let snippet = Snippet { files, main, include: &[""], std };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "parse errors:\n{}", p.diagnostics);
        f(p)
    })
    .expect("snippet parses")
}

fn find_fn(ast: &Ast, name: &str) -> DeclId {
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

fn find_fn_specs(ast: &Ast, name: &str) -> Vec<DeclId> {
    ast.decls
        .ids()
        .filter(|&d| {
            let n = ast.decls.get(d);
            n.kind() == DeclKind::Function
                && ast.spec_info(d).is_some()
                && matches!(
                    ast.names.view(n.name()),
                    DeclNameView::Identifier(sym) if ast.symbols().as_str(sym) == name
                )
        })
        .collect()
}

fn rel_range_of(src: &str, tree: &EntityTree, needle: &str) -> ByteRange {
    let abs =
        src.find(needle).unwrap_or_else(|| panic!("needle `{needle}` not found in:\n{src}")) as u32;
    assert!(
        abs >= tree.base_offset,
        "needle `{needle}` at {abs} precedes entity base {}",
        tree.base_offset
    );
    ByteRange::new(abs - tree.base_offset, needle.len() as u32)
}

fn rel_range_of_nth(src: &str, tree: &EntityTree, needle: &str, nth: usize) -> ByteRange {
    let abs = src
        .match_indices(needle)
        .nth(nth)
        .unwrap_or_else(|| panic!("occurrence {nth} of `{needle}` not found in:\n{src}"))
        .0 as u32;
    assert!(abs >= tree.base_offset);
    ByteRange::new(abs - tree.base_offset, needle.len() as u32)
}

fn node_at<'a>(root: &'a TreeNode, path: &[u32]) -> &'a TreeNode {
    let mut cur = root;
    for &idx in path {
        cur = &cur.children[idx as usize];
    }
    cur
}

fn with_ctx<R>(p: &Parsed<'_>, f: impl FnOnce(&mut TreeContext<'_>) -> R) -> R {
    let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
    let input =
        Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
    let rules = RuleTable::empty();
    let mut ctx = TreeContext::new(&input, p.unit().tokens(), &rules);
    f(&mut ctx)
}

/// Collects written non-root node extents in `tree` that locate cleanly.
fn collect_locatable_places(tree: &EntityTree, limit: usize) -> Vec<ByteRange> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut stack: Vec<(&TreeNode, usize)> = vec![(&tree.root, 0)];
    while let Some((n, depth)) = stack.pop() {
        if depth > 0
            && n.flags.written()
            && !n.flags.synthetic_list()
            && let Some(ext) = n.extent
            && ext.len > 0
            && seen.insert(ext.range())
            && locate_in_tree(tree, ext.range()).is_ok()
        {
            out.push(ext.range());
            if out.len() >= limit {
                break;
            }
        }
        for c in n.children.iter().rev() {
            stack.push((c, depth + 1));
        }
    }
    out
}

/// Deterministic xorshift64 PRNG (zero external dependencies).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

// ===========================================================================
// 1. node-digest-shape-and-names
#[test]
fn node_digest_shape_and_names() {
    let src_orig = "int g(int); int h(int);\nint f(int x) {\n  return g(x + 1);\n}\n";
    let src_ws = "// leading comment\n\nint g(int); int h(int);\n\n\nint f(int x) {\n  /* mid */ return g(x + 1);\n}\n";
    let src_shape = "int g(int); int h(int);\nint f(int x) {\n  return g(x - 1);\n}\n";
    let src_callee = "int g(int); int h(int);\nint f(int x) {\n  return h(x + 1);\n}\n";

    let tree_orig =
        parse_cpp(src_orig, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let tree_ws =
        parse_cpp(src_ws, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let tree_shape =
        parse_cpp(src_shape, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let tree_callee =
        parse_cpp(src_callee, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));

    // Same shape and resolved names despite shifted file offsets -> same `t` for `g(x + 1)`.
    let range_orig = rel_range_of(src_orig, &tree_orig, "g(x + 1)");
    let range_ws = rel_range_of(src_ws, &tree_ws, "g(x + 1)");
    let range_shape = rel_range_of(src_shape, &tree_shape, "g(x - 1)");
    let range_callee = rel_range_of(src_callee, &tree_callee, "h(x + 1)");

    let copy_orig = copy_source_from_tree(&tree_orig, range_orig).unwrap();
    let copy_ws = copy_source_from_tree(&tree_ws, range_ws).unwrap();
    let copy_shape = copy_source_from_tree(&tree_shape, range_shape).unwrap();
    let copy_callee = copy_source_from_tree(&tree_callee, range_callee).unwrap();

    assert_eq!(
        copy_orig.node_digest, copy_ws.node_digest,
        "whitespace/file offset does not affect t"
    );
    assert_ne!(copy_orig.node_digest, copy_shape.node_digest, "operator change changes t");
    assert_ne!(copy_orig.node_digest, copy_callee.node_digest, "callee name change changes t");
    assert_ne!(tree_orig.t_root, tree_shape.t_root);
    assert_ne!(tree_orig.t_root, tree_callee.t_root);
}

/// Kiln WP-4785: `Host::n` is reached through the dependent base `T`, so it
/// is type-dependent and `check(Host::n)` defers lookup and ADL to
/// instantiation, while `::check(Host::n)` does not. The two spellings are
/// different calls in the assertion's own (non-signature) context, and the
/// tree compares them.
#[test]
fn wp326_local_assertion_uses_its_own_call_context() {
    let pre = "constexpr bool check(int x) { return x == 7; }
        struct Base { static constexpr int n = 7; };
        template<class T> struct Host : Base, T {
            static void f() { static_assert(check(Host::n)); }
        };";
    let post = pre.replace("static_assert(check(", "static_assert(::check(");
    let tree = |source: &str| {
        parse_cpp(source, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))))
    };
    // Kiln's fact: only the unqualified spelling defers.
    let deferred = |source: &str| {
        parse_cpp(source, "c++20", |p| {
            let ast = p.ast;
            (1..=ast.exprs.len())
                .filter_map(|i| ExprId::try_new(u32::try_from(i).ok()?))
                .filter(|&e| ast.exprs.get(e).kind() == ExprKind::CallExpr)
                .map(|e| ast.call_lookup_deferred_to_instantiation(e))
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(deferred(pre), [true]);
    assert_eq!(deferred(&post), [false]);
    let pre_tree = tree(pre);
    let post_tree = tree(&post);
    assert_eq!(pre_tree.cause, None);
    assert_eq!(post_tree.cause, None);
    assert_ne!(pre_tree.t_root, post_tree.t_root);
    // The same spelling still gives the same tree.
    assert_eq!(pre_tree.t_root, tree(pre).t_root);
}

// ===========================================================================
// 2. node-digest-local-by-place
#[test]
fn node_digest_local_by_place() {
    // Case A: add a new local `int a = 0;` in a same-length slot before `int b = 1;`.
    // Ordinals would shift `b` from 0 to 1, changing `return b + 2;`; place-based
    // local keys keep `b` at the exact same relative offset.
    let before_same_len = "int f() {\n  /*       */\n  int b = 1;\n  return b + 2;\n}\n";
    let after_same_len = "int f() {\n  int a = 0; \n  int b = 1;\n  return b + 2;\n}\n";

    let tree_before = parse_cpp(before_same_len, "c++20", |p| {
        with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f")))
    });
    let tree_after =
        parse_cpp(after_same_len, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));

    let ret_before = copy_source_from_tree(
        &tree_before,
        rel_range_of(before_same_len, &tree_before, "return b + 2;"),
    )
    .unwrap();
    let ret_after = copy_source_from_tree(
        &tree_after,
        rel_range_of(after_same_len, &tree_after, "return b + 2;"),
    )
    .unwrap();
    assert_eq!(
        ret_before.node_digest, ret_after.node_digest,
        "adding local before `b` must not shift `b`'s place key"
    );

    // Case B: insert `int a = 0;\n  ` (shifting `b` by `delta` bytes) and map
    // post-image offsets back to pre-image offsets through the edit set's map.
    let before = "int f() {\n  int b = 1;\n  return b + 2;\n}\n";
    let inserted = "int a = 0;\n  ";
    let insert_abs = before.find("int b = 1;").unwrap();
    let after = format!("{}{}{}", &before[..insert_abs], inserted, &before[insert_abs..]);

    let t_pre = parse_cpp(before, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let insert_rel = (insert_abs as u32) - t_pre.base_offset;
    let delta = inserted.len() as u32;
    let t_post = parse_cpp(&after, "c++20", |p| {
        with_ctx(p, |c| {
            let map = |off: u32| if off >= insert_rel + delta { off - delta } else { off };
            c.entity_tree_mapped(find_fn(p.ast, "f"), &map)
        })
    });

    let ret_pre =
        copy_source_from_tree(&t_pre, rel_range_of(before, &t_pre, "return b + 2;")).unwrap();
    let ret_post =
        copy_source_from_tree(&t_post, rel_range_of(&after, &t_post, "return b + 2;")).unwrap();
    assert_eq!(
        ret_pre.node_digest, ret_post.node_digest,
        "mapped post-image local place matches pre-image even after inserting local before it"
    );

    // Holed digest with gap before `int b = 1;` equals post-image with hole at `int a = 0;`!
    let h_pre = holed_at_places(&t_pre, &[ByteRange::new(insert_rel, 0)]).unwrap();
    let h_post = holed_at_places(&t_post, &[rel_range_of(&after, &t_post, "int a = 0;")]).unwrap();
    assert_eq!(h_pre, h_post);
}

// ===========================================================================
// 3. holed-digest-hole-count-irrelevant
#[test]
fn holed_digest_hole_count_irrelevant() {
    // Statement list: 0 (gap), 1, 2, and 3 statements replaced at the same place.
    let s0 = "void g(int);\nvoid f() {\n  g(0);\n  g(9);\n}\n";
    let s1 = "void g(int);\nvoid f() {\n  g(0);\n  g(1);\n  g(9);\n}\n";
    let s2 = "void g(int);\nvoid f() {\n  g(0);\n  g(1); g(2);\n  g(9);\n}\n";
    let s3 = "void g(int);\nvoid f() {\n  g(0);\n  g(1); g(2); g(3);\n  g(9);\n}\n";

    let t0 = parse_cpp(s0, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let t1 = parse_cpp(s1, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let t2 = parse_cpp(s2, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let t3 = parse_cpp(s3, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));

    let gap0 = ByteRange::new(rel_range_of(s0, &t0, "g(9);").offset, 0);
    let r1 = rel_range_of(s1, &t1, "g(1);");
    let r2 = rel_range_of(s2, &t2, "g(1); g(2);");
    let r3 = rel_range_of(s3, &t3, "g(1); g(2); g(3);");

    let h0 = holed_at_places(&t0, &[gap0]).unwrap();
    let h1 = holed_at_places(&t1, &[r1]).unwrap();
    let h2 = holed_at_places(&t2, &[r2]).unwrap();
    let h3 = holed_at_places(&t3, &[r3]).unwrap();

    assert_eq!(h0, h1, "0 elements vs 1 element in block hole");
    assert_eq!(h1, h2, "1 element vs 2 elements in block hole");
    assert_eq!(h2, h3, "2 elements vs 3 elements in block hole");

    // Argument list: 0, 1, 2 arguments in a variadic call.
    let a0 = "void v(int, ...);\nvoid f() { v(0); }\n";
    let a1 = "void v(int, ...);\nvoid f() { v(0, 1); }\n";
    let a2 = "void v(int, ...);\nvoid f() { v(0, 1, 2); }\n";

    let ta0 = parse_cpp(a0, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let ta1 = parse_cpp(a1, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let ta2 = parse_cpp(a2, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));

    // Since fix round 6 the gap after the first argument is refused (the
    // call's opening bracket is scanned, §15.5 rule (g)); the run `0, 1`
    // names the list.
    let gap_a0 = ByteRange::new(rel_range_of(a0, &ta0, "0)").offset + 1, 0);
    assert_eq!(locate_in_tree(&ta0, gap_a0), Err(TreeError::Unaligned));
    // Use `Hole::ListRun` on `ArgList` for [1..1), [1..2), [1..3).
    let Hole::ListRun { path: p0, start: st0, end: en0 } =
        locate_in_tree(&ta1, rel_range_of(a1, &ta1, "0, 1")).unwrap()
    else {
        panic!("expected list run for the two arguments");
    };
    assert_eq!((st0, en0), (0, 2));
    let ha0 = holed(&ta0, &[Hole::ListRun { path: p0.clone(), start: 1, end: 1 }]).unwrap();
    let ha1 = holed(&ta1, &[Hole::ListRun { path: p0.clone(), start: 1, end: 2 }]).unwrap();
    let ha2 = holed(&ta2, &[Hole::ListRun { path: p0, start: 1, end: 3 }]).unwrap();
    assert_eq!(ha0, ha1, "0 vs 1 argument in list hole");
    assert_eq!(ha1, ha2, "1 vs 2 arguments in list hole");
}

// ===========================================================================
// 4. holed-digest-container-shallow-kept
#[test]
fn holed_digest_container_shallow_kept() {
    // Part A: CallExpr whose resolved callee differs while the argument is a hole.
    let s1 = "void g(int); void g(double);\nvoid f(int x) { g(x); }\n";
    let s2 = "void g(int); void g(double);\nvoid f(double x) { g(x); }\n";
    // Same outer signature `void f(int x)` with overloaded callee `g1` vs `g2`
    // so the ONLY difference is the callee of the call containing the hole!
    // (Returned, so the call is not the whole of an expression statement,
    // which since fix round 6 shares its extent and is the outer hole.)
    let c1 = "int g1(int); int g2(int);\nint f(int x) { return g1(x); }\n";
    let c2 = "int g1(int); int g2(int);\nint f(int x) { return g2(x); }\n";

    let tc1 = parse_cpp(c1, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let tc2 = parse_cpp(c2, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));

    let hole_x1 = rel_range_of_nth(c1, &tc1, "x", 1);
    let hole_x2 = rel_range_of_nth(c2, &tc2, "x", 1);
    assert_ne!(
        holed_at_places(&tc1, &[hole_x1]).unwrap(),
        holed_at_places(&tc2, &[hole_x2]).unwrap(),
        "call containing hole with different callee must differ"
    );

    // Directly check that the CallExpr node's OWN shallow digest encodes the
    // resolved callee (kills Mutation 1 even if callee child were a hole!).
    let Hole::Node { path: call_p1 } =
        locate_in_tree(&tc1, rel_range_of(c1, &tc1, "g1(x)")).unwrap()
    else {
        panic!("expected CallExpr node");
    };
    let Hole::Node { path: call_p2 } =
        locate_in_tree(&tc2, rel_range_of(c2, &tc2, "g2(x)")).unwrap()
    else {
        panic!("expected CallExpr node");
    };
    assert_ne!(
        node_at(&tc1.root, &call_p1.0).shallow,
        node_at(&tc2.root, &call_p2.0).shallow,
        "CallExpr shallow digest must include its resolved callee"
    );

    // Part B: CXXConstructExpr whose resolved constructor differs (no callee child
    // expression at all — the constructor lives ONLY in the container's shallow!).
    let k1 = "struct S { S(int); S(long); };\nS f(int a, long b) { return S(a); }\n";
    let k2 = "struct S { S(int); S(long); };\nS f(int a, long b) { return S(b); }\n";
    let tk1 = parse_cpp(k1, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let tk2 = parse_cpp(k2, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let hk1 = holed_at_places(&tk1, &[rel_range_of(k1, &tk1, "(a)").offset_by(1, 1)]).unwrap();
    let hk2 = holed_at_places(&tk2, &[rel_range_of(k2, &tk2, "(b)").offset_by(1, 1)]).unwrap();
    assert_ne!(hk1, hk2, "constructor call containing hole with different overload must differ");

    // Also verify when overload changes even if hole expression has the SAME
    // type (e.g. `S` in two versions where constructor 1 vs constructor 2 is chosen).
    let o1 = "struct S { S(int); };\nS f(int a) { return S(a); }\n";
    let o2 = "struct S { S(int, int = 0); };\nS f(int a) { return S(a); }\n";
    let to1 = parse_cpp(o1, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let to2 = parse_cpp(o2, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let ho1 = holed_at_places(&to1, &[rel_range_of(o1, &to1, "(a)").offset_by(1, 1)]).unwrap();
    let ho2 = holed_at_places(&to2, &[rel_range_of(o2, &to2, "(a)").offset_by(1, 1)]).unwrap();
    assert_ne!(
        ho1, ho2,
        "same argument type `int`, different constructor callee -> holed digests must differ"
    );
    let _ = (s1, s2);
}

trait RangeExt {
    fn offset_by(self, dx: u32, len: u32) -> ByteRange;
}
impl RangeExt for ByteRange {
    fn offset_by(self, dx: u32, len: u32) -> ByteRange {
        ByteRange::new(self.offset + dx, len)
    }
}

// ===========================================================================
// 5. holed-digest-expression-hole-type
#[test]
fn holed_digest_expression_hole_type() {
    // 5a. Same type and value category -> equal holed digest.
    let s1 = "int f() { return 1; }\n";
    let s2 = "int f() { return 2 + 3; }\n";
    let t1 = parse_cpp(s1, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let t2 = parse_cpp(s2, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let h1 = holed_at_places(&t1, &[rel_range_of(s1, &t1, "1")]).unwrap();
    let h2 = holed_at_places(&t2, &[rel_range_of(s2, &t2, "2 + 3")]).unwrap();
    assert_eq!(h1, h2, "same expression hole type/valcat -> equal holed digest");

    // 5b. Different type (int vs double in a discarded-value operand) -> different holed digest.
    let d1 = "void f() { (void)(1); }\n";
    let d2 = "void f() { (void)(1.5); }\n";
    let td1 = parse_cpp(d1, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let td2 = parse_cpp(d2, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let hd1 = holed_at_places(&td1, &[rel_range_of(d1, &td1, "1")]).unwrap();
    let hd2 = holed_at_places(&td2, &[rel_range_of(d2, &td2, "1.5")]).unwrap();
    assert_ne!(hd1, hd2, "int hole vs double hole must differ");
    // Fix round 6: a whole expression statement `1;` ends before its `;`,
    // so `1` is the statement's extent too and the hole is the statement
    // (tie rule 2: the outermost), which has no type: a statement may be
    // replaced by any statement.
    let (e1, e2) = ("void f() { 1; }\n", "void f() { 1.5; }\n");
    let te1 = parse_cpp(e1, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let te2 = parse_cpp(e2, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    assert_eq!(
        holed_at_places(&te1, &[rel_range_of(e1, &te1, "1")]).unwrap(),
        holed_at_places(&te2, &[rel_range_of(e2, &te2, "1.5")]).unwrap(),
        "a statement hole is untyped"
    );

    // 5c. Absorbed LValueToRValue conversion of scalar type (`08` §9.2 rule 5):
    // `42` (prvalue int) vs `kAnswer` (lvalue int under LValueToRValue cast -> prvalue int)
    // MUST align!
    let l1 = "constexpr int kAnswer = 42;\nint f() { return 42; }\n";
    let l2 = "constexpr int kAnswer = 42;\nint f() { return kAnswer; }\n";
    let tl1 = parse_cpp(l1, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let tl2 = parse_cpp(l2, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let hl1 = holed_at_places(&tl1, &[rel_range_of_nth(l1, &tl1, "42", 1)]).unwrap();
    let hl2 = holed_at_places(&tl2, &[rel_range_of_nth(l2, &tl2, "kAnswer", 1)]).unwrap();
    assert_eq!(hl1, hl2, "scalar LValueToRValue absorbed: `42` and `kAnswer` align");

    // 5d. Reference binding (no LValueToRValue): lvalue `kAnswer` vs prvalue `42`
    // MUST NOT align!
    let r1 = "constexpr int kAnswer = 42;\nvoid take(const int&);\nvoid f() { take(42); }\n";
    let r2 = "constexpr int kAnswer = 42;\nvoid take(const int&);\nvoid f() { take(kAnswer); }\n";
    let tr1 = parse_cpp(r1, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let tr2 = parse_cpp(r2, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, "f"))));
    let hr1 = holed_at_places(&tr1, &[rel_range_of_nth(r1, &tr1, "42", 1)]).unwrap();
    let hr2 = holed_at_places(&tr2, &[rel_range_of_nth(r2, &tr2, "kAnswer", 1)]).unwrap();
    assert_ne!(hr1, hr2, "prvalue vs lvalue bound to `const int&` must NOT align");
}

// ===========================================================================
// 6. spine-subset-equals-direct (>= 200 entities of the fixture corpus)
// 7. spine-size-bound (measures and reports distribution on the fixture corpus)
fn collect_corpus_files(max_files: usize) -> Vec<(PathBuf, String, String)> {
    let mut dirs = common::dirs("equal");
    dirs.extend(common::dirs("differ"));
    let mut out = Vec::new();
    for dir in dirs {
        if out.len() >= max_files {
            break;
        }
        let main_path = if dir.join("t.cpp").is_file() {
            dir.join("t.cpp")
        } else if dir.join("a.cpp").is_file() {
            dir.join("a.cpp")
        } else {
            continue;
        };
        let Ok(src) = std::fs::read_to_string(&main_path) else { continue };
        // Skip fixtures that require special driver args/targets/modules/errors.
        if src.contains("// errors:")
            || src.contains("// args:")
            || src.contains("// target:")
            || src.contains("// module:")
            || src.contains("#include \"") && !src.contains("#include \"side.h\"")
        {
            continue;
        }
        let std = src
            .lines()
            .next()
            .and_then(|l| l.strip_prefix("// std:"))
            .map_or("c++20", str::trim)
            .to_owned();
        // Strip `#include "side.h"` cleanly if present.
        let clean = src.replace("#include \"side.h\"", "");
        out.push((main_path, clean, std));
    }
    out
}

#[test]
fn spine_subset_equals_direct() {
    on_walk_stack(|| {
        let fixtures = collect_corpus_files(400);
        let mut rng = Rng(0x511b_0185_dead_beef);
        let mut entities_tested = 0usize;
        let mut subsets_checked = 0usize;

        for (path, src, std) in &fixtures {
            if entities_tested >= 250 {
                break;
            }
            let files = [("main.cpp", src.as_str())];
            let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std };
            let res = parse_with_tables(&snippet, &Extra::default(), |p| {
                if p.errors > 0 {
                    return;
                }
                with_ctx(p, |ctx| {
                    for ent in ctx.entities() {
                        if entities_tested >= 250 {
                            break;
                        }
                        let tree = ctx.entity_tree(ent);
                        if tree.cause.is_some() {
                            continue;
                        }
                        let places = collect_locatable_places(&tree, 6);
                        if places.is_empty() {
                            continue;
                        }
                        let sp = spine(&tree, &places).unwrap_or_else(|e| {
                            panic!("spine failed on {}: {e}", path.display());
                        });
                        // Round-trip through canonical wire format!
                        let encoded = sp.encode();
                        let decoded = Spine::decode(&encoded).unwrap_or_else(|e| {
                            panic!("decode failed on {}: {e}", path.display());
                        });
                        assert_eq!(sp, decoded, "wire round-trip mismatch on {}", path.display());
                        check(&decoded, tree.t_root, tree.a_root).unwrap_or_else(|e| {
                            panic!("check failed on {}: {e}", path.display());
                        });

                        // Test empty, full, and random subsets.
                        let mut subsets: Vec<Vec<ByteRange>> = vec![Vec::new(), places.clone()];
                        for &single in places.iter().take(3) {
                            subsets.push(vec![single]);
                        }
                        for _ in 0..4 {
                            let mask = rng.next();
                            let sub: Vec<ByteRange> = places
                                .iter()
                                .enumerate()
                                .filter(|&(i, _)| (mask >> i) & 1 != 0)
                                .map(|(_, &r)| r)
                                .collect();
                            subsets.push(sub);
                        }

                        for sub in &subsets {
                            let direct = holed_at_places(&tree, sub).unwrap_or_else(|e| {
                                panic!("direct holed failed on {}: {e}", path.display());
                            });
                            let via_spine =
                                holed_from_spine(&decoded, tree.t_root, tree.a_root, sub)
                                    .unwrap_or_else(|e| {
                                        panic!(
                                            "holed_from_spine failed on {} sub={sub:?}: {e}",
                                            path.display()
                                        );
                                    });
                            assert_eq!(
                                direct,
                                via_spine,
                                "holed_from_spine != direct on {} sub={sub:?}",
                                path.display()
                            );
                            subsets_checked += 1;
                        }

                        entities_tested += 1;
                    }
                });
            });
            if let Err(err) = res {
                // Only ignore snippet setup errors (e.g. missing header), NEVER a test panic!
                assert!(
                    !err.contains("the callback panicked"),
                    "callback panicked on {}: {err}",
                    path.display()
                );
            }
        }

        eprintln!(
            "spine_subset_equals_direct: tested {entities_tested} entities, {subsets_checked} subsets"
        );
        assert!(
            entities_tested >= 200,
            "expected at least 200 corpus entities, got {entities_tested}"
        );
    });
}

#[test]
fn spine_size_bound() {
    on_walk_stack(|| {
        let fixtures = collect_corpus_files(400);
        let mut sizes: Vec<usize> = Vec::new();
        let mut full_tree_count = 0usize;

        for (_path, src, std) in &fixtures {
            if sizes.len() >= 300 {
                break;
            }
            let files = [("main.cpp", src.as_str())];
            let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std };
            let res = parse_with_tables(&snippet, &Extra::default(), |p| {
                if p.errors > 0 {
                    return;
                }
                with_ctx(p, |ctx| {
                    for ent in ctx.entities() {
                        if sizes.len() >= 300 {
                            break;
                        }
                        let tree = ctx.entity_tree(ent);
                        if tree.cause.is_some() {
                            continue;
                        }
                        let places = collect_locatable_places(&tree, 1);
                        let Some(&site) = places.first() else { continue };
                        if let Ok(sp) = spine(&tree, &[site]) {
                            let bytes = sp.encode().len();
                            if sp.is_full_tree() {
                                full_tree_count += 1;
                            }
                            sizes.push(bytes);
                        }
                    }
                });
            });
            // A fixture that does not parse is skipped; a callback panic is not.
            if let Err(e) = res {
                assert!(!e.contains("panicked"), "{e}");
            }
        }

        assert!(sizes.len() >= 200, "measured {} entities (< 200)", sizes.len());
        sizes.sort_unstable();
        let n = sizes.len();
        let p50 = sizes[n / 2];
        let p90 = sizes[(n * 90) / 100];
        let p99 = sizes[(n * 99) / 100];
        let max = *sizes.last().unwrap();
        let min = sizes[0];
        let mean = sizes.iter().sum::<usize>() / n;
        eprintln!(
            "WP-185 corpus single-site spine size distribution (n={n}, full_tree={full_tree_count}): \
             min={min}B, p50={p50}B, mean={mean}B, p90={p90}B, p99={p99}B, max={max}B"
        );
        // Median single-site spine on the fixture corpus must stay well below 2.6 kB.
        assert!(p50 <= 2600, "median spine size {p50}B exceeds 2600B cost guide");
    });
}

// ===========================================================================
// 8. spine-fan-out-bounded (10,000-statement block: <= 14 sibling pairs)
#[test]
fn spine_fan_out_bounded() {
    on_walk_stack(|| {
        let mut src = String::from("void f(int& x) {\n");
        for i in 0..10_000 {
            if i == 5_000 {
                src.push_str("  x += 999999;\n");
            } else {
                src.push_str("  x += 1;\n");
            }
        }
        src.push_str("}\n");

        parse_cpp(&src, "c++20", |p| {
            with_ctx(p, |ctx| {
                let tree = ctx.entity_tree(find_fn(p.ast, "f"));
                let site = rel_range_of(&src, &tree, "x += 999999;");
                let sp = spine(&tree, &[site]).unwrap();
                assert!(!sp.is_full_tree(), "10,000-statement block must use Pruned spine");
                let max_pairs = sp.max_sibling_pairs_at_any_level();
                let encoded = sp.encode();
                eprintln!(
                    "spine_fan_out_bounded: 10,000 stmts -> max_sibling_pairs={max_pairs}, encoded={}B",
                    encoded.len()
                );
                assert!(
                    max_pairs <= 14,
                    "10,000-statement block path cost {max_pairs} sibling pairs (> 14)"
                );
                let decoded = Spine::decode(&encoded).unwrap();
                check(&decoded, tree.t_root, tree.a_root).unwrap();
                assert_eq!(
                    holed_from_spine(&decoded, tree.t_root, tree.a_root, &[site]).unwrap(),
                    holed_at_places(&tree, &[site]).unwrap()
                );
            });
        });
    });
}

// ===========================================================================
// 9. spine-root-equals-stored-tree-digest
#[test]
fn spine_root_equals_stored_tree_digest() {
    let src = "int f(int x) { return x + 1; }\n";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "f"));
            let site = rel_range_of(src, &tree, "x + 1");
            let sp = spine(&tree, &[site]).unwrap();
            check(&sp, tree.t_root, tree.a_root).unwrap();
            let empty_holed = holed_from_spine(&sp, tree.t_root, tree.a_root, &[]).unwrap();
            assert_eq!(empty_holed, tree.t_root);
        });
    });
}

/// digest §15, context facts (WP-622): the root of a C-linkage entity's tree
/// tells which of its declarations share a namespace. The same declarations
/// in one namespace, or in one of another name, are the same tree.
#[test]
fn a_tree_tells_the_namespaces_of_a_c_entity_apart() {
    let root = |kind: &str, first: &str, second: &str| {
        let decl = |ns: &str| match kind {
            "function" => format!("namespace {ns} {{ extern \"C\" void e(int); }}\n"),
            _ => format!("namespace {ns} {{ extern \"C\" int e; }}\n"),
        };
        let mut roots = ["c++20", "c++23"].map(|std| {
            parse_cpp(&(decl(first) + &decl(second)), std, |p| {
                let e = p
                    .ast
                    .decls
                    .ids()
                    .find(|&d| {
                        matches!(p.ast.decls.get(d).kind(), DeclKind::Function | DeclKind::Var)
                    })
                    .expect("the entity");
                with_ctx(p, |ctx| {
                    let tree = ctx.entity_tree(e);
                    assert_eq!(tree.cause, None, "{kind} {first} {second} {std}");
                    tree.t_root
                })
            })
        });
        roots.sort_unstable();
        assert_eq!(roots[0], roots[1], "{kind} {first} {second}");
        roots[0]
    };
    for kind in ["function", "variable"] {
        let together = root(kind, "a", "a");
        assert_eq!(root(kind, "b", "b"), together, "{kind}: renamed together");
        assert_ne!(root(kind, "a", "b"), together, "{kind}: parted");
        assert_eq!(root(kind, "b", "a"), root(kind, "a", "b"), "{kind}: names do not count");
    }
}

// ===========================================================================
// 10. spine-of-another-entity-rejected
#[test]
fn spine_of_another_entity_rejected() {
    let src = "int f(int x) { return x + 1; }\nint g(int x) { return x + 2; }\n";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tf = ctx.entity_tree(find_fn(p.ast, "f"));
            let tg = ctx.entity_tree(find_fn(p.ast, "g"));
            let site_f = rel_range_of(src, &tf, "x + 1");
            let sp_f = spine(&tf, &[site_f]).unwrap();
            assert_eq!(check(&sp_f, tg.t_root, tg.a_root), Err(TreeError::TreeRootMismatch));
            assert!(holed_from_spine(&sp_f, tg.t_root, tg.a_root, &[site_f]).is_err());
        });
    });
}

// ===========================================================================
// 11. spine-altered-rejected
#[test]
fn spine_altered_rejected() {
    let src = "int f(int x) { return x + 1; }\n";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "f"));
            let site = rel_range_of(src, &tree, "x + 1");
            let sp = spine(&tree, &[site]).unwrap();

            // 11a. Wrong stored t_root alone (a_root matches) -> TreeRootMismatch.
            let mut bad_t = tree.t_root;
            bad_t.0[0] ^= 0xFF;
            assert_eq!(check(&sp, bad_t, tree.a_root), Err(TreeError::TreeRootMismatch));

            // 11b. Wrong stored a_root alone (t_root matches) -> AuthRootMismatch.
            let mut bad_a = tree.a_root;
            bad_a.0[0] ^= 0xFF;
            assert_eq!(check(&sp, tree.t_root, bad_a), Err(TreeError::AuthRootMismatch));

            // 11c. Tampered shallow digest inside the spine -> TreeRootMismatch.
            let mut tampered = sp.clone();
            match &mut tampered.body {
                SpineBody::Pruned(r) => r.shallow.0[0] ^= 1,
                SpineBody::FullTree(r) => r.shallow.0[0] ^= 1,
            }
            assert_eq!(
                check(&tampered, tree.t_root, tree.a_root),
                Err(TreeError::TreeRootMismatch)
            );

            // 11d. Tampered written flag (t_root stays IDENTICAL, only a_root changes!)
            // -> AuthRootMismatch!
            let mut tampered_flag = sp.clone();
            match &mut tampered_flag.body {
                SpineBody::Pruned(r) => r.flags.0 ^= NodeFlags::WRITTEN,
                SpineBody::FullTree(r) => r.flags.0 ^= NodeFlags::WRITTEN,
            }
            assert_eq!(
                check(&tampered_flag, tree.t_root, tree.a_root),
                Err(TreeError::AuthRootMismatch)
            );
        });
    });
}

// ===========================================================================
// 12. spine-content-addressed-equal-claims-one-spine
#[test]
fn spine_content_addressed_equal_claims_one_spine() {
    let hdr = "inline int helper(int x) { return x * 2 + 1; }\n";
    let tu1 = "#include \"h.h\"\nint a() { return helper(1); }\n";
    let tu2 = "int unrelated_before = 42;\n\n\n#include \"h.h\"\nint b() { return helper(2); }\n";

    let (t1, sp1) = parse_files(&[("h.h", hdr), ("main.cpp", tu1)], "main.cpp", "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "helper"));
            let site = rel_range_of(hdr, &tree, "x * 2");
            let sp = spine(&tree, &[site]).unwrap();
            (tree, sp)
        })
    });
    let (t2, sp2) = parse_files(&[("h.h", hdr), ("main.cpp", tu2)], "main.cpp", "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "helper"));
            let site = rel_range_of(hdr, &tree, "x * 2");
            let sp = spine(&tree, &[site]).unwrap();
            (tree, sp)
        })
    });

    assert_eq!(t1.t_root, t2.t_root);
    assert_eq!(t1.a_root, t2.a_root);
    assert_eq!(sp1.key(t1.t_root, t1.a_root), sp2.key(t2.t_root, t2.a_root));
    assert_eq!(sp1.encode(), sp2.encode());
}

// ===========================================================================
// 13. site-smallest-covering-node
#[test]
fn site_smallest_covering_node() {
    let src = "int g(int, int);\nint f(int a, int b) {\n  return g(a + 1, b);\n}\n";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "f"));

            let r_ret = rel_range_of(src, &tree, "return g(a + 1, b)");
            let r_call = rel_range_of(src, &tree, "g(a + 1, b)");
            let r_add = rel_range_of(src, &tree, "a + 1");
            let r_one = rel_range_of(src, &tree, "1");

            let Hole::Node { path: p_ret } = locate_in_tree(&tree, r_ret).unwrap() else {
                panic!("expected node for return");
            };
            let Hole::Node { path: p_call } = locate_in_tree(&tree, r_call).unwrap() else {
                panic!("expected node for call");
            };
            let Hole::Node { path: p_add } = locate_in_tree(&tree, r_add).unwrap() else {
                panic!("expected node for a + 1");
            };
            let Hole::Node { path: p_one } = locate_in_tree(&tree, r_one).unwrap() else {
                panic!("expected node for 1");
            };

            assert!(p_call.0.starts_with(&p_ret.0) && p_call.0.len() > p_ret.0.len());
            assert!(p_add.0.starts_with(&p_call.0) && p_add.0.len() > p_call.0.len());
            assert!(p_one.0.starts_with(&p_add.0) && p_one.0.len() > p_add.0.len());
            assert_eq!(node_at(&tree.root, &p_one.0).extent.unwrap().range(), r_one);
        });
    });
}

// ===========================================================================
// 14. site-claim-names-larger-node-gets-smaller-hole
#[test]
fn site_claim_names_larger_node_gets_smaller_hole() {
    let src = "int g(int);\nint f(int a) {\n  return g(a + 1);\n}\n";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "f"));
            let larger_claim = rel_range_of(src, &tree, "g(a + 1)");
            let actual_edit = rel_range_of(src, &tree, "1");

            // Even if a spine was built knowing about `larger_claim` AND `actual_edit`
            // (so `spine.places` starts with the larger claim!), locating `actual_edit`
            // yields the SMALLER hole (`1`), never `g(a + 1)`!
            let sp = spine(&tree, &[larger_claim, actual_edit]).unwrap();
            let h_large = locate_in_spine(&sp, larger_claim).unwrap();
            let h_small = locate_in_spine(&sp, actual_edit).unwrap();
            assert_ne!(h_large, h_small);

            let Hole::Node { path: p_large } = h_large else { panic!() };
            let Hole::Node { path: p_small } = h_small else { panic!() };
            assert!(p_small.0.starts_with(&p_large.0) && p_small.0.len() > p_large.0.len());

            // Holed digest for `actual_edit` keeps `g(...)` and `+` outside the hole!
            let d_small = holed_from_spine(&sp, tree.t_root, tree.a_root, &[actual_edit]).unwrap();
            let d_large = holed_from_spine(&sp, tree.t_root, tree.a_root, &[larger_claim]).unwrap();
            assert_ne!(d_small, d_large);
            assert_eq!(d_small, holed_at_places(&tree, &[actual_edit]).unwrap());
        });
    });
}

// ===========================================================================
// 15. spine-extent-altered-rejected
#[test]
fn spine_extent_altered_rejected() {
    let src = "int g(int);\nint f(int a) {\n  return g(a + 1);\n}\n";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "f"));
            let site = rel_range_of(src, &tree, "1");
            let sp = spine(&tree, &[site]).unwrap();

            let mut altered = sp.clone();
            match &mut altered.body {
                SpineBody::Pruned(r) => {
                    r.extent.as_mut().unwrap().len += 1;
                }
                SpineBody::FullTree(r) => {
                    r.extent.as_mut().unwrap().len += 1;
                }
            }
            assert_eq!(check(&altered, tree.t_root, tree.a_root), Err(TreeError::AuthRootMismatch));
            assert_eq!(
                holed_from_spine(&altered, tree.t_root, tree.a_root, &[site]),
                Err(TreeError::AuthRootMismatch)
            );
            // Each of the extent's bits is committed too (fix round 6: a
            // spine cannot clear `scanned` to make a scanned extent a hole).
            for bit in 0..2 {
                let mut altered = sp.clone();
                let ext = match &mut altered.body {
                    SpineBody::Pruned(r) => r.extent.as_mut().unwrap(),
                    SpineBody::FullTree(r) => r.extent.as_mut().unwrap(),
                };
                if bit == 0 {
                    ext.scanned = !ext.scanned;
                } else {
                    ext.macro_expanded = !ext.macro_expanded;
                }
                assert_eq!(
                    check(&altered, tree.t_root, tree.a_root),
                    Err(TreeError::AuthRootMismatch),
                    "bit {bit}"
                );
                let back = Spine::decode(&altered.encode()).unwrap();
                assert_eq!(back, altered, "bit {bit}: the wire keeps it");
            }
        });
    });
}

// ===========================================================================
// 16. spine-stops-above-the-edit-rejected (`f(0)` for an edit of `0`)
#[test]
fn spine_stops_above_the_edit_rejected() {
    let src = "void f(int);\nvoid g() { f(0); }\n";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "g"));
            let range_call = rel_range_of(src, &tree, "f(0)");
            let range_zero = rel_range_of(src, &tree, "0");

            // Build a pruned spine that stops at `f(0)` (do NOT fall back to FullTree
            // — build a Pruned spine directly for `range_call` and force Pruned if tiny).
            let mut sp = spine(&tree, &[range_call]).unwrap();
            if sp.is_full_tree() {
                // On a tiny 1-line function, the automatic fallback may pick FullTree;
                // pad the function with enough sibling statements so the spine is Pruned!
                let mut big_src = String::from("void f(int);\nvoid g() {\n  f(0);\n");
                for _ in 0..40 {
                    big_src.push_str("  f(1);\n");
                }
                big_src.push_str("}\n");
                parse_cpp(&big_src, "c++20", |p2| {
                    with_ctx(p2, |ctx2| {
                        let t2 = ctx2.entity_tree(find_fn(p2.ast, "g"));
                        let rc = rel_range_of(&big_src, &t2, "f(0)");
                        let rz = rel_range_of(&big_src, &t2, "0");
                        let sp2 = spine(&t2, &[rc]).unwrap();
                        assert!(!sp2.is_full_tree(), "expected Pruned spine");
                        check(&sp2, t2.t_root, t2.a_root).unwrap();
                        assert_eq!(locate_in_spine(&sp2, rz), Err(TreeError::SpineTooShallow));
                        assert_eq!(
                            holed_from_spine(&sp2, t2.t_root, t2.a_root, &[rz]),
                            Err(TreeError::SpineTooShallow)
                        );
                    });
                });
                return;
            }
            let _ = &mut sp;
            assert_eq!(locate_in_spine(&sp, range_zero), Err(TreeError::SpineTooShallow));
            assert_eq!(
                holed_from_spine(&sp, tree.t_root, tree.a_root, &[range_zero]),
                Err(TreeError::SpineTooShallow)
            );
        });
    });
}

// ===========================================================================
// 17. site-implicit-node-is-never-a-hole
#[test]
fn site_implicit_node_is_never_a_hole() {
    // `g(42)` wraps `42` in implicit `CXXConstructExpr` / `MaterializeTemporaryExpr`
    // / `ImplicitCastExpr` that all cover `42`: locate MUST land on written `42`.
    let src = "struct S { S(int); };\nvoid g(S);\nvoid f() { g(42); }\n";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "f"));
            let r = rel_range_of(src, &tree, "42");
            let Hole::Node { path } = locate_in_tree(&tree, r).unwrap() else {
                panic!("expected Hole::Node for 42");
            };
            let n = node_at(&tree.root, &path.0);
            assert!(n.flags.written(), "located hole must be written, never implicit");
            assert!(n.children.is_empty(), "must descend past implicit wrappers to `42`");
            assert_eq!(n.extent.unwrap().range(), r);
        });
    });

    // Implicit `this->m` access: locating `m` lands on written `MemberExpr`,
    // never on the implicit `CXXThisExpr` child.
    let src_this = "struct A { int m; int get() { return m; } };\n";
    parse_cpp(src_this, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "get"));
            let r = rel_range_of_nth(src_this, &tree, "m", 1);
            let Hole::Node { path } = locate_in_tree(&tree, r).unwrap() else {
                panic!("expected Hole::Node for m");
            };
            let n = node_at(&tree.root, &path.0);
            assert!(n.flags.written(), "located hole must be written");
            assert_eq!(n.extent.unwrap().range(), r);
        });
    });
}

// ===========================================================================
// 18. site-one-macro-extent-outermost-written-node
#[test]
fn site_one_macro_extent_outermost_written_node() {
    let src = "#define WRAP(x) ((x) + 1)\nint f(int a) {\n  return WRAP(a);\n}\n";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "f"));
            let r = rel_range_of(src, &tree, "WRAP(a)");
            let Hole::Node { path } = locate_in_tree(&tree, r).unwrap() else {
                panic!("expected Hole::Node for macro invocation");
            };
            let n = node_at(&tree.root, &path.0);
            assert!(n.flags.written());
            assert_eq!(n.extent.unwrap().range(), r);
            assert!(n.extent.unwrap().macro_expanded, "macro flag must be set");
            // Verify it is the OUTERMOST written node of extent `r`: no ancestor
            // has `written && extent == r`, while at least one descendant shares `r`.
            for depth in 0..path.0.len() {
                let anc = node_at(&tree.root, &path.0[..depth]);
                assert!(
                    !(anc.flags.written() && anc.extent.is_some_and(|e| e.range() == r)),
                    "an ancestor at depth {depth} also had written extent {r:?}"
                );
            }
            // Verify at least one inner written descendant also has extent `r`,
            // confirming we truly picked the OUTERMOST among equal-extent written nodes.
            assert!(
                has_written_descendant_with_extent(n, r),
                "macro expansion has inner written nodes sharing invocation extent"
            );
        });
    });
}

fn has_written_descendant_with_extent(node: &TreeNode, r: ByteRange) -> bool {
    for c in &node.children {
        if c.flags.written()
            && !c.flags.synthetic_list()
            && c.extent.is_some_and(|e| e.range() == r)
        {
            return true;
        }
        if has_written_descendant_with_extent(c, r) {
            return true;
        }
    }
    false
}

// ===========================================================================
// 19. site-equal-extent-outermost-written-node (`Foo(x)`: functional cast over
// construction, no macro; plus non-macro written equal-extent pair)
#[test]
fn site_equal_extent_outermost_written_node() {
    // Part A: `Foo(x)` functional cast over construction, no macro.
    let src = "struct Foo { explicit Foo(int); };\nFoo f(int x) {\n  return Foo(x);\n}\n";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "f"));
            let r = rel_range_of(src, &tree, "Foo(x)");
            let Hole::Node { path } = locate_in_tree(&tree, r).unwrap() else {
                panic!("expected Hole::Node for Foo(x)");
            };
            let n = node_at(&tree.root, &path.0);
            assert!(n.flags.written());
            assert_eq!(n.extent.unwrap().range(), r);
            assert!(!n.extent.unwrap().macro_expanded, "no macro involved");
            for depth in 0..path.0.len() {
                let anc = node_at(&tree.root, &path.0[..depth]);
                assert!(
                    !(anc.flags.written() && anc.extent.is_some_and(|e| e.range() == r)),
                    "ancestor at depth {depth} also has written extent `Foo(x)`"
                );
            }
            // Confirm `CXXFunctionalCastExpr` is chosen (depth before inner `CXXConstructExpr`).
            assert_eq!(n.children.len(), 1, "functional cast wraps construction");
        });
    });

    // Part B: Two non-macro WRITTEN nodes of exact equal extent (`DeclStmt`
    // wrapping its single `VarDecl` `int a = 1;`, parsed with `parse_with_tables`
    // so `decl_extents` is enabled as in production Slip): locate MUST choose
    // the outermost (`DeclStmt`), never the inner `VarDecl` (kills Mutation 10!).
    let src_eq = "int f() {\n  int a = 1;\n  return a;\n}\n";
    let files = [("main.cpp", src_eq)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "f"));
            let r = rel_range_of(src_eq, &tree, "int a = 1;");
            let Hole::Node { path } = locate_in_tree(&tree, r).unwrap() else {
                panic!("expected Hole::Node for `int a = 1;`");
            };
            let n = node_at(&tree.root, &path.0);
            assert!(n.flags.written());
            assert_eq!(n.extent.unwrap().range(), r);
            assert!(!n.extent.unwrap().macro_expanded, "no macro involved");
            // Verify there is an inner written child with the EXACT same extent!
            assert!(
                n.children.iter().any(|c| {
                    c.flags.written()
                        && !c.flags.synthetic_list()
                        && c.extent.is_some_and(|e| e.range() == r)
                }),
                "expected inner written node (`VarDecl`) with equal extent under `DeclStmt`"
            );
            // Verify no written ancestor shares extent `r`.
            for depth in 0..path.0.len() {
                let anc = node_at(&tree.root, &path.0[..depth]);
                assert!(
                    !(anc.flags.written() && anc.extent.is_some_and(|e| e.range() == r)),
                    "ancestor at depth {depth} also has written extent `int a = 1;`"
                );
            }
        });
    })
    .expect("snippet parses");
}

// ===========================================================================
// 20. site-range-spelling-two-nodes-unaligned
#[test]
fn site_range_spelling_two_nodes_unaligned() {
    let src = "#define TWICE(x) ((x) + (x))\nint f(int a) {\n  return TWICE(a);\n}\n";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "f"));
            let inv = rel_range_of(src, &tree, "TWICE(a)");
            // The argument `a` inside `TWICE(a)` sits at `inv.offset + 6`, length 1.
            let arg_a = ByteRange::new(inv.offset + 6, 1);
            assert_eq!(locate_in_tree(&tree, arg_a), Err(TreeError::Unaligned));
        });
    });
}

// ===========================================================================
// 21. site-insertion-at-first-byte-is-a-gap
#[test]
fn site_insertion_at_first_byte_is_a_gap() {
    let src = "void f(int& x) {\n  x = 1;\n  x = 2;\n}\n";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "f"));
            let r2 = rel_range_of(src, &tree, "x = 2;");
            let ins = ByteRange::new(r2.offset, 0);
            let hole = locate_in_tree(&tree, ins).unwrap();
            match hole {
                Hole::ListRun { start, end, .. } => {
                    assert_eq!(
                        (start, end),
                        (1, 1),
                        "insertion at first byte of stmt 1 is gap [1..1)"
                    );
                }
                Hole::Node { .. } => panic!("insertion at first byte must be a gap, not a node"),
            }
            // Same via spine!
            let sp = spine(&tree, &[ins]).unwrap();
            assert_eq!(locate_in_spine(&sp, ins).unwrap(), hole);
        });
    });
}

// ===========================================================================
// 22. site-insertion-at-last-byte-is-a-gap
#[test]
fn site_insertion_at_last_byte_is_a_gap() {
    let src = "void f(int& x) {\n  x = 1;\n  x = 2;\n}\n";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "f"));
            let r1 = rel_range_of(src, &tree, "x = 1;");
            let ins = ByteRange::new(r1.end(), 0);
            let hole = locate_in_tree(&tree, ins).unwrap();
            match hole {
                Hole::ListRun { start, end, .. } => {
                    assert_eq!(
                        (start, end),
                        (1, 1),
                        "insertion at last byte of stmt 0 is gap [1..1)"
                    );
                }
                Hole::Node { .. } => panic!("insertion at last byte must be a gap, not a node"),
            }
            let sp = spine(&tree, &[ins]).unwrap();
            assert_eq!(locate_in_spine(&sp, ins).unwrap(), hole);
        });
    });
}

// ===========================================================================
// 23. spine-larger-than-tree-stores-tree (chain of 5,000 `+`)
#[test]
fn spine_larger_than_tree_stores_tree() {
    on_walk_stack(|| {
        let mut src = String::from("int f(int x) {\n  return x");
        for _ in 0..5_000 {
            src.push_str(" + 1");
        }
        src.push_str(";\n}\n");

        parse_cpp(&src, "c++20", |p| {
            with_ctx(p, |ctx| {
                let tree = ctx.entity_tree(find_fn(p.ast, "f"));
                // Target the deepest leaf `x` at the bottom of the 5,000-deep left chain!
                let site_x = rel_range_of(&src, &tree, "return x").offset_by(7, 1);
                let sp = spine(&tree, &[site_x]).unwrap();
                assert!(sp.is_full_tree(), "chain of 5,000 `+` must trigger full-tree fallback");
                let encoded = sp.encode();
                let decoded = Spine::decode(&encoded).unwrap();
                assert!(decoded.is_full_tree());
                check(&decoded, tree.t_root, tree.a_root).unwrap();
                assert_eq!(
                    locate_in_spine(&decoded, site_x).unwrap(),
                    locate_in_tree(&tree, site_x).unwrap()
                );
                assert_eq!(
                    holed_from_spine(&decoded, tree.t_root, tree.a_root, &[site_x]).unwrap(),
                    holed_at_places(&tree, &[site_x]).unwrap()
                );
                assert_eq!(
                    copy_source_from_spine(&decoded, tree.t_root, tree.a_root, site_x).unwrap(),
                    copy_source_from_tree(&tree, site_x).unwrap()
                );
            });
        });
    });
}

// ===========================================================================
// 24. spine-reaches-copy-sources-inside-site (`if (c) { A; B; }`)
#[test]
fn spine_reaches_copy_sources_inside_site() {
    let src = "void A(); void B();\nvoid f(bool c) {\n  if (c) { A(); B(); }\n}\n";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "f"));
            let r_if = rel_range_of(src, &tree, "if (c) { A(); B(); }");
            let r_a = rel_range_of_nth(src, &tree, "A()", 1);
            let r_b = rel_range_of_nth(src, &tree, "B()", 1);

            let sp = spine(&tree, &[r_if, r_a, r_b]).unwrap();
            let decoded = Spine::decode(&sp.encode()).unwrap();
            check(&decoded, tree.t_root, tree.a_root).unwrap();

            // Holed digest at the `if` site matches direct.
            assert_eq!(
                holed_from_spine(&decoded, tree.t_root, tree.a_root, &[r_if]).unwrap(),
                holed_at_places(&tree, &[r_if]).unwrap()
            );

            // Both copy sources inside the site are authenticated and readable!
            let first_tree = copy_source_from_tree(&tree, r_a).unwrap();
            let second_tree = copy_source_from_tree(&tree, r_b).unwrap();
            let first_spine =
                copy_source_from_spine(&decoded, tree.t_root, tree.a_root, r_a).unwrap();
            let second_spine =
                copy_source_from_spine(&decoded, tree.t_root, tree.a_root, r_b).unwrap();
            assert_eq!(first_spine, first_tree);
            assert_eq!(second_spine, second_tree);
            assert_ne!(first_spine.node_digest, second_spine.node_digest);
            assert_eq!(first_spine.extent.unwrap().range(), r_a);
            assert_eq!(second_spine.extent.unwrap().range(), r_b);
        });
    });
}

// ===========================================================================
// 25. spine-copy-source-altered-rejected
#[test]
fn spine_copy_source_altered_rejected() {
    let mut src =
        String::from("void A(); void B(); void C();\nvoid f(bool c) {\n  if (c) { A(); B(); }\n");
    for _ in 0..30 {
        src.push_str("  C();\n");
    }
    src.push_str("}\n");

    parse_cpp(&src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let tree = ctx.entity_tree(find_fn(p.ast, "f"));
            let r_if = rel_range_of(&src, &tree, "if (c) { A(); B(); }");
            let r_a = rel_range_of_nth(&src, &tree, "A()", 1);
            let r_b = rel_range_of_nth(&src, &tree, "B()", 1);

            let sp = spine(&tree, &[r_if, r_a, r_b]).unwrap();
            let Hole::Node { path: p_a } = locate_in_spine(&sp, r_a).unwrap() else {
                panic!("expected Hole::Node for A();");
            };

            // Tamper with the copy source `A();`'s shallow digest inside the spine.
            let mut tampered = sp.clone();
            mutate_spine_node_at(&mut tampered, &p_a.0, |shallow, _| {
                shallow.0[0] ^= 0x55;
            });
            assert_eq!(
                copy_source_from_spine(&tampered, tree.t_root, tree.a_root, r_a),
                Err(TreeError::TreeRootMismatch)
            );

            // Tamper with the copy source `A();`'s extent inside the spine.
            let mut tampered_ext = sp.clone();
            mutate_spine_node_at(&mut tampered_ext, &p_a.0, |_, ext| {
                ext.as_mut().unwrap().len += 1;
            });
            assert_eq!(
                copy_source_from_spine(&tampered_ext, tree.t_root, tree.a_root, r_a),
                Err(TreeError::AuthRootMismatch)
            );
        });
    });
}

fn mutate_spine_node_at(
    sp: &mut Spine,
    path: &[u32],
    f: impl FnOnce(&mut Digest, &mut Option<RelExtent>),
) {
    match &mut sp.body {
        SpineBody::FullTree(root) => {
            let mut cur = root;
            for &idx in path {
                cur = &mut cur.children[idx as usize];
            }
            f(&mut cur.shallow, &mut cur.extent);
        }
        SpineBody::Pruned(root) => {
            let mut cur = root;
            for &idx in path {
                cur = find_leaf_mut(cur.children.as_deref_mut().unwrap(), 0, idx).unwrap();
            }
            f(&mut cur.shallow, &mut cur.extent);
        }
    }
}

fn find_leaf_mut(m: &mut SpineMerkle, base: u32, target: u32) -> Option<&mut SpineNode> {
    match m {
        SpineMerkle::Pruned { .. } => None,
        SpineMerkle::Leaf(n) => (base == target).then_some(n.as_mut()),
        SpineMerkle::Branch { left, right } => {
            let lc = count_merkle(left);
            if target < base + lc {
                find_leaf_mut(left, base, target)
            } else {
                find_leaf_mut(right, base + lc, target)
            }
        }
    }
}

fn count_merkle(m: &SpineMerkle) -> u32 {
    match m {
        SpineMerkle::Pruned { count, .. } => *count,
        SpineMerkle::Leaf(_) => 1,
        SpineMerkle::Branch { left, right } => count_merkle(left) + count_merkle(right),
    }
}

// ===========================================================================
// 26. spine-hashed-by-position-shared-node (instantiated body where one
// non-dependent expression stands at three positions)
#[test]
fn spine_hashed_by_position_shared_node() {
    // In a pack fold `((ts + helper(1)) + ...)`, Kiln reuses the non-dependent
    // `helper(1)` expression node at all 3 positions in `f<int, int, int>`.
    let src = "\
int helper(int);
template <class... Ts>
int f(Ts... ts) {
  return ((ts + helper(1)) + ...);
}
int use() { return f(10, 20, 30); }
";
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |ctx| {
            let specs = find_fn_specs(p.ast, "f");
            assert_eq!(specs.len(), 1, "expected one instantiation of f");
            let spec = specs[0];
            let tree = ctx.definition_tree(spec).expect("definition tree of f<int, int, int>");

            // Verify KS9: `helper(1)` in the instantiated tree has the exact
            // written extent of `helper(1)` in the pattern!
            let r_helper = rel_range_of_nth(src, &tree, "helper(1)", 0);
            // Wait: `helper(1)` appears once in `src` (declaration is `helper(int)`).
            let mut helper_paths: Vec<Vec<u32>> = Vec::new();
            collect_paths_with_extent(&tree.root, r_helper, &mut Vec::new(), &mut helper_paths);

            // Also verify Kiln really shares the same ExprId at 3 positions in the AST!
            let def = p.ast.definition(spec).unwrap_or(spec);
            let body = p.ast.decls.function(def).unwrap().body.unwrap();
            let mut expr_ids: Vec<ExprId> = Vec::new();
            collect_call_exprs_in_stmt(p.ast, body, &mut expr_ids);
            let unique_exprs: BTreeSet<ExprId> = expr_ids.iter().copied().collect();
            eprintln!(
                "spine_hashed_by_position_shared_node: tree positions for `helper(1)`={}, \
                 AST call visits={}, unique ExprIds={}",
                helper_paths.len(),
                expr_ids.len(),
                unique_exprs.len()
            );
            assert_eq!(
                helper_paths.len(),
                3,
                "shared non-dependent `helper(1)` must appear at 3 distinct tree positions"
            );

            // All 3 positions have distinct paths, identical node digests, and
            // identical pattern extents (KS9!).
            let d0 = node_at(&tree.root, &helper_paths[0]).t_digest;
            let d1 = node_at(&tree.root, &helper_paths[1]).t_digest;
            let d2 = node_at(&tree.root, &helper_paths[2]).t_digest;
            assert_eq!(d0, d1);
            assert_eq!(d1, d2);

            // Because all 3 positions are hashed independently by position (NEVER
            // by node identity), holing position 0 differs from holing position 1,
            // and both differ from holing all 3! (Kills Mutation 9!)
            let h0 = holed(
                &tree,
                &[Hole::Node { path: slip_digest::tree::NodePath(helper_paths[0].clone()) }],
            )
            .unwrap();
            let h1 = holed(
                &tree,
                &[Hole::Node { path: slip_digest::tree::NodePath(helper_paths[1].clone()) }],
            )
            .unwrap();
            let h2 = holed(
                &tree,
                &[Hole::Node { path: slip_digest::tree::NodePath(helper_paths[2].clone()) }],
            )
            .unwrap();
            assert_ne!(h0, h1, "position 0 hole must differ from position 1 hole");
            assert_ne!(h1, h2, "position 1 hole must differ from position 2 hole");
            assert_ne!(h0, h2, "position 0 hole must differ from position 2 hole");

            // And locating the repeated byte range `helper(1)` in the instantiated
            // body returns `Unaligned` (3 positions cover it)!
            assert_eq!(locate_in_tree(&tree, r_helper), Err(TreeError::Unaligned));
        });
    });
}

fn collect_paths_with_extent(
    node: &TreeNode,
    target: ByteRange,
    cur: &mut Vec<u32>,
    out: &mut Vec<Vec<u32>>,
) {
    if node.flags.written()
        && !node.flags.synthetic_list()
        && node.extent.is_some_and(|e| e.range() == target)
    {
        out.push(cur.clone());
        return;
    }
    for (i, c) in node.children.iter().enumerate() {
        cur.push(i as u32);
        collect_paths_with_extent(c, target, cur, out);
        cur.pop();
    }
}

fn collect_call_exprs_in_stmt(ast: &Ast, st: slip_kiln::kiln::ast::StmtId, out: &mut Vec<ExprId>) {
    use slip_kiln::kiln::ast::stmt::StmtKind;
    let n = *ast.stmts.get(st);
    match n.kind() {
        StmtKind::CompoundStmt => {
            if let Some(l) = slip_kiln::kiln::ast::ListId::try_new(n.a()) {
                for s in ast.lists.iter::<slip_kiln::kiln::ast::StmtId>(l) {
                    collect_call_exprs_in_stmt(ast, s, out);
                }
            }
        }
        StmtKind::ReturnStmt => {
            if let Some(e) = ExprId::try_new(n.a()) {
                collect_call_exprs(ast, e, out);
            }
        }
        _ => {}
    }
}

fn collect_call_exprs(ast: &Ast, e: ExprId, out: &mut Vec<ExprId>) {
    if ast.exprs.get(e).kind() == ExprKind::CallExpr {
        out.push(e);
    }
    for c in ast.exprs.children(e, &ast.lists) {
        collect_call_exprs(ast, c, out);
    }
}

// ===========================================================================
// 27. spine-per-specialisation-content-addressed (two observers, one
// specialisation -> equal keys)
#[test]
fn spine_per_specialisation_content_addressed() {
    let hdr = "\
int g(int);
template <class T>
T compute(T x) {
  int k = g(10);
  return x + k;
}
";
    let tu1 = "#include \"t.h\"\nint a() { return compute(1); }\n";
    let tu2 = "int pad_before = 123;\n\n#include \"t.h\"\nint b() { return compute(2); }\n";

    let (t1, sp1) = parse_files(&[("t.h", hdr), ("main.cpp", tu1)], "main.cpp", "c++20", |p| {
        with_ctx(p, |ctx| {
            let spec = find_fn_specs(p.ast, "compute")[0];
            let tree = ctx.definition_tree(spec).expect("definition tree");
            let site = rel_range_of(hdr, &tree, "g(10)");
            let sp = spine(&tree, &[site]).unwrap();
            (tree, sp)
        })
    });
    let (t2, sp2) = parse_files(&[("t.h", hdr), ("main.cpp", tu2)], "main.cpp", "c++20", |p| {
        with_ctx(p, |ctx| {
            let spec = find_fn_specs(p.ast, "compute")[0];
            let tree = ctx.definition_tree(spec).expect("definition tree");
            let site = rel_range_of(hdr, &tree, "g(10)");
            let sp = spine(&tree, &[site]).unwrap();
            (tree, sp)
        })
    });

    assert_eq!(t1.t_root, t2.t_root);
    assert_eq!(t1.a_root, t2.a_root);
    assert_eq!(sp1.key(t1.t_root, t1.a_root), sp2.key(t2.t_root, t2.a_root));
    assert_eq!(sp1.encode(), sp2.encode());
}

// ===========================================================================
// FR1 Helpers

const SL2_P: u128 = (1u128 << 127) - 1;

fn sl2_neg(x: u128) -> u128 {
    if x == 0 { 0 } else { SL2_P - x }
}

fn sl2_inv(m: &Sl2) -> Sl2 {
    Sl2 { a: m.d, b: sl2_neg(m.b), c: sl2_neg(m.c), d: m.a }
}

fn sl2_prod(ms: &[Sl2]) -> Sl2 {
    ms.iter().fold(Sl2::IDENTITY, |acc, m| acc.mul(m))
}

fn spine_node_mut<'a>(root: &'a mut SpineNode, path: &[u32]) -> Option<&'a mut SpineNode> {
    let mut cur = root;
    for &idx in path {
        let m = cur.children.as_deref_mut()?;
        cur = find_leaf_mut(m, 0, idx)?;
    }
    Some(cur)
}

fn merkle_blocks(m: &SpineMerkle, base: u32, out: &mut Vec<(u32, u32, bool)>) {
    match m {
        SpineMerkle::Pruned { count, .. } => out.push((base, base + count, true)),
        SpineMerkle::Leaf(_) => out.push((base, base + 1, false)),
        SpineMerkle::Branch { left, right } => {
            let lc = count_merkle(left);
            merkle_blocks(left, base, out);
            merkle_blocks(right, base + lc, out);
        }
    }
}

/// The first `n` consecutive adjacent pruned blocks of `bl` (a run's end
/// children are `Leaf`s since WP-185 FR2, so the first pruned blocks of a
/// list need not be adjacent).
fn adjacent_pruned(bl: &[(u32, u32, bool)], n: usize) -> Vec<(u32, u32, bool)> {
    bl.windows(n)
        .find(|w| w.iter().all(|b| b.2) && w.windows(2).all(|p| p[0].1 == p[1].0))
        .unwrap_or_else(|| panic!("need {n} adjacent pruned blocks: {bl:?}"))
        .to_vec()
}

fn set_pruned_sl2(m: &mut SpineMerkle, base: u32, lo: u32, v: Sl2) -> bool {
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
            let lc = count_merkle(left);
            set_pruned_sl2(left, base, lo, v) || set_pruned_sl2(right, base + lc, lo, v)
        }
    }
}

fn find_first_pruned_mut(m: &mut SpineMerkle) -> Option<&mut SpineMerkle> {
    match m {
        SpineMerkle::Pruned { .. } => Some(m),
        SpineMerkle::Leaf(_) => None,
        SpineMerkle::Branch { left, right } => {
            find_first_pruned_mut(left).or_else(|| find_first_pruned_mut(right))
        }
    }
}

fn tree_of_fn(src: &str, name: &str) -> EntityTree {
    parse_cpp(src, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_fn(p.ast, name))))
}

fn tree_of_fn_with_tables(src: &str, name: &str) -> EntityTree {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "parse errors:\n{}\nsource:\n{src}", p.diagnostics);
        with_ctx(p, |c| c.entity_tree(find_fn(p.ast, name)))
    })
    .expect("snippet parses with tables")
}

/// A tree over a parse without Kiln's declaration extents: refused (SF-C).
fn tree_of_fn_without_tables(src: &str, name: &str) -> EntityTree {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "parse errors:\n{}\nsource:\n{src}", p.diagnostics);
        with_ctx(p, |c| c.entity_tree(find_fn(p.ast, name)))
    })
    .expect("snippet parses")
}

fn tree_of_named_entity(src: &str, name: &str) -> EntityTree {
    parse_cpp(src, "c++20", |p| {
        with_ctx(p, |c| {
            for ent in c.entities() {
                let n = p.ast.decls.get(ent);
                if matches!(
                    p.ast.names.view(n.name()),
                    DeclNameView::Identifier(sym) if p.ast.symbols().as_str(sym) == name
                ) {
                    return c.entity_tree(ent);
                }
            }
            panic!("entity `{name}` not found");
        })
    })
}

fn rel_in_entity(src: &str, tree: &EntityTree, needle: &str, nth: usize) -> ByteRange {
    let base = tree.base_offset as usize;
    let off = src[base..]
        .match_indices(needle)
        .nth(nth)
        .unwrap_or_else(|| panic!("needle `{needle}` (#{nth}) not found in entity body"))
        .0 as u32;
    ByteRange::new(off, needle.len() as u32)
}

fn find_ctor(ast: &Ast) -> DeclId {
    ast.decls
        .ids()
        .find(|&d| {
            let n = ast.decls.get(d);
            n.kind() == DeclKind::CXXConstructor && !n.has(DeclFlags::IMPLICIT)
        })
        .expect("written constructor not found")
}

// ===========================================================================
// FR1 — WA1: Authentication tree binds every pruned block's `t` summary
// (reviewer's two forgeries + all 6 adversarial variants).

#[test]
fn sl2_pruned_siblings_malleable_forgery_rejected() {
    let pad: String = (0..40).map(|_| "  e();\n").collect();
    let pre = format!(
        "void a(); void a2(); void b(); void c(); void d(); void e();\nvoid f() {{\n  a();\n  b(); c(); c(); c();\n  d();\n{pad}}}\n"
    );
    let post = format!(
        "void a(); void a2(); void b(); void c(); void d(); void e();\nvoid f() {{\n  a2();\n  d();\n{pad}}}\n"
    );
    let tpre = tree_of_fn(&pre, "f");
    let tpost = tree_of_fn(&post, "f");
    // The run's end children are `Leaf`s (WP-185 FR2): four statements leave
    // a pruned block inside it.
    let site = rel_range_of(&pre, &tpre, "b(); c(); c(); c();");
    let post_gap = ByteRange::new(rel_range_of(&post, &tpost, "\n  d();").offset + 3, 0);

    let Hole::ListRun { path, start, end } = locate_in_tree(&tpre, site).unwrap() else {
        panic!("expected ListRun");
    };
    let post_hole = locate_in_tree(&tpost, post_gap).unwrap();
    let honest_pre = holed_at_places(&tpre, &[site]).unwrap();
    let honest_post = holed_at_places(&tpost, &[post_gap]).unwrap();
    assert_ne!(honest_pre, honest_post);

    let sp = spine(&tpre, &[site]).unwrap();
    assert!(!sp.is_full_tree(), "need pruned spine");
    let mut forged = Spine::decode(&sp.encode()).unwrap();

    let list_pre = node_at(&tpre.root, &path.0);
    let mpre: Vec<Sl2> = list_pre.children.iter().map(|c| Sl2::from_digest(&c.t_digest)).collect();
    let g0 = sl2_prod(&mpre);
    let post_path = match &post_hole {
        Hole::ListRun { path, .. } | Hole::Node { path } => path.0.clone(),
    };
    let list_post = node_at(&tpost.root, &post_path);
    let mpost: Vec<Sl2> =
        list_post.children.iter().map(|c| Sl2::from_digest(&c.t_digest)).collect();
    let h = Sl2::from_digest(&hole_digest());
    let target = sl2_prod(&mpost[..1]).mul(&h).mul(&sl2_prod(&mpost[1..]));

    let SpineBody::Pruned(root) = &mut forged.body else { unreachable!() };
    let list = spine_node_mut(root, &path.0).unwrap();
    let merkle = list.children.as_deref_mut().unwrap();
    let mut bl = Vec::new();
    merkle_blocks(merkle, 0, &mut bl);
    let genuine = |lo: u32, hi: u32| sl2_prod(&mpre[lo as usize..hi as usize]);
    let prefix: Vec<_> = bl.iter().filter(|b| b.1 <= start).copied().collect();
    let run: Vec<_> = bl.iter().filter(|b| b.0 >= start && b.1 <= end).copied().collect();
    let pp = prefix.iter().find(|b| b.2).copied().expect("pruned prefix block");
    let rp = run.iter().find(|b| b.2).copied().expect("pruned run block");
    let s_prod = genuine(end, list_pre.children.len() as u32);
    let a_new = target.mul(&sl2_inv(&s_prod)).mul(&sl2_inv(&h));
    let r_new = sl2_inv(&a_new).mul(&g0).mul(&sl2_inv(&s_prod));
    let left_of = |blks: &[(u32, u32, bool)], b: (u32, u32, bool)| {
        sl2_prod(&blks.iter().filter(|x| x.0 < b.0).map(|x| genuine(x.0, x.1)).collect::<Vec<_>>())
    };
    let right_of = |blks: &[(u32, u32, bool)], b: (u32, u32, bool)| {
        sl2_prod(&blks.iter().filter(|x| x.0 > b.0).map(|x| genuine(x.0, x.1)).collect::<Vec<_>>())
    };
    let pblock = sl2_inv(&left_of(&prefix, pp)).mul(&a_new).mul(&sl2_inv(&right_of(&prefix, pp)));
    let rblock = sl2_inv(&left_of(&run, rp)).mul(&r_new).mul(&sl2_inv(&right_of(&run, rp)));
    assert!(pblock.is_valid() && rblock.is_valid());
    assert!(set_pruned_sl2(merkle, 0, pp.0, pblock));
    assert!(set_pruned_sl2(merkle, 0, rp.0, rblock));

    let forged = Spine::decode(&forged.encode()).unwrap();
    // WA1: `t_root` still matches (product preserved), so `a_root` MUST reject!
    assert_eq!(check(&forged, tpre.t_root, tpre.a_root), Err(TreeError::AuthRootMismatch));
    assert_eq!(
        holed_from_spine(&forged, tpre.t_root, tpre.a_root, &[site]),
        Err(TreeError::AuthRootMismatch)
    );
}

#[test]
fn sl2_copy_source_run_forgery_rejected() {
    let pad: String = (0..40).map(|_| "  e();\n").collect();
    // Four statements: the run's end children are `Leaf`s (WP-185 FR2), the
    // two inside it a pruned block.
    let pre = format!(
        "void a(); void b(); void c(); void d(); void e(); void x();\nvoid f() {{\n  a();\n  b(); c(); c(); c();\n  d();\n{pad}}}\n"
    );
    let tpre = tree_of_fn(&pre, "f");
    let site = rel_range_of(&pre, &tpre, "b(); c(); c(); c();");
    let honest = copy_source_from_tree(&tpre, site).unwrap();
    let Hole::ListRun { path, start, end } = honest.hole.clone() else { panic!() };
    let sp = spine(&tpre, &[site]).unwrap();
    assert!(!sp.is_full_tree());
    let mut forged = Spine::decode(&sp.encode()).unwrap();
    let list_pre = node_at(&tpre.root, &path.0);
    let mpre: Vec<Sl2> = list_pre.children.iter().map(|c| Sl2::from_digest(&c.t_digest)).collect();
    let genuine = |lo: u32, hi: u32| sl2_prod(&mpre[lo as usize..hi as usize]);
    let g0 = sl2_prod(&mpre);
    let tx = tree_of_fn("void x();\nvoid f() { x(); x(); }\n", "f");
    let mx = Sl2::from_digest(&tx.root.children.last().unwrap().children[0].t_digest);
    let fake = mx.mul(&mx);

    let SpineBody::Pruned(root) = &mut forged.body else { unreachable!() };
    let list = spine_node_mut(root, &path.0).unwrap();
    let merkle = list.children.as_deref_mut().unwrap();
    let mut bl = Vec::new();
    merkle_blocks(merkle, 0, &mut bl);
    let rp = bl.iter().find(|b| b.2 && b.0 >= start && b.1 <= end).copied().expect("pruned run");
    let pp = bl.iter().find(|b| b.2 && b.1 <= start).copied().expect("pruned prefix");
    // total = A * pp * B * rp * C; with rp := fake, pp' keeps the product.
    let a_ = genuine(0, pp.0);
    let b_ = genuine(pp.1, rp.0);
    let c_ = genuine(rp.1, list_pre.children.len() as u32);
    let pp_new = sl2_inv(&a_).mul(&g0).mul(&sl2_inv(&c_)).mul(&sl2_inv(&fake)).mul(&sl2_inv(&b_));
    assert_eq!(a_.mul(&pp_new).mul(&b_).mul(&fake).mul(&c_), g0, "product preserved");
    assert!(set_pruned_sl2(merkle, 0, pp.0, pp_new));
    assert!(set_pruned_sl2(merkle, 0, rp.0, fake));

    let forged = Spine::decode(&forged.encode()).unwrap();
    assert_eq!(
        copy_source_from_spine(&forged, tpre.t_root, tpre.a_root, site),
        Err(TreeError::AuthRootMismatch)
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn wa1_adversarial_variants_rejected() {
    let pad: String = (0..40).map(|_| "  e();\n").collect();
    let pre = format!(
        "void a(); void b(); void c(); void d(); void e();\nvoid f() {{\n  a();\n  b(); c();\n  d();\n{pad}}}\n"
    );
    let tpre = tree_of_fn(&pre, "f");
    let site_run = rel_in_entity(&pre, &tpre, "b(); c();", 0);
    // The statement without its `;` (fix round 6: a statement's extent
    // ends at its last token Kiln records).
    let site_single = rel_in_entity(&pre, &tpre, "b()", 0);
    let k = Sl2::from_digest(&Digest([99; 32]));
    let k_inv = sl2_inv(&k);

    // Variant 1: rewrite 2 adjacent pruned blocks (`P0 * k`, `k^-1 * P1`),
    // preserving total SL_2 product identically.
    {
        let sp = spine(&tpre, &[site_run]).unwrap();
        let Hole::ListRun { path, .. } = locate_in_tree(&tpre, site_run).unwrap() else { panic!() };
        let list_pre = node_at(&tpre.root, &path.0);
        let mpre: Vec<Sl2> =
            list_pre.children.iter().map(|c| Sl2::from_digest(&c.t_digest)).collect();
        let genuine = |lo: u32, hi: u32| sl2_prod(&mpre[lo as usize..hi as usize]);

        let mut forged = Spine::decode(&sp.encode()).unwrap();
        let SpineBody::Pruned(root) = &mut forged.body else { unreachable!() };
        let merkle = spine_node_mut(root, &path.0).unwrap().children.as_deref_mut().unwrap();
        let mut bl = Vec::new();
        merkle_blocks(merkle, 0, &mut bl);
        let pruned: Vec<_> = bl.iter().filter(|b| b.2).copied().collect();
        assert!(pruned.len() >= 3, "need >= 3 pruned blocks: {pruned:?}");
        let adj = adjacent_pruned(&bl, 2);
        let (b0, b1) = (adj[0], adj[1]);
        assert_eq!(b0.1, b1.0, "adjacent pruned blocks");
        assert!(set_pruned_sl2(merkle, 0, b0.0, genuine(b0.0, b0.1).mul(&k)));
        assert!(set_pruned_sl2(merkle, 0, b1.0, k_inv.mul(&genuine(b1.0, b1.1))));
        let forged = Spine::decode(&forged.encode()).unwrap();
        assert_eq!(check(&forged, tpre.t_root, tpre.a_root), Err(TreeError::AuthRootMismatch));
    }

    // Variant 2: rewrite 3 pruned blocks (`P0 * k`, `k^-1 * P1 * k2`, `k2^-1 * P2`)
    // preserving the exact product across all 3 blocks.
    {
        let sp = spine(&tpre, &[site_run]).unwrap();
        let Hole::ListRun { path, .. } = locate_in_tree(&tpre, site_run).unwrap() else { panic!() };
        let list_pre = node_at(&tpre.root, &path.0);
        let mpre: Vec<Sl2> =
            list_pre.children.iter().map(|c| Sl2::from_digest(&c.t_digest)).collect();
        let genuine = |lo: u32, hi: u32| sl2_prod(&mpre[lo as usize..hi as usize]);
        let alt = Sl2::from_digest(&Digest([77; 32]));
        let alt_inv = sl2_inv(&alt);

        let mut forged = Spine::decode(&sp.encode()).unwrap();
        let SpineBody::Pruned(root) = &mut forged.body else { unreachable!() };
        let merkle = spine_node_mut(root, &path.0).unwrap().children.as_deref_mut().unwrap();
        let mut bl = Vec::new();
        merkle_blocks(merkle, 0, &mut bl);
        let adj = adjacent_pruned(&bl, 3);
        let (b0, b1, b2) = (adj[0], adj[1], adj[2]);
        assert_eq!(b0.1, b1.0);
        assert_eq!(b1.1, b2.0);
        assert!(set_pruned_sl2(merkle, 0, b0.0, genuine(b0.0, b0.1).mul(&k)));
        assert!(set_pruned_sl2(merkle, 0, b1.0, k_inv.mul(&genuine(b1.0, b1.1)).mul(&alt)));
        assert!(set_pruned_sl2(merkle, 0, b2.0, alt_inv.mul(&genuine(b2.0, b2.1))));
        let forged = Spine::decode(&forged.encode()).unwrap();
        assert_eq!(check(&forged, tpre.t_root, tpre.a_root), Err(TreeError::AuthRootMismatch));
    }

    // Variant 3: forgery spanning a single-node hole (`prefix` before `b();` and
    // `suffix` after `b();`, solving `P' * M_b * S' = P * M_b * S`).
    {
        let sp = spine(&tpre, &[site_single]).unwrap();
        assert!(!sp.is_full_tree());
        let Hole::Node { path } = locate_in_tree(&tpre, site_single).unwrap() else { panic!() };
        let list_path = &path.0[..path.0.len() - 1];
        let hole_idx = *path.0.last().unwrap();
        let list_pre = node_at(&tpre.root, list_path);
        let mpre: Vec<Sl2> =
            list_pre.children.iter().map(|c| Sl2::from_digest(&c.t_digest)).collect();
        let genuine = |lo: u32, hi: u32| sl2_prod(&mpre[lo as usize..hi as usize]);

        let mut forged = Spine::decode(&sp.encode()).unwrap();
        let SpineBody::Pruned(root) = &mut forged.body else { unreachable!() };
        let merkle = spine_node_mut(root, list_path).unwrap().children.as_deref_mut().unwrap();
        let mut bl = Vec::new();
        merkle_blocks(merkle, 0, &mut bl);
        let before = bl.iter().find(|b| b.2 && b.1 == hole_idx).copied().expect("pruned before");
        let after = bl.iter().find(|b| b.2 && b.0 == hole_idx + 1).copied().expect("pruned after");
        let mid_m = mpre[hole_idx as usize];
        // P' = P * k, S' = M_b^-1 * k^-1 * M_b * S => P' * M_b * S' = P * M_b * S!
        let p_new = genuine(before.0, before.1).mul(&k);
        let s_new = sl2_inv(&mid_m).mul(&k_inv).mul(&mid_m).mul(&genuine(after.0, after.1));
        assert!(set_pruned_sl2(merkle, 0, before.0, p_new));
        assert!(set_pruned_sl2(merkle, 0, after.0, s_new));
        let forged = Spine::decode(&forged.encode()).unwrap();
        assert_eq!(check(&forged, tpre.t_root, tpre.a_root), Err(TreeError::AuthRootMismatch));
        assert_eq!(
            holed_from_spine(&forged, tpre.t_root, tpre.a_root, &[site_single]),
            Err(TreeError::AuthRootMismatch)
        );
        // Variant 4: copy_source on a single node with the same forged spine!
        assert_eq!(
            copy_source_from_spine(&forged, tpre.t_root, tpre.a_root, site_single),
            Err(TreeError::AuthRootMismatch)
        );
    }

    // Variant 5: nested lists (inner `CompoundStmt` inside outer `CompoundStmt`).
    {
        let inner_pad: String = (0..30).map(|_| "    e();\n").collect();
        let outer_pad: String = (0..30).map(|_| "  e();\n").collect();
        let nested_src = format!(
            "void a(); void b(); void c(); void d(); void e();\nvoid f() {{\n  a();\n  {{\n    a();\n    b(); c();\n    d();\n{inner_pad}  }}\n{outer_pad}}}\n"
        );
        let tn = tree_of_fn(&nested_src, "f");
        let site = rel_range_of(&nested_src, &tn, "b(); c();");
        let Hole::ListRun { path, .. } = locate_in_tree(&tn, site).unwrap() else { panic!() };
        let sp = spine(&tn, &[site]).unwrap();
        assert!(!sp.is_full_tree());
        let list_pre = node_at(&tn.root, &path.0);
        let mpre: Vec<Sl2> =
            list_pre.children.iter().map(|c| Sl2::from_digest(&c.t_digest)).collect();
        let genuine = |lo: u32, hi: u32| sl2_prod(&mpre[lo as usize..hi as usize]);

        let mut forged = Spine::decode(&sp.encode()).unwrap();
        let SpineBody::Pruned(root) = &mut forged.body else { unreachable!() };
        let merkle = spine_node_mut(root, &path.0).unwrap().children.as_deref_mut().unwrap();
        let mut bl = Vec::new();
        merkle_blocks(merkle, 0, &mut bl);
        let pruned: Vec<_> = bl.iter().filter(|b| b.2).copied().collect();
        let adj = adjacent_pruned(&pruned, 2);
        let (b0, b1) = (adj[0], adj[1]);
        assert_eq!(b0.1, b1.0);
        assert!(set_pruned_sl2(merkle, 0, b0.0, genuine(b0.0, b0.1).mul(&k)));
        assert!(set_pruned_sl2(merkle, 0, b1.0, k_inv.mul(&genuine(b1.0, b1.1))));
        let forged = Spine::decode(&forged.encode()).unwrap();
        assert_eq!(check(&forged, tn.t_root, tn.a_root), Err(TreeError::AuthRootMismatch));
    }

    // Variant 6 (+ SF1): in-memory `FullTree` holding forged caches (`t_digest`,
    // `a_digest`, `bounds`, `any_unknown`).
    {
        let src = "void g(int);\nvoid f(int x) { g(x + 0); g(2); }\n";
        let t = tree_of_fn(src, "f");
        let site = rel_range_of(src, &t, "0");

        for mode in 0..4 {
            let mut root = t.root.clone();
            match mode {
                0 => root.children[0].t_digest = Digest([7; 32]),
                1 => root.children[0].a_digest = Digest([8; 32]),
                2 => root.children[0].bounds = Some((0, 100_000)),
                _ => root.children[0].any_unknown = !root.children[0].any_unknown,
            }
            let mem = Spine { places: vec![site], ident: t.ident, body: SpineBody::FullTree(root) };
            assert!(
                matches!(check(&mem, t.t_root, t.a_root), Err(TreeError::Malformed(_))),
                "forged FullTree cache mode {mode} must be rejected by check"
            );
            assert!(
                matches!(
                    holed_from_spine(&mem, t.t_root, t.a_root, &[site]),
                    Err(TreeError::Malformed(_))
                ),
                "forged FullTree cache mode {mode} must be rejected by holed_from_spine"
            );
            assert!(
                matches!(
                    copy_source_from_spine(&mem, t.t_root, t.a_root, site),
                    Err(TreeError::Malformed(_))
                ),
                "forged FullTree cache mode {mode} must be rejected by copy_source_from_spine"
            );
        }
    }
}

// ===========================================================================
// FR1 — WA2–WA5 & indeterminate tree refusal

#[test]
fn wa2_lambda_bodies_and_captures_in_tree_digest() {
    let pairs = [
        (
            "lambda body with capture",
            "int g(int);\nint f(int x) { g(1); return [&] { return x; }(); }\n",
            "int g(int);\nint f(int x) { g(1); return [&] { return x + 1; }(); }\n",
        ),
        (
            "lambda body no capture",
            "int g(int);\nint f() { g(1); return [] { return 1; }(); }\n",
            "int g(int);\nint f() { g(1); return [] { return 2; }(); }\n",
        ),
        (
            "generic lambda body",
            "int g(int);\nint f() { g(1); return [](auto v) { return v; }(1); }\n",
            "int g(int);\nint f() { g(1); return [](auto v) { return -v; }(1); }\n",
        ),
        (
            "lambda capture",
            "int g(int);\nint f(int a, int b) { g(1); return [a] { return 0; }(); }\n",
            "int g(int);\nint f(int a, int b) { g(1); return [b] { return 0; }(); }\n",
        ),
        (
            "lambda init-capture",
            "int g(int);\nint f() { g(1); return [k = 1] { return k; }(); }\n",
            "int g(int);\nint f() { g(1); return [k = 2] { return k; }(); }\n",
        ),
    ];
    for (label, a, b) in pairs {
        let ta = tree_of_fn(a, "f");
        let tb = tree_of_fn(b, "f");
        assert_eq!(ta.cause, None, "{label}: side A should be determinate");
        assert_eq!(tb.cause, None, "{label}: side B should be determinate");
        assert_ne!(ta.t_root, tb.t_root, "{label}: t_root must differ");
        let sa = rel_range_of(a, &ta, "g(1)");
        let sb = rel_range_of(b, &tb, "g(1)");
        assert_ne!(
            holed_at_places(&ta, &[sa]).unwrap(),
            holed_at_places(&tb, &[sb]).unwrap(),
            "{label}: holed digest at unrelated site g(1) must differ"
        );
    }
}

#[test]
fn wa3_concept_constraint_in_tree_digest() {
    let a = "template <class T> concept C = sizeof(T) == 4;\n";
    let b = "template <class T> concept C = sizeof(T) == 8;\n";
    let ta = tree_of_named_entity(a, "C");
    let tb = tree_of_named_entity(b, "C");
    assert_eq!(ta.cause, None);
    assert_eq!(tb.cause, None);
    assert_ne!(ta.t_root, tb.t_root, "concept constraint expressions must differ in t");
    assert_ne!(ta.a_root, tb.a_root);
    // Constraint expression itself is locatable as a child node.
    let ra = rel_range_of(a, &ta, "sizeof(T) == 4");
    let Hole::Node { path } = locate_in_tree(&ta, ra).unwrap() else {
        panic!("expected constraint expression node");
    };
    assert!(!path.0.is_empty(), "constraint must be a child of Concept, not root");
}

#[test]
fn wa4_local_class_names_in_predefined_and_source_loc() {
    let pairs = [
        (
            "__func__ in local ctor",
            "int g(int);\nconst char *f() { g(1); struct X { const char *n; X() : n(__func__) {} }; return X().n; }\n",
            "int g(int);\nconst char *f() { g(1); struct Y { const char *n; Y() : n(__func__) {} }; return Y().n; }\n",
        ),
        (
            "__PRETTY_FUNCTION__ in local method",
            "int g(int);\nconst char *f() { g(1); struct X { const char *m() { return __PRETTY_FUNCTION__; } }; return X().m(); }\n",
            "int g(int);\nconst char *f() { g(1); struct Y { const char *m() { return __PRETTY_FUNCTION__; } }; return Y().m(); }\n",
        ),
        (
            "__builtin_FUNCTION() in local method",
            "int g(int);\nconst char *f() { g(1); struct X { const char *m() { return __builtin_FUNCTION(); } }; return X().m(); }\n",
            "int g(int);\nconst char *f() { g(1); struct Y { const char *m() { return __builtin_FUNCTION(); } }; return Y().m(); }\n",
        ),
        (
            "nested local class __func__",
            "int g(int);\nconst char *f() { g(1); struct OuterA { struct Inner { const char *m() { return __func__; } }; }; return OuterA::Inner().m(); }\n",
            "int g(int);\nconst char *f() { g(1); struct OuterB { struct Inner { const char *m() { return __func__; } }; }; return OuterB::Inner().m(); }\n",
        ),
    ];
    for (label, a, b) in pairs {
        let ta = tree_of_fn(a, "f");
        let tb = tree_of_fn(b, "f");
        assert_eq!(ta.cause, None, "{label}");
        assert_eq!(tb.cause, None, "{label}");
        assert_ne!(ta.t_root, tb.t_root, "{label}: t_root must differ");
        let sa = rel_range_of(a, &ta, "g(1)");
        let sb = rel_range_of(b, &tb, "g(1)");
        assert_ne!(
            holed_at_places(&ta, &[sa]).unwrap(),
            holed_at_places(&tb, &[sb]).unwrap(),
            "{label}: holed digest at unrelated site must differ"
        );
    }
}

#[test]
fn wa5_block_scope_param_attr_and_default() {
    // Attribute on a parameter of a block-scope function declaration.
    let a = "void k(int *p);\nvoid g() { k(0); void k(int *p); }\n";
    let b = "void k(int *p);\nvoid g() { k(0); void k(int *p __attribute__((nonnull))); }\n";
    let ta = tree_of_fn(a, "g");
    let tb = tree_of_fn(b, "g");
    assert_eq!(ta.cause, None);
    assert_eq!(tb.cause, None);
    assert_ne!(ta.t_root, tb.t_root, "block-scope param attribute must change t");
    assert_ne!(
        holed_at_places(&ta, &[rel_range_of(a, &ta, "k(0)")]).unwrap(),
        holed_at_places(&tb, &[rel_range_of(b, &tb, "k(0)")]).unwrap()
    );

    // Default argument on a block-scope function declaration.
    let da = "void k(int);\nvoid g() { k(0); void k(int = 1); }\n";
    let db = "void k(int);\nvoid g() { k(0); void k(int = 2); }\n";
    let tda = tree_of_fn(da, "g");
    let tdb = tree_of_fn(db, "g");
    assert_ne!(tda.t_root, tdb.t_root, "block-scope param default must change t");
    assert_ne!(
        holed_at_places(&tda, &[rel_range_of(da, &tda, "k(0)")]).unwrap(),
        holed_at_places(&tdb, &[rel_range_of(db, &tdb, "k(0)")]).unwrap()
    );
}

#[test]
fn indeterminate_tree_refused_by_all_apis() {
    // A template constructor definition with mem-initializers produces
    // the tree's `PATTERN_MEM_INITS` (`cause.is_some()`; the flat walk
    // reads Kiln's record since WP-214, the tree does not yet).
    let src = "template <class T> struct S { int m; S() : m(1) {} };\n";
    let tree = parse_cpp(src, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_ctor(p.ast))));
    assert!(tree.cause.is_some(), "expected indeterminate cause on pattern ctor");
    assert!(tree.root.flags.indeterminate(), "root must carry INDETERMINATE flag");

    let r = ByteRange::new(0, 1);
    assert!(matches!(locate_in_tree(&tree, r), Err(TreeError::Indeterminate(_))));
    assert!(matches!(holed(&tree, &[]), Err(TreeError::Indeterminate(_))));
    assert!(matches!(holed_at_places(&tree, &[r]), Err(TreeError::Indeterminate(_))));
    assert!(matches!(spine(&tree, &[r]), Err(TreeError::Indeterminate(_))));
    assert!(matches!(copy_source_from_tree(&tree, r), Err(TreeError::Indeterminate(_))));

    // Even a manually crafted spine carrying `tree.root` MUST be refused by `check`!
    let manual =
        Spine { places: vec![], ident: tree.ident, body: SpineBody::FullTree(tree.root.clone()) };
    assert!(matches!(check(&manual, tree.t_root, tree.a_root), Err(TreeError::Indeterminate(_))));
    // And stripping the INDETERMINATE flag breaks `a_root`!
    let mut stripped_root = tree.root.clone();
    stripped_root.flags.0 &= !NodeFlags::INDETERMINATE;
    let stripped =
        Spine { places: vec![], ident: tree.ident, body: SpineBody::FullTree(stripped_root) };
    assert_eq!(check(&stripped, tree.t_root, tree.a_root), Err(TreeError::AuthRootMismatch));
}

// ===========================================================================
// FR1 — WA6: Narrow/missing extents never enlarge holes (+ Kiln K10 + variants)

#[test]
#[allow(clippy::too_many_lines)]
fn wa6_param_list_and_variants_never_swallow_body() {
    // Empty `ParamList`, `const`, after last param, plus all 5 required variants:
    // `noexcept`, trailing return, ctor init lists, attributes, `requires`.
    let cases = [
        (
            "empty param list",
            "int g(int);\nvoid f() { g(1); }\n",
            "int g(int);\nvoid f() { g(2); }\n",
            "()",
            1u32,
        ),
        (
            "const method empty param list",
            "int g(int);\nstruct S { void f() const { g(1); } };\n",
            "int g(int);\nstruct S { void f() const { g(2); } };\n",
            "()",
            1u32,
        ),
        (
            "after last parameter",
            "int g(int);\nvoid f(int x) { g(1); }\n",
            "int g(int);\nvoid f(int x) { g(2); }\n",
            "int x)",
            5u32,
        ),
        (
            "variant: noexcept",
            "int g(int);\nvoid f() noexcept { g(1); }\n",
            "int g(int);\nvoid f() noexcept { g(2); }\n",
            "()",
            1u32,
        ),
        (
            "variant: noexcept(true)",
            "int g(int);\nvoid f() noexcept(true) { g(1); }\n",
            "int g(int);\nvoid f() noexcept(true) { g(2); }\n",
            "()",
            1u32,
        ),
        (
            "variant: trailing return",
            "int g(int);\nauto f() -> int { return g(1); }\n",
            "int g(int);\nauto f() -> int { return g(2); }\n",
            "()",
            1u32,
        ),
        (
            "variant: attributes (leading + trailing)",
            "int g(int);\n[[nodiscard]] int f() [[gnu::cold]] { return g(1); }\n",
            "int g(int);\n[[nodiscard]] int f() [[gnu::cold]] { return g(2); }\n",
            "()",
            1u32,
        ),
        (
            "variant: requires clause",
            "int g(int);\ntemplate <class T> concept C = true;\ntemplate <class T> void f(T x) requires C<T> { g(1); }\n",
            "int g(int);\ntemplate <class T> concept C = true;\ntemplate <class T> void f(T x) requires C<T> { g(2); }\n",
            "T x)",
            3u32,
        ),
    ];

    for (label, a, b, needle, dx) in cases {
        let ta = tree_of_fn(a, "f");
        let tb = tree_of_fn(b, "f");
        let pa = ByteRange::new(rel_range_of(a, &ta, needle).offset + dx, 0);
        let pb = ByteRange::new(rel_range_of(b, &tb, needle).offset + dx, 0);

        // Since fix round 6 an insertion point in a parameter list is
        // refused (its parentheses are scanned, §15.5 rule (g)), so it
        // swallows nothing; through a spine built for the root as well.
        assert_eq!(locate_in_tree(&ta, pa), Err(TreeError::Unaligned), "{label}");
        assert_eq!(holed_at_places(&ta, &[pa]), Err(TreeError::Unaligned), "{label}");
        assert_eq!(holed_at_places(&tb, &[pb]), Err(TreeError::Unaligned), "{label}");
        assert_eq!(spine(&ta, &[pa]).map(|_| ()), Err(TreeError::Unaligned), "{label}");
        let root = ta.root.extent.unwrap().range();
        let sp = Spine::decode(&spine(&ta, &[root]).unwrap().encode()).unwrap();
        let via = holed_from_spine(&sp, ta.t_root, ta.a_root, &[pa]);
        assert!(via.is_err(), "{label}: through the spine: {via:?}");
    }

    // Variant: ctor init list — both `S(int v|)` and `m(v + 1)` keep the body outside the hole!
    let ctor_a = "void g(int);\nstruct S { int m; S(int v) : m(v + 1) { g(1); } };\n";
    let ctor_b = "void g(int);\nstruct S { int m; S(int v) : m(v + 1) { g(2); } };\n";
    let tca = parse_cpp(ctor_a, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_ctor(p.ast))));
    let tcb = parse_cpp(ctor_b, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_ctor(p.ast))));

    // 1. Insertion after parameter `int v|)` in constructor with ctor-init-list.
    let p_param_a = ByteRange::new(rel_range_of(ctor_a, &tca, "int v)").offset + 5, 0);
    let p_param_b = ByteRange::new(rel_range_of(ctor_b, &tcb, "int v)").offset + 5, 0);
    // Rule (g): the parameter list's `)` is scanned, so a gap at its end is refused.
    assert_eq!(locate_in_tree(&tca, p_param_a), Err(TreeError::Unaligned));
    assert_eq!(holed_at_places(&tca, &[p_param_a]), Err(TreeError::Unaligned));
    assert_eq!(holed_at_places(&tcb, &[p_param_b]), Err(TreeError::Unaligned));

    // 2. Editing `m(v + 1)` NEVER locates to the whole ctor. Its `)` is
    // found by a byte scan (Kiln records no Loc for it), so the
    // `CtorInit` node's extent is scan-derived and never a hole (rule
    // (g), fix round 6): refused. Its argument `v + 1` is a hole.
    let p_init_a = rel_range_of(ctor_a, &tca, "m(v + 1)");
    let p_init_b = rel_range_of(ctor_b, &tcb, "m(v + 1)");
    assert_eq!(locate_in_tree(&tca, p_init_a), Err(TreeError::Unaligned));
    assert_eq!(holed_at_places(&tcb, &[p_init_b]), Err(TreeError::Unaligned));
    let p_arg_a = rel_range_of(ctor_a, &tca, "v + 1");
    let p_arg_b = rel_range_of(ctor_b, &tcb, "v + 1");
    let Hole::Node { path: init_path } = locate_in_tree(&tca, p_arg_a).unwrap() else {
        panic!("expected the argument's Hole::Node");
    };
    assert!(!init_path.0.is_empty(), "v + 1 must not locate to ctor root");
    assert_ne!(
        holed_at_places(&tca, &[p_arg_a]).unwrap(),
        holed_at_places(&tcb, &[p_arg_b]).unwrap()
    );

    // Variant: editing the trailing `requires` constraint `C<T>` locates to the
    // constraint expression child, keeping the body outside the hole!
    let req_a = "int g(int);\ntemplate <class T> concept C = true;\ntemplate <class T> void f(T x) requires C<T> { g(1); }\n";
    let req_b = "int g(int);\ntemplate <class T> concept C = true;\ntemplate <class T> void f(T x) requires C<T> { g(2); }\n";
    let tra = tree_of_fn(req_a, "f");
    let trb = tree_of_fn(req_b, "f");
    let r_req_a = rel_range_of(req_a, &tra, "C<T>");
    let r_req_b = rel_range_of(req_b, &trb, "C<T>");
    let Hole::Node { path: req_path } = locate_in_tree(&tra, r_req_a).unwrap() else {
        panic!("expected requires Expr Hole::Node");
    };
    assert!(!req_path.0.is_empty(), "trailing requires must not locate to function root");
    assert_ne!(
        holed_at_places(&tra, &[r_req_a]).unwrap(),
        holed_at_places(&trb, &[r_req_b]).unwrap()
    );
}

#[test]
fn wa6_vardecl_k10_full_extent_and_fallback_unaligned() {
    let cases = [
        (
            "range-for VarDecl",
            "struct R { int* begin(); int* end(); };\nvoid g(int);\nvoid f(R v) { for (int e : v) g(e); }\n",
            "struct R { int* begin(); int* end(); };\nvoid g(int);\nvoid f(R v) { for (int e : v) g(e + 1); }\n",
            "int e",
        ),
        (
            "if-init VarDecl",
            "void g(int);\nvoid f(int k) { if (int q = k) g(q); }\n",
            "void g(int);\nvoid f(int k) { if (int q = k) g(q + 1); }\n",
            "int q = k",
        ),
        (
            "switch-init VarDecl",
            "void g(int);\nvoid f(int k) { switch (int q = k) { case 1: g(q); } }\n",
            "void g(int);\nvoid f(int k) { switch (int q = k) { case 1: g(q + 1); } }\n",
            "int q = k",
        ),
    ];

    for (label, a, b, needle) in cases {
        // With `decl_extents` ON (Kiln K10, production Slip): `Ast::decl_extent(d).full`
        // covers the decl-specifiers, so `locate` lands on the `VarDecl` directly
        // and the loop/if/switch body stays OUTSIDE the hole!
        let tree_before = tree_of_fn_with_tables(a, "f");
        let tree_after = tree_of_fn_with_tables(b, "f");
        let range_before = rel_range_of(a, &tree_before, needle);
        let range_after = rel_range_of(b, &tree_after, needle);
        let Hole::Node { path } = locate_in_tree(&tree_before, range_before).unwrap() else {
            panic!("{label} (K10 ON): expected VarDecl Hole::Node");
        };
        assert_eq!(
            node_at(&tree_before.root, &path.0).extent.unwrap().range(),
            range_before,
            "{label} (K10 ON): hole must be exact VarDecl, not enclosing statement"
        );
        assert_ne!(
            holed_at_places(&tree_before, &[range_before]).unwrap(),
            holed_at_places(&tree_after, &[range_after]).unwrap(),
            "{label} (K10 ON): body change outside VarDecl hole must differ"
        );

        // With `decl_extents` OFF the tree is refused (SF-C, WP-185 FR2):
        // `locate` fails closed, NEVER the enclosing `for`/`if`/`switch`.
        let ta_off = tree_of_fn_without_tables(a, "f");
        assert_eq!(
            locate_in_tree(&ta_off, range_before),
            Err(TreeError::Indeterminate(Cause::Unaccounted("tree/no-decl-extents"))),
            "{label} (K10 OFF): must refuse rather than swallowing body"
        );
    }
}

#[test]
fn wa6_rewritten_operator_k1_k8_never_enlarges_hole() {
    let pre = "struct R { int r; };\nstruct X { int i; };\nbool operator<(R, int);\nR operator<=>(X, X);\nbool f(X a, X b, X z) { return a < b; }\n";
    let post = "struct R { int r; };\nstruct X { int i; };\nbool operator<(R, int);\nR operator<=>(X, X);\nbool f(X a, X b, X z) { return z < a; }\n";
    let ta = tree_of_fn(pre, "f");
    let tb = tree_of_fn(post, "f");
    // The entity starts at `bool` (its declaration's full extent): the
    // `b` of `a < b` is the third `b` from there.
    let sa = rel_in_entity(pre, &ta, "b", 2);
    let sb = rel_in_entity(post, &tb, "a", 1);

    let Hole::Node { path: pa } = locate_in_tree(&ta, sa).unwrap() else {
        panic!("expected node hole for b");
    };
    assert_eq!(
        node_at(&ta.root, &pa.0).extent.unwrap().range(),
        sa,
        "rewritten `<` must descend to `b`, never stop at `a < b`"
    );
    assert_ne!(
        holed_at_places(&ta, &[sa]).unwrap(),
        holed_at_places(&tb, &[sb]).unwrap(),
        "a -> z outside the hole must differ"
    );
}

// ===========================================================================
// FR1 — WA7: 400k-level chain on a NORMAL thread (no inflated stack size!)

fn deep_pruned_chain_bytes(levels: usize) -> Vec<u8> {
    use slip_model::wire::Encoder;
    let mut e = Encoder::new();
    e.u8(SPINE_WIRE_VERSION).bool(false).u8(0); // version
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

fn deep_full_tree_chain_bytes(levels: usize) -> Vec<u8> {
    use slip_model::wire::Encoder;
    let mut e = Encoder::new();
    e.u8(SPINE_WIRE_VERSION).bool(false).u8(0); // version
    e.count(0); // places
    e.count(0); // types
    e.u8(1); // full tree
    for i in 0..levels {
        e.digest(&Digest([1; 32])).u8(0).bool(false);
        e.uv(u64::from(i + 1 != levels));
    }
    e.into_bytes()
}

#[test]
fn wa7_deep_400k_spine_normal_thread_no_overflow() {
    // Runs on the default normal test thread stack (NO `on_walk_stack`!).
    let levels = 400_000usize;
    assert!(levels > MAX_DECODE_DEPTH);

    // 1. Untrusted wire bytes: rejected cleanly at decode depth limit.
    let pruned_bytes = deep_pruned_chain_bytes(levels);
    assert!(matches!(Spine::decode(&pruned_bytes), Err(TreeError::Malformed(_))));

    let full_bytes = deep_full_tree_chain_bytes(levels);
    assert!(matches!(Spine::decode(&full_bytes), Err(TreeError::Malformed(_))));

    // 2. In-memory 400,000-level `SpineBody::Pruned` chain: check, locate,
    //    holed, copy_source, and iterative Drop all survive on a normal thread!
    let mut cur = SpineNode {
        shallow: Digest([1; 32]),
        flags: NodeFlags(0),
        extent: None,
        expr_info: None,
        child_count: 0,
        children: None,
    };
    for _ in 1..levels {
        cur = SpineNode {
            shallow: Digest([1; 32]),
            flags: NodeFlags(0),
            extent: None,
            expr_info: None,
            child_count: 1,
            children: Some(Box::new(SpineMerkle::Leaf(Box::new(cur)))),
        };
    }
    let sp = Spine { places: vec![], ident: ID0, body: SpineBody::Pruned(cur) };
    assert_eq!(check(&sp, Digest([0; 32]), Digest([0; 32])), Err(TreeError::TreeRootMismatch));
    assert_eq!(locate_in_spine(&sp, ByteRange::new(0, 1)), Err(TreeError::OutOfBounds));
    assert_eq!(
        holed_from_spine(&sp, Digest([0; 32]), Digest([0; 32]), &[ByteRange::new(0, 1)]),
        Err(TreeError::TreeRootMismatch)
    );
    assert_eq!(
        copy_source_from_spine(&sp, Digest([0; 32]), Digest([0; 32]), ByteRange::new(0, 1)),
        Err(TreeError::TreeRootMismatch)
    );
    drop(sp);

    // 3. In-memory 400,000-level `SpineBody::FullTree` chain: check, locate,
    //    and iterative Drop all survive on a normal thread!
    let mut tcur = TreeNode {
        shallow: Digest([1; 32]),
        flags: NodeFlags(0),
        extent: None,
        expr_info: None,
        children: vec![],
        t_digest: Digest([0; 32]),
        a_digest: Digest([0; 32]),
        bounds: None,
        any_unknown: false,
    };
    for _ in 1..levels {
        tcur = TreeNode {
            shallow: Digest([1; 32]),
            flags: NodeFlags(0),
            extent: None,
            expr_info: None,
            children: vec![tcur],
            t_digest: Digest([0; 32]),
            a_digest: Digest([0; 32]),
            bounds: None,
            any_unknown: false,
        };
    }
    let ft = Spine { places: vec![], ident: ID0, body: SpineBody::FullTree(tcur) };
    assert_eq!(check(&ft, Digest([0; 32]), Digest([0; 32])), Err(TreeError::TreeRootMismatch));
    assert_eq!(locate_in_spine(&ft, ByteRange::new(0, 1)), Err(TreeError::OutOfBounds));
    drop(ft);
}

// ===========================================================================
// FR1 — Reviewer Mutant Survivors (R1, R2, R3, R4, R9, R10) & SF2–SF6

#[test]
fn r1_r3_r4_sf2_pruned_metadata_and_expr_info_tampering_rejected() {
    let pad: String = (0..40).map(|_| "  g(1);\n").collect();
    let src = format!("void g(int);\nvoid f(int x) {{\n  g(x + 0);\n  g(2);\n{pad}}}\n");
    let t = tree_of_fn(&src, "f");
    let site = rel_range_of(&src, &t, "0");
    let sp = spine(&t, &[site]).unwrap();
    assert!(!sp.is_full_tree(), "need pruned spine with Branch/Pruned siblings");

    let Hole::Node { path } = locate_in_tree(&t, site).unwrap() else { panic!() };
    let body_path = &path.0[..1]; // CompoundStmt (list of 42 statements)

    // R1: shrink `bounds` of a `Pruned` sibling inside `CompoundStmt` (keeping
    // `CompoundStmt`'s own union bounds unchanged because `CompoundStmt.extent`
    // already covers the whole block) -> ONLY `a_merkle` catches it!
    {
        let mut bad = Spine::decode(&sp.encode()).unwrap();
        let SpineBody::Pruned(root) = &mut bad.body else { unreachable!() };
        let m = spine_node_mut(root, body_path).unwrap().children.as_deref_mut().unwrap();
        let SpineMerkle::Pruned { bounds, .. } = find_first_pruned_mut(m).unwrap() else {
            unreachable!()
        };
        let (lo, _) = bounds.expect("pruned sibling has bounds");
        *bounds = Some((lo, lo));
        assert_eq!(check(&bad, t.t_root, t.a_root), Err(TreeError::AuthRootMismatch));
    }

    // R3 + SF2: flip `any_unknown` on a `Pruned` sibling inside a `Branch`:
    //   - `locate_in_spine` MUST honour `any_unknown` and return `SpineTooShallow` (SF2),
    //   - `check` MUST reject with `AuthRootMismatch`,
    //   - and when a second sibling already has `any_unknown == true` at the
    //     root level (so root's combined `any_unknown` stays unchanged), ONLY
    //     `a_merkle` catches flipping the first sibling's `any_unknown` (kills R3
    //     in `tree_spine` as well as `--lib tree::`).
    {
        fn flip_last_false_pruned(m: &mut SpineMerkle) -> bool {
            match m {
                SpineMerkle::Pruned { any_unknown, .. } if !*any_unknown => {
                    *any_unknown = true;
                    true
                }
                SpineMerkle::Branch { left, right } => {
                    flip_last_false_pruned(right) || flip_last_false_pruned(left)
                }
                _ => false,
            }
        }
        let mut bad = Spine::decode(&sp.encode()).unwrap();
        let SpineBody::Pruned(root) = &mut bad.body else { unreachable!() };
        let m = spine_node_mut(root, body_path).unwrap().children.as_deref_mut().unwrap();
        let SpineMerkle::Pruned { any_unknown, .. } = find_first_pruned_mut(m).unwrap() else {
            unreachable!()
        };
        *any_unknown = true;
        assert_eq!(locate_in_spine(&bad, site), Err(TreeError::SpineTooShallow));
        assert_eq!(check(&bad, t.t_root, t.a_root), Err(TreeError::AuthRootMismatch));

        // Build a 40-child tree whose last child is written with `extent: None`
        // (`any_unknown = true`) and all others have known extents (`any_unknown = false`).
        // `spine` for child 0 expands child 39 to a `Leaf` (SF2) beside `Pruned`
        // sibling child 38 (`any_unknown = false`). Flipping child 38's `any_unknown`
        // to `true` leaves the enclosing branch's and root's `any_unknown` unchanged
        // (`true`), so ONLY `a_merkle` detects the forgery (kills R3 in `tree_spine`).
        let mut kids = Vec::with_capacity(40);
        for i in 0..40u32 {
            let ext = (i < 39).then_some(RelExtent {
                offset: i * 2,
                len: 1,
                macro_expanded: false,
                scanned: false,
            });
            kids.push(TreeNode {
                shallow: Digest([i as u8 + 1; 32]),
                flags: NodeFlags(NodeFlags::WRITTEN),
                extent: ext,
                expr_info: None,
                children: vec![],
                t_digest: Digest([0; 32]),
                a_digest: Digest([0; 32]),
                bounds: ext.map(RelExtent::bounds),
                any_unknown: ext.is_none(),
            });
        }
        let synth_ft = Spine {
            places: vec![],
            ident: ID0,
            body: SpineBody::FullTree(TreeNode {
                shallow: Digest([99; 32]),
                flags: NodeFlags(NodeFlags::WRITTEN),
                extent: Some(RelExtent {
                    offset: 0,
                    len: 100,
                    macro_expanded: false,
                    scanned: false,
                }),
                expr_info: None,
                children: kids,
                t_digest: Digest([0; 32]),
                a_digest: Digest([0; 32]),
                bounds: Some((0, 100)),
                any_unknown: true,
            }),
        };
        let genuine_ft = Spine::decode(&synth_ft.encode()).unwrap();
        let SpineBody::FullTree(gr) = genuine_ft.body else { unreachable!() };
        let synth_tree = EntityTree::new(gr, None, 0, (ID0, Digest([0; 32])), None);
        let (gt, ga) = (synth_tree.t_root, synth_tree.a_root);
        let mut forged_r3 = spine(&synth_tree, &[ByteRange::new(0, 1)]).unwrap();
        assert!(!forged_r3.is_full_tree(), "40-child synthetic spine must be Pruned");
        let SpineBody::Pruned(ref mut r3_root) = forged_r3.body else { unreachable!() };
        // Flip the sibling `Pruned` next to `Leaf(child 39)` (the rightmost `Pruned`
        // with `any_unknown == false`) so every ancestor's `any_unknown` stays `true`.
        assert!(flip_last_false_pruned(r3_root.children.as_deref_mut().unwrap()));
        assert_eq!(check(&forged_r3, gt, ga), Err(TreeError::AuthRootMismatch));
    }

    // R4: alter `expr_info` on the expanded expression node `0` -> AuthRootMismatch.
    {
        let mut bad = Spine::decode(&sp.encode()).unwrap();
        let SpineBody::Pruned(root) = &mut bad.body else { unreachable!() };
        let node = spine_node_mut(root, &path.0).unwrap();
        let info = node.expr_info.as_mut().expect("expression node has expr_info");
        info.ty.0[0] ^= 0x55;
        assert_eq!(check(&bad, t.t_root, t.a_root), Err(TreeError::AuthRootMismatch));
    }
}

#[test]
fn r9_expr_hole_distinguishes_value_category() {
    let ty = Digest([42; 32]);
    let lv = expr_hole_digest(ExprHoleInfo { ty, value_category: ValueCategoryTag::LValue });
    let xv = expr_hole_digest(ExprHoleInfo { ty, value_category: ValueCategoryTag::XValue });
    let pv = expr_hole_digest(ExprHoleInfo { ty, value_category: ValueCategoryTag::PrValue });
    assert_ne!(lv, xv);
    assert_ne!(lv, pv);
    assert_ne!(xv, pv);

    // End-to-end C++: `int&` lvalue vs `int&&` xvalue (neither has L2R cast!).
    let lvalue_src = "void take(const int&);\nvoid f(int x) { take(x); }\n";
    let xvalue_src = "void take(const int&);\nvoid f(int x) { take(static_cast<int&&>(x)); }\n";
    let lvalue_tree = tree_of_fn(lvalue_src, "f");
    let xvalue_tree = tree_of_fn(xvalue_src, "f");
    let lvalue_holed =
        holed_at_places(&lvalue_tree, &[rel_range_of_nth(lvalue_src, &lvalue_tree, "x", 1)])
            .unwrap();
    let xvalue_holed = holed_at_places(
        &xvalue_tree,
        &[rel_range_of(xvalue_src, &xvalue_tree, "static_cast<int&&>(x)")],
    )
    .unwrap();
    assert_ne!(lvalue_holed, xvalue_holed, "lvalue hole and xvalue hole of same type must differ");
}

#[test]
fn r10_rule_a_implicit_node_never_returned_as_hole() {
    // Written root `[0, 10)` with an IMPLICIT child `[2, 8)` whose own written
    // grandchild is `[2, 4)`: querying `[5, 7)` descends into the implicit child
    // (because its extent covers `[5, 7)`), finds no covering grandchild, and
    // MUST return `Err(TreeError::Unaligned)` by Tie Rule A — never `Ok(Hole::Node)`.
    let grandchild = TreeNode {
        shallow: Digest([3; 32]),
        flags: NodeFlags(NodeFlags::WRITTEN),
        extent: Some(RelExtent { offset: 2, len: 2, macro_expanded: false, scanned: false }),
        expr_info: None,
        children: vec![],
        t_digest: Digest([3; 32]),
        a_digest: Digest([3; 32]),
        bounds: Some((2, 4)),
        any_unknown: false,
    };
    let implicit_child = TreeNode {
        shallow: Digest([2; 32]),
        flags: NodeFlags(0), // IMPLICIT (`!written()`)
        extent: Some(RelExtent { offset: 2, len: 6, macro_expanded: false, scanned: false }),
        expr_info: None,
        children: vec![grandchild],
        t_digest: Digest([2; 32]),
        a_digest: Digest([2; 32]),
        bounds: Some((2, 8)),
        any_unknown: false,
    };
    let root = TreeNode {
        shallow: Digest([1; 32]),
        flags: NodeFlags(NodeFlags::WRITTEN),
        extent: Some(RelExtent { offset: 0, len: 10, macro_expanded: false, scanned: false }),
        expr_info: None,
        children: vec![implicit_child],
        t_digest: Digest([1; 32]),
        a_digest: Digest([1; 32]),
        bounds: Some((0, 10)),
        any_unknown: false,
    };
    let tree = EntityTree::new(root, None, 0, (ID0, Digest([0; 32])), None);
    assert_eq!(locate_in_tree(&tree, ByteRange::new(5, 2)), Err(TreeError::Unaligned));

    // Same check through `locate_in_spine` on a `SpineBody::Pruned`!
    let spine_root = SpineNode {
        shallow: Digest([1; 32]),
        flags: NodeFlags(NodeFlags::WRITTEN),
        extent: Some(RelExtent { offset: 0, len: 10, macro_expanded: false, scanned: false }),
        expr_info: None,
        child_count: 1,
        children: Some(Box::new(SpineMerkle::Leaf(Box::new(SpineNode {
            shallow: Digest([2; 32]),
            flags: NodeFlags(0), // IMPLICIT
            extent: Some(RelExtent { offset: 2, len: 6, macro_expanded: false, scanned: false }),
            expr_info: None,
            child_count: 0,
            children: None,
        })))),
    };
    let sp = Spine { places: vec![], ident: ID0, body: SpineBody::Pruned(spine_root) };
    assert_eq!(locate_in_spine(&sp, ByteRange::new(5, 2)), Err(TreeError::Unaligned));
}

#[test]
fn sf3_spine_places_bound_by_key_and_ignored_by_verify() {
    let pad: String = (0..40).map(|_| "  g(1);\n").collect();
    let src = format!("void g(int);\nvoid f(int x) {{\n  g(x + 0);\n{pad}}}\n");
    let t = tree_of_fn(&src, "f");
    let site = rel_range_of(&src, &t, "0");
    let sp = spine(&t, &[site]).unwrap();
    let honest = holed_at_places(&t, &[site]).unwrap();
    let honest_cs = copy_source_from_tree(&t, site).unwrap();

    let mut altered = sp.clone();
    altered.places = vec![ByteRange::new(0, 1)];
    assert_ne!(sp.key(t.t_root, t.a_root), altered.key(t.t_root, t.a_root));
    assert_eq!(check(&altered, t.t_root, t.a_root), Ok(()));
    assert_eq!(holed_from_spine(&altered, t.t_root, t.a_root, &[site]).unwrap(), honest);
    assert_eq!(copy_source_from_spine(&altered, t.t_root, t.a_root, site).unwrap(), honest_cs);
}

#[test]
fn sf4_l2r_absorbed_through_transparent_paren_chain() {
    for (a, b) in [
        ("int f(int x) { return (x) + 1; }\n", "int f(int x) { return (42) + 1; }\n"),
        ("int f(int x) { return ((x)) + 1; }\n", "int f(int x) { return ((42)) + 1; }\n"),
    ] {
        let ta = tree_of_fn(a, "f");
        let tb = tree_of_fn(b, "f");
        let sa = rel_range_of_nth(a, &ta, "x", 1);
        let sb = rel_range_of(b, &tb, "42");

        let ha = holed_at_places(&ta, &[sa]).unwrap();
        let hb = holed_at_places(&tb, &[sb]).unwrap();
        assert_eq!(ha, hb, "L2R must be absorbed through transparent paren chain on tree");

        let sp = Spine::decode(&spine(&ta, &[sa]).unwrap().encode()).unwrap();
        let hs = holed_from_spine(&sp, ta.t_root, ta.a_root, &[sa]).unwrap();
        assert_eq!(hs, hb, "L2R must be absorbed through transparent paren chain on spine");
    }
}

struct Sf5Rng(u64);

impl Sf5Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }
}

fn sf5_gen_expr(rng: &mut Sf5Rng, depth: u32) -> String {
    if depth == 0 {
        return ["x", "y", "1", "2", "*p", "a[1]"][rng.below(6) as usize].to_owned();
    }
    match rng.below(6) {
        0 => format!("{} + {}", sf5_gen_expr(rng, depth - 1), sf5_gen_expr(rng, depth - 1)),
        1 => format!("g({})", sf5_gen_expr(rng, depth - 1)),
        2 => format!("h({}, {})", sf5_gen_expr(rng, depth - 1), sf5_gen_expr(rng, depth - 1)),
        3 => format!("({})", sf5_gen_expr(rng, depth - 1)),
        4 => format!(
            "{} ? {} : {}",
            sf5_gen_expr(rng, depth - 1),
            sf5_gen_expr(rng, depth - 1),
            sf5_gen_expr(rng, depth - 1)
        ),
        _ => sf5_gen_expr(rng, 0),
    }
}

fn sf5_gen_stmt(rng: &mut Sf5Rng, depth: u32) -> String {
    match if depth == 0 { rng.below(3) } else { rng.below(6) } {
        0 => format!("x = {};", sf5_gen_expr(rng, 2)),
        1 => format!("g({});", sf5_gen_expr(rng, 2)),
        2 => format!("int v{} = {};", rng.below(1000), sf5_gen_expr(rng, 1)),
        3 => format!(
            "if ({}) {{ {} }} else {}",
            sf5_gen_expr(rng, 1),
            sf5_gen_stmt(rng, depth - 1),
            sf5_gen_stmt(rng, depth - 1)
        ),
        4 => format!(
            "while ({}) {{ {} {} }}",
            sf5_gen_expr(rng, 1),
            sf5_gen_stmt(rng, depth - 1),
            sf5_gen_stmt(rng, depth - 1)
        ),
        _ => format!("{{ {} {} }}", sf5_gen_stmt(rng, depth - 1), sf5_gen_stmt(rng, depth - 1)),
    }
}

fn sf5_collect_sites(node: &TreeNode, out: &mut Vec<ByteRange>) {
    if let Some(ext) = node.extent {
        out.push(ByteRange::new(ext.offset, ext.len));
        out.push(ByteRange::new(ext.offset, 0));
    }
    for child in &node.children {
        sf5_collect_sites(child, out);
    }
}

#[test]
fn sf5_zero_length_boundary_insertions_and_random_property_zero_disagreements() {
    // 1. Exhaustive zero-length insertions at EVERY byte offset of child boundaries.
    for src in [
        "int g(int);\nvoid f(int x) { g(1); g(2); g(3); g(4); g(5); }\n",
        "int g(int);\nint h(int, int);\nvoid f(int x) { x = h(1, 2) + g(x); }\n",
    ] {
        let tree = tree_of_fn(src, "f");
        let body = &src[tree.base_offset as usize..];
        for off in 0..body.len() as u32 {
            let place = ByteRange::new(off, 0);
            let direct = holed_at_places(&tree, &[place]);
            let sp = spine(&tree, &[place]);
            assert_eq!(
                direct.is_ok(),
                sp.is_ok(),
                "spine/direct ok mismatch at off {off}: direct={direct:?} spine={sp:?}"
            );
            if let (Ok(hd), Ok(built)) = (direct, sp) {
                let dec = Spine::decode(&built.encode()).unwrap();
                let via = holed_from_spine(&dec, tree.t_root, tree.a_root, &[place]);
                assert_eq!(via, Ok(hd), "disagreement at off {off}");
            }
        }
    }

    // 2. Random-entity property test (modeled on reviewer's 60-entity probe):
    //    ZERO mismatches AND ZERO ok/err disagreements!
    on_walk_stack(|| {
        let mut rng = Sf5Rng(0x9e37_79b9_7f4a_7c15);
        let (mut compared, mut mismatches, mut errs_differ) = (0usize, 0usize, 0usize);
        let mut located = 0usize;
        // 60 entities: §15.5 rules (b)–(d) (fix round 4) refuse more of the
        // random sites (an empty range at a node with children), so fewer
        // picks build a spine whose subsets are compared.
        for _ in 0..60 {
            let stmt_count = 1 + rng.below(30);
            let body: String = (0..stmt_count).map(|_| sf5_gen_stmt(&mut rng, 2) + "\n").collect();
            let src = format!(
                "int g(int);\nint h(int, int);\nvoid f(int x, int y, int *p, int *a) {{\n{body}}}\n"
            );
            let tree = tree_of_fn(&src, "f");
            let mut sites = Vec::new();
            sf5_collect_sites(&tree.root, &mut sites);
            for _ in 0..20 {
                let pick_count = 1 + rng.below(4) as usize;
                let mut pick: Vec<ByteRange> = (0..pick_count)
                    .map(|_| sites[rng.below(sites.len() as u64) as usize])
                    .collect();
                pick.sort();
                pick.dedup();
                let direct = holed_at_places(&tree, &pick);
                let sp = spine(&tree, &pick);
                let via = sp
                    .as_ref()
                    .map_err(|&e| e)
                    .and_then(|s| Spine::decode(&s.encode()))
                    .and_then(|s| holed_from_spine(&s, tree.t_root, tree.a_root, &pick));
                compared += 1;
                located += usize::from(direct.is_ok());
                match (&direct, &via) {
                    (Ok(lhs), Ok(rhs)) if lhs != rhs => mismatches += 1,
                    (Ok(_), Err(_)) | (Err(_), Ok(_)) => errs_differ += 1,
                    _ => {}
                }
                if let Ok(built) = sp {
                    for mask in 1u32..(1 << pick.len()) {
                        let sub: Vec<ByteRange> = pick
                            .iter()
                            .enumerate()
                            .filter(|(idx, _)| mask & (1 << idx) != 0)
                            .map(|(_, place)| *place)
                            .collect();
                        let direct_sub = holed_at_places(&tree, &sub);
                        let spine_sub = holed_from_spine(&built, tree.t_root, tree.a_root, &sub);
                        compared += 1;
                        if direct_sub.is_ok() && spine_sub.is_ok() && direct_sub != spine_sub {
                            mismatches += 1;
                        } else if direct_sub.is_ok() != spine_sub.is_ok() {
                            errs_differ += 1;
                        }
                    }
                }
            }
        }
        assert!(compared > 2_000, "compared {compared}");
        assert!(located > 200, "only {located} picks located");
        assert_eq!(mismatches, 0, "mismatches must be 0");
        assert_eq!(errs_differ, 0, "ok/err disagreements must be 0");
    });
}

#[test]
fn sf6_fallback_rule_is_exact() {
    use std::fmt::Write as _;
    // Verify across small, medium, and chain functions that `spine()` chooses
    // `FullTree` iff `full_encoded_len <= pruned_encoded_len`.
    let chain_500 = {
        let mut s = String::from("int f(int x) { return x");
        for _ in 0..500 {
            s.push_str(" + 1");
        }
        s.push_str("; }\n");
        s
    };
    let wide_40 = {
        let mut s = String::from("void g(int);\nvoid f() {\n");
        for i in 0..40 {
            let _ = writeln!(s, "  g({i});");
        }
        s.push_str("}\n");
        s
    };
    for (src, needle, nth) in [
        ("int f(int x) { return x + 1; }\n", "1", 0usize),
        (&chain_500, "x", 1),
        (&wide_40, "g(20)", 0),
    ] {
        let t = tree_of_fn(src, "f");
        let site = rel_range_of_nth(src, &t, needle, nth);
        let sp = spine(&t, &[site]).unwrap();
        let chosen_len = sp.encode().len();
        let full_len = Spine {
            places: sp.places.clone(),
            ident: t.ident,
            body: SpineBody::FullTree(t.root.clone()),
        }
        .encode()
        .len();
        assert!(
            chosen_len <= full_len,
            "chosen spine ({chosen_len} B) must never exceed FullTree ({full_len} B)"
        );
        if sp.is_full_tree() {
            assert_eq!(chosen_len, full_len);
        } else {
            assert!(chosen_len < full_len);
        }
    }
}

// ===========================================================================
// FR2 (WP-185 fix round 2).

/// Runs `f` on a thread with a stack of `bytes`.
fn on_stack<R: Send>(bytes: usize, f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(bytes)
            .spawn_scoped(scope, f)
            .expect("spawn test thread")
            .join()
            .expect("test thread panicked")
    })
}

/// Every `Pruned` block of a spine (whole children of a node or inside a
/// branch), in visit order, by mutable reference.
fn for_each_pruned(root: &mut SpineNode, f: &mut dyn FnMut(&mut SpineMerkle)) {
    let mut nodes: Vec<&mut SpineNode> = vec![root];
    while let Some(n) = nodes.pop() {
        let mut merkles: Vec<&mut SpineMerkle> = n.children.as_deref_mut().into_iter().collect();
        while let Some(m) = merkles.pop() {
            match m {
                SpineMerkle::Pruned { .. } => f(m),
                SpineMerkle::Branch { left, right } => {
                    merkles.push(right);
                    merkles.push(left);
                }
                SpineMerkle::Leaf(c) => nodes.push(c),
            }
        }
    }
}

/// A forgery of one `Pruned` block's bounds, `any_unknown` and count.
type PrunedEdit = dyn Fn(&mut Option<(u32, u32)>, &mut bool, &mut u32);

/// The spine with the `k`th `Pruned` block's metadata changed by `edit`,
/// or `None` past the last block or when the edit changes nothing.
fn forge_pruned(sp: &Spine, k: usize, edit: &PrunedEdit) -> Option<Spine> {
    let mut forged = sp.clone();
    let SpineBody::Pruned(root) = &mut forged.body else { return None };
    let mut i = 0usize;
    let mut changed = false;
    for_each_pruned(root, &mut |m| {
        if i == k
            && let SpineMerkle::Pruned { bounds, any_unknown, count, .. } = m
        {
            let before = (*bounds, *any_unknown, *count);
            edit(bounds, any_unknown, count);
            changed = before != (*bounds, *any_unknown, *count);
        }
        i += 1;
    });
    changed.then_some(forged)
}

/// The edits of the forgery sweep: each metadata field of a pruned block.
#[allow(clippy::type_complexity)]
fn pruned_edits() -> Vec<(&'static str, Box<PrunedEdit>)> {
    vec![
        (
            "bounds None",
            Box::new(|b: &mut Option<(u32, u32)>, _: &mut bool, _: &mut u32| *b = None),
        ),
        (
            "bounds lo+1",
            Box::new(|b, _, _| *b = b.filter(|&(l, h)| l < h).map(|(l, h)| (l + 1, h))),
        ),
        (
            "bounds hi-1",
            Box::new(|b, _, _| *b = b.filter(|&(l, h)| l < h).map(|(l, h)| (l, h - 1))),
        ),
        ("bounds hi+1", Box::new(|b, _, _| *b = b.map(|(l, h)| (l, h + 1)))),
        (
            "bounds lo-1",
            Box::new(|b, _, _| *b = b.filter(|&(l, _)| l > 0).map(|(l, h)| (l - 1, h))),
        ),
        ("bounds Some", Box::new(|b, _, _| *b = Some(b.unwrap_or((0, 1))))),
        ("any_unknown flip", Box::new(|_, u, _| *u = !*u)),
        ("count+1", Box::new(|_, _, c| *c += 1)),
    ]
}

/// MF1 repro 1: the root's children are one pruned block whose bounds are
/// set to `None`. `a(n)` commits the children's bounds, so it is refused.
#[test]
fn fr2_mf1_root_children_pruned_bounds_forgery_rejected() {
    let src = "int g(int);\nvoid f() { g(12); }\n";
    let t = tree_of_fn(src, "f");
    let lit = rel_range_of(src, &t, "12");
    let sp = Spine::decode(&spine(&t, &[]).unwrap().encode()).unwrap();
    let SpineBody::Pruned(root) = &sp.body else { panic!("expected a pruned spine") };
    let Some(SpineMerkle::Pruned { count, bounds, .. }) = root.children.as_deref() else {
        panic!("expected the root's children as one pruned block")
    };
    assert_eq!(*count, 2);
    assert!(bounds.is_some());
    let forged = forge_pruned(&sp, 0, &|b, _, _| *b = None).unwrap();
    let forged = Spine::decode(&forged.encode()).unwrap();
    assert_eq!(check(&forged, t.t_root, t.a_root), Err(TreeError::AuthRootMismatch));
    assert_eq!(
        holed_from_spine(&forged, t.t_root, t.a_root, &[lit]),
        Err(TreeError::AuthRootMismatch)
    );
    assert_eq!(
        copy_source_from_spine(&forged, t.t_root, t.a_root, lit).map(|_| ()),
        Err(TreeError::AuthRootMismatch)
    );
}

/// MF1 repro 2: `g2(12)` -> `g2(2, 3)` on a variadic callee. The argument
/// list's one child is pruned with bounds `(14, 16)`; forged to `(14, 15)` it
/// would make the site `12` a gap and match the post digest. Refused. Since
/// fix round 6 a gap in a call's arguments is refused outright (their
/// opening bracket is scanned, §15.5 rule (g)), so the forgery is tried on
/// a braced initialiser list (`{12}` -> `{2, 3}`), whose braces Kiln
/// records.
#[test]
fn fr2_mf1_arg_list_pruned_bounds_forgery_rejected() {
    let pre = "void g2(...);\nvoid f() { g2(12); }\n";
    let tp = tree_of_fn(pre, "f");
    let s_pre = rel_range_of(pre, &tp, "12");
    let gap = ByteRange::new(s_pre.end(), 0);
    assert_eq!(locate_in_tree(&tp, gap), Err(TreeError::Unaligned));
    assert_eq!(spine(&tp, &[gap]).map(|_| ()), Err(TreeError::Unaligned));
    let pad: String = (0..40).map(|_| "  g2(1);\n").collect();
    let pre = &format!("void g2(...);\nvoid f() {{ int a[] = {{12}};\n{pad}}}\n");
    let post = &format!("void g2(...);\nvoid f() {{ int a[] = {{2, 3}};\n{pad}}}\n");
    let tp = tree_of_fn(pre, "f");
    let tq = tree_of_fn(post, "f");
    let s_pre = rel_range_of(pre, &tp, "12");
    let s_post = rel_range_of(post, &tq, "2, 3");
    let h_post = holed_at_places(&tq, &[s_post]).unwrap();
    assert_ne!(holed_at_places(&tp, &[s_pre]).unwrap(), h_post);
    let gap = ByteRange::new(s_pre.end(), 0);
    let sp = Spine::decode(&spine(&tp, &[gap]).unwrap().encode()).unwrap();
    let mut forged = sp.clone();
    let SpineBody::Pruned(root) = &mut forged.body else { panic!("expected a pruned spine") };
    let mut done = 0;
    let mut nodes: Vec<&mut SpineNode> = vec![root];
    while let Some(n) = nodes.pop() {
        let is_args = n.flags.is_list();
        match n.children.as_deref_mut() {
            Some(SpineMerkle::Pruned { count: 1, bounds: Some(b), .. }) if is_args => {
                assert_eq!(*b, (s_pre.offset, s_pre.end()));
                b.1 = b.0 + 1;
                done += 1;
            }
            Some(SpineMerkle::Leaf(c)) => nodes.push(c),
            Some(SpineMerkle::Branch { left, right }) => {
                let mut ms: Vec<&mut SpineMerkle> = vec![left, right];
                while let Some(m) = ms.pop() {
                    match m {
                        SpineMerkle::Leaf(c) => nodes.push(c),
                        SpineMerkle::Branch { left, right } => {
                            ms.push(left);
                            ms.push(right);
                        }
                        SpineMerkle::Pruned { .. } => {}
                    }
                }
            }
            _ => {}
        }
    }
    assert_eq!(done, 1, "the initialiser list's children are one pruned block");
    let forged = Spine::decode(&forged.encode()).unwrap();
    assert_eq!(check(&forged, tp.t_root, tp.a_root), Err(TreeError::AuthRootMismatch));
    let got = holed_from_spine(&forged, tp.t_root, tp.a_root, &[s_pre]);
    assert_eq!(got, Err(TreeError::AuthRootMismatch));
}

/// MF1 sweep: every pruned block of every spine of a few entities (one
/// place each, and none), each metadata field forged: none is accepted.
#[test]
fn fr2_mf1_pruned_metadata_sweep_rejected() {
    let sources = [
        ("int g(int);\nvoid f() { g(12); }\n", "f"),
        ("void g2(...);\nvoid f() { g2(12); }\n", "f"),
        (
            "int g(int, int);\nint f(int x) { int y = x * 2; if (y) { g(x, y); } return g(y, 3); }\n",
            "f",
        ),
        ("int f(int a, int b) { for (int i = 0; i < a; ++i) b += i; return b; }\n", "f"),
    ];
    let edits = pruned_edits();
    let (mut tried, mut accepted) = (0usize, Vec::new());
    for (src, name) in sources {
        let t = tree_of_fn(src, name);
        let mut place_sets: Vec<Vec<ByteRange>> = vec![Vec::new()];
        place_sets.extend(collect_locatable_places(&t, 64).into_iter().map(|p| vec![p]));
        for places in place_sets {
            let sp = spine(&t, &places).unwrap();
            for k in 0.. {
                let mut any = false;
                for (what, edit) in &edits {
                    let mut probe = sp.clone();
                    let SpineBody::Pruned(root) = &mut probe.body else { break };
                    let mut n = 0;
                    for_each_pruned(root, &mut |_| n += 1);
                    if k >= n {
                        break;
                    }
                    any = true;
                    let Some(forged) = forge_pruned(&sp, k, edit.as_ref()) else { continue };
                    tried += 1;
                    let Ok(forged) = Spine::decode(&forged.encode()) else { continue };
                    if check(&forged, t.t_root, t.a_root).is_ok() {
                        accepted.push(format!("{src:?} places {places:?} block {k}: {what}"));
                    }
                }
                if !any {
                    break;
                }
            }
        }
    }
    eprintln!("MF1 sweep: {tried} forgeries, {} accepted", accepted.len());
    assert!(tried > 200, "sweep too small: {tried}");
    assert!(accepted.is_empty(), "accepted forgeries:\n{}", accepted.join("\n"));
}

fn vm_hwm_kb() -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .and_then(|r| r.trim().trim_end_matches("kB").trim().parse().ok())
        .unwrap_or(0)
}

/// A `FullTree` whose `k` heads each claim `MAX_DECODE_ITEMS` children.
fn child_count_bomb(k: usize) -> Vec<u8> {
    use slip_model::wire::Encoder;
    let mut e = Encoder::new();
    e.u8(SPINE_WIRE_VERSION).bool(false).u8(0).count(0).count(0).u8(1);
    for _ in 0..k {
        e.digest(&Digest([1; 32])).u8(0).bool(false).uv(slip_digest::tree::MAX_DECODE_ITEMS as u64);
    }
    e.into_bytes()
}

/// MF2: the reviewer's 41 B and 152 B child-count bombs (43 B and 154 B
/// since the version 4 header holds the tree's identity) are refused at the
/// first head, before anything proportional to the claim is allocated.
#[test]
fn fr2_mf2_child_count_bombs_refused_at_the_head() {
    for (k, len) in [(1usize, 43usize), (4, 154)] {
        let bytes = child_count_bomb(k);
        assert_eq!(bytes.len(), len);
        let h0 = vm_hwm_kb();
        let t0 = std::time::Instant::now();
        let r = Spine::decode(&bytes).map(|_| ());
        eprintln!("bomb of {len} B: {r:?} in {:?}; VmHWM {h0} -> {} kB", t0.elapsed(), vm_hwm_kb());
        assert_eq!(r, Err(TreeError::Malformed("child count exceeds the bytes left")));
    }
}

/// MF2: the places and types counts are bounded by the bytes left (2 B per
/// place, 32 B per type): at the bound the count is read; past it, refused.
#[test]
fn fr2_mf2_places_and_types_counts_bounded_by_the_bytes_left() {
    use slip_model::wire::Encoder;
    // version, places count, then `rest` bytes.
    let with_places = |n: usize, rest: usize| {
        let mut e = Encoder::new();
        e.u8(SPINE_WIRE_VERSION).bool(false).u8(0).count(n);
        for i in 0..rest {
            e.u8(u8::try_from(i % 100).unwrap());
        }
        e.into_bytes()
    };
    // (A count above the bytes left is refused by the wire `count` itself.)
    for rest in [1usize, 2, 10, 41] {
        let at = Spine::decode(&with_places(rest / 2, rest)).map(|_| ());
        assert_ne!(at, Err(TreeError::Malformed("too many places")), "{rest} bytes left");
        let past = Spine::decode(&with_places(rest / 2 + 1, rest)).map(|_| ());
        assert_eq!(past, Err(TreeError::Malformed("too many places")), "{rest} bytes left");
    }
    let with_types = |n: usize, rest: usize| {
        let mut e = Encoder::new();
        e.u8(SPINE_WIRE_VERSION).bool(false).u8(0).count(0).count(n);
        for i in 0..rest {
            e.u8(u8::try_from(i % 100).unwrap());
        }
        e.into_bytes()
    };
    for rest in [1usize, 31, 32, 100] {
        let at = Spine::decode(&with_types(rest / 32, rest)).map(|_| ());
        assert_ne!(at, Err(TreeError::Malformed("too many types")), "{rest} bytes left");
        let past = Spine::decode(&with_types(rest / 32 + 1, rest)).map(|_| ());
        assert_eq!(past, Err(TreeError::Malformed("too many types")), "{rest} bytes left");
    }
    // One byte per item passes the wire `count`; 2 B per place does not.
    let r = Spine::decode(&with_places(41, 41)).map(|_| ());
    assert_eq!(r, Err(TreeError::Malformed("too many places")));
}

/// A pruned chain of `levels` nodes (node `i` at decode depth `2 i`); the
/// last node ends in one pruned block when `pruned_end` (one level deeper).
fn pruned_chain_ending(levels: usize, pruned_end: bool) -> Vec<u8> {
    use slip_model::wire::Encoder;
    let mut e = Encoder::new();
    e.u8(SPINE_WIRE_VERSION).bool(false).u8(0).count(0).count(0).u8(0);
    for i in 0..levels {
        e.digest(&Digest([1; 32])).u8(0).bool(false);
        if i + 1 < levels {
            e.uv(1).u8(2); // a Leaf
        } else if pruned_end {
            e.uv(1).u8(0).uv(1).digest(&Digest([2; 32])).digest(&Digest([3; 32]));
            e.bool(false).bool(false);
        } else {
            e.uv(0);
        }
    }
    e.into_bytes()
}

/// O4: the decode depth bound is exact in both bodies: an item at depth
/// `MAX_DECODE_DEPTH` decodes, one at `MAX_DECODE_DEPTH + 1` does not.
#[test]
fn fr2_o4_decode_depth_bound_is_exact() {
    assert_eq!(MAX_DECODE_DEPTH, 65_536);
    let levels = MAX_DECODE_DEPTH / 2 + 1; // last node at depth 65,536
    assert!(Spine::decode(&pruned_chain_ending(levels, false)).is_ok());
    assert_eq!(
        Spine::decode(&pruned_chain_ending(levels, true)).map(|_| ()),
        Err(TreeError::Malformed("spine exceeds max depth"))
    );
    assert!(Spine::decode(&pruned_chain_ending(levels - 1, true)).is_ok());
    // FullTree: a child at depth d + 1; the root is at 0.
    assert!(Spine::decode(&deep_full_tree_chain_bytes(MAX_DECODE_DEPTH + 1)).is_ok());
    assert_eq!(
        Spine::decode(&deep_full_tree_chain_bytes(MAX_DECODE_DEPTH + 2)).map(|_| ()),
        Err(TreeError::Malformed("full tree exceeds max depth"))
    );
}

/// O3 and SF-D: an indeterminate tree (here: parsed without Kiln's
/// declaration extents) is refused by `holed_at_places` with no places, and a
/// hand-made full-tree spine of it is refused by `locate_in_spine`.
#[test]
fn fr2_o3_sf_d_indeterminate_refused_without_places_and_in_locate() {
    let src = "int g(int);\nint f(int x) { return g(x + 1); }\n";
    let t = tree_of_fn_without_tables(src, "f");
    let why = TreeError::Indeterminate(Cause::Unaccounted("tree/no-decl-extents"));
    assert_eq!(holed_at_places(&t, &[]), Err(why));
    assert_eq!(holed(&t, &[]), Err(why));
    let x = rel_range_of_nth(src, &t, "x", 1);
    assert_eq!(holed_at_places(&t, &[x]), Err(why));
    let manual =
        Spine { places: vec![], ident: t.ident, body: SpineBody::FullTree(t.root.clone()) };
    assert!(matches!(locate_in_spine(&manual, x), Err(TreeError::Indeterminate(_))));
    // Without the table the root's extent is the fallback, which the tree
    // does not hold (§15.5 rule a); its bounds still span the function.
    assert_eq!(t.root.extent, None);
    let (lo, hi) = t.root.bounds.unwrap();
    let root = ByteRange::new(lo, hi - lo);
    assert!(matches!(locate_in_spine(&manual, root), Err(TreeError::Indeterminate(_))));
    // The template constructor's cause (not the table) too.
    let src = "template <class T> struct S { int m; S() : m(1) {} };\n";
    let t = parse_cpp(src, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_ctor(p.ast))));
    assert!(t.cause.is_some());
    assert!(matches!(holed_at_places(&t, &[]), Err(TreeError::Indeterminate(_))));
    let manual =
        Spine { places: vec![], ident: t.ident, body: SpineBody::FullTree(t.root.clone()) };
    assert!(matches!(
        locate_in_spine(&manual, ByteRange::new(0, 1)),
        Err(TreeError::Indeterminate(_))
    ));
}

/// Every entity's tree in `src`, by name, with or without Kiln's tables.
fn entity_trees(src: &str, tables: bool) -> Vec<(String, EntityTree)> {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let g = |p: &Parsed<'_>| {
        assert_eq!(p.errors, 0, "parse errors:\n{}", p.diagnostics);
        with_ctx(p, |c| {
            let ents: Vec<DeclId> = c.entities();
            ents.into_iter()
                .map(|e| {
                    let name = match p.ast.names.view(p.ast.decls.get(e).name()) {
                        DeclNameView::Identifier(sym) => p.ast.symbols().as_str(sym).to_owned(),
                        _ => String::from("?"),
                    };
                    (name, c.entity_tree(e))
                })
                .collect()
        })
    };
    if tables {
        parse_with_tables(&snippet, &Extra::default(), g).expect("parses")
    } else {
        parse_with(&snippet, &Extra::default(), g).expect("parses")
    }
}

/// SF-C: `t` never depends on whether Kiln's declaration-extent table was
/// on. With it, trees are determinate; without it every tree is refused
/// (`tree/no-decl-extents`) and so is every use of it.
#[test]
fn fr2_sf_c_trees_without_decl_extents_are_refused() {
    let src = "namespace n { int v = 1; }\n\
               struct S { int m; int get() const { return m; } };\n\
               enum E { a, b };\n\
               [[nodiscard]] static inline int f(int x) { return x + 1; }\n\
               template <class T> T id(T t) { return t; }\n\
               using I = int;\n\
               int w = f(2);\n";
    let on = entity_trees(src, true);
    let off = entity_trees(src, false);
    assert_eq!(on.len(), off.len());
    let why = Cause::Unaccounted("tree/no-decl-extents");
    let mut determinate = 0;
    for ((name, a), (name_off, b)) in on.iter().zip(&off) {
        assert_eq!(name, name_off);
        assert!(b.cause.is_some() && b.root.flags.indeterminate(), "{name}");
        if a.cause.is_some() {
            continue;
        }
        assert_eq!(b.cause, Some(why), "{name}");
        determinate += 1;
        let p = a.root.extent.unwrap().range();
        assert!(locate_in_tree(a, p).is_ok(), "{name}");
        assert!(spine(a, &[p]).is_ok(), "{name}");
        let refused = TreeError::Indeterminate(why);
        assert_eq!(locate_in_tree(b, p), Err(refused), "{name}");
        assert_eq!(spine(b, &[p]).map(|_| ()), Err(refused), "{name}");
        assert_eq!(holed_at_places(b, &[p]), Err(refused), "{name}");
        assert_eq!(copy_source_from_tree(b, p).map(|_| ()), Err(refused), "{name}");
    }
    eprintln!(
        "SF-C: {} entities, {determinate} determinate, all refused without the table",
        on.len()
    );
    assert!(determinate >= 4, "only {determinate} determinate entities");
}

/// A `FullTree` chain of `levels` written nodes, each strictly inside its
/// parent (honest: decode recomputes every cache).
fn deep_honest_full_tree_bytes(levels: usize) -> Vec<u8> {
    use slip_model::wire::Encoder;
    let mut e = Encoder::new();
    e.u8(SPINE_WIRE_VERSION).bool(false).u8(0).count(0).count(0).u8(1);
    let width = u32::try_from(levels).unwrap() * 2 + 2;
    for i in 0..levels {
        let off = u32::try_from(i).unwrap();
        e.digest(&Digest([2; 32])).u8(NodeFlags::WRITTEN).bool(true);
        e.uv(u64::from(off)).uv(u64::from(width - 2 * off)).bool(false);
        e.uv(u64::from(i + 1 != levels));
    }
    e.into_bytes()
}

/// MF3: a 65,536-level honest `FullTree` on an 8 MiB thread: decode, check,
/// locate, holed, copy source, `spine()`, clone, eq, debug and drop.
#[test]
fn fr2_mf3_deep_honest_full_tree_on_8_mib() {
    on_stack(8 << 20, || {
        let levels = 65_536usize;
        let decoded = Spine::decode(&deep_honest_full_tree_bytes(levels)).unwrap();
        let SpineBody::FullTree(root) = &decoded.body else { unreachable!() };
        let (t, a) = (root.t_digest, auth_root(&decoded.ident, &root.a_digest));
        assert_eq!(check(&decoded, t, a), Ok(()));
        let inner = ByteRange::new(u32::try_from(levels - 1).unwrap(), 4);
        let hole = locate_in_spine(&decoded, inner).unwrap();
        assert!(matches!(&hole, Hole::Node { path } if path.0.len() == levels - 1));
        let h = holed_from_spine(&decoded, t, a, &[inner]).unwrap();
        assert!(copy_source_from_spine(&decoded, t, a, inner).is_ok());
        let tree = EntityTree::new(root.clone(), None, 0, (decoded.ident, Digest([0; 32])), None);
        assert_eq!(holed_at_places(&tree, &[inner]), Ok(h));
        let sp = spine(&tree, &[inner]).unwrap();
        assert!(sp.is_full_tree(), "a pruned chain is twice as deep");
        let d = Spine::decode(&sp.encode()).unwrap();
        assert_eq!(holed_from_spine(&d, t, a, &[inner]), Ok(h));
        let copy = decoded.clone();
        assert_eq!(copy, decoded);
        assert!(!format!("{copy:?}").is_empty());
        drop(copy);
        drop(d);
        drop(sp);
        drop(tree);
    });
}

/// MF3: a 200,000-long hole path through `holed` on a 2 MiB thread: the
/// hole trie is built and dropped without recursion.
#[test]
fn fr2_mf3_long_hole_path_on_2_mib() {
    let t = tree_of_fn("int f(int x) { return x; }\n", "f");
    on_stack(2 << 20, || {
        // (A path below a leaf is not refused by `holed`: the part of the
        // trie past the tree is not visited. What is tested is the stack.)
        let deep = Hole::Node { path: slip_digest::tree::NodePath(vec![0; 200_000]) };
        let _ = holed(&t, &[deep]);
        let both = [
            Hole::Node { path: slip_digest::tree::NodePath(vec![0; 200_000]) },
            Hole::Node { path: slip_digest::tree::NodePath(vec![0; 199_999]) },
        ];
        let _ = holed(&t, &both);
    });
}

/// MF3 and SF-A: a 50,000-term chain parsed on the walk stack, then
/// `spine()`, encode, decode, check and holed on an 8 MiB thread.
#[test]
fn fr2_mf3_fifty_thousand_term_chain_through_spine_on_8_mib() {
    let n = 50_000usize;
    let body: String = (0..n).map(|i| if i == 0 { "x" } else { " + x" }).collect();
    let src = format!("int f(int x) {{ return {body}; }}\n");
    let (t, site) = on_walk_stack(|| {
        let t = tree_of_fn(&src, "f");
        let site = rel_range_of_nth(&src, &t, "x", 1);
        (t, site)
    });
    on_stack(8 << 20, || {
        let direct = holed_at_places(&t, &[site]).unwrap();
        let sp = spine(&t, &[site]).unwrap();
        let d = Spine::decode(&sp.encode()).unwrap();
        assert_eq!(check(&d, t.t_root, t.a_root), Ok(()));
        assert_eq!(holed_from_spine(&d, t.t_root, t.a_root, &[site]), Ok(direct));
        assert_eq!(locate_in_spine(&d, site), locate_in_tree(&t, site));
        drop(d);
        drop(sp);
        drop(t);
    });
}

/// MF3: clone, eq, debug and drop of a 400,000-level pruned spine on a
/// 2 MiB thread.
#[test]
fn fr2_mf3_deep_spine_node_clone_eq_debug_on_2_mib() {
    on_stack(2 << 20, || {
        let leaf = || SpineNode {
            shallow: Digest([1; 32]),
            flags: NodeFlags(0),
            extent: None,
            expr_info: None,
            child_count: 0,
            children: None,
        };
        let mut cur = leaf();
        for _ in 1..400_000 {
            cur = SpineNode {
                child_count: 1,
                children: Some(Box::new(SpineMerkle::Leaf(Box::new(cur)))),
                ..leaf()
            };
        }
        let sp = Spine { places: vec![], ident: ID0, body: SpineBody::Pruned(cur) };
        let c = sp.clone();
        assert_eq!(c, sp);
        let mut other = sp.clone();
        let SpineBody::Pruned(root) = &mut other.body else { unreachable!() };
        let mut n: &mut SpineNode = root;
        while let Some(SpineMerkle::Leaf(next)) = n.children.as_deref_mut() {
            n = next;
        }
        n.shallow = Digest([9; 32]);
        assert_ne!(other, sp);
        assert!(!format!("{sp:?}").is_empty());
        drop(other);
        drop(c);
        drop(sp);
    });
}

/// MF3: the builder's nested task loops (here a `try` in a handler, 3,500
/// deep: past `STACK_SIZE` before FR2) are bounded: past 512 the tree is
/// indeterminate (`tree/nesting-limit`), not a stack overflow.
#[test]
fn fr2_mf3_builder_nesting_is_bounded() {
    let nested = |n: usize| {
        let mut body = String::new();
        for _ in 0..n {
            body.push_str("try { } catch (...) { ");
        }
        for _ in 0..n {
            body.push_str("} ");
        }
        format!("void f() {{ {body} }}\n")
    };
    on_walk_stack(|| {
        let t = tree_of_fn(&nested(400), "f");
        assert_eq!(t.cause, None);
        let t = tree_of_fn(&nested(3_500), "f");
        assert_eq!(t.cause, Some(Cause::Unaccounted("tree/nesting-limit")));
        assert!(t.root.flags.indeterminate());
    });
}

// --- WP-185 fix round 3: digest-kinds §4.4 "Spellings" rule 13 in the tree ---

/// The shapes of `differ/_/spelling-redecl-*` (rule 13, WP-122): side B
/// defines `B`. Each is `(shape, entity name, source)`.
const RULE13_SHAPES: &[(&str, &str, &str)] = &[
    (
        "noexcept",
        "g",
        "int f(int) noexcept(true);\n\
         #ifdef B\nlong f(long) noexcept(false);\n#endif\n\
         template<class T> void g(T t) noexcept(noexcept(f(t)));\n\
         #ifndef B\nlong f(long) noexcept(false);\n#endif\n\
         template<class T> void g(T t) noexcept(noexcept(f(t))) {}\n",
    ),
    (
        "return",
        "g",
        "int f(int);\n\
         #ifdef B\nlong f(long);\n#endif\n\
         template<class T> auto g(T t) -> decltype(f(t));\n\
         #ifndef B\nlong f(long);\n#endif\n\
         template<class T> auto g(T t) -> decltype(f(t)) { return f(t); }\n",
    ),
    (
        "requires",
        "S",
        "int f(int);\n\
         #ifdef B\nchar f(long);\n#endif\n\
         template<class T> requires (sizeof(f(T())) == 1) struct S;\n\
         #ifndef B\nchar f(long);\n#endif\n\
         template<class T> requires (sizeof(f(T())) == 1) struct S {};\n",
    ),
    (
        "trailing-requires",
        "g",
        "char f(int);\n\
         #ifdef B\nlong f(long);\n#endif\n\
         template<class T> void g(T t) requires (sizeof(f(t)) == 1);\n\
         #ifndef B\nlong f(long);\n#endif\n\
         template<class T> void g(T t) requires (sizeof(f(t)) == 1) {}\n",
    ),
    (
        "param-constraint",
        "g",
        "template<class T, class U> concept C = true;\n\
         char f(int);\n\
         #ifdef B\nlong f(long);\n#endif\n\
         template<class U, C<decltype(f(U()))> T> void g(U, T);\n\
         #ifndef B\nlong f(long);\n#endif\n\
         template<class U, C<decltype(f(U()))> T> void g(U, T) {}\n",
    ),
    (
        "param-spelling",
        "g",
        "template<int N> struct Bq {};\n\
         int f(int);\n\
         #ifdef B\nvoid f(long);\n#endif\n\
         template<class T> void g(T t, Bq<sizeof(sizeof(f(t)))> *);\n\
         template<class T> void g(T t, Bq<8> *) {}\n",
    ),
    (
        "member-noexcept",
        "m",
        "int f(int) noexcept(true);\n\
         #ifdef B\nlong f(long) noexcept(false);\n#endif\n\
         template<class T> struct S { void m(T t) noexcept(noexcept(f(t))); };\n\
         #ifndef B\nlong f(long) noexcept(false);\n#endif\n\
         template<class T> void S<T>::m(T t) noexcept(noexcept(f(t))) {}\n",
    ),
    (
        "empty-found",
        "g",
        "#ifdef B\nchar f(int);\n#endif\n\
         template<class T> auto g(T t) -> decltype(f(t));\n\
         #ifndef B\nchar f(int);\n#endif\n\
         template<class T> auto g(T t) -> decltype(f(t)) { return f(t); }\n",
    ),
];

/// The trees of entity `name` on side A (`src`) and side B (`B` defined).
fn rule13_sides(src: &str, name: &str) -> (EntityTree, EntityTree) {
    let b = format!("#define B\n{src}");
    (tree_of_named_entity(src, name), tree_of_named_entity(&b, name))
}

/// The paths of the nodes of `a` whose shallow digest differs from `b`'s at
/// the same position (the trees have the same shape where they are walked).
fn differing_shallow_paths(a: &TreeNode, b: &TreeNode) -> Vec<Vec<u32>> {
    let mut out = Vec::new();
    let mut stack: Vec<(&TreeNode, &TreeNode, Vec<u32>)> = vec![(a, b, Vec::new())];
    while let Some((x, y, path)) = stack.pop() {
        if x.t_digest == y.t_digest {
            continue;
        }
        if x.shallow != y.shallow {
            out.push(path.clone());
        }
        assert_eq!(x.children.len(), y.children.len(), "shape differs at {path:?}");
        for (i, (cx, cy)) in x.children.iter().zip(&y.children).enumerate() {
            let mut p = path.clone();
            p.push(i as u32);
            stack.push((cx, cy, p));
        }
    }
    out.sort();
    out
}

/// FR3 M1 (rule 13, one test per `differ/_/spelling-redecl-*` shape): a
/// forward or in-class declaration whose found sets differ from the
/// definition's changes `t_root`, and the one node that differs is the
/// declaration's signature node, the entity's root (the template's node
/// for a template; the out-of-line definition for a member), never a
/// child. Killed by removing the tree's `redecl_spellings` call.
#[test]
fn fr3_rule13_redeclaration_spellings_differ_at_the_signature_node() {
    on_walk_stack(|| {
        for &(shape, name, src) in RULE13_SHAPES {
            let (ta, tb) = rule13_sides(src, name);
            assert_eq!((ta.cause, tb.cause), (None, None), "{shape}");
            assert_ne!(ta.t_root, tb.t_root, "{shape}: rule 13 must change t_root");
            assert_eq!(
                differing_shallow_paths(&ta.root, &tb.root),
                vec![Vec::<u32>::new()],
                "{shape}: only the signature node (the root) differs"
            );
        }
    });
}

/// FR3 M1: a declaration node below the root carries its own `Redecl`
/// fact. Two block-scope declarations of `h` in a function template are
/// one entity's; on side A a block-scope `f(long)` between them makes the
/// second's found set differ from the first's, on side B a redeclaration
/// of `f(int)` keeps them equal. The first `h`'s own spellings are the
/// same on both sides, so its node differs by the fact alone, and the
/// function's root node does not. Killed by hashing the fact into the
/// entity root, or by dropping the tree's `redecl_spellings` call.
///
/// The parameter type is not dependent (`int (*)[8]`; the bound is only
/// instantiation-dependent), so the two block-scope declarations are one
/// function's, as clang links them. The shape before the merge of
/// `origin/main` at Kiln `fba458ceb` wrote `void h(decltype(f(t)))`: a
/// dependent type, which clang does not link at block scope, and which
/// Kiln no longer links at that pin either.
#[test]
fn fr3_rule13_nested_declaration_carries_its_own_fact() {
    on_walk_stack(|| {
        let src = "int f(int);\n\
                   template<class T> void outer(T t) {\n\
                   void h(int (*)[sizeof(sizeof(f(t)))]);\n\
                   #ifdef B\nint f(int);\n#else\nlong f(long);\n#endif\n\
                   void h(int (*)[sizeof(sizeof(f(t)))]);\n}\n";
        let (ta, tb) = rule13_sides(src, "outer");
        assert_eq!((ta.cause, tb.cause), (None, None));
        let paths = differing_shallow_paths(&ta.root, &tb.root);
        assert!(!paths.contains(&Vec::new()), "the root is unchanged: {paths:?}");
        // The first `h`'s declaration node: the deepest node whose extent
        // begins at its `void` and covers its declarator.
        let first_h = rel_range_of(src, &ta, "void h(int (*)[sizeof(sizeof(f(t)))])");
        let mut found: Option<Vec<u32>> = None;
        let mut stack: Vec<(&TreeNode, Vec<u32>)> = vec![(&ta.root, Vec::new())];
        while let Some((n, p)) = stack.pop() {
            if n.extent.is_some_and(|x| {
                let r = x.range();
                r.offset == first_h.offset && r.offset + r.len >= first_h.offset + first_h.len
            }) && found.as_ref().is_none_or(|f| f.len() < p.len())
            {
                found = Some(p.clone());
            }
            for (i, c) in n.children.iter().enumerate() {
                let mut q = p.clone();
                q.push(i as u32);
                stack.push((c, q));
            }
        }
        let path = found.expect("the first `h` has a node");
        assert!(node_at(&ta.root, &path).flags.written());
        let path = slip_digest::tree::NodePath(path);
        assert!(paths.contains(&path.0), "the first `h`'s node differs: {:?} in {paths:?}", path.0);
        assert!(
            !paths.iter().any(|p| p.len() > path.0.len() && p.starts_with(&path.0)),
            "by its own shallow digest alone: {paths:?}"
        );
    });
}

/// FR3 M1: a forward declaration whose spellings agree with the
/// definition's writes no entry: `t_root` equal
/// (`equal/_/spelling-redecl-identical`).
#[test]
fn fr3_rule13_agreeing_redeclaration_keeps_t_root() {
    on_walk_stack(|| {
        let src = "int f(int);\nlong f(long);\n\
                   #ifdef B\ntemplate<class T> auto g(T) -> decltype(f(T{}));\n#endif\n\
                   template<class T> auto g(T t) -> decltype(f(T{})) { return f(t); }\n";
        let (ta, tb) = rule13_sides(src, "g");
        assert_eq!((ta.cause, tb.cause), (None, None));
        assert_eq!(ta.t_root, tb.t_root);
    });
}

/// FR3 mutant 3 (`templated_at` dropped from rule 13): a non-templated
/// function's forward declaration naming an alias template whose aliased
/// type holds a found set (a due `Alias` entry) is not templated code, so
/// rule 13 writes nothing: `t_root` equal whichever way it is spelled.
#[test]
fn fr3_rule13_non_templated_redeclaration_writes_nothing() {
    on_walk_stack(|| {
        let src = "int f(int);\n\
                   template<class T> using A = decltype(f(T()));\n\
                   #ifdef B\nvoid g(A<int>);\n#else\nvoid g(int);\n#endif\n\
                   void g(int) {}\n";
        let (ta, tb) = rule13_sides(src, "g");
        assert_eq!((ta.cause, tb.cause), (None, None));
        assert_eq!(ta.t_root, tb.t_root);
    });
}

/// `(shape, entity name, source, the differing node's path, its text)`.
type Fr3bShape = (&'static str, &'static str, &'static str, &'static [u32], Option<&'static str>);

/// FR3 part b shapes: a declaration whose own type, exception
/// specification or trailing requires-clause holds a found set that the
/// two sides read differently (`long f(long)` before the template on side
/// B, after it on side A), each with the one node whose shallow digest
/// differs and, when it is not the declaration's, that node's text. An
/// exception specification's operand is walked in full into the
/// declaration's stream (`noexcept(noexcept(f(t)))`: the found set is
/// written in place, no fact); a type in it (`sizeof(decltype(f(t)))`) is
/// read by its profile, whose found set is a fact.
const FR3B_SHAPES: &[Fr3bShape] = &[
    (
        "member-return-type",
        "m",
        "int f(int);\n#ifdef B\nlong f(long);\n#endif\n\
         template<class T> struct S { auto m(T t) -> decltype(f(t)); };\n\
         #ifndef B\nlong f(long);\n#endif\n",
        &[],
        None,
    ),
    (
        "member-noexcept",
        "m",
        "int f(int);\n#ifdef B\nlong f(long);\n#endif\n\
         template<class T> struct S { void m(T t) noexcept(noexcept(f(t))); };\n\
         #ifndef B\nlong f(long);\n#endif\n",
        &[],
        None,
    ),
    (
        "template-return-type",
        "g",
        "int f(int);\n#ifdef B\nlong f(long);\n#endif\n\
         template<class T> auto g(T t) -> decltype(f(t));\n\
         #ifndef B\nlong f(long);\n#endif\n",
        &[1],
        None,
    ),
    (
        "template-noexcept",
        "g",
        "int f(int);\n#ifdef B\nlong f(long);\n#endif\n\
         template<class T> void g(T t) noexcept(noexcept(f(t)));\n\
         #ifndef B\nlong f(long);\n#endif\n",
        &[1],
        None,
    ),
    (
        "member-noexcept-type-operand",
        "m",
        "int f(int);\n#ifdef B\nlong f(long);\n#endif\n\
         template<class T> struct S { void m(T t) noexcept(sizeof(decltype(f(t))) > 0); };\n\
         #ifndef B\nlong f(long);\n#endif\n",
        &[],
        None,
    ),
    (
        "template-noexcept-type-operand",
        "g",
        "int f(int);\n#ifdef B\nlong f(long);\n#endif\n\
         template<class T> void g(T t) noexcept(sizeof(decltype(f(t))) > 0);\n\
         #ifndef B\nlong f(long);\n#endif\n",
        &[1],
        None,
    ),
    (
        "template-return-type-exception-specification",
        "g",
        "int f(int);\n#ifdef B\nlong f(long);\n#endif\n\
         template<class T> auto g(T t) -> void (*)() noexcept(noexcept(f(t)));\n\
         #ifndef B\nlong f(long);\n#endif\n",
        &[1],
        None,
    ),
    (
        "member-trailing-requires",
        "m",
        "int f(int);\n#ifdef B\nlong f(long);\n#endif\n\
         template<class T> struct S { void m(T t) requires (sizeof(f(T())) > 0); };\n\
         #ifndef B\nlong f(long);\n#endif\n",
        &[1, 0, 0, 0, 0, 0],
        Some("f"),
    ),
    (
        "template-trailing-requires",
        "g",
        "int f(int);\n#ifdef B\nlong f(long);\n#endif\n\
         template<class T> void g(T t) requires (sizeof(f(T())) > 0);\n\
         #ifndef B\nlong f(long);\n#endif\n",
        &[1, 1, 0, 0, 0, 0, 0],
        Some("f"),
    ),
];

/// FR3 part b (bug class: a fact of a node drained into an earlier child):
/// the found sets of a function's own type and exception specification
/// land in the function declaration's node (the root for a member, the
/// pattern `[1]` for a function template), not in its `ParamList`
/// (`[0]`, `[1, 0]`), which finishes first; a trailing requires-clause is
/// a child expression, and its found set lands in the node of the name it
/// was read for (`f`), by the source-token rule. Killed by letting the
/// return type's facts, or the exception specification's, drain into the
/// first node finished after them.
#[test]
fn fr3b_own_type_facts_land_in_the_declarations_node() {
    on_walk_stack(|| {
        let mut wrong = Vec::new();
        for &(shape, name, src, path, text) in FR3B_SHAPES {
            let (ta, tb) = rule13_sides(src, name);
            assert_eq!((ta.cause, tb.cause), (None, None), "{shape}");
            assert_ne!(ta.t_root, tb.t_root, "{shape}: the found set must change t_root");
            let got = differing_shallow_paths(&ta.root, &tb.root);
            if got != [path.to_vec()] {
                wrong.push(format!("{shape}: {got:?}, not [{path:?}]"));
                continue;
            }
            if let Some(want) = text {
                let b = format!("#define B\n{src}");
                let x = node_at(&tb.root, path).extent.expect("the node has an extent");
                let at = tb.base_offset as usize + x.offset as usize;
                assert_eq!(&b[at..at + x.len as usize], want, "{shape}");
            }
        }
        assert!(
            wrong.is_empty(),
            "only the node that read the fact differs:\n{}",
            wrong.join("\n")
        );
    });
}

// ===========================================================================
// Fix round 4 (re-check d): the TU refusals in trees (WA-d1, N-d1), `locate`
// fails closed (WA-d2, WA-d3, §15.5 rules a–d) and the encoding version
// (N-d4).

/// Every entity tree and definition tree of `src`, by identifier, with Kiln's
/// declaration extents; `errors` allows a TU with error diagnostics.
fn all_trees(src: &str, errors: bool) -> Vec<(String, EntityTree, Option<EntityTree>)> {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors > 0, errors, "parse errors:\n{}\nsource:\n{src}", p.diagnostics);
        with_ctx(p, |c| {
            let ents: Vec<DeclId> = c.entities();
            ents.into_iter()
                .map(|e| {
                    let name = match p.ast.names.view(p.ast.decls.get(e).name()) {
                        DeclNameView::Identifier(sym) => p.ast.symbols().as_str(sym).to_owned(),
                        _ => String::from("?"),
                    };
                    (name, c.entity_tree(e), c.definition_tree(e))
                })
                .collect()
        })
    })
    .expect("snippet parses")
}

/// The `nth` entity tree named `name` in `src` (no errors), or `None`.
fn nth_tree(src: &str, name: &str, nth: usize) -> Option<EntityTree> {
    all_trees(src, false).into_iter().filter(|(n, ..)| n == name).nth(nth).map(|(_, t, _)| t)
}

/// Asserts every tree of `src`, entity and definition, carries a cause whose
/// name ends with `suffix`; returns how many trees were checked.
fn assert_all_trees_refused(src: &str, errors: bool, suffix: &str) -> usize {
    let mut n = 0;
    for (name, t, d) in all_trees(src, errors) {
        for (what, tree) in [("entity", Some(t)), ("definition", d)] {
            let Some(tree) = tree else { continue };
            n += 1;
            let c = tree.cause.map(|c| c.to_string()).unwrap_or_default();
            assert!(
                c.ends_with(suffix),
                "{what} tree of `{name}` has cause `{c}`, expected `…{suffix}` in:\n{src}"
            );
            assert!(matches!(
                locate_in_tree(&tree, ByteRange::new(0, 1)),
                Err(TreeError::Indeterminate(_))
            ));
        }
    }
    n
}

/// WA-d1: where the flat walk refuses a whole TU, so does every tree of it,
/// entity and definition, by the same predicate, before any other cause.
/// At the Kiln pin `49015a109` (WP-218) the whole-TU refusals are
/// `walk::refuse_var_ctad_tu`'s (ledger rows 80 and 81): a reference to a
/// variable template specialization typed with the bare CTAD placeholder,
/// and a pattern's dependent CTAD in a new-expression recorded undeduced.
///
/// A TU that holds an address space (the former `K9_TU`; re-check d's
/// `zz_d4` shapes: the address space reaches `g1` by deduction, reaches a
/// body only through `sizeof(g1)`, or reaches nothing the entity names) is
/// no longer refused: Kiln fixed K9 (WP-3800) and WP-218 deleted
/// `walk::refuse_k9_tu` and the trees' `walk::k9_tu` with it (the WP-185
/// closing commit's merge of WP-218). Its trees are built and determinate.
///
/// A TU that holds an unqualified typeof of `_Atomic` (the former `K1_TU`)
/// is no longer refused: Kiln WP-3735 cured K1, so the flat walk dropped
/// `walk::refuse_k1_tu` and the trees dropped `walk::k1_tu` (as
/// `slip_cli`'s `wp106_fr4_k1_tu_owned_lists_are_complete_at_wp3735`
/// asserts for the owned lists). Its trees are built and determinate.
#[test]
fn fr4_wa_d1_a_refused_tu_refuses_every_tree_and_former_k1_and_k9_tus_do_not() {
    on_walk_stack(|| {
        let h2 = "template <class T> struct H2 { H2(T) {} };\n";
        // Kiln WP-3912 (`vt2<int>`) and WP-3880 (`new H2(t)`) at pin 7445c40de
        // fixed rows 80 & 81: both former whole-TU refusals are now built and
        // determinate, while an error TU still refuses every tree with `error`.
        let err_tu = format!(
            "{h2}template <class T> inline H2<T> vt2 = T{{}};\nauto *use = &vt2<int>;\n\
             int bad = undeclared_identifier;\nint h() {{ int x = 1; return x; }}\n"
        );
        assert!(assert_all_trees_refused(&err_tu, true, "error") >= 3, "{err_tu}");
        for fixed_ctad in [
            format!(
                "{h2}template <class T> inline H2 vt2 = T{{}};\nauto *use = &vt2<int>;\n\
                 int h() {{ int x = 1; return x; }}\n"
            ),
            format!(
                "{h2}template <class T> void mk(T t) {{ delete new H2(t); }}\n\
                 int h() {{ mk(1); return 0; }}\n"
            ),
        ] {
            let trees = all_trees(&fixed_ctad, false);
            assert!(trees.len() >= 3, "{fixed_ctad}");
            for (name, t, d) in &trees {
                let c = t.cause.map(|c| c.to_string()).unwrap_or_default();
                assert!(
                    c.is_empty() || c.ends_with("pattern-mem-initializers"),
                    "`{name}`: {c} in:\n{fixed_ctad}"
                );
                assert!(
                    d.as_ref().is_none_or(|d| d.cause.is_none()),
                    "definition of `{name}` in:\n{fixed_ctad}"
                );
            }
        }
        // Former K9 TUs: every tree built and determinate.
        let as1 = "#define AS1 __attribute__((address_space(1)))\nAS1 int g;\n";
        for body in [
            "auto g1 = g;\n",
            "AS1 int g1 = g;\n",
            "auto g1 = g;\nint use() { return sizeof(g1); }\n",
            "int use() { int x = 1; return x; }\n",
        ] {
            let src = format!("{as1}{body}");
            let trees = all_trees(&src, false);
            assert!(trees.len() >= 2, "{src}");
            for (name, t, d) in &trees {
                assert!(t.cause.is_none(), "`{name}`: {:?} in:\n{src}", t.cause);
                assert!(d.as_ref().is_none_or(|d| d.cause.is_none()), "`{name}` in:\n{src}");
            }
        }
        // Former K1 TUs: a definition tree (the variable template's
        // definition), and the owned-list test's shape. The typeof is named
        // through an alias: clang 19 does not take `__typeof_unqual__(…)`
        // as a template argument's type-id ("expected expression"; re-check
        // g, N-G1; Kiln WP-3934 is open on it), so the test pins only C++
        // clang 19 accepts.
        let mut defs = 0;
        for k1 in [
            "template <class X> constexpr int v = 0;\nconstexpr int k = v<_Atomic int>;\n\
             using U = __typeof_unqual__(_Atomic int);\nauto g() -> decltype(v<U>);\n",
            "#define W _BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int))\n\
             namespace shared { W v; void f(W) {} }\n",
        ] {
            let trees = all_trees(k1, false);
            let mut n = 0;
            for (name, t, d) in &trees {
                for (what, tree) in [("entity", Some(t)), ("definition", d.as_ref())] {
                    let Some(tree) = tree else { continue };
                    n += 1;
                    assert!(
                        tree.cause.is_none(),
                        "{what} tree of `{name}`: {:?} in:\n{k1}",
                        tree.cause
                    );
                }
            }
            assert!(n >= 2, "expected trees in the former K1 TU:\n{k1}");
            defs += trees.iter().filter(|(_, _, d)| d.is_some()).count();
        }
        assert!(defs > 0, "expected a definition tree in a former K1 TU");
    });
}

/// MF-G1 (re-check g of fix round 6): a TU the flat walk refuses whole
/// refuses every tree, entity and definition, by the TU's cause, with no
/// std header, and holds a definition tree (the variable template
/// specialization `vt2<int>`'s, an instantiation), which only the TU's
/// cause makes indeterminate: mutant DEFTU, which drops the TU cause from
/// the definition tree, fails here and not only in the corpus.
///
/// Re-check g's shape was a K6 TU (`P z = {1, 2};` with a conditionally
/// explicit constructor). At the Kiln pin `49015a109` Kiln fixed K6
/// (WP-3794) and WP-218 deleted `walk::refuse_k6_tu`, so that TU is no
/// longer refused and its trees are determinate (asserted below); the TU
/// refused here is ledger row 80's (`walk::refuse_var_ctad_tu`).
#[test]
fn mf_g1_a_refused_tu_refuses_every_definition_tree() {
    on_walk_stack(|| {
        // Kiln WP-3912 (pin 7445c40de) fixed row 80 (`vt2<int>`), so that TU is
        // now built and determinate (asserted below). Use an error TU that still
        // holds a definition tree (`vt2<int>`'s) so mutant DEFTU (dropping the
        // TU cause from definition trees) continues to be killed here.
        let err_src = "template <class T> struct H2 { H2(T) {} };\n\
                       template <class T> inline H2<T> vt2 = T{};\nauto *use = &vt2<int>;\n\
                       int bad = undeclared_identifier;\n\
                       int h() { int x = 1; return x; }\n";
        assert!(assert_all_trees_refused(err_src, true, "error") >= 3, "{err_src}");
        assert!(
            all_trees(err_src, true).iter().any(|(_, _, d)| d.is_some()),
            "a definition tree (`vt2<int>`'s):\n{err_src}"
        );
        // Former row 80 TU (fixed by Kiln WP-3912): built and determinate.
        let src = "template <class T> struct H2 { H2(T) {} };\n\
                   template <class T> inline H2 vt2 = T{};\nauto *use = &vt2<int>;\n\
                   int h() { int x = 1; return x; }\n";
        let mut row80_defs = 0;
        for (name, t, d) in all_trees(src, false) {
            let c = t.cause.map(|c| c.to_string()).unwrap_or_default();
            assert!(c.is_empty() || c.ends_with("pattern-mem-initializers"), "`{name}`: {c}");
            if let Some(d) = d {
                row80_defs += 1;
                assert!(d.cause.is_none(), "definition of `{name}`: {:?}", d.cause);
            }
        }
        assert!(row80_defs > 0, "expected a definition tree in:\n{src}");
        // The same specialization typed through its own type: no refusal,
        // and its definition tree is determinate.
        let plain = "template <class T> struct H2 { H2(T) {} };\n\
                     template <class T> inline H2<T> vt2 = T{};\nauto *use = &vt2<int>;\n\
                     int h() { int x = 1; return x; }\n";
        let mut defs = 0;
        for (name, t, d) in all_trees(plain, false) {
            // The pattern's constructors refuse by their own cause.
            let c = t.cause.map(|c| c.to_string()).unwrap_or_default();
            assert!(c.is_empty() || c.ends_with("pattern-mem-initializers"), "`{name}`: {c}");
            if let Some(d) = d {
                defs += 1;
                assert!(d.cause.is_none(), "definition of `{name}`: {:?}", d.cause);
            }
        }
        assert!(defs > 0, "expected a definition tree in:\n{plain}");
        // Re-check g's former K6 TU: built and determinate at the pin.
        let k6 = "template<class T> struct P { P(T, int) {} explicit(sizeof(T) > 8) P(T) {} };\n\
                  P z = {1, 2};\nint h() { int x = 1; return x; }\n";
        let mut k6_defs = 0;
        for (name, t, d) in all_trees(k6, false) {
            let c = t.cause.map(|c| c.to_string()).unwrap_or_default();
            assert!(c.is_empty() || c.ends_with("pattern-mem-initializers"), "`{name}`: {c}");
            if let Some(d) = d {
                k6_defs += 1;
                assert!(d.cause.is_none(), "definition of `{name}`: {:?}", d.cause);
            }
        }
        assert!(k6_defs > 0, "expected a definition tree in:\n{k6}");
    });
}

/// MF-G2 (re-check g's `zz_g5`): a dependent range-for's definition-context
/// operator candidates (`OperLookups::by_stmt`, Kiln WP-3706) are in the
/// tree as in the flat walk. Adding `operator!=(n::It, int)` before the
/// function template changes `f`'s tree, and both trees stay determinate;
/// an unrelated declaration in its place does not. Mutant MBYSTMT, which
/// drops the tree's `by_stmt` write, fails here and not only in the
/// corpus attribution test.
#[test]
fn mf_g2_range_for_definition_context_operators_are_in_the_tree() {
    on_walk_stack(|| {
        let head = "namespace n { struct It { int* p; }; struct R { It begin(); It end(); }; \
                    int operator*(It); void operator++(It&); }\n\
                    bool operator!=(n::It, n::It);\n";
        let f =
            "template<class T> int f(T t) { int s = 0; for (auto x : t) { s += x; } return s; }\n";
        let a = format!("{head}{f}");
        let b = format!("{head}bool operator!=(n::It, int);\n{f}");
        let c = format!("{head}void unrelated(n::It, int);\n{f}");
        let (ta, tb, tc) = (
            nth_tree(&a, "f", 0).unwrap(),
            nth_tree(&b, "f", 0).unwrap(),
            nth_tree(&c, "f", 0).unwrap(),
        );
        for t in [&ta, &tb, &tc] {
            assert!(t.cause.is_none(), "{:?}", t.cause);
        }
        assert_ne!(ta.t_root, tb.t_root, "a definition-context `operator!=` candidate added");
        assert_eq!(ta.t_root, tc.t_root, "an unrelated declaration added");
    });
}

/// N-d1: in an error TU (an unmarked invalid declaration, or an erroneous
/// expression) no tree is trusted: two entities that share a key
/// (`struct S { int x; int x; }`) have one flat `error` unit, and Kiln's
/// recovery may change what the rest of the TU means.
#[test]
fn fr4_n_d1_error_tu_refuses_every_tree() {
    on_walk_stack(|| {
        let invalid = "struct S { int x; int x; };\nint h() { return 1; }\n";
        assert!(assert_all_trees_refused(invalid, true, "error") >= 3);
        let expr = "int a;\nint v = a + undeclared;\nint h() { return a; }\n";
        assert!(assert_all_trees_refused(expr, true, "error") >= 3);
        // The same entities in a clean TU are determinate.
        for (name, t, _) in all_trees("struct S { int x; };\nint h() { return 1; }\n", false) {
            assert!(t.cause.is_none(), "`{name}`: {:?}", t.cause);
        }
    });
}

/// How `locate_in_tree(a, r)` treats an edit `r` of side A whose B differs
/// outside `r`.
#[derive(Debug, PartialEq, Eq)]
enum HoleVerdict {
    /// `locate` refused the range.
    Refused(TreeError),
    /// The holed digests differ: the change outside the hole stays visible.
    Differ,
    /// The trees were already equal and stay so.
    NoChange,
    /// The hole hides a change outside the edit (the bug class).
    WrongEqual,
}

fn hole_verdict(a: &EntityTree, b: &EntityTree, r: ByteRange) -> HoleVerdict {
    match locate_in_tree(a, r) {
        Err(e) => HoleVerdict::Refused(e),
        Ok(h) => {
            let ha = holed(a, std::slice::from_ref(&h));
            let hb = holed(b, std::slice::from_ref(&h));
            match (ha.is_ok() && ha == hb, a.t_root == b.t_root) {
                (false, _) => HoleVerdict::Differ,
                (true, true) => HoleVerdict::NoChange,
                (true, false) => HoleVerdict::WrongEqual,
            }
        }
    }
}

/// The spine path agrees with the tree (fix round 5, SF-E2): for a spine of
/// `a` built for `r` and for each of `others` (and for `r` with each), a
/// range `r` the tree refuses is refused through the spine too, and one it
/// locates is located to the same hole or refused (`SpineTooShallow`).
/// Returns the disagreements.
fn spine_disagreements(a: &EntityTree, r: ByteRange, others: &[ByteRange]) -> Vec<String> {
    let want = locate_in_tree(a, r);
    let mut sets: Vec<Vec<ByteRange>> = vec![vec![r]];
    for &p in others {
        sets.push(vec![p]);
        sets.push(vec![r, p]);
    }
    let mut out = Vec::new();
    for places in sets {
        let Ok(sp) = spine(a, &places) else { continue };
        let got = locate_in_spine(&sp, r);
        let holed = holed_from_spine(&sp, a.t_root, a.a_root, &[r]);
        let ok = match (&want, &got) {
            (Err(_), Ok(_)) => false,
            (Ok(w), Ok(g)) => w == g,
            (_, Err(_)) => true,
        };
        if !ok || (want.is_err() && holed.is_ok()) {
            out.push(format!("{r:?} spine for {places:?}: tree {want:?}, spine {got:?}/{holed:?}"));
        }
    }
    out
}

/// Spine to spine (fix round 5): the holed digests of `a`'s spine at `ra`
/// and `b`'s at `rb`, each spine built for `ra`/`rb` and for the `others`
/// too; `true` when some pair hides a difference of the trees (both holed
/// digests computed and equal while the roots differ).
fn spine_wrong_equal(
    a: &EntityTree,
    b: &EntityTree,
    ra: ByteRange,
    rb: ByteRange,
    others: &[(ByteRange, ByteRange)],
) -> bool {
    if a.t_root == b.t_root {
        return false;
    }
    let mut sets: Vec<(Vec<ByteRange>, Vec<ByteRange>)> = vec![(vec![ra], vec![rb])];
    for &(pa, pb) in others {
        sets.push((vec![ra, pa], vec![rb, pb]));
    }
    sets.into_iter().any(|(pa, pb)| {
        let (Ok(sa), Ok(sb)) = (spine(a, &pa), spine(b, &pb)) else { return false };
        let ha = holed_from_spine(&sa, a.t_root, a.a_root, &[ra]);
        let hb = holed_from_spine(&sb, b.t_root, b.a_root, &[rb]);
        ha.is_ok() && ha == hb
    })
}

const FR4_PRE: &str = "int g(int);\nint g2(int);\n";
const FR4_D7A: &str = "int f(int);\ntemplate<int> struct B { using type = int; };\n\
    template<int N> struct A { template<class U> auto g3(U u) -> typename B<N>::type { return f(u); } };\n\
    A<3> a3;\n";
const FR4_D7B: &str = "int f(int);\ntemplate<int> struct B { using type = int; };\n\
    template<> struct B<3> { using type = long; };\n\
    template<int N> struct A { template<class U> auto g3(U u) -> typename B<N>::type { return f(u); } };\n\
    A<3> a3;\n";

/// One class (ii) case: (name, entity, nth entity of that name, side A, side
/// B, the edit (`text|context`: the edit is `text`, found where `text` is
/// followed by `context`), whether `locate` must refuse it).
type LocateCase =
    (&'static str, &'static str, usize, &'static str, &'static str, &'static str, bool);

/// Bug class (ii), locate choosing a hole larger than the edit (WA-d2, WA-d3,
/// §15.5 rules a–d): side B differs from A outside the edited range, so a hole
/// over the edit must never make the two holed digests equal. Re-check d's
/// `zz_d6` (written types have no node: rule d) and `zz_d7` (the specialisation's
/// tree holds no body: rule b), and the variants of fix round 4: `noexcept`
/// operands, attribute arguments, `alignas`, requires-clauses, template-argument
/// lists, base-specifiers, lambda captures and designated initialisers.
#[test]
#[allow(clippy::too_many_lines)]
fn fr4_locate_never_hides_a_change_outside_the_edit() {
    let cases: &[LocateCase] = &[
        (
            "d6-trailing-return",
            "h",
            0,
            "auto h() -> int { return g(1); }\n",
            "auto h() -> int { return g(2); }\n",
            "int| {",
            true,
        ),
        (
            "d6-leading-return",
            "h",
            0,
            "int h() { return g(1); }\n",
            "int h() { return g(2); }\n",
            "int| h",
            true,
        ),
        (
            "d6-local-var-type",
            "h",
            0,
            "void h() { int x = g(1); (void)x; }\n",
            "void h() { int x = g(2); (void)x; }\n",
            "int| x",
            true,
        ),
        (
            "d6-param-type-default",
            "h",
            0,
            "void h(int x = g(1));\n",
            "void h(int x = g(2));\n",
            "int| x",
            true,
        ),
        ("d6-var-type-init", "v", 0, "int v = g(1);\n", "int v = g(2);\n", "int| v", true),
        (
            "d6-cast-type",
            "h",
            0,
            "long h() { return static_cast<long>(g(1)); }\n",
            "long h() { return static_cast<long>(g(2)); }\n",
            "long|>",
            true,
        ),
        ("d7-body-call", "g3", 1, FR4_D7A, FR4_D7B, "f(u)", true),
        ("d7-body", "g3", 1, FR4_D7A, FR4_D7B, "{ return f(u); }", true),
        ("d7-declarator", "g3", 1, FR4_D7A, FR4_D7B, "g3(U u)", true),
        ("d7-body-call-pattern", "g3", 0, FR4_D7A, FR4_D7B, "f(u)", false),
        ("root-leaf", "v", 0, "int v;\n", "long v;\n", "v|;", true),
        (
            "noexcept-operand",
            "h",
            0,
            "void h(int x = g(1)) noexcept(sizeof(int) > 2);\n",
            "void h(int x = g(2)) noexcept(sizeof(int) > 2);\n",
            "sizeof(int) > 2",
            false,
        ),
        (
            "noexcept-operand-type",
            "h",
            0,
            "void h(int x = g(1)) noexcept(sizeof(int) > 2);\n",
            "void h(int x = g(2)) noexcept(sizeof(int) > 2);\n",
            "int|)",
            false,
        ),
        (
            "noexcept-literal",
            "h",
            0,
            "void h(int x = g(1)) noexcept(sizeof(int) > 2);\n",
            "void h(int x = g(2)) noexcept(sizeof(int) > 2);\n",
            "2|)",
            false,
        ),
        (
            "noexcept-keyword",
            "h",
            0,
            "void h(int x = g(1)) noexcept(sizeof(int) > 2);\n",
            "void h(int x = g(2)) noexcept(sizeof(int) > 2);\n",
            "noexcept",
            false,
        ),
        (
            "noexcept-nested",
            "h",
            0,
            "void h(int x = 0) noexcept(noexcept(g(1)));\n",
            "void h(int x = 1) noexcept(noexcept(g(1)));\n",
            "g(1)",
            false,
        ),
        (
            "attr-arg",
            "h",
            0,
            "[[deprecated(\"x\")]] void h(int x = g(1));\n",
            "[[deprecated(\"x\")]] void h(int x = g(2));\n",
            "\"x\"",
            false,
        ),
        (
            "attr-whole",
            "h",
            0,
            "[[deprecated(\"x\")]] void h(int x = g(1));\n",
            "[[deprecated(\"x\")]] void h(int x = g(2));\n",
            "deprecated(\"x\")",
            false,
        ),
        (
            "gnu-aligned-arg",
            "v",
            0,
            "[[gnu::aligned(8)]] int v = g(1);\n",
            "[[gnu::aligned(8)]] int v = g(2);\n",
            "8",
            false,
        ),
        (
            "alignas-var",
            "v",
            0,
            "alignas(8) int v = g(1);\n",
            "alignas(8) int v = g(2);\n",
            "8",
            false,
        ),
        (
            "alignas-whole",
            "v",
            0,
            "alignas(8) int v = g(1);\n",
            "alignas(8) int v = g(2);\n",
            "alignas(8)",
            false,
        ),
        (
            "alignas-local",
            "h",
            0,
            "void h() { alignas(8) int x = g(1); (void)x; }\n",
            "void h() { alignas(8) int x = g(2); (void)x; }\n",
            "8",
            false,
        ),
        (
            "requires-leading-type",
            "h",
            0,
            "template<class T> requires (sizeof(T) > 1) void h(T t, int x = g(1));\n",
            "template<class T> requires (sizeof(T) > 1) void h(T t, int x = g(2));\n",
            "T|) > 1",
            false,
        ),
        (
            "requires-leading-expr",
            "h",
            0,
            "template<class T> requires (sizeof(T) > 1) void h(T t, int x = g(1));\n",
            "template<class T> requires (sizeof(T) > 1) void h(T t, int x = g(2));\n",
            "sizeof(T) > 1",
            false,
        ),
        (
            "requires-keyword",
            "h",
            0,
            "template<class T> requires (sizeof(T) > 1) void h(T t, int x = g(1));\n",
            "template<class T> requires (sizeof(T) > 1) void h(T t, int x = g(2));\n",
            "requires",
            false,
        ),
        (
            "requires-trailing",
            "h",
            0,
            "template<class T> void h(T t, int x = g(1)) requires (sizeof(T) > 1);\n",
            "template<class T> void h(T t, int x = g(2)) requires (sizeof(T) > 1);\n",
            "sizeof(T) > 1",
            false,
        ),
        (
            "requires-trailing-keyword",
            "h",
            0,
            "template<class T> void h(T t, int x = g(1)) requires (sizeof(T) > 1);\n",
            "template<class T> void h(T t, int x = g(2)) requires (sizeof(T) > 1);\n",
            "requires",
            false,
        ),
        (
            "targ-call",
            "h",
            0,
            "template<int N> int v(int);\nint h() { return v<1>(g(1)); }\n",
            "template<int N> int v(int);\nint h() { return v<1>(g(2)); }\n",
            "1|>",
            false,
        ),
        (
            "targ-list",
            "h",
            0,
            "template<int N> int v(int);\nint h() { return v<1>(g(1)); }\n",
            "template<int N> int v(int);\nint h() { return v<1>(g(2)); }\n",
            "<1>",
            false,
        ),
        (
            "targ-var-type",
            "s",
            0,
            "template<class T> struct S { S(int); };\nS<int> s = g(1);\n",
            "template<class T> struct S { S(int); };\nS<int> s = g(2);\n",
            "int|>",
            false,
        ),
        (
            "targ-local-type",
            "h",
            0,
            "template<class T> struct S { S(int); };\nvoid h() { S<int> s = g(1); (void)s; }\n",
            "template<class T> struct S { S(int); };\nvoid h() { S<int> s = g(2); (void)s; }\n",
            "int|>",
            false,
        ),
        (
            "base-spec",
            "D",
            0,
            "struct B {};\nstruct D : B { int m = g(1); };\n",
            "struct B {};\nstruct D : B { int m = g(2); };\n",
            "B| {",
            false,
        ),
        (
            "base-spec-local",
            "h",
            0,
            "struct B {};\nvoid h() { struct D : B { int m = g(1); }; }\n",
            "struct B {};\nvoid h() { struct D : B { int m = g(2); }; }\n",
            "B| {",
            false,
        ),
        (
            "base-access-local",
            "h",
            0,
            "struct B {};\nvoid h() { struct D : public B { int m = g(1); }; }\n",
            "struct B {};\nvoid h() { struct D : public B { int m = g(2); }; }\n",
            "public",
            false,
        ),
        (
            "lambda-capture",
            "h",
            0,
            "void h() { int y = 0; auto l = [y](int a) { return a + y + g(1); }; (void)l; }\n",
            "void h() { int y = 0; auto l = [y](int a) { return a + y + g(2); }; (void)l; }\n",
            "y|]",
            false,
        ),
        (
            "lambda-capture-list",
            "h",
            0,
            "void h() { int y = 0; auto l = [y](int a) { return a + y + g(1); }; (void)l; }\n",
            "void h() { int y = 0; auto l = [y](int a) { return a + y + g(2); }; (void)l; }\n",
            "[y]",
            false,
        ),
        (
            "lambda-init-capture",
            "h",
            0,
            "void h() { auto l = [z = 1](int a) { return a + z + g(1); }; (void)l; }\n",
            "void h() { auto l = [z = 1](int a) { return a + z + g(2); }; (void)l; }\n",
            "z = 1",
            false,
        ),
        (
            "lambda-param-type",
            "h",
            0,
            "void h() { auto l = [](int a) { return a + g(1); }; (void)l; }\n",
            "void h() { auto l = [](int a) { return a + g(2); }; (void)l; }\n",
            "int a",
            false,
        ),
        (
            "lambda-mutable",
            "h",
            0,
            "void h() { auto l = [](int a) mutable { return a + g(1); }; (void)l; }\n",
            "void h() { auto l = [](int a) mutable { return a + g(2); }; (void)l; }\n",
            "mutable",
            false,
        ),
        (
            "designator-name",
            "h",
            0,
            "struct P { int a; int b; };\nP h() { return P{.a = 1, .b = g(1)}; }\n",
            "struct P { int a; int b; };\nP h() { return P{.a = 1, .b = g(2)}; }\n",
            "a| =",
            false,
        ),
        (
            "designator-whole",
            "h",
            0,
            "struct P { int a; int b; };\nP h() { return P{.a = 1, .b = g(1)}; }\n",
            "struct P { int a; int b; };\nP h() { return P{.a = 1, .b = g(2)}; }\n",
            ".a = 1",
            false,
        ),
        (
            "designator-value",
            "h",
            0,
            "struct P { int a; int b; };\nP h() { return P{.a = 1, .b = g(1)}; }\n",
            "struct P { int a; int b; };\nP h() { return P{.a = 1, .b = g(2)}; }\n",
            "1|,",
            false,
        ),
        (
            "designator-change-inside",
            "h",
            0,
            "struct P { int a; int b; };\nP h() { return P{.a = g(1), .b = 2}; }\n",
            "struct P { int a; int b; };\nP h() { return P{.a = g(1), .b = 3}; }\n",
            ".a",
            false,
        ),
        (
            "def-class-root-body",
            "v",
            1,
            "template<class T> int v = sizeof(T) + g(1);\nint u = v<int>;\n",
            "template<class T> int v = sizeof(T) + g2(1);\nint u = v<int>;\n",
            "sizeof(T)",
            false,
        ),
        (
            "explicit-spec-body",
            "f2",
            1,
            "template<class T> int f2(T) { return 1; }\ntemplate<> int f2<int>(int) { return g(1) + 1; }\n",
            "template<class T> int f2(T) { return 1; }\ntemplate<> int f2<int>(int) { return g(1) + 2; }\n",
            "g(1)",
            false,
        ),
        (
            "new-type",
            "h",
            0,
            "void h() { delete new int(g(1)); }\n",
            "void h() { delete new int(g(2)); }\n",
            "int|(",
            false,
        ),
        (
            "sizeof-type",
            "h",
            0,
            "int h() { return sizeof(int) + g(1); }\n",
            "int h() { return sizeof(int) + g(2); }\n",
            "int|)",
            false,
        ),
        (
            "binop-op",
            "h",
            0,
            "int h() { return g2(1) + g(1); }\n",
            "int h() { return g2(1) + g(2); }\n",
            "+",
            false,
        ),
        (
            "member-name",
            "h",
            0,
            "struct Q { int m; };\nint h(Q q) { return q.m + g(1); }\n",
            "struct Q { int m; };\nint h(Q q) { return q.m + g(2); }\n",
            "m| +",
            false,
        ),
        (
            "qualified-name",
            "h",
            0,
            "namespace N { int k; }\nint h() { return N::k + g(1); }\n",
            "namespace N { int k; }\nint h() { return N::k + g(2); }\n",
            "N|::",
            false,
        ),
        (
            "return-keyword",
            "h",
            0,
            "int h() { return g(1); }\n",
            "int h() { return g(2); }\n",
            "return",
            false,
        ),
        (
            "if-keyword",
            "h",
            0,
            "void h(int c) { if (c) g(1); }\n",
            "void h(int c) { if (c) g(2); }\n",
            "if",
            false,
        ),
        (
            "var-name-local",
            "h",
            0,
            "void h() { int x = g(1); (void)x; }\n",
            "void h() { int x = g(2); (void)x; }\n",
            "x| =",
            false,
        ),
        (
            "param-name",
            "h",
            0,
            "void h(int x, int y = g(1));\n",
            "void h(int x, int y = g(2));\n",
            "x|,",
            false,
        ),
        // Rule (b) on records and enumerations: the members and enumerators
        // are not below the node, so a class template's pattern (not the
        // root, no children) and a local enumeration are `PARTIAL`.
        (
            "class-template-body",
            "A",
            0,
            "template<int N> struct A { int f() { return N + g(1); } };\n",
            "template<int N> class A { public: int f() { return N + g(1); } };\n",
            "g(1)",
            true,
        ),
        (
            "class-template-head",
            "A",
            0,
            "template<int N> struct A { int f() { return N + g(1); } };\n",
            "template<int N> struct A final { int f() { return N + g(1); } };\n",
            "A| {",
            true,
        ),
        (
            "local-enum-init",
            "h",
            0,
            "constexpr int k(int x) { return x; }\nvoid h() { enum E { a = k(1), b }; (void)a; }\n",
            "constexpr int k(int x) { return x; }\nvoid h() { enum E { a = k(1), b = 7 }; (void)a; }\n",
            "k(1)",
            true,
        ),
        (
            "local-enum-name",
            "h",
            0,
            "void h() { enum E { a, b }; (void)a; }\n",
            "void h() { enum E { a, b, c }; (void)a; }\n",
            "a|,",
            true,
        ),
        // Rule (d) at a childless node (fix round 4 part b): a declaration's
        // type, name, specifiers and attributes are facts of its node, not
        // children, so an edit of one part must not hole the whole node.
        (
            "leaf-local-var-type",
            "h",
            0,
            "void h() { int x; (void)x; }\n",
            "void h() { int x [[maybe_unused]]; (void)x; }\n",
            "int| x",
            true,
        ),
        (
            "leaf-local-class-field-name",
            "h",
            0,
            "void h() { struct D { int m; }; }\n",
            "void h() { struct D { long m; }; }\n",
            "m|;",
            true,
        ),
        (
            "leaf-pattern-local-type",
            "h",
            0,
            "template<class T> void h() { T x; }\n",
            "template<class T> void h() { static T x; }\n",
            "T| x",
            true,
        ),
        (
            "leaf-param-type",
            "h",
            0,
            "void h(int p) { (void)p; }\n",
            "void h(int p [[maybe_unused]]) { (void)p; }\n",
            "int| p",
            true,
        ),
        (
            "leaf-param-name",
            "h",
            0,
            "void h(int pp) { (void)pp; }\n",
            "void h(int pp [[maybe_unused]]) { (void)pp; }\n",
            "p|p)",
            true,
        ),
        (
            "leaf-param-of-declaration",
            "h",
            0,
            "void h(int p);\n",
            "void h(int p [[maybe_unused]]);\n",
            "int| p",
            true,
        ),
        // Rule (b) on a pattern extent: a field of a local class in an
        // instantiation carries its pattern's extent and is `PARTIAL`, so an
        // edit of its name does not hole the whole declaration.
        (
            "inst-local-class-field",
            "h",
            1,
            "template<class T> void h() { struct L { int m; }; }\ntemplate void h<int>();\n",
            "template<class T> void h() { struct L { long m; }; }\ntemplate void h<int>();\n",
            "m|;",
            true,
        ),
        // An instantiated local declaration has no table extent (no link to
        // its pattern), so neither it nor its `DeclStmt` has an extent (rule
        // a): an edit of its written type does not hole the statement (it
        // held the statement's first token only).
        (
            "inst-local-type",
            "h",
            1,
            "template<class T> void h() { T x; (void)x; }\ntemplate void h<int>();\n",
            "template<class T> void h() { static T x; (void)x; }\ntemplate void h<int>();\n",
            "T| x",
            false,
        ),
        (
            "inst-local-name",
            "h",
            1,
            "template<class T> void h() { T x; }\ntemplate void h<int>();\n",
            "template<class T> void h() { T y; }\ntemplate void h<int>();\n",
            "T| x",
            false,
        ),
        (
            "inst-local-static",
            "h",
            1,
            "template<class T> void h() { T x; }\ntemplate void h<int>();\n",
            "template<class T> void h() { static T x; }\ntemplate void h<int>();\n",
            "T| x",
            false,
        ),
        (
            "inst-local-volatile",
            "h",
            1,
            "template<class T> void h() { T x; }\ntemplate void h<int>();\n",
            "template<class T> void h() { volatile T x; }\ntemplate void h<int>();\n",
            "T| x",
            false,
        ),
    ];
    on_walk_stack(|| {
        let mut wrong = Vec::new();
        let mut checked = 0;
        for &(case, name, nth, a_body, b_body, edit, must_refuse) in cases {
            let a_src = format!("{FR4_PRE}{a_body}");
            let b_src = format!("{FR4_PRE}{b_body}");
            let a = nth_tree(&a_src, name, nth).unwrap_or_else(|| panic!("{case}: no `{name}`"));
            let b = nth_tree(&b_src, name, nth).unwrap_or_else(|| panic!("{case}: no `{name}`"));
            if a.cause.is_some() || b.cause.is_some() {
                assert!(!must_refuse, "{case}: indeterminate ({:?}, {:?})", a.cause, b.cause);
                continue;
            }
            let (text, search) = match edit.split_once('|') {
                Some((x, y)) => (x, format!("{x}{y}")),
                None => (edit, edit.to_owned()),
            };
            let base = a.base_offset as usize;
            let abs = a_src[base..]
                .find(search.as_str())
                .unwrap_or_else(|| panic!("{case}: edit `{edit}` not in the entity"));
            let r = ByteRange::new(abs as u32, text.len() as u32);
            let v = hole_verdict(&a, &b, r);
            checked += 1;
            if v == HoleVerdict::WrongEqual {
                wrong.push(format!("{case}: edit `{text}` {r:?} hides the change"));
            }
            // Through the spine (fix round 5): the same range in B, spine to
            // spine, with spines built for the root's extent too.
            let base_b = b.base_offset as usize;
            if let Some(abs_b) = b_src[base_b..].find(search.as_str()) {
                let rb = ByteRange::new(abs_b as u32, text.len() as u32);
                let roots: Vec<(ByteRange, ByteRange)> = a
                    .root
                    .extent
                    .zip(b.root.extent)
                    .map(|(x, y)| (x.range(), y.range()))
                    .into_iter()
                    .collect();
                if spine_wrong_equal(&a, &b, r, rb, &roots) {
                    wrong.push(format!("{case}: edit `{text}` {r:?} hides the change (spine)"));
                }
                let others: Vec<ByteRange> = roots.iter().map(|x| x.0).collect();
                wrong.extend(
                    spine_disagreements(&a, r, &others).into_iter().map(|d| format!("{case}: {d}")),
                );
            }
            if must_refuse {
                assert_eq!(v, HoleVerdict::Refused(TreeError::Unaligned), "{case}: `{text}`");
            }
        }
        assert!(checked > 40, "expected most cases determinate ({checked})");
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    });
}

/// Bug class (ii) at node boundaries: for every node of the tree of side A,
/// every range one byte off its extent (and the empty ranges at its ends), and
/// (fix round 5, WE-E1) every range over parts of two siblings (the first's
/// tail and the second's head, or more) that leaves the changed call
/// outside: no hole may hide the change, and the exact extents still locate
/// (the refusals are not everything). Each range also goes through the spine
/// path: the spine of A built for it and for other places locates as the
/// tree or refuses, and spine to spine (B's spine at the same range, shifted
/// past the change where the sides' lengths differ) never hides the change.
#[test]
#[allow(clippy::too_many_lines)]
fn fr4_locate_off_by_one_at_node_boundaries_never_hides_a_change() {
    // (case, entity, side A, side B, the changed text in A (its first
    // occurrence)).
    let sweeps: &[(&str, &str, &str, &str, &str)] = &[
        (
            "binop",
            "h",
            "int h() { return g2(1) + g(5); }\n",
            "int h() { return g2(1) + g(6); }\n",
            "g(5)",
        ),
        (
            "stmts",
            "h",
            "int h() { int a = g2(1); return a + g(5); }\n",
            "int h() { int a = g2(1); return a + g(6); }\n",
            "g(5)",
        ),
        ("params", "h", "void h(int x, int y = g(5));\n", "void h(int x, int y = g(6));\n", "g(5)"),
        (
            "call-args",
            "h",
            "int k(int, int);\nint h() { return k(g2(1), g(5)); }\n",
            "int k(int, int);\nint h() { return k(g2(1), g(6)); }\n",
            "g(5)",
        ),
        ("var", "v", "int v = g2(1) + g(5);\n", "int v = g2(1) + g(6);\n", "g(5)"),
        // Fix round 5 variants: the change first (runs after it), lengths
        // unequal, other list kinds, an instantiation's tree, a macro run.
        (
            "stmts-change-first",
            "h",
            "int h() { int a = g(5); int b = g2(1); return a + b; }\n",
            "int h() { int a = g(6); int b = g2(1); return a + b; }\n",
            "g(5)",
        ),
        (
            "stmts-unequal",
            "h",
            "int h() { int a = g2(1); int b = g2(2); return a + g(5); }\n",
            "int h() { int a = g2(1); int b = g2(2); return a + g(55); }\n",
            "g(5)",
        ),
        (
            "stmts-unequal-first",
            "h",
            "int h() { int a = g(5); int b = g2(1); return a + b; }\n",
            "int h() { int a = g(555); int b = g2(1); return a + b; }\n",
            "g(5)",
        ),
        (
            "init-list",
            "h",
            "struct P { int x, y, z; };\nP h() { return P{g2(1), g2(2), g(5)}; }\n",
            "struct P { int x, y, z; };\nP h() { return P{g2(1), g2(2), g(6)}; }\n",
            "g(5)",
        ),
        (
            // (A constructor's name is no identifier: `all_trees` calls it `?`.)
            "ctor-inits",
            "?",
            "struct S { int a, b, c; S() : a(g2(1)), b(g2(2)), c(g(5)) {} };\n",
            "struct S { int a, b, c; S() : a(g2(1)), b(g2(2)), c(g(6)) {} };\n",
            "g(5)",
        ),
        (
            "inst-stmts",
            "h",
            "template<class T> T h(T t) { T a = g2(1); T b = g2(2); return a + b + g(5); }\n\
             int u = h(1);\n",
            "template<class T> T h(T t) { T a = g2(1); T b = g2(2); return a + b + g(6); }\n\
             int u = h(1);\n",
            "g(5)",
        ),
        (
            "macro-run",
            "h",
            "#define TWO int a = g2(1); int b = g2(2);\nint h() { TWO return a + b + g(5); }\n",
            "#define TWO int a = g2(1); int b = g2(2);\nint h() { TWO return a + b + g(6); }\n",
            "g(5)",
        ),
    ];
    on_walk_stack(|| {
        let mut report = Vec::new();
        for &(case, name, a_body, b_body, change) in sweeps {
            let a_src = format!("{FR4_PRE}{a_body}");
            let b_src = format!("{FR4_PRE}{b_body}");
            // The first tree of the name (entity or definition, in order)
            // that differs between the sides.
            let trees = |src: &str| -> Vec<EntityTree> {
                all_trees(src, false)
                    .into_iter()
                    .filter(|(n, ..)| n == name)
                    .flat_map(|(_, t, d)| std::iter::once(t).chain(d))
                    .collect()
            };
            let (a, b) = trees(&a_src)
                .into_iter()
                .zip(trees(&b_src))
                .find(|(a, b)| a.t_root != b.t_root)
                .unwrap_or_else(|| panic!("{case}: no tree of `{name}` differs"));
            assert!(a.cause.is_none() && b.cause.is_none(), "{case}");
            assert_eq!(a.base_offset, b.base_offset, "{case}");
            let at = a_src.find(change).unwrap();
            let changed = (at - a.base_offset as usize) as u32;
            let change_end = changed + change.len() as u32;
            // B's length past the change.
            let delta = b_src.len() as i64 - a_src.len() as i64;
            let to_b = |x: u32| if x >= change_end { (i64::from(x) + delta) as u32 } else { x };
            let mut extents = Vec::new();
            let mut ranges = Vec::new();
            let mut stack: Vec<&TreeNode> = vec![&a.root];
            while let Some(n) = stack.pop() {
                stack.extend(n.children.iter());
                // Parts of two siblings: from inside one to inside a later
                // one (rule e).
                let kids: Vec<(u32, u32)> = n
                    .children
                    .iter()
                    .filter_map(|c| c.extent.filter(|x| x.len > 1).map(|x| (x.offset, x.end())))
                    .collect();
                for i in 0..kids.len() {
                    for j in i + 1..kids.len().min(i + 3) {
                        let ((l0, h0), (l1, h1)) = (kids[i], kids[j]);
                        ranges.extend([
                            (l0 + 1, h1),
                            (l0, h1 - 1),
                            (l0 + 1, h1 - 1),
                            (h0 - 1, l1 + 1),
                        ]);
                    }
                }
                let Some(x) = n.extent.filter(|x| x.len > 0) else { continue };
                let (lo, hi) = (x.offset, x.end());
                extents.push(x.range());
                ranges.extend([
                    (lo, hi),
                    (lo + 1, hi),
                    (lo, hi - 1),
                    (lo, lo),
                    (hi, hi),
                    (lo, hi + 1),
                ]);
                if lo > 0 {
                    ranges.extend([(lo - 1, hi), (lo - 1, lo - 1)]);
                }
            }
            ranges.sort_unstable();
            ranges.dedup();
            // Spines built for other places: the root and two located
            // extents away from the range.
            let located: Vec<ByteRange> =
                extents.iter().copied().filter(|&r| locate_in_tree(&a, r).is_ok()).collect();
            let picks: Vec<ByteRange> =
                [located.first(), located.get(located.len() / 2), located.last()]
                    .into_iter()
                    .flatten()
                    .copied()
                    .collect();
            let (mut tried, mut wrong, mut located_n, mut spine_n) = (0, Vec::new(), 0, 0);
            for (l, h) in ranges {
                // Only ranges that leave the change outside.
                if h < l || (l < change_end && changed < h.max(l + 1)) {
                    continue;
                }
                tried += 1;
                let r = ByteRange::new(l, h - l);
                match hole_verdict(&a, &b, r) {
                    HoleVerdict::WrongEqual => wrong.push(format!("[{l},{h})")),
                    HoleVerdict::Differ => located_n += 1,
                    _ => {}
                }
                let rb = ByteRange::new(to_b(l), to_b(h) - to_b(l));
                let others: Vec<(ByteRange, ByteRange)> = picks
                    .iter()
                    .filter(|p| p.end() <= changed || p.offset >= change_end)
                    .map(|&p| (p, ByteRange::new(to_b(p.offset), to_b(p.end()) - to_b(p.offset))))
                    .collect();
                if spine_wrong_equal(&a, &b, r, rb, &others) {
                    wrong.push(format!("[{l},{h}) (spine)"));
                }
                let d = spine_disagreements(&a, r, &picks);
                spine_n += 1;
                wrong.extend(d);
            }
            report
                .push(format!("{case}: {tried} ranges, {located_n} located, {spine_n} via spine"));
            assert!(tried > 15, "{case}: {tried} ranges");
            // (A parameter list's insertion points and its delimiters are
            // refused since fix round 6, §15.5 rule (g).)
            let min = if case == "params" { 2 } else { 5 };
            assert!(located_n > min, "{case}: only {located_n} of {tried} ranges located");
            assert!(wrong.is_empty(), "{case}: holes hide the change: {wrong:?}");
        }
        println!("{}", report.join("\n"));
    });
}

/// §15.5 rules b and c: a node whose tree omits a part of its source (an
/// instantiated member's absent body, a definition-class declaration whose
/// definition is not in this tree) is `PARTIAL`; a range strictly inside it is
/// `Unaligned`, its exact extent still locates; the root is a hole only for
/// a range equal to its extent.
#[test]
fn fr4_partial_and_root_holes_only_for_their_exact_extent() {
    on_walk_stack(|| {
        let src = format!("{FR4_PRE}{FR4_D7A}");
        let spec = nth_tree(&src, "g3", 1).unwrap();
        assert!(spec.cause.is_none());
        assert!(spec.root.flags.partial(), "the specialisation's tree holds no body");
        let root = spec.root.extent.unwrap().range();
        assert_eq!(
            locate_in_tree(&spec, root),
            Ok(Hole::Node { path: slip_digest::tree::NodePath(vec![]) })
        );
        let inner = ByteRange::new(root.offset + 1, root.len - 2);
        assert_eq!(locate_in_tree(&spec, inner), Err(TreeError::Unaligned));
        assert_eq!(
            locate_in_tree(&spec, ByteRange::new(root.offset + 1, 0)),
            Err(TreeError::Unaligned)
        );
        // The pattern's tree holds its body: not partial.
        let pattern = nth_tree(&src, "g3", 0).unwrap();
        assert!(!pattern.root.flags.partial());
        // A class template's pattern holds none of its members' source.
        let class = nth_tree(&src, "A", 0).unwrap();
        let pat = &class.root.children[1];
        assert!(pat.flags.partial() && pat.children.is_empty());
        let body = rel_range_of(&src, &class, "f(u)");
        assert_eq!(locate_in_tree(&class, body), Err(TreeError::Unaligned));

        // A leaf root (`int v;`): only its exact extent is the root.
        let leaf = nth_tree("int v;\n", "v", 0).unwrap();
        let ext = leaf.root.extent.unwrap().range();
        assert_eq!(
            locate_in_tree(&leaf, ext),
            Ok(Hole::Node { path: slip_digest::tree::NodePath(vec![]) })
        );
        let name = rel_range_of("int v;\n", &leaf, "v;");
        assert_eq!(
            locate_in_tree(&leaf, ByteRange::new(name.offset, 1)),
            Err(TreeError::Unaligned)
        );
    });
}

/// N-d4: the tree encoding carries a version. A spine of another version is
/// refused by name, not merely found unequal; the shallow domain names the
/// same version.
#[test]
fn fr4_n_d4_spine_of_another_version_refused_by_name() {
    on_walk_stack(|| {
        let src = "int g(int);\nint h() { return g(1) + 2; }\n";
        let tree = tree_of_fn(src, "h");
        let place = rel_range_of(src, &tree, "2");
        let sp = spine(&tree, &[place]).unwrap();
        let mut bytes = sp.encode();
        assert_eq!(bytes[0], SPINE_WIRE_VERSION);
        assert_eq!(Spine::decode(&bytes).unwrap(), sp);
        // N-F3 (fix round 6): every earlier version, 2 and 3 included.
        for v in [0u8, 1, 2, 3, 4, SPINE_WIRE_VERSION + 1, 0xFF] {
            bytes[0] = v;
            let e = Spine::decode(&bytes).unwrap_err();
            assert_eq!(e, TreeError::Version(v));
            assert!(e.to_string().contains(&format!("version {v}")), "{e}");
        }
    });
}

/// Every entity of `src` (no parse errors) with its trees and the flat sides
/// the verdict reads for them: (name, entity tree, definition tree, the
/// entity's flat side, the definition's flat side).
type FlatTrees = Vec<(String, EntityTree, Option<EntityTree>, FlatSide, Option<FlatSide>)>;

fn flat_trees(src: &str) -> FlatTrees {
    flat_trees_of(&[("main.cpp", src)], "main.cpp", &[])
}

/// [`flat_trees`] of the translation unit whose main file is `main` among
/// `files`, with the command-line macros `defines` (`Extra::defines`).
fn flat_trees_of(files: &[(&str, &str)], main: &str, defines: &[&str]) -> FlatTrees {
    let snippet = Snippet { files, main, include: &[""], std: "c++20" };
    let extra = Extra { defines, ..Extra::default() };
    parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "parse errors:\n{}\nfiles:\n{files:?}", p.diagnostics);
        let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let rules = RuleTable::empty();
        let options = Options {
            rules: &rules,
            read_only: slip_digest::ReadOnly::NO_FILE,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: false,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
        };
        let (flat, _) = FlatUnits::walk(&input, &options);
        with_ctx(p, |c| {
            let ents: Vec<DeclId> = c.entities();
            ents.into_iter()
                .map(|e| {
                    let name = match p.ast.names.view(p.ast.decls.get(e).name()) {
                        DeclNameView::Identifier(sym) => p.ast.symbols().as_str(sym).to_owned(),
                        _ => String::from("?"),
                    };
                    let key = c.entity_key(e).expect("entity has a key");
                    let t = c.entity_tree(e);
                    let d = c.definition_tree(e);
                    let fd = d.as_ref().map(|_| flat.definition(key).expect("definition unit"));
                    (name, t, d, flat.entity(key), fd)
                })
                .collect()
        })
    })
    .expect("snippet parses")
}

/// The verdict of one entity tree against another with the sites `a.2`
/// and `b.2` (relative), through the public entry point, the definition
/// compared flat.
fn tree_verdict(
    a: (&EntityTree, &FlatSide, &[ByteRange]),
    b: (&EntityTree, &FlatSide, &[ByteRange]),
) -> Verdict {
    edit_verdict(
        &Side { image: Image::Tree(a.0), places: a.2, flat: a.1, definition: None },
        &Side { image: Image::Tree(b.0), places: b.2, flat: b.1, definition: None },
    )
}

/// The verdict of one entity against another with definition sides: the
/// definition trees `da.0` and `db.0` with the sites `da.1` and `db.1`, and
/// the entity's flat sides' definitions.
fn def_verdict(
    a: (&EntityTree, &FlatSide, &[ByteRange]),
    b: (&EntityTree, &FlatSide, &[ByteRange]),
    da: (&EntityTree, &[ByteRange]),
    db: (&EntityTree, &[ByteRange]),
) -> Verdict {
    let (fa, fb) = (a.1.definition().expect("definition"), b.1.definition().expect("definition"));
    let sda = Side { image: Image::Tree(da.0), places: da.1, flat: fa, definition: None };
    let sdb = Side { image: Image::Tree(db.0), places: db.1, flat: fb, definition: None };
    edit_verdict(
        &Side { image: Image::Tree(a.0), places: a.2, flat: a.1, definition: Some(&sda) },
        &Side { image: Image::Tree(b.0), places: b.2, flat: b.1, definition: Some(&sdb) },
    )
}

/// WE-E2 (fix round 5, ruling (a)): the holed tree digest hashes a written
/// type by its canonical form, so a name in an unevaluated operand of a
/// written type (`decltype(make(1))`, `W<sizeof(make(1))>`) that resolves
/// to another entity after the edit leaves the tree equal; the flat walk's
/// operand unit under the entity differs. `edit_verdict` compares both, so
/// the combined verdict differs in every shape (`zz_e6` of review e, and
/// this round's variants: a base-specifier, a default argument, a
/// `noexcept` operand, a field, a requires-clause, a site inside the
/// definition with a hole); the tree half alone is equal in each, which is
/// what made it a verdict that could be forgotten.
#[test]
#[allow(clippy::too_many_lines)]
fn fr5_we_e2_flat_derived_units_decide_with_the_tree() {
    on_walk_stack(|| {
        let pre_a = "int make(long);\ntemplate<int N> struct W {};\n";
        let pre_b = "int make(long);\nint make(int);\ntemplate<int N> struct W {};\n";
        // (case, entity, body, a site in the entity (`""`: none), whether
        // the change is in the definition tree's flat side too).
        let bodies: &[(&str, &str, &str, &str, bool)] = &[
            ("alias", "T", "using T = decltype(make(1));\n", "", false),
            ("var-type", "v", "decltype(make(1)) v = 0;\n", "0", false),
            ("fn-return", "f", "decltype(make(1)) f();\n", "", false),
            ("fn-param", "f", "void f(decltype(make(1)) p);\n", "", false),
            ("targ-sizeof", "v", "W<sizeof(make(1))> *v = nullptr;\n", "nullptr", false),
            ("local-in-body", "f", "int f() { decltype(make(1)) x = 0; return x; }\n", "0", false),
            ("cast-in-body", "f", "long f() { return (decltype(make(1)))2; }\n", "2", false),
            // Variants of this round.
            ("base-spec", "S", "struct S : W<sizeof(make(1))> { int m; };\n", "", false),
            ("default-arg", "f", "void f(int a = sizeof(make(1)));\n", "", false),
            ("noexcept-op", "f", "void f() noexcept(noexcept(make(1)));\n", "", false),
            // A field is its own entity: its operand unit is keyed under
            // `S::m`, not `S` (whose verdict is aligned: the field's own
            // verdict decides).
            ("field", "m", "struct S { decltype(make(1)) m; int n; };\n", "", false),
            (
                "requires",
                "f",
                "template<class T> void f(T) requires (sizeof(make(1)) > 0);\n",
                "",
                false,
            ),
            (
                "inst-local",
                "f",
                "template<class U> int f(U) { decltype(make(1)) x = 0; return x; }\nint u = f(1);\n",
                "0",
                true,
            ),
            (
                "inst-cast",
                "f",
                "template<class U> long f(U) { return (decltype(make(1)))2; }\nlong u = f(1);\n",
                "2",
                true,
            ),
            (
                "inst-two-sites",
                "f",
                "template<class U> int f(U) { int y = 7; decltype(make(1)) x = 0; return x + y; }\n\
                 int u = f(1);\n",
                "7",
                true,
            ),
        ];
        let review_e6: &[&str] = &[
            "alias",
            "var-type",
            "fn-return",
            "fn-param",
            "targ-sizeof",
            "local-in-body",
            "cast-in-body",
        ];
        let mut report = Vec::new();
        for &(case, name, body, site, in_def) in bodies {
            let a_src = format!("{pre_a}{body}");
            let b_src = format!("{pre_b}{body}");
            let fa = flat_trees(&a_src);
            let fb = flat_trees(&b_src);
            // The instantiation where the definition is compared, else the
            // first entity of the name.
            let pick = |v: &FlatTrees| {
                v.iter()
                    .find(|(n, _, d, ..)| n == name && (!in_def || d.is_some()))
                    .cloned()
                    .unwrap_or_else(|| panic!("{case}"))
            };
            let (_, ta, da, sa, sda) = pick(&fa);
            let (_, tb, db, sb, sdb) = pick(&fb);
            // A site in an instantiation's body is in its definition tree.
            let at = |src: &str, t: &EntityTree| -> Vec<ByteRange> {
                if site.is_empty() || in_def { vec![] } else { vec![rel_range_of(src, t, site)] }
            };
            let (pa, pb) = (at(&a_src, &ta), at(&b_src, &tb));
            // The verdict differs. Where the tree half alone is equal (the
            // change is in no node: every shape of review e), only the flat
            // side shows it.
            let tree_half = (holed_at_places(&ta, &pa), holed_at_places(&tb, &pb));
            assert!(tree_half.0.is_ok() && tree_half.1.is_ok(), "{case}: {tree_half:?}");
            let tree_equal = tree_half.0 == tree_half.1;
            let v = tree_verdict((&ta, &sa, &pa), (&tb, &sb, &pb));
            // An instantiation's body is its definition's: without the
            // definition's sides, the entity's verdict compares the
            // definition unit flat (fix round 6, N-F5), and that differs.
            // A requires-clause is part of a constrained template's key:
            // the entity of side B is another one (fix round 6, SF-F1).
            let want = match (in_def, tree_equal) {
                _ if case == "requires" => Verdict::Refused(Refusal::Mispaired(Mispair::Keys)),
                (true, _) | (false, true) => Verdict::DerivedDiffers,
                (false, false) => Verdict::HoledDiffers,
            };
            assert_eq!(v, want, "{case}: entity verdict");
            if review_e6.contains(&case) {
                assert!(tree_equal, "{case}: review e's shape is equal in the tree");
            }
            // Each side against its own entity in another image that edits
            // nothing in it is aligned (the control); against itself, one
            // image on both sides, it is refused (SF-G1).
            for (src, t, f, p) in [(&a_src, &ta, &sa, &pa), (&b_src, &tb, &sb, &pb)] {
                let (_, t2, _, f2, _) = pick(&flat_trees(&other_image(src)));
                assert_eq!(tree_verdict((t, f, p), (&t2, &f2, p)), Verdict::Aligned, "{case}");
                assert_eq!(
                    tree_verdict((t, f, p), (t, f, p)),
                    Verdict::Refused(Refusal::Mispaired(Mispair::SameImage)),
                    "{case}"
                );
            }
            // A site in the definition: its tree and flat side decide too.
            if in_def {
                let (da, db) = (da.unwrap(), db.unwrap());
                assert_eq!(sda.as_ref(), sa.definition(), "{case}");
                assert_eq!(sdb.as_ref(), sb.definition(), "{case}");
                let pa = [rel_range_of(&a_src, &da, site)];
                let pb = [rel_range_of(&b_src, &db, site)];
                let v = def_verdict((&ta, &sa, &[]), (&tb, &sb, &[]), (&da, &pa), (&db, &pb));
                assert_eq!(v, Verdict::DerivedDiffers, "{case}: definition verdict");
            }
            report.push(format!("{case}: tree equal {tree_equal}"));
        }
        println!("{}", report.join("\n"));
        assert_eq!(report.len(), bodies.len());
    });
}

/// WE-E2: the verdict refuses a side whose flat unit is indeterminate even
/// where both trees and both flat sides are equal, and refuses through the
/// spine image as through the tree.
#[test]
fn fr5_we_e2_verdict_refuses_an_indeterminate_flat_side_and_reads_spines() {
    on_walk_stack(|| {
        // A spine pre-image: the same verdict as the tree's.
        let pre_a = "int make(long);\n";
        let pre_b = "int make(long);\nint make(int);\n";
        let body = "template<class U> int f(U) { decltype(make(1)) x = 0; return x; }\n\
                    int u = f(1);\n";
        let a_src = format!("{pre_a}{body}");
        let b_src = format!("{pre_b}{body}");
        let fa = flat_trees(&a_src);
        let fb = flat_trees(&b_src);
        let inst = |v: &FlatTrees| v.iter().find(|(n, _, d, ..)| n == "f" && d.is_some()).cloned();
        let (_, ta, da, sa, _) = inst(&fa).unwrap();
        let (_, tb, db, sb, _) = inst(&fb).unwrap();
        let (da, db) = (da.unwrap(), db.unwrap());
        let pa = [rel_range_of(&a_src, &da, "0")];
        let pb = [rel_range_of(&b_src, &db, "0")];
        // The pre definition side is a spine; its flat side is the pre
        // walk's (the spine path's caller walks the pre-image).
        let sp = spine(&da, &pa).unwrap();
        let pre_d = Side {
            image: Image::Spine {
                spine: &sp,
                t_root: da.t_root,
                a_root: da.a_root,
                image: da.image,
            },
            places: &pa,
            flat: sa.definition().unwrap(),
            definition: None,
        };
        let post_d = Side {
            image: Image::Tree(&db),
            places: &pb,
            flat: sb.definition().unwrap(),
            definition: None,
        };
        // The control: A's entity in another image that edits nothing in it
        // (one image on both sides is refused, SF-G1).
        let (_, ta2, da2, sa2, _) = inst(&flat_trees(&other_image(&a_src))).unwrap();
        let da2 = da2.unwrap();
        let same_d = Side {
            image: Image::Tree(&da2),
            places: &pa,
            flat: sa2.definition().unwrap(),
            definition: None,
        };
        let pre =
            Side { image: Image::Tree(&ta), places: &[], flat: &sa, definition: Some(&pre_d) };
        let post =
            Side { image: Image::Tree(&tb), places: &[], flat: &sb, definition: Some(&post_d) };
        let same =
            Side { image: Image::Tree(&ta2), places: &[], flat: &sa2, definition: Some(&same_d) };
        assert_eq!(edit_verdict(&pre, &post), Verdict::DerivedDiffers);
        assert_eq!(edit_verdict(&pre, &same), Verdict::Aligned);
        // The control: an edit inside the body (`0` to `1`) where nothing
        // else changes is aligned through the definition's sides; without
        // them, the definition unit is compared flat and differs (fix round
        // 6, N-F5: the entity's verdict alone no longer leaves it out).
        let c_src = a_src.replace("x = 0", "x = 1");
        let fc = flat_trees(&c_src);
        let (_, tc, dc, sc, _) = inst(&fc).unwrap();
        let dc = dc.unwrap();
        let one = |r: ByteRange| ByteRange::new(r.offset, 1);
        let pc = [one(rel_range_of(&c_src, &dc, "1; return"))];
        let pa0 = [one(rel_range_of(&a_src, &da, "0; return"))];
        assert_ne!(da.t_root, dc.t_root);
        assert_eq!(
            def_verdict((&ta, &sa, &[]), (&tc, &sc, &[]), (&da, &pa0), (&dc, &pc)),
            Verdict::Aligned
        );
        assert_eq!(tree_verdict((&ta, &sa, &[]), (&tc, &sc, &[])), Verdict::DerivedDiffers);
        // A side whose flat unit is indeterminate refuses, whatever the
        // trees say (a unit in an indeterminate fixture).
        // (the fixture `indeterminate/_/lambda-in-lambda-requires-clause`).
        let src = "int f() { return []<class T>(T a) \
                   requires ([] { return sizeof(T) > 0; }()) { return a; }(1); }\n";
        let ft = flat_trees(src);
        let refused = ft.iter().find(|(.., s, d)| {
            s.cause().is_some() || d.as_ref().is_some_and(|d| d.cause().is_some())
        });
        let (name, t, _, s, _) = refused.expect("an indeterminate flat side").clone();
        let ft2 = flat_trees(&other_image(src));
        let (_, t2, _, s2, _) =
            ft2.iter().find(|(n, t2, ..)| *n == name && t2.ident == t.ident).unwrap();
        let v = tree_verdict((&t, &s, &[]), (t2, s2, &[]));
        assert!(matches!(v, Verdict::Refused(Refusal::Flat(_))), "{name}: {v:?}");
    });
}

const FR5_PRE: &str = "int g(int);\nint g2(int);\nint k(int, int);\n";

/// One single-place case: (name, entity, nth tree of that name, `e`ntity or
/// `d`efinition tree, side A, side B, the edit `text|context`).
type Fr5Case = (&'static str, &'static str, usize, char, &'static str, &'static str, &'static str);

/// The tree `nth` of `name` in `src`, entity (`e`) or definition (`d`).
fn fr5_pick(src: &str, name: &str, nth: usize, which: char) -> Option<EntityTree> {
    all_trees(src, false).into_iter().filter(|(n, ..)| n == name).nth(nth).and_then(|(_, e, d)| {
        match which {
            'd' => d,
            _ => Some(e),
        }
    })
}

/// A place in `src` relative to `tree`: `text`, `text|context` (the range
/// is `text`, found followed by `context`) or `@text` (the empty range just
/// before `text`).
fn fr5_place(src: &str, tree: &EntityTree, place: &str) -> ByteRange {
    let base = tree.base_offset as usize;
    if let Some(t) = place.strip_prefix('@') {
        let at = src[base..].find(t).unwrap_or_else(|| panic!("`{t}` not in the entity"));
        return ByteRange::new(at as u32, 0);
    }
    let (text, ctx) = place.split_once('|').unwrap_or((place, ""));
    let needle = format!("{text}{ctx}");
    let at = src[base..].find(&needle).unwrap_or_else(|| panic!("`{needle}` not in the entity"));
    ByteRange::new(at as u32, text.len() as u32)
}

/// The verdict of one case with places on both sides (each side locates
/// its own): `E`qual trees (nothing to hide), `R`efused (A's or B's places), `D`iffer, or `W`rong (equal
/// while the trees differ). Also wrong: A's holes applied to B (the
/// hole-path form), or spine to spine (each side's spine built for its
/// places and the root's extent), equal while the trees differ.
fn fr5_verdict(a: &EntityTree, b: &EntityTree, pa: &[ByteRange], pb: &[ByteRange]) -> char {
    // The trees are equal: the change is in another tree (`E`).
    if a.t_root == b.t_root {
        return 'E';
    }
    let (ha, hb) = (holed_at_places(a, pa), holed_at_places(b, pb));
    let holes: Result<Vec<Hole>, TreeError> = pa.iter().map(|&p| locate_in_tree(a, p)).collect();
    let by_path = holes.is_ok_and(|h| {
        let x = holed(a, &h);
        x.is_ok() && x == holed(b, &h)
    });
    let spines = {
        let root = |t: &EntityTree, p: &[ByteRange]| -> Vec<ByteRange> {
            p.iter().copied().chain(t.root.extent.map(RelExtent::range)).collect()
        };
        [(pa.to_vec(), pb.to_vec()), (root(a, pa), root(b, pb))].into_iter().any(|(sa, sb)| {
            let (Ok(sa), Ok(sb)) = (spine(a, &sa), spine(b, &sb)) else { return false };
            let x = holed_from_spine(&sa, a.t_root, a.a_root, pa);
            x.is_ok() && x == holed_from_spine(&sb, b.t_root, b.a_root, pb)
        })
    };
    match (&ha, &hb) {
        _ if by_path || spines => 'W',
        (Ok(x), Ok(y)) if x == y => 'W',
        (Ok(_), Ok(_)) => 'D',
        _ => 'R',
    }
}

/// Fix round 5, WE-E1, WE-E1b and N-E1 (§15.5 rules e and f, §15.6's group
/// fold): review e's shapes (`zz_e1` list runs with partial children,
/// `zz_e2` rule (d) attacks) never hide a change outside the edit, through
/// the tree, A's hole paths and the spine; the run shapes over parts of two
/// children refuse; a run over whole children, and every declarator-group
/// shape, differs (the group's shared specifiers are hashed, not refused).
#[test]
#[allow(clippy::too_many_lines)]
fn fr5_review_e_runs_and_rule_d_shapes_never_hide_a_change() {
    let e1: &[Fr5Case] = &[
        (
            "stmts-two-partial",
            "h",
            0,
            'e',
            "int h() { int a = g2(1); return a + g(5); }\n",
            "int h() { int a = g2(1); return a + g(6); }\n",
            "g2(1); return",
        ),
        (
            "stmts-ws-then-partial",
            "h",
            0,
            'e',
            "int h() { int a = g2(1);  return a + g(5); }\n",
            "int h() { int a = g2(1);  return a + g(6); }\n",
            " return a",
        ),
        (
            "stmts-whole-boundary",
            "h",
            0,
            'e',
            "int h() { int a = g2(1); g2(2); return a + g(5); }\n",
            "int h() { int a = g2(1); g2(2); return a + g(6); }\n",
            "int a = g2(1); g2(2);",
        ),
        (
            "args-partial",
            "h",
            0,
            'e',
            "int h() { return k(g2(1), g(5)); }\n",
            "int h() { return k(g2(1), g(6)); }\n",
            "1), g",
        ),
        (
            "args-ws-partial",
            "h",
            0,
            'e',
            "int h() { return k(g2(1),  g(5)); }\n",
            "int h() { return k(g2(1),  g(6)); }\n",
            ",  g",
        ),
        (
            "params-partial",
            "h",
            0,
            'e',
            "void h(int x, int y = g(5));\n",
            "void h(int x, int y = g(6));\n",
            "x, int",
        ),
        (
            "init-list-partial",
            "h",
            0,
            'e',
            "int h() { int v[] = {g2(1), g(5)}; return v[0]; }\n",
            "int h() { int v[] = {g2(1), g(6)}; return v[0]; }\n",
            "1), g",
        ),
        (
            "local-class-members-partial",
            "h",
            0,
            'e',
            "int h() { struct L { int a; int b = g(5); }; return L{}.a; }\n",
            "int h() { struct L { int a; int b = g(6); }; return L{}.a; }\n",
            "a; int",
        ),
        (
            "ctor-init-partial",
            "?",
            0,
            'e',
            "struct S { int a, b; S(); };\nS::S() : a(g2(1)), b(g(5)) {}\n",
            "struct S { int a, b; S(); };\nS::S() : a(g2(1)), b(g(6)) {}\n",
            "1)), b",
        ),
        (
            "local-decl-group-run-unused",
            "h",
            0,
            'e',
            "void h() { int a, b = g(1); }\n",
            "void h() { long a, b = g(1); }\n",
            "a, b = g(1)",
        ),
        (
            "local-decl-group-run-attr",
            "h",
            0,
            'e',
            "void h() { int a, b = g(1); }\n",
            "void h() { [[maybe_unused]] int a, b = g(1); }\n",
            "a, b = g(1)",
        ),
        (
            "local-decl-group-run-static",
            "h",
            0,
            'e',
            "int h() { int a = 0, b = g(1); return a + b; }\n",
            "int h() { static int a = 0, b = g(1); return a + b; }\n",
            "a = 0, b = g(1)",
        ),
        (
            "local-decl-group-run",
            "h",
            0,
            'e',
            "void h() { int a, b = g(1); (void)a; (void)b; }\n",
            "void h() { long a, b = g(1); (void)a; (void)b; }\n",
            "a, b = g(1)",
        ),
        (
            "local-decl-group-second",
            "h",
            0,
            'e',
            "void h() { int a, b = g(1); (void)a; (void)b; }\n",
            "void h() { long a, b = g(1); (void)a; (void)b; }\n",
            "b = g(1)",
        ),
        (
            "local-decl-group-second-attr",
            "h",
            0,
            'e',
            "void h() { int a = 0, b = g(1); (void)b; }\n",
            "void h() { [[maybe_unused]] int a = 0, b = g(1); (void)b; }\n",
            "b = g(1)",
        ),
        (
            "ns-decl-group-second",
            "b",
            0,
            'e',
            "int a, b = g(1);\n",
            "long a, b = g(1);\n",
            "b = g(1)",
        ),
        (
            "ns-decl-group-second-name",
            "b",
            0,
            'e',
            "int a, b = g(1);\n",
            "long a, b = g(1);\n",
            "b| =",
        ),
        (
            "ns-decl-group-static",
            "b",
            0,
            'e',
            "int a, b = g(1);\n",
            "static int a, b = g(1);\n",
            "b = g(1)",
        ),
        (
            "inst-stmts-partial",
            "h",
            1,
            'd',
            "template<class T> T h(T t) { T x = g2(1); return x + g(5); }\nint u = h(1);\n",
            "template<class T> T h(T t) { T x = g2(1); return x + g(6); }\nint u = h(1);\n",
            "g2(1); return",
        ),
        // Fix round 5, rule (e)'s own extent at the ends: an instantiated
        // local's statement has bounds only (its initialiser), which lie
        // inside a range that starts after its `T` and ends before its `;`;
        // holing it would hide the `static` outside the range.
        (
            "inst-run-ends-bounds-only",
            "h",
            1,
            'd',
            "template<class T> T h(T t) { T x = g2(1); T y = g2(2); return x + y; }\nint u = h(1);\n",
            "template<class T> T h(T t) { static T x = g2(1); T y = g2(2); return x + y; }\nint u = h(1);\n",
            "x = g2(1); T y = g2(2)",
        ),
        (
            "inst-declstmt-partial",
            "h",
            1,
            'd',
            "template<class T> T h(T t) { T x = g2(1); return x; }\nint u = h(1);\n",
            "template<class T> T h(T t) { static T x = g2(1); return x; }\nint u = h(1);\n",
            "x = g2(1); return",
        ),
    ];
    let e2: &[Fr5Case] = &[
        (
            "macro-call-node",
            "h",
            0,
            'e',
            "#define CALLG(x) g(x)\nint h() { return CALLG(5) + g2(1); }\n",
            "#define CALLG(x) g(x)\nint h() { return CALLG(5) + g2(2); }\n",
            "CALLG(5)",
        ),
        (
            "macro-op-and-operand",
            "h",
            0,
            'e',
            "#define ADDG + g(5)\nint h() { return g2(1) ADDG; }\n",
            "#define ADDG + g(5)\nint h() { return g2(2) ADDG; }\n",
            "ADDG",
        ),
        (
            "macro-op-and-operand-b",
            "h",
            0,
            'e',
            "#define ADDG + g(5)\nint h() { return g2(1) ADDG; }\n",
            "#define ADDG - g(5)\nint h() { return g2(1) ADDG; }\n",
            "ADDG",
        ),
        (
            "macro-two-stmts",
            "h",
            0,
            'e',
            "#define TWO g2(1); g2(2)\nint h() { TWO; return g(5); }\n",
            "#define TWO g2(1); g2(2)\nint h() { TWO; return g(6); }\n",
            "TWO",
        ),
        (
            "macro-whole-expr-arg",
            "h",
            0,
            'e',
            "#define ID(x) x\nint h() { return ID(g2(1) + g(5)); }\n",
            "#define ID(x) x\nint h() { return ID(g2(1) + g(6)); }\n",
            "g2(1)",
        ),
        (
            "macro-partial-run",
            "h",
            0,
            'e',
            "#define S1 g2(1); g2(2)\nint h() { S1; g(5); return 0; }\n",
            "#define S1 g2(1); g2(2)\nint h() { S1; g(6); return 0; }\n",
            "S1; g",
        ),
        (
            "pattern-member-body",
            "f",
            1,
            'd',
            "template<class T> struct A { static int f() { return g2(1) + g(5); } };\nint u = A<int>::f();\n",
            "template<class T> struct A { static int f() { return g2(1) + g(6); } };\nint u = A<int>::f();\n",
            "g2(1)",
        ),
        (
            "pattern-default-arg-call",
            "h",
            0,
            'e',
            "template<class T> int f(T t, int x = g(5));\nint h() { return f(1) + g2(1); }\n",
            "template<class T> int f(T t, int x = g(6));\nint h() { return f(1) + g2(1); }\n",
            "f(1)",
        ),
        (
            "default-arg-call-site",
            "h",
            0,
            'e',
            "int f(int x = 5);\nint h() { return f() + g2(1); }\n",
            "int f(int x = 6);\nint h() { return f() + g2(1); }\n",
            "f()",
        ),
        (
            "stmt-attr",
            "h",
            0,
            'e',
            "int h(int c) { if (c) [[likely]] return g(5); return 0; }\n",
            "int h(int c) { if (c) [[unlikely]] return g(5); return 0; }\n",
            "return g(5)",
        ),
        (
            "fn-attr-node",
            "h",
            0,
            'e',
            "[[nodiscard]] int h() { return g(5); }\n",
            "[[nodiscard]] int h() { return g(6); }\n",
            "[[nodiscard]]",
        ),
        (
            "alignas-field-local",
            "h",
            0,
            'e',
            "int h() { struct L { alignas(8) int a; int b = g(5); }; return sizeof(L); }\n",
            "int h() { struct L { alignas(16) int a; int b = g(5); }; return sizeof(L); }\n",
            "int b = g(5);",
        ),
        (
            "noexcept-insert",
            "h",
            0,
            'e',
            "void h(int x = g(5)) ;\n",
            "void h(int x = g(6)) ;\n",
            "| ;",
        ),
        (
            "default-arg-whole",
            "h",
            0,
            'e',
            "void h(int x = g2(1), int y = g(5));\n",
            "void h(int x = g2(1), int y = g(6));\n",
            "g2(1)",
        ),
        (
            "requires-trailing",
            "h",
            0,
            'e',
            "template<class T> void h(T t, int x = g(5)) requires (sizeof(T) > 1);\n",
            "template<class T> void h(T t, int x = g(6)) requires (sizeof(T) > 1);\n",
            "sizeof(T) > 1",
        ),
        (
            "rewritten-op-lhs",
            "h",
            0,
            'e',
            "struct S { int v; int operator<=>(const S&) const; };\nS x, y, z;\nbool h() { return x < y; }\n",
            "struct S { int v; int operator<=>(const S&) const; };\nS x, y, z;\nbool h() { return x < z; }\n",
            "x| <",
        ),
        (
            "rewritten-op-ne",
            "h",
            0,
            'e',
            "struct S { int v; bool operator==(const S&) const = default; };\nS x, y, z;\nbool h() { return x != y; }\n",
            "struct S { int v; bool operator==(const S&) const = default; };\nS x, y, z;\nbool h() { return x != z; }\n",
            "x| !=",
        ),
        (
            "range-for-init",
            "h",
            0,
            'e',
            "int h() { int s = 0; int v[] = {1, 2}; for (int e : v) s += e + g(5); return s; }\n",
            "int h() { int s = 0; int v[] = {1, 2}; for (int e : v) s += e + g(6); return s; }\n",
            "v)",
        ),
        (
            "lambda-call",
            "h",
            0,
            'e',
            "int h() { auto l = [](int q) { return q + g(5); }; return l(1); }\n",
            "int h() { auto l = [](int q) { return q + g(6); }; return l(1); }\n",
            "l(1)",
        ),
        (
            "pack-expansion-arg",
            "h",
            1,
            'd',
            "template<class... T> int h(T... t) { return k(t..., g(5)); }\nint u = h(1);\n",
            "template<class... T> int h(T... t) { return k(t..., g(6)); }\nint u = h(1);\n",
            "t...",
        ),
    ];
    // Refused: a run end only partly inside the range (rule e), a range over
    // whitespace and part of a child, rule (d) at a narrower stop node.
    let refuse: &[&str] = &[
        "ns-decl-group-second",
        "ns-decl-group-second-name",
        "ns-decl-group-static",
        "macro-two-stmts",
        "fn-attr-node",
        "noexcept-insert",
        "range-for-init",
        "stmts-two-partial",
        "stmts-ws-then-partial",
        "args-partial",
        "args-ws-partial",
        "params-partial",
        "init-list-partial",
        "local-class-members-partial",
        "ctor-init-partial",
        "inst-stmts-partial",
        "inst-declstmt-partial",
        "inst-run-ends-bounds-only",
        "macro-partial-run",
    ];
    // The tree is equal (the change is in another entity's tree).
    let equal: &[&str] = &["pattern-default-arg-call", "default-arg-call-site"];
    // Every other case differs: among them a run over whole children
    // (`stmts-whole-boundary`) and the declarator groups (`local-decl-group-*`,
    // WE-E1b: hashed, not refused).
    on_walk_stack(|| {
        let mut bad = Vec::new();
        let mut report = Vec::new();
        for &(case, name, nth, which, a_body, b_body, edit) in e1.iter().chain(e2) {
            let a_src = format!("{FR5_PRE}{a_body}");
            let b_src = format!("{FR5_PRE}{b_body}");
            let a = fr5_pick(&a_src, name, nth, which).unwrap_or_else(|| panic!("{case}"));
            let b = fr5_pick(&b_src, name, nth, which).unwrap_or_else(|| panic!("{case}"));
            if a.cause.is_some() || b.cause.is_some() {
                bad.push(format!("{case}: indeterminate"));
                continue;
            }
            let pa = [fr5_place(&a_src, &a, edit)];
            let pb = [fr5_place(&b_src, &b, edit)];
            let v = fr5_verdict(&a, &b, &pa, &pb);
            report.push(format!("{case}: {v}"));
            let want = if refuse.contains(&case) {
                'R'
            } else if equal.contains(&case) {
                'E'
            } else {
                'D'
            };
            if v != want {
                bad.push(format!("{case}: {v}, want {want}"));
            }
        }
        println!("{}", report.join("\n"));
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    });
}

/// One multi-place case: (name, entity, `e`/`d`, side A, A's places, side
/// B, B's places, the verdict pinned: `D`iffer, `R`efuse, `E`qual trees).
type Fr5Multi = (
    &'static str,
    &'static str,
    char,
    &'static str,
    &'static [&'static str],
    &'static str,
    &'static [&'static str],
    char,
);

/// Fix round 5, WE-E1b: the shared decl-specifiers of a declarator group
/// (the written type and its resolution, storage class, `constexpr`,
/// `inline`, `thread_local`, attributes) are hashed into the `DeclStmt`'s
/// own shallow stream, so holes on every declarator never hide a change of
/// them: review e's `zz_e8` and `zz_e9` shapes, and this round's variants
/// (a `typedef` group, `alignas`, a tag defined in the prefix, the
/// `for`-init and `if`-init groups, a block-scope `extern` group, sides of
/// equal and unequal length); namespace-scope and field groups (confirmed:
/// their declarators are entities whose trees hold the specifiers, so a
/// place narrower than one refuses or the tree differs).
#[test]
#[allow(clippy::too_many_lines)]
fn fr5_declarator_groups_hash_their_shared_specifiers() {
    let cases: &[Fr5Multi] = &[
        // zz_e8.
        (
            "local-two-nodes",
            "h",
            'e',
            "void h() { int a, b = g(1); }\n",
            &["a|,", "b = g(1)"],
            "void h() { long a, b = g(1); }\n",
            &["a|,", "b = g(1)"],
            'D',
        ),
        (
            "local-two-nodes-attr",
            "h",
            'e',
            "void h() { int a, b = g(1); }\n",
            &["a|,", "b = g(1)"],
            "void h() { [[maybe_unused]] int a, b = g(1); }\n",
            &["a|,", "b = g(1)"],
            'D',
        ),
        (
            "local-two-nodes-static",
            "h",
            'e',
            "void h() { int a, b = g(1); }\n",
            &["a|,", "b = g(1)"],
            "void h() { static int a, b = g(1); }\n",
            &["a|,", "b = g(1)"],
            'D',
        ),
        (
            "local-class-fields-run",
            "h",
            'e',
            "int h() { struct L { int a, b = g(1); }; return 0; }\n",
            &["a, b = g(1)"],
            "int h() { struct L { long a, b = g(1); }; return 0; }\n",
            &["a, b = g(1)"],
            'R',
        ),
        (
            "local-class-fields-two",
            "h",
            'e',
            "int h() { struct L { int a, b = g(1); }; return 0; }\n",
            &["a|,", "b = g(1)"],
            "int h() { struct L { long a, b = g(1); }; return 0; }\n",
            &["a|,", "b = g(1)"],
            'R',
        ),
        (
            "for-init-two",
            "h",
            'e',
            "void h() { for (int i = 0, j = g(1); i < 1; ++i) {} }\n",
            &["i = 0", "j = g(1)"],
            "void h() { for (long i = 0, j = g(1); i < 1; ++i) {} }\n",
            &["i = 0", "j = g(1)"],
            'D',
        ),
        (
            "structured-binding",
            "h",
            'e',
            "struct P { int x, y; };\nP mk();\nint h() { auto [p, q] = mk(); return p; }\n",
            &["[p, q] = mk()"],
            "struct P { int x, y; };\nP mk();\nint h() { const auto [p, q] = mk(); return p; }\n",
            &["[p, q] = mk()"],
            'R',
        ),
        // zz_e9: byte-preserving, each side at its own places.
        (
            "control-exact-edit",
            "h",
            'e',
            "int h() { int a = g2(1); return a + g(5); }\n",
            &["@int a", "g2(1)"],
            "int h() { long g(long); int a = g2(2); return a + g(5); }\n",
            &["long g(long); ", "g2(2)"],
            'D',
        ),
        (
            "partial-run",
            "h",
            'e',
            "int h() { int a = g2(1); return a + g(5); }\n",
            &["@int a", "g2(1); return"],
            "int h() { long g(long); int a = g2(2); return a + g(5); }\n",
            &["long g(long); ", "g2(2); return"],
            'R',
        ),
        (
            "partial-run-no-insert-merge",
            "h",
            'e',
            "int h() { int a = g2(1); g2(3); return a + g(5); }\n",
            &["@int a", "g2(3); return"],
            "int h() { long g(long); int a = g2(1); g2(4); return a + g(5); }\n",
            &["long g(long); ", "g2(4); return"],
            'R',
        ),
        (
            "shared-specifier-two-nodes",
            "h",
            'e',
            "using T = int;\nvoid h() { T a = 0, b = g(1); }\n",
            &["@T a", "a = 0", "b = g(1)"],
            "using T = int;\nvoid h() { using T = long; T a = 1, b = g(2); }\n",
            &["using T = long; ", "a = 1", "b = g(2)"],
            'D',
        ),
        (
            "control-shared-specifier-one-node",
            "h",
            'e',
            "using T = int;\nvoid h() { T a = 0, b = g(1); }\n",
            &["@T a", "b = g(1)"],
            "using T = int;\nvoid h() { using T = long; T a = 0, b = g(2); }\n",
            &["using T = long; ", "b = g(2)"],
            'D',
        ),
        // Variants of this round.
        (
            "typedef-group",
            "h",
            'e',
            "int h() { typedef int A, B; B x = g(1); return x; }\n",
            &["A|,", "B|;"],
            "int h() { typedef long A, B; B x = g(1); return x; }\n",
            &["A|,", "B|;"],
            'D',
        ),
        (
            "alignas-group",
            "h",
            'e',
            "void h() { alignas(8) int a, b = g(1); (void)a; }\n",
            &["a|,", "b = g(1)"],
            "void h() { alignas(16) int a, b = g(1); (void)a; }\n",
            &["a|,", "b = g(1)"],
            'D',
        ),
        (
            "constexpr-group",
            "h",
            'e',
            "int h() { const int a = 1, b = 2; return a + b; }\n",
            &["a = 1", "b = 2"],
            "int h() { constexpr int a = 1, b = 2; return a + b; }\n",
            &["a = 1", "b = 2"],
            'D',
        ),
        (
            "thread-local-group",
            "h",
            'e',
            "int h() { static int a = 1, b = 2; return a + b; }\n",
            &["a = 1", "b = 2"],
            "int h() { thread_local int a = 1, b = 2; return a + b; }\n",
            &["a = 1", "b = 2"],
            'D',
        ),
        (
            "equal-length-type",
            "h",
            'e',
            "typedef int I;\ntypedef long L;\nvoid h() { I a, b = g(1); }\n",
            &["a|,", "b = g(1)"],
            "typedef int I;\ntypedef long L;\nvoid h() { L a, b = g(1); }\n",
            &["a|,", "b = g(1)"],
            'D',
        ),
        (
            "equal-length-resolution",
            "h",
            'e',
            "namespace n { typedef int I; }\nnamespace m { typedef long I; }\n\
             using namespace n;\nvoid h() { I a, b = g(1); }\n",
            &["a|,", "b = g(1)"],
            "namespace n { typedef int I; }\nnamespace m { typedef long I; }\n\
             using namespace m;\nvoid h() { I a, b = g(1); }\n",
            &["a|,", "b = g(1)"],
            'D',
        ),
        (
            "tag-in-prefix",
            "h",
            'e',
            "void h() { struct L { int m; } a, b = {g(1)}; (void)a; }\n",
            &["a|,", "b = {g(1)}"],
            "void h() { struct L { long m; } a, b = {g(1)}; (void)a; }\n",
            &["a|,", "b = {g(1)}"],
            'D',
        ),
        (
            "if-init-group",
            "h",
            'e',
            "void h() { if (int a = 0, b = g(1); a) {} }\n",
            &["a = 0", "b = g(1)"],
            "void h() { if (long a = 0, b = g(1); a) {} }\n",
            &["a = 0", "b = g(1)"],
            'D',
        ),
        (
            "for-init-run",
            "h",
            'e',
            "void h() { for (int i = 0, j = g(1); i < 1; ++i) {} }\n",
            &["i = 0, j = g(1)"],
            "void h() { for (long i = 0, j = g(1); i < 1; ++i) {} }\n",
            &["i = 0, j = g(1)"],
            'D',
        ),
        (
            "extern-group",
            "h",
            'e',
            "void h() { extern int a, b; (void)b; }\n",
            &["a|,", "b|;"],
            "void h() { extern long a, b; (void)b; }\n",
            &["a|,", "b|;"],
            'D',
        ),
        (
            "inst-group",
            "h",
            'd',
            "template<class T> T h(T t) { T a = t, b = g(1); return a + b; }\nint u = h(1);\n",
            &["a = t", "b = g(1)"],
            "template<class T> T h(T t) { static T a = t, b = g(1); return a + b; }\nint u = h(1);\n",
            &["a = t", "b = g(1)"],
            'R',
        ),
        (
            "macro-group",
            "h",
            'e',
            "#define TY int\nvoid h() { TY a, b = g(1); }\n",
            &["a|,", "b = g(1)"],
            "#define TY long\nvoid h() { TY a, b = g(1); }\n",
            &["a|,", "b = g(1)"],
            'D',
        ),
        // Namespace-scope and field groups: each declarator is an entity.
        (
            "ns-group-b",
            "b",
            'e',
            "int a, b = g(1);\n",
            &["b = g(1)"],
            "long a, b = g(1);\n",
            &["b = g(1)"],
            'R',
        ),
        (
            "ns-group-static",
            "b",
            'e',
            "int a, b = g(1);\n",
            &["b = g(1)"],
            "static int a, b = g(1);\n",
            &["b = g(1)"],
            'R',
        ),
        (
            "field-group-class",
            "S",
            'e',
            "struct S { int a, b = g(1); };\n",
            &["a|,", "b = g(1)"],
            "struct S { long a, b = g(1); };\n",
            &["a|,", "b = g(1)"],
            'E',
        ),
        (
            "field-group-b",
            "b",
            'e',
            "struct S { int a, b = g(1); };\n",
            &["b = g(1)"],
            "struct S { long a, b = g(1); };\n",
            &["b = g(1)"],
            'R',
        ),
        (
            "field-group-mutable",
            "b",
            'e',
            "struct S { int a, b = g(1); };\n",
            &["b = g(1)"],
            "struct S { mutable int a, b = g(1); };\n",
            &["b = g(1)"],
            'R',
        ),
    ];
    on_walk_stack(|| {
        let mut bad = Vec::new();
        let mut report = Vec::new();
        for &(case, name, which, a_body, a_pl, b_body, b_pl, want) in cases {
            let a_src = format!("{FR5_PRE}{a_body}");
            let b_src = format!("{FR5_PRE}{b_body}");
            // A definition tree is an instantiation's, after its pattern.
            let nth = usize::from(which == 'd');
            let a = fr5_pick(&a_src, name, nth, which).unwrap_or_else(|| panic!("{case}"));
            let b = fr5_pick(&b_src, name, nth, which).unwrap_or_else(|| panic!("{case}"));
            if a.cause.is_some() || b.cause.is_some() {
                bad.push(format!("{case}: indeterminate {:?} {:?}", a.cause, b.cause));
                continue;
            }
            let pa: Vec<ByteRange> = a_pl.iter().map(|p| fr5_place(&a_src, &a, p)).collect();
            let pb: Vec<ByteRange> = b_pl.iter().map(|p| fr5_place(&b_src, &b, p)).collect();
            let v = fr5_verdict(&a, &b, &pa, &pb);
            report.push(format!("{case}: {v}"));
            if v != want {
                bad.push(format!("{case}: {v}, want {want}"));
            }
        }
        println!("{}", report.join("\n"));
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    });
}

/// N-E1 (fix round 5, §15.5 rule f): a non-empty range that finds an empty
/// run (whitespace or a comment between two children) is `Unaligned`; an
/// empty range there is still an insertion point.
#[test]
fn fr5_n_e1_a_non_empty_range_over_no_child_is_unaligned() {
    on_walk_stack(|| {
        let src = format!("{FR5_PRE}int h() {{ int a = g2(1);   /* c */  return a; }}\n");
        let t = nth_tree(&src, "h", 0).unwrap();
        for gap in ["  ", "/* c */", "   /* c */  ", " |/*"] {
            let r = fr5_place(&src, &t, gap);
            assert_eq!(locate_in_tree(&t, r), Err(TreeError::Unaligned), "`{gap}`");
            let sp = spine(&t, &[t.root.extent.unwrap().range()]).unwrap();
            assert!(locate_in_spine(&sp, r).is_err(), "`{gap}` via the spine");
        }
        let empty = fr5_place(&src, &t, "@/* c */");
        assert!(
            matches!(locate_in_tree(&t, empty), Ok(Hole::ListRun { start, end, .. }) if start == end)
        );
        // Call arguments and parameters.
        let src = format!("{FR5_PRE}int h(int x,   int y) {{ return k(x,   y); }}\n");
        let t = nth_tree(&src, "h", 0).unwrap();
        for gap in ["  |int y", "  |y)"] {
            let r = fr5_place(&src, &t, gap);
            assert_eq!(locate_in_tree(&t, r), Err(TreeError::Unaligned), "`{gap}`");
        }
    });
}

/// The first `Pruned` block of `m`, depth first, through leaves too.
fn first_pruned(m: &mut SpineMerkle) -> Option<&mut SpineMerkle> {
    match m {
        SpineMerkle::Pruned { .. } => Some(m),
        SpineMerkle::Branch { left, right } => {
            if let Some(p) = first_pruned(left) {
                return Some(p);
            }
            first_pruned(right)
        }
        SpineMerkle::Leaf(n) => n.children.as_deref_mut().and_then(first_pruned),
    }
}

/// SF-E3 (fix round 5): decode refuses bytes after a whole spine, and a
/// `Pruned` block that covers no leaf (count 0); the honest encoding
/// decodes to the same spine.
#[test]
fn fr5_sf_e3_decode_refuses_trailing_bytes_and_a_zero_pruned_count() {
    on_walk_stack(|| {
        let src = format!(
            "{FR5_PRE}int h() {{ int a = g2(1); int b = g2(2); int c = g(3); return a + b + c; }}\n"
        );
        let t = nth_tree(&src, "h", 0).unwrap();
        let sp = spine(&t, &[rel_range_of(&src, &t, "g(3)")]).unwrap();
        assert!(!sp.is_full_tree());
        let bytes = sp.encode();
        assert_eq!(Spine::decode(&bytes).as_ref(), Ok(&sp));
        for tail in [&[0u8][..], &[1], &[0, 0, 0, 0], &bytes[..1]] {
            let mut long = bytes.clone();
            long.extend_from_slice(tail);
            assert_eq!(
                Spine::decode(&long).map(|_| ()),
                Err(TreeError::Malformed("trailing bytes after spine")),
                "tail {tail:?}"
            );
        }
        // A Pruned block of count 0 (its other fields kept).
        let mut forged = sp.clone();
        let SpineBody::Pruned(root) = &mut forged.body else { unreachable!() };
        let pruned = root.children.as_deref_mut().and_then(first_pruned).expect("a pruned block");
        let SpineMerkle::Pruned { count, .. } = pruned else { unreachable!() };
        assert!(*count >= 1);
        *count = 0;
        assert_eq!(
            Spine::decode(&forged.encode()).map(|_| ()),
            Err(TreeError::Malformed("zero pruned count"))
        );
    });
}

/// SF-E4 (fix round 5): the error-TU test (`units::holds_error_expr`) reads
/// `ExprDeps::ERROR` or a `RecoveryExpr`; Kiln makes a `RecoveryExpr` only
/// through `ExprBuilder::recovery`, which always sets `ERROR` (and template
/// substitution rebuilds one through it), so no fixture has a
/// `RecoveryExpr` without `ERROR` and the second arm cannot be reached.
/// This pins the invariant the arm guards against: if Kiln ever makes one,
/// this fails and the arm gets its fixture. (A question to Kiln asks for
/// the invariant to be stated and kept.)
#[test]
fn fr5_sf_e4_every_recovery_expr_carries_the_error_dependence() {
    use slip_kiln::kiln::ast::expr::ExprDeps;
    let sources = [
        "int h() { return undeclared(1); }\n",
        "struct S { int m; };\nint h(S s) { return s.nope + 1; }\n",
        "int f(int);\nint h() { return f(1, 2); }\n",
        "template<class T> int h(T t) { return t.nope(); }\nint u = h(1);\n",
        "template<class T> auto h(T t) -> decltype(t + undeclared) { return t; }\n",
        "int h() { int a[2]; return a[\"x\"]; }\n",
        "struct A { A(int); };\nint h() { A a; return 0; }\n",
        "int h() { auto l = [](int x) { return x.y; }; return l(1); }\n",
        "constexpr int h() { return 1 / ; }\n",
    ];
    on_walk_stack(|| {
        let mut recovery = 0usize;
        for src in sources {
            let files = [("main.cpp", src)];
            let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
            parse_with_tables(&snippet, &Extra::default(), |p| {
                assert!(p.errors > 0, "expected errors in:\n{src}");
                // Expression ids run from 1 to `len` (0 is Kiln's dummy).
                for i in 1..=p.ast.exprs.len() {
                    let n = p.ast.exprs.get(ExprId::new(i as u32));
                    if n.kind() == ExprKind::RecoveryExpr {
                        recovery += 1;
                        assert!(n.deps().contains(ExprDeps::ERROR), "{src}");
                    }
                }
            })
            .expect("snippet parses");
        }
        assert!(recovery > 3, "expected RecoveryExpr nodes ({recovery})");
    });
}

/// RUNIN (review e's mutant, fix round 5): a range that touches a written
/// list's delimiter (`{`, `}`) is not a list run: descent stops at the list
/// node, which is a hole only for its whole extent (Rule B), so the range is
/// `Unaligned`, in the tree and through a spine. Not a safety rule once
/// rule (e) holds (a run hides only its children; the list node's own
/// facts stay in its parent's node), but the rule that keeps a run's range
/// inside its delimiters, pinned so that a regression shows.
#[test]
fn fr5_runin_a_range_touching_a_written_lists_delimiter_is_no_run() {
    on_walk_stack(|| {
        let src = format!(
            "{FR5_PRE}int h() {{ int a = g2(1); int b = g2(2); int c[2] = {{a, b}}; return c[0]; }}\n"
        );
        let t = nth_tree(&src, "h", 0).unwrap();
        let root = t.root.extent.unwrap().range();
        for place in [
            "{ int a = g2(1);",
            "{ int a = g2(1); int b = g2(2);",
            "return c[0]; }",
            "{a,| b}",
            "{a, b",
            "b}",
            " b}",
        ] {
            let r = fr5_place(&src, &t, place);
            let got = locate_in_tree(&t, r);
            assert!(!matches!(got, Ok(Hole::ListRun { .. })), "`{place}`: {got:?}");
            // A spine for a place the tree refuses is refused; one built
            // for the whole root locates the range as the tree does.
            assert!(spine(&t, &[r]).is_err(), "`{place}`");
            let sp = spine(&t, &[root]).unwrap();
            let via = locate_in_spine(&sp, r);
            assert!(!matches!(via, Ok(Hole::ListRun { .. })), "`{place}` via the spine: {via:?}");
        }
        // The control: strictly inside the delimiters, the same children
        // are a hole.
        for place in ["int a = g2(1);", "int a = g2(1); int b = g2(2);", "a, b|}"] {
            let r = fr5_place(&src, &t, place);
            assert!(locate_in_tree(&t, r).is_ok(), "`{place}`: {:?}", locate_in_tree(&t, r));
        }
    });
}

/// WE-E2, a derived unit two levels under the entity (fix round 5): an
/// instantiation's `default_argument` unit is keyed under the entity, and
/// the operand unit of what that default argument met is keyed under the
/// `default_argument` unit. A name in an unevaluated operand of a written
/// type there (`sizeof(decltype(make(1)))`) is in neither tree nor in the
/// `default_argument` unit's own stream (it writes the type's canonical
/// form): only the operand unit at depth two shows that `make` now
/// resolves to another overload, so the flat side reads every depth.
#[test]
fn fr5_we_e2_a_derived_unit_two_levels_under_the_entity_decides() {
    on_walk_stack(|| {
        let body = "template<class T> int f(T, int a = sizeof(decltype(make(1)))) { return a; }\n\
                    int u = f(1);\n";
        let a_src = format!("int make(long);\n{body}");
        let b_src = format!("int make(long);\nint make(int);\n{body}");
        let inst = |v: &FlatTrees| {
            v.iter().find(|(n, _, d, ..)| n == "f" && d.is_some()).cloned().expect("f<int>")
        };
        let (_, ta, da, sa, sda) = inst(&flat_trees(&a_src));
        let (_, tb, db, sb, sdb) = inst(&flat_trees(&b_src));
        assert_eq!(holed_at_places(&ta, &[]), holed_at_places(&tb, &[]), "the tree is equal");
        // The `default_argument` unit and its operand unit.
        assert_eq!((sa.derived_len(), sb.derived_len()), (2, 2));
        assert_eq!(tree_verdict((&ta, &sa, &[]), (&tb, &sb, &[])), Verdict::DerivedDiffers);
        let (_, ta2, _, sa2, _) = inst(&flat_trees(&other_image(&a_src)));
        assert_eq!(tree_verdict((&ta, &sa, &[]), (&ta2, &sa2, &[])), Verdict::Aligned);
        // The body does not hold it: the definition tree is equal, and the
        // verdict with the definition's sides decides by the entity's
        // derived units still.
        let (da, db) = (da.unwrap(), db.unwrap());
        assert_eq!((sda.as_ref(), sdb.as_ref()), (sa.definition(), sb.definition()));
        assert_eq!(holed_at_places(&da, &[]), holed_at_places(&db, &[]));
        let v = def_verdict((&ta, &sa, &[]), (&tb, &sb, &[]), (&da, &[]), (&db, &[]));
        assert_eq!(v, Verdict::DerivedDiffers);
    });
}

/// SF-E1's reproduction (re-check e, `zz_e10`): in a lambda in a generic
/// lambda's requires-clause, the flat walk marks the call operator's unit
/// and its `definition` unit `undeclared_local`; the trees paired by those
/// keys take the key's cause (fix round 5), so the entity tree and the
/// definition tree of the call operator are indeterminate. The control, a
/// requires-clause with no inner lambda, is determinate throughout.
#[test]
fn fr5_sf_e1_a_tree_whose_key_is_indeterminate_is_indeterminate() {
    on_walk_stack(|| {
        let src = "int f() { return []<class T>(T a) \
                   requires ([] { return sizeof(T) > 0; }()) { return a; }(1); }\n";
        let ft = flat_trees(src);
        let undeclared =
            |t: &EntityTree| t.cause.is_some_and(|c| c.to_string().contains("undeclared_local"));
        // Every tree whose flat side is indeterminate is indeterminate.
        let mut defs = 0;
        for (name, t, d, s, sd) in &ft {
            if s.cause().is_some() {
                assert!(t.cause.is_some(), "{name}: flat {:?}, tree determinate", s.cause());
            }
            if let (Some(d), Some(sd)) = (d, sd)
                && sd.cause().is_some()
            {
                assert!(undeclared(d), "{name}: definition tree {:?}", d.cause);
                defs += 1;
            }
        }
        assert!(defs >= 1, "the call operator's definition tree is paired");
        assert!(ft.iter().filter(|(_, t, ..)| undeclared(t)).count() >= 1);
        let control =
            "int f() { return []<class T>(T a) requires (sizeof(T) > 0) { return a; }(1); }\n";
        for (name, t, d, s, sd) in &flat_trees(control) {
            assert!(t.cause.is_none() && s.cause().is_none(), "{name}");
            assert!(d.as_ref().is_none_or(|d| d.cause.is_none()), "{name}");
            assert!(sd.as_ref().is_none_or(|s| s.cause().is_none()), "{name}");
        }
    });
}

/// SF-E2's reproduction (re-check e, `zz_e15`): a spine built for the
/// declarator `xx` in `int xx, yy;` (64 padding statements, so the spine is
/// pruned) and located at the narrower range `x` is refused (rule (d) in
/// the spine path, at a childless node), so `int xx` against `int xz` is
/// never equal spine to spine.
#[test]
fn fr5_sf_e2_a_spine_located_narrower_than_its_build_place_refuses() {
    on_walk_stack(|| {
        use std::fmt::Write as _;
        let pad = (0..64).fold(String::new(), |mut p, i| {
            let _ = write!(p, "g2({i}); ");
            p
        });
        let a_src = format!("{FR5_PRE}void h() {{ int xx, yy; {pad}}}\n");
        let b_src = format!("{FR5_PRE}void h() {{ int xz, yy; {pad}}}\n");
        let a = nth_tree(&a_src, "h", 0).unwrap();
        let b = nth_tree(&b_src, "h", 0).unwrap();
        let build = fr5_place(&a_src, &a, "xx");
        let narrow = ByteRange::new(build.offset, 1);
        let spa = Spine::decode(&spine(&a, &[build]).unwrap().encode()).unwrap();
        let spb = Spine::decode(&spine(&b, &[build]).unwrap().encode()).unwrap();
        assert!(!spa.is_full_tree());
        assert_eq!(locate_in_tree(&a, narrow), Err(TreeError::Unaligned));
        assert!(locate_in_spine(&spa, narrow).is_err());
        let ha = holed_from_spine(&spa, a.t_root, a.a_root, &[narrow]);
        let hb = holed_from_spine(&spb, b.t_root, b.a_root, &[narrow]);
        assert!(ha.is_err() && hb.is_err(), "{ha:?} {hb:?}");
        // The control: at the place the spine was built for, both locate
        // and the holed digests differ (the second byte is inside it).
        let (ha, hb) = (
            holed_from_spine(&spa, a.t_root, a.a_root, &[build]),
            holed_from_spine(&spb, b.t_root, b.a_root, &[build]),
        );
        assert!(ha.is_ok() && hb.is_ok(), "{ha:?} {hb:?}");
    });
}

/// N-E1's reproduction (re-check e, `zz_d3`, `zz_d7`): `U u` in
/// `A<3>::g`, whose tree holds no body and no written parameter, located
/// to the empty run `[1..1)`; a non-empty range never locates to an empty
/// run now (rule (f)), in any tree of `g`.
#[test]
fn fr5_n_e1_a_parameter_of_a_member_template_of_a_specialisation_is_no_empty_run() {
    on_walk_stack(|| {
        for body in [
            "template<int N> struct A { template<class U> auto g(U u) -> decltype(f(u)) { return f(u); } };\nA<3> a3;\n",
            "template<int> struct B { using type = int; };\n\
             template<int N> struct A { template<class U> auto g(U u) -> typename B<N>::type { return f(u); } };\n\
             A<3> a3;\n",
        ] {
            let src = format!("int f(int);\n{body}");
            let mut seen = 0;
            for (name, t, _) in all_trees(&src, false) {
                if name != "g" {
                    continue;
                }
                seen += 1;
                let base = t.base_offset as usize;
                let Some(o) = src[base..].find("U u") else { continue };
                let r = ByteRange::new(o as u32, 3);
                let got = locate_in_tree(&t, r);
                assert!(
                    !matches!(got, Ok(Hole::ListRun { start, end, .. }) if start == end),
                    "`U u`: {got:?}"
                );
            }
            assert!(seen >= 2, "the member template and its specialisation's member");
        }
    });
}

/// SF-F1 (fix round 6, `08` §9.2, `spec/digest.md` §15.6): `edit_verdict`
/// ties each side's flat side to its image, and the two sides to each
/// other. Review f's `zz_f3` mis-pairings (the post flat side on both
/// sides, the pre flat side on both sides, another entity's flat side on
/// both sides, flat sides of two keys) gave `Aligned` or a verdict of the
/// wrong unit; each is refused by name now, as are an entity's flat side
/// with a definition tree, a definition side given on one side only, a
/// definition side whose flat side is not its entity's, and a spine whose
/// stated image is the post-image's.
#[test]
#[allow(clippy::too_many_lines)]
fn sf_f1_the_verdict_refuses_mispaired_sides() {
    on_walk_stack(|| {
        let a_src = "int make(long);\ndecltype(make(1)) f();\n";
        let b_src = "int make(long);\nint make(int);\ndecltype(make(1)) f();\n";
        let fa = flat_trees(a_src);
        let fb = flat_trees(b_src);
        let named = |v: &FlatTrees, n: &str| v.iter().find(|(x, ..)| x == n).cloned().unwrap();
        let (_, ta, _, sa, _) = named(&fa, "f");
        let (_, tb, _, sb, _) = named(&fb, "f");
        let (_, _, _, other, _) = named(&fa, "make");
        let (_, _, _, other_b, _) = named(&fb, "make");
        assert_ne!(ta.image, tb.image, "two images");
        assert_eq!(sa.image(), ta.image);
        assert_eq!(sa.ident(), ta.ident);
        assert_eq!(sa.ident().kind, TreeKind::Entity);
        let v = |x: &FlatSide, y: &FlatSide| {
            edit_verdict(
                &Side { image: Image::Tree(&ta), places: &[], flat: x, definition: None },
                &Side { image: Image::Tree(&tb), places: &[], flat: y, definition: None },
            )
        };
        let mis = |m| Verdict::Refused(Refusal::Mispaired(m));
        assert_eq!(v(&sa, &sb), Verdict::DerivedDiffers, "honest");
        assert_eq!(v(&sb, &sb), mis(Mispair::Image), "the post flat side on both sides");
        assert_eq!(v(&sa, &sa), mis(Mispair::Image), "the pre flat side on both sides");
        assert_eq!(v(&other, &other_b), mis(Mispair::Owner), "another entity's on both sides");
        assert_eq!(v(&other, &other), mis(Mispair::Owner), "another entity's, one image");
        assert_eq!(v(&sa, &other_b), mis(Mispair::Keys), "pre f, post make");
        assert_eq!(v(&other, &sb), mis(Mispair::Keys), "pre make, post f");
        // A spine pre-image whose caller states the post-image's id.
        let sp = spine(&ta, &[]).unwrap();
        let pre = |image| Side {
            image: Image::Spine { spine: &sp, t_root: ta.t_root, a_root: ta.a_root, image },
            places: &[],
            flat: &sa,
            definition: None,
        };
        let post = Side { image: Image::Tree(&tb), places: &[], flat: &sb, definition: None };
        assert_eq!(edit_verdict(&pre(ta.image), &post), Verdict::DerivedDiffers);
        assert_eq!(edit_verdict(&pre(tb.image), &post), mis(Mispair::Image));
        // Re-check g's `zz_g1` (SF-G1), each of which gave `Aligned`:
        // (1) the whole post side, tree and flat side, given as both sides;
        assert_eq!(edit_verdict(&post, &post), mis(Mispair::SameImage), "g1 call 1");
        // (2) the pre spine with the post flat side, the post tree's image
        // stated on the spine;
        let on_spine = |flat, image| Side {
            image: Image::Spine { spine: &sp, t_root: ta.t_root, a_root: ta.a_root, image },
            places: &[],
            flat,
            definition: None,
        };
        assert_eq!(
            edit_verdict(&on_spine(&sb, tb.image), &post),
            mis(Mispair::SameImage),
            "g1 call 2"
        );
        // (3) the same, the image read off the post flat side.
        assert_eq!(
            edit_verdict(&on_spine(&sb, sb.image()), &post),
            mis(Mispair::SameImage),
            "g1 call 3"
        );
        // A spine whose identity is altered fails its `a_root` (the spine's
        // owner and kind are authenticated, `auth_root`).
        let mut forged = sp.clone();
        forged.ident.kind = TreeKind::Definition;
        let s = Side {
            image: Image::Spine {
                spine: &forged,
                t_root: ta.t_root,
                a_root: ta.a_root,
                image: ta.image,
            },
            places: &[],
            flat: &sa,
            definition: None,
        };
        assert_eq!(edit_verdict(&s, &post), mis(Mispair::Kind));
        // The identity is bound by `a_root`: a spine whose owner or kind is
        // altered fails its check, whatever the verdict's pairing says.
        assert_eq!(
            holed_from_spine(&forged, ta.t_root, ta.a_root, &[]),
            Err(TreeError::AuthRootMismatch)
        );
        let mut forged = sp.clone();
        forged.ident.owner = other.ident().owner;
        assert_eq!(
            holed_from_spine(&forged, ta.t_root, ta.a_root, &[]),
            Err(TreeError::AuthRootMismatch)
        );
        let mut forged = sp.clone();
        forged.ident.owner = None;
        assert_eq!(
            holed_from_spine(&forged, ta.t_root, ta.a_root, &[]),
            Err(TreeError::AuthRootMismatch)
        );
        assert_eq!(ta.a_root, auth_root(&ta.ident, &ta.root.a_digest));
        assert!(holed_from_spine(&sp, ta.t_root, ta.a_root, &[]).is_ok());

        // Definition sides: an instantiation, whose body is its definition
        // tree's.
        let body = "template<class U> int f(U) { decltype(make(1)) x = 0; return x; }\n\
                    int u = f(1);\n";
        let (a_src, b_src) = (
            format!("int make(long);\n{body}"),
            format!("int make(long);\nint make(int);\n{body}"),
        );
        let fa = flat_trees(&a_src);
        let fb = flat_trees(&b_src);
        let inst = |v: &FlatTrees| v.iter().find(|(n, _, d, ..)| n == "f" && d.is_some()).cloned();
        let (_, ta, da, sa, _) = inst(&fa).unwrap();
        let (_, tb, db, sb, _) = inst(&fb).unwrap();
        let (da, db) = (da.unwrap(), db.unwrap());
        let (dsa, dsb) = (sa.definition().unwrap(), sb.definition().unwrap());
        assert_eq!(da.ident, dsa.ident());
        assert_eq!(dsa.ident(), TreeIdent { owner: ta.ident.owner, kind: TreeKind::Definition });
        let d = |t, f| Side { image: Image::Tree(t), places: &[], flat: f, definition: None };
        let e = |t, f, def| Side { image: Image::Tree(t), places: &[], flat: f, definition: def };
        let (dpa, dpb) = (d(&da, dsa), d(&db, dsb));
        assert_eq!(
            edit_verdict(&e(&ta, &sa, Some(&dpa)), &e(&tb, &sb, Some(&dpb))),
            Verdict::DerivedDiffers,
            "honest, with definition sides"
        );
        // An entity's flat side with a definition tree, on the entity's
        // side: the kinds differ.
        assert_eq!(
            edit_verdict(&e(&da, &sa, None), &e(&db, &sb, None)),
            mis(Mispair::Kind),
            "the entity's flat sides with the definition trees"
        );
        // The definition's flat sides as the entity's: the kind again.
        assert_eq!(
            edit_verdict(&d(&da, dsa), &d(&db, dsb)),
            mis(Mispair::Kind),
            "definitions as entities"
        );
        // The definition's flat sides with the entity trees: the flat
        // side's kind (the trees are of the place's kind).
        assert_eq!(
            edit_verdict(&d(&ta, dsa), &d(&tb, dsb)),
            mis(Mispair::Kind),
            "definition flat sides with the entity trees"
        );
        // A definition side whose tree is the entity's tree.
        let (wpa, wpb) = (d(&ta, dsa), d(&tb, dsb));
        assert_eq!(
            edit_verdict(&e(&ta, &sa, Some(&wpa)), &e(&tb, &sb, Some(&wpb))),
            mis(Mispair::Kind),
            "a definition side with the entity tree"
        );
        // A definition side on one side only.
        assert_eq!(
            edit_verdict(&e(&ta, &sa, Some(&dpa)), &e(&tb, &sb, None)),
            mis(Mispair::Definition),
            "pre only"
        );
        assert_eq!(
            edit_verdict(&e(&ta, &sa, None), &e(&tb, &sb, Some(&dpb))),
            mis(Mispair::Definition),
            "post only"
        );
        // A definition side whose flat side is the entity's own.
        let (xa, xb) = (d(&da, &sa), d(&db, &sb));
        assert_eq!(
            edit_verdict(&e(&ta, &sa, Some(&xa)), &e(&tb, &sb, Some(&xb))),
            mis(Mispair::Definition),
            "the entity's flat side as the definition's"
        );
        // The definition sides swapped: each is of the other image.
        assert_eq!(
            edit_verdict(&e(&ta, &sa, Some(&dpb)), &e(&tb, &sb, Some(&dpa))),
            mis(Mispair::Definition),
            "swapped definition sides"
        );
        // The post-image's definition flat side on the pre definition tree.
        let ya = d(&da, dsb);
        assert_eq!(
            edit_verdict(&e(&ta, &sa, Some(&ya)), &e(&tb, &sb, Some(&dpb))),
            mis(Mispair::Definition),
            "the post definition flat side on the pre definition tree"
        );
        // A definition side that holds a definition side of its own.
        let nested = e(&da, dsa, Some(&dpa));
        assert_eq!(
            edit_verdict(&e(&ta, &sa, Some(&nested)), &e(&tb, &sb, Some(&dpb))),
            mis(Mispair::Definition),
            "a nested definition side"
        );
    });
}

/// `src` with an edit outside every entity (a comment at the end): another
/// image whose trees and flat units are `src`'s. A verdict's control (one
/// side against itself) pairs `src` with this, since one image on both
/// sides is refused (`Mispair::SameImage`, WP-185 closing commit).
fn other_image(src: &str) -> String {
    format!("{src}// an edit outside every entity\n")
}

/// The entity `f` of `v`, its tree and flat side.
fn f_side(v: &FlatTrees) -> (EntityTree, FlatSide) {
    let (_, t, _, f, _) = v.iter().find(|(n, ..)| n == "f").cloned().unwrap();
    (t, f)
}

/// SF-G1's variants (WP-185 closing commit): every way the implementer
/// found of giving the verdict one image on both sides is refused by
/// `Mispair::SameImage`: the post-image walked twice (two parses of the
/// same bytes, so two `FlatUnits` and two trees), a spine with the second
/// walk's flat side and its own image stated, and the whole post side with
/// its definition side given as both sides.
#[test]
fn sf_g1_variants_one_image_on_both_sides_is_refused() {
    on_walk_stack(|| {
        let mis = |m| Verdict::Refused(Refusal::Mispaired(m));
        let side = |t, f| Side { image: Image::Tree(t), places: &[], flat: f, definition: None };
        let a_src = "int make(long);\ndecltype(make(1)) f();\n";
        let b_src = "int make(long);\nint make(int);\ndecltype(make(1)) f();\n";
        let (ta, sa) = f_side(&flat_trees(a_src));
        let (tb, sb) = f_side(&flat_trees(b_src));
        let (tb2, sb2) = f_side(&flat_trees(b_src));
        assert_eq!(edit_verdict(&side(&ta, &sa), &side(&tb, &sb)), Verdict::DerivedDiffers);
        assert_eq!(tb2.image, tb.image, "one image, walked twice");
        assert_eq!(
            edit_verdict(&side(&tb2, &sb2), &side(&tb, &sb)),
            mis(Mispair::SameImage),
            "the post-image walked twice"
        );
        let sp = spine(&ta, &[]).unwrap();
        let pre = Side {
            image: Image::Spine {
                spine: &sp,
                t_root: ta.t_root,
                a_root: ta.a_root,
                image: sb2.image(),
            },
            places: &[],
            flat: &sb2,
            definition: None,
        };
        assert_eq!(
            edit_verdict(&pre, &side(&tb, &sb)),
            mis(Mispair::SameImage),
            "a spine with the second walk's flat side and image"
        );
        // With definition sides: an instantiation's.
        let body = "template<class U> int f(U) { decltype(make(1)) x = 0; return x; }\n\
                    int u = f(1);\n";
        let fb = flat_trees(&format!("int make(long);\nint make(int);\n{body}"));
        let (_, tb, db, sb, _) =
            fb.iter().find(|(n, _, d, ..)| n == "f" && d.is_some()).cloned().unwrap();
        let db = db.unwrap();
        let dpb = side(&db, sb.definition().unwrap());
        let post = Side { image: Image::Tree(&tb), places: &[], flat: &sb, definition: Some(&dpb) };
        assert_eq!(edit_verdict(&post, &post), mis(Mispair::SameImage), "with definition sides");
    });
}

/// SF-G1's residual (WP-185 closing commit, parked): a pre side taken from
/// another translation unit's walk. Each image differs from the post's, so
/// `SameImage` does not fire, and the verdict gives `Aligned` where the
/// honest pairing gives `DerivedDiffers`:
/// - the post bytes under another command line (`-D UNUSED=1`: the
///   `<built-in>` buffer differs);
/// - another main file (`x.cpp`) that includes the same header and
///   declares what the post-image declares;
/// - the same, through a spine with that TU's flat side and image stated.
///
/// The verdict cannot bind a pre side to a post side by itself: a pre side
/// with the post's main file and command line and another header's bytes
/// is an honest header edit's pre-image as far as any image identity can
/// tell. Binding them is the caller's, and the first caller brings the
/// Fable revisit of how callers pair the verdict's inputs; this test is its
/// input, and holds once that design lands.
#[test]
#[ignore = "needs: the revisit of how callers pair the verdict's inputs (WP-185 closing commit and park)"]
fn sf_g1_residual_a_pre_side_of_another_tu_is_refused() {
    on_walk_stack(|| {
        let side = |t, f| Side { image: Image::Tree(t), places: &[], flat: f, definition: None };
        let refused = |v: Verdict| matches!(v, Verdict::Refused(Refusal::Mispaired(_)));
        let a_src = "int make(long);\ndecltype(make(1)) f();\n";
        let b_src = "int make(long);\nint make(int);\ndecltype(make(1)) f();\n";
        let (ta, sa) = f_side(&flat_trees(a_src));
        let (tb, sb) = f_side(&flat_trees(b_src));
        assert_eq!(edit_verdict(&side(&ta, &sa), &side(&tb, &sb)), Verdict::DerivedDiffers);
        let (td, sd) = f_side(&flat_trees_of(&[("main.cpp", b_src)], "main.cpp", &["UNUSED=1"]));
        assert_ne!(td.image, tb.image);
        let v = edit_verdict(&side(&td, &sd), &side(&tb, &sb));
        assert!(refused(v), "the post bytes under another command line as pre: {v:?}");

        let h = "decltype(make(1)) f();\n";
        let y_pre = "int make(long);\n#include \"h.h\"\n";
        let y_post = "int make(long);\nint make(int);\n#include \"h.h\"\n";
        let x = "int make(long);\nint make(int);\n#include \"h.h\"\nint other;\n";
        let (tya, sya) = f_side(&flat_trees_of(&[("y.cpp", y_pre), ("h.h", h)], "y.cpp", &[]));
        let (tyb, syb) = f_side(&flat_trees_of(&[("y.cpp", y_post), ("h.h", h)], "y.cpp", &[]));
        let (tx, sx) = f_side(&flat_trees_of(&[("x.cpp", x), ("h.h", h)], "x.cpp", &[]));
        assert_eq!(edit_verdict(&side(&tya, &sya), &side(&tyb, &syb)), Verdict::DerivedDiffers);
        let v = edit_verdict(&side(&tx, &sx), &side(&tyb, &syb));
        assert!(refused(v), "another TU of the header as pre: {v:?}");
        let sp = spine(&tya, &[]).unwrap();
        let pre = Side {
            image: Image::Spine {
                spine: &sp,
                t_root: tya.t_root,
                a_root: tya.a_root,
                image: sx.image(),
            },
            places: &[],
            flat: &sx,
            definition: None,
        };
        let v = edit_verdict(&pre, &side(&tyb, &syb));
        assert!(refused(v), "a spine with another TU's flat side: {v:?}");
    });
}

/// A multi-place case of fix round 6: (case, a text in the tree's root
/// that picks the smallest tree holding it, `e`ntity or `d`efinition tree,
/// side A, A's places, side B, B's places, the verdict of
/// [`fr5_verdict`]).
type Fr6Multi = (
    &'static str,
    &'static str,
    char,
    &'static str,
    &'static [&'static str],
    &'static str,
    &'static [&'static str],
    char,
);

/// The smallest tree (entity or definition) of `src` whose root holds `needle`.
fn fr6_pick(src: &str, needle: &str, which: char) -> Option<EntityTree> {
    let at = src.find(needle)? as u32;
    let mut best: Option<(u32, EntityTree)> = None;
    for (_, e, d) in all_trees(src, false) {
        let Some(t) = (if which == 'd' { d } else { Some(e) }) else { continue };
        let Some((lo, hi)) = t.root.extent.map(|x| (x.offset, x.end())).or(t.root.bounds) else {
            continue;
        };
        let (lo, hi) = (t.base_offset + lo, t.base_offset + hi);
        if lo <= at && at + needle.len() as u32 <= hi && best.as_ref().is_none_or(|b| hi - lo < b.0)
        {
            best = Some((hi - lo, t));
        }
    }
    best.map(|(_, t)| t)
}

/// Runs fix round 6's multi-place cases: each case's [`fr5_verdict`] is its
/// `want`.
fn fr6_multi(cases: &[Fr6Multi]) {
    on_walk_stack(|| {
        let mut bad = Vec::new();
        let mut report = Vec::new();
        for &(case, needle, which, a_body, a_pl, b_body, b_pl, want) in cases {
            let a_src = format!("{FR5_PRE}{a_body}");
            let b_src = format!("{FR5_PRE}{b_body}");
            let a = fr6_pick(&a_src, needle, which).unwrap_or_else(|| panic!("{case}: A"));
            let b = fr6_pick(&b_src, needle, which).unwrap_or_else(|| panic!("{case}: B"));
            if a.cause.is_some() || b.cause.is_some() {
                bad.push(format!("{case}: indeterminate {:?} {:?}", a.cause, b.cause));
                continue;
            }
            let pa: Vec<ByteRange> = a_pl.iter().map(|p| fr5_place(&a_src, &a, p)).collect();
            let pb: Vec<ByteRange> = b_pl.iter().map(|p| fr5_place(&b_src, &b, p)).collect();
            let v = fr5_verdict(&a, &b, &pa, &pb);
            report.push(format!("{case}: {v}"));
            if v != want {
                bad.push(format!("{case}: {v}, want {want}"));
            }
        }
        println!("{}", report.join("\n"));
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    });
}

/// SF-F2 (fix round 6, §15.5 rule e): a run's interior children are
/// checked as its ends are. Review f's `zz_f1` shapes: an implicit child
/// between two written ones (an implicit base or member initialiser in a
/// constructor's initialiser list, out of line and inline; a designated
/// initialiser list with an omitted member) has an extent that is not
/// inside the range (the constructor's name, the list's `}`), so the run is
/// refused; checking only the run's ends swallowed it, and the change of
/// `S`'s constructor (which the implicit child calls) was hidden.
#[test]
fn sf_f2_a_runs_interior_implicit_children_are_checked() {
    macro_rules! both {
        ($rest:literal) => {
            (concat!("struct S { S(); };\n", $rest), concat!("struct S { S(int = 0); };\n", $rest))
        };
    }
    let base = both!(
        "struct B1 { B1(int); };\nstruct D : B1, S { int x; D(); };\nD::D() : B1(1), x(2) {}\n"
    );
    let member = both!("struct D { int a; S s; int c; D(); };\nD::D() : a(1), c(3) {}\n");
    let inline = both!("struct D { int a; S s; int c; D() : a(1), c(3) {} };\n");
    let desig = both!("struct P { int a; S s; int c; };\nP h() { return {.a = 1, .c = 3}; }\n");
    let cases: &[Fr6Multi] = &[
        (
            "ctor-init-implicit-base-between",
            "D::D() :",
            'e',
            base.0,
            &["B1(1), x(2)"],
            base.1,
            &["B1(1), x(2)"],
            'R',
        ),
        (
            "ctor-init-implicit-member-between",
            "D::D() :",
            'e',
            member.0,
            &["a(1), c(3)"],
            member.1,
            &["a(1), c(3)"],
            'R',
        ),
        (
            "ctor-init-implicit-member-between-inline",
            "D() :",
            'e',
            inline.0,
            &["a(1), c(3)"],
            inline.1,
            &["a(1), c(3)"],
            'R',
        ),
        (
            "designated-omitted-member",
            "P h()",
            'e',
            desig.0,
            &[".a = 1, .c = 3"],
            desig.1,
            &[".a = 1, .c = 3"],
            'R',
        ),
        (
            "designated-omitted-member-inner",
            "P h()",
            'e',
            desig.0,
            &["1, .c = 3"],
            desig.1,
            &["1, .c = 3"],
            'R',
        ),
    ];
    fr6_multi(cases);
}

/// SF-F3 (fix round 6, §15.6's group fold): a tag defined in a declarator
/// group's prefix is skipped by the fold, and the specifiers it does not
/// hold (cv, storage, a pointer's cv) are hashed into the group's own
/// stream. Review f's `zz_f10` shapes: the change is in such a specifier,
/// with holes on every declarator; the tree differs. Folding from the tag
/// (the first declarator taken as the tag) hid it.
#[test]
fn sf_f3_a_tag_in_a_groups_prefix_leaves_its_specifiers_hashed() {
    let two_a: &[&str] = &["a{}", "b{}"];
    let cases: &[Fr6Multi] = &[
        (
            "tag-prefix-const",
            "void h()",
            'e',
            "void h() { struct L { int m; } const a{}, b{}; }\n",
            two_a,
            "void h() { struct L { int m; } a{}, b{}; }\n",
            two_a,
            'D',
        ),
        (
            "tag-prefix-static",
            "void h()",
            'e',
            "void h() { static struct L { int m; } a{}, b{}; }\n",
            two_a,
            "void h() { struct L { int m; } a{}, b{}; }\n",
            two_a,
            'D',
        ),
        (
            "tag-prefix-volatile-ptr",
            "void h()",
            'e',
            "void h() { struct L { int m; } volatile *a = 0, *b = 0; }\n",
            &["*a = 0", "*b = 0"],
            "void h() { struct L { int m; } *a = 0, *b = 0; }\n",
            &["*a = 0", "*b = 0"],
            'D',
        ),
        (
            "enum-prefix-const",
            "void h()",
            'e',
            "void h() { enum E { x, y } const a = x, b = y; }\n",
            &["a = x", "b = y"],
            "void h() { enum E { x, y } a = x, b = y; }\n",
            &["a = x", "b = y"],
            'D',
        ),
    ];
    fr6_multi(cases);
}

/// SF-F1 (fix round 6): a tree's image is [`image_id`] of its input, the
/// same for two parses of the same bytes and different for other bytes,
/// and the flat walk's sides carry the same id.
#[test]
fn sf_f1_a_trees_image_is_the_image_id_of_its_input() {
    let image_of = |src: &str| -> (Digest, Vec<Digest>) {
        let files = [("main.cpp", src)];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        on_walk_stack(|| {
            parse_with_tables(&snippet, &Extra::default(), |p| {
                let path =
                    |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let id = image_id(&input);
                let trees = with_ctx(p, |c| {
                    let ents: Vec<DeclId> = c.entities();
                    ents.into_iter().map(|e| c.entity_tree(e).image).collect()
                });
                (id, trees)
            })
            .expect("snippet parses")
        })
    };
    let src = "int g(int);\nint h() { return g(1); }\n";
    let (a, ta) = image_of(src);
    let (a2, _) = image_of(src);
    let (b, tb) = image_of("int g(int);\nint h() { return g(2); }\n");
    assert_eq!(a, a2);
    assert_ne!(a, b);
    assert!(!ta.is_empty() && ta.iter().all(|&t| t == a), "{ta:?}");
    assert!(!tb.is_empty() && tb.iter().all(|&t| t == b));
    let fa = flat_trees(src);
    assert!(fa.iter().all(|(_, t, _, s, _)| s.image() == a && t.image == a));
}

/// §15.5 rule (g) (fix round 6) on real trees: a `goto`'s extent (its
/// label and `;` are found by a byte scan) is never a hole, nor a run's
/// end; a gap in a constructor's initialiser list (its extent is the union
/// of its initialisers', whose closing brackets are scanned) is refused.
/// The neighbouring ranges Kiln bounds stay holes.
#[test]
fn rule_g_a_gotos_extent_and_a_ctor_init_lists_gaps_are_never_holes() {
    on_walk_stack(|| {
        let src = "void h();\nvoid f() { h(); goto out; out: return; }\n";
        let t = tree_of_fn(src, "f");
        for r in [rel_range_of(src, &t, "goto out;"), rel_range_of(src, &t, "h(); goto out;")] {
            assert_eq!(locate_in_tree(&t, r), Err(TreeError::Unaligned), "{r:?}");
            assert_eq!(holed_at_places(&t, &[r]), Err(TreeError::Unaligned), "{r:?}");
            let sp = spine(&t, &[t.root.extent.unwrap().range()]).unwrap();
            assert!(locate_in_spine(&sp, r).is_err(), "{r:?} via the spine");
        }
        assert!(locate_in_tree(&t, rel_range_of_nth(src, &t, "h()", 1)).is_ok());

        let src = "struct S { int m; int n; S() : m(1), n(2) {} };\n";
        let t = parse_cpp(src, "c++20", |p| with_ctx(p, |c| c.entity_tree(find_ctor(p.ast))));
        let gap = ByteRange::new(rel_range_of(src, &t, "n(2)").offset, 0);
        assert_eq!(locate_in_tree(&t, gap), Err(TreeError::Unaligned));
        assert_eq!(holed_at_places(&t, &[gap]), Err(TreeError::Unaligned));
        let sp = spine(&t, &[t.root.extent.unwrap().range()]).unwrap();
        assert!(locate_in_spine(&sp, gap).is_err(), "via the spine");
        // A run over both initialisers ends at a scanned bracket: refused;
        // the argument `2` is a hole.
        let run = rel_range_of(src, &t, "m(1), n(2)");
        assert_eq!(locate_in_tree(&t, run), Err(TreeError::Unaligned));
        assert!(locate_in_tree(&t, rel_range_of(src, &t, "2")).is_ok());
    });
}

/// Fix round 6, `specs_end` (§15.1): a declarator group's shared prefix is
/// folded into its statement from the first declarator only. So a hole
/// over a later declarator hides that declarator's own facts and nothing
/// else (an edit of its derivation aligns), while an edit of the first
/// declarator's own facts reads as a difference (the fold takes them,
/// fail-closed). Folding every declarator would refuse the first.
#[test]
fn specs_end_a_later_declarators_hole_hides_only_its_own_facts() {
    on_walk_stack(|| {
        let holed_of = |src: &str, place: &str| {
            let t = tree_of_fn(src, "h");
            let r = rel_range_of(src, &t, place);
            (t.t_root, holed_at_places(&t, &[r]).unwrap())
        };
        let a = "void h() { int a = 1, b = 2; }\n";
        let (ta, ha) = holed_of(a, "b = 2");
        let (tb, hb) = holed_of("void h() { int a = 1, *b = 0; }\n", "*b = 0");
        assert_ne!(ta, tb);
        assert_eq!(ha, hb, "a later declarator's hole");
        let (_, ha) = holed_of(a, "a = 1");
        let (_, hb) = holed_of("void h() { int *a = 0, b = 2; }\n", "*a = 0");
        assert_ne!(ha, hb, "the first declarator's own facts are the group's");
    });
}

/// Kiln's root set distinguishes a failed substitution attempt from
/// recovery in the body of a function. No Slip-side trial classification.
#[test]
fn wp478_only_reachable_recovery_poisons_the_unit() {
    let cases = [
        (
            "template<class T> auto end(T &x) -> decltype(x.end()); void end(...); void test() { int a; end(a); }",
            false,
        ),
        (
            "template<class T> auto end(T &x) -> decltype(x.end()); template<class T> T *end(T (&x)[2]) { return x+2; } void test() { int a[2]; end(a); }",
            false,
        ),
        ("int test(int x) { return x.no_such_method(); }", true),
    ];
    on_walk_stack(|| {
        for (src, error) in cases {
            let source = format!("{src}\nint untouched() {{ return 1; }}");
            let files = [("main.cpp", source.as_str())];
            let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++17" };
            parse_with_tables(&snippet, &Extra::default(), |p| {
                assert_eq!(p.errors > 0, error, "{src}");
                let live = p.ast.reachable_exprs();
                let mut found = false;
                for (i, &reachable) in live.iter().enumerate().skip(1) {
                    let n = p.ast.exprs.get(ExprId::new(i as u32));
                    if n.kind() == ExprKind::RecoveryExpr {
                        found = true;
                        assert_eq!(reachable, error, "{src}");
                    }
                }
                assert!(found, "{src}");
                with_ctx(p, |ctx| {
                    let tree = ctx.entity_tree(find_fn(p.ast, "untouched"));
                    assert_eq!(tree.cause.is_some(), error, "{src}");
                });
            })
            .unwrap();
        }
    });
}
