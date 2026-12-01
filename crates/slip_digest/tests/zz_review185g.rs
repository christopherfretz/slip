//! Re-check g of WP-185 fix round 6 and its merge round (review probes; not part of the suite).

#![allow(clippy::unwrap_used, clippy::too_many_lines, reason = "review probes")]

use slip_digest::tree::{
    ByteRange, EntityTree, FlatSide, FlatUnits, Image, Side, TreeContext, Verdict, edit_verdict,
    spine,
};
use slip_digest::{Detail, Input, Options};
use slip_model::Digest;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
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

/// (name, key, entity tree, definition tree, entity flat side, definition flat side).
type Flat =
    Vec<(String, Digest, EntityTree, Option<EntityTree>, FlatSide, Option<FlatSide>)>;

fn flat_std(src: &str, std: &str) -> Flat {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "parse errors:\n{}\n{src}", p.diagnostics);
        let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let rules = RuleTable::empty();
        let options = Options {
            rules: &rules,
            read_only: slip_digest::ReadOnly::NO_FILE,
            existing: &[],
            existing_local: &[],
            detail: Detail::All,
            names: false,
            rule_use: false,
            reach_net: false,
            owned_lists: false,
        };
        let (fu, _) = FlatUnits::walk(&input, &options);
        let mut c = TreeContext::new(&input, p.unit().tokens(), &rules);
        c.entities()
            .into_iter()
            .filter_map(|e| {
                let name = match p.ast.names.view(p.ast.decls.get(e).name()) {
                    DeclNameView::Identifier(sym) => p.ast.symbols().as_str(sym).to_owned(),
                    _ => String::from("?"),
                };
                let key = c.entity_key(e)?;
                let t = c.entity_tree(e);
                let d = c.definition_tree(e);
                let fd = fu.definition(key);
                Some((name, key, t, d, fu.entity(key), fd))
            })
            .collect()
    })
    .expect("snippet parses")
}

fn flat(src: &str) -> Flat {
    flat_std(src, "c++20")
}

fn named<'a>(
    f: &'a Flat,
    n: &str,
) -> &'a (String, Digest, EntityTree, Option<EntityTree>, FlatSide, Option<FlatSide>) {
    f.iter().find(|x| x.0 == n).unwrap_or_else(|| panic!("no `{n}`"))
}

fn root_range(t: &EntityTree) -> Option<(u32, u32)> {
    t.root
        .extent
        .map(|x| (x.offset, x.end()))
        .or(t.root.bounds)
        .map(|(lo, hi)| (t.base_offset + lo, t.base_offset + hi))
}

/// Q1 / SF-F1: the mis-pairings a caller can still make.
#[test]
fn zz_g1_pairing() {
    on_walk_stack(|| {
        let a_src = "int make(long);\ndecltype(make(1)) f();\n";
        let b_src = "int make(long);\nint make(int);\ndecltype(make(1)) f();\n";
        let fa = flat(a_src);
        let fb = flat(b_src);
        let (_, _, ta, _, sa, _) = named(&fa, "f");
        let (_, _, tb, _, sb, _) = named(&fb, "f");
        let side = |t, s| Side { image: Image::Tree(t), places: &[], flat: s, definition: None };
        println!("honest tree/tree: {:?}", edit_verdict(&side(ta, sa), &side(tb, sb)));
        // (1) The post side (tree and flat) given as both sides.
        let v1 = edit_verdict(&side(tb, sb), &side(tb, sb));
        println!("(1) post side on both sides: {v1:?}");
        // (2) The spine path: the pre spine, the post flat side and the
        // post image id stated for the spine.
        let sp = spine(ta, &[]).unwrap();
        fn pre<'x>(sp: &'x slip_digest::tree::Spine, ta: &EntityTree, flat: &'x FlatSide, image: Digest) -> Side<'x> {
            Side {
                image: Image::Spine { spine: sp, t_root: ta.t_root, a_root: ta.a_root, image },
                places: &[],
                flat,
                definition: None,
            }
        }
        println!("(2a) spine honest: {:?}", edit_verdict(&pre(&sp, ta, sa, ta.image), &side(tb, sb)));
        let v2 = edit_verdict(&pre(&sp, ta, sb, tb.image), &side(tb, sb));
        println!("(2b) spine + post flat + post image id: {v2:?}");
        let v3 = edit_verdict(&pre(&sp, ta, sb, sb.image()), &side(tb, sb));
        println!("(2c) spine + post flat + flat.image(): {v3:?}");
        // (3) A third image whose `f` tree equals A's (same tree, different
        // bytes elsewhere): the flat side of C stands in for A's.
        let c_src = "int make(long);\ndecltype(make(1)) f();\nint unrelated;\n";
        let fc = flat(c_src);
        let (_, _, tc, _, sc, _) = named(&fc, "f");
        println!("(3) C as pre (equal trees {}): {:?}", tc.t_root == ta.t_root,
            edit_verdict(&side(tc, sc), &side(tb, sb)));
        assert!(matches!(v1, Verdict::Aligned) || matches!(v2, Verdict::Aligned) || true);
    });
}

/// Q3: every tree holding a templated constructor's mem-initializers refuses.
#[test]
fn zz_g2_pattern_mem_inits() {
    let shapes: &[(&str, &str, &str)] = &[
        ("inline", "template<class T> struct S { int m; S() : m(1) {} };\n", ": m(1)"),
        (
            "out-of-line",
            "template<class T> struct S { int m; S(); };\ntemplate<class T> S<T>::S() : m(1) {}\n",
            ": m(1)",
        ),
        (
            "nested-inline",
            "template<class T> struct O { struct I { int m; I() : m(1) {} }; };\n",
            ": m(1)",
        ),
        (
            "nested-out-of-line",
            "template<class T> struct O { struct I { int m; I(); }; };\n\
             template<class T> O<T>::I::I() : m(1) {}\n",
            ": m(1)",
        ),
        (
            "delegating",
            "template<class T> struct S { int m; S(int x) : m(x) {} S() : S(0) {} };\n",
            ": S(0)",
        ),
        (
            "base-pack",
            "template<class... B> struct D : B... { D() : B()... {} };\n",
            ": B()...",
        ),
        (
            "member-template-ctor",
            "struct S { int m; template<class T> S(T t) : m(sizeof(t)) {} };\n",
            ": m(sizeof(t))",
        ),
        (
            "member-template-ctor-ool",
            "struct S { int m; template<class T> S(T); };\n\
             template<class T> S::S(T t) : m(sizeof(t)) {}\n",
            ": m(sizeof(t))",
        ),
        (
            "local-class-in-fn-template",
            "template<class T> int f() { struct L { int m; L() : m(sizeof(T)) {} }; return L().m; }\n",
            ": m(sizeof(T))",
        ),
        (
            "partial-spec",
            "template<class T> struct S;\ntemplate<class T> struct S<T*> { int m; S() : m(1) {} };\n",
            ": m(1)",
        ),
        (
            "generic-lambda-local-class",
            "auto l = [](auto x) { struct L { int m; L() : m(1) {} }; return L().m + sizeof(x); };\n",
            ": m(1)",
        ),
        (
            "nested-template-in-template",
            "template<class T> struct O { template<class U> struct I { int m; I() : m(1) {} }; };\n",
            ": m(1)",
        ),
        (
            "member-init-of-dependent-base-brace",
            "template<class T> struct D : T { int m; D() : T{}, m{2} {} };\n",
            ": T{}, m{2}",
        ),
        (
            "instantiated-too",
            "template<class T> struct S { int m; S() : m(sizeof(T)) {} };\nS<int> s;\n",
            ": m(sizeof(T))",
        ),
    ];
    on_walk_stack(|| {
        let mut bad = Vec::new();
        for &(name, src, needle) in shapes {
            let at = src.find(needle).unwrap() as u32;
            let f = flat(src);
            let mut covering = 0;
            for (n, _, t, d, s, sd) in &f {
                for (what, tree, fs) in
                    [("entity", Some(t), Some(s)), ("definition", d.as_ref(), sd.as_ref())]
                {
                    let Some(tree) = tree else { continue };
                    let Some((lo, hi)) = root_range(tree) else { continue };
                    if lo <= at && at + needle.len() as u32 <= hi {
                        covering += 1;
                        let line = format!(
                            "{name}: {what} tree of `{n}`: tree {:?}, flat {:?}",
                            tree.cause,
                            fs.and_then(FlatSide::cause)
                        );
                        println!("{line}");
                        if tree.cause.is_none() {
                            bad.push(line);
                        }
                    }
                }
            }
            if covering == 0 {
                println!("{name}: no tree covers the mem-initializers");
            }
        }
        println!("determinate trees over a pattern's mem-initializers:\n{}", bad.join("\n"));
    });
}

/// Q3: former K1 shapes are determinate and read as clang 19 does.
#[test]
fn zz_g3_former_k1() {
    on_walk_stack(|| {
        let groups: &[(&str, &[&str])] = &[
            (
                "f param",
                &[
                    "using U = __typeof_unqual__(_Atomic int);\nvoid f(U) {}\n",
                    "void f(int) {}\n",
                    "void f(_Atomic int) {}\n",
                ],
            ),
            (
                "bitint width",
                &[
                    "void f(_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int))) {}\n",
                    "void f(_BitInt(9)) {}\n",
                    "void f(_BitInt(8)) {}\n",
                ],
            ),
            (
                "const atomic",
                &[
                    "using L = __typeof_unqual__(const _Atomic long);\nvoid f(L *) {}\n",
                    "void f(long *) {}\n",
                    "void f(const _Atomic long *) {}\n",
                ],
            ),
            (
                "var template value",
                &[
                    "template<class X> constexpr int v = 0;\ntemplate<> constexpr int v<int> = 1;\n\
                     using U = __typeof_unqual__(_Atomic int);\nint f() { return v<U>; }\n",
                    "template<class X> constexpr int v = 0;\ntemplate<> constexpr int v<int> = 1;\n\
                     int f() { return v<int>; }\n",
                    "template<class X> constexpr int v = 0;\ntemplate<> constexpr int v<int> = 1;\n\
                     int f() { return v<_Atomic int>; }\n",
                ],
            ),
            (
                "vector size",
                &[
                    "using LL = __typeof_unqual__(_Atomic long long);\ntypedef int V __attribute__((vector_size(4 * sizeof(LL))));\nvoid f(V) {}\n",
                    "typedef int V __attribute__((vector_size(32)));\nvoid f(V) {}\n",
                    "typedef int V __attribute__((vector_size(16)));\nvoid f(V) {}\n",
                ],
            ),
        ];
        for (g, srcs) in groups {
            let mut keys = Vec::new();
            let all: Vec<Flat> = srcs.iter().map(|s| flat(s)).collect();
            {
                let (_, _, t0, _, s0, _) = named(&all[0], "f");
                let (_, _, t1, _, s1, _) = named(&all[1], "f");
                let (_, _, t2, _, s2, _) = named(&all[2], "f");
                let side = |t, s| Side { image: Image::Tree(t), places: &[], flat: s, definition: None };
                println!("{g}: verdict(A,B) {:?} verdict(A,C) {:?}",
                    edit_verdict(&side(t0, s0), &side(t1, s1)),
                    edit_verdict(&side(t0, s0), &side(t2, s2)));
            }
            for f in &all {
                let (_, key, t, d, s, sd) = named(f, "f");
                println!(
                    "{g}: key {:.8} t {:.8} def-t {:?} tree cause {:?} def cause {:?} flat {:?} flat def {:?}",
                    format!("{key:?}"),
                    format!("{:?}", t.t_root),
                    d.as_ref().map(|d| format!("{:?}", d.t_root).chars().take(12).collect::<String>()),
                    t.cause,
                    d.as_ref().map(|d| d.cause),
                    s.cause(),
                    sd.as_ref().map(FlatSide::cause),
                );
                keys.push((*key, t.t_root, d.as_ref().map(|d| d.t_root)));
            }
            println!(
                "{g}: key same(0,1)={} same(0,2)={} | t same(0,1)={} same(0,2)={} | def-t same(0,1)={} same(0,2)={}",
                keys[0].0 == keys[1].0,
                keys[0].0 == keys[2].0,
                keys[0].1 == keys[1].1,
                keys[0].1 == keys[2].1,
                keys[0].2 == keys[1].2,
                keys[0].2 == keys[2].2,
            );
        }
    });
}

/// Q3 / DEFTU: a K6 TU's definition trees (a unit-test killer for DEFTU?).
#[test]
fn zz_g4_k6_tu_definitions() {
    on_walk_stack(|| {
        for src in [
            "template<class T> struct P { P(T, int) {} explicit(sizeof(T) > 8) P(T) {} };\nP z = {1, 2};\n\
             int h() { int x = 1; return x; }\n",
        ] {
            let f = flat_std(src, "c++20");
            for (n, _, t, d, s, sd) in &f {
                println!(
                    "{n}: tree {:?} def {:?} flat {:?} flatdef {:?}",
                    t.cause,
                    d.as_ref().map(|d| d.cause),
                    s.cause(),
                    sd.as_ref().map(FlatSide::cause)
                );
            }
            let defs: Vec<_> = f.iter().filter_map(|x| x.3.as_ref()).collect();
            assert!(!defs.is_empty(), "a definition tree in the K6 TU");
            assert!(defs.iter().all(|d| d.cause.is_some_and(|c| c.to_string().ends_with("k6-tu"))));
            assert!(f.iter().all(|x| x.2.cause.is_some_and(|c| c.to_string().ends_with("k6-tu"))));
            println!("--");
        }
    });
}

#[allow(dead_code)]
fn unused(_: ByteRange) {}

/// Merge resolution 2: the tree's range-for reads `OperLookups::by_stmt`.
#[test]
fn zz_g5_range_for_by_stmt() {
    on_walk_stack(|| {
        let a = "namespace n { struct It { int* p; }; struct R { It begin(); It end(); }; \
                 int operator*(It); void operator++(It&); }\n\
                 bool operator!=(n::It, n::It);\n\
                 template<class T> int f(T t) { int s = 0; for (auto x : t) { s += x; } return s; }\n";
        let b = "namespace n { struct It { int* p; }; struct R { It begin(); It end(); }; \
                 int operator*(It); void operator++(It&); }\n\
                 bool operator!=(n::It, n::It);\nbool operator!=(n::It, int);\n\
                 template<class T> int f(T t) { int s = 0; for (auto x : t) { s += x; } return s; }\n";
        let fa = flat(a);
        let fb = flat(b);
        let (_, ka, ta, da, sa, _) = named(&fa, "f");
        let (_, kb, tb, db, sb, _) = named(&fb, "f");
        println!(
            "keys eq {} | t eq {} | def eq {:?} | causes {:?} {:?} {:?}",
            ka == kb,
            ta.t_root == tb.t_root,
            da.as_ref().zip(db.as_ref()).map(|(x, y)| x.t_root == y.t_root),
            ta.cause,
            da.as_ref().map(|d| d.cause),
            sa.cause()
        );
        let _ = sb;
        assert_ne!(ta.t_root, tb.t_root, "a definition-context operator candidate added");
        assert!(ta.cause.is_none() && tb.cause.is_none());
    });
}

/// Q3: the definition-root site of the pattern refusal: a member template
/// constructor of an instantiated class template.
#[test]
fn zz_g6_pattern_mem_inits_definition_root() {
    on_walk_stack(|| {
        for src in [
            "template<class T> struct O { int m; template<class U> O(U u) : m(sizeof(u)) {} };\nO<int> o(1L);\n",
            "template<class T> struct O { int m; template<class U> O(U u); };\n\
             template<class T> template<class U> O<T>::O(U u) : m(sizeof(u)) {}\nO<int> o(1L);\n",
            "template<class T> struct O { int m; template<class U> O(U u) : m(sizeof(u)) {} };\nO<int>* p;\nint k = sizeof(O<int>);\n",
        ] {
            let at = src.find(": m(").unwrap() as u32;
            for (n, _, t, d, s, sd) in &flat(src) {
                for (what, tree, fs) in
                    [("entity", Some(t), Some(s)), ("definition", d.as_ref(), sd.as_ref())]
                {
                    let Some(tree) = tree else { continue };
                    let Some((lo, hi)) = root_range(tree) else { continue };
                    if lo <= at && at < hi {
                        println!("{what} tree of `{n}` [{lo},{hi}): tree {:?} flat {:?}", tree.cause, fs.and_then(FlatSide::cause));
                    }
                }
            }
            println!("--");
        }
    });
}

/// Q3: every tree over a member template constructor's mem-initializers
/// sees a change to them, or refuses.
#[test]
fn zz_g7_pattern_mem_inits_change() {
    on_walk_stack(|| {
        for (a, b) in [
            (
                "template<class T> struct O { int m; template<class U> O(U u) : m(sizeof(u)) {} };\nO<int> o(1L);\n",
                "template<class T> struct O { int m; template<class U> O(U u) : m(sizeof(u) + 1) {} };\nO<int> o(1L);\n",
            ),
            (
                "template<class T> struct O { int m; template<class U> O(U u); };\n\
                 template<class T> template<class U> O<T>::O(U u) : m(sizeof(u)) {}\nO<int> o(1L);\n",
                "template<class T> struct O { int m; template<class U> O(U u); };\n\
                 template<class T> template<class U> O<T>::O(U u) : m(sizeof(u) + 1) {}\nO<int> o(1L);\n",
            ),
            (
                "template<class T> struct S { int m; S() : m(1) {} };\nS<int> s;\n",
                "template<class T> struct S { int m; S() : m(2) {} };\nS<int> s;\n",
            ),
        ] {
            let (fa, fb) = (flat(a), flat(b));
            assert_eq!(fa.len(), fb.len());
            for (x, y) in fa.iter().zip(fb.iter()) {
                for (what, ta, tb) in [("entity", Some(&x.2), Some(&y.2)), ("definition", x.3.as_ref(), y.3.as_ref())] {
                    let (Some(ta), Some(tb)) = (ta, tb) else { continue };
                    let det = ta.cause.is_none() && tb.cause.is_none();
                    let same = ta.t_root == tb.t_root;
                    let side = |t, s| Side { image: Image::Tree(t), places: &[], flat: s, definition: None };
                    let v = if what == "entity" { format!("{:?}", edit_verdict(&side(ta, &x.4), &side(tb, &y.4))) } else { String::new() };
                    println!("{} {what} `{}` {:?}: determinate {det} t-equal {same} {v} {}", if det && same { "!!" } else { "  " }, x.0, root_range(ta), if x.1 == y.1 {""} else {"KEYDIFF"});
                }
            }
            println!("--");
        }
    });
}
