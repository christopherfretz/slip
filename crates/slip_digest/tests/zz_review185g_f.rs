//! Re-check f probes (7056dac51) re-run by re-check g (review probes; not part of the suite).

#![allow(clippy::unwrap_used, clippy::too_many_lines, reason = "review probes")]

mod common;

use slip_digest::tree::{
    ByteRange, EntityTree, FlatSide, FlatUnits, Hole, Image, Side, Spine, TreeContext, TreeNode,
    edit_verdict, holed, holed_at_places, holed_from_spine,
    locate_in_tree, spine,
};
use slip_digest::{Detail, Input, Options};
use slip_kiln::kiln::ast::ExprId;
use slip_kiln::kiln::ast::expr::{ExprDeps, ExprKind};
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

/// (name, entity tree, definition tree, entity flat side, definition flat side).
type Flat = Vec<(String, EntityTree, Option<EntityTree>, FlatSide, Option<FlatSide>)>;

fn flat(src: &str) -> Flat {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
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
                Some((name, t, d, fu.entity(key), fd))
            })
            .collect()
    })
    .expect("snippet parses")
}

fn text_of(src: &str, tree: &EntityTree, n: &TreeNode) -> String {
    match n.extent {
        Some(x) => {
            let at = tree.base_offset as usize + x.offset as usize;
            src.get(at..at + x.len as usize).unwrap_or("<oob>").replace('\n', " ")
        }
        None => match n.bounds {
            Some((lo, hi)) => {
                let b = tree.base_offset as usize;
                format!(
                    "<bounds `{}`>",
                    src.get(b + lo as usize..b + hi as usize).unwrap_or("<oob>").replace('\n', " ")
                )
            }
            None => "<no extent, no bounds>".into(),
        },
    }
}

fn node_at<'a>(root: &'a TreeNode, path: &[u32]) -> &'a TreeNode {
    let mut cur = root;
    for &i in path {
        cur = &cur.children[i as usize];
    }
    cur
}

fn hole_text(src: &str, t: &EntityTree, h: &Hole) -> String {
    match h {
        Hole::Node { path } => format!("node `{}`", text_of(src, t, node_at(&t.root, &path.0))),
        Hole::ListRun { path, start, end } => {
            let n = node_at(&t.root, &path.0);
            let kids: Vec<String> = n.children[*start as usize..*end as usize]
                .iter()
                .map(|c| text_of(src, t, c))
                .collect();
            format!("run [{start}..{end}) {kids:?}")
        }
    }
}

/// The smallest tree (entity or definition, `which`) whose root extent holds `needle`.
fn pick(
    f: &Flat,
    src: &str,
    needle: &str,
    which: char,
) -> Option<(EntityTree, FlatSide)> {
    let at = src.find(needle)? as u32;
    let mut best: Option<(u32, EntityTree, FlatSide)> = None;
    for (_, t, d, s, sd) in f {
        let cand = match which {
            'd' => match (d, sd) {
                (Some(d), Some(sd)) => (d.clone(), sd.clone()),
                _ => continue,
            },
            _ => (t.clone(), s.clone()),
        };
        let Some((lo, hi)) = cand.0.root.extent.map(|x| (x.offset, x.end())).or(cand.0.root.bounds)
        else {
            continue;
        };
        let (lo, hi) = (cand.0.base_offset + lo, cand.0.base_offset + hi);
        if lo <= at && at + needle.len() as u32 <= hi {
            let len = hi - lo;
            if best.as_ref().is_none_or(|b| len < b.0) {
                best = Some((len, cand.0, cand.1));
            }
        }
    }
    best.map(|(_, t, s)| (t, s))
}

fn place(src: &str, t: &EntityTree, p: &str) -> ByteRange {
    let base = t.base_offset as usize;
    if let Some(x) = p.strip_prefix('@') {
        return ByteRange::new(src[base..].find(x).expect(x) as u32, 0);
    }
    let (text, ctx) = p.split_once('|').unwrap_or((p, ""));
    let needle = format!("{text}{ctx}");
    let at = src[base..].find(&needle).unwrap_or_else(|| panic!("`{needle}` not in entity"));
    ByteRange::new(at as u32, text.len() as u32)
}

fn dump(src: &str, tree: &EntityTree) {
    let mut stack: Vec<(&TreeNode, Vec<u32>)> = vec![(&tree.root, Vec::new())];
    while let Some((n, p)) = stack.pop() {
        println!(
            "   {:<22} w{} l{} s{} `{}`",
            format!("{p:?}"),
            u8::from(n.flags.written()),
            u8::from(n.flags.is_list()),
            u8::from(n.flags.synthetic_list()),
            text_of(src, tree, n),
        );
        for (i, c) in n.children.iter().enumerate().rev() {
            let mut q = p.clone();
            q.push(i as u32);
            stack.push((c, q));
        }
    }
}

/// A multi-place case: (case, which tree, the needle picking it, A, A places, B, B places).
type Multi = (&'static str, char, &'static str, String, Vec<&'static str>, String, Vec<&'static str>);

/// `D`iffer, `R`efused, `E`qual trees (no change to hide), `W`rong equal
/// (tree, A's hole paths on B, or spine to spine), plus the holes and the
/// edit verdict.
fn judge(case: &Multi, show: bool) -> (char, String) {
    let (name, which, needle, a_src, a_pl, b_src, b_pl) = case;
    let fa = flat(a_src);
    let fb = flat(b_src);
    let Some((a, sa)) = pick(&fa, a_src, needle, *which) else {
        return ('?', format!("{name}: no A tree"));
    };
    let Some((b, sb)) = pick(&fb, b_src, needle, *which) else {
        return ('?', format!("{name}: no B tree"));
    };
    if a.cause.is_some() || b.cause.is_some() {
        return ('I', format!("{name}: indeterminate {:?} {:?}", a.cause, b.cause));
    }
    let pa: Vec<ByteRange> = a_pl.iter().map(|p| place(a_src, &a, p)).collect();
    let pb: Vec<ByteRange> = b_pl.iter().map(|p| place(b_src, &b, p)).collect();
    let holes: Vec<String> = pa
        .iter()
        .map(|p| {
            locate_in_tree(&a, *p)
                .map(|h| hole_text(a_src, &a, &h))
                .unwrap_or_else(|e| format!("{e:?}"))
        })
        .collect();
    let verdict = edit_verdict(
        &Side { image: Image::Tree(&a), places: &pa, flat: &sa, definition: None },
        &Side { image: Image::Tree(&b), places: &pb, flat: &sb, definition: None },
    );
    let (ha, hb) = (holed_at_places(&a, &pa), holed_at_places(&b, &pb));
    let changed = a.t_root != b.t_root;
    let by_path = {
        let hs: Result<Vec<Hole>, _> = pa.iter().map(|&p| locate_in_tree(&a, p)).collect();
        hs.is_ok_and(|h| {
            let x = holed(&a, &h);
            x.is_ok() && x == holed(&b, &h)
        })
    };
    let spines = {
        let root = |t: &EntityTree, p: &[ByteRange]| -> Vec<ByteRange> {
            p.iter().copied().chain(t.root.extent.map(|x| x.range())).collect()
        };
        [(pa.clone(), pb.clone()), (root(&a, &pa), root(&b, &pb))].into_iter().any(|(xa, xb)| {
            let (Ok(sa), Ok(sb)) = (spine(&a, &xa), spine(&b, &xb)) else { return false };
            let sa = Spine::decode(&sa.encode()).unwrap();
            let sb = Spine::decode(&sb.encode()).unwrap();
            let x = holed_from_spine(&sa, a.t_root, a.a_root, &pa);
            x.is_ok() && x == holed_from_spine(&sb, b.t_root, b.a_root, &pb)
        })
    };
    let v = if !changed {
        'E'
    } else {
        match (&ha, &hb) {
            _ if by_path || spines => 'W',
            (Ok(x), Ok(y)) if x == y => 'W',
            (Ok(_), Ok(_)) => 'D',
            _ => 'R',
        }
    };
    if show || v == 'W' {
        println!("--- {name} A:");
        dump(a_src, &a);
    }
    (v, format!("{name}: {v} verdict {verdict:?}; A holes {holes:?}; by-path {by_path} spines {spines}"))
}

fn run(title: &str, cases: &[Multi], show: bool) {
    println!("===== {title}");
    let mut wrong = Vec::new();
    for c in cases {
        let (v, line) = judge(c, show);
        println!("{line}");
        if v == 'W' {
            wrong.push(c.0);
        }
    }
    println!("== {title}: WRONG {wrong:?}");
}

const PRE: &str = "int g(int);\nint g2(int);\nint k(int, int);\n";

fn m(
    name: &'static str,
    which: char,
    needle: &'static str,
    a: &str,
    pa: &[&'static str],
    b: &str,
    pb: &[&'static str],
) -> Multi {
    (name, which, needle, format!("{PRE}{a}"), pa.to_vec(), format!("{PRE}{b}"), pb.to_vec())
}

/// Q2: rule (e) lets a run's interior children without extent or bounds
/// through. Implicit children between written ones: implicit base and member
/// initialisers in a constructor's initialiser list, designated initialisers
/// with an omitted member.
#[test]
fn zz_f1_interior_children_without_position() {
    on_walk_stack(|| {
        let s_a = "struct S { S(); };\n";
        let s_b = "struct S { S(int = 0); };\n";
        let cases = vec![
            m(
                "ctor-init-implicit-base-between",
                'e',
                "D::D() :",
                &format!("{s_a}struct B1 {{ B1(int); }};\nstruct D : B1, S {{ int x; D(); }};\nD::D() : B1(1), x(2) {{}}\n"),
                &["B1(1), x(2)"],
                &format!("{s_b}struct B1 {{ B1(int); }};\nstruct D : B1, S {{ int x; D(); }};\nD::D() : B1(1), x(2) {{}}\n"),
                &["B1(1), x(2)"],
            ),
            m(
                "ctor-init-implicit-member-between",
                'e',
                "D::D() :",
                &format!("{s_a}struct D {{ int a; S s; int c; D(); }};\nD::D() : a(1), c(3) {{}}\n"),
                &["a(1), c(3)"],
                &format!("{s_b}struct D {{ int a; S s; int c; D(); }};\nD::D() : a(1), c(3) {{}}\n"),
                &["a(1), c(3)"],
            ),
            m(
                "ctor-init-implicit-member-between-inline",
                'e',
                "D() :",
                &format!("{s_a}struct D {{ int a; S s; int c; D() : a(1), c(3) {{}} }};\n"),
                &["a(1), c(3)"],
                &format!("{s_b}struct D {{ int a; S s; int c; D() : a(1), c(3) {{}} }};\n"),
                &["a(1), c(3)"],
            ),
            m(
                "designated-omitted-member",
                'e',
                "P h()",
                &format!("{s_a}struct P {{ int a; S s; int c; }};\nP h() {{ return {{.a = 1, .c = 3}}; }}\n"),
                &[".a = 1, .c = 3"],
                &format!("{s_b}struct P {{ int a; S s; int c; }};\nP h() {{ return {{.a = 1, .c = 3}}; }}\n"),
                &[".a = 1, .c = 3"],
            ),
            m(
                "designated-omitted-member-inner",
                'e',
                "P h()",
                &format!("{s_a}struct P {{ int a; S s; int c; }};\nP h() {{ return {{.a = 1, .c = 3}}; }}\n"),
                &["1, .c = 3"],
                &format!("{s_b}struct P {{ int a; S s; int c; }};\nP h() {{ return {{.a = 1, .c = 3}}; }}\n"),
                &["1, .c = 3"],
            ),
            m(
                "designated-omitted-default-init",
                'e',
                "P h()",
                "struct P { int a; int b = g(5); int c; };\nP h() { return {.a = 1, .c = 3}; }\n",
                &[".a = 1, .c = 3"],
                "struct P { int a; int b = g(6); int c; };\nP h() { return {.a = 1, .c = 3}; }\n",
                &[".a = 1, .c = 3"],
            ),
            m(
                "ctor-implicit-default-init-between",
                'e',
                "D() :",
                "struct D { int a; int b = g(5); int c; D() : a(1), c(3) {} };\n",
                &["a(1), c(3)"],
                "struct D { int a; int b = g(6); int c; D() : a(1), c(3) {} };\n",
                &["a(1), c(3)"],
            ),
            // Instantiation: interior bounds-only children (instantiated locals).
            m(
                "inst-interior-bounds-only",
                'd',
                "int a = g2(1);",
                "template<class T> int h(T t) { int a = g2(1); int b = g(5); return a + b; }\nint u = h(1);\n",
                &["g2(1); int b = g(5); return a + b;"],
                "template<class T> int h(T t) { int a = g2(1); int b = g(6); return a + b; }\nint u = h(1);\n",
                &["g2(1); int b = g(6); return a + b;"],
            ),
            // Ranges ending in a comment or whitespace next to a child.
            m(
                "run-ends-in-comment",
                'e',
                "int h()",
                "int h() { int a = g2(1); /* c */ return a + g(5); }\n",
                &["int a = g2(1); /* c"],
                "int h() { int a = g2(1); /* c */ return a + g(6); }\n",
                &["int a = g2(1); /* c"],
            ),
            m(
                "run-starts-in-comment",
                'e',
                "int h()",
                "int h() { int a = g2(1); /* c */ return a + g(5); }\n",
                &["c */ return a + g(5);"],
                "int h() { int a = g2(2); /* c */ return a + g(5); }\n",
                &["c */ return a + g(5);"],
            ),
            // Empty ranges next to a run.
            m(
                "insert-after-run",
                'e',
                "int h()",
                "int h() { int a = g2(1); g2(2); return a + g(5); }\n",
                &["int a = g2(1);", "@ g2(2)"],
                "int h() { int a = g2(1); g2(2); return a + g(6); }\n",
                &["int a = g2(1);", "@ g2(2)"],
            ),
            m(
                "insert-inside-run-end",
                'e',
                "int h()",
                "int h() { int a = g2(1); g2(2); return a + g(5); }\n",
                &["int a = g2(1);", "@(1)"],
                "int h() { int a = g2(1); g2(2); return a + g(6); }\n",
                &["int a = g2(1);", "@(1)"],
            ),
            // Macro runs whose children share one expansion location.
            m(
                "macro-shared-expansion-run",
                'e',
                "int h()",
                "#define TWO g2(1); g2(2);\nint h() { int a = 0; TWO return a + g(5); }\n",
                &["int a = 0; TWO"],
                "#define TWO g2(1); g2(2);\nint h() { int a = 0; TWO return a + g(6); }\n",
                &["int a = 0; TWO"],
            ),
            m(
                "macro-straddling-two-stmts",
                'e',
                "int h()",
                "#define MID g2(1); return\nint h() { int a = MID a + g(5); }\n",
                &["int a = MID"],
                "#define MID g2(1); return\nint h() { int a = MID a + g(6); }\n",
                &["int a = MID"],
            ),
            m(
                "macro-straddling-two-args",
                'e',
                "int h()",
                "#define MID g2(1), g\nint h() { return k(MID(5)); }\n",
                &["MID"],
                "#define MID g2(1), g\nint h() { return k(MID(6)); }\n",
                &["MID"],
            ),
            m(
                "macro-arg-and-body-run",
                'e',
                "int h()",
                "#define CALL(x) x; g(5)\nint h() { CALL(g2(1)); return 0; }\n",
                &["CALL(g2(1)); return 0;"],
                "#define CALL(x) x; g(6)\nint h() { CALL(g2(1)); return 0; }\n",
                &["CALL(g2(1)); return 0;"],
            ),
        ];
        run("interior / Q2 shapes", &cases, false);
    });
}

/// Q3: the declarator-group fold.
#[test]
fn zz_f2_declarator_group_fold() {
    on_walk_stack(|| {
        let n2 = |p: &'static str, q: &'static str| vec![p, q];
        let cases = vec![
            m("ptr-first", 'e', "void h()", "void h() { int *a = 0, b = g(1); }\n", &n2("*a = 0", "b = g(1)"), "void h() { long *a = 0, b = g(1); }\n", &n2("*a = 0", "b = g(1)")),
            m("ptr-first-run", 'e', "void h()", "void h() { int *a = 0, b = g(1); }\n", &["*a = 0, b = g(1)"], "void h() { long *a = 0, b = g(1); }\n", &["*a = 0, b = g(1)"]),
            m("array-first", 'e', "void h()", "void h() { int a[3], b = g(1); }\n", &n2("a[3]", "b = g(1)"), "void h() { long a[3], b = g(1); }\n", &n2("a[3]", "b = g(1)")),
            m("fnptr-first", 'e', "void h()", "void h() { int (*f)(), b = g(1); }\n", &n2("(*f)()", "b = g(1)"), "void h() { long (*f)(), b = g(1); }\n", &n2("(*f)()", "b = g(1)")),
            m("local-fn-first", 'e', "void h()", "void h() { int f(long), b = g(1); }\n", &n2("f(long)", "b = g(1)"), "void h() { long f(long), b = g(1); }\n", &n2("f(long)", "b = g(1)")),
            m("local-extern-first", 'e', "void h()", "void h() { extern int ex, b; }\n", &n2("ex|,", "b|;"), "void h() { extern long ex, b; }\n", &n2("ex|,", "b|;")),
            m("ref-collapse-alias", 'e', "void h()",
              "using R = int&;\nvoid h() { int x = 0, y = 0; R &a = x, b = y; }\n", &["@R &a", "&a = x", "b = y"],
              "using R = int&;\nvoid h() { int x = 0, y = 0; using R = int&&; R &a = x, b = static_cast<R>(y); }\n", &["using R = int&&; ", "&a = x", "b = static_cast<R>(y)"]),
            m("alias-ptr-byte-preserving", 'e', "void h()",
              "using T = int;\nvoid h() { T *a = 0, b = g(1); }\n", &["@T *a", "*a = 0", "b = g(1)"],
              "using T = int;\nvoid h() { using T = long; T *a = 0, b = g(2); }\n", &["using T = long; ", "*a = 0", "b = g(2)"]),
            m("alignas-const", 'e', "void h()",
              "constexpr int N = 8;\nvoid h() { alignas(N) char a, b; }\n", &["@alignas", "a|,", "b|;"],
              "constexpr int N = 8;\nvoid h() { constexpr int N = 16; alignas(N) char a, b; }\n", &["constexpr int N = 16; ", "a|,", "b|;"]),
            m("attr-on-first-only", 'e', "void h()", "void h() { int a [[maybe_unused]], b = g(1); }\n", &n2("a [[maybe_unused]]", "b = g(1)"), "void h() { int a, b = g(1); }\n", &n2("a", "b = g(1)")),
            m("auto-group", 'e', "void h()", "void h() { auto a = 1, b = 2; }\n", &n2("a = 1", "b = 2"), "void h() { auto a = 1L, b = 2L; }\n", &n2("a = 1L", "b = 2L")),
            m("first-is-hole-prefix-changed", 'e', "void h()", "void h() { int a = 1, b = g(1); }\n", &["a = 1"], "void h() { long a = 2, b = g(1); }\n", &["a = 2"]),
            m("first-is-hole-control", 'e', "void h()", "void h() { int a = 1, b = g(1); }\n", &["a = 1"], "void h() { int a = 2, b = g(1); }\n", &["a = 2"]),
            m("tag-prefix", 'e', "int h()", "int h() { struct L { int m; } a, b; return a.m + b.m; }\n", &n2("a|,", "b|;"), "int h() { struct L { long m; } a, b; return a.m + b.m; }\n", &n2("a|,", "b|;")),
            m("anon-tag-prefix", 'e', "int h()", "int h() { struct { int m; } a, b; return a.m + b.m; }\n", &n2("a|,", "b|;"), "int h() { struct { long m; } a, b; return a.m + b.m; }\n", &n2("a|,", "b|;")),
            m("typedef-anon", 'e', "void h()", "void h() { typedef struct { int m; } T1, T2; }\n", &n2("T1", "T2"), "void h() { typedef struct { long m; } T1, T2; }\n", &n2("T1", "T2")),
            m("macro-prefix", 'e', "void h()", "#define TY int\nvoid h() { TY a = 0, b = g(1); }\n", &n2("a = 0", "b = g(1)"), "#define TY long\nvoid h() { TY a = 0, b = g(1); }\n", &n2("a = 0", "b = g(1)")),
            m("decltype-prefix", 'e', "void h()", "int make(long);\nvoid h() { decltype(make(1)) a = 0, b = 0; }\n", &n2("a = 0", "b = 0|;"), "int make(long);\nint make(int);\nvoid h() { decltype(make(1)) a = 0, b = 0; }\n", &n2("a = 0", "b = 0|;")),
            m("switch-init-group", 'e', "int h()", "int h() { switch (int a = 1, b = g(1); a) { default: return b; } }\n", &n2("a = 1", "b = g(1)"), "int h() { switch (long a = 1, b = g(1); a) { default: return b; } }\n", &n2("a = 1", "b = g(1)")),
            m("range-for-init-group", 'e', "int h()", "int h() { int v[2] = {1, 2}; for (int a = 1, b = g(1); int e : v) a += e + b; return 0; }\n", &n2("a = 1", "b = g(1)"), "int h() { int v[2] = {1, 2}; for (long a = 1, b = g(1); int e : v) a += e + b; return 0; }\n", &n2("a = 1", "b = g(1)")),
            m("constexpr-static", 'e', "int h()", "int h() { static constexpr int a = 1, b = 2; return a + b; }\n", &n2("a = 1", "b = 2"), "int h() { static const int a = 1, b = 2; return a + b; }\n", &n2("a = 1", "b = 2")),
            m("thread-local", 'e', "int h()", "int h() { static thread_local int a = 1, b = 2; return a + b; }\n", &n2("a = 1", "b = 2"), "int h() { static int a = 1, b = 2; return a + b; }\n", &n2("a = 1", "b = 2")),
            m("inst-group", 'd', "return a + b;", "template<class T> int h(T) { int a = 1, b = g(1); return a + b; }\nint u = h(1);\n", &n2("a = 1", "b = g(1)"), "template<class T> int h(T) { long a = 1, b = g(1); return a + b; }\nint u = h(1);\n", &n2("a = 1", "b = g(1)")),
            m("pattern-group", 'e', "return a + b;", "template<class T> int h(T) { int a = 1, b = g(1); return a + b; }\n", &n2("a = 1", "b = g(1)"), "template<class T> int h(T) { long a = 1, b = g(1); return a + b; }\n", &n2("a = 1", "b = g(1)")),
            m("pattern-dependent-prefix", 'e', "{ typename", "template<class T> int h(T) { typename T::type a = 1, b = g(1); return a + b; }\n", &n2("a = 1", "b = g(1)"), "template<class T> int h(T) { typename T::other a = 1, b = g(1); return a + b; }\n", &n2("a = 1", "b = g(1)")),
        ];
        run("declarator groups", &cases, false);
    });
}

/// Q4: what the verdict's types allow a caller to do.
#[test]
fn zz_f3_verdict_misuse() {
    on_walk_stack(|| {
        let a_src = "int make(long);\ndecltype(make(1)) f();\n";
        let b_src = "int make(long);\nint make(int);\ndecltype(make(1)) f();\n";
        let fa = flat(a_src);
        let fb = flat(b_src);
        let (ta, sa) = pick(&fa, a_src, "f();", 'e').unwrap();
        let (tb, sb) = pick(&fb, b_src, "f();", 'e').unwrap();
        let v = |x: &FlatSide, y: &FlatSide| {
            edit_verdict(
                &Side { image: Image::Tree(&ta), places: &[], flat: x, definition: None },
                &Side { image: Image::Tree(&tb), places: &[], flat: y, definition: None },
            )
        };
        println!("honest: {:?}", v(&sa, &sb));
        println!("post flat on both sides: {:?}", v(&sb, &sb));
        println!("pre flat on both sides: {:?}", v(&sa, &sa));
        // Another entity's flat side (`make`'s) on both sides.
        let (_, other) = pick(&fa, a_src, "int make(long)", 'e').unwrap();
        println!("another entity's flat side both: {:?} (keys {:?} vs tree f)", v(&other, &other), other.key());
        // Pre and post flat sides of different keys.
        println!("key mismatch pre f / post make: {:?}", v(&sa, &other));
        let empty = FlatUnits::default();
        println!("FlatUnits::default entity: {:?}", empty.entity(sa.key()).cause());
        println!("FlatUnits::default definition: {:?}", empty.definition(sa.key()).is_some());
    });
}

/// Q7: RecoveryExpr without ERROR.
#[test]
fn zz_f4_recovery_expr() {
    let sources = [
        "template<class T> int h(T t) { return undeclared_fn(t); }\nint u = h(1);\n",
        "template<class T> int h(T t) { return t + T::nope; }\nint u = h(1);\n",
        "struct S {};\ntemplate<class T> int h(T t) { return f(t); }\nint f(int);\nint u = h(S{});\n",
        "int f(int);\nint h() { return f(1, 2) + 1; }\n",
        "int f(int, int);\nint h() { int a = 1; return f(a); }\n",
        "struct A { int m(int); };\nint h(A a) { return a.m(1, 2); }\n",
        "template<class T> struct W { int g() { return T::bad(); } };\nint u = W<int>().g();\n",
        "int h() { auto l = [](auto x) { return x.y; }; return l(1); }\n",
        "template<class T> constexpr int v = T::value;\nint u = v<int>;\n",
        "template<class T> int h(T t) requires (sizeof(T) > 100) { return 0; }\nint u = h(1);\n",
    ];
    on_walk_stack(|| {
        for src in sources {
            let files = [("main.cpp", src)];
            let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
            let r = parse_with_tables(&snippet, &Extra::default(), |p| {
                let mut rec = 0;
                let mut bad = 0;
                for i in 1..=p.ast.exprs.len() {
                    let n = p.ast.exprs.get(ExprId::new(i as u32));
                    if n.kind() == ExprKind::RecoveryExpr {
                        rec += 1;
                        if !n.deps().contains(ExprDeps::ERROR) {
                            bad += 1;
                        }
                    }
                }
                (p.errors, rec, bad)
            });
            println!("{:?} <- {}", r.map_err(|e| format!("{e:?}")), src.replace('\n', " "));
        }
    });
}

/// Dumps of the refused implicit-child shapes (why they refuse).
#[test]
fn zz_f5_dump_implicit_children() {
    on_walk_stack(|| {
        let s_a = "struct S { S(); };\n";
        let cases = vec![
            m("ctor-init-implicit-base-between", 'e', "D::D() :",
              &format!("{s_a}struct B1 {{ B1(int); }};\nstruct D : B1, S {{ int x; D(); }};\nD::D() : B1(1), x(2) {{}}\n"), &["B1(1), x(2)"],
              &format!("{s_a}struct B1 {{ B1(int); }};\nstruct D : B1, S {{ int x; D(); }};\nD::D() : B1(1), x(2) {{}}\n"), &["B1(1), x(2)"]),
            m("designated-omitted-member", 'e', "P h()",
              &format!("{s_a}struct P {{ int a; S s; int c; }};\nP h() {{ return {{.a = 1, .c = 3}}; }}\n"), &[".a = 1, .c = 3"],
              &format!("{s_a}struct P {{ int a; S s; int c; }};\nP h() {{ return {{.a = 1, .c = 3}}; }}\n"), &[".a = 1, .c = 3"]),
            m("inst-interior-bounds-only", 'd', "int a = g2(1);",
              "template<class T> int h(T t) { int a = g2(1); int b = g(5); return a + b; }\nint u = h(1);\n", &["g2(1); int b = g(5); return a + b;"],
              "template<class T> int h(T t) { int a = g2(1); int b = g(5); return a + b; }\nint u = h(1);\n", &["g2(1); int b = g(5); return a + b;"]),
        ];
        run("dumps", &cases, true);
    });
}

/// Flat units by name (digest, cause) and the trees with their flat sides.
fn flat_named(src: &str) -> (Flat, std::collections::BTreeMap<String, Vec<(slip_model::Digest, Option<String>)>>) {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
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
            names: true,
            rule_use: false,
            reach_net: false,
            owned_lists: false,
        };
        let (fu, out) = FlatUnits::walk(&input, &options);
        let mut named = std::collections::BTreeMap::new();
        for (_, us) in common::index(&out) {
            for u in us {
                named.entry(u.name.clone()).or_insert_with(Vec::new).push((u.digest, u.cause.map(|c| c.to_string())));
            }
        }
        let mut c = TreeContext::new(&input, p.unit().tokens(), &rules);
        let trees = c
            .entities()
            .into_iter()
            .filter_map(|e| {
                let name = match p.ast.names.view(p.ast.decls.get(e).name()) {
                    DeclNameView::Identifier(sym) => p.ast.symbols().as_str(sym).to_owned(),
                    _ => String::from("?"),
                };
                let key = c.entity_key(e)?;
                Some((name, c.entity_tree(e), c.definition_tree(e), fu.entity(key), fu.definition(key)))
            })
            .collect();
        (trees, named)
    })
    .expect("snippet parses")
}

/// Q4: the definition verdict never compares the definition unit's own
/// digest; where that unit holds what no tree of the specialisation holds
/// (an instantiated trailing requires-clause), a change there is in no verdict.
#[test]
fn zz_f6_definition_unit_content_outside_every_tree() {
    on_walk_stack(|| {
        let cases: &[(&str, &str, &str, &str, &str)] = &[
            (
                "adl-in-requires-clause",
                "int g2(int);\nstruct X {};\nconstexpr bool check(X, long) { return true; }\n\
                 template<class T> int t(T a) requires (check(T{}, 1)) { return g2(1); }\nint u = t(X{});\n",
                "int g2(int);\nstruct X {};\nconstexpr bool check(X, long) { return true; }\n\
                 template<class T> int t(T a) requires (check(T{}, 1)) { return g2(2); }\n\
                 constexpr bool check(X, int) { return true; }\nint u = t(X{});\n",
                "g2(1)",
                "g2(2)",
            ),
            (
                "adl-in-requires-clause-member",
                "int g2(int);\nstruct X {};\nconstexpr bool check(X, long) { return true; }\n\
                 template<class T> struct A { int f() requires (check(T{}, 1)) { return g2(1); } };\nint u = A<X>().f();\n",
                "int g2(int);\nstruct X {};\nconstexpr bool check(X, long) { return true; }\n\
                 template<class T> struct A { int f() requires (check(T{}, 1)) { return g2(2); } };\n\
                 constexpr bool check(X, int) { return true; }\nint u = A<X>().f();\n",
                "g2(1)",
                "g2(2)",
            ),
            (
                "insert-only-no-site",
                "int g2(int);\nstruct X {};\nconstexpr bool check(X, long) { return true; }\n\
                 template<class T> int t(T a) requires (check(T{}, 1)) { return g2(1); }\nint u = t(X{});\n",
                "int g2(int);\nstruct X {};\nconstexpr bool check(X, long) { return true; }\n\
                 template<class T> int t(T a) requires (check(T{}, 1)) { return g2(1); }\n\
                 constexpr bool check(X, int) { return true; }\nint u = t(X{});\n",
                "g2(1)",
                "g2(1)",
            ),
            (
                "concept-adl",
                "int g2(int);\nstruct X {};\nconstexpr bool check(X, long) { return true; }\n\
                 template<class T> concept C = check(T{}, 1);\n\
                 template<class T> int t(T a) requires C<T> { return g2(1); }\nint u = t(X{});\n",
                "int g2(int);\nstruct X {};\nconstexpr bool check(X, long) { return true; }\n\
                 template<class T> concept C = check(T{}, 1);\n\
                 template<class T> int t(T a) requires C<T> { return g2(2); }\n\
                 constexpr bool check(X, int) { return true; }\nint u = t(X{});\n",
                "g2(1)",
                "g2(2)",
            ),
            (
                "nondependent-requires-overload",
                "int g2(int);\nconstexpr bool check(long) { return true; }\n\
                 template<class T> int t(T a) requires (check(1)) { return g2(1); }\nint u = t(1);\n",
                "int g2(int);\nconstexpr bool check(long) { return true; }\n\
                 template<class T> int t(T a) requires (check(1)) { return g2(2); }\nint u = t(1);\n",
                "g2(1)",
                "g2(2)",
            ),
            (
                "adl-in-body-control",
                "int g2(int);\nstruct X {};\nconstexpr bool check(X, long) { return true; }\n\
                 template<class T> int t(T a) { return g2(1) + check(T{}, 1); }\nint u = t(X{});\n",
                "int g2(int);\nstruct X {};\nconstexpr bool check(X, long) { return true; }\n\
                 template<class T> int t(T a) { return g2(2) + check(T{}, 1); }\n\
                 constexpr bool check(X, int) { return true; }\nint u = t(X{});\n",
                "g2(1)",
                "g2(2)",
            ),
        ];
        for &(case, a_src, b_src, pa_s, pb_s) in cases {
            let (fa, na) = flat_named(a_src);
            let (fb, nb) = flat_named(b_src);
            println!("===== {case}");
            for (n, v) in &na {
                match nb.get(n) {
                    Some(w) if w == v => {}
                    Some(w) => println!("  flat differs: `{n}` {:?} -> {:?}", v.iter().map(|x| &x.1).collect::<Vec<_>>(), w.iter().map(|x| &x.1).collect::<Vec<_>>()),
                    None => println!("  flat A only: `{n}`"),
                }
            }
            for n in nb.keys().filter(|n| !na.contains_key(*n)) {
                println!("  flat B only: `{n}`");
            }
            for (i, (name, ta, da, sa, sda)) in fa.iter().enumerate() {
                let nth = fa[..i].iter().filter(|x| &x.0 == name).count();
                let Some((_, tb, db, sb, sdb)) = fb.iter().filter(|x| &x.0 == name).nth(nth) else { continue };
                let places = |src: &str, t: &EntityTree, p: &str| -> Vec<ByteRange> {
                    let base = t.base_offset as usize;
                    let ext = t.root.extent.map(|x| x.end()).or(t.root.bounds.map(|b| b.1)).unwrap_or(0) as usize;
                    match src[base..].find(p) {
                        Some(o) if o < ext => vec![ByteRange::new(o as u32, p.len() as u32)],
                        _ => vec![],
                    }
                };
                let (pa, pb) = (places(a_src, ta, pa_s), places(b_src, tb, pb_s));
                let v = edit_verdict(
                    &Side { image: Image::Tree(ta), places: &pa, flat: sa, definition: None },
                    &Side { image: Image::Tree(tb), places: &pb, flat: sb, definition: None },
                );
                let v0 = edit_verdict(
                    &Side { image: Image::Tree(ta), places: &[], flat: sa, definition: None },
                    &Side { image: Image::Tree(tb), places: &[], flat: sb, definition: None },
                );
                println!("  {name}#{nth} entity tree: places {} t_root eq {} verdict {v:?}; with no places {v0:?}; def tree {} def flat {}", pa.len(), ta.t_root == tb.t_root, da.is_some(), sda.is_some());
                if let (Some(da), Some(db), Some(sda), Some(sdb)) = (da, db, sda, sdb) {
                    let (pa, pb) = (places(a_src, da, pa_s), places(b_src, db, pb_s));
                    let v = edit_verdict(
                        &Side { image: Image::Tree(da), places: &pa, flat: sda, definition: None },
                        &Side { image: Image::Tree(db), places: &pb, flat: sdb, definition: None },
                    );
                    println!("  {name}#{nth} definition tree: places {} t_root eq {} verdict {v:?}", pa.len(), da.t_root == db.t_root);
                }
            }
        }
    });
}

/// Q4 over-refusal: edits a structural transform makes inside one body that
/// change another derived unit under the entity.
#[test]
fn zz_f7_verdict_over_refusal() {
    on_walk_stack(|| {
        let cases = vec![
            m("lambda-body-edit", 'e', "int h()", "int h() { auto l = [](int q) { return q + g2(1); }; return l(1); }\n", &["g2(1)"], "int h() { auto l = [](int q) { return q + g2(2); }; return l(1); }\n", &["g2(2)"]),
            m("generic-lambda-body-edit", 'e', "int h()", "int h() { auto l = [](auto q) { return q + g2(1); }; return l(1); }\n", &["g2(1)"], "int h() { auto l = [](auto q) { return q + g2(2); }; return l(1); }\n", &["g2(2)"]),
            m("local-class-member-edit", 'e', "int h()", "int h() { struct L { int f() { return g2(1); } }; return L().f(); }\n", &["g2(1)"], "int h() { struct L { int f() { return g2(2); } }; return L().f(); }\n", &["g2(2)"]),
            m("insert-local-before-sizeof", 'e', "int h()", "int h() { int x = 0; return g2(1) + sizeof(x); }\n", &["@int x"], "int h() { int y = g2(3); int x = 0; return g2(1) + sizeof(x); }\n", &["int y = g2(3); "]),
            m("edit-inside-sizeof", 'e', "int h()", "int h() { int x = 0; long y = 0; return sizeof(x); }\n", &["x|)"], "int h() { int x = 0; long y = 0; return sizeof(y); }\n", &["y|)"]),
            m("edit-in-stmt-before-decltype", 'e', "int h()", "int h() { int x = g2(1); decltype(x) z = 0; return z; }\n", &["g2(1)"], "int h() { int x = g2(2); decltype(x) z = 0; return z; }\n", &["g2(2)"]),
            m("insert-stmt-before-decltype-local", 'e', "int h()", "int h() { int x = 0; decltype(x) z = 0; return z; }\n", &["@int x"], "int h() { int w = 1; int x = 0; decltype(x) z = 0; return z + w; }\n", &["int w = 1; "]),
            m("default-arg-edit", 'e', "void h(", "void h(int a = g2(1));\n", &["g2(1)"], "void h(int a = g2(2));\n", &["g2(2)"]),
            m("noexcept-operand-edit", 'e', "void h()", "void h() noexcept(sizeof(int) > 1);\n", &["1|)"], "void h() noexcept(sizeof(int) > 2);\n", &["2|)"]),
        ];
        let both: Vec<Multi> = cases
            .iter()
            .flat_map(|c| {
                let mut d = c.clone();
                d.1 = 'd';
                [c.clone(), d]
            })
            .collect();
        run("over-refusal", &both, false);
    });
}

/// Q4: are a generic lambda's instantiations (derived units of the closure)
/// under the enclosing function's flat side?
#[test]
fn zz_f8_generic_lambda_instantiations() {
    on_walk_stack(|| {
        for src in [
            "int g2(int);\nint h() { auto l = [](int q) { return q + g2(1); }; return l(1); }\n",
            "int g2(int);\nint h() { auto l = [](auto q) { return q + g2(1); }; return l(1); }\n",
            "int g2(int);\nint h() { auto l = [](auto q) { return q + g2(2); }; return l(1); }\n",
            "int g2(int);\nint h() { auto l = [](auto q) { return q + g2(1); }; return l(1) + l(2L); }\n",
        ] {
            for (n, t, _, s, _) in flat(src) {
                println!("{n}: t_root {:?} derived_len {} cause {:?}", t.t_root, s.derived_len(), s.cause());
            }
            println!("--");
        }
        let cases = vec![
            (
                "generic-lambda-local-extern",
                'e',
                "int h()",
                "void f(long);\nint h() { auto l = [](auto q) { f(q); return 0; }; return l(1); }\n".to_string(),
                vec!["@auto l"],
                "void f(long);\nint h() { void f(int); auto l = [](auto q) { f(q); return 0; }; return l(1); }\n".to_string(),
                vec!["void f(int); "],
            ),
            (
                "generic-lambda-captured-type",
                'e',
                "int h()",
                "long g(int);\nlong g(long);\nint h() { int x = 0; auto l = [&](auto q) { return g(x + q); }; return (int)l(1); }\n".to_string(),
                vec!["int| x ="],
                "long g(int);\nlong g(long);\nint h() { long x = 0; auto l = [&](auto q) { return g(x + q); }; return (int)l(1); }\n".to_string(),
                vec!["long| x ="],
            ),
        ];
        run("generic-lambda", &cases, true);
    });
}

/// Q5 / mutant F4KEYNONE: entities with no key (`KeyRes::None`) and the
/// cause of their trees.
#[test]
fn zz_f9_keyless_entity_trees() {
    on_walk_stack(|| {
        for src in [
            "template <class T> void f(T) requires requires { [] {}; };\nint g() { return 2; }\n",
            "template <class T> void f(T) requires requires { [] { struct L { int m; }; }; };\n",
            "auto h() { struct L { int m; }; return L{}; }\nint u = h().m;\n",
        ] {
            let files = [("main.cpp", src)];
            let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
            parse_with_tables(&snippet, &Extra::default(), |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input =
                    Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
                let rules = RuleTable::empty();
                let mut c = TreeContext::new(&input, p.unit().tokens(), &rules);
                for e in c.entities() {
                    let k = c.entity_key(e);
                    let t = c.entity_tree(e);
                    let d = c.definition_tree(e);
                    println!(
                        "{:?} key {} tree cause {:?} def cause {:?}",
                        p.ast.decls.get(e).kind(),
                        k.is_some(),
                        t.cause,
                        d.map(|d| d.cause)
                    );
                }
            })
            .unwrap();
            println!("--");
        }
    });
}

/// Q3 / mutant F3GRPTAG: a tag defined in a group's prefix, with the change in
/// a specifier the tag does not hold (cv, storage).
#[test]
fn zz_f10_tag_prefix_specifiers() {
    on_walk_stack(|| {
        let n2 = |p: &'static str, q: &'static str| vec![p, q];
        let cases = vec![
            m("tag-prefix-const", 'e', "void h()", "void h() { struct L { int m; } const a{}, b{}; }\n", &n2("a{}", "b{}"), "void h() { struct L { int m; } a{}, b{}; }\n", &n2("a{}", "b{}")),
            m("tag-prefix-static", 'e', "void h()", "void h() { static struct L { int m; } a{}, b{}; }\n", &n2("a{}", "b{}"), "void h() { struct L { int m; } a{}, b{}; }\n", &n2("a{}", "b{}")),
            m("tag-prefix-volatile-ptr", 'e', "void h()", "void h() { struct L { int m; } volatile *a = 0, *b = 0; }\n", &n2("*a = 0", "*b = 0"), "void h() { struct L { int m; } *a = 0, *b = 0; }\n", &n2("*a = 0", "*b = 0")),
            m("enum-prefix-const", 'e', "void h()", "void h() { enum E { x, y } const a = x, b = y; }\n", &n2("a = x", "b = y"), "void h() { enum E { x, y } a = x, b = y; }\n", &n2("a = x", "b = y")),
        ];
        run("tag-prefix-specifiers", &cases, false);
    });
}
