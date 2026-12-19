//! Review probe (WP-298): more variants of "a recorded selection read as
//! no selection". For each body the built-in operator is selected after a
//! failing operator template is tried; `alt` declares a function that a
//! wrong image would select instead. Where the place proves, the holder's
//! units must differ once `alt` is selected (spec/verify.md §4 step 3,
//! "Why it is sound"). Prints one line per variant and fails on any
//! proving place whose holder stays equal.

use super::*;

const PRE: &str = "
namespace kit {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class E> struct is_mask { static constexpr bool value = false; };
template <class E> using if_mask = typename enable_if<is_mask<E>::value>::type;
}
namespace outer {
template <class E, class = kit::if_mask<E>> E operator~(E);
template <class E, class = kit::if_mask<E>> E operator|(E, E);
template <class E, class = kit::if_mask<E>> bool operator==(E, E);
template <class E, class = kit::if_mask<E>> E operator,(E, E);
template <class E, class = kit::if_mask<E>> bool operator&&(E, E);
template <class E, class = kit::if_mask<E>> E operator-(E);
template <class E, class = kit::if_mask<E>> bool operator!(E);
template <class L, class R, class = kit::if_mask<R>> L operator+(L, R);
enum F { A = 1, B = 2 };
BODY
}";

const ALT_T: &str = "constexpr int operator~(F) { return 7; }";
const ALT_TM2: &str = "constexpr int operator~(F) { return -2; }";
const ALT_P: &str = "constexpr int operator|(F, F) { return 7; }";
const ALT_P3: &str = "constexpr int operator|(F, F) { return 3; }";

const CASES: &[(&str, &str, &str)] = &[
    ("default argument", "ALT int g(int x = ~A) { return x; }\nint f() { return g(); }", ALT_T),
    ("noexcept spec", "ALT int f() noexcept(~A != 0) { return 1; }", ALT_T),
    ("trailing decltype, other type", "ALT auto f() -> decltype(~A) { return 1; }", "constexpr long operator~(F) { return 7; }"),
    ("trailing decltype, same type", "ALT auto f() -> decltype(~A) { return 1; }", ALT_T),
    ("sizeof operand, same type", "ALT int f() { return sizeof(~A); }", ALT_T),
    ("sizeof operand, other type", "ALT int f() { return sizeof(~A); }", "constexpr char operator~(F) { return 7; }"),
    ("static data member init", "ALT struct D { static const int m = ~A; };\nint f() { return D::m; }", ALT_T),
    ("static data member init, same value", "ALT struct D { static const int m = ~A; };\nint f() { return D::m; }", ALT_TM2),
    ("namespace variable", "ALT int v = ~A;\nint f() { return v; }", ALT_T),
    ("constexpr namespace variable, same value", "ALT constexpr int v = ~A;\nint f() { return v; }", ALT_TM2),
    ("enumerator, same value", "ALT enum G { X = ~A };\nint f() { return X; }", ALT_TM2),
    ("array bound", "ALT int f() { int a[A | B]; return sizeof a; }", ALT_P),
    ("array bound, same value", "ALT int f() { int a[A | B]; return sizeof a; }", ALT_P3),
    ("bit-field width", "ALT struct BF { unsigned b : (A | B); };\nint f() { return sizeof(BF); }", ALT_P),
    ("template argument", "ALT template <int N> struct T { static constexpr int v = N; };\nint f() { return T<(A | B)>::v; }", ALT_P),
    ("template argument, same value", "ALT template <int N> struct T { static constexpr int v = N; };\nint f() { return T<(A | B)>::v; }", ALT_P3),
    ("static_assert", "ALT static_assert((A | B) != 0);\nint f() { return 1; }", ALT_P),
    ("requires clause", "ALT template <class T> requires ((A | B) != 0) int h(T) { return 1; }\nint f() { return h(0); }", ALT_P),
    ("equality (C++20 rewrite set)", "ALT int f() { return A == B; }", "constexpr bool operator==(F, F) { return true; }"),
    ("comma", "ALT int f() { return (A, B); }", "constexpr int operator,(F, F) { return 7; }"),
    ("logical and", "ALT int f() { return A && B; }", "constexpr bool operator&&(F, F) { return false; }"),
    ("unary minus", "ALT int f() { return -A; }", "constexpr int operator-(F) { return 7; }"),
    ("logical not", "ALT int f() { return !A; }", "constexpr bool operator!(F) { return true; }"),
    ("pointer arithmetic", "ALT int f() { static int a[4] = {1, 2, 3, 4}; return *(a + B); }", "constexpr int *operator+(int *p, F) { return p; }"),
    ("surrogate call", "struct S { using fp = int (*)(F); static int ff(F) { return 1; } operator fp() const { return ff; }\n template <class E, class = kit::if_mask<E>> int operator()(E) const;\nALT };\nint f() { S s; return s(A); }", "int operator()(F) const { return 2; }"),
    ("class template member, spec", "template <class T> struct M { int m(T t) { return ~t; } };\nALT int f() { return M<F>{}.m(A); }", ALT_T),
    ("generic lambda in function", "ALT int f() { auto l = [](auto t) { return ~t; }; return l(A); }", ALT_T),
    ("variable template", "ALT template <class T> constexpr int vt = ~T{};\nint f() { return vt<F>; }", ALT_T),
    ("alias/decltype in pattern", "ALT template <class T> using R = decltype(~T{});\nint f() { R<F> r = 0; return r; }", "constexpr long operator~(F) { return 7; }"),
    ("dependent surrogate call in a specialisation", "struct S { using fp = int (*)(F); static int ff(F) { return 1; } operator fp() const { return ff; }\n template <class E, class = kit::if_mask<E>> int operator()(E) const;\nALT };\ntemplate <class T> int g(T t) { return t(A); }\nint f() { return g(S{}); }", "int operator()(F) const { return 2; }"),
    ("dependent subscript on a class converting to a pointer", "struct P { int *p; operator int *() const { return p; }\n template <class E, class = kit::if_mask<E>> int &operator[](E) const;\nALT };\ntemplate <class T> int g(T q) { return q[A]; }\nint f() { int a[3] = {1, 2, 3}; return g(P{a}); }", "int &operator[](F) const { return *p; }"),
    ("dependent binary in a specialisation", "ALT template <class T> int g(T t) { return t | B; }\nint f() { return g(A); }", ALT_P),
    ("dependent conversion changes in a specialisation", "struct K { operator int() const { return 1; }\nALT };\ntemplate <class T> int g(T t) { return ~t; }\nint f() { return g(K{}); }", "operator int() { return 2; }"),
];

fn units_of(o: &Output, keys: &[Digest]) -> Vec<(Digest, Digest)> {
    let mut u: Vec<(Digest, Digest)> = o
        .digests
        .groups
        .iter()
        .flat_map(|g| g.units.iter().flatten())
        .filter(|u| keys.contains(&u.key))
        .map(|u| (u.key, u.digest))
        .collect();
    u.sort_unstable();
    u
}

fn names(o: &Output, keys: &[Digest]) -> Vec<String> {
    let mut n: Vec<String> =
        o.names.iter().filter(|(k, _)| keys.contains(k)).map(|(_, n)| n.clone()).collect();
    n.sort();
    n.dedup();
    n
}

fn feed_name(o: &Output, key: &Digest) -> String {
    o.names.iter().find(|(k, _)| k == key).map(|(_, n)| n.clone()).unwrap_or_default()
}

#[test]
fn zz_review298_more_variants() {
    let args = ["-fclang-compat=19"];
    let mut bad = Vec::new();
    for &(name, body, alt) in CASES {
        let pre = PRE.replace("BODY", &body.replace("ALT", ""));
        let post = PRE.replace("BODY", &body.replace("ALT", alt));
        let r = std::panic::catch_unwind(|| digest_cpp(&pre, &RuleTable::empty(), &args).0);
        let Ok(o) = r else {
            println!("VARIANT {name}: pre program does not digest");
            continue;
        };
        if o.attempts.is_empty() {
            println!("VARIANT {name}: no attempt");
            continue;
        }
        let p = std::panic::catch_unwind(|| digest_cpp(&post, &RuleTable::empty(), &args).0).ok();
        for f in &o.attempts {
            let fname = feed_name(&o, &f.key);
            let short: String = fname.chars().skip(51).take(40).collect();
            match &f.holders {
                Err(why) => println!("VARIANT {name}: [{short}] outers={} -> {why}", f.outers.len()),
                Ok(keys) => {
                    let hn = names(&o, keys);
                    let Some(p) = &p else {
                        println!("VARIANT {name}: [{short}] proves {hn:?}; alt program does not digest");
                        continue;
                    };
                    let (b, a) = (units_of(&o, keys), units_of(p, keys));
                    let same = b == a;
                    println!(
                        "VARIANT {name}: [{short}] outers={} proves {hn:?}; holder with alt {}",
                        f.outers.len(),
                        if same { "EQUAL" } else { "differs" }
                    );
                    if same && f.outers.is_empty() {
                        bad.push(name);
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "holders equal under a changed selection: {bad:?}");
}
