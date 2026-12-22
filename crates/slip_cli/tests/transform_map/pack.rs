//! Rule S checks the whole definition, including names used only in types.
//! Keep the site plain so that dependence at the site cannot mask a missed pack.
use super::{
    PARALLEL, PARALLEL_USE, SetState, Stages, Tree, assert_observer_sites, check_again,
    check_with_places, counter, example, site_observer, verify_shards,
};

const MOVE_ONLY: &str = r"struct Error {
  int value;
  Error(int n) : value(n) {}
  Error(Error &&);
  Error(const Error &) = delete;
  ~Error();
};
using Ref = Error *;
Error unwrap(Ref);
Ref wrap(Error);
Error foo(Error, Error);
Error bar(Error, Error);
template<class R, class F, class G> Ref reduce(R &&r, F f, G g) {
  return f(g(r[0]), g(r[5]));
}
template<class R, class G> Error each(R &&r, G g) {
  return unwrap(reduce(r, [](Ref Lhs, Ref Rhs) {
    return wrap(foo(unwrap(Lhs), unwrap(Rhs)));
  }, [&](auto &&v) { return wrap(g(v)); }));
}
";

const CONTROLS: &str = r#"template <class... T> int head(int a) { return foo(a, 2); }
template <class... T> struct box { int each(int a) { return foo(a, 2); } };
template <class... T> struct sibling {
  int each(int a) { return foo(a, 2); }
  int other(T... ts) { return sizeof...(ts); }
};
template <class... X> struct list { int n = 0; };
template <class... T> struct alias {
  using items = list<T...>;
  int each(int a) { items l; (void)l; return foo(a, 2); }
};
template <class T> int generic(T t) {
  int r = [](int a, int b) { return (foo(a, b)) + 0; }(1, 2);
  return r + [](auto v) { return v; }(0);
}
struct S { int x, y; };
template <class Q> int binding(Q q) {
  int r = [](int a, int b) { return foo(a, b); }(1, 2);
  template for (auto e : {1, 2}) { auto [p, w] = S{e, int(q)}; r += p; }
  return r;
}
template <class Q> int local(Q q) {
  int r = [](int a, int b) { return foo(a, b); }(1, 2);
  template for (auto e : {1, 2}) { int p = e + int(q); r += p; }
  return r;
}
template <class... T> int fragment(int a) {
  int r = [](int a, int b) { return foo(a, b); }(1, 2);
  r +=
#include "frag.inc"
  ;
  return r + a;
}
template <class R, class F, class G> int reduce(R &&r, F f, G g) {
  return f(g(r[0]), g(r[5]));
}
template <class R, class G> int nested(R &&r, G g) {
  return reduce(r, [](int a, int b) { return [a, b] { return foo(a, b); }(); }, g);
}
template <class R, class G> int twice(R &&r, G g) {
  return reduce(r, [](int a, int b) { return foo(a, b) + foo(b, a); }, g);
}
template <class T> int kept(T x) {
  if constexpr (sizeof(T) == 4) { return foo(1, 2); }
  return int(x);
}
template <class T> struct member { int get() { return foo(1, 2); } T t; };
#define LIB_ID(x) (x)
template <class T> int argument(T x) {
  return [](int a, int b) { return LIB_ID(foo(a, b)); }(1, 2) + int(x);
}
"#;
const CALLS: &str = r"int ua() {
  int x[6] = {};
  return lib::head<int, long>(1)
      + lib::box<int, long>{}.each(1) + lib::sibling<int, long>{}.each(1)
      + lib::alias<int, long>{}.each(1) + lib::generic(1) + lib::binding(3) + lib::local(3)
      + lib::fragment<int, long>(1) + lib::nested(x, [](int v) { return v; })
      + lib::twice(x, [](int v) { return v; }) + lib::kept(2) + lib::member<int>().get()
      + lib::argument(2);
}
";

/// One transform, four independent observers. Keep the two reduction
/// fixtures at C++17 and the pack controls at C++26.
#[test]
fn wp291_wp288_pack_free_sites_are_accepted_and_listed() {
    let t = Tree::new("wp291-accepted");
    let declarations = "int foo(int a, int b);\nint bar(int a, int b);\n";
    let header = |body: &str| format!("#pragma once\nnamespace lib {{\n{declarations}{body}}}\n");
    let controls = header(CONTROLS);
    let parallel = header(PARALLEL);
    let lambda = header(
        "template <class T> int each(T x) {\n  auto l = [](int y) { return foo(y, 2); };\n  return l(1) + int(x);\n}\n",
    );
    let moves = format!("#pragma once\nnamespace moves {{\n{MOVE_ONLY}}}\n");
    let restore = || {
        t.write("src/lib.h", &controls);
        t.write("src/parallel.h", &parallel);
        t.write("src/lambda.h", &lambda);
        t.write("src/moves.h", &moves);
    };
    restore();
    t.write("src/frag.inc", "int(sizeof(int))\n");
    t.write("src/a.cpp", &format!("#include \"lib.h\"\n{CALLS}"));
    t.write("src/b.cpp", &format!("#include \"parallel.h\"\n{PARALLEL_USE}"));
    t.write(
        "src/c.cpp",
        "#include \"moves.h\"\nint use_moves() { int nums[6] = {};
        return moves::each(nums, [](int v) -> moves::Error { return moves::Error(v); }).value; }\n",
    );
    t.write(
        "src/lambda.cpp",
        "#include \"lambda.h\"\nint lambda_user() { return lib::each(2); }\n",
    );
    t.db(&[
        ("src/lambda.cpp", ""),
        ("src/a.cpp", "-std=c++26"),
        ("src/b.cpp", "-std=c++17"),
        ("src/c.cpp", "-std=c++17"),
    ]);
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(
        &example("swap_arguments.cpp"),
        &[r#"-DSWAP_PAIRS={"lib::foo","lib::bar"},{"moves::foo","moves::foo"}"#],
        "16",
        &dir,
    );
    assert_eq!(s.set.state, SetState::Accepted, "{s:?}");
    assert!(s.check.has_line("state verified_by_outcome"), "{s:?}");
    assert!(s.check.has_line("tier by_outcome: strict 0, by_outcome 4, not_accepted 0"), "{s:?}");
    assert_eq!(s.check.code(), Some(0));
    assert_eq!(s.apply.as_ref().unwrap().code(), Some(0));
    let shards = verify_shards(&t);
    assert_eq!(shards.len(), 4);
    super::wp288_a_consequence_through_a_lambda_in_a_template(&t, &s);
    controls_listed(&t, site_observer(&shards, &t, "src/lib.h"));
    assert_observer_sites(
        site_observer(&shards, &t, "src/parallel.h"),
        2,
        &[("src/parallel.h:9:46", 2)],
        "lib::each",
    );
    assert_observer_sites(
        site_observer(&shards, &t, "src/moves.h"),
        2,
        &[("src/moves.h:20:17", 2)],
        "moves::each",
    );
    assert!(
        s.check.has_line("finding derived_changed moves::each<int (&)[6], (lambda)>"),
        "{}",
        s.check.stdout
    );
    assert!(t.read("src/moves.h").contains("foo(unwrap(Rhs), unwrap(Lhs))"));
    assert!(t.read("src/parallel.h").contains("return bar(b, a);"));
    restore();
    let out = check_again(&t, &s, &["--report", "r.json"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let report = t.read("r.json");
    assert!(report.contains("\"declared_site\""), "{report}");
    wrong_places(&t, &s, &controls);
}

fn controls_listed(t: &Tree, shard: &slip_model::Shard) {
    // Each of the thirteen direct holders also has a specialisation.
    // The two sites in twice share that pair of keys.
    let sites = [
        ("src/lib.h:5:48", 2),
        ("src/lib.h:6:61", 2),
        ("src/lib.h:8:28", 2),
        ("src/lib.h:14:46", 2),
        ("src/lib.h:17:38", 2),
        ("src/lib.h:22:37", 2),
        ("src/lib.h:27:37", 2),
        ("src/lib.h:32:37", 2),
        ("src/lib.h:42:62", 2),
        ("src/lib.h:45:46", 2),
        ("src/lib.h:45:58", 2),
        ("src/lib.h:48:42", 2),
        ("src/lib.h:51:55", 2),
        ("src/lib.h:54:43", 2),
    ];
    assert_observer_sites(shard, 26, &sites, "lib::head");
    let section = shard.by_outcome.as_ref().unwrap();
    // The four member names each combine two keys. The other nine
    // direct names and their specialisations occupy separate rows.
    // The sixteen-row limit omits both rows of local, nested and twice.
    // All their site locations and counts are checked above.
    assert_eq!(section.templates_more, 6);
    assert_eq!(
        section.templates.iter().map(|r| (r.name.as_str(), r.keys)).collect::<Vec<_>>(),
        [
            ("lib::alias::each(int)", 2),
            ("lib::box::each(int)", 2),
            ("lib::member::get()", 2),
            ("lib::sibling::each(int)", 2),
            ("lib::argument", 1),
            ("lib::argument(type-parameter-0-0)", 1),
            ("lib::binding", 1),
            ("lib::binding(type-parameter-0-0)", 1),
            ("lib::fragment", 1),
            ("lib::fragment(int)", 1),
            ("lib::generic", 1),
            ("lib::generic(type-parameter-0-0)", 1),
            ("lib::head", 1),
            ("lib::head(int)", 1),
            ("lib::kept", 1),
            ("lib::kept(type-parameter-0-0)", 1),
        ]
    );
    let verdict = shard.verdict.as_ref().unwrap();
    for name in [
        "head", "box", "sibling", "alias", "generic", "binding", "local", "fragment", "nested",
        "twice", "kept", "member", "argument",
    ] {
        let prefix = format!("lib::{name}");
        assert!(
            verdict.findings.iter().any(|f| {
                f.kind == slip_model::verdict::FindingKind::Changed && f.name.contains(&prefix)
            }),
            "{prefix}: {verdict:?}"
        );
        let shown = section.templates.iter().any(|x| x.name.starts_with(&prefix));
        assert_eq!(shown, !matches!(name, "local" | "nested" | "twice"), "{prefix}: {section:?}");
    }
    assert_eq!(t.read("src/lib.h").matches("bar(").count(), sites.len() + 1);
}

/// w8 shifts the reduction's place past the callee. A second observer
/// widens just the generic lambda's place to its parentheses. Both other
/// observers keep their valid swaps and must still be accepted.
fn wrong_places(t: &Tree, s: &Stages, controls: &str) {
    let lo = controls.find("(foo(a, b)) + 0").unwrap() as u64;
    let check = check_with_places(t, s, |p| {
        let path = &s.set.files[p.file as usize].path;
        if path.ends_with(b"/parallel.h") {
            p.lo += "foo".len() as u64;
        } else if path.ends_with(b"/lib.h") && p.lo == lo + 1 {
            p.lo = lo;
            p.hi = lo + "(foo(a, b))".len() as u64;
        }
    });
    assert!(check.has_line("state not_verified"), "{check:?}");
    assert!(
        check.has_line("tier not_accepted: strict 0, by_outcome 2, not_accepted 2"),
        "{check:?}"
    );
    let shards = verify_shards(t);
    for (file, instance, count) in [
        ("src/lib.h", "lib::generic<int>(int)", 24),
        ("src/parallel.h", "lib::each<int (&)[6], (lambda)>(int (&)[6], (lambda))", 0),
    ] {
        let shard = site_observer(&shards, t, file);
        let name = format!("{instance}::<definition>");
        assert!(check.has_line(&format!("finding derived_changed {name}")), "{}", check.stdout);
        assert!(
            shard.verdict.as_ref().unwrap().findings.iter().any(|f| {
                f.kind == slip_model::verdict::FindingKind::DerivedChanged && f.name == name
            }),
            "{file}: {name}"
        );
        assert!(shard.by_outcome.is_none());
        assert_eq!(counter(shard, "verify.sites.accepted"), count);
        assert_eq!(counter(shard, "verify.sites.refused.unaligned"), 2);
    }
    assert_observer_sites(
        site_observer(&shards, t, "src/lambda.h"),
        2,
        &[("src/lambda.h:6:31", 2)],
        "lib::each",
    );
    assert_observer_sites(
        site_observer(&shards, t, "src/moves.h"),
        2,
        &[("src/moves.h:20:17", 2)],
        "moves::each",
    );
}
