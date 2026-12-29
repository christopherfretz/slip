//! What the front end holds a body for, against what the units hold
//! (`spec/digest.md` §2.2 "Every body is in at least one unit").
//!
//! The left side is the front end's: every declaration of its arena, in
//! arena order, with the statement or expression it holds as a body
//! ([`Part`]). Nothing here asks the walk which declarations it visited.
//! The right side is what the kept streams wrote (`Walk::hold_body`,
//! `Walk::hold_expr`).

use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, Defaulted};
use slip_kiln::kiln::ast::{Ast, DeclId, ExprId};

use crate::walk::{FastMap, Hold, Walk};

/// Which body of its declaration a body is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Part {
    /// A function's body.
    Body,
    /// A constructor's initialiser, written or implicit.
    CtorInit,
    /// A parameter's default argument.
    DefaultArgument,
    /// A default member initialiser.
    MemberInit,
    /// A variable's initialiser.
    VarInit,
    /// An enumerator's value.
    Enumerator,
    /// A lambda's capture initialiser.
    Capture,
}

/// One body the front end holds: its declaration and which body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Body {
    pub decl: DeclId,
    pub part: Part,
}

/// What the units hold of the bodies the front end holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Held {
    /// Bodies no kept stream wrote, but for `unnumbered`: 0, or `<order>`
    /// is indeterminate (`walk::BODY_UNHELD`).
    pub unheld: u64,
    /// Bodies no kept stream wrote inside a local type that has no number:
    /// a lambda in a template's signature, default argument or constraint
    /// (digest §4.3), or in a place Kiln evaluates and keeps the value of
    /// alone, as a constant array bound (§2.3). A unit that names such a
    /// type is indeterminate. In the second kind of place none needs to:
    /// the value is compared, and the body is in no unit.
    pub unnumbered: u64,
    /// Bodies more than one stream wrote.
    pub twice: u64,
}

/// Counts what the units hold (`digest.bodies.*`, `spec/digest.md` §12).
pub(crate) fn count(w: &mut Walk<'_>) -> Held {
    let mut open = Vec::new();
    // Kiln gives an instantiation its pattern's expression where nothing
    // in it depends on the arguments: one expression can be the body of
    // several declarations, each of which writes it.
    let mut holders: FastMap<Hold, u32> = FastMap::default();
    each(w.ast, |b, h| {
        if !w.holds(h) {
            open.push(b.decl);
        }
        if w.held_again.contains_key(&h) {
            *holders.entry(h).or_insert(0) += 1;
        }
    });
    let twice = w.held_again.iter().map(|(h, &again)| {
        let holders = holders.get(h).copied().unwrap_or(1);
        u64::from((again + 1).saturating_sub(holders))
    });
    let mut out = Held { twice: twice.sum(), ..Held::default() };
    for d in open {
        if in_unnumbered(w, d) {
            out.unnumbered += 1;
        } else {
            out.unheld += 1;
        }
    }
    out
}

/// A local type around `d` has no number.
fn in_unnumbered(w: &Walk<'_>, d: DeclId) -> bool {
    let ast = w.ast;
    std::iter::successors(Some(d), |&c| ast.decls.get(c).ctx())
        .take(CONTEXTS)
        .any(|c| crate::local::is_local_type(w, c) && crate::local::numberless(w, c))
}

/// Contexts deeper than this are not climbed: the body counts as unheld.
const CONTEXTS: usize = 4096;

/// Every body the front end holds: its declaration, which body, and what
/// a stream that writes it holds ([`Hold`]). A guide made from a constructor
/// has none: where the constructor has a default argument Kiln gives it an
/// expression without source, which nothing evaluates
/// (`kiln_sema/src/templ/ctad.rs`, `guide_default_placeholder`).
///
/// The variables of a body that the front end writes itself, a defaulted
/// comparison's, are a part of that body and not one more. They can be all
/// there is of it: in an unevaluated operand Kiln builds the body for the
/// exception specification alone and drops it
/// (`kiln_sema/src/class/compare/synth.rs`, `resolve_cmp_exc`).
fn each(ast: &Ast, mut f: impl FnMut(Body, Hold)) {
    for d in ast.decls.ids() {
        let mut expr = |part, x: ExprId| f(Body { decl: d, part }, Hold::Expr(x));
        if let Some(x) = ast.decls.function(d) {
            if let Some(b) = x.body {
                for i in ast.ctor_inits(d) {
                    expr(Part::CtorInit, i.init);
                }
                f(Body { decl: d, part: Part::Body }, Hold::Body(b));
            }
        } else if let Some(x) = ast.decls.param(d).and_then(|p| p.default_arg) {
            if !ast.decls.get(d).ctx().is_some_and(|f| implicit_guide(ast, f)) {
                expr(Part::DefaultArgument, x);
            }
        } else if let Some(x) = ast.decls.field(d).and_then(|p| p.init) {
            expr(Part::MemberInit, x);
        } else if let Some(x) = ast.decls.var(d).and_then(|p| p.init) {
            if !ast.decls.get(d).ctx().is_some_and(|f| synthesised(ast, f)) {
                expr(Part::VarInit, x);
            }
        } else if let Some(x) = ast.decls.enumerator(d).and_then(|p| p.init) {
            expr(Part::Enumerator, x);
        } else if let Some(l) = ast.decls.record(d).and_then(|r| r.lambda)
            && let Some(list) = ast.exprs.lambdas.get(l).inits
        {
            for x in ast.lists.iter::<ExprId>(list) {
                expr(Part::Capture, x);
            }
        }
    }
}

/// The front end writes `f`'s body itself: `f` is defaulted.
fn synthesised(ast: &Ast, f: DeclId) -> bool {
    ast.decls.function(f).is_some_and(|f| f.spec.defaulted() != Defaulted::No)
}

/// `f` is a deduction guide the front end made from a constructor.
fn implicit_guide(ast: &Ast, f: DeclId) -> bool {
    let n = ast.decls.get(f);
    n.kind() == DeclKind::CXXDeductionGuide && n.has(DeclFlags::IMPLICIT)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeSet;

    use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, Defaulted};

    use super::{Body, Held, Part, count, each};
    use crate::walk::{BODY_UNHELD, Walk};
    use crate::{Input, Output};
    use slip_model::keys::RuleTable;

    /// Every place a body can be in, C++17.
    const KINDS: &str = include_str!("../tests/bodies/kinds.cpp");
    /// Defaulted comparisons, deduction guides, constraints, C++20.
    const COMPARISONS: &str = include_str!("../tests/bodies/comparisons.cpp");

    /// What `f` reads from `src` before the walk writes anything, and the
    /// digest of `src`.
    pub(crate) fn read<R>(
        src: &str,
        std: &str,
        f: impl FnOnce(&mut Walk<'_>) -> R + Send,
    ) -> (R, Output)
    where
        R: Send,
    {
        let snippet = slip_kiln::snippet::Snippet {
            files: &[("main.cpp", src)],
            main: "main.cpp",
            include: &[""],
            std,
        };
        let extra = slip_kiln::snippet::Extra::default();
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let paths: Vec<Vec<u8>> =
                p.sm.file_ids()
                    .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                    .collect();
            let (ast, sm) = (p.ast, p.sm);
            std::thread::scope(|s| {
                std::thread::Builder::new()
                    .stack_size(crate::STACK_SIZE)
                    .spawn_scoped(s, || {
                        let path = |f: slip_kiln::kiln::source::FileId| {
                            paths.get(f.index()).cloned().unwrap_or_default()
                        };
                        let input = Input { ast, sm, subject_path: &path, inclusions: None };
                        let rules = RuleTable::empty();
                        let r = f(&mut Walk::new(&input, &rules));
                        let options = crate::Options {
                            rules: &rules,
                            read_only: crate::ReadOnly::NO_FILE,
                            existing: &[],
                            existing_local: &[],
                            existing_openings: &[],
                            detail: crate::Detail::All,
                            names: false,
                            rule_use: false,
                            reach_net: false,
                            tokens: &[],
                            owned_lists: false,
                            symbols: None,
                        };
                        (r, crate::digest(&input, &options))
                    })
                    .expect("a thread")
                    .join()
                    .expect("the digest")
            })
        })
        .expect("the program parses")
    }

    fn counter(out: &Output, name: &str) -> u64 {
        out.counters.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no {name}")).value
    }

    fn held(out: &Output) -> Held {
        Held {
            unheld: counter(out, "digest.bodies.unheld"),
            unnumbered: counter(out, "digest.bodies.unnumbered"),
            twice: counter(out, "digest.bodies.twice"),
        }
    }

    /// What kind of body `b` is, in the front end's words.
    fn kind(w: &Walk<'_>, b: Body) -> String {
        let ast = w.ast;
        let n = ast.decls.get(b.decl);
        let mut out = format!("{:?}", b.part);
        let owner = if b.part == Part::DefaultArgument { n.ctx() } else { Some(b.decl) };
        let owner = owner.expect("a parameter is of a function");
        let default = ast.decls.function(owner).map(|f| f.spec.defaulted());
        for (word, on) in [
            ("pattern", n.has(DeclFlags::DEPENDENT_CTX)),
            ("instantiated", crate::templ::made_by_instantiation(w, b.decl)),
            ("implicit", ast.decls.get(owner).has(DeclFlags::IMPLICIT)),
            ("defaulted", default == Some(Defaulted::Explicit)),
            ("guide", ast.decls.get(owner).kind() == DeclKind::CXXDeductionGuide),
            ("local", w.is_local(b.decl)),
            ("member", ast.decls.get(owner).ctx().is_some_and(|c| ast.decls.record(c).is_some())),
        ] {
            if on {
                out.push(' ');
                out.push_str(word);
            }
        }
        out
    }

    fn kinds(w: &mut Walk<'_>) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        each(w.ast, |b, _| {
            out.insert(kind(w, b));
        });
        out
    }

    fn assert_has(kinds: &BTreeSet<String>, want: &[&str]) {
        for k in want {
            assert!(kinds.contains(*k), "no body of kind `{k}` in {kinds:#?}");
        }
    }

    // digest §2.2 "Every body is in at least one unit"; here none is in two.
    #[test]
    fn every_body_is_in_one_unit() {
        let (k, out) = read(KINDS, "c++17", kinds);
        assert_has(
            &k,
            &[
                "Body local member",
                "Body defaulted local member",
                "Body implicit local member",
                "Body instantiated defaulted local member",
                "Body instantiated local member",
                "Body defaulted member",
                "CtorInit defaulted local member",
                "CtorInit implicit local member",
                "CtorInit instantiated defaulted local member",
                "DefaultArgument local",
                "DefaultArgument local member",
                "DefaultArgument instantiated local member",
                "MemberInit local member",
                "MemberInit instantiated local member",
                "VarInit local",
                "VarInit instantiated member",
                "Enumerator local",
                "Capture implicit local",
            ],
        );
        assert_eq!(held(&out), Held::default());
    }

    // The same with comparisons and deduction guides. The closure in the
    // concept has no number, so nothing names its body or its variable: every
    // unit that names the closure is indeterminate (digest §4.3).
    #[test]
    fn every_comparison_and_guide_is_in_one_unit() {
        let (k, out) = read(COMPARISONS, "c++20", kinds);
        assert_has(
            &k,
            &[
                "Body defaulted local member",
                "Body instantiated defaulted local member",
                "Body defaulted member",
            ],
        );
        assert_eq!(held(&out), Held { unheld: 0, unnumbered: 2, twice: 0 });
    }

    // A variable of a dependent class type without an initialiser: Kiln adds
    // a constructor call when it instantiates the definition, which the type
    // and its class decide, so the variable's unit holds it unwritten.
    #[test]
    fn an_initialiser_added_on_use_is_held() {
        const HEAD: &str = "template<class T> struct M { T v; M(T k = 7) : v(k) { } };\n";
        for std in ["c++17", "c++20", "c++23"] {
            for src in [
                "template<class T> M<T> v;\nint g() { return v<int>.v; }",
                "template<class T> struct S { static M<T> v; };\n\
                 template<class T> M<T> S<T>::v;\nint g() { return S<int>::v.v; }",
                "template<class T> struct S { static inline M<T> v; };\n\
                 int g() { return S<int>::v.v; }",
                "template<class T> M<T> v[2];\nint g() { return v<int>[1].v; }",
                "template<class T> thread_local M<T> v;\nint g() { return v<int>.v; }",
                "template<template<class> class C> inline C v;\n\
                 template<class T = int> struct D : M<T> { };\nint g() { return v<D>.v; }",
            ] {
                let ((), out) = read(&format!("{HEAD}{src}"), std, |_| ());
                assert_eq!(held(&out), Held::default(), "{std}: {src}");
            }
        }
    }

    // An initialiser in source of a variable without a pattern, for the
    // declaration is no instantiation and what is around it is one: the
    // variable's `definition` writes it.
    #[test]
    fn an_initialiser_in_source_without_a_pattern_is_held() {
        const HEAD: &str = "template<class T> struct P { template<class U, int n> struct B { }; \
             template<class U> static constexpr int v = 1; };\n\
             template<class T> struct O { template<class U> struct I; \
             template<> struct I<int> { static int s; static constexpr int c = 7; \
             static const int d = 7; }; };\n";
        for std in ["c++17", "c++20", "c++23"] {
            for src in [
                "template<> template<class U> struct P<long>::B<U*, 3> \
                 { static constexpr int w = sizeof(U); };",
                "template<> template<class U> struct P<long>::B<U*, 3> { static inline int w = 7; };",
                "template<> template<class U> struct P<long>::B<U*, 3> { static int w; };\n\
                 template<> template<class U> int P<long>::B<U*, 3>::w = 7;",
                "template<> template<class U> struct P<long>::B<U*, 3> \
                 { struct N { static constexpr int w = sizeof(U); }; };",
                "template<> template<class U> constexpr int P<long>::v<U*> = sizeof(U);",
                "int O<char>::I<int>::s = 7;",
                // The initialiser is in the class: the own unit writes it.
                "int g() { return O<char>::I<int>::c; }\nconstexpr int O<char>::I<int>::c;",
                "const int O<char>::I<int>::d;\nint g() { return O<char>::I<int>::d; }",
            ] {
                let ((), out) = read(&format!("{HEAD}{src}"), std, |_| ());
                assert_eq!(held(&out), Held::default(), "{std}: {src}");
            }
        }
    }

    // In an unevaluated operand Kiln builds the body of a defaulted comparison
    // for its exception specification and drops it; the variables it declared
    // stay in the arena, also when the comparison is defined afterwards.
    #[test]
    fn a_dropped_body_of_a_comparison_leaves_no_body() {
        const HEAD: &str = "namespace std { struct strong_ordering { signed char v; \
             static const strong_ordering less, equal, equivalent, greater; }; \
             constexpr strong_ordering strong_ordering::less{-1}, strong_ordering::equal{0}, \
             strong_ordering::equivalent{0}, strong_ordering::greater{1}; \
             constexpr bool operator<(strong_ordering a, int) { return a.v < 0; } \
             constexpr bool operator!=(strong_ordering a, int) { return a.v != 0; } }\n\
             struct I { int i; auto operator<=>(const I&) const = default; };\n\
             struct A { int i[3]; bool operator==(const A&) const = default; };\n";
        for std in ["c++20", "c++23"] {
            for src in [
                "using R = decltype(I{} <=> I{});",
                "constexpr bool n = noexcept(A{} == A{});",
                "using R = decltype(I{} <=> I{});\nint g() { return I{1} < I{2} ? 7 : 50; }",
                "using R = decltype(A{} == A{});\nint g() { return A{} == A{} ? 7 : 50; }",
                "template<class T> struct T1 { T i; auto operator<=>(const T1&) const = default; };\n\
                 using R = decltype(T1<int>{} <=> T1<int>{});",
                "int g() { struct L { I i, k[2]; bool operator==(const L&) const = default; };\n\
                 return noexcept(L{} == L{}) ? 7 : 50; }",
            ] {
                let ((), out) = read(&format!("{HEAD}{src}"), std, |_| ());
                assert_eq!(held(&out), Held::default(), "{std}: {src}");
            }
        }
    }

    // The guide of a class template in a template: Kiln instantiates it with
    // its placeholder, which is no body.
    #[test]
    fn a_guides_default_argument_is_no_body() {
        for std in ["c++17", "c++20", "c++23"] {
            let src = "template<class T> struct O {\n\
                         template<class U> struct Q { int v; Q(U, int k = T::k) : v(k) { } };\n\
                       };\n\
                       struct V { static constexpr int k = 7; };\n\
                       int g() { O<V>::Q q(1); return q.v; }";
            let ((), out) = read(src, std, |_| ());
            assert_eq!(held(&out), Held::default(), "{std}");
        }
    }

    // A guide in source has its default argument as any function has, and the
    // guide's unit writes it. The only guide without one is a constructor's.
    #[test]
    fn a_default_argument_of_a_guide_in_source_is_a_body() {
        const HEAD: &str = "struct M { int v; M() : v(7) { } };\n\
             template<class T> struct G { T t; G(T a, int = 0) : t(a) { } };\n";
        for std in ["c++17", "c++20", "c++23"] {
            for (guide, want) in [
                (
                    "template<class T> G(T, int = M().v) -> G<T>;\n\
                     int g() { G x(1, 2); return x.t; }",
                    &["DefaultArgument pattern guide local"][..],
                ),
                (
                    "template<class T> G(T, int = M().v) -> G<T>;\n\
                     int g() { G x(1); return x.t; }",
                    &["DefaultArgument pattern guide local"],
                ),
                (
                    "G(char, int = M().v) -> G<long>;\nint g() { G x('a', 2); return x.t; }",
                    &["DefaultArgument guide local"],
                ),
                (
                    "template<class U> struct O { template<class T> struct I { T t; I(T, int); }; \
                     template<class T> I(T, int = M().v + sizeof(U)) -> I<T>; };\n\
                     int g() { O<int>::I x(1, 2); return x.t; }",
                    &["DefaultArgument pattern guide local member"],
                ),
            ] {
                let (k, out) = read(&format!("{HEAD}{guide}"), std, kinds);
                let of_guides = k.iter().filter(|k| k.contains("guide")).collect::<Vec<_>>();
                assert_eq!(of_guides, want, "{std}: {guide}");
                assert_eq!(held(&out), Held::default(), "{std}: {guide}");
            }
        }
    }

    // A lambda in a constant array bound: Kiln holds its body and the array
    // type its value, so the body is in no unit and has its own count
    // (digest §2.2). Each program has one such lambda, but the last, whose
    // pattern and instantiation have one each.
    #[test]
    fn a_body_in_a_constant_bound_is_counted_apart() {
        for std in ["c++17", "c++20", "c++23"] {
            for (src, unnumbered) in [
                ("char b[([] { return 7; }())];", 1),
                ("extern char b[([] { return 7; }())];", 1),
                ("struct S { char b[([] { return 7; }())]; };", 1),
                ("struct S { static char b[([] { return 7; }())]; };", 1),
                ("using A = char[([] { return 7; }())];", 1),
                ("int g() { char b[([] { return 7; }())]; return sizeof(b); }", 1),
                ("int g(char (&b)[([] { return 7; }())]) { return sizeof(b); }", 1),
                (
                    "template<class T> int h() { T b[([] { return 7; }())]; return sizeof(b); }\n\
                     int g() { return h<char>(); }",
                    2,
                ),
            ] {
                let ((), out) = read(src, std, |_| ());
                assert_eq!(held(&out), Held { unnumbered, ..Held::default() }, "{std}: {src}");
            }
        }
    }

    // An argument list a unit writes in full, in a pattern too.
    #[test]
    fn a_lambda_in_an_argument_list_is_in_one_unit() {
        const HEAD: &str = "\
template<auto F> int call() { return F(0); }
template<class T, auto F> concept C = F(0) == 7;
";
        for std in ["c++20", "c++23"] {
            for body in [
                "return call<[](int) { return 7; }>();",
                "return C<int, [](int) { return 7; }>;",
                "return C<T, [](int) { return 7; }>;",
                "return C<T, [](int) { struct Q { int v = 7; Q() = default; \
                 constexpr int f(int d = 3) const { return v; } }; return Q().f(); }>;",
            ] {
                let src = format!(
                    "{HEAD}template<class T> int h() {{ {body} }}\nint g() {{ return h<int>(); }}"
                );
                let ((), out) = read(&src, std, |_| ());
                assert_eq!(held(&out), Held::default(), "{std}: {body}");
            }
        }
    }

    // The left side is the front end's: with no unit written, every body
    // is unheld, whatever the walk visited.
    #[test]
    fn the_count_starts_from_the_front_end() {
        let ((all, none), _) = read(KINDS, "c++17", |w| {
            let mut all = 0;
            each(w.ast, |_, _| all += 1);
            (all, count(w))
        });
        assert!(all > 200, "{all}");
        assert_eq!(none, Held { unheld: all, unnumbered: 0, twice: 0 });
    }

    // A GNU statement expression in an array bound or a `decltype`: what
    // its declarations hold is in no unit, or in an operand unit alone, which
    // is no holder. The image is refused whatever it says.
    #[test]
    fn a_body_in_no_unit_makes_the_order_indeterminate() {
        for std in ["c++17", "c++20", "c++23"] {
            for (src, unheld) in [
                ("int g() { char a[({ struct L { int v = 7; }; 7; })]; return sizeof(a); }", 1),
                ("int g() { decltype(({ struct L { int v = 7; }; 7; })) a = 7; return a; }", 1),
                ("int g() { decltype(({ int k = 7; k; })) a = 7; return a; }", 1),
                ("int g() { char a[7]; return sizeof(a); }", 0),
            ] {
                let ((), out) = read(src, std, |_| ());
                assert_eq!(held(&out), Held { unheld, ..Held::default() }, "{std}: {src}");
                let caused = out.causes.iter().filter(|(_, c)| *c == BODY_UNHELD).count();
                assert_eq!(caused as u64, unheld, "{std}: {src}: {:?}", out.causes);
            }
        }
    }

    // A file-scope compound literal is the initialiser of a variable the
    // front end adds, which no unit is.
    #[test]
    fn a_compound_literal_is_in_one_unit() {
        for std in ["c++17", "c++20", "c++23"] {
            for src in [
                "struct A { int v; };\nA a = (A){7};",
                "struct A { int v; };\nconst A &a = (A){[] { return 7; }()};",
                "const int (&a)[1] = (int[]){7};",
                "struct A { int v; };\nint g() { return ((A){7}).v; }",
            ] {
                let ((), out) = read(src, std, |_| ());
                assert_eq!(held(&out), Held::default(), "{std}: {src}");
            }
        }
    }

    /// Asserts `digest.bodies.twice` of each program of `rows`, and that each body has a unit.
    fn pin_twice(head: &str, rows: &[(u64, &str)], stds: &[&str]) {
        for std in stds {
            for (twice, src) in rows {
                let ((), out) = read(&format!("{head}{src}"), std, |_| ());
                let got = held(&out);
                assert_eq!((got.unheld, got.twice), (0, *twice), "{std}: {src}");
            }
        }
    }

    // digest §2.2: the four shapes whose bodies are written more than once,
    // each with its nearest neighbours, which are written once. Not a wish: a
    // number here may go down with the cause, and must not go up unseen.
    #[test]
    fn twice_in_an_expansion_statement_that_is_instantiated() {
        pin_twice(
            "",
            &[
                (
                    1,
                    "template<class T> int f() { int s = 0; template for (T x : {3, 4}) s += x; \
                     return s; }\nint g() { return f<int>(); }",
                ),
                (
                    1,
                    "template<class T> struct S { int f() { int s = 0; \
                     template for (T x : {3, 4}) s += x; return s; } };\n\
                     int g() { return S<int>().f(); }",
                ),
                (
                    1,
                    "int g() { return [](auto v) { int s = 0; \
                     template for (auto x : {3, 4}) s += x; return s; }(1); }",
                ),
                (
                    2,
                    "template<class T> int f() { int s = 0; template for (T x : {3, 4}) \
                     { int y = 7; s += y; } return s; }\nint g() { return f<int>(); }",
                ),
                (
                    2,
                    "template<class T> int f() { int s = 0; template for (T x : {3, 4}) \
                     s += [] { return 7; }(); return s; }\nint g() { return f<int>(); }",
                ),
                (
                    2,
                    "template<class T> int f() { int s = 0; template for (T x : {3, 4}) \
                     { struct L { int m() { return 7; } }; s += L().m(); } return s; }\n\
                     int g() { return f<int>(); }",
                ),
                // A statement in another one, in no template: its own variable.
                (
                    2,
                    "void g(int); void f() { template for (auto e : {1, 2}) { \
                     template for (auto k : {3, 4}) { int y = 7; g(e + k + y); } } }",
                ),
                (
                    2,
                    "struct P { int a, b; }; void g(int); void f() { P p{1, 2}; \
                     template for (auto e : p) { template for (auto k : p) g(e + k); } }",
                ),
                (
                    6,
                    "void g(int); void f() { template for (auto e : {1, 2}) { \
                     template for (auto k : {3, 4}) { template for (auto l : {5, 6}) g(l); } } }",
                ),
                // Not instantiated; not in a template; one after the other; a loop.
                (
                    0,
                    "template<class T> int f() { int s = 0; template for (T x : {3, 4}) s += x; \
                     return s; }",
                ),
                (
                    0,
                    "int g() { int s = 0; template for (int x : {3, 4}) { int y = x; \
                     s += [&] { return y; }(); } return s; }",
                ),
                (
                    0,
                    "void g(int); void f() { template for (auto e : {1, 2}) g(e); \
                     template for (auto k : {1, 2}) g(k); }",
                ),
                (
                    0,
                    "template<class T> int f() { int s = 0; T q[1]; for (T x : q) { \
                     struct L { int m() { return 7; } }; s += L().m(); } return s; }\n\
                     int g() { return f<int>(); }",
                ),
            ],
            &["c++17", "c++20", "c++23", "c++26"],
        );
    }

    #[test]
    fn twice_in_a_constraint_of_a_class_template() {
        pin_twice(
            "",
            &[
                (
                    1,
                    "template<class T> struct S { template<class U> requires ([] { return true; }()) \
                     friend int f(U) { return 7; } };\nint g() { return sizeof(S<int>); }",
                ),
                (
                    1,
                    "template<class T> struct S { template<class U> requires ([] { return true; }()) \
                     int f(U) { return 7; } };\nint g() { return S<int>().f(1); }",
                ),
                (
                    1,
                    "template<class T> struct S { template<class U> int f(U) \
                     requires ([] { return true; }()) { return 7; } };\n\
                     int g() { return S<int>().f(1); }",
                ),
                (
                    1,
                    "template<class T> struct S { int f() requires ([] { return true; }()) \
                     { return 7; } };\nint g() { return S<int>().f(); }",
                ),
                // Not instantiated; no class; a friend's trailing constraint.
                (
                    0,
                    "template<class T> struct S { template<class U> requires ([] { return true; }()) \
                     friend int f(U, S) { return 7; } };",
                ),
                (
                    0,
                    "template<class U> requires ([] { return true; }()) int f(U) { return 7; }\n\
                     int g() { return f(1); }",
                ),
                (
                    0,
                    "template<class T> struct S { friend int f(S) requires ([] { return true; }()) \
                     { return 7; } };\nint g() { return f(S<int>()); }",
                ),
            ],
            &["c++20", "c++23", "c++26"],
        );
    }

    #[test]
    fn twice_in_an_initialiser_of_a_local_class() {
        pin_twice(
            "",
            &[
                (1, "int g() { struct L { int x = [] { return 7; }(); }; return L().x; }"),
                (
                    1,
                    "int g() { struct L { int m(int a = [] { return 7; }()) { return a; } }; \
                     return L().m(); }",
                ),
                (
                    2,
                    "int g() { struct L { int k = 7; int x = [this] { return k; }(); }; \
                     return L().x; }",
                ),
                (
                    2,
                    "int g() { struct L { int x = [] { int t = 7; return t; }(); }; return L().x; }",
                ),
                (
                    2,
                    "template<class T> int f() { struct L { int x = [] { return 7; }(); }; \
                     return L().x; }\nint g() { return f<int>(); }",
                ),
                // No lambda; a member's body; no local class.
                (0, "int f();\nint g() { struct L { int x = f(); }; return L().x; }"),
                (
                    0,
                    "int g() { struct L { int m() { return [] { return 7; }(); } }; return L().m(); }",
                ),
                (0, "struct L { int x = [] { return 7; }(); };\nint g() { return L().x; }"),
            ],
            &["c++17", "c++20", "c++23", "c++26"],
        );
    }

    #[test]
    fn twice_in_a_binding_of_a_tuple_like_object() {
        const HEAD: &str = "namespace std { template<class> struct tuple_size; \
             template<decltype(sizeof 0), class> struct tuple_element; }\n\
             struct Q { };\nstruct A { int x, y; };\n\
             template<> struct std::tuple_size<Q> { static constexpr int value = 2; };\n\
             template<decltype(sizeof 0) I> struct std::tuple_element<I, Q> \
             { using type = const int; };\n\
             template<decltype(sizeof 0) I> constexpr int get(Q) { return int(I) + 7; }\n";
        pin_twice(
            HEAD,
            &[
                (2, "auto [a, b] = Q();\nint g() { return a; }"),
                // In a function; not tuple-like.
                (0, "int g() { auto [a, b] = Q(); return a; }"),
                (0, "int g() { static auto [a, b] = Q(); return a; }"),
                (0, "auto [a, b] = A{7, 8};\nint g() { return a; }"),
            ],
            &["c++17", "c++20", "c++23", "c++26"],
        );
    }

    // A body two streams wrote is one too many; an expression that is the
    // body of two declarations is written by both.
    #[test]
    fn a_body_written_again_counts() {
        let src = "int f() { return 1; }\n\
                   template<class T> struct S { int n = 3; };\n\
                   int g() { return S<int>{}.n + S<long>{}.n; }\n";
        let ((plain, again), out) = read(src, "c++20", |w| {
            let mut hold = Vec::new();
            each(w.ast, |_, h| hold.push(h));
            for &h in &hold {
                w.hold(h);
            }
            let plain = count(w);
            w.hold(hold[0]);
            (plain, count(w))
        });
        assert_eq!(plain, Held::default());
        assert_eq!(again, Held { twice: 1, ..Held::default() });
        assert_eq!(held(&out), Held::default());
    }
}
