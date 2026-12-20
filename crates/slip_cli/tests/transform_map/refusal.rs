//! Share one transform compile across the refused cases. Each command
//! reads only its own source, so the observer's verdict, counters and
//! consequence labels cannot be supplied by another case.
use super::{Tree, counter, site_run, site_transform, verify_shards};
use std::fmt::Write as _;

const SCRIPT: &str = r#"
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
"#;

fn refusal_tree() -> (Tree, usize) {
    let mut budget = String::from("int ua_budget() { int n = 0;\n");
    for i in 0..257 {
        writeln!(budget, "n += lib::budget<{i}>();").unwrap();
    }
    budget.push_str("return n; }\n");
    let cases = [
        // w5. The site itself is repeated, so it cannot be aligned.
        (
            "src/fold.cpp",
            "template <class... T> int fold(T... x) {
            return (0 + ... + (foo(1, 2) * int(x)));
        }",
            "int ua_fold() { return lib::fold(1, 2); }",
        ),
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
    t.db(&cases.map(|(path, _, _)| (path, "")));
    (t, cases.len())
}

#[test]
fn wp291_refused_sites_by_observer() {
    let (t, observers) = refusal_tree();
    let s = site_run(&t, &site_transform(&t, "refusals", SCRIPT));
    assert!(s.check.has_line("state not_verified"), "{}", s.check.stdout);
    assert_eq!(s.check.code(), Some(1));
    let shards = verify_shards(&t);
    assert_eq!(shards.len(), observers);
    let observer = |file: &str| {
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
        assert_eq!(
            shard.verdict.as_ref().unwrap().kind,
            slip_model::verdict::VerdictKind::Mismatch,
            "{file}"
        );
        shard
    };
    for (file, finding, accepted) in [
        ("src/fold.cpp", "fold<", 0),
        ("src/query.cpp", "query<", 0),
        ("src/dep.cpp", "dep<int>(int)::<definition>", 0),
        ("src/zero.cpp", "zero<int>(int)::<definition>", 0),
        ("src/unwrap.cpp", "unwrap<int>(int)::<definition>", 0),
        ("src/partial.cpp", "box<int *>::get()::<definition>", 1),
        ("src/operand.cpp", "operand<int>(int)::<definition>", 0),
        ("src/default.cpp", "", 0),
        ("src/budget.cpp", "", 256),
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
    for (file, reason, consequences) in [
        ("src/fold.cpp", "pack", 0),
        ("src/query.cpp", "pack", 1),
        ("src/dep.cpp", "under_dependent", 1),
        ("src/operand.cpp", "derived_differs", 0),
        ("src/budget.cpp", "budget", 1),
    ] {
        let shard = observer(file);
        assert_eq!(counter(shard, &format!("verify.sites.refused.{reason}")), 1, "{file}");
        assert_eq!(counter(shard, "verify.findings.consequence"), consequences, "{file}");
    }
    assert_eq!(counter(observer("src/partial.cpp"), "verify.outcome.waived"), 0);
}
