//! Review probes for the forward-only potential reach (`h_reach`): real
//! argument-dependent uses of a staying function, each of which must keep the
//! function's parameter type with it (or the image must behave as before).

use super::{Done, case_exits, converge, engine, verify_target};

fn report(tag: &str, done: &Done) {
    let lost: Vec<(String, String)> = done
        .out
        .adl_reach_lost
        .iter()
        .map(|r| (r.function_name.clone(), r.from_name.clone()))
        .collect();
    let arms: Vec<(String, String)> =
        done.out.stay_why.iter().map(|w| (w.name.clone(), w.arm.clone())).collect();
    eprintln!("zz407 {tag}: lost={lost:?}\narms={arms:?}\n{}", done.summary());
}

fn exits_match(tag: &str, done: &Done, want: i32) {
    let (pre, post) = case_exits(done, &["t.cpp"]);
    let run = engine(done);
    eprintln!(
        "zz407 {tag}: exits pre={pre:?} post={post:?} accepted={} clang_ok={} verified={:?} refusals={:?}",
        run.accepted, run.clang_ok, run.verified, run.refusals
    );
    assert_eq!(pre, Some(want), "{tag}");
    assert_eq!(post, pre, "{tag}: the image behaves differently\n{}", done.summary());
}

/// A concept's requires-expression uses the staying `operator<<` by
/// argument-dependent lookup on `Time`; `if constexpr` reads the answer. If
/// `Time` and `Stream` move while the operator stays, the concept turns false
/// and the program returns 5 instead of 3 with no selection changed.
#[test]
fn zz_wp407_concept_requires_use() {
    let src = "namespace legacy {
struct Stream { int n; };
struct Time { int t; };
inline Stream &operator<<(Stream &s, Time) { return s; }
}
template<class T> concept Printable = requires(legacy::Stream &s, T t) { s << t; };
int main() { if constexpr (Printable<legacy::Time>) return 3; else return 5; }
";
    let done =
        converge("zz407_concept", &[("t.cpp", src)], &[("t.cpp", &[])], "stay legacy::operator<<");
    report("concept", &done);
    exits_match("concept", &done, 3);
    if verify_target() {
        assert_eq!(engine(&done).verified, Some(true), "{}", done.summary());
    }
}

/// The C++17 detection idiom: a partial specialisation chosen by SFINAE on
/// `Stream << T`, found by argument-dependent lookup only.
#[test]
fn zz_wp407_sfinae_detection_use() {
    let src = "namespace legacy {
struct Stream { int n; };
struct Time { int t; };
inline Stream &operator<<(Stream &s, Time) { return s; }
}
template<class T> T &&declv();
template<class T, class = void> struct has_out { static constexpr int v = 5; };
template<class T> struct has_out<T, decltype((void)(declv<legacy::Stream &>() << declv<T>()))> {
    static constexpr int v = 3;
};
int main() { return has_out<legacy::Time>::v; }
";
    let done =
        converge("zz407_sfinae", &[("t.cpp", src)], &[("t.cpp", &[])], "stay legacy::operator<<");
    report("sfinae", &done);
    exits_match("sfinae", &done, 3);
}

/// Positive control: a dependent operator call in a template instantiated with
/// the type has its own row and keeps a bringer.
#[test]
fn zz_wp407_dependent_operator_in_template() {
    let src = "namespace legacy {
struct Stream { int n; };
struct Time { int t; };
inline Stream &operator<<(Stream &s, Time t) { s.n = t.t; return s; }
}
template<class T> int put(T t) { legacy::Stream s{0}; s << t; return s.n; }
int main() { return put(legacy::Time{3}); }
";
    let done =
        converge("zz407_dep_op", &[("t.cpp", src)], &[("t.cpp", &[])], "stay legacy::operator<<");
    report("dep_op", &done);
    assert!(
        done.stays("legacy::Time") || done.stays("legacy::Stream"),
        "a bringer must stay with the operator\n{}",
        done.summary()
    );
    exits_match("dep_op", &done, 3);
}

/// Done (c) with `is_separator` kept by the policy (defined, so the program runs).
#[test]
fn zz_wp407_policy_pinned_is_separator() {
    let src = "namespace legacy {
struct Style {};
inline bool is_separator(char c, Style) { return c == '/'; }
}
bool f(legacy::Style s) { return is_separator('/', s); }
int main() { return f(legacy::Style{}) ? 3 : 5; }
";
    let done = converge(
        "zz407_sep_policy",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::is_separator",
    );
    report("sep_policy", &done);
    assert!(done.stays("legacy::Style"), "{}", done.summary());
    assert!(done.out.adl_reach_lost.is_empty());
    exits_match("sep_policy", &done, 3);
}

/// A structured binding calls `get<I>(e)` implicitly, found by
/// argument-dependent lookup on `P` (no written token).
#[test]
fn zz_wp407_structured_binding_get() {
    let src = "using size_t = decltype(sizeof 0);
namespace std {
template<class T> struct tuple_size;
template<size_t I, class T> struct tuple_element;
}
namespace legacy {
struct P { int a, b; };
template<size_t I> int get(const P &p) { return I == 0 ? p.a : p.b; }
}
template<> struct std::tuple_size<legacy::P> { static constexpr size_t value = 2; };
template<size_t I> struct std::tuple_element<I, legacy::P> { using type = int; };
int main() { auto [x, y] = legacy::P{1, 2}; return x + y; }
";
    let done = converge("zz407_sb_get", &[("t.cpp", src)], &[("t.cpp", &[])], "stay legacy::get");
    report("sb_get", &done);
    exits_match("sb_get", &done, 3);
}
