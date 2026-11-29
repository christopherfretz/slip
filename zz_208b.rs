//! WP-208 FR1 re-check probes (untracked, `zz_`), public API.

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use slip_digest::{Cause, Detail, Input, Options, ReadOnly};
use slip_model::keys::RuleTable;

type Named = BTreeMap<String, Vec<String>>;

pub fn digest_named(files: &[(String, String)], std: &str, names: bool) -> (Named, String) {
    let files = files.to_vec();
    let std = std.to_owned();
    common::on_walk_stack(move || {
        let refs: Vec<(&str, &str)> = files.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let snippet = slip_kiln::snippet::Snippet {
            files: &refs,
            main: "main.cpp",
            include: &[""],
            std: &std,
        };
        let rules = RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "parse errors:\n{}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
                let opts = Options {
                    rules: &rules,
                    read_only: ReadOnly::NO_FILE,
                    existing: &[],
                    existing_local: &[],
                    detail: Detail::All,
                    names,
                    rule_use: false,
                    owned_lists: false,
                };
                let out = slip_digest::digest(&input, &opts);
                let causes: BTreeMap<_, Cause> = out.causes.iter().copied().collect();
                let name_map: BTreeMap<_, &str> =
                    out.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
                let mut named: Named = BTreeMap::new();
                for g in &out.digests.groups {
                    for u in g.units.iter().flatten() {
                        let nm = name_map.get(&u.key).copied().unwrap_or("?");
                        if nm.starts_with("<order>") {
                            continue;
                        }
                        named.entry(nm.to_owned()).or_default().push(format!(
                            "{:02x}{:02x}{:02x}{:02x} {:?}",
                            u.digest.0[0],
                            u.digest.0[1],
                            u.digest.0[2],
                            u.digest.0[3],
                            causes.get(&u.key)
                        ));
                    }
                }
                for v in named.values_mut() {
                    v.sort();
                }
                (named, format!("{:?}", out.causes))
            },
        )
        .expect("parses")
    })
}

fn const_dag_prefix(levels: usize) -> String {
    let mut src = String::from(
        "namespace std::meta { using info = decltype(^^int); template <class T> consteval T extract(info r);\n\
         template <class R> consteval info __kiln_reflect_constant_array(R&& r); }\n\
         template <auto V> struct A {};\n\
         template <class T> struct W {};\n\
         constexpr int a0[] = {1, 0};\n\
         constexpr const int* p0 = std::meta::extract<const int*>(std::meta::__kiln_reflect_constant_array(a0));\n",
    );
    for k in 1..=levels {
        writeln!(
            src,
            "constexpr const void* a{k}[] = {{p{j}, p{j}}};\n\
             constexpr const void* const* p{k} = std::meta::extract<const void* const*>(std::meta::__kiln_reflect_constant_array(a{k}));",
            j = k - 1
        )
        .unwrap();
    }
    src
}

fn wrapped(inner: &str, m: usize) -> String {
    format!("{}{inner}{}", "W<".repeat(m), ">".repeat(m))
}

/// A `PtrBase::Const` DAG (`__kiln_reflect_constant_array`) used once deep
/// (inside `m` wrappers) and once shallow, in both `#include` orders.
#[test]
fn zz_const_dag_order() {
    let mut problems = Vec::new();
    let mut seen = Vec::new();
    for levels in [2usize, 3] {
        let prefix = const_dag_prefix(levels);
        for m in 40..=110 {
            let deep = format!("{}* deep_use;\n", wrapped(&format!("A<p{levels}>"), m));
            let shallow = format!("A<p{levels}>* shallow_use;\n");
            let mut runs = Vec::new();
            for order in [[0usize, 1], [1, 0]] {
                let blocks = [deep.clone(), shallow.clone()];
                let mut files = vec![("prefix.h".to_owned(), prefix.clone())];
                files.push(("b0.h".to_owned(), blocks[0].clone()));
                files.push(("b1.h".to_owned(), blocks[1].clone()));
                let mut main = String::from("#include \"prefix.h\"\n");
                for i in order {
                    writeln!(main, "#include \"b{i}.h\"").unwrap();
                }
                files.push(("main.cpp".to_owned(), main));
                runs.push(digest_named(&files, "c++26", true));
            }
            let (a, b) = (&runs[0].0, &runs[1].0);
            let pick = |n: &Named, k: &str| n.get(k).cloned().unwrap_or_default();
            let line = format!(
                "levels={levels} m={m}: deep-first deep_use {:?} shallow_use {:?} | shallow-first deep_use {:?} shallow_use {:?}",
                pick(a, "deep_use"),
                pick(a, "shallow_use"),
                pick(b, "deep_use"),
                pick(b, "shallow_use")
            );
            seen.push(line.clone());
            if a != b {
                let mut diff = Vec::new();
                for k in a.keys().chain(b.keys()) {
                    if a.get(k) != b.get(k) {
                        diff.push(format!("{k}: {:?} vs {:?}", a.get(k), b.get(k)));
                    }
                }
                diff.dedup();
                problems.push(format!("{line}\n   DIFF {}", diff.join("; ")));
            }
        }
    }
    for s in &seen {
        eprintln!("ZZSEEN {s}");
    }
    for p in &problems {
        eprintln!("ZZPROB {p}");
    }
    assert!(problems.is_empty(), "{} problems", problems.len());
}

fn deep_class(n: usize) -> (String, String) {
    let mut s = String::new();
    for i in 1..=n {
        writeln!(s, "struct D{i} {{").unwrap();
    }
    for _ in 1..=n {
        s.push_str("};\n");
    }
    let path: Vec<String> = (1..=n).map(|i| format!("D{i}")).collect();
    (s, path.join("::"))
}

/// The child constant's own write is deep (its type names a 150-deep
/// class); the parent's is shallow (`const void*` relocations).
#[test]
fn zz_const_dag_deep_child() {
    let mut problems = Vec::new();
    for n in [150usize] {
        let (classes, path) = deep_class(n);
        let prefix = format!(
            "namespace std::meta {{ using info = decltype(^^int); template <class T> consteval T extract(info r);\n\
             template <class R> consteval info __kiln_reflect_constant_array(R&& r); }}\n\
             template <auto V> struct A {{}};\n\
             template <class T> struct W {{}};\n\
             {classes}using DT = {path};\n\
             constexpr DT* a0[] = {{nullptr, nullptr}};\n\
             constexpr DT* const* p0 = std::meta::extract<DT* const*>(std::meta::__kiln_reflect_constant_array(a0));\n\
             constexpr const void* a1[] = {{p0, p0}};\n\
             constexpr const void* const* p1 = std::meta::extract<const void* const*>(std::meta::__kiln_reflect_constant_array(a1));\n"
        );
        for m in 0..=20 {
            let deep = format!("{}* deep_use;\n", wrapped("A<p1>", m));
            let shallow = "A<p1>* shallow_use;\n".to_owned();
            let mut runs = Vec::new();
            for order in [[0usize, 1], [1, 0]] {
                let blocks = [deep.clone(), shallow.clone()];
                let mut files = vec![("prefix.h".to_owned(), prefix.clone())];
                files.push(("b0.h".to_owned(), blocks[0].clone()));
                files.push(("b1.h".to_owned(), blocks[1].clone()));
                let mut main = String::from("#include \"prefix.h\"\n");
                for i in order {
                    writeln!(main, "#include \"b{i}.h\"").unwrap();
                }
                files.push(("main.cpp".to_owned(), main));
                runs.push(digest_named(&files, "c++26", true));
            }
            let (a, b) = (&runs[0].0, &runs[1].0);
            let pick = |x: &Named, k: &str| x.get(k).cloned().unwrap_or_default();
            let line = format!(
                "n={n} m={m}: deep-first deep_use {:?} shallow_use {:?} | shallow-first deep_use {:?} shallow_use {:?}",
                pick(a, "deep_use"),
                pick(a, "shallow_use"),
                pick(b, "deep_use"),
                pick(b, "shallow_use")
            );
            eprintln!("ZZSEEN {line}");
            if a != b {
                problems.push(line);
            }
        }
    }
    for p in &problems {
        eprintln!("ZZPROB {p}");
    }
    assert!(problems.is_empty(), "{} problems", problems.len());
}

fn vm(field: &str) -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines()
        .find(|l| l.starts_with(field))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

fn cost_run(label: &str, src: String, std: &str) {
    let label = label.to_owned();
    let std = std.to_owned();
    common::on_walk_stack(move || {
        let files = [("main.cpp", src.as_str())];
        let snippet =
            slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: &std };
        let rules = RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{label}: {}", p.diagnostics);
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            let opts = Options {
                rules: &rules,
                read_only: ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                detail: Detail::All,
                names: false,
                rule_use: false,
                owned_lists: false,
            };
            let (rss0, hwm0) = (vm("VmRSS:"), vm("VmHWM:"));
            let t0 = std::time::Instant::now();
            let out = slip_digest::digest(&input, &opts);
            let dt = t0.elapsed().as_secs_f64();
            let deep = out
                .causes
                .iter()
                .filter(|(_, c)| *c == Cause::Unaccounted("walk/depth"))
                .count();
            eprintln!(
                "ZZCOST {label}: {dt:.3}s walk/depth={deep} rss_before={rss0}kB hwm_before={hwm0}kB hwm_after={}kB",
                vm("VmHWM:")
            );
        })
        .expect("parses");
    });
}

fn zz_ns() -> Vec<usize> {
    std::env::var("ZZN")
        .map(|v| v.split(',').map(|x| x.parse().unwrap()).collect())
        .unwrap_or_else(|_| vec![66, 600, 2000])
}

#[test]
fn zz_cost_a() {
    for n in zz_ns() {
        let mut s = String::from("template <class A, class B> struct P {};\ntypedef int T0;\n");
        for k in 1..=n {
            writeln!(s, "typedef P<T{0}, T{0}> T{k};", k - 1).unwrap();
        }
        writeln!(s, "void f(T{n});").unwrap();
        cost_run(&format!("a n={n}"), s, "c++20");
    }
}

#[test]
fn zz_cost_b() {
    for n in zz_ns() {
        let mut s = String::from("template <auto A, auto B> int g = 0;\nint x0;\nconstexpr int* v0 = &x0;\n");
        for k in 1..=n {
            writeln!(s, "constexpr int* v{k} = &g<v{0}, v{0}>;", k - 1).unwrap();
        }
        cost_run(&format!("b n={n}"), s, "c++20");
    }
}

#[test]
fn zz_cost_c() {
    for n in zz_ns() {
        let mut s = String::from(
            "template <class A, class B> struct P {};\ntemplate <class T> using D = P<T, T>;\n",
        );
        let t = format!("{}int{}", "D<".repeat(n), ">".repeat(n));
        writeln!(s, "void f({t});").unwrap();
        cost_run(&format!("c n={n}"), s, "c++20");
    }
}

#[test]
fn zz_cost_d() {
    for n in zz_ns() {
        let mut s = String::from(
            "template <class A, class B> struct P {};\ntemplate <class A> struct Q {};\ntypedef int T0;\n",
        );
        for k in 1..=n {
            writeln!(s, "typedef P<T{0}, Q<Q<T{0}>>> T{k};", k - 1).unwrap();
        }
        writeln!(s, "void f(T{n});").unwrap();
        cost_run(&format!("d n={n}"), s, "c++20");
    }
}

#[test]
fn zz_cost_linear_w66() {
    for uses in [3000usize, 12000] {
        let mut s = String::from("template <class T> struct W {};\n");
        let w = format!("{}int{}", "W<".repeat(66), ">".repeat(66));
        writeln!(s, "using W66 = {w};\nW66 warm;").unwrap();
        for i in 0..uses {
            writeln!(s, "void f{i}(W66);").unwrap();
        }
        cost_run(&format!("linear W66 uses={uses}"), s, "c++20");
        let mut s = String::from("template <class T> struct W {};\n");
        let w = format!("{}int{}", "W<".repeat(60), ">".repeat(60));
        writeln!(s, "using W60 = {w};\nW60 warm;").unwrap();
        for i in 0..uses {
            writeln!(s, "void f{i}(W60);").unwrap();
        }
        cost_run(&format!("linear W60 uses={uses}"), s, "c++20");
    }
}

/// Rewalk variant: the DAG fits shallow, then is reached `m` wrappers deep.
#[test]
fn zz_cost_rewalk() {
    for n in zz_ns() {
        let mut s = String::from(
            "template <class A, class B> struct P {};\ntemplate <class T> struct W {};\ntypedef int T0;\n",
        );
        for k in 1..=n {
            writeln!(s, "typedef P<T{0}, T{0}> T{k};", k - 1).unwrap();
        }
        // T60 fits at depth 0; T{n} does not.
        writeln!(s, "void shallow(T60);").unwrap();
        for m in 0..60 {
            writeln!(s, "void deep{m}({}T60{});", "W<".repeat(m), ">".repeat(m)).unwrap();
        }
        writeln!(s, "void f(T{n});").unwrap();
        cost_run(&format!("rewalk n={n}"), s, "c++20");
    }
}

fn digest_rules(src: &str, rules: &RuleTable) -> String {
    let src = src.to_owned();
    let rules = rules.clone();
    common::on_walk_stack(move || {
        let files = [("main.cpp", src.as_str())];
        let snippet =
            slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            let opts = Options {
                rules: &rules,
                read_only: ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                detail: Detail::All,
                names: true,
                rule_use: true,
                owned_lists: false,
            };
            let out = slip_digest::digest(&input, &opts);
            let deep = out.causes.iter().filter(|(_, c)| *c == Cause::Unaccounted("walk/depth")).count();
            format!("rule_use={:?} kept={:?} deep={deep}", out.rule_use, out.kept)
        })
        .expect("parses")
    })
}

/// `rule_use` of an entity whose key always aborts: formed with a cause at
/// depth 0, forgotten when reached at the limit, then asked for at depth 0
/// again (abort-memo hit).
#[test]
fn zz_rule_use_abort_memo() {
    use slip_model::keys::{KeyKind, Name, Parent, Rule};
    let rules = RuleTable::new(vec![Rule {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    }])
    .unwrap();
    let (classes, path) = deep_class(205);
    let head = format!(
        "{classes}using DT = {path};\ntemplate <auto F> struct A {{}};\ntemplate <class T> struct W {{}};\n"
    );
    let mut lines = Vec::new();
    for (m, stars) in (58..=66).flat_map(|m| (0..3).map(move |s| (m, s))) {
        let deep_ref = format!("{}* deep_ref;\n", wrapped(&format!("A<&legacy::f>{}", "*".repeat(stars)), m));
        let decl = "namespace acme { void g(); }\nnamespace legacy { void f(DT*); void h(); }\n";
        let s1 = "A<&legacy::f>* s1;\n";
        let s2 = "A<&legacy::f>* s2;\n";
        let control = format!("{head}{decl}{s1}{s2}");
        let between = format!("{head}{decl}{s1}{deep_ref}{s2}");
        let after = format!("{head}{decl}{deep_ref}{s1}{s2}");
        let c = digest_rules(&control, &rules);
        let b = digest_rules(&between, &rules);
        let a = digest_rules(&after, &rules);
        let line = format!("m={m} stars={stars}\n  control {c}\n  between {b}\n  after   {a}");
        if b != a {
            eprintln!("ZZRU DIFF {line}");
        }
        lines.push(line);
    }
    for l in lines.iter().step_by(4) {
        eprintln!("ZZRU {l}");
    }
}

fn digest_raw(src: &str, std: &str, names: bool) -> String {
    let src = src.to_owned();
    let std = std.to_owned();
    common::on_walk_stack(move || {
        let files = [("main.cpp", src.as_str())];
        let snippet = slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: &std };
        let rules = RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            let opts = Options {
                rules: &rules,
                read_only: ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                detail: Detail::All,
                names,
                rule_use: false,
                owned_lists: false,
            };
            let out = slip_digest::digest(&input, &opts);
            let deep = out.causes.iter().filter(|(_, c)| *c == Cause::Unaccounted("walk/depth")).count();
            format!("deep={deep} {:?} {:?}", out.digests, out.causes)
        })
        .expect("parses")
    })
}

/// Names on against names off: digests and causes must not move.
#[test]
fn zz_names_on_off() {
    let (classes, path) = deep_class(150);
    let mut srcs: Vec<(String, &str)> = Vec::new();
    for m in [0usize, 20, 49, 50, 51, 60] {
        srcs.push((format!("template <class T> struct W {{}};\n{classes}using DT = {path};\n{}* v; void f({}*); DT* g;\n", wrapped("DT", m), wrapped("DT", m)), "c++20"));
    }
    for m in [0usize, 14, 17, 20] {
        srcs.push((format!(
            "namespace std::meta {{ using info = decltype(^^int); template <class T> consteval T extract(info r);\n\
             template <class R> consteval info __kiln_reflect_constant_array(R&& r); }}\n\
             template <auto V> struct A {{}};\ntemplate <class T> struct W {{}};\n{classes}using DT = {path};\n\
             constexpr DT* a0[] = {{nullptr, nullptr}};\n\
             constexpr DT* const* p0 = std::meta::extract<DT* const*>(std::meta::__kiln_reflect_constant_array(a0));\n\
             constexpr const void* a1[] = {{p0, p0}};\n\
             constexpr const void* const* p1 = std::meta::extract<const void* const*>(std::meta::__kiln_reflect_constant_array(a1));\n\
             {}* deep_use;\nA<p1>* shallow_use;\n", wrapped("A<p1>", m)), "c++26"));
    }
    let mut bad = 0;
    for (i, (s, std)) in srcs.iter().enumerate() {
        let on = digest_raw(s, std, true);
        let off = digest_raw(s, std, false);
        eprintln!("ZZNAMES {i}: same={} {}", on == off, &on[..on.find(' ').unwrap()]);
        if on != off {
            bad += 1;
        }
    }
    assert_eq!(bad, 0);
}

fn digest_big(src: String, std: &'static str) -> Named {
    std::thread::scope(|sc| {
        std::thread::Builder::new()
            .stack_size(1 << 30)
            .spawn_scoped(sc, move || {
                let files = [("main.cpp", src.as_str())];
                let snippet = slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std };
                let rules = RuleTable::empty();
                slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
                    assert_eq!(p.errors, 0, "{}", &p.diagnostics[..p.diagnostics.len().min(2000)]);
                    let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                    let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
                    let opts = Options {
                        rules: &rules,
                        read_only: ReadOnly::NO_FILE,
                        existing: &[],
                        existing_local: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: false,
                        owned_lists: false,
                    };
                    let out = slip_digest::digest(&input, &opts);
                    let causes: BTreeMap<_, Cause> = out.causes.iter().copied().collect();
                    let name_map: BTreeMap<_, &str> = out.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
                    let mut named: Named = BTreeMap::new();
                    for g in &out.digests.groups {
                        for u in g.units.iter().flatten() {
                            let nm = name_map.get(&u.key).copied().unwrap_or("?");
                            named.entry(nm.to_owned()).or_default().push(format!(
                                "{:02x}{:02x}{:02x}{:02x} {:?}",
                                u.digest.0[0], u.digest.0[1], u.digest.0[2], u.digest.0[3], causes.get(&u.key)
                            ));
                        }
                    }
                    named
                })
                .expect("parses")
            })
            .unwrap()
            .join()
            .unwrap()
    })
}

/// `NODE_LIMIT` warmth: a key whose computation walks an expression
/// (dependent `decltype` in a function template's signature), asked for
/// from a use nested `n` statement levels deep, with and without a shallow
/// use of it earlier in the unit order.
#[test]
fn zz_node_limit_warmth() {
    let ns: Vec<usize> = std::env::var("ZZN").ok().map(|v| v.split(',').map(|x| x.parse().unwrap()).collect()).unwrap_or(vec![9990, 9996, 9997, 9998, 9999, 10000]);
    let mut probs = Vec::new();
    for &n in &ns {
        for shape in 0..4 {
            if shape >= 2 {
                let pre = "namespace N { struct S {}; }\n";
                let tg = format!("template <class U> void g(U u) {}f(u);{}\n", "{".repeat(n - 1), "}".repeat(n - 1));
                let kk: usize = std::env::var("ZZK").ok().map(|v| v.parse().unwrap()).unwrap_or(20);
                let fd = format!("namespace N {{ template <class T> void f(T, decltype([] {{ {}T{{}}; {} return 1; }}())* = nullptr); }}\n", "{".repeat(kk), "}".repeat(kk));
                let inst = "template void g<N::S>(N::S);\n";
                let warm = if shape == 2 { "auto zz = &N::f<N::S>;\n" } else { "void w() { N::f(N::S{}); }\n" };
                let cold_src = format!("{pre}{tg}{fd}{inst}");
                let warm_src = format!("{pre}{tg}{fd}{warm}{inst}");
                let c = digest_big(cold_src, "c++20");
                let w = digest_big(warm_src, "c++20");
                let keys: Vec<&String> = c.keys().filter(|k| k.starts_with("g")).collect();
                for k in keys {
                    let line = format!("n={n} shape={shape}: {k} cold {:?} warm {:?}", c.get(k), w.get(k));
                    eprintln!("ZZNODE {line}");
                    if c.get(k) != w.get(k) {
                        probs.push(line);
                    }
                }
                continue;
            }
            let decl = "template <class T> auto f(T t) -> decltype(t + 1);\n";
            let deep = format!("void g() {}f(1);{}\n", "{".repeat(n), "}".repeat(n));
            let warm = "auto z = f(1);\n";
            let (cold_src, warm_src) = if shape == 0 {
                (format!("{decl}{deep}"), format!("{decl}{warm}{deep}"))
            } else {
                (format!("{decl}{deep}"), format!("{decl}{deep}{warm}"))
            };
            let c = digest_big(cold_src, "c++20");
            let w = digest_big(warm_src, "c++20");
            let pick = |x: &Named, k: &str| x.get(k).cloned().unwrap_or_default();
            let line = format!("n={n} shape={shape}: g cold {:?} warm {:?}", pick(&c, "g()"), pick(&w, "g()"));
            eprintln!("ZZNODE {line}");
            if pick(&c, "g()") != pick(&w, "g()") {
                probs.push(line);
            }
        }
    }
    assert!(probs.is_empty(), "{probs:?}");
}
