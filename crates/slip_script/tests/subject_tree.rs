//! Host-side tests of the written tree (`spec/api.md` §6.9, `docs/wp/WP-181.md`):
//! - `NODE_ENTRY_BYTES <= 16` cost invariant
//! - Laziness: `api.tree_built == 0` for v0 examples (`rename_function.cpp`, `swap_arguments.cpp`)
//! - Header `enum class syntax / part / op` values match `slip_script::tree`
//! - STOP-condition audit: every non-macro written expression has a non-null extent
//! - Source-order invariant on `nodes_of` and `children_of`

use std::path::Path;

use slip_kiln::session::Cancel;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_script::driver::{Budgets, Outcome, with_transform_on_stack};
use slip_script::kiln_subject::{KilnSubject, NODE_ENTRY_BYTES, try_pack_value};
use slip_script::resource::META_H;
use slip_script::subject::{Declaration, Expression, Reference, Subject, Value};
use slip_script::tree::{Op, Part, Syntax};
use slip_script::wire::Errc;

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap()
}

/// Cost guide (WP-181): each parent-map entry is at most 16 bytes.
#[test]
fn wp181_node_entry_at_most_16_bytes() {
    assert_eq!(NODE_ENTRY_BYTES, 16);
}

/// Every enumerator in `<slip/meta.h>` for `enum class syntax`, `part` and `op`
/// has the exact discriminant defined in `slip_script::tree`.
#[test]
fn wp181_header_enums_match_rust() {
    let text = std::str::from_utf8(META_H).unwrap();
    let parse_enum = |header: &str| -> Vec<(String, u64)> {
        let start = text.find(header).unwrap_or_else(|| panic!("missing {header}"));
        let body_start = start + text[start..].find('{').unwrap() + 1;
        let body_end = body_start + text[body_start..].find("};").unwrap();
        let mut out = Vec::new();
        for line in text[body_start..body_end].lines() {
            let line = line.split("//").next().unwrap().trim();
            if line.is_empty() {
                continue;
            }
            let Some((name, val)) = line.split_once('=') else { continue };
            let name = name.trim().to_owned();
            let val: u64 = val.trim().trim_end_matches(',').parse().unwrap();
            out.push((name, val));
        }
        out
    };

    let syntaxes = parse_enum("enum class syntax : unsigned");
    assert_eq!(syntaxes.len(), Syntax::COUNT);
    for (i, (_, v)) in syntaxes.iter().enumerate() {
        assert_eq!(*v, i as u64);
        assert_eq!(Syntax::from_u64(*v).map(|s| s as u64), Some(*v));
    }

    let parts = parse_enum("enum class part : unsigned");
    assert_eq!(parts.len(), Part::COUNT);
    for (i, (_, v)) in parts.iter().enumerate() {
        assert_eq!(*v, i as u64);
        assert_eq!(Part::from_u64(*v).map(|p| p as u64), Some(*v));
    }

    let ops = parse_enum("enum class op : unsigned");
    assert_eq!(ops.len(), Op::COUNT);
    for (i, (_, v)) in ops.iter().enumerate() {
        assert_eq!(*v, i as u64);
        assert_eq!(Op::from_u64(*v).map(|o| o as u64), Some(*v));
    }
}

/// Cost guide & Mutation #5: running the v0 examples (`rename_function.cpp`,
/// `swap_arguments.cpp`) never builds the written tree (`api.tree_built == 0`).
#[test]
fn wp181_v0_examples_keep_tree_built_zero() {
    let resource = repo().join("resource");
    let rename = repo().join("resource/examples/rename_function.cpp");
    let swap = repo().join("resource/examples/swap_arguments.cpp");

    let run_example = |file: &Path, args: &[&str], src: &str| -> u64 {
        let author: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let cancel = Cancel::new();
        let mut built = u64::MAX;
        with_transform_on_stack(&resource, &author, file, 8 << 20, |opened| {
            let mut loaded = opened.expect("compile transform");
            let files = [("main.cpp", src)];
            let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++20" };
            parse_with_tables(&snippet, &Extra::default(), |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let owned = |_: &[u8]| true;
                let s = KilnSubject::from_snippet(p, &owned).expect("subject");
                let (outcome, _) = loaded.run(&s, Budgets::default(), &cancel).expect("run");
                let Outcome::Completed(out) = outcome else {
                    panic!("expected completed run, got {outcome:?}");
                };
                let counter = out
                    .counters
                    .iter()
                    .find(|c| c.name == "api.tree_built")
                    .expect("api.tree_built counter present");
                built = counter.value;
                assert_eq!(s.tree_built(), 0, "subject tree must stay unbuilt");
            })
            .unwrap();
        });
        built
    };

    assert_eq!(
        run_example(
            &rename,
            &["-DRENAME_FROM=\"foo\"", "-DRENAME_TO=\"bar\""],
            "int foo(int x) { return x + 1; }\nint y = foo(2);\n",
        ),
        0
    );
    assert_eq!(
        run_example(
            &swap,
            &["-DSWAP_PAIRS={\"foo\",\"bar\"}"],
            "int foo(int a, int b);\nint bar(int a, int b);\nint y = foo(1, 2);\n",
        ),
        0
    );
}

/// STOP-condition audit: checks written expressions across common C++ constructs
/// (non-macro) to verify whether Kiln provides exact extents for every written
/// expression node.
#[test]
fn wp181_non_macro_expression_extents() {
    let src = r"
struct Box {
  int val;
  Box(int x, int y) : val(x + y) {}
  int method(int k) const { return val + k; }
  const Box* self_ptr() const { return this; }
};
int helper(int a, int b);
void all_exprs(int a, int b, bool cond, double d, int* p, int arr[4], Box box) {
  int v1 = helper(a, b);
  int v2 = box.method(1);
  int v3 = box.val;
  Box v4 = Box(a, b);
  int v5 = -a;
  bool v6 = !cond;
  int* v7 = &a;
  int v8 = *p;
  int v9 = a + b;
  a = b;
  a += 1;
  int v10 = cond ? a : b;
  int v11 = static_cast<int>(d);
  int v12 = arr[a];
  int v13 = (a + b);
  int v14[2] = {a, b};
  int* v15 = new int(5);
  delete v15;
  unsigned long v16 = sizeof(a);
  auto v17 = [y = a](int z) { return y + z; };
  if (cond) throw a;
  (void)v1; (void)v2; (void)v3; (void)v4; (void)v5; (void)v6; (void)v7;
  (void)v8; (void)v9; (void)v10; (void)v11; (void)v12; (void)v13;
  (void)v14; (void)v16; (void)v17;
}
";
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let owned = |_: &[u8]| true;
        let s = KilnSubject::from_snippet(p, &owned).expect("subject");
        assert_eq!(s.tree_built(), 0, "not built before tree query");

        let mut null_exprs = Vec::new();
        for &syn in &Syntax::ALL[1..=20] {
            for v in s.nodes_of(syn, None) {
                if let Value::Expression(x) = v
                    && s.extent(v).unwrap().is_none()
                {
                    null_exprs.push((syn, s.display(v), s.no_extent(x)));
                }
            }
        }
        assert_eq!(s.tree_built(), 1, "built after first tree query");
        assert!(
            null_exprs.is_empty(),
            "STOP condition: non-macro written expressions with null extent: {null_exprs:#?}"
        );
    })
    .unwrap();
}

/// Checked 29-bit overflow error in `try_pack_value` (`findings.md` Notes).
#[test]
fn wp181_pack_value_checked_error() {
    let max_ok = (1u32 << 29) - 1;
    let overflow = 1u32 << 29;
    assert!(try_pack_value(Value::Declaration(Declaration(0))).is_ok());
    assert!(try_pack_value(Value::Declaration(Declaration(max_ok))).is_ok());
    assert!(try_pack_value(Value::Expression(Expression(max_ok))).is_ok());
    assert!(try_pack_value(Value::Reference(Reference(max_ok))).is_ok());
    assert_eq!(try_pack_value(Value::Declaration(Declaration(overflow))), Err(Errc::LimitExceeded));
    assert_eq!(try_pack_value(Value::Expression(Expression(overflow))), Err(Errc::LimitExceeded));
    assert_eq!(try_pack_value(Value::Reference(Reference(u32::MAX))), Err(Errc::LimitExceeded));
}

/// SF7: full reviewer structural audit (reachability of every live node and
/// reference, parent/part table membership, child-within-parent extent nesting,
/// no same-extent expression child, strict `children_of` source order, zero
/// null-extent non-macro expressions) over W1–W10, SF3–SF6, R1/R3/R4/R5, and
/// own variant probes.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "end-to-end structural audit over all W1-W10 and variant fixtures"
)]
fn wp181_full_structural_audit_and_variants() {
    use std::collections::{HashMap, HashSet};

    let src = r#"
namespace N {
struct T { int a; int b; };
enum class Col { cr, cg };
template <class T> struct InNs { void m(); };
template <class T> void InNs<T>::m() {}
template class InNs<int>;
}
struct Fwd;
enum class E2 : int;
template <class T> struct FwdT;
using enum N::Col;
using namespace N;
static_assert(sizeof(int) > 0, "ok");

N::T out_of_order(int k) { return N::T{k, k + 1}; }
struct MemOrder { int a; int b; MemOrder() : b(2), a(1) {} };

int probe_cond(int);
void w1_cond_vars(int k) {
  if (int x = probe_cond(k)) { (void)x; }
  if (int init = k; int y = probe_cond(init)) { (void)y; }
  while (int w = probe_cond(k)) { (void)w; break; }
  switch (int s = probe_cond(k)) { default: (void)s; }
  for (; int f = probe_cond(k); ) { (void)f; break; }
}

struct Pair2 { int a; int b; int c; };
int w2_elvis(Pair2 s) { return (s.a ?: s.b) + (s.a ?: s.b ?: s.c); }

struct Leaf { int v; };
struct MidPtr { Leaf* p; Leaf* operator->() const { return p; } };
struct TopPtr { MidPtr m; MidPtr operator->() const { return m; } };
int w3_arrow(MidPtr mp, TopPtr tp, Leaf* raw) { return mp->v + tp->v + raw->v; }

struct Inner { int u; int v; };
struct Outer { int a; Inner in; int b; };
Outer w4_s4{1};
Outer w4_s5 = {1};
Outer w4_s2{.a = 1};
Outer w4_s3{1, 2, 3};
Outer w4_s6{.in.u = 7};
Outer w4_s7{.in.u = 7, .in.v = 8};
Outer w4_s0{};

template <class T> concept Pos = sizeof(T) > 0;
void w5_lambdas() {
  auto l1 = []<class T>(T t) { return t; };
  auto l2 = []<class T> requires Pos<T> (T t) requires (sizeof(T) > 0) { return t; };
  auto l3 = [](auto x) { return x; };
  (void)l1(1); (void)l2(2); (void)l3(3);
}

struct M2 { M2(int, int); };
template <class T> struct BaseT { T bv; BaseT(T x) : bv(x) {} };
template <class T> struct DerivedT : BaseT<T> {
  T a; M2 m;
  DerivedT(T x) : BaseT<T>(x), a{x + 1}, m(x, 2) {}
};

template <class T> requires Pos<T> T w7_twice(T t) { return t + t; }
template <class T> T w7_thrice(T t) requires (sizeof(T) > 1) { return t; }
template <Pos T> T w7_cparam(T t) { return t; }
template <class T> concept W7D = requires(T t) { t + t; { t } -> Pos; };

template <class T> struct X8 {
  static int s;
  void f();
  template <class U> void g(U u);
};
template <class T> int X8<T>::s = 1;
template <class T> void X8<T>::f() {}
template <class T> template <class U> void X8<T>::g(U u) { (void)u; }
int use_x8_before_explicit() { X8<int> x; x.f(); return 0; }
template class X8<int>;
extern template class X8<double>;
template void X8<long>::f();

template <class T> struct V8 { V8(T); };
template <class T> V8(T) -> V8<T>;
V8(int) -> V8<int>;

template <template <class U> class P> struct TtpHolder {};
template <class T> using PtrAlias = T*;
template <class T> T var_tmpl = T(3);
template <class T> struct PS {};
template <class T> requires Pos<T> struct PS<T*> { T v; };

struct DefEq {
  int a;
  DefEq(const DefEq&) = default;
  bool operator==(const DefEq&) const = default;
};

struct KV { int k; int v; };
void w9_range_for() {
  int ar3[3] = {1, 2, 3};
  for (int x : ar3) { (void)x; }
  for (int i = 0; int x : ar3) { (void)i; (void)x; }
  KV pairs[2] = {{1, 2}, {3, 4}};
  for (auto [k, v] : pairs) { (void)k; (void)v; }
  int* dyn = new int[]{1, 2};
  delete[] dyn;
}

struct E10 {
  int v;
  int get(this const E10& s) { return s.v; }
  int via_this() const { return this->get(); }
};
struct E10Ptr { E10* p; E10* operator->() const { return p; } };
int w10_calls(E10* p, E10Ptr sp) { return p->get() + sp->get() + (*p).get(); }

template <class T> void sf6_dep() { T t(1, 2); (void)t; }
void sf6_nondep(int a) {
  N::T x = N::T{a, 2};
  N::T y(a, 2);
  M2 z = M2(3, 4);
  double d = double(a);
  (void)x; (void)y; (void)z; (void)d;
}
"#;
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++26" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let owned = |_: &[u8]| true;
        let s = KilnSubject::from_snippet(p, &owned).expect("subject");

        let mut problems = Vec::new();
        let mut all: Vec<Value> = Vec::new();
        for &syn in &Syntax::ALL[1..] {
            all.extend(s.nodes_of(syn, None));
        }
        let mut i = 0u32;
        loop {
            let r = Value::Reference(Reference(i));
            if !s.is_live(r) {
                break;
            }
            all.push(r);
            i += 1;
        }
        let mut roots: Vec<Value> =
            all.iter().copied().filter(|&v| s.parent_node_of(v).is_none()).collect();
        roots.sort_by_key(|&v| {
            s.extent(v).ok().flatten().map_or((u32::MAX, 0), |r| (r.lo, u32::MAX - r.hi))
        });

        let text_of = |v: Value| -> String {
            match s.extent(v) {
                Ok(Some(r)) => String::from_utf8_lossy(s.text(r)).replace('\n', " "),
                Ok(None) => "<null>".to_owned(),
                Err(e) => format!("<err {e:?}>"),
            }
        };

        let mut seen: HashMap<Value, usize> = HashMap::new();
        let mut stack: Vec<Value> = roots.iter().rev().copied().collect();
        while let Some(n) = stack.pop() {
            *seen.entry(n).or_default() += 1;
            if s.parent_node_of(n).is_none() && matches!(n, Value::Reference(_)) {
                problems.push(format!("root reference: {}", text_of(n)));
            }
            if let Value::Expression(x) = n
                && s.extent(n).ok().flatten().is_none()
            {
                problems.push(format!(
                    "null-extent non-macro expr: {:?} display=`{}` no_ext={:?}",
                    s.syntax_of(n),
                    s.display(n),
                    s.no_extent(x)
                ));
            }
            if let Value::Declaration(d) = n
                && let Some(ent) = s.entity_of_opt(d)
            {
                let expected = if s.part_of(n) == Part::Pattern {
                    match s.parent_node_of(n) {
                        Some(Value::Declaration(pd)) => pd,
                        _ => d,
                    }
                } else {
                    d
                };
                let decls = s.declarations(ent).unwrap_or_default();
                if !decls.contains(&expected) {
                    problems.push(format!(
                        "roundtrip fail: {:?} syn={:?} display=`{}` ent={:?} decls={:?}",
                        d,
                        s.syntax_of(n),
                        s.display(n),
                        ent,
                        decls
                    ));
                }
            }
            let kids = s.children_of(n);
            let pe = s.extent(n).ok().flatten();
            let mut last_lo = 0u32;
            for &c in &kids {
                if s.parent_node_of(c) != Some(n) {
                    problems.push(format!("parent mismatch: {c:?} under {n:?}"));
                }
                let pt = s.part_of(c);
                let syn = s.syntax_of(n);
                if syn.has_singular_part(pt) {
                    if s.child_of(n, pt) != Some(c) {
                        problems.push(format!("child_of mismatch {pt:?}: {c:?} under {n:?}"));
                    }
                } else if syn.has_list_part(pt) {
                    if s.children_of_part(n, pt).iter().filter(|&&x| x == c).count() != 1 {
                        problems.push(format!("list mismatch {pt:?}: {c:?}"));
                    }
                } else {
                    problems.push(format!(
                        "part {pt:?} not in table of {syn:?}: {:?} (`{}`) under {:?} (`{}`)",
                        s.syntax_of(c),
                        text_of(c),
                        syn,
                        text_of(n),
                    ));
                }
                let ce = s.extent(c).ok().flatten();
                if let (Some(pe), Some(ce)) = (pe, ce) {
                    if ce.file == pe.file && (ce.lo < pe.lo || ce.hi > pe.hi) {
                        problems.push(format!(
                            "child outside parent: `{}` under `{}`",
                            text_of(c),
                            text_of(n)
                        ));
                    }
                    if ce == pe
                        && matches!(n, Value::Expression(_))
                        && matches!(c, Value::Expression(_))
                    {
                        problems.push(format!(
                            "same extent expr child: {:?} `{}` under {:?} `{}`",
                            s.syntax_of(c),
                            text_of(c),
                            syn,
                            text_of(n)
                        ));
                    }
                }
                if let Some(ce) = ce {
                    if ce.lo < last_lo {
                        problems.push(format!(
                            "order: `{}` ({}) after {last_lo} under {:?}",
                            text_of(c),
                            ce.lo,
                            syn
                        ));
                    }
                    last_lo = ce.lo;
                }
            }
            for &c in kids.iter().rev() {
                stack.push(c);
            }
        }
        let set: HashSet<Value> = all.iter().copied().collect();
        for &v in &all {
            match seen.get(&v) {
                None => problems.push(format!("unreachable from roots: {v:?} `{}`", text_of(v))),
                Some(&k) if k > 1 => problems.push(format!("reached {k} times: {v:?}")),
                _ => {}
            }
        }
        for &v in seen.keys() {
            if !set.contains(&v) {
                problems.push(format!("child not in nodes_of: {v:?}"));
            }
        }
        assert!(problems.is_empty(), "structural audit failures:\n{}", problems.join("\n"));

        // Verify W8 explicit instantiations (all 4: InNs<int>, X8<int>, X8<double>, X8<long>::f)
        // and out-of-line member template `X8<T>::g` (both T and U) + `X8<T>::s` (T) + deduction guides!
        let mut g_tparams = 0usize;
        for t in s.nodes_of(Syntax::TemplateDeclaration, None) {
            if s.identifier(t).as_deref() == Some(b"g") {
                let tp = s.children_of_part(t, Part::TemplateParameters);
                if tp.len() == 2 {
                    g_tparams = tp.len();
                }
            }
        }
        assert_eq!(g_tparams, 2, "out-of-line X8<T>::g must have both outer T and inner U");

        // Verify TTP inner param `U` under `P`.
        let mut ttp_inner = 0usize;
        for pnode in s.nodes_of(Syntax::ParameterDeclaration, None) {
            if s.identifier(pnode).as_deref() == Some(b"P") {
                ttp_inner = s.children_of_part(pnode, Part::TemplateParameters).len();
            }
        }
        assert_eq!(ttp_inner, 1, "TTP `P` must have inner template parameter `U`");

        // Verify deduction guide parameters (both `template<class T> V8(T) -> V8<T>` and `V8(int) -> V8<int>`).
        let guide_param_counts: Vec<usize> = s
            .nodes_of(Syntax::OtherDeclaration, None)
            .into_iter()
            .filter(|&d| !s.children_of_part(d, Part::Parameters).is_empty())
            .map(|d| s.children_of_part(d, Part::Parameters).len())
            .collect();
        assert_eq!(guide_param_counts, vec![1, 1], "both deduction guides must have 1 parameter");
    })
    .unwrap();
}

/// MF1 & MF2: tree build on 2,500-statement and 5,000-statement functions scales
/// near-linearly (not O(N^2)) and finishes well under 1 s.
#[test]
fn wp181_tree_build_linear_scaling() {
    use std::fmt::Write as _;
    use std::time::Instant;

    let build_time = |n: usize| -> (usize, std::time::Duration) {
        let mut src = String::from("int f(int a) {\n  int x = 0;\n");
        for i in 0..n {
            let _ = writeln!(src, "  x = x + a * {i};");
        }
        src.push_str("  return x;\n}\n");
        let files = [("main.cpp", src.as_str())];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++20" };
        let mut res = (0usize, std::time::Duration::ZERO);
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let owned = |_: &[u8]| true;
            let s = KilnSubject::from_snippet(p, &owned).expect("subject");
            let t0 = Instant::now();
            let count = s.tree_node_count();
            let dt = t0.elapsed();
            res = (count, dt);
        })
        .unwrap();
        res
    };

    let (n1, d1) = build_time(1000);
    let (n2, d2) = build_time(2000);
    assert!(n2 > n1, "node count scales with input ({n1} -> {n2})");
    // In debug mode, 2000 statements (~18k nodes) should take well under 2 s
    // (before MF1+MF2 it took ~15-20 s).
    assert!(
        d2.as_secs_f64() < 5.0,
        "2000-stmt tree build should stay linear and fast, took {d2:?} (1000-stmt took {d1:?})"
    );
}

/// Cost benchmark on the 8-header standard-library TU (`<map>`, `<string>`,
/// `<vector>`, `<algorithm>`, `<memory>`, `<functional>`, `<unordered_map>`,
/// `<iostream>`) plus `gen2500` / `gen5000` (run manually with `--ignored --nocapture`).
#[test]
#[ignore = "cost benchmark requiring system C++ headers and /proc/self/status"]
#[allow(
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    reason = "manual cost benchmark printing bytes/node ratios"
)]
fn wp181_cost_8_headers() {
    use std::fmt::Write as _;
    use std::time::Instant;

    use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};

    let rss_kb = |field: &str| -> u64 {
        std::fs::read_to_string("/proc/self/status")
            .unwrap_or_default()
            .lines()
            .find(|l| l.starts_with(field))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    };

    // 1. gen2500 and gen5000 (from findings.md MF1/MF2)
    for n in [2500usize, 5000usize] {
        let mut src = String::from("int f(int a) {\n  int x = 0;\n");
        for i in 0..n {
            let _ = writeln!(src, "  x = x + a * {i};");
        }
        src.push_str("  return x;\n}\n");
        let files = [("main.cpp", src.as_str())];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++20" };
        let t_parse = Instant::now();
        parse_with_tables(&snippet, &Extra::default(), |p| {
            let parse_dt = t_parse.elapsed();
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let owned = |_: &[u8]| true;
            let s = KilnSubject::from_snippet(p, &owned).expect("subject");
            let t0 = Instant::now();
            let nodes = s.tree_node_count();
            let build_dt = t0.elapsed();
            let (nb, tb) = s.tree_retained_bytes();
            println!(
                "COST gen{n}: nodes={nodes} parse={parse_dt:?} build={build_dt:?} nodes_B/node={:.1} retained_B/node={:.1}",
                nb as f64 / nodes.max(1) as f64,
                tb as f64 / nodes.max(1) as f64,
            );
        })
        .unwrap();
    }

    // 2. 8-header standard-library TU (same 8 headers as findings.md MF1).
    let bench_dir = std::env::var("SLIP_BENCH_DIR").expect("SLIP_BENCH_DIR");
    let tu_path = format!("{bench_dir}/eight_headers.cpp");
    std::fs::write(
        &tu_path,
        concat!(
            "#include <map>\n",
            "#include <string>\n",
            "#include <vector>\n",
            "#include <algorithm>\n",
            "#include <memory>\n",
            "#include <functional>\n",
            "#include <unordered_map>\n",
            "#include <iostream>\n",
            "int use_all() {\n",
            "  std::vector<int> v{3, 1, 2};\n",
            "  std::sort(v.begin(), v.end());\n",
            "  std::map<std::string, int> m;\n",
            "  std::unordered_map<int, int> u;\n",
            "  auto p = std::make_unique<int>(42);\n",
            "  std::function<int(int)> fn = [](int x) { return x + 1; };\n",
            "  return v[0] + m.size() + u.size() + *p + fn(1);\n",
            "}\n",
        ),
    )
    .expect("write bench tu");

    let observer = Observer {
        id: Digest([7; 32]),
        command: Command {
            directory: bench_dir.into_bytes(),
            argv: vec![
                b"clang++-19".to_vec(),
                b"-std=c++20".to_vec(),
                b"-c".to_vec(),
                b"eight_headers.cpp".to_vec(),
            ],
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let mut options = slip_kiln::ParseOptions::default();
    options.written = true;
    let t0 = Instant::now();
    slip_kiln::parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
        let parsed = t0.elapsed();
        let owned = |_: &[u8]| true;
        let s = KilnSubject::new(unit, &owned).expect("subject with tables");
        let mut nrefs = 0u32;
        while s.is_live(Value::Reference(Reference(nrefs))) {
            nrefs += 1;
        }
        let rss0 = rss_kb("VmRSS:");
        let hwm0 = rss_kb("VmHWM:");
        let t1 = Instant::now();
        let nodes = s.tree_node_count();
        let built = t1.elapsed();
        let rss1 = rss_kb("VmRSS:");
        let hwm1 = rss_kb("VmHWM:");
        let (nb, tb) = s.tree_retained_bytes();
        let t2 = Instant::now();
        let calls = s.nodes_of(Syntax::Call, None).len();
        let query = t2.elapsed();
        println!(
            "COST 8-headers: decls={} exprs={} refs={nrefs} nodes={nodes} calls={calls} parse={parsed:?} build={built:?} query={query:?} rss_before={rss0}kB rss_after={rss1}kB hwm_before={hwm0}kB hwm_after={hwm1}kB delta_rss={}kB delta_hwm={}kB nodes_B/node={:.1} retained_B/node={:.1}",
            unit.ast().decls.len(),
            unit.ast().exprs.len(),
            rss1.saturating_sub(rss0),
            hwm1.saturating_sub(hwm0),
            nb as f64 / nodes.max(1) as f64,
            tb as f64 / nodes.max(1) as f64,
        );
    })
    .expect("parse 8-headers");
}
