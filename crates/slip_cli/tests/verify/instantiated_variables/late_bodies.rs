//! A need inside the body of an instantiated function. g++ makes the body
//! at the end of the unit, and with it what only the body needs, unless the
//! function's value or type is needed at once. A need in a variable's
//! initialiser is taken where the variable is needed. Two images can so
//! have one gap and one list of definitions, and g++ another order.

use super::{E, E_MOVED, HIT, NEXT, Program, program, refused, u64_at, verify};

/// `y` needs `X<int>::m` through one of these. `X<int>::m` is initialised
/// before `a` if `at_once`, and else after `c`.
const FORMS: [(&str, bool, &str); 20] = [
    ("direct", true, "return X<int>::m;"),
    ("variable", true, "return *vt<int>;"),
    ("variable-by-constexpr", true, "return *vc<int>;"),
    ("variable-by-lambda", true, "return *vl<int>();"),
    ("constant", true, "constexpr const int* p = cf<int>(); return *p;"),
    ("deduced-type", true, "return af<int>();"),
    ("member-initialiser", true, "return M<int>{}.v;"),
    ("generic-lambda", true, "auto l = [](auto z) { return X<decltype(z)>::m; }; return l(1);"),
    ("function", false, "return g<int>();"),
    ("not-dependent", false, "return tn<long>();"),
    ("member", false, "return M<int>::s();"),
    ("constructor", false, "return D<int>{}.k;"),
    ("virtual", false, "V<int> v; return v.f();"),
    ("virtual-destructor", false, "VD<int> v; return 0;"),
    ("constexpr", false, "return *cf<int>();"),
    ("constexpr-pointer", false, "const int* (*f)() = &cf<int>; return *f();"),
    ("variable-by-function", false, "return *vp<int>;"),
    ("variable-of-function", false, "return *vfp<int>();"),
    ("function-variable", false, "return gv<int>();"),
    ("function-constexpr", false, "return gc<int>();"),
];

const TEMPLATES: &str = "\
template <class T> struct X { static const int m; };\n\
template <class T> const int X<T>::m = next();\n\
template <class T> int g() { return X<T>::m; }\n\
template <class T> auto af() { return X<T>::m; }\n\
template <class T> const int* pf() { return &X<T>::m; }\n\
template <class T> constexpr const int* cf() { return &X<T>::m; }\n\
template <class T> inline const int* vt = &X<T>::m;\n\
template <class T> inline const int* vc = cf<T>();\n\
template <class T> inline const int* vp = pf<T>();\n\
template <class T> inline const int* (*vfp)() = &pf<T>;\n\
template <class T> inline const int* (*vl)() = +[]() -> const int* { return &X<T>::m; };\n\
template <class T> int gv() { return *vt<T>; }\n\
template <class T> int gc() { return *cf<T>(); }\n\
template <class T> struct M { static int s() { return X<T>::m; } int v = X<T>::m; };\n\
template <class T> struct D { int k; D() : k(X<T>::m) {} };\n\
template <class T> struct V { virtual int f() { return X<T>::m; } };\n\
template <class T> struct VD { virtual ~VD() { n += 0 * X<T>::m; } };\n";

/// Only where it is used: clang takes the need in it without a use too.
const TN: &str = "template <class T> int tn() { return X<int>::m; }\n";

const DROPPED: &str = "int x = hit(legacy::E{});\n";
const MAIN: &str = "int main() { return a * 16 + c * 4 + X<int>::m; }\n";

/// The dependency, with a candidate that is dropped after `condition`.
fn dep(tn: &str, condition: &str) -> String {
    format!(
        "{NEXT}{HIT}{TEMPLATES}{tn}namespace legacy {{}}\nnamespace acme {{\n\
         template <class T> typename eif<({condition}), int>::type hit(T) {{ return 1; }}\n}}\n"
    )
}

fn through(form: &str) -> &'static str {
    FORMS.iter().find(|f| f.0 == form).unwrap_or_else(|| panic!("{form}")).2
}

/// clang has one order for every program here; g++'s is `gcc`.
fn one(name: String, condition: &str, pre: &str, post: Option<&str>, gcc: (u8, u8)) -> Program {
    let (pre, post) = (format!("{E}{pre}"), post.map(|p| format!("{E_MOVED}{p}")));
    let tn = if pre.contains("tn<") { TN } else { "" };
    program(&name, &dep(tn, condition), &pre, post.as_deref(), (45, 45), gcc)
}

/// `y`, which queues what the form needs, stays before `a`. The direct need
/// moves over `c`, or a dropped candidate adds one between `a` and `c`.
fn roots(form: &str, moved: (u8, u8), added: (u8, u8)) -> [Program; 2] {
    let y = format!("inline int y() {{ {} }}\nint a = next();\n", through(form));
    let (c, w) = ("int c = next();\n", "inline int w() { return X<int>::m; }\n");
    [
        one(
            format!("root-{form}-moved"),
            "sizeof(T) > 99",
            &format!("{y}{w}{c}{MAIN}"),
            Some(&format!("{y}{c}{w}{MAIN}")),
            moved,
        ),
        one(
            format!("root-{form}-added"),
            "&X<typename I<T>::type>::m == nullptr",
            &format!("{y}{DROPPED}{c}{MAIN}"),
            None,
            added,
        ),
    ]
}

pub(super) fn wrong() -> Vec<Program> {
    let variable = "&vt<typename I<T>::type> == nullptr";
    let mut all = Vec::new();
    // A dropped candidate in the gap of `y` has a need that is taken at
    // once, by the shortest way that leaves the entry as it is.
    for (form, condition) in [
        ("function", variable),
        ("not-dependent", variable),
        ("member", variable),
        ("constructor", variable),
        ("virtual", variable),
        ("virtual-destructor", variable),
        ("variable-by-function", variable),
        ("variable-of-function", variable),
        ("function-variable", variable),
        ("function-constexpr", variable),
        ("constexpr", "&X<typename I<T>::type>::m == nullptr"),
        ("constexpr", "cf<typename I<T>::type>() == nullptr"),
        ("constexpr-pointer", "&X<typename I<T>::type>::m == nullptr"),
    ] {
        let y = through(form);
        all.push(one(
            format!(
                "gap-{form}-{}",
                if condition.starts_with("cf") { "constant" } else { "named" }
            ),
            condition,
            &format!("{DROPPED}inline int y() {{ {y} }}\nint a = next();\nint c = next();\n{MAIN}"),
            None,
            (27, 45),
        ));
    }
    for form in ["function", "member", "variable-by-function"] {
        all.extend(roots(form, (30, 27), (27, 30)));
    }
    all
}

pub(super) fn right() -> Vec<Program> {
    let mut all: Vec<Program> = FORMS
        .iter()
        .map(|&(form, at_once, y)| {
            let gcc = if at_once { 45 } else { 27 };
            one(
                format!("place-{form}"),
                "sizeof(T) > 99",
                &format!("inline int y() {{ {y} }}\nint a = next();\nint c = next();\n{MAIN}"),
                None,
                (gcc, gcc),
            )
        })
        .collect();
    all.extend(roots("variable", (45, 45), (45, 45)));
    all
}

#[test]
#[ignore = "WP-631: waits for the front end's record of whether a need is inside the body of an \
            instantiated function"]
fn a_need_in_a_body_that_waits_is_not_one_at_once() {
    refused("effects-late", &wrong(), "side_effect_");
}

/// Right, and accepted without the record: nothing changes but
/// the moved namespace, or a need that a variable's initialiser had first.
#[test]
fn a_need_in_a_body_that_stays_is_accepted() {
    for (i, programs) in right().chunks(20).enumerate() {
        let (report, n) = verify(&format!("effects-late-right-{i}"), programs);
        let accepted = u64_at(&report, "observers.verified")
            + u64_at(&report, "observers.verified_by_outcome");
        assert_eq!(accepted, n, "{:#?}", super::found(&report));
    }
}
