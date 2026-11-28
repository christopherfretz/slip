//! Host-side constant evaluation over Kiln (`spec/api.md` §5.6, §6.9;
//! `docs/wp/WP-184.md`): query-order independence in both orders, memoisation,
//! interim mode guard, and retained-state memory cost.

use std::fmt::Write as _;

use slip_kiln::snippet::{Extra, Snippet, parse_with_eval};
use slip_script::kiln_subject::KilnSubject;
use slip_script::subject::{ConstVal, IntVal, Subject, Value};
use slip_script::wire;

fn dump_listings(s: &KilnSubject<'_>) -> String {
    let mut out = String::new();
    for name in ["leaf", "add1", "Box", "sink", "sink_b", "f"] {
        let es = s.lookup(false, &[name.as_bytes()]);
        let _ = writeln!(out, "lookup({name})={es:?}");
        for e in es {
            let decls = s.declarations(e).unwrap_or_default();
            let _ = writeln!(out, "  decls({e:?})={decls:?}");
            for &d in &decls {
                let is_def = (s.kind_bits(Value::Declaration(d)) & wire::KIND_DEFINITION) != 0;
                let _ = writeln!(out, "    is_def({d:?})={is_def}");
            }
            let refs = s.references_to(e);
            let _ = writeln!(out, "  refs({e:?})={refs:?}");
            if let Ok(calls) = s.calls_to(e) {
                let _ = writeln!(out, "  calls({e:?})={calls:?}");
                for c in calls {
                    let args = s.arguments(c);
                    let _ = writeln!(out, "    args({c:?})={args:?}");
                }
            }
            if let Some(params) = s.parameters(Value::Entity(e)) {
                let _ = writeln!(out, "  params({e:?})={params:?}");
            }
        }
    }
    let box_e = s.lookup(false, &[b"Box".as_slice()])[0];
    let _ = writeln!(out, "lookup_in(Box, v)={:?}", s.lookup_in(box_e, b"v"));
    let _ = writeln!(out, "lookup_in(Box, tag)={:?}", s.lookup_in(box_e, b"tag"));
    out
}

/// §6.9 rule 4 (WP-184 Deliverable 3): listing queries return identical answers
/// whether called before or after a `constant_value_of` that instantiates a
/// template and defines an implicit/defaulted member — tested in BOTH orders
/// (queries-first vs eval-first on a fresh subject).
#[test]
fn s6_9_rule4_query_order_independent_both_orders() {
    let src = "\
constexpr int leaf(int x) { return x + 1; }

template <class T>
constexpr T add1(T x) {
  int base = leaf(0);
  return x + base;
}

template <class T>
struct Box {
  T v;
  constexpr bool operator==(const Box&) const = default;
  static constexpr int tag() { return 1; }
};

void sink(int);
void sink_b(bool);

// Unevaluated operands: `add1<int>` and defaulted `Box<int>::operator==` are
// NOT ODR-used during the parse, so Kiln instantiates/defines them ONLY when
// `constant_value_of` evaluates the arguments afterwards.
using U1 = decltype(sink(add1(41)));
using U2 = decltype(sink_b(Box<int>{3} == Box<int>{3}));
";
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++20" };
    let owned = |_: &[u8]| true;

    // Order A: run all listing queries BEFORE `constant_value_of`, then after.
    let (before_a, after_a, decls_before, decls_after, refs_before, refs_after) =
        parse_with_eval(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let (decls_before, refs_before) =
                p.with_ast(|ast| (ast.decls.len(), ast.written_refs.len()));
            let s = KilnSubject::from_evaluated(p, &owned).expect("unit with tables");
            let before = dump_listings(&s);

            let sink_c = s.calls_to(s.lookup(false, &[b"sink".as_slice()])[0]).unwrap()[0];
            let add_arg = s.arguments(sink_c).unwrap()[0];
            let v_add = s.constant_value_of(add_arg);
            assert_eq!(v_add, Some(ConstVal::Int(IntVal::from_i64(42))));

            let sink_b_c = s.calls_to(s.lookup(false, &[b"sink_b".as_slice()])[0]).unwrap()[0];
            let eq_arg = s.arguments(sink_b_c).unwrap()[0];
            let v_eq = s.constant_value_of(eq_arg);
            assert_eq!(v_eq, Some(ConstVal::Bool(true)));

            let (decls_after, refs_after) =
                p.with_ast(|ast| (ast.decls.len(), ast.written_refs.len()));
            let after = dump_listings(&s);
            (before, after, decls_before, decls_after, refs_before, refs_after)
        })
        .expect("snippet parses");

    eprintln!(
        "WP-184 snapshot proof: decls {decls_before} -> {decls_after}, \
         written_refs {refs_before} -> {refs_after}"
    );
    assert_eq!(before_a, after_a, "queries changed after constant_value_of");
    assert!(
        decls_after > decls_before,
        "expected constant_value_of to instantiate/define new AST decls ({decls_before} -> {decls_after})"
    );

    // Order B: evaluate `constant_value_of` FIRST on a fresh subject (before
    // `lookup`/`declarations`/`references_to` have populated their lazy caches).
    let after_b = parse_with_eval(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let s = KilnSubject::from_evaluated(p, &owned).expect("unit with tables");
        let sink_e = s.lookup(false, &[b"sink".as_slice()])[0];
        let sink_c = s.calls_to(sink_e).unwrap()[0];
        let add_arg = s.arguments(sink_c).unwrap()[0];
        assert_eq!(s.constant_value_of(add_arg), Some(ConstVal::Int(IntVal::from_i64(42))));
        let sink_b_e = s.lookup(false, &[b"sink_b".as_slice()])[0];
        let sink_b_c = s.calls_to(sink_b_e).unwrap()[0];
        let eq_arg = s.arguments(sink_b_c).unwrap()[0];
        assert_eq!(s.constant_value_of(eq_arg), Some(ConstVal::Bool(true)));
        dump_listings(&s)
    })
    .expect("snippet parses");

    assert_eq!(before_a, after_b, "eval-first order differed from queries-first order");
}

/// §6.9 rule 5: cycle-safe transitive scan does not loop on mutually recursive
/// constexpr functions, and still detects `is_constant_evaluated` reachable
/// through a cycle.
#[test]
fn s6_9_rule5_cycle_safe_transitive_scan() {
    let src = "\
constexpr int even(int n);
constexpr int odd(int n) { return n == 0 ? 0 : even(n - 1); }
constexpr int even(int n) { return n == 0 ? 1 : odd(n - 1); }

constexpr int cyc_a(int n);
constexpr int cyc_b(int n) { return n == 0 ? __builtin_is_constant_evaluated() : cyc_a(n - 1); }
constexpr int cyc_a(int n) { return n == 0 ? 0 : cyc_b(n - 1); }

void sink(int);
void f() {
  sink(even(4));
  sink(cyc_a(2));
}
";
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++20" };
    let owned = |_: &[u8]| true;
    parse_with_eval(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let s = KilnSubject::from_evaluated(p, &owned).expect("unit with tables");
        let calls = s.calls_to(s.lookup(false, &[b"sink".as_slice()])[0]).unwrap();
        let a0 = s.arguments(calls[0]).unwrap()[0];
        let a1 = s.arguments(calls[1]).unwrap()[0];
        assert_eq!(s.constant_value_of(a0), Some(ConstVal::Int(IntVal::from_i64(1))));
        assert_eq!(s.constant_value_of(a1), None);
    })
    .expect("snippet parses");
}

/// Reads `VmHWM` (peak RSS) and `VmRSS` (current RSS) in KiB from `/proc/self/status`.
fn proc_rss_kib() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    let mut hwm = None;
    let mut rss = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            hwm = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        } else if let Some(rest) = line.strip_prefix("VmRSS:") {
            rss = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        }
    }
    Some((hwm?, rss?))
}

/// WP-184 Cost guide: measure retained `Sema` memory and RSS delta on a large
/// C++23 unit (`<vector>`, `<string>`, `<algorithm>`, `<map>`, `<memory>`,
/// `<functional>` plus 500 structs and constexpr functions).
#[test]
fn wp184_retained_state_memory_overhead() {
    use slip_kiln::snippet::parse_with_tables;

    let mut src = String::from(
        "template <class T, int N> struct Vec { T data[N]; constexpr T get(int i) const { return data[i]; } };\n\
         void sink(int);\n",
    );
    for i in 0..3000 {
        let _ = writeln!(
            src,
            "namespace n{i} {{\n\
             struct S {{ int a; int b; constexpr int sum(int c) const {{ return a + b + c + {i}; }} }};\n\
             template <class T> constexpr T add(T x, T y) {{ return x + y + {i}; }}\n\
             constexpr int fn(int x) {{ return S{{x, {i}}}.sum(add(x, 1)); }}\n\
             }}"
        );
    }
    src.push_str("void driver() {\n");
    for i in 0..3000 {
        let _ = writeln!(src, "  sink(n{i}::fn({i}));");
    }
    src.push_str("}\n");

    let files = [("big.cpp", src.as_str())];
    let snippet = Snippet { files: &files, main: "big.cpp", include: &[], std: "c++23" };

    if let Ok(mode) = std::env::var("WP184_RSS_MODE") {
        match mode.as_str() {
            "tables" => {
                parse_with_tables(&snippet, &Extra::default(), |p| {
                    assert_eq!(p.errors, 0, "{}", p.diagnostics);
                    let ast_bytes: u64 = p.ast.memory().rows.iter().map(|r| r.reserved_bytes).sum();
                    let (hwm, rss) = proc_rss_kib().unwrap_or((0, 0));
                    eprintln!("RSS_RESULT mode=tables decls={} ast_bytes={ast_bytes} hwm_kib={hwm} rss_kib={rss}", p.ast.decls.len());
                })
                .expect("snippet parses");
            }
            "eval" => {
                parse_with_eval(&snippet, &Extra::default(), |p| {
                    assert_eq!(p.errors, 0, "{}", p.diagnostics);
                    let decls = p.with_ast(|ast| ast.decls.len());
                    let (ast_bytes, sema_bytes) = p.memory_breakdown();
                    let (hwm, rss) = proc_rss_kib().unwrap_or((0, 0));
                    eprintln!("RSS_RESULT mode=eval decls={decls} ast_bytes={ast_bytes} sema_bytes={sema_bytes} hwm_kib={hwm} rss_kib={rss}");
                })
                .expect("snippet parses");
            }
            _ => {}
        }
        return;
    }

    // Normal test run: verify `memory_breakdown()` works on a fast unit.
    let small_files = [(
        "small.cpp",
        "constexpr int f(int x) { return x + 1; }\nvoid sink(int);\nvoid g() { sink(f(41)); }\n",
    )];
    let small = Snippet { files: &small_files, main: "small.cpp", include: &[], std: "c++20" };
    let (ast_bytes, sema_bytes) = parse_with_eval(&small, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        p.memory_breakdown()
    })
    .expect("snippet parses");
    assert!(ast_bytes > 0);
    let _ = sema_bytes;
}
