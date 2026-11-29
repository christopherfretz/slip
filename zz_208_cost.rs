//! WP-208 review: worst-case cost probes (untracked, `zz_`). Prints the
//! wall time of `slip_digest::digest` on generated near-limit inputs.

mod common;

use std::fmt::Write as _;
use std::time::Instant;

use slip_digest::{Cause, Detail, Input, Options, ReadOnly};
use slip_model::keys::RuleTable;

fn time(label: &str, src: String) {
    if std::env::var_os("ZZWATCH").is_some() { watchdog(); }
    common::on_walk_stack(move || {
        let files = [("main.cpp", src.as_str())];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let t0 = Instant::now();
        slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
            eprintln!("ZZPARSE {label}: {:.3}s", t0.elapsed().as_secs_f64());
            assert_eq!(p.errors, 0, "{label}: parse errors: {}", p.diagnostics);
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            let rules = RuleTable::empty();
            let opts = Options {
                rules: &rules,
                read_only: ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                detail: if std::env::var_os("ZZNODETAIL").is_some() { Detail::None } else { Detail::All },
                names: std::env::var_os("ZZNONAMES").is_none(),
                rule_use: false,
                owned_lists: false,
            };
            let t = Instant::now();
            let out = slip_digest::digest(&input, &opts);
            let el = t.elapsed();
            let deep =
                out.causes.iter().filter(|(_, c)| *c == Cause::Unaccounted("walk/depth")).count();
            if std::env::var_os("ZZSHOWDEEP").is_some() {
                for (d, c) in &out.causes {
                    if *c == Cause::Unaccounted("walk/depth") {
                        let n = out.names.iter().find(|(x, _)| x == d).map_or("?", |(_, n)| n.as_str());
                        eprintln!("ZZDEEP {label}: {}", &n[..n.len().min(200)]);
                    }
                }
            }
            eprintln!(
                "ZZCOST {label}: {:.3}s, {} names, {deep} walk/depth",
                el.as_secs_f64(),
                out.names.len()
            );
        })
        .expect("parses");
    });
}

fn wrap(inner: &str, n: usize) -> String {
    let mut s = inner.to_owned();
    for _ in 0..n {
        s = format!("W<{s}>");
    }
    s
}

#[test]
fn zz_cost_class_chain() {
    let mut s = String::new();
    for i in 1..=260 {
        writeln!(s, "struct C{i} {{").unwrap();
        for j in 0..10 {
            writeln!(s, "void m{i}_{j}();").unwrap();
        }
    }
    for _ in 1..=260 {
        s.push_str("};\n");
    }
    time("class_chain_260x10", s);
}

#[test]
fn zz_cost_type_dag_symmetric() {
    let mut s = String::from("template <class A, class B> struct P {};\ntypedef int T0;\n");
    for k in 1..=90 {
        writeln!(s, "typedef P<T{0}, T{0}> T{k};", k - 1).unwrap();
    }
    for k in 1..=90 {
        writeln!(s, "void f{k}(T{k});").unwrap();
    }
    time("type_dag_sym_90", s);
}

#[test]
fn zz_cost_type_dag_asymmetric() {
    let mut s = String::from(
        "template <class A, class B> struct P {};\ntemplate <class A> struct Q {};\ntypedef int T0;\n",
    );
    for k in 1..=90 {
        writeln!(s, "typedef P<T{0}, Q<Q<T{0}>>> T{k};", k - 1).unwrap();
    }
    for k in 1..=90 {
        writeln!(s, "void f{k}(T{k});").unwrap();
    }
    time("type_dag_asym_90", s);
}

#[test]
fn zz_cost_type_dag_three() {
    // Three children at three depths.
    let mut s = String::from(
        "template <class A, class B, class C> struct P {};\ntemplate <class A> struct Q {};\ntypedef int T0;\n",
    );
    for k in 1..=90 {
        writeln!(s, "typedef P<T{0}, Q<T{0}>, Q<Q<T{0}>>> T{k};", k - 1).unwrap();
    }
    for k in 1..=90 {
        writeln!(s, "void f{k}(T{k}); T{k}* g{k}(T{k}*, T{k}**);").unwrap();
    }
    time("type_dag_three_90", s);
}

#[test]
fn zz_cost_value_dag() {
    // A DAG of template keys through non-type arguments (no type between).
    let mut s = String::from("template <auto A, auto B> int g = 0;\nint x0;\n");
    writeln!(s, "constexpr int* v0 = &x0;").unwrap();
    for k in 1..=120 {
        writeln!(s, "constexpr int* v{k} = &g<v{0}, v{0}>;", k - 1).unwrap();
    }
    time("value_dag_120", s);
}

#[test]
fn zz_cost_many_uses_just_over() {
    let mut s = String::from("template <class T> struct W {};\n");
    // W^66<int> has height ~199: fits as a type at depth <= 1, a
    // parameter of a function is deeper.
    let w = wrap("int", 66);
    writeln!(s, "using W66 = {w};\nW66 warm;").unwrap();
    for i in 0..3000 {
        writeln!(s, "void f{i}(W66);").unwrap();
    }
    time("many_uses_3000", s);
}

#[test]
fn zz_cost_many_uses_fit() {
    let mut s = String::from("template <class T> struct W {};\n");
    let w = wrap("int", 60);
    writeln!(s, "using W60 = {w};\nW60 warm;").unwrap();
    for i in 0..3000 {
        writeln!(s, "void f{i}(W60);").unwrap();
    }
    time("many_uses_fit_3000", s);
}

fn sizes() -> Vec<usize> {
    std::env::var("ZZN").unwrap_or_else(|_| "10,20".into()).split(',').map(|x| x.parse().unwrap()).collect()
}

fn watchdog() {
    let secs: u64 = std::env::var("ZZWATCH").ok().and_then(|x| x.parse().ok()).unwrap_or(120);
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(secs));
        eprintln!("ZZTIMEOUT after {secs}s");
        std::process::exit(3);
    });
}

fn dag(shape: &str, n: usize, uses: bool) -> String {
    let mut s = String::from(
        "template <class A, class B> struct P {};\ntemplate <class A> struct Q {};\ntypedef int T0;\n",
    );
    for k in 1..=n {
        let p = k - 1;
        let line = match shape {
            "sym" => format!("typedef P<T{p}, T{p}> T{k};"),
            "asym" => format!("typedef P<T{p}, Q<Q<T{p}>>> T{k};"),
            "asym1" => format!("typedef P<T{p}, Q<T{p}>> T{k};"),
            _ => unreachable!(),
        };
        writeln!(s, "{line}").unwrap();
    }
    if uses {
        writeln!(s, "void f(T{n});").unwrap();
    }
    s
}

#[test]
fn zz_scale_dag() {
    watchdog();
    let shape = std::env::var("ZZSHAPE").unwrap_or_else(|_| "asym".into());
    for n in sizes() {
        time(&format!("dag_{shape}_{n}"), dag(&shape, n, true));
    }
}

#[test]
fn zz_scale_value_dag() {
    watchdog();
    for n in sizes() {
        let mut s = String::from("template <auto A, auto B> int g = 0;\nint x0;\n");
        writeln!(s, "constexpr int* v0 = &x0;").unwrap();
        for k in 1..=n {
            writeln!(s, "constexpr int* v{k} = &g<v{0}, v{0}>;", k - 1).unwrap();
        }
        time(&format!("value_dag_{n}"), s);
    }
}

#[test]
fn zz_scale_alias_cold() {
    // No typedef units warm the inner levels: the first walk is cold.
    watchdog();
    for n in sizes() {
        let mut s = String::from(
            "template <class A, class B> struct P {};\ntemplate <class T> using D = P<T, T>;\n",
        );
        let mut t = String::from("int");
        for _ in 0..n {
            t = format!("D<{t}>");
        }
        writeln!(s, "void f({t});").unwrap();
        time(&format!("alias_cold_{n}"), s);
    }
}
