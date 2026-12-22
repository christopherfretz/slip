//! Share one transform compile across the refused cases. Each command
//! reads only its own source, so the observer's verdict, counters and
//! consequence labels cannot be supplied by another case.
use super::{PARALLEL, PARALLEL_USE, Tree, counter, site_run, verify_shards};
use std::fmt::Write as _;

const SCRIPT: &str = r#"
#include <slip/meta.h>
#define transform swap_inner
#include <../examples/swap_arguments.cpp>
#undef transform

consteval void transform() {
  // w4 has its own declared replacement. Do not also swap its arguments.
  if (!slip::lookup("lib::twice").empty()) {
    for (slip::info e : slip::lookup("lib::foo"))
      if (slip::is_function(e))
        for (slip::info call : slip::calls_to(e)) {
          slip::replace(slip::extent_of(call), slip::text("twice<long>(b, a)"));
          slip::expect_changed(call, "w4");
        }
    return;
  }
  swap_inner();
  for (slip::info e : slip::lookup("lib::kZero"))
    for (slip::info r : slip::references_to(e)) {
      slip::replace(slip::extent_of(r), slip::text("0"));
      slip::expect_changed(r, "kZero -> 0");
    }
  for (slip::info e : slip::lookup("lib::wrap"))
    if (slip::is_function(e))
      for (slip::info call : slip::calls_to(e)) {
        slip::replace(slip::extent_of(call), slip::copy(slip::arguments_as_written(call)[0]));
        slip::expect_changed(call, "unwrap");
      }
  for (slip::info e : slip::lookup("lib::lt"))
    if (slip::is_function(e))
      for (slip::info call : slip::calls_to(e))
        slip::replace(slip::extent_of(slip::arguments_as_written(call)[0]), slip::text("5"));
  for (slip::info e : slip::lookup("lib::mak2"))
    if (slip::is_function(e))
      for (slip::info d : slip::declarations_of(e))
        slip::replace(slip::name_range_of(d), slip::text("make"));
}
"#;

fn refusal_tree() -> (Tree, usize) {
    let mut budget = String::from("int ua_budget() { int n = 0;\n");
    for i in 0..257 {
        writeln!(budget, "n += lib::budget<{i}>();").unwrap();
    }
    budget.push_str("return n; }\n");
    let cases = [
        // D1. The query beside the plain site permits alignment.
        (
            "src/query.cpp",
            "template <class... T> int query(T... ts) {
            return [](int a, int b) { return foo(a, b); }(1, 2) + int(sizeof...(ts));
        }",
            "int ua_query() { return lib::query(1, 2); }",
        ),
        // w6 and the two alignment cases of 08 §9.2. All three sites
        // sit under a dependent call, including kZero -> 0 and wrap(1) -> 1.
        (
            "src/dep.cpp",
            "template <class T> int g(T, int) { return 0; }
            template <class T> int dep(T t) { return g(t, foo(1, 2)); }",
            "int ua_dep() { return lib::dep(2); }",
        ),
        (
            "src/zero.cpp",
            "constexpr int kZero = 0;
            template <class T> int g(T, int) { return 0; }
            template <class T> int zero(T t) { return g(t, kZero); }",
            "int ua_zero() { return lib::zero(2); }",
        ),
        (
            "src/unwrap.cpp",
            "int wrap(int);
            template <class T> int g(T, int) { return 0; }
            template <class T> int unwrap(T t) { return g(t, wrap(1)); }",
            "int ua_unwrap() { return lib::unwrap(2); }",
        ),
        // w7. The primary holds a site but the partial specialisation
        // has only an undeclared edit to the first argument of lt.
        (
            "src/partial.cpp",
            "int lt(int, int);
            template <class T> struct box { int get() { return foo(1, 2); } };
            template <class T> struct box<T *> { int get() { return lt(3, 4); } };",
            "int ua_partial() { return lib::box<int>().get() + lib::box<int *>().get(); }",
        ),
        // w9. The trees agree but the decltype operand names a different
        // overload after mak2(int) becomes make(int).
        (
            "src/operand.cpp",
            "int make(long); int mak2(int);
            template <class T> int operand(T x) {
              decltype(make(1)) y = [](int a, int b) { return foo(a, b); }(1, 2);
              return y + int(x);
            }",
            "int ua_operand() { return lib::operand(2); }",
        ),
        // A default argument is read by the caller, outside the definition.
        (
            "src/default.cpp",
            "template <class T> int def(T x, int d = foo(1, 2)) { return d + int(x); }",
            "int ua_default() { return lib::def(2); }",
        ),
        (
            "src/budget.cpp",
            "template<int N> int budget() {
            return [](int a, int b) { return foo(a, b); }(N, 2);
        }",
            budget.as_str(),
        ),
    ];
    let t = Tree::new("wp291-refusals");
    for (file, lib, user) in cases {
        t.write(
            file,
            &format!("namespace lib {{ int foo(int,int); int bar(int,int);\n{lib}\n}}\n{user}\n"),
        );
    }
    t.write(
        "src/w4.cpp",
        &format!(
            "namespace lib {{ int foo(int,int); int bar(int,int);
            template <class T> int twice(T a, int b) {{ return int(a) + b; }}
            {PARALLEL}}}
            {PARALLEL_USE}"
        ),
    );
    t.write(
        "src/requires.cpp",
        "namespace lib {
            constexpr int foo(int a, int b) { return a - b; }
            constexpr int bar(int a, int b) { return a - b; }
            template <class T> requires(foo(2, 1) > 0) int each(T x) { return int(x); }
        }
        int ua_requires() { return lib::each(2); }",
    );
    let mut units = cases.map(|(path, _, _)| (path, "")).to_vec();
    units.extend([("src/w4.cpp", ""), ("src/requires.cpp", "-std=c++20")]);
    t.db(&units);
    (t, units.len())
}

#[test]
fn wp291_refused_sites_by_observer() {
    let (t, observers) = refusal_tree();
    t.write("refusals.cpp", SCRIPT);
    let s = site_run(&t, &t.path("refusals.cpp"));
    assert!(s.check.has_line("state not_verified"), "{}", s.check.stdout);
    assert_eq!(s.check.code(), Some(1));
    let shards = verify_shards(&t);
    assert_eq!(shards.len(), observers);
    let shard_of = |file: &str| {
        let path = t.path(file);
        let shard = shards
            .iter()
            .find(|s| {
                s.inputs.as_ref().is_some_and(|inputs| {
                    inputs.iter().any(|f| f.path == path.as_os_str().as_encoded_bytes())
                })
            })
            .unwrap_or_else(|| panic!("missing observer of {file}: {}", s.check.stdout));
        assert!(shard.by_outcome.is_none(), "{file}");
        shard
    };
    let observer = |file: &str| {
        let shard = shard_of(file);
        assert_eq!(
            shard.verdict.as_ref().unwrap().kind,
            slip_model::verdict::VerdictKind::Mismatch,
            "{file}"
        );
        shard
    };
    // A direct holder may clear independently of a refused derived
    // definition. It never consumes the 256-specialisation budget.
    for (file, finding, accepted) in [
        ("src/query.cpp", "query<", 1),
        ("src/dep.cpp", "dep<int>(int)::<definition>", 0),
        ("src/zero.cpp", "zero<int>(int)::<definition>", 0),
        ("src/unwrap.cpp", "unwrap<int>(int)::<definition>", 0),
        ("src/partial.cpp", "box<int *>::get()::<definition>", 2),
        ("src/operand.cpp", "operand<int>(int)::<definition>", 0),
        ("src/default.cpp", "", 1),
        ("src/budget.cpp", "", 257),
    ] {
        if !finding.is_empty() {
            let verdict = observer(file).verdict.as_ref().unwrap();
            let name = format!("lib::{finding}");
            assert!(
                verdict.findings.iter().any(|f| {
                    f.kind == slip_model::verdict::FindingKind::DerivedChanged
                        && f.name.starts_with(&name)
                }),
                "{file}: {verdict:?}"
            );
        }
        assert_eq!(counter(observer(file), "verify.sites.accepted"), accepted, "{file}");
    }
    for (file, reason, refusals, consequences) in [
        ("src/query.cpp", "pack", 1, 1),
        ("src/dep.cpp", "under_dependent", 2, 1),
        ("src/operand.cpp", "derived_differs", 2, 0),
        ("src/budget.cpp", "budget", 1, 1),
    ] {
        let shard = observer(file);
        assert_eq!(counter(shard, &format!("verify.sites.refused.{reason}")), refusals, "{file}");
        assert_eq!(counter(shard, "verify.findings.consequence"), consequences, "{file}");
    }
    assert_eq!(counter(observer("src/partial.cpp"), "verify.outcome.waived"), 0);
    wp291_w4_a_specialisation_on_one_side_only_is_refused(observer("src/w4.cpp"));
    wp291_variant_requires_clause(shard_of("src/requires.cpp"));
}

/// w4. The site's new content instantiates `twice<long>` only in the post-image.
/// Condition 5 refuses the observer's site when that derived key appears.
fn wp291_w4_a_specialisation_on_one_side_only_is_refused(shard: &slip_model::Shard) {
    assert!(counter(shard, "verify.derived.only_post") > 0);
    assert_eq!(counter(shard, "verify.sites.refused.one_sided_specialisation"), 2);
    assert_eq!(counter(shard, "verify.sites.accepted"), 0);
}

/// The site is in the declaration's requires-clause. Swapping 2 and 1
/// makes the constraint false, leaving the call with no viable function.
fn wp291_variant_requires_clause(shard: &slip_model::Shard) {
    assert_eq!(shard.outcome.status, slip_model::Status::Diagnosed);
    assert_eq!(counter(shard, "verify.sites.accepted"), 0);
}

/// The call operator and its enclosing function are distinct derived keys.
/// Require each observer to refuse both even when the lambda closes in a header.
#[test]
fn wp291_generic_lambda_tails_with_and_without_an_enclosing_pack() {
    let t = Tree::new("wp291-lambda-tails");
    let cases = [
        ("src/pack.cpp", "class... T", "int", "int(sizeof...(T))", "each<int, long>", true),
        ("src/plain.cpp", "class U", "U", "3", "each", true),
        ("src/control.cpp", "class U", "U", "3", "each", false),
    ];
    let tail = "  }(a);\n}\n";
    t.write("src/tail.inc", tail);
    for (file, params, ty, n, call, split) in cases {
        let end = if split { "#include \"tail.inc\"\n" } else { tail };
        t.write(
            file,
            &format!(
                "namespace lib {{
int foo(int,int); int bar(int,int);
template <{params}> int each({ty} a) {{
  return [](auto v) {{
    int n = {n};
    int r = foo(1, 2);
    return r + n + int(v);
{end}}}
int ua() {{ return lib::{call}(1); }}
"
            ),
        );
    }
    t.db(&cases.map(|(file, ..)| (file, "-std=c++20")));
    let s = site_run(&t, &super::example("swap_arguments.cpp"));
    assert!(s.check.has_line("state not_verified"), "{}", s.check.stdout);
    assert_eq!(s.check.code(), Some(1));
    let shards = verify_shards(&t);
    assert_eq!(shards.len(), cases.len());
    // The direct holder joins the two derived keys. It lacks a
    // complete node across the include and otherwise sees the lambda.
    for (file, pack, missing, generic) in
        [("src/pack.cpp", 1, 2, 0), ("src/plain.cpp", 0, 3, 0), ("src/control.cpp", 0, 0, 3)]
    {
        let shard = super::site_observer(&shards, &t, file);
        assert_eq!(counter(shard, "verify.sites.accepted"), 0, "{file}");
        assert!(shard.by_outcome.is_none(), "{file}");
        assert_eq!(
            shard.verdict.as_ref().unwrap().kind,
            slip_model::verdict::VerdictKind::Mismatch,
            "{file}"
        );
        assert_eq!(counter(shard, "verify.findings.derived_changed"), 2, "{file}");
        assert_eq!(counter(shard, "verify.sites.refused.pack"), pack, "{file}");
        assert_eq!(counter(shard, "verify.sites.refused.no_node"), missing, "{file}");
        assert_eq!(counter(shard, "verify.sites.refused.generic_lambda"), generic, "{file}");
    }
}
