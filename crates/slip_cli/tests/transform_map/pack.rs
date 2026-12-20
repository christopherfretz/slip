//! Rule S checks the whole definition, including names used only in types.
//! Keep the site plain so that dependence at the site cannot mask a missed pack.
use super::{
    PARALLEL_USE, assert_site_accepted, by_outcome, check_with_places, example, site_refused,
    site_run, site_tree, verify_counters,
};

#[test]
fn wp291_place_widened_to_parentheses() {
    let lib = "template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
               return f(g(r[0]), g(r[5]));\n}\n\
               template <class R, class G> int each(R &&r, G g) {\n  \
               return reduce(r, [](int a, int b) { return (foo(a, b)) + 0; }, g);\n}\n";
    let t = site_tree("wp291-paren", "c++17", lib, PARALLEL_USE);
    let original = t.read("src/lib.h");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    // The accepted run applied the swap: put the pre-image back.
    t.write("src/lib.h", &original);
    assert_site_accepted(&t, &s, 1, &[("src/lib.h:9:47", 1)], "lib::each");
    let lo = original.find("(foo(a, b))").unwrap() as u64;
    let check = check_with_places(&t, &s, |p| {
        p.lo = lo;
        p.hi = lo + "(foo(a, b))".len() as u64;
    });
    assert!(check.has_line("state not_verified"), "{check:?}");
    assert!(check.has_line("finding derived_changed lib::each<"), "{}", check.stdout);
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [0]);
    assert_eq!(site_refused(&t, "unaligned"), 1);
}

const CONTROLS: &str = r#"template <class... T> int head(int a) { return foo(a, 2); }
template <class... T> requires (sizeof...(T) > 0) int constrained(int a) { return foo(a, 2); }
template <class...> struct result { using type = int; };
template <class... T> typename result<T...>::type leading(int a) { return foo(a, 2); }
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
  int r = [](int a, int b) { return foo(a, b); }(1, 2);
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
  return lib::head<int, long>(1) + lib::constrained<int, long>(1) + lib::leading<int, long>(1)
      + lib::box<int, long>{}.each(1) + lib::sibling<int, long>{}.each(1)
      + lib::alias<int, long>{}.each(1) + lib::generic(1) + lib::binding(3) + lib::local(3)
      + lib::fragment<int, long>(1) + lib::nested(x, [](int v) { return v; })
      + lib::twice(x, [](int v) { return v; }) + lib::kept(2) + lib::member<int>().get()
      + lib::argument(2);
}
";

/// Exercise the accepted controls in one observer. Each control has
/// its own derived key and site in section 49, even when the same
/// key holds two sites. Every site must be present in the applied file.
#[test]
fn wp291_pack_free_sites_are_accepted_and_listed() {
    let t = site_tree("wp291-controls", "c++26", CONTROLS, CALLS);
    t.write("src/frag.inc", "int(sizeof(int))\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    let sites = [
        ("src/lib.h:5:48", 1),
        ("src/lib.h:6:83", 1),
        ("src/lib.h:8:75", 1),
        ("src/lib.h:9:61", 1),
        ("src/lib.h:11:28", 1),
        ("src/lib.h:17:46", 1),
        ("src/lib.h:20:37", 1),
        ("src/lib.h:25:37", 1),
        ("src/lib.h:30:37", 1),
        ("src/lib.h:35:37", 1),
        ("src/lib.h:45:62", 1),
        ("src/lib.h:48:46", 1),
        ("src/lib.h:48:58", 1),
        ("src/lib.h:51:42", 1),
        ("src/lib.h:54:55", 1),
        ("src/lib.h:57:43", 1),
    ];
    assert_site_accepted(&t, &s, 15, &sites, "lib::head");
    let section = by_outcome(&t);
    for name in [
        "constrained",
        "leading",
        "box",
        "sibling",
        "alias",
        "generic",
        "binding",
        "local",
        "fragment",
        "nested",
        "twice",
        "kept",
        "member",
        "argument",
    ] {
        let prefix = format!("lib::{name}");
        assert!(
            section.templates.iter().any(|x| x.name.starts_with(&prefix)),
            "{prefix}: {section:?}"
        );
    }
    assert_eq!(t.read("src/lib.h").matches("bar(").count(), sites.len() + 1);
}
