//! Review probes for WP-354 (`Ref::outer` in a key): two different local
//! objects must never be keyed equal, and the same one must always be.

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::decl::DeclKind;

use crate::Cause;
use crate::decl_func::tests::{named, with_walk};
use crate::stream::Stream;
use crate::walk::Walk;

/// What a key writes for `d`: the bytes and the cause.
fn in_key(w: &mut Walk<'_>, d: DeclId) -> (Vec<u8>, Option<Cause>) {
    w.in_key += 1;
    let mut s = Stream::new();
    w.write_ref(&mut s, d);
    w.in_key -= 1;
    (s.as_bytes().to_vec(), s.cause())
}

fn label(w: &Walk<'_>, d: DeclId) -> String {
    let ast = w.ast;
    let n = ast.decls.get(d);
    let name = n.name().as_ident().map_or("-", |s| ast.symbols().as_str(s));
    let ctx = n.ctx().map(|c| format!("{:?}", ast.decls.get(c).kind()));
    format!("{:?} {name} #{d:?} ctx {ctx:?} index {:?}", n.kind(), ast.local_index(d))
}

/// Every keyed (cause-free) local among `ds` has bytes of its own; returns
/// how many were keyed.
fn all_distinct(w: &mut Walk<'_>, ds: &[DeclId]) -> usize {
    let mut seen: Vec<(Vec<u8>, String)> = Vec::new();
    for &d in ds {
        let (bytes, cause) = in_key(w, d);
        eprintln!("{}: cause {cause:?}", label(w, d));
        if cause.is_some() {
            continue;
        }
        let clash = seen.iter().find(|(b, _)| *b == bytes).map(|(_, n)| n.clone());
        assert!(clash.is_none(), "{} keyed equal to {clash:?}", label(w, d));
        // The same local asked twice: the same bytes.
        assert_eq!(in_key(w, d).0, bytes, "{}", label(w, d));
        seen.push((bytes, label(w, d)));
    }
    seen.len()
}

// A parameter of a function type inside a parameter has the index of its
// own prototype; it must not be keyed as the outer function's parameter.
#[test]
fn zz_wp354_nested_prototype_param_is_not_the_outer_param() {
    with_walk("void f(int a, void (*g)(int q)) { (void)a; (void)g; }\n", |w| {
        let a = named(w, "a", DeclKind::ParmVar)[0];
        let q = named(w, "q", DeclKind::ParmVar)[0];
        let (ka, ca) = in_key(w, a);
        let (kq, cq) = in_key(w, q);
        eprintln!("{} {ca:?} / {} {cq:?}", label(w, a), label(w, q));
        assert!(cq.is_some() || ka != kq, "q keyed as a");
    });
}

// The variables of a generic lambda's pattern and its two specialisations.
#[test]
fn zz_wp354_generic_lambda_specialisations() {
    let src = "int f() { auto L = [](auto u) { int a = 0; return a + int(u); };\n\
               return L(1) + L(2L); }\n";
    with_walk(src, |w| {
        let mut ds = named(w, "a", DeclKind::Var);
        assert!(ds.len() >= 3, "pattern and two specialisations: {ds:?}");
        ds.extend(named(w, "L", DeclKind::Var));
        ds.extend(named(w, "u", DeclKind::ParmVar));
        assert!(all_distinct(w, &ds) >= 4);
    });
}

// Two lambdas of one function, each with its own local at index 0.
#[test]
fn zz_wp354_two_lambdas_one_function() {
    let src = "int f() { auto p = [] { int a = 0; return a; };\n\
               auto q = [] { int a = 0; return a; }; return p() + q(); }\n";
    with_walk(src, |w| {
        let mut ds = named(w, "a", DeclKind::Var);
        assert_eq!(ds.len(), 2);
        ds.extend(named(w, "p", DeclKind::Var));
        assert_eq!(all_distinct(w, &ds), 3);
    });
}

// The same local class member in two functions.
#[test]
fn zz_wp354_local_class_methods_of_two_functions() {
    let src = "int f() { struct L { int g() { int a = 0; return a; } }; return L().g(); }\n\
               int h() { struct L { int g() { int a = 0; return a; } }; return L().g(); }\n";
    with_walk(src, |w| {
        let ds = named(w, "a", DeclKind::Var);
        assert_eq!(ds.len(), 2);
        assert_eq!(all_distinct(w, &ds), 2);
    });
}

// A member function of a class template: the pattern's and two
// specialisations' local.
#[test]
fn zz_wp354_class_template_member_specialisations() {
    let src = "template <class T> struct S { int g() { int a = 0; return a; } };\n\
               int u = S<int>().g() + S<long>().g();\n";
    with_walk(src, |w| {
        let ds = named(w, "a", DeclKind::Var);
        assert_eq!(ds.len(), 3, "{ds:?}");
        assert_eq!(all_distinct(w, &ds), 3);
    });
}

// A primary template's local, an explicit specialisation's and an implicit
// one's.
#[test]
fn zz_wp354_explicit_specialisation() {
    let src = "template <class T> int m() { int z = 0; return z; }\n\
               template <> int m<int>() { int z = 1; return z; }\n\
               int u = m<int>() + m<long>();\n";
    with_walk(src, |w| {
        let ds = named(w, "z", DeclKind::Var);
        assert_eq!(ds.len(), 3, "{ds:?}");
        assert_eq!(all_distinct(w, &ds), 3);
    });
}

// A lambda's parameter and the enclosing function's, both index 0.
#[test]
fn zz_wp354_lambda_param_and_outer_param() {
    with_walk("int f(int p) { return [](int q) { return q; }(p); }\n", |w| {
        let ds = [named(w, "p", DeclKind::ParmVar)[0], named(w, "q", DeclKind::ParmVar)[0]];
        assert_eq!(all_distinct(w, &ds), 2);
    });
}

// Sibling blocks, two decompositions, a decomposition's bindings against a
// variable with the same index in another function, a catch variable.
#[test]
fn zz_wp354_one_function_many_locals() {
    let src = "struct P { int a; int b; };\n\
               int f(P x, P y) { { int v = 0; (void)v; } { int v = 1; (void)v; }\n\
                 auto [s, t] = x; auto [u, k] = y;\n\
                 try { throw 1; } catch (int e) { return e; }\n\
                 return s + t + u + k; }\n\
               int g() { int s = 0; int t = 0; int v = 0; return s + t + v; }\n";
    with_walk(src, |w| {
        let mut ds = named(w, "v", DeclKind::Var);
        for n in ["s", "t", "u", "k"] {
            ds.extend(named(w, n, DeclKind::Binding));
            ds.extend(named(w, n, DeclKind::Var));
        }
        ds.extend(named(w, "e", DeclKind::Var));
        ds.extend(named(w, "x", DeclKind::ParmVar));
        ds.extend(named(w, "y", DeclKind::ParmVar));
        let n = all_distinct(w, &ds);
        assert!(n >= 11, "{n} keyed");
    });
}
