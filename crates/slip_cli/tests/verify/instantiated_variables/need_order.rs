//! Two variables that are first needed in one gap, and a second need that
//! is not the first. clang initialises instantiated variables in the order
//! it makes the definitions, g++ in the order of the needs, and needs inside
//! a function body that waits for the end of the unit in the order in which
//! the bodies are queued. So the order of the definitions and the places
//! can be equal in both images although g++ has another order.
//!
//! With two variables the exit is 6 if `int` is before `long`, else 9.

use super::{E, E_MOVED, HIT, NEXT, Program, program, refused, u64_at, verify};

const TEMPLATES: &str = "\
template <class T> struct X { static const int m; };\n\
template <class T> const int X<T>::m = next();\n\
template <class T> struct Y { static int m; };\n\
template <class T> int Y<T>::m = next();\n\
template <class T> inline const int* vt = &X<T>::m;\n\
template <class T> int g() { return X<T>::m; }\n\
template <class T> int g2() { return g<T>(); }\n\
template <class T> int h() { return Y<T>::m; }\n\
template <class T> int h2() { return h<T>(); }\n\
template <class T> constexpr int* addr() { return &Y<T>::m; }\n\
template <class T> int hc() { return *addr<T>(); }\n\
template <class T> int* p() { return &Y<T>::m; }\n\
template <class T> inline int* vp = p<T>();\n\
template <class T> int hp() { return *vp<T>; }\n";

/// A program with a candidate in the dependency that is dropped after
/// `condition`; `legacy` is renamed if there is no `post`.
fn one(
    name: &str,
    condition: &str,
    pre: &str,
    post: Option<&str>,
    clang: (u8, u8),
    gcc: (u8, u8),
) -> Program {
    let dep = format!(
        "{NEXT}{HIT}{TEMPLATES}namespace legacy {{}}\nnamespace acme {{\n\
         template <class T> typename eif<({condition}), int>::type hit(T) {{ return 1; }}\n}}\n"
    );
    let post = post.map(|p| format!("{E_MOVED}{p}"));
    program(name, &dep, &format!("{E}{pre}"), post.as_deref(), clang, gcc)
}

const NOTHING: &str = "sizeof(T) > 99";

fn main_of(int: &str, long: &str) -> String {
    format!("int main() {{ int i = {int}, l = {long}; return i * 4 + l; }}\n")
}

/// `X<int>::m`, a constant integer, is made at once where it is named, and
/// `Y<long>::m` at the end of the unit, or `vt<int>` and what it needs.
fn exchanged() -> Vec<Program> {
    let main = main_of("X<int>::m", "Y<long>::m");
    let long = "inline int yl() { return Y<long>::m; }\n";
    let int = "inline int yi() { return X<int>::m; }\n";
    let check = "static_assert(&X<int>::m != nullptr);\n";
    let through = "inline int v() { return *vt<int>; }\n";
    [
        ("exchanged-made-at-once", int, ""),
        ("exchanged-made-at-once-by-check", check, int),
        ("exchanged-through-variable", through, ""),
    ]
    .map(|(name, first, after)| {
        let pre = format!("{long}{first}{after}{main}");
        let post = format!("{first}{long}{after}{main}");
        one(name, NOTHING, &pre, Some(&post), (6, 6), (9, 6))
    })
    .into()
}

/// Both are needed in bodies that wait, `int` through two of them. The
/// dropped candidate names the inner one, which is so queued first.
fn queued() -> Vec<Program> {
    [("queued-made-at-once", "g"), ("queued", "h")]
        .map(|(name, f)| {
            let main = main_of(&format!("{f}<int>()"), &format!("{f}<long>()"));
            let pre = format!(
                "int x = hit(legacy::E{{}});\ninline int yi() {{ return {f}2<int>(); }}\n\
                 inline int yl() {{ return {f}<long>(); }}\n{main}"
            );
            let condition = format!("&{f}<typename I<T>::type> == nullptr");
            one(name, &condition, &pre, None, (9, 9), (9, 6))
        })
        .into()
}

/// `int` is needed through a body that calls a constexpr function, or that
/// uses a variable whose initialiser calls a function. g++ needs one round
/// of the queue more for it than clang, and the definitions are listed in
/// one order in both images. In the last program no need of a variable
/// differs, only what queued the body that has it.
fn one_round_more() -> Vec<Program> {
    let main = main_of("h<int>()", "h<long>()");
    let long = "inline int yl() { return h<long>(); }\n";
    let through = |f: &str| format!("inline int yi() {{ return {f}<int>(); }}\n");
    let direct = "inline int w() { return h<int>(); }\n";
    let moved = |name, f: &str| {
        let pre = format!("{}{long}{direct}{main}", through(f));
        let post = format!("{}{direct}{long}{main}", through(f));
        one(name, NOTHING, &pre, Some(&post), (6, 6), (9, 6))
    };
    let named = "&p<typename I<T>::type> == nullptr";
    let pre = format!("{}int x = hit(legacy::E{{}});\n{long}{main}", through("hp"));
    vec![
        moved("round-by-constexpr", "hc"),
        moved("round-by-variable", "hp"),
        one("round-by-variable-queued-by-another", named, &pre, None, (6, 6), (9, 6)),
    ]
}

const TN: &str = "template <class T> int tn() { return X<int>::m; }\n";
const XL: &str = "inline int yl() { return X<long>::m; }\n";
const XI: &str = "inline int yi() { return X<int>::m; }\n";

/// The body of a template that nothing instantiates names a variable that
/// no argument decides. clang makes a constant integer there, g++ does not.
fn not_instantiated() -> Vec<Program> {
    let main = main_of("X<int>::m", "X<long>::m");
    let one = |name, pre: [&str; 3], post: [&str; 3], clang, gcc| {
        let text = |parts: [&str; 3]| format!("{}{main}", parts.concat());
        one(name, NOTHING, &text(pre), Some(&text(post)), clang, gcc)
    };
    vec![
        one("not-instantiated-moved", [TN, XL, XI], [XL, TN, XI], (6, 9), (9, 9)),
        one("not-instantiated-then-exchanged", [TN, XL, XI], [TN, XI, XL], (6, 6), (9, 6)),
    ]
}

/// The first need is in a body that waits. The second, in the body of a
/// generic lambda, is taken at once and moves over `c`. The exit is 30 if
/// `X<int>::m` is between `a` and `c`, and 27 if it is after both.
fn second() -> Program {
    let (a, c) = ("int a = next();\n", "int c = next();\n");
    let y = "inline int y() { return g<int>(); }\n";
    let w = "inline int w() {\n    auto l = [](auto z) { return X<decltype(z)>::m; };\n    \
             return l(1);\n}\n";
    let main = "int main() { return a * 16 + c * 4 + g<int>(); }\n";
    let (pre, post) = (format!("{y}{a}{w}{c}{main}"), format!("{y}{a}{c}{w}{main}"));
    one("second-need-moved", NOTHING, &pre, Some(&post), (45, 45), (30, 27))
}

pub(super) fn wrong() -> Vec<Program> {
    let mut all = exchanged();
    all.extend(queued());
    all.extend(one_round_more());
    all.extend(not_instantiated());
    all.push(second());
    all
}

/// `Y<int>::m` is no constant integer: clang does not make it either for a
/// template that nothing instantiates.
pub(super) fn right() -> Vec<Program> {
    let plain = |s: &str| s.replace("X<", "Y<");
    let (tn, xl, xi) = (plain(TN), plain(XL), plain(XI));
    let main = main_of("Y<int>::m", "Y<long>::m");
    let (pre, post) = (format!("{tn}{xl}{xi}{main}"), format!("{xl}{tn}{xi}{main}"));
    vec![one("not-instantiated-plain", NOTHING, &pre, Some(&post), (9, 9), (9, 9))]
}

#[test]
#[ignore = "WP-631: waits for the front end's record of the order of the needs, and of the kind of \
            each"]
fn an_order_that_only_the_needs_show() {
    refused("effects-order", &wrong(), "side_effect_");
}

#[test]
fn a_need_that_no_compiler_takes_is_accepted() {
    let (report, n) = verify("effects-order-right", &right());
    assert_eq!(u64_at(&report, "observers.verified"), n, "{:#?}", super::found(&report));
}
