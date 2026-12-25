//! WP-208 FR1: MF1 shared-DAG regression tests (with exact walk work guards,
//! WP-235) and order-/warmth-independence across own variants (base classes,
//! default template arguments, `decltype`, NTTP class types, function types,
//! member pointers, and type+value mixes), at `limit - 1`, at the limit, and
//! past it, with both `names: false` and `names: true`.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use slip_digest::query::{Keys, NoKey};
use slip_digest::{Cause, Detail, DigestWork, Input, Options, ReadOnly};
use slip_kiln::kiln::ast::DeclId;
use slip_model::Digest;
use slip_model::keys::RuleTable;

const TOO_DEEP: Cause = Cause::Unaccounted("walk/depth");

fn shuffle<T: Clone>(v: &[T], seed: u64) -> Vec<T> {
    let mut out = v.to_vec();
    let mut s = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    for i in (1..out.len()).rev() {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let j = usize::try_from(s >> 33).unwrap() % (i + 1);
        out.swap(i, j);
    }
    out
}

fn digest_counted(label: &str, src: &str, names: bool, max_steps: u64) -> (usize, DigestWork) {
    let src = src.to_owned();
    let label = label.to_owned();
    common::on_walk_stack(move || {
        let files = [("main.cpp", src.as_str())];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{label}: parse errors:\n{}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let opts = Options {
                    rules: &rules,
                    read_only: ReadOnly::NO_FILE,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names,
                    rule_use: false,
                    owned_lists: false,
                    symbols: false,
                    reach_net: false,
                    tokens: &[],
                };
                let (out, work) = slip_digest::digest_counted(&input, &opts);
                let deep = out.causes.iter().filter(|(_, c)| *c == TOO_DEEP).count();
                eprintln!(
                    "MF1 {label}: names={names} work={} ({work:?}) walk/depth={deep}",
                    work.total()
                );
                assert!(
                    work.total() <= max_steps,
                    "{label}: work {} > guard {max_steps} (exponential/unmemoised blowup? {work:?})",
                    work.total(),
                );
                (deep, work)
            },
        )
        .expect("parses")
    })
}

/// MF1 regression (a): typedef DAG `P<T{k-1}, T{k-1}>`, `n = 66` and `n = 600`.
#[test]
fn mf1_typedef_dag_symmetric() {
    for n in [66usize, 600] {
        let mut s = String::from("template <class A, class B> struct P {};\ntypedef int T0;\n");
        for k in 1..=n {
            writeln!(s, "typedef P<T{0}, T{0}> T{k};", k - 1).unwrap();
        }
        writeln!(s, "void f(T{n});").unwrap();
        let budget = if n == 600 { 1_000_000 } else { 100_000 };
        let (deep, _) = digest_counted(&format!("typedef_sym_{n}"), &s, false, budget);
        assert!(deep > 0, "typedef_sym_{n} must produce walk/depth");
    }
}

/// MF1 regression (b): value DAG `&g<v{k-1}, v{k-1}>`, `n = 80` and `n = 600`.
#[test]
fn mf1_value_dag() {
    for n in [80usize, 600] {
        let mut s = String::from("template <auto A, auto B> int g = 0;\nint x0;\n");
        s.push_str("constexpr int* v0 = &x0;\n");
        for k in 1..=n {
            writeln!(s, "constexpr int* v{k} = &g<v{0}, v{0}>;", k - 1).unwrap();
        }
        let budget = if n == 600 { 1_500_000 } else { 100_000 };
        let (deep, _) = digest_counted(&format!("value_dag_{n}"), &s, false, budget);
        assert!(deep > 0, "value_dag_{n} must produce walk/depth");
    }
}

/// MF1 regression (c): alias template, cold first, `D<D<...66...<int>>>`.
#[test]
fn mf1_alias_cold_first() {
    let mut s = String::from(
        "template <class A, class B> struct P {};\ntemplate <class T> using D = P<T, T>;\n",
    );
    let mut t = String::from("int");
    for _ in 0..66 {
        t = format!("D<{t}>");
    }
    writeln!(s, "void f({t});").unwrap();
    let (deep, _) = digest_counted("alias_cold_66", &s, false, 50_000);
    assert!(deep > 0, "alias_cold_66 must produce walk/depth");
}

/// MF1 regression (d): asymmetric typedef DAG `P<T{k-1}, Q<Q<T{k-1}>>>`,
/// `n = 60` and `n = 600`.
#[test]
fn mf1_typedef_dag_asymmetric() {
    for n in [60usize, 600] {
        let mut s = String::from(
            "template <class A, class B> struct P {};\ntemplate <class A> struct Q {};\ntypedef int T0;\n",
        );
        for k in 1..=n {
            writeln!(s, "typedef P<T{0}, Q<Q<T{0}>>> T{k};", k - 1).unwrap();
        }
        writeln!(s, "void f(T{n});").unwrap();
        let budget = if n == 600 { 1_000_000 } else { 100_000 };
        let (deep, _) = digest_counted(&format!("typedef_asym_{n}"), &s, false, budget);
        assert!(deep > 0, "typedef_asym_{n} must produce walk/depth");
    }
}

/// MF1 linear slowdown regression: 3000 uses of `W^66<int>` (just over
/// `DEPTH_LIMIT` in a function parameter) must hit the abort memo in O(1)
/// per use rather than re-walking 66 levels 3000 times.
#[test]
fn mf1_linear_3000_uses_w66() {
    let mut s = String::from("template <class T> struct W {};\n");
    let mut w = String::from("int");
    for _ in 0..66 {
        w = format!("W<{w}>");
    }
    writeln!(s, "using W66 = {w};\nW66 warm;").unwrap();
    for i in 0..3000 {
        writeln!(s, "void f{i}(W66);").unwrap();
    }
    let (deep, work) = digest_counted("linear_3000_w66", &s, false, 500_000);
    assert!(
        work.type_steps <= 40_000,
        "linear_3000_w66 type_steps={} exceeded memoised budget <= 40,000 \
         (unmemoised re-walk is > 200,000)",
        work.type_steps
    );
    assert!(deep >= 3000, "expected >= 3000 walk/depth units, got {deep}");
}

// ---------------------------------------------------------------------------
// Own variants: 7 shapes x (limit-1, at-limit, past-limit) x (names: false/true)
// x 4 #include orders x warm-vs-cold `query::Keys`, plus deep DAGs (names: false).
// ---------------------------------------------------------------------------

type UnitMap = BTreeMap<Digest, (Digest, Option<Cause>)>;
type NamedUnits = BTreeMap<String, Vec<(Digest, Digest, Option<Cause>)>>;

#[derive(Debug, PartialEq, Eq)]
struct VariantSnap {
    /// Units keyed by `(key, digest, cause)` excluding `<order>`.
    units: UnitMap,
    /// Named units `(name -> (key, digest, cause))` when `names == true`.
    by_name: NamedUnits,
    /// Cold `query::Keys` result multiset.
    cold_keys: Vec<String>,
    problems: Vec<String>,
    work: DigestWork,
}

fn fmt_key_res(r: &Result<Digest, NoKey>) -> String {
    match r {
        Ok(d) => format!("ok {:02x}{:02x}{:02x}{:02x}", d.0[0], d.0[1], d.0[2], d.0[3]),
        Err(e) => format!("{e:?}"),
    }
}

fn check_query_keys(
    input: &Input<'_>,
    ents: &[DeclId],
    names: bool,
    by_name: &NamedUnits,
) -> (Vec<String>, Vec<String>) {
    let mut cold: BTreeMap<DeclId, Result<Digest, NoKey>> = BTreeMap::new();
    for &e in ents {
        let mut k = Keys::new(input);
        cold.insert(e, k.key_id(e));
    }
    let mut problems = Vec::new();
    let orders = [
        ("asc", ents.to_vec()),
        ("desc", ents.iter().rev().copied().collect()),
        ("shuf7", shuffle(ents, 7)),
        ("shuf42", shuffle(ents, 42)),
    ];
    for (ord_name, order) in orders {
        let mut k = Keys::new(input);
        for e in order {
            let r = k.key_id(e);
            if r != cold[&e] {
                problems.push(format!(
                    "{ord_name}: {e:?} warm {} vs cold {}",
                    fmt_key_res(&r),
                    fmt_key_res(&cold[&e])
                ));
            }
        }
    }
    if names {
        let cold_ok: BTreeSet<Digest> = cold.values().filter_map(|r| r.ok()).collect();
        for (nm, v) in by_name {
            for (key, _, cause) in v {
                if cause.is_none() && !cold_ok.contains(key) && !nm.contains('<') {
                    problems.push(format!("digest determinate {nm} has no cold Keys entity"));
                }
            }
        }
    }
    let mut cold_keys: Vec<String> = cold.values().map(fmt_key_res).collect();
    cold_keys.sort();
    (cold_keys, problems)
}

fn run_variant_snap(files: &[(&str, String)], names: bool) -> VariantSnap {
    let files: Vec<(String, String)> =
        files.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect();
    common::on_walk_stack(move || {
        let refs: Vec<(&str, &str)> = files.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let snippet = slip_kiln::snippet::Snippet {
            files: &refs,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "parse errors:\n{}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let opts = Options {
                    rules: &rules,
                    read_only: ReadOnly::NO_FILE,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names,
                    rule_use: false,
                    owned_lists: false,
                    symbols: false,
                    reach_net: false,
                    tokens: &[],
                };
                let (out, work) = slip_digest::digest_counted(&input, &opts);
                let causes: BTreeMap<Digest, Cause> = out.causes.iter().copied().collect();
                let name_map: BTreeMap<Digest, &str> =
                    out.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
                let mut units: UnitMap = BTreeMap::new();
                let mut by_name: NamedUnits = BTreeMap::new();
                for g in &out.digests.groups {
                    for u in g.units.iter().flatten() {
                        if let Some(&nm) = name_map.get(&u.key) {
                            if nm.starts_with("<order>") {
                                continue;
                            }
                            by_name.entry(nm.to_owned()).or_default().push((
                                u.key,
                                u.digest,
                                causes.get(&u.key).copied(),
                            ));
                        } else if g.class == slip_model::digests::GroupClass::Tu {
                            continue;
                        }
                        units.insert(u.key, (u.digest, causes.get(&u.key).copied()));
                    }
                }
                for v in by_name.values_mut() {
                    v.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
                }
                let k0 = Keys::new(&input);
                let mut ents: Vec<DeclId> = p.ast.decls.ids().map(|d| k0.entity(d)).collect();
                ents.sort_by_key(|d| d.index());
                ents.dedup();
                let (cold_keys, problems) = check_query_keys(&input, &ents, names, &by_name);
                VariantSnap { units, by_name, cold_keys, problems, work }
            },
        )
        .expect("parses")
    })
}

/// Checks 4 `#include` orders and warm-vs-cold `query::Keys` for both
/// `names: false` and `names: true`, verifying `under_prefix` (`limit - 1`) and
/// `exact_prefix` (`at limit`) stay clean while `over_prefix` (`past limit`)
/// produces `walk/depth`, all byte-identical across all 4 orders.
fn check_variant_4_orders(
    label: &str,
    prefix: &str,
    blocks: &[String],
    under_prefix: &str,
    exact_prefix: &str,
    over_prefix: &str,
) {
    let idx: Vec<usize> = (0..blocks.len()).collect();
    let perms =
        [idx.clone(), idx.iter().rev().copied().collect(), shuffle(&idx, 3), shuffle(&idx, 11)];
    for names in [false, true] {
        let mut first: Option<VariantSnap> = None;
        let mut max_work = 0u64;
        let mut failures = Vec::new();
        for (pi, perm) in perms.iter().enumerate() {
            let mut files: Vec<(&str, String)> = vec![("prefix.h", prefix.to_owned())];
            let hdr_names: Vec<String> = (0..blocks.len()).map(|i| format!("b{i}.h")).collect();
            for (i, b) in blocks.iter().enumerate() {
                files.push((hdr_names[i].as_str(), b.clone()));
            }
            let mut main = String::from("#include \"prefix.h\"\n");
            for &i in perm {
                writeln!(main, "#include \"b{i}.h\"").unwrap();
            }
            files.push(("main.cpp", main));
            let s = run_variant_snap(&files, names);
            max_work = max_work.max(s.work.total());
            for p in &s.problems {
                failures.push(format!("{label} names={names} order={pi}: {p}"));
            }
            if let Some(f) = &first {
                if f.units != s.units {
                    failures.push(format!("{label} names={names} order={pi}: units differ"));
                }
                if f.by_name != s.by_name {
                    failures.push(format!("{label} names={names} order={pi}: named units differ"));
                }
                if f.cold_keys != s.cold_keys {
                    failures.push(format!("{label} names={names} order={pi}: cold keys differ"));
                }
            } else {
                first = Some(s);
            }
        }
        let first = first.unwrap();
        let deep = first.units.values().filter(|(_, c)| *c == Some(TOO_DEEP)).count();
        eprintln!(
            "VARIANT {label}: names={names} max_work={max_work} units={} walk/depth={deep}",
            first.units.len()
        );
        assert!(max_work <= 50_000, "{label} names={names}: max_work={max_work} > 50,000");
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        assert!(deep > 0, "{label} names={names}: expected at least one walk/depth unit");
        if names {
            let find_causes = |exact_name: &str| -> Vec<Option<Cause>> {
                first
                    .by_name
                    .get(exact_name)
                    .map(|v| v.iter().map(|(_, _, c)| *c).collect())
                    .unwrap_or_default()
            };
            let u_c = find_causes(under_prefix);
            let e_c = find_causes(exact_prefix);
            let o_c = find_causes(over_prefix);
            assert!(
                !u_c.is_empty() && u_c.iter().all(Option::is_none),
                "{label}: {under_prefix} (limit-1) must be clean, got {u_c:?}"
            );
            assert!(
                !e_c.is_empty() && e_c.iter().all(Option::is_none),
                "{label}: {exact_prefix} (at-limit) must be clean, got {e_c:?}"
            );
            assert!(
                !o_c.is_empty() && o_c.contains(&Some(TOO_DEEP)),
                "{label}: {over_prefix} (past-limit) must carry walk/depth, got {o_c:?}"
            );
        }
    }
}

/// Nested class chain `D1::...::D{n}` (`key` height = `n`, `type_digest(DT)` height = `n + 1`).
fn d_anchor(n: usize) -> (String, String) {
    let mut s = String::new();
    for i in 1..=n {
        writeln!(s, "struct D{i} {{").unwrap();
    }
    s.push_str("static const int v = 1;\nstatic int sv;\n");
    for _ in 1..=n {
        s.push_str("};\n");
    }
    let mut path = String::from("D1");
    for i in 2..=n {
        write!(path, "::D{i}").unwrap();
    }
    writeln!(s, "using DT = {path};").unwrap();
    (s, path)
}

fn ptrs(base: &str, m: usize) -> String {
    format!("{base}{}", "*".repeat(m))
}

/// Own Variant 1: shared DAGs through **base classes** (limit-1, at-limit,
/// past-limit, 4 orders, warm vs cold, `names: false` & `names: true`, plus
/// 66-level binary base-class DAG).
#[test]
fn variant_1_base_classes_dag() {
    let (mut prefix, _) = d_anchor(150);
    prefix.push_str(
        "template <class T> struct Tag {};\n\
         template <class A, class B> struct Join : A, B {};\n\
         template <class T> struct L : T {};\n\
         template <class T> struct R : T {};\n",
    );
    // `type_digest(DT *^m)` has height 151 + m.
    // `Join<L<Tag<X>>, R<Tag<X>>>`: 3 template levels (+9) + (151 + m) = 160 + m.
    // Inside `struct B : Join<...> {}`: `decl_stream` (+1) -> total depth 161 + m.
    // m = 38 -> 199 (limit-1), m = 39 -> 200 (at limit), m = 40 -> 201 (past limit).
    let x_u = ptrs("DT", 38);
    let x_e = ptrs("DT", 39);
    let x_o = ptrs("DT", 40);
    writeln!(prefix, "using BU = Join<L<Tag<{x_u}>>, R<Tag<{x_u}>>>;").unwrap();
    writeln!(prefix, "using BE = Join<L<Tag<{x_e}>>, R<Tag<{x_e}>>>;").unwrap();
    writeln!(prefix, "using BO = Join<L<Tag<{x_o}>>, R<Tag<{x_o}>>>;").unwrap();
    let blocks = vec![
        "struct BaseUnder : BU {};\n".to_owned(),
        "struct BaseExact : BE {};\n".to_owned(),
        "struct BaseOver : BO {};\n".to_owned(),
        "BU* warm_bu;\nBE* warm_be;\nBO* warm_bo;\n".to_owned(),
    ];
    check_variant_4_orders("base_classes", &prefix, &blocks, "BaseUnder", "BaseExact", "BaseOver");

    // Full 66-deep binary DAG through base classes (`names: false`).
    let mut dag = String::from(
        "template <class T> struct L : T {};\n\
         template <class T> struct R : T {};\n\
         template <class A, class B> struct Der : A, B {};\n\
         struct B0 {};\n",
    );
    for k in 1..=66 {
        writeln!(dag, "typedef Der<L<B{0}>, R<B{0}>> B{k};", k - 1).unwrap();
    }
    dag.push_str("struct Leaf : B66 {};\n");
    let (deep, _) = digest_counted("variant1_base_dag_66", &dag, false, 200_000);
    assert!(deep > 0);
}

/// Own Variant 2: shared DAGs through **default template arguments** (limit-1,
/// at-limit, past-limit, 4 orders, warm vs cold, `names: false` & `names: true`,
/// plus 66-deep default-arg DAG).
#[test]
fn variant_2_default_template_args_dag() {
    let (mut prefix, _) = d_anchor(150);
    prefix.push_str("template <class A, class B> struct Pair {};\n");
    // `Def<Pair<X, X>, Pair<X, X>>`: 2 template levels (+6) + (151 + m) = 157 + m;
    // inside `var` (`decl_stream` +1) -> 158 + m.
    // m = 41 -> 199 (limit-1), m = 42 -> 200 (at limit), m = 43 -> 201 (past limit).
    for (tag, m) in [("U", 41usize), ("E", 42), ("O", 43)] {
        let x = ptrs("DT", m);
        writeln!(
            prefix,
            "template <class A = Pair<{x}, {x}>, class B = Pair<{x}, {x}>> struct Def{tag} {{}};"
        )
        .unwrap();
    }
    let blocks = vec![
        "DefU<> def_under;\n".to_owned(),
        "DefE<> def_exact;\n".to_owned(),
        "DefO<> def_over;\n".to_owned(),
        "using WDefE = DefE<>;\nusing WDefO = DefO<>;\n".to_owned(),
    ];
    check_variant_4_orders(
        "default_templ_args",
        &prefix,
        &blocks,
        "def_under",
        "def_exact",
        "def_over",
    );

    // Full 66-deep binary DAG through default template arguments (`names: false`).
    let mut dag = String::from("typedef int T0;\n");
    for k in 1..=66 {
        writeln!(
            dag,
            "template <class A = T{0}, class B = T{0}> struct D{k} {{}};\ntypedef D{k}<> T{k};",
            k - 1
        )
        .unwrap();
    }
    dag.push_str("void use_da(T66);\n");
    let (deep, _) = digest_counted("variant2_defarg_dag_66", &dag, false, 200_000);
    assert!(deep > 0);
}

/// Own Variant 3: shared DAGs through **`decltype`** (limit-1, at-limit,
/// past-limit, 4 orders, warm vs cold, `names: false` & `names: true`, plus
/// 66-deep `decltype` DAG).
#[test]
fn variant_3_decltype_dag() {
    let (mut prefix, _) = d_anchor(150);
    prefix.push_str(
        "template <class A, class B> struct Pair {};\n\
         template <class A, class B> Pair<A, B> mk(A, B);\n",
    );
    // `decltype(mk(mk(X, X), mk(X, X)))` resolves to `Pair<Pair<X, X>, Pair<X, X>>`:
    // 2 template levels (+6) + (151 + m) = 157 + m; inside var (`decl_stream` +1) = 158 + m.
    // m = 41 -> 199 (limit-1), m = 42 -> 200 (at limit), m = 43 -> 201 (past limit).
    let expr_for = |m: usize| {
        let x = ptrs("DT", m);
        format!("decltype(mk(mk(({x})0, ({x})0), mk(({x})0, ({x})0)))")
    };
    let blocks = vec![
        format!("{} dt_under;\n", expr_for(41)),
        format!("{} dt_exact;\n", expr_for(42)),
        format!("{} dt_over;\n", expr_for(43)),
        format!("using WdtE = {};\nusing WdtO = {};\n", expr_for(42), expr_for(43)),
    ];
    check_variant_4_orders("decltype", &prefix, &blocks, "dt_under", "dt_exact", "dt_over");

    // Full 66-deep binary DAG through `decltype` (`names: false`).
    let mut dag = String::from(
        "template <class A, class B> struct P {};\n\
         template <class A, class B> P<A, B> mk(A, B);\n\
         using T0 = int;\n",
    );
    for k in 1..=66 {
        writeln!(dag, "using T{k} = decltype(mk(T{0}{{}}, T{0}{{}}));", k - 1).unwrap();
    }
    dag.push_str("void use_dt(T66);\n");
    let (deep, _) = digest_counted("variant3_decltype_dag_66", &dag, false, 200_000);
    assert!(deep > 0);
}

/// Own Variant 4: shared DAGs through **NTTP class types** (C++20 structural
/// class NTTP, limit-1, at-limit, past-limit, 4 orders, warm vs cold,
/// `names: false` & `names: true`, plus 66-deep NTTP class-type DAG).
#[test]
fn variant_4_nttp_class_types_dag() {
    let (mut prefix, _) = d_anchor(150);
    prefix.push_str(
        "template <class T> struct Box { int v = 0; };\n\
         template <auto A, auto B> struct Nttp {};\n",
    );
    // `Nttp<Box<X>{}, Box<X>{}>`:
    // `Nttp` (+3) -> `write_value(Box<X>{})` (+1) -> `Box<X>` (+3) -> `X` (151 + m) = 158 + m;
    // inside var (`decl_stream` +1): 159 + m.
    // m = 40 -> 199 (limit-1), m = 41 -> 200 (at limit), m = 42 -> 201 (past limit).
    let ty_for = |m: usize| {
        let x = ptrs("DT", m);
        format!("Nttp<Box<{x}>{{}}, Box<{x}>{{}}>")
    };
    let blocks = vec![
        format!("{} nttp_under;\n", ty_for(40)),
        format!("{} nttp_exact;\n", ty_for(41)),
        format!("{} nttp_over;\n", ty_for(42)),
        format!("using WNE = {};\nusing WNO = {};\n", ty_for(41), ty_for(42)),
    ];
    check_variant_4_orders(
        "nttp_class_types",
        &prefix,
        &blocks,
        "nttp_under",
        "nttp_exact",
        "nttp_over",
    );

    // Full 66-deep binary DAG through structural NTTP class types (`names: false`).
    let mut dag = String::from(
        "struct N0 { int v = 0; };\n\
         template <auto A, auto B> struct NB { int v = 0; };\n",
    );
    for k in 1..=66 {
        writeln!(dag, "using N{k} = NB<N{0}{{}}, N{0}{{}}>;", k - 1).unwrap();
    }
    dag.push_str("void use_nb(N66);\n");
    let (deep, _) = digest_counted("variant4_nttp_dag_66", &dag, false, 200_000);
    assert!(deep > 0);
}

/// Own Variant 5: shared DAGs through **function types** (limit-1, at-limit,
/// past-limit, 4 orders, warm vs cold, `names: false` & `names: true`, plus
/// 100-deep function-pointer DAG).
#[test]
fn variant_5_function_types_dag() {
    let (mut prefix, _) = d_anchor(150);
    // `void (*)(void (*)(X, X), void (*)(X, X))`:
    // outer ptr (+1) -> outer fn (+1) -> inner ptr (+1) -> inner fn (+1) -> X (151 + m) = 155 + m;
    // inside var (`decl_stream` +1): 156 + m!
    // m = 43 -> 199 (limit-1), m = 44 -> 200 (at limit), m = 45 -> 201 (past limit).
    for (tag, m) in [("U", 43usize), ("E", 44), ("O", 45)] {
        let x = ptrs("DT", m);
        writeln!(prefix, "using Inner{tag} = void (*)({x}, {x});").unwrap();
        writeln!(prefix, "using Fn{tag} = void (*)(Inner{tag}, Inner{tag});").unwrap();
    }
    let blocks = vec![
        "FnU fn_ty_under;\n".to_owned(),
        "FnE fn_ty_exact;\n".to_owned(),
        "FnO fn_ty_over;\n".to_owned(),
        "InnerE warm_ie;\nInnerO warm_io;\n".to_owned(),
    ];
    check_variant_4_orders(
        "function_types",
        &prefix,
        &blocks,
        "fn_ty_under",
        "fn_ty_exact",
        "fn_ty_over",
    );

    // Full 110-deep binary DAG through function pointer types (`names: false`).
    let mut dag = String::from("using F0 = void(int);\n");
    for k in 1..=110 {
        writeln!(dag, "using F{k} = void(F{0}*, F{0}*);", k - 1).unwrap();
    }
    dag.push_str("F110* use_f;\n");
    let (deep, _) = digest_counted("variant5_fntype_dag_110", &dag, false, 200_000);
    assert!(deep > 0);
}

/// Own Variant 6: shared DAGs through **member pointers** (limit-1, at-limit,
/// past-limit, 4 orders, warm vs cold, `names: false` & `names: true`, plus
/// 110-deep member-pointer DAG).
#[test]
fn variant_6_member_pointers_dag() {
    let (mut prefix, _) = d_anchor(150);
    prefix.push_str("struct Host {};\n");
    // `void (Host::*)(X Host::*, X Host::*)`:
    // outer memptr (+1) -> fn (+1) -> inner memptr (+1) -> X (151 + m) = 154 + m;
    // inside var (`decl_stream` +1): 155 + m!
    // m = 44 -> 199 (limit-1), m = 45 -> 200 (at limit), m = 46 -> 201 (past limit).
    for (tag, m) in [("U", 44usize), ("E", 45), ("O", 46)] {
        let x = ptrs("DT", m);
        writeln!(prefix, "using MpIn{tag} = {x} Host::*;").unwrap();
        writeln!(prefix, "using Mp{tag} = void (Host::*)(MpIn{tag}, MpIn{tag});").unwrap();
    }
    let blocks = vec![
        "MpU mp_under;\n".to_owned(),
        "MpE mp_exact;\n".to_owned(),
        "MpO mp_over;\n".to_owned(),
        "MpInE warm_mpe;\nMpInO warm_mpo;\n".to_owned(),
    ];
    check_variant_4_orders("member_pointers", &prefix, &blocks, "mp_under", "mp_exact", "mp_over");

    // Full 110-deep binary DAG through member pointer types (`names: false`).
    let mut dag = String::from("struct H {};\nusing M0 = int H::*;\n");
    for k in 1..=110 {
        writeln!(dag, "using M{k} = M{0} (H::*)(M{0});", k - 1).unwrap();
    }
    dag.push_str("M110 use_mp;\n");
    let (deep, _) = digest_counted("variant6_memptr_dag_110", &dag, false, 200_000);
    assert!(deep > 0);
}

/// Own Variant 7: **mixes of types and values** (limit-1, at-limit, past-limit,
/// 4 orders, warm vs cold, `names: false` & `names: true`, plus 70-deep
/// interleaved type+value DAG).
#[test]
fn variant_7_mixed_types_and_values_dag() {
    let (mut prefix, d) = d_anchor(150);
    prefix.push_str(
        "template <class T, auto V> struct Mix {};\n\
         template <class T, auto V> int gv = 0;\n",
    );
    // `Mix<X, &gv<X, &D1::...::D150::sv>>`:
    // `Mix` (+3) -> `write_value(&gv<...>)` (+1) -> `gv` (+2) -> `X` (151 + m) = 157 + m;
    // inside var (`decl_stream` +1): 158 + m.
    // m = 41 -> 199 (limit-1), m = 42 -> 200 (at limit), m = 43 -> 201 (past limit).
    for (tag, m) in [("U", 41usize), ("E", 42), ("O", 43)] {
        let x = ptrs("DT", m);
        writeln!(prefix, "using Mix{tag} = Mix<{x}, &gv<{x}, &{d}::sv>>;").unwrap();
    }
    let blocks = vec![
        "MixU mix_under;\n".to_owned(),
        "MixE mix_exact;\n".to_owned(),
        "MixO mix_over;\n".to_owned(),
        "MixE* warm_me;\nMixO* warm_mo;\n".to_owned(),
    ];
    check_variant_4_orders(
        "mixed_types_values",
        &prefix,
        &blocks,
        "mix_under",
        "mix_exact",
        "mix_over",
    );

    // Full 70-deep interleaved type+value DAG (`names: false`).
    let mut dag = String::from(
        "template <class T, auto V> struct MP {};\n\
         template <class T, auto V> int mg = 0;\n\
         int x0;\n\
         using MT0 = int;\n\
         constexpr int* mv0 = &x0;\n",
    );
    for k in 1..=70 {
        writeln!(dag, "using MT{k} = MP<MT{0}, mv{0}>;", k - 1).unwrap();
        writeln!(dag, "constexpr int* mv{k} = &mg<MT{0}, mv{0}>;", k - 1).unwrap();
    }
    dag.push_str("void use_mix(MT70);\n");
    let (deep, _) = digest_counted("variant7_mixed_dag_70", &dag, false, 200_000);
    assert!(deep > 0);
}

/// The units of `files` by name (`<order>` left out), with their digest
/// and cause, under `std`.
fn units_by_name(files: Vec<(String, String)>, std: &'static str, names: bool) -> NamedUnits {
    units_under(files, std, names, RuleTable::empty()).0
}

/// [`units_by_name`] under `rules` (rule use and the lists asked for when
/// there are some), with what the run reports of the rules: rule use,
/// kept, made and fixed.
fn units_under(
    files: Vec<(String, String)>,
    std: &'static str,
    names: bool,
    rules: RuleTable,
) -> (NamedUnits, String) {
    common::on_walk_stack(move || {
        let refs: Vec<(&str, &str)> = files.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let snippet =
            slip_kiln::snippet::Snippet { files: &refs, main: "main.cpp", include: &[""], std };
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "parse errors:\n{}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let opts = Options {
                    rules: &rules,
                    read_only: ReadOnly::NO_FILE,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names,
                    rule_use: !rules.is_empty(),
                    owned_lists: !rules.is_empty(),
                    symbols: false,
                    reach_net: false,
                    tokens: &[],
                };
                let out = slip_digest::digest(&input, &opts);
                let causes: BTreeMap<Digest, Cause> = out.causes.iter().copied().collect();
                let name_map: BTreeMap<Digest, &str> =
                    out.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
                let mut by_name: NamedUnits = BTreeMap::new();
                for g in &out.digests.groups {
                    for u in g.units.iter().flatten() {
                        let nm = name_map.get(&u.key).copied().unwrap_or("?");
                        // Without names, the units of the files (whose
                        // keys follow the order of inclusion) are left out.
                        if nm.starts_with("<order>")
                            || (nm == "?" && g.class == slip_model::digests::GroupClass::Tu)
                        {
                            continue;
                        }
                        by_name.entry(nm.to_owned()).or_default().push((
                            u.key,
                            u.digest,
                            causes.get(&u.key).copied(),
                        ));
                    }
                }
                for v in by_name.values_mut() {
                    v.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
                }
                let made: Vec<_> = out.made.iter().map(|m| (m.rule, m.name.clone())).collect();
                let rules = format!(
                    "rule_use={:?} kept={:?} made={made:?} fixed={:?}",
                    out.rule_use, out.kept, out.fixed
                );
                (by_name, rules)
            },
        )
        .expect("parses")
    })
}

/// WP-208 fix round 2, MF-A (the re-check's WA1): a constant `p1` whose
/// child `p0` has a deep stream (a 150-deep class) and whose own stream is
/// shallow, used once inside `m` wrappers and once directly, in both
/// `#include` orders. The computing-mode lookup of `p0`'s pure depth abort
/// at its parent's depth missed, so `deep_use` was `value/order` in one
/// order and `walk/depth` in the other for every `m` from 14 to 20.
#[test]
fn fr2_constant_child_deep_include_order() {
    let mut classes = String::new();
    for i in 1..=150 {
        writeln!(classes, "struct D{i} {{").unwrap();
    }
    for _ in 1..=150 {
        classes.push_str("};\n");
    }
    let path: Vec<String> = (1..=150).map(|i| format!("D{i}")).collect();
    let prefix = format!(
        "namespace std::meta {{ using info = decltype(^^int); template <class T> consteval T extract(info r);\n\
         template <class R> consteval info __kiln_reflect_constant_array(R&& r); }}\n\
         template <auto V> struct A {{}};\n\
         template <class T> struct W {{}};\n\
         {classes}using DT = {};\n\
         constexpr DT* a0[] = {{nullptr, nullptr}};\n\
         constexpr DT* const* p0 = std::meta::extract<DT* const*>(std::meta::__kiln_reflect_constant_array(a0));\n\
         constexpr const void* a1[] = {{p0, p0}};\n\
         constexpr const void* const* p1 = std::meta::extract<const void* const*>(std::meta::__kiln_reflect_constant_array(a1));\n",
        path.join("::")
    );
    for m in 14..=20 {
        let deep = format!("{}A<p1>{}* deep_use;\n", "W<".repeat(m), ">".repeat(m));
        let shallow = "A<p1>* shallow_use;\n".to_owned();
        for names in [false, true] {
            let mut runs = Vec::new();
            for order in [[0usize, 1], [1, 0]] {
                let blocks = [deep.clone(), shallow.clone()];
                let mut main = String::from("#include \"prefix.h\"\n");
                for i in order {
                    writeln!(main, "#include \"b{i}.h\"").unwrap();
                }
                let files = vec![
                    ("prefix.h".to_owned(), prefix.clone()),
                    ("b0.h".to_owned(), blocks[0].clone()),
                    ("b1.h".to_owned(), blocks[1].clone()),
                    ("main.cpp".to_owned(), main),
                ];
                runs.push(units_by_name(files, "c++26", names));
            }
            assert_eq!(runs[0], runs[1], "m={m} names={names}: the two include orders differ");
            if names {
                let deep_use = &runs[0]["deep_use"];
                assert!(
                    deep_use.iter().all(|u| u.2 == Some(Cause::Unaccounted("walk/depth"))),
                    "m={m}: deep_use {deep_use:?}"
                );
                assert!(runs[0]["shallow_use"].iter().all(|u| u.2.is_none()));
            }
        }
    }
}

/// `prefix.h`, then `b0.h` and `b1.h` in both orders, under `rules`: the
/// units and what is reported of the rules, by order.
fn both_orders(prefix: &str, blocks: [&str; 2], rules: &RuleTable) -> [(NamedUnits, String); 2] {
    [[0usize, 1], [1, 0]].map(|order| {
        let mut main = String::from("#include \"prefix.h\"\n");
        for i in order {
            writeln!(main, "#include \"b{i}.h\"").unwrap();
        }
        let files = vec![
            ("prefix.h".to_owned(), prefix.to_owned()),
            ("b0.h".to_owned(), blocks[0].to_owned()),
            ("b1.h".to_owned(), blocks[1].to_owned()),
            ("main.cpp".to_owned(), main),
        ];
        units_under(files, "c++20", true, rules.clone())
    })
}

fn wrapped(inner: &str, m: usize) -> String {
    format!("{}{inner}{}", "W<".repeat(m), ">".repeat(m))
}

/// WP-208 fix round 3, MF-C1 (the re-check's WA-C1): `f`'s key is a cycle
/// (its type holds a closure, whose key's parent is `f`'s key). `r` asks
/// for it 62 wrappers deep, `q` for `f`'s type 61 deep, and the cut-off
/// falls inside the cycle. A pure depth abort stored for `r` (where `f`
/// was not in progress) was served inside `q` (where it was): `q` was
/// `walk/depth` with `b0.h` first and `key/cycle` with `b1.h` first. Both
/// orders now give the cold walk's `key/cycle`.
#[test]
fn fr3_key_cycle_include_order() {
    let prefix = format!(
        "template <class T> struct W {{}};\ntemplate <auto F> struct A {{}};\nvoid f({}* p);\n",
        wrapped("decltype([] {})", 1)
    );
    let b0 = format!("{}* r;\n", wrapped("A<&f>", 62));
    let b1 = format!("{}* q;\n", wrapped("decltype(&f)", 61));
    let [(a, _), (b, _)] = both_orders(&prefix, [&b0, &b1], &RuleTable::empty());
    assert_eq!(a, b, "the two include orders differ");
    let q = &a["q"];
    assert!(q.iter().all(|u| u.2 == Some(Cause::Unaccounted("key/cycle"))), "q: {q:?}");
}

/// [`fr3_key_cycle_include_order`] with `f` in a namespace renamed by a
/// rule, rule use and the lists on: the units and what is reported of the
/// rules are the same in both orders.
#[test]
fn fr3_key_cycle_include_order_rules() {
    let rules = RuleTable::new(vec![slip_model::keys::Rule {
        kind: slip_model::keys::KeyKind::Namespace,
        parent: slip_model::keys::Parent::Root,
        name: slip_model::keys::Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: slip_model::keys::Parent::Root,
        to_name: slip_model::keys::Name::Identifier(b"legacy".to_vec()),
    }])
    .unwrap();
    let prefix = "template <class T> struct W {};\ntemplate <auto F> struct A {};\n\
                  namespace acme { void f(W<decltype([] {})>* p); void g(); }\n";
    let b0 = format!("{}* r;\n", wrapped("A<&acme::f>", 62));
    let b1 = format!("{}* q;\n", wrapped("decltype(&acme::f)", 61));
    let [a, b] = both_orders(prefix, [&b0, &b1], &rules);
    assert_eq!(a, b, "the two include orders differ");
    let q = &a.0["q"];
    assert!(q.iter().all(|u| u.2 == Some(Cause::Unaccounted("key/cycle"))), "q: {q:?}");
}
