//! WP-284 (round 1): the rename form of the `wp342` wrong images
//! (`spec/verify.md` §7.4). Renaming `legacy::helper` to `probe` makes an
//! unqualified dependent call `probe(...)` in a SFINAE context find the
//! renamed function: the callee flips (w5), a candidate is added with the
//! selection unchanged (w4), or a partial specialisation flips (w3, the
//! `void_t` detection idiom). Each tree also has a `kit::tuple` whose
//! base's default argument leaves the account open (a waivable
//! `derived_indeterminate`), so the observer is a `mismatch` the outcome
//! tier sees. Each is refused by `slip rename --write`, nothing written.
//! The right twin renames `helper` to `helper2`, which nothing captures:
//! accepted by outcome and written.

use super::Tree;

/// The `kit` namespace every tree shares: `tuple`'s base reads
/// `__is_empty` through a default argument, which leaves its key open.
const KIT: &str = "namespace kit {
template <class T, T v> struct constant { static constexpr T value = v; };
template <class T> constexpr bool empty_v() { return __is_empty(T); }
template <class T> struct is_empty { static constexpr bool value = empty_v<T>(); };
template <unsigned I, class H, bool = is_empty<H>::value> struct Head_base { H head; };
template <class...> using void_t = void;
template <class A, class B> struct tuple : Head_base<0, A>, Head_base<1, B> {
  tuple(A a, B b) : Head_base<0, A>{a}, Head_base<1, B>{b} {}
  A &first() { return static_cast<Head_base<0, A> &>(*this).head; }
  B &second() { return static_cast<Head_base<1, B> &>(*this).head; }
};
}
";

/// w5: `f(x, 0)` selects `f(T, int)` once `probe(t)` is well formed.
const CALLEE_FLIP: &str = "namespace legacy {
struct X { int v; };
template <class U> void helper(U) {}
template <class T> auto f(T t, int) -> decltype(probe(t), 1) { return 1; }
template <class T> int f(T, long) { return 2; }
int g(X x) { kit::tuple<X, long> t{x, 4}; return f(x, 0) + t.second() - 2 + t.first().v; }
}
int main() { return legacy::g(legacy::X{3}); }
";

/// w4: `f(x, 0L)` still selects `f(T, long)`; `f(T, int)` becomes a
/// viable candidate.
const CANDIDATE_ADDED: &str = "namespace legacy {
struct X { int v; };
template <class U> void helper(U) {}
template <class T> auto f(T t, int) -> decltype(probe(t), 1) { return 1; }
template <class T> int f(T, long) { return 2; }
int g(X x) { kit::tuple<X, long> t{x, 4}; return f(x, 0L) + t.second() - 2 + t.first().v; }
}
int main() { return legacy::g(legacy::X{3}); }
";

/// w3: `has_probe<S>` selects its partial specialisation once
/// `probe((S *)0)` is well formed.
const PARTIAL_FLIP: &str = "namespace legacy {
struct S { int v; };
template <class U> int helper(U *) { return 7; }
template <class T, class = void> struct has_probe : kit::constant<bool, false> {};
template <class T> struct has_probe<T, kit::void_t<decltype(probe((T *)0))>> : kit::constant<bool, true> {};
template <class T> int call() {
  kit::tuple<T, long> t{T{3}, 4};
  if constexpr (has_probe<T>::value) return 100; else return t.second() - 2 + t.first().v;
}
}
int main() { return legacy::call<legacy::S>(); }
";

/// Renames `legacy::helper` to `to` with `--write` in a one-unit tree of
/// `body`; returns the output and the unit before and after.
fn rename_helper(name: &str, body: &str, to: &str) -> (super::Out, String, String) {
    let t = Tree::new(&format!("wp284-rename-{name}"));
    let text = format!("{KIT}{body}");
    t.write("src/a.cpp", &text);
    t.db(&["src/a.cpp"]);
    let plan = t.plan("store");
    let out = t.slip(&[
        "rename",
        "--plan",
        &plan,
        "--from",
        "legacy::helper",
        "--to",
        to,
        "--owned",
        "src",
        "--store",
        "store",
        "-j",
        "1",
        "--write",
    ]);
    let after = t.read("src/a.cpp");
    (out, text, after)
}

fn assert_refused(name: &str, body: &str) {
    let (out, before, after) = rename_helper(name, body, "probe");
    let lines: Vec<&str> = out.stdout.lines().collect();
    assert!(lines.contains(&"state not_verified"), "{name}: {out:?}");
    assert!(lines.iter().any(|l| l.starts_with("tier not_accepted: ")), "{name}: {out:?}");
    assert!(!lines.iter().any(|l| l.starts_with("tier by_outcome")), "{name}: {out:?}");
    assert_eq!(out.code(), Some(1), "{name}: {out:?}");
    assert_eq!(after, before, "{name}: nothing written: {out:?}");
}

#[test]
fn wp284_rename_callee_flip_is_refused() {
    assert_refused("callee-flip", CALLEE_FLIP);
}

#[test]
fn wp284_rename_candidate_added_is_refused() {
    assert_refused("candidate-added", CANDIDATE_ADDED);
}

#[test]
fn wp284_rename_partial_flip_is_refused() {
    assert_refused("partial-flip", PARTIAL_FLIP);
}

/// The right twin: the callee-flip tree renamed to a name nothing
/// captures is accepted by outcome and written.
#[test]
fn wp284_rename_control_is_accepted_by_outcome() {
    let (out, _, after) = rename_helper("control", CALLEE_FLIP, "helper2");
    let lines: Vec<&str> = out.stdout.lines().collect();
    assert!(lines.contains(&"state verified_by_outcome"), "{out:?}");
    assert!(lines.iter().any(|l| l.starts_with("tier by_outcome: ")), "{out:?}");
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(after.contains("void helper2(U)"), "{after}");
}

/// `status_of` (`spec/edits.md` §7.4 row 5): residue that is only a
/// `mention` is not a reason a `verified_with_residue` result has, so a
/// rename accepted by outcome whose only residue is a mention (a comment
/// naming the old name) still exits 0 and is written (WP-284 review).
#[test]
fn wp284_rename_by_outcome_with_mention_residue_exits_0() {
    let body = format!("{CALLEE_FLIP}// legacy::helper is kept for old callers\n");
    let (out, _, after) = rename_helper("mention", &body, "helper2");
    let lines: Vec<&str> = out.stdout.lines().collect();
    assert!(lines.contains(&"state verified_by_outcome"), "{out:?}");
    assert!(lines.iter().any(|l| l.starts_with("tier by_outcome: ")), "{out:?}");
    let residue = lines.iter().find(|l| l.starts_with("residue: ")).expect("a residue line");
    assert!(residue.ends_with("mentions 1"), "{out:?}");
    assert!(residue.starts_with("residue: dependent 0, not_compiled 0, not_planned 0;"), "{out:?}");
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(after.contains("void helper2(U)"), "{after}");
}
