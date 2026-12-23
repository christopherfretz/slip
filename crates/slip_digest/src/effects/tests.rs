//! The mapping of recorded points to gaps, and what an entry is made of.
//! The points are made here, by name, as the front end would record them:
//! it has no record yet.

use slip_kiln::kiln::ast::{Ast, DeclId};

use super::{
    Anchor, EXTERN_DECL, Flags, Gaps, IF_USED, PLACE_UNKNOWN, Point, Recorded, StartUp, UNDECIDED,
};
use crate::Cause;
use crate::decl_func::tests::with_walk;
use crate::stream::Stream;
use crate::walk::Walk;

/// The declaration written as `name`, the first of its name in the order
/// they were made; a function without its parameters.
fn named(w: &Walk<'_>, name: &str) -> DeclId {
    w.ast
        .decls
        .ids()
        .find(|&d| crate::names::display_name(w.ast, d).split('(').next() == Some(name))
        .unwrap_or_else(|| panic!("no declaration {name}"))
}

/// A variable whose name has `dyn` runs, one with `odd` is undecided.
fn by_name(ast: &Ast, d: DeclId) -> StartUp {
    let name = crate::names::display_name(ast, d);
    if name.contains("odd") {
        StartUp::Undecided
    } else if name.contains("dyn") {
        StartUp::Runs
    } else {
        StartUp::Nothing
    }
}

fn in_(at: &str) -> (Option<&str>, bool, Option<&str>, bool) {
    (Some(at), false, None, false)
}

fn after(at: &str) -> (Option<&str>, bool, Option<&str>, bool) {
    (Some(at), true, None, false)
}

type Spelled<'a> = (Option<&'a str>, bool, Option<&'a str>, bool);

fn point(w: &Walk<'_>, (at, after, member, member_after): Spelled<'_>) -> Point {
    let find = |n: Option<&str>| n.map(|n| named(w, n));
    Point { at: find(at), after, member: find(member), member_after }
}

/// The anchor of each point, as the variable's name, `start`, or `unknown`.
fn anchors(src: &str, thread: bool, points: &[Spelled<'_>]) -> Vec<String> {
    with_walk(src, |w| {
        let gaps = Gaps::new(w, &mut Stream::new(), thread, &by_name);
        points
            .iter()
            .map(|&p| match gaps.anchor(point(w, p)) {
                Some(Anchor::Start) => "start".to_owned(),
                Some(Anchor::After(d)) => crate::names::display_name(w.ast, d),
                None => "unknown".to_owned(),
            })
            .collect()
    })
}

#[test]
fn a_point_falls_between_the_variables_that_count() {
    let src = "int next();\nvoid f0();\nint dyn_a = next();\nvoid f1();\nint c = 1;\nvoid f2();\n\
               int dyn_b = next();\nvoid f3();\n";
    let got = anchors(
        src,
        false,
        &[
            in_("f0"),
            in_("dyn_a"),
            after("dyn_a"),
            in_("f1"),
            in_("c"),
            in_("f2"),
            in_("dyn_b"),
            in_("f3"),
            (None, true, None, false),
            (None, false, None, false),
        ],
    );
    let a = "dyn_a";
    assert_eq!(got, ["start", "start", a, a, a, a, a, "dyn_b", "start", "unknown"]);
}

#[test]
fn an_undecided_variable_counts() {
    let got = anchors("int g();\nint odd = g();\nvoid f();\n", false, &[in_("f")]);
    assert_eq!(got, ["odd"]);
}

#[test]
fn a_namespace_split_in_two_blocks_changes_no_gap() {
    let one = "int g();\nnamespace n {\nint dyn_a = g();\nvoid f();\nint dyn_b = g();\n}\n";
    let two = "int g();\nnamespace n {\nint dyn_a = g();\n}\nnamespace n {\nvoid f();\nint dyn_b = g();\n}\n";
    for src in [one, two] {
        assert_eq!(anchors(src, false, &[in_("n::f"), after("n::f")]), ["n::dyn_a", "n::dyn_a"]);
    }
}

#[test]
fn a_member_is_placed_in_its_class_and_in_a_nested_one() {
    let src = "int g();\nstruct S {\nstatic inline int dyn_p = g();\nstruct R {\n\
               static inline int dyn_q = g();\n};\nstatic inline int dyn_r = g();\n};\nvoid f();\n";
    let m = |member, after| (Some("S"), false, Some(member), after);
    let got = anchors(
        src,
        false,
        &[
            m("S::dyn_p", false),
            m("S::dyn_p", true),
            m("S::R::dyn_q", false),
            m("S::R::dyn_q", true),
            m("S::dyn_r", false),
            m("S::dyn_r", true),
            in_("f"),
        ],
    );
    let (p, q, r) = ("S::dyn_p", "S::R::dyn_q", "S::dyn_r");
    assert_eq!(got, ["start", p, p, q, q, r, r]);
}

#[test]
fn thread_variables_have_gaps_of_their_own() {
    let src = "int g();\nint dyn_a = g();\nvoid f0();\nthread_local int dyn_t = g();\nvoid f1();\n";
    assert_eq!(anchors(src, false, &[in_("f0"), in_("f1")]), ["dyn_a", "dyn_a"]);
    assert_eq!(anchors(src, true, &[in_("f0"), in_("f1")]), ["start", "dyn_t"]);
}

const TWO: &str = "int g();\ntemplate <int I> struct N { static inline int dyn_m = g(); };\n\
                   template <int I> struct C { static inline int m = 1; };\n\
                   template <int I> struct O { static inline int odd = g(); };\n\
                   int dyn_a = g();\nint f() { return N<1>::dyn_m + C<1>::m + O<1>::odd; }\n\
                   int dyn_b = g();\nint h() { return N<2>::dyn_m; }\n";

/// The bytes and causes of the stream of the entries `(variable, point,
/// flags)`; `None` without an entry.
fn stream(list: &[(&str, Spelled<'_>, Flags)]) -> Option<(Vec<u8>, Vec<Cause>)> {
    with_walk(TWO, |w| {
        let list: Vec<Recorded> = list
            .iter()
            .map(|&(v, p, flags)| Recorded { var: named(w, v), point: point(w, p), flags })
            .collect();
        let s = super::write(w, &list, &by_name)?;
        let bytes = s.as_bytes().to_vec();
        Some((bytes, s.finish_unit("test").1.as_slice().to_vec()))
    })
}

fn bytes(list: &[(&str, Spelled<'_>, Flags)]) -> Vec<u8> {
    let (bytes, causes) = stream(list).expect("an entry");
    assert_eq!(causes, [], "{list:?}");
    bytes
}

const PLAIN: Flags = Flags {
    drained: false,
    chained: false,
    imported: false,
    explicit: false,
    if_used: false,
    extern_decl: false,
};

#[test]
fn an_entry_has_the_variable_the_gap_and_the_marks() {
    let (n1, n2) = ("N<1>::dyn_m", "N<2>::dyn_m");
    let base = bytes(&[(n1, in_("f"), PLAIN), (n2, in_("h"), PLAIN)]);
    // Another declaration in the same gap is the same place.
    assert_eq!(base, bytes(&[(n1, after("dyn_a"), PLAIN), (n2, in_("h"), PLAIN)]));
    assert_ne!(base, bytes(&[(n2, in_("h"), PLAIN), (n1, in_("f"), PLAIN)]), "the order");
    assert_ne!(base, bytes(&[(n1, in_("h"), PLAIN), (n2, in_("h"), PLAIN)]), "the gap");
    assert_ne!(base, bytes(&[(n1, in_("f"), PLAIN)]), "one entry less");
    for f in [
        Flags { drained: true, ..PLAIN },
        Flags { chained: true, ..PLAIN },
        Flags { imported: true, ..PLAIN },
        Flags { explicit: true, ..PLAIN },
    ] {
        assert_ne!(base, bytes(&[(n1, in_("f"), f), (n2, in_("h"), PLAIN)]), "{f:?}");
    }
}

#[test]
fn a_variable_that_does_nothing_is_no_entry() {
    let used = Flags { if_used: true, ..PLAIN };
    let chained = Flags { chained: true, if_used: true, ..PLAIN };
    let (c, n) = ("C<1>::m", "N<1>::dyn_m");
    assert_eq!(stream(&[]), None);
    assert_eq!(stream(&[(c, in_("f"), PLAIN)]), None);
    // Not even one first needed in a default argument, or one that an
    // `extern template` names.
    assert_eq!(stream(&[(c, in_("f"), used)]), None);
    assert_eq!(stream(&[(c, in_("f"), Flags { extern_decl: true, ..PLAIN })]), None);
    // It takes no position either.
    assert_eq!(
        bytes(&[(c, in_("f"), PLAIN), (n, in_("f"), PLAIN)]),
        bytes(&[(n, in_("f"), PLAIN)])
    );
    // What its initialiser needs is an entry with the mark.
    let (_, causes) = stream(&[(c, in_("f"), used), (n, in_("f"), chained)]).unwrap();
    assert_eq!(causes, [IF_USED]);
}

#[test]
fn what_cannot_be_placed_or_decided_is_indeterminate() {
    let n = "N<1>::dyn_m";
    let causes = |v, p, f| stream(&[(v, p, f)]).unwrap().1;
    assert_eq!(causes(n, in_("f"), Flags { if_used: true, ..PLAIN }), [IF_USED]);
    // With a definition in the unit or without one.
    for explicit in [false, true] {
        let f = Flags { explicit, extern_decl: true, ..PLAIN };
        assert_eq!(causes(n, in_("f"), f), [EXTERN_DECL], "{f:?}");
    }
    // Needed after the unit's end, by an evaluation or not: no place.
    for f in [PLAIN, Flags { drained: true, chained: true, ..PLAIN }] {
        assert_eq!(causes(n, (None, false, None, false), f), [PLACE_UNKNOWN], "{f:?}");
    }
    assert_eq!(causes("O<1>::odd", in_("f"), PLAIN), [UNDECIDED]);
}

/// The front end's own verdicts are off in every parse, and that is not
/// "nothing happens".
#[test]
fn no_verdict_is_undecided_and_no_record_is_no_unit() {
    with_walk(TWO, |w| {
        let d = named(w, "C<1>::m");
        assert_eq!(super::start_up(w.ast, d), StartUp::Undecided);
        assert_eq!(super::recorded(w), None);
        assert!(super::unit(w).is_none());
    });
}
