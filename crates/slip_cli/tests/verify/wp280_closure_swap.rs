//! WP-280: two closures of one owner trade places (Kiln WP-5445, Kiln
//! `spec/ast.md` §18.12.10 "Closure keys"; `spec/digest.md` §4.3,
//! `spec/verify.md` §7).
//!
//! Before Kiln WP-5445, Kiln's identity key of a closure type was its
//! owner, its call-operator signature and its number, so two closures of
//! one owner that Kiln numbers in two numbering contexts could have
//! byte-equal keys. A check that compared those keys before and after an
//! edit would take an image in which the two closures trade places for
//! the identity. The first tests below are the shapes Kiln found such a
//! pair in; the controls are C++17 variants Kiln found sound, and one
//! (`k7`) whose specialisations `g<A>` and `g<B>` are units keyed through
//! the two closures.
//!
//! Each shape writes the bodies of its two closures as `@A@` and `@B@`.
//! The pre-image has `A` return 1 and `B` 2. The swap image is the same
//! text with the two values exchanged: every use of closure `A` now runs
//! what closure `B` ran, and the program clang builds returns another
//! value (checked). The twin is the pre-image unchanged. `g` calls its
//! argument so that a closure's body reaches the result; the keys Kiln
//! gives the closures do not depend on their bodies.
//!
//! Verify must reject every swap. Verify keys a closure as `local(n)`
//! under its owner and digests it in place in its owner's stream
//! (digest §4.3), not by Kiln's closure key; where it cannot number a
//! closure (a lambda-expression only a type holds, a class template's
//! instantiated members) the key is indeterminate and verify fails
//! closed: the twin is refused too, with indeterminate findings only, so
//! no swap can pass silently. Where verify numbers both closures, the twin
//! is accepted. Every verdict here is the same with Kiln before and after
//! WP-5445. A verify that dropped a closure's number from its key would
//! not accept a swap either (the in-place digest still differs); it would
//! refuse `k7`'s twin, whose two specialisations then share one key
//! (`collision`, digest §3.4).

use super::{Fixture, Value, assert_verdict, groups, oracle, proc, run_bounded, u64_at};

/// What verify says of a shape's twin (the pre-image unchanged).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Twin {
    /// Accepted: verify numbers both closures.
    Verified,
    /// Refused with indeterminate findings only: verify has no key for a
    /// closure of the shape and fails closed.
    Indeterminate,
}

struct Shape {
    name: &'static str,
    std: &'static str,
    /// The source, with `@A@` and `@B@` for the two closures' results and
    /// a function `int use()` the witness program returns.
    source: String,
    twin: Twin,
    /// The findings of the swap image that are not indeterminate, as
    /// `(kind, name)`; empty when its findings are all indeterminate.
    swap: &'static [(&'static str, &'static str)],
}

const G: &str = "template <class T> int g(T t) { return t(); }\n";

/// The text of `shape` with closure `A` returning `a` and `B` returning `b`.
fn text(shape: &Shape, a: u8, b: u8) -> String {
    shape.source.replace("@A@", &a.to_string()).replace("@B@", &b.to_string())
}

/// What `use()` returns in `source`, built by clang at the shape's standard.
fn witness(f: &Fixture, shape: &Shape, side: &str, source: &str) -> i32 {
    let main = f.write(
        &format!("witness/{side}.cpp"),
        &format!("{source}int main() {{ return use(); }}\n"),
    );
    let binary = f.path(&format!("witness/{side}"));
    let mut clang = oracle::oracle().link();
    clang.env("TMPDIR", f.path("witness")).arg(format!("-std={}", shape.std)).arg(&main);
    clang.arg("-o").arg(&binary);
    let built = run_bounded(clang);
    assert_eq!(built.code(), Some(0), "{} {side}: {built:?}", shape.name);
    run_bounded(proc::built(&binary)).code().unwrap_or_else(|| panic!("{} {side}", shape.name))
}

/// Verify of the image whose `a.cpp` is `post` against the pre-image
/// `pre`, nothing declared.
fn verify(shape: &Shape, which: &str, pre: &str, post: &str) -> (super::Out, Value) {
    let f = Fixture::new(&format!("wp280-{}-{which}", shape.name));
    let before = witness(&f, shape, "pre", pre);
    let after = witness(&f, shape, "post", post);
    if pre == post {
        assert_eq!(before, after, "{}", shape.name);
    } else {
        assert_ne!(before, after, "{}: the swap image is a wrong image", shape.name);
    }
    f.write("s/a.cpp", pre);
    f.write("post/a.cpp", post);
    let dir = Fixture::text(&f.path("s"));
    f.write(
        "cdb.json",
        &format!(
            "[{{\"directory\": \"{dir}\", \"file\": \"a.cpp\", \"command\": \"clang++ -std={} -c \
             a.cpp\"}}]\n",
            shape.std
        ),
    );
    let plan = f.parse();
    let root = Fixture::text(&f.path("s"));
    let image = Fixture::text(&f.path("post"));
    f.verify_report(&plan, &["--root", &root, "--post", &image])
}

/// The groups of `report` that are not indeterminate.
fn real_groups(report: &Value) -> Vec<(String, String)> {
    groups(report).into_iter().filter(|(kind, _)| !kind.ends_with("indeterminate")).collect()
}

/// The swap image is rejected with the shape's findings; the twin is
/// accepted, or refused with indeterminate findings only.
fn check(shape: &Shape) {
    let pre = text(shape, 1, 2);
    let swapped = text(shape, 2, 1);

    let (out, report) = verify(shape, "swap", &pre, &swapped);
    assert_verdict(&out, &report, "not_verified");
    let real = real_groups(&report);
    let want: Vec<(String, String)> =
        shape.swap.iter().map(|&(k, n)| (k.to_owned(), n.to_owned())).collect();
    assert_eq!(real, want, "{}: swap {out:?}", shape.name);
    if want.is_empty() {
        assert_eq!(u64_at(&report, "observers.indeterminate_only"), 1, "{}", shape.name);
    }

    let (out, report) = verify(shape, "twin", &pre, &pre);
    match shape.twin {
        Twin::Verified => {
            assert_verdict(&out, &report, "verified");
            assert!(groups(&report).is_empty(), "{}: twin {out:?}", shape.name);
        }
        Twin::Indeterminate => {
            assert_verdict(&out, &report, "not_verified");
            assert!(real_groups(&report).is_empty(), "{}: twin {out:?}", shape.name);
            assert!(!groups(&report).is_empty(), "{}: twin {out:?}", shape.name);
            assert_eq!(u64_at(&report, "observers.indeterminate_only"), 1, "{}", shape.name);
        }
    }
}

// ----- the shapes Kiln found colliding before WP-5445 -----------------------------

/// C1: a lambda in a member function's trailing return type and one in
/// its body, in a class template.
#[test]
fn wp280_c1_return_type_closure_and_body_closure() {
    let source = "template <class T> struct S {
    auto f() -> decltype([]{ return @A@; }) { auto b = []{ return @B@; }; g(b); return {}; }
};
int use() { S<int> s; return g(s.f()); }
";
    check(&Shape {
        name: "c1",
        std: "c++20",
        source: format!("{G}{source}"),
        twin: Twin::Indeterminate,
        swap: &[("derived_changed", "S<int>::f()::<operands>")],
    });
}

/// C2: an unevaluated lambda and an evaluated one in one variable
/// template's initialiser.
#[test]
fn wp280_c2_variable_template_initialiser() {
    let source = "namespace n {
template <class T> inline int v = g(decltype([]{ return @A@; }){}) * 10 + g([]{ return @B@; });
}
int use() { return n::v<int>; }
";
    check(&Shape {
        name: "c2",
        std: "c++20",
        source: format!("{G}{source}"),
        twin: Twin::Indeterminate,
        swap: &[
            ("derived_changed", "n::v<int>::<definition>"),
            ("derived_changed", "n::v<int>::<definition>::<operands>"),
        ],
    });
}

/// C3: the same pair in a class template's default member initialiser.
#[test]
fn wp280_c3_default_member_initialiser_of_a_class_template() {
    let source = "template <class T> struct S {
    int x = g(decltype([]{ return @A@; }){}) * 10 + g([]{ return @B@; });
};
S<int> s;
int use() { return s.x; }
";
    check(&Shape {
        name: "c3",
        std: "c++20",
        source: format!("{G}{source}"),
        twin: Twin::Indeterminate,
        swap: &[
            ("derived_changed", "S<int>::x::<default_argument 0>"),
            ("derived_changed", "S<int>::x::<default_argument 0>::<operands>"),
        ],
    });
}

/// C5: an alias template whose type is a closure, used by two inline
/// functions: each use is a closure of its own from one
/// lambda-expression, so no source text names one closure rather than the
/// other. The closest swap: `f2`'s result is told apart by `@B@`, and the
/// alias's closure changes from `A` to `B`'s value. Verify has no key for
/// the alias's closures and fails closed on both images.
#[test]
fn wp280_c5_alias_template_closure_used_twice() {
    let source = "namespace n { template <class T> using A = decltype([]{ return @A@; }); }
inline int f1() { return g(n::A<int>{}); }
inline int f2() { return g(n::A<int>{}) + @B@; }
int use() { return f1() * 10 + f2(); }
";
    check(&Shape {
        name: "c5",
        std: "c++20",
        source: format!("{G}{source}"),
        twin: Twin::Indeterminate,
        swap: &[],
    });
}

/// C6: a lambda in an inline function's body and one in the
/// noexcept-specifier of another lambda of that body.
#[test]
fn wp280_c6_body_closure_and_noexcept_specifier_closure() {
    check(&Shape {
        name: "c6",
        std: "c++20",
        source: "inline int get() {
    auto z = []{ return @A@; };
    auto w = [](int) noexcept(noexcept([]{ return @B@; }())) { return 0; };
    return z() + w(0);
}
int use() { return get(); }
"
        .to_owned(),
        twin: Twin::Verified,
        swap: &[("changed", "get()"), ("derived_changed", "get()::<operands>")],
    });
}

/// G (C++17): the pattern's first `static_assert` closure and the
/// instantiation's second closure (the static data member's). Kiln
/// WP-5459 is a separate numbering bug of this shape that moves the bytes
/// of that closure's key again; the test reads verdicts and finding names
/// only, never key bytes.
#[test]
fn wp280_g_static_assert_closure_and_member_closure() {
    check(&Shape {
        name: "g",
        std: "c++17",
        source: "template <class T> struct S {
    static_assert([]{ return @A@; }() != 0);
    static constexpr int v = []{ return @B@; }();
    static_assert([]{ return 3; }() != 0);
};
template struct S<int>;
int use() { return S<int>::v; }
"
        .to_owned(),
        twin: Twin::Indeterminate,
        swap: &[
            ("changed", "S::v"),
            ("derived_changed", "S<int>::v::<definition>"),
            ("derived_changed", "S<int>::v::<value>"),
        ],
    });
}

// ----- C++17 variants Kiln found sound: controls ----------------------------------

/// Two default-argument lambdas of one member function.
#[test]
fn wp280_control_two_default_argument_closures() {
    check(&Shape {
        name: "k1",
        std: "c++17",
        source: "struct S { int f(int a = []{ return @A@; }(), int b = []{ return @B@; }()) { return a * 10 + b; } };
int use() { return S().f(); }
"
            .to_owned(),
        twin: Twin::Verified,
        swap: &[("changed", "S::f(int, int)")],
    });
}

/// A default-argument lambda and a body lambda of one member function.
#[test]
fn wp280_control_default_argument_closure_and_body_closure() {
    check(&Shape {
        name: "k2",
        std: "c++17",
        source: "struct S { int f(int a = []{ return @A@; }()) { auto l = []{ return @B@; }; return a * 10 + l(); } };
int use() { return S().f(); }
"
            .to_owned(),
        twin: Twin::Verified,
        swap: &[("changed", "S::f(int)")],
    });
}

/// The class-template member form of the last: verify has no number for
/// the instantiated default argument's closure and fails closed on it.
#[test]
fn wp280_control_class_template_default_argument_and_body() {
    check(&Shape {
        name: "k3",
        std: "c++17",
        source: "template <class T> struct S {
    int f(int a = []{ return @A@; }()) { auto l = []{ return @B@; }; return a * 10 + l(); }
};
int use() { return S<int>().f(); }
"
        .to_owned(),
        twin: Twin::Indeterminate,
        swap: &[("changed", "S::f(int)"), ("derived_changed", "S<int>::f(int)::<definition>")],
    });
}

/// The class-template member form with two default member initialisers.
#[test]
fn wp280_control_class_template_two_default_member_initialisers() {
    check(&Shape {
        name: "k3b",
        std: "c++17",
        source: "template <class T> struct S { int x = []{ return @A@; }(); int y = []{ return @B@; }(); };
int use() { S<int> s; return s.x * 10 + s.y; }
"
            .to_owned(),
        twin: Twin::Verified,
        swap: &[
            ("changed", "S::x"),
            ("changed", "S::y"),
            ("derived_changed", "S<int>::x::<default_argument 0>"),
            ("derived_changed", "S<int>::y::<default_argument 0>"),
        ],
    });
}

/// Default member initialisers of two members.
#[test]
fn wp280_control_two_default_member_initialisers() {
    check(&Shape {
        name: "k4",
        std: "c++17",
        source: "struct S { int x = []{ return @A@; }(); int y = []{ return @B@; }(); };
int use() { S s; return s.x * 10 + s.y; }
"
        .to_owned(),
        twin: Twin::Verified,
        swap: &[("changed", "S::x"), ("changed", "S::y")],
    });
}

/// A constructor's initialiser list and its body.
#[test]
fn wp280_control_constructor_initialiser_and_body() {
    check(&Shape {
        name: "k5",
        std: "c++17",
        source: "struct S { int x; S() : x([]{ return @A@; }()) { auto l = []{ return @B@; }; x = x * 10 + l(); } };
int use() { return S().x; }
"
            .to_owned(),
        twin: Twin::Verified,
        swap: &[("changed", "S::S()")],
    });
}

/// A function's noexcept-specifier and its body.
#[test]
fn wp280_control_noexcept_specifier_closure_and_body_closure() {
    check(&Shape {
        name: "k6",
        std: "c++17",
        source: "inline int get() noexcept([]{ return @A@; }() != 0) { auto l = []{ return @B@; }; return l(); }
int use() { return get(); }
"
            .to_owned(),
        twin: Twin::Verified,
        swap: &[("changed", "get()"), ("derived_changed", "get()::<operands>")],
    });
}

/// Two closures of one inline function, each passed to `g`: the
/// specialisations `g<A>` and `g<B>` are units whose keys reach the
/// closures, which verify tells apart by their numbers alone.
#[test]
fn wp280_control_two_body_closures_through_a_function_template() {
    let source = "inline int get() {
    auto a = []{ return @A@; };
    auto b = []{ return @B@; };
    return g(a) * 10 + g(b);
}
int use() { return get(); }
";
    check(&Shape {
        name: "k7",
        std: "c++17",
        source: format!("{G}{source}"),
        twin: Twin::Verified,
        swap: &[("changed", "get()")],
    });
}
