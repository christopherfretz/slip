//! WP-821. What each row of a rejected reader refers to, as the planner and
//! the survey recorded it in the sources (`spec/landed/migrate/WP-821.md`).
use super::wp463_ladders::rows;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::{control, first_rejection, same_value};
use super::*;
use std::collections::BTreeSet;

const JUDGED: &[&str] = &["--judged-control", "--closed-world"];
const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

fn run(tag: &str, standard: &str, main: &str, extra: &[(&str, &str)], policy: &str) -> Run {
    let tag = format!("wp821-{tag}-{standard}");
    migrate_limited("40", &[&*format!("-std={standard}")], &tag, main, extra, policy, JUDGED)
}

const PRINT: &str = "#pragma once
namespace gt {
template <class T> int PrintTo(const T &) { return 1; }
template <class T> struct Printer { static int go(const T &t) { return PrintTo(t); } };
template <class T> int print(const T &t) { return Printer<T>::go(t); } }
";
const HOLDER: &str = "#pragma once
#include \"dep/c.h\"
namespace legacy { namespace detail {
struct Holder { int n; };
template <class T> struct Exp { T n; };
int PrintTo(const Holder &);
template <class T> int PrintTo(const Exp<T> &e) { return 20 + e.n; }
int other(int v); } }
";
const HOLDER_BODIES: &str = "#include \"j.h\"
namespace legacy { namespace detail {
int PrintTo(const Holder &h) { return 10 + h.n; }
int other(int v) { return v; } } }
";
const PRINTS: &str = "#include \"j.h\"
int main() { legacy::detail::Holder h{2}; legacy::detail::Exp<int> e{3};
return gt::print(h) + gt::print(e) + legacy::detail::other(1); }
";

/// A function that only a dependent call in a read-only header finds.
fn printed(standard: &str) -> Run {
    let extra = [("dep/c.h", PRINT), ("j.h", HOLDER), ("j.cpp", HOLDER_BODIES)];
    let run = run("adl", standard, PRINTS, &extra, "stay legacy::detail::Holder\n");
    same_value(standard, &run.root, &run.summary, 36);
    run
}

const TAKE: &str = "#pragma once
namespace legacy { struct Arg { int v; };
inline int take(Arg a) { return a.v; } }
";
const TAKES: &str = "#include \"t.h\"
namespace legacy { int beside() { return 2; } }
int main() { return take(legacy::Arg{1}) * 10 + legacy::beside(); }
";

/// An unqualified call in the sources, whose class stays.
fn taken(standard: &str) -> Run {
    let run = run("call", standard, TAKES, &[("t.h", TAKE)], "stay legacy::Arg\n");
    same_value(standard, &run.root, &run.summary, 12);
    run
}

const PLUS: &str = "#pragma once
namespace legacy { struct C { int v; explicit C(int x) : v(x) {} };
inline int operator+(const C &a, const C &b) { return a.v + b.v; } }
";
const PLUSES: &str = "#include \"h.h\"
int main() { legacy::C a(3), b(5);
return legacy::operator+(a, b) + legacy::operator+(b, a); }
";

/// A qualified name of an operator.
fn added(standard: &str) -> Run {
    let run = run("operator", standard, PLUSES, &[("h.h", PLUS)], "");
    same_value(standard, &run.root, &run.summary, 16);
    run
}

/// What a relation says: the last component of the path and the offset of the
/// place that answered or of the first one, with the record that did.
#[derive(Debug, Eq, PartialEq)]
struct Relation<'a> {
    row: (&'a str, &'a str),
    at: Option<(&'a str, u64)>,
    /// What the row itself names. It can be the holder of the place.
    names: Vec<(&'a str, bool)>,
    via: (&'a str, Option<&'a str>),
    found: Vec<(&'a str, bool)>,
    bringers: Vec<(&'a str, bool)>,
    context: Vec<(&'a str, bool)>,
    joined: bool,
}

/// The relations of each plan whose search ended in a rejection.
fn relations(run: &Run) -> Vec<Vec<Relation<'_>>> {
    let plans = rows(control(&run.summary), "relations").iter();
    let plans = plans.map(|plan| {
        let listed: Vec<_> = rows(plan, "rows").iter().map(relation).collect();
        let totals = plan.get("totals").unwrap();
        for via in ["ordinary", "adl", "unknown"] {
            let count = listed.iter().filter(|r| r.via.0 == via).count() as u64;
            assert_eq!(get_u64(totals, via), Some(count), "{via}: {plan:?}");
        }
        let naming = listed.iter().filter(|r| !r.names.is_empty()).count() as u64;
        assert_eq!(get_u64(plan, "naming"), Some(naming));
        assert_eq!(get_u64(plan, "omitted"), Some(0));
        listed
    });
    plans.collect()
}

fn relation(row: &Value) -> Relation<'_> {
    let entities = |key| {
        let all = rows(row, key).iter();
        let all = all.map(|e| (get_str(e, "name").unwrap(), is(e, "moves")));
        all.collect::<Vec<_>>()
    };
    assert_eq!([is(row, "unreadable"), is(row, "no_plan")], [false; 2], "{row:?}");
    let place = usize::try_from(get_u64(row, "place").unwrap_or(0)).unwrap();
    let place = rows(row, "places").get(place);
    Relation {
        row: (get_str(row, "kind").unwrap(), get_str(row, "finding").unwrap_or("")),
        at: place.map(|at| {
            let path = get_str(at, "path").unwrap();
            (path.rsplit_once('/').unwrap().1, get_u64(at, "offset").unwrap())
        }),
        names: entities("names"),
        via: (get_str(row, "via").unwrap(), get_str(row, "record")),
        found: entities("found"),
        bringers: entities("bringers"),
        context: entities("context"),
        joined: is(row, "uses_joined"),
    }
}

/// The mark and the text of each place of each row, for each plan.
fn places<'a>(run: &'a Run, files: &[(&str, &'a str)]) -> Vec<Vec<Vec<(&'a str, &'a str)>>> {
    let place = |at: &'a Value| {
        let path = get_str(at, "path").unwrap();
        let (_, text) = files.iter().find(|(file, _)| path.ends_with(&format!("/{file}"))).unwrap();
        let text = &text[usize::try_from(get_u64(at, "offset").unwrap()).unwrap()..];
        let end = text.find([')', ';']).unwrap();
        (get_str(at, "mark").unwrap(), &text[..end])
    };
    let row = |row| rows(row, "places").iter().map(place).collect();
    let plans = rows(control(&run.summary), "relations").iter();
    plans.map(|plan| rows(plan, "rows").iter().map(row).collect()).collect()
}

fn is(row: &Value, key: &str) -> bool {
    row.get(key) == Some(&Value::Bool(true))
}

fn at(text: &str, what: &str) -> u64 {
    text.find(what).unwrap() as u64
}

/// The read-only call finds one function for each
/// type that it is made for, and both are given. The class of the lost one
/// stays, and is what brought it.
#[test]
fn wp821_a_dependent_call_refers_to_what_an_argument_brought() {
    for standard in STANDARDS {
        let run = printed(standard);
        assert_eq!(run.stop(), "base_verified");
        assert_eq!(first_rejection(&run.summary), ["m.cpp: finding: DerivedChanged"]);
        let want = Relation {
            row: ("finding", "DerivedChanged"),
            at: Some(("c.h", at(PRINT, "PrintTo(t)"))),
            names: vec![],
            via: ("adl", Some("lookup")),
            found: vec![
                ("legacy::detail::PrintTo", true),
                ("legacy::detail::PrintTo(const legacy::detail::Holder &)", true),
            ],
            bringers: vec![("legacy::detail::Exp", true), ("legacy::detail::Holder", false)],
            context: vec![],
            joined: false,
        };
        assert_eq!(relations(&run), [[want]], "{standard}");
    }
}

/// A lookup row answers, for the planner makes no
/// claim at a name that only an argument finds. The next plan has it again.
#[test]
fn wp821_a_call_refers_to_the_function_that_was_lost() {
    for standard in STANDARDS {
        let run = taken(standard);
        assert_eq!(run.stop(), "base_verified");
        let first = ["m.cpp: diagnostic: use of undeclared identifier 'take'"];
        assert_eq!(first_rejection(&run.summary), first);
        let want = || Relation {
            row: ("diagnostic", ""),
            at: Some(("m.cpp", at(TAKES, "take("))),
            names: vec![],
            via: ("adl", Some("lookup")),
            found: vec![("legacy::take(legacy::Arg)", true)],
            bringers: vec![("legacy::Arg", false)],
            context: vec![],
            joined: false,
        };
        assert_eq!(relations(&run), [[want()], [want()]], "{standard}");
    }
}

/// An operator called by its qualified name. The run publishes its first image,
/// so no row is there to relate.
#[test]
fn wp821_a_published_image_has_no_relations() {
    for standard in STANDARDS {
        let run = added(standard);
        assert_eq!(run.stop(), "refusal_free");
        assert_eq!(relations(&run), Vec::<Vec<_>>::new(), "{standard}");
    }
}

/// The same program with a better match in the destination, which takes both
/// calls. The name refers to the operator, and not to `main` around it or to
/// the class of its operands.
#[test]
fn wp821_a_qualified_name_refers_to_its_function() {
    let dep = "#pragma once
namespace acme { template <class T> int operator+(T &, T &) { return 7; } }
";
    let main = PLUSES.replace("#include \"h.h\"", "#include \"h.h\"\n#include \"dep/a.h\"");
    let extra = [("h.h", PLUS), ("dep/a.h", dep)];
    for standard in STANDARDS {
        let run = run("captured", standard, &main, &extra, "");
        same_value(standard, &run.root, &run.summary, 16);
        assert_eq!(run.stop(), "base_verified");
        let first = ["m.cpp: binding x2", "m.cpp: finding: Changed"];
        assert_eq!(first_rejection(&run.summary), first);
        let plus = || vec![("legacy::operator+(const legacy::C &, const legacy::C &)", true)];
        let of = |row, offset, names| Relation {
            row,
            at: Some(("m.cpp", offset)),
            names,
            via: ("ordinary", Some("claim")),
            found: plus(),
            bringers: vec![],
            context: vec![],
            joined: false,
        };
        let [one, two] = ["legacy::operator+(a", "legacy::operator+(b"].map(|s| at(&main, s));
        let slot = |offset| of(("binding", ""), offset, plus());
        let name = one + "legacy::".len() as u64;
        let finding = of(("finding", "Changed"), name, vec![]);
        assert_eq!(relations(&run), [[slot(one), slot(two), finding]], "{standard}");
    }
}

/// An error in the body of a class. The name there refers to a function, which
/// the claim at the call of the macro has. The class only holds the place.
#[test]
fn wp821_a_name_in_a_class_does_not_refer_to_the_class() {
    let dep = "#pragma once\nnamespace legacy {}\n#define CALL(F) legacy::F()\n";
    let h = "#pragma once\nnamespace legacy { inline int h() { return 2; } }\n";
    let main = "#include \"dep/a.h\"
#include \"h.h\"
namespace legacy { struct S { int v = CALL(h); }; }
int main() { return legacy::S{}.v; }
";
    for standard in STANDARDS {
        let run = run("class", standard, main, &[("h.h", h), ("dep/a.h", dep)], "");
        same_value(standard, &run.root, &run.summary, 2);
        let first = ["m.cpp: diagnostic: no member named 'h' in namespace 'legacy'"];
        assert_eq!(first_rejection(&run.summary), first);
        let plans = relations(&run);
        let want = Relation {
            row: ("diagnostic", ""),
            at: Some(("m.cpp", at(main, "CALL(h)"))),
            names: vec![],
            via: ("ordinary", Some("claim")),
            found: vec![("legacy::h()", true)],
            bringers: vec![],
            context: vec![("legacy::S", true)],
            joined: false,
        };
        assert_eq!(plans[0], [want], "{standard}");
    }
}

/// One claim in a macro body is for all uses, and its record does not say which
/// function each of them calls.
#[test]
fn wp821_a_macro_body_refers_to_what_all_its_uses_do() {
    let h = "#pragma once
namespace legacy { constexpr int f(const int &) { return 1; }
constexpr int f(const long &) { return 2; } }
#define F(X) legacy::f(X)
";
    let dep = "#pragma once
namespace acme { template <class T> int f(T &) { return 7; } }
";
    let main = "#include \"dep/a.h\"
#include \"h.h\"
int main() { int a = 1; long b = 2; return F(a) * 10 + F(b); }
";
    for standard in STANDARDS {
        let run = run("body", standard, main, &[("h.h", h), ("dep/a.h", dep)], "");
        same_value(standard, &run.root, &run.summary, 12);
        let want = Relation {
            row: ("diagnostic", ""),
            at: Some(("h.h", at(h, "legacy::f(X)"))),
            names: vec![],
            via: ("ordinary", Some("claim")),
            found: vec![("legacy::f(const int &)", true), ("legacy::f(const long &)", true)],
            bringers: vec![],
            context: vec![],
            joined: true,
        };
        assert_eq!(relations(&run)[0], [want], "{standard}");
    }
}

/// A gap of the record, not of the rule: the survey leaves out a lookup that a
/// hidden friend answers, since the friend goes where its class goes. A better
/// match in the destination takes the call all the same.
#[test]
fn wp821_a_name_that_a_hidden_friend_answers_has_no_record() {
    let dep = "#pragma once
namespace gt { template <class T> int print(const T &t) { return PrintTo(t); } }
namespace acme { template <class T> int PrintTo(const T &) { return 7; } }
";
    let h = "#pragma once
#include \"dep/c.h\"
namespace legacy { struct Base { int n; friend int PrintTo(const Base &h) { return 10 + h.n; } };
struct Holder : Base {}; }
";
    let main = "#include \"h.h\"
int main() { legacy::Holder h{{2}}; return gt::print(h); }
";
    for standard in STANDARDS {
        let run = run("friend", standard, main, &[("h.h", h), ("dep/c.h", dep)], "");
        same_value(standard, &run.root, &run.summary, 12);
        assert_eq!(first_rejection(&run.summary), ["m.cpp: finding: DerivedChanged"]);
        let want = Relation {
            row: ("finding", "DerivedChanged"),
            at: Some(("c.h", at(dep, "PrintTo(t)"))),
            names: vec![],
            via: ("unknown", None),
            found: vec![],
            bringers: vec![],
            context: vec![],
            joined: false,
        };
        assert_eq!(relations(&run)[0], [want], "{standard}");
    }
}

/// The finding is about the call `f(c)`, and names the function that holds the
/// call. That is not what the call refers to. The first plan keeps the text of
/// the call, and its claim there has no entity, so nothing says what it refers
/// to. In the second one the holder stays, so the call is to be written anew, and
/// the claim has the function.
#[test]
fn wp821_a_finding_does_not_refer_to_the_function_that_holds_it() {
    let dep = "#pragma once
namespace acme { template <class T> int f(T &) { return 7; } }
";
    let h = "#pragma once
namespace legacy { struct C { int v; }; inline int f(const C &c) { return c.v; }
inline int caller() { C c{2}; return f(c); } }
";
    let main = "#include \"dep/a.h\"
#include \"h.h\"
int main() { return legacy::caller(); }
";
    for standard in STANDARDS {
        let run = run("holder", standard, main, &[("dep/a.h", dep), ("h.h", h)], "");
        same_value(standard, &run.root, &run.summary, 2);
        let of = |row, name| Relation {
            row,
            at: Some(("h.h", at(h, "f(c)"))),
            names: vec![(name, true)],
            via: ("unknown", None),
            found: vec![],
            bringers: vec![],
            context: vec![("legacy::caller()", true)],
            joined: false,
        };
        let slot = of(("binding", ""), "legacy::f(const legacy::C &)");
        let finding = of(("finding", "Changed"), "legacy::caller()");
        let again = Relation {
            names: vec![],
            via: ("ordinary", Some("claim")),
            found: vec![("legacy::f(const legacy::C &)", true)],
            context: vec![],
            ..of(("finding", "Changed"), "")
        };
        assert_eq!(relations(&run), [vec![slot, finding], vec![again]], "{standard}");
    }
}

/// The call `f(t, 0)` is `gt::f` in the sources. The image makes it ambiguous,
/// and the error has a note at `legacy::f`, which the old program never found
/// there. No record says what it found.
#[test]
fn wp821_an_ambiguous_call_does_not_refer_to_what_it_never_found() {
    let dep = "#pragma once
namespace acme { struct D { int v; }; }
namespace gt { inline int f(acme::D d, long) { return d.v; }
template <class T> int call(T t) { return f(t, 0); } }
";
    let h = "#pragma once
#include \"dep/a.h\"
namespace legacy { inline int f(acme::D d, long) { return d.v + 100; } }
";
    let main = "#include \"h.h\"
int main() { return gt::call(acme::D{1}) + legacy::f(acme::D{2}, 0); }
";
    for standard in STANDARDS {
        let run = run("note", standard, main, &[("dep/a.h", dep), ("h.h", h)], "");
        same_value(standard, &run.root, &run.summary, 103);
        let want = Relation {
            row: ("diagnostic", ""),
            at: Some(("a.h", at(dep, "f(t, 0)"))),
            names: vec![("legacy::f(acme::D, long)", true)],
            via: ("unknown", None),
            found: vec![],
            bringers: vec![],
            context: vec![],
            joined: false,
        };
        assert_eq!(relations(&run), [[want]], "{standard}");
    }
}

/// Two readers ask at one place of a shared header, and each gets the claim of
/// its own plan.
#[test]
fn wp821_each_reader_has_the_claims_of_its_own_plan() {
    let dep = "#pragma once\nnamespace legacy {}\n#define CALL(F) legacy::F()\n";
    let h = "#pragma once
#include \"dep/a.h\"
namespace legacy { inline int a() { return 2; } inline int b() { return 3; } }
namespace legacy { namespace { struct S { int v = CALL(PICK); }; } }
";
    let main = "#define PICK a
#include \"h.h\"
int n();
int main() { return legacy::S{}.v * 10 + n(); }
";
    let other = "#define PICK b
#include \"h.h\"
int n() { return legacy::S{}.v; }
";
    let extra = [("dep/a.h", dep), ("h.h", h), ("n.cpp", other)];
    for standard in STANDARDS {
        let run = run("readers", standard, main, &extra, "");
        same_value(standard, &run.root, &run.summary, 23);
        let mut all = BTreeSet::new();
        for plan in rows(control(&run.summary), "relations") {
            for row in rows(plan, "rows") {
                let reader = get_str(row, "reader").unwrap().rsplit('/').next().unwrap();
                let found = relation(row).found;
                all.extend(found.into_iter().map(|(name, _)| (reader, name)));
            }
        }
        let want = [("m.cpp", "legacy::a()"), ("n.cpp", "legacy::b()")];
        assert_eq!(all, BTreeSet::from(want), "{standard}");
    }
}

/// `f(t, 0)` is `gt::f`, and the image makes it ambiguous.
const DEPENDENT: &str = "#pragma once
namespace acme { struct D { int v; }; }
namespace gt { inline int f(acme::D d, long) { return d.v; }
template <class T> int call(T t) { return f(t, 0); } }
";

/// The row of an error `at` a place for which no record answers.
fn unanswered<'a>(at: (&'a str, u64), names: &[&'a str], context: &[&'a str]) -> Vec<Relation<'a>> {
    let moving = |names: &[&'a str]| names.iter().map(|&name| (name, true)).collect();
    vec![Relation {
        row: ("diagnostic", ""),
        at: Some(at),
        names: moving(names),
        via: ("unknown", None),
        found: vec![],
        bringers: vec![],
        context: moving(context),
        joined: false,
    }]
}

/// The error is in a read-only template that a moving one calls. The plan has a
/// claim at the call in `main`, which is an instantiation frame of the error. It
/// is of `legacy::user`, to which `f(t, 0)` does not refer. The function holds
/// the inner frame, so it is the context. In the second plan it stays.
#[test]
fn wp821_an_instantiation_frame_does_not_answer_for_the_place() {
    let h = "#pragma once
#include \"dep/a.h\"
namespace legacy { inline int f(acme::D d, long) { return d.v + 100; }
template <class T> int user(T t) { return gt::call(t); } }
";
    let main = "#include \"h.h\"
int main() { return legacy::user(acme::D{1}) + legacy::f(acme::D{2}, 0); }
";
    let place = ("a.h", at(DEPENDENT, "f(t, 0)"));
    for standard in STANDARDS {
        let run = run("frame", standard, main, &[("dep/a.h", DEPENDENT), ("h.h", h)], "");
        same_value(standard, &run.root, &run.summary, 103);
        let want = [
            unanswered(place, &[], &["legacy::user"]),
            unanswered(place, &["legacy::f(acme::D, long)"], &[]),
        ];
        assert_eq!(relations(&run), want, "{standard}");
        let of = |call| [("subject", "f(t, 0"), ("frame", "call(t"), ("frame", call)];
        let want = [[of("legacy::user(acme::D{1}")], [of("user(acme::D{1}")]];
        let files = [("a.h", DEPENDENT), ("h.h", h), ("m.cpp", main)];
        assert_eq!(places(&run, &files), want, "{standard}");
    }
}

/// The same through one more template. The survey has a lookup at the frame
/// `user(t)`, which is no answer for `f(t, 0)`. In the second plan `user(t)` is
/// itself the place of the error, and there the same lookup answers.
#[test]
fn wp821_a_chain_of_frames_does_not_answer_for_the_place() {
    let h = "#pragma once
#include \"dep/a.h\"
namespace legacy { inline int f(acme::D d, long) { return d.v + 100; }
template <class T> int user(T t) { return gt::call(t); }
template <class T> int outer(T t) { return user(t); } }
";
    let main = "#include \"h.h\"
int main() { return legacy::outer(acme::D{1}) + legacy::f(acme::D{2}, 0); }
";
    let place = ("a.h", at(DEPENDENT, "f(t, 0)"));
    for standard in STANDARDS {
        let run = run("frames", standard, main, &[("dep/a.h", DEPENDENT), ("h.h", h)], "");
        same_value(standard, &run.root, &run.summary, 103);
        let called = Relation {
            at: Some(("h.h", at(h, "user(t)"))),
            via: ("ordinary", Some("lookup")),
            found: vec![("legacy::user", false)],
            ..unanswered(place, &[], &["legacy::outer"]).remove(0)
        };
        let want = [
            unanswered(place, &[], &["legacy::user"]),
            vec![called],
            unanswered(place, &["legacy::f(acme::D, long)"], &[]),
        ];
        assert_eq!(relations(&run), want, "{standard}");
        let of = |call| {
            let frames = ["call(t", "user(t", call].map(|call| ("frame", call));
            [("subject", "f(t, 0")].into_iter().chain(frames).collect::<Vec<_>>()
        };
        let want = [
            [of("legacy::outer(acme::D{1}")],
            [vec![("caret", "user(t"), ("frame", "legacy::outer(acme::D{1}")]],
            [of("outer(acme::D{1}")],
        ];
        let files = [("a.h", DEPENDENT), ("h.h", h), ("m.cpp", main)];
        assert_eq!(places(&run, &files), want, "{standard}");
    }
}

/// The place has a record of its own, and the frames around it are in a function
/// that moves. The record of the place answers.
#[test]
fn wp821_the_record_of_the_place_answers_inside_of_frames() {
    let dep = "#pragma once
namespace gt { template <class T> int print(const T &t) { return PrintTo(t); } }
";
    let h = "#pragma once
#include \"dep/a.h\"
namespace legacy { struct Holder { int n; };
inline int PrintTo(const Holder &h) { return 10 + h.n; }
template <class T> int user(const T &t) { return gt::print(t); } }
";
    let main = "#include \"h.h\"
int main() { return legacy::user(legacy::Holder{2}); }
";
    let policy = "stay legacy::Holder\n";
    for standard in STANDARDS {
        let run = run("inside", standard, main, &[("dep/a.h", dep), ("h.h", h)], policy);
        same_value(standard, &run.root, &run.summary, 12);
        let of = |context: &[&'static str]| Relation {
            via: ("adl", Some("lookup")),
            found: vec![("legacy::PrintTo(const legacy::Holder &)", true)],
            bringers: vec![("legacy::Holder", false)],
            ..unanswered(("a.h", at(dep, "PrintTo(t)")), &[], context).remove(0)
        };
        assert_eq!(relations(&run), [[of(&["legacy::user"])], [of(&[])]], "{standard}");
        let of = |call| [("caret", "PrintTo(t"), ("frame", "print(t"), ("frame", call)];
        let want = [[of("legacy::user(legacy::Holder{2}")], [of("user(legacy::Holder{2}")]];
        let files = [("a.h", dep), ("h.h", h), ("m.cpp", main)];
        assert_eq!(places(&run, &files), want, "{standard}");
    }
}

/// A limit, not a rule. The claim at the call of a macro is of names that its
/// body delivers there. An error elsewhere in the body has that call for a place
/// too, and the claim answers for it: `pick(E, 0)` does not refer to
/// `legacy::h`. The mark says that the call of a macro answered.
#[test]
fn wp821_known_limit_a_macro_call_answers_for_another_name_in_its_body() {
    let dep = "#pragma once
namespace acme { struct D { int v; }; }
namespace gt { inline int pick(acme::D d, long) { return d.v; } }
namespace legacy {}
#define TWO(F, E) (legacy::F() * 10 + pick(E, 0))
";
    let h = "#pragma once
namespace legacy { inline int pick(acme::D d, long) { return d.v + 100; }
inline int h() { return 2; } }
";
    let main = "#include \"dep/a.h\"
#include \"h.h\"
using gt::pick;
int main() { return TWO(h, acme::D{1}) + legacy::pick(acme::D{2}, 0) - 100; }
";
    for standard in STANDARDS {
        let run = run("body-names", standard, main, &[("dep/a.h", dep), ("h.h", h)], "");
        same_value(standard, &run.root, &run.summary, 23);
        let of = |names| Relation {
            via: ("ordinary", Some("claim")),
            found: vec![("legacy::h()", true)],
            ..unanswered(("m.cpp", at(main, "TWO(h")), names, &[]).remove(0)
        };
        let want = [of(&["legacy::pick(acme::D, long)"]), of(&[])];
        assert_eq!(relations(&run)[0], want, "{standard}");
        let call = ("expansion", "TWO(h, acme::D{1}");
        let want = [[("subject", "pick(E, 0"), call], [("caret", "h, acme::D{1}"), call]];
        let files = [("a.h", dep), ("h.h", h), ("m.cpp", main)];
        assert_eq!(places(&run, &files)[0], want, "{standard}");
    }
}

/// The same limit with two arguments: each has its own error, and the claims at
/// the call have both functions for each.
#[test]
fn wp821_known_limit_a_macro_call_answers_for_all_its_arguments() {
    let dep = "#pragma once
namespace legacy {}
#define TWO(F, G) (legacy::F() * 10 + legacy::G())
";
    let h = "#pragma once
namespace legacy { inline int f() { return 1; } inline int g() { return 2; } }
";
    let main = "#include \"dep/a.h\"
#include \"h.h\"
int main() { return TWO(f, g); }
";
    for standard in STANDARDS {
        let run = run("arguments", standard, main, &[("dep/a.h", dep), ("h.h", h)], "");
        same_value(standard, &run.root, &run.summary, 12);
        let of = || Relation {
            via: ("ordinary", Some("claim")),
            found: vec![("legacy::f()", true), ("legacy::g()", true)],
            ..unanswered(("m.cpp", at(main, "TWO(f")), &[], &[]).remove(0)
        };
        assert_eq!(relations(&run)[0], [of(), of()], "{standard}");
        let call = ("expansion", "TWO(f, g");
        let want = [[("caret", "f, g"), call], [("caret", "g"), call]];
        let files = [("a.h", dep), ("h.h", h), ("m.cpp", main)];
        assert_eq!(places(&run, &files)[0], want, "{standard}");
    }
}

/// A limit, not a rule. The image selects a partial specialization, so the mark
/// after the edits is in another declaration than the one before them. No record
/// is at the first, and the claim at the second answers: its entities are the
/// template and that specialization, which the primary template does not refer to.
#[test]
fn wp821_known_limit_a_mark_after_the_edits_answers_for_another_declaration() {
    let dep = "#pragma once
namespace acme { template <class T> char k(T &) { return 7; } }
namespace gt { template <bool B> struct when {};
template <> struct when<true> { using type = void; }; }
";
    let h = "#pragma once
#include \"dep/a.h\"
namespace legacy { struct C { int v; }; inline int k(const C &c) { return c.v; }
template <class T, class E = void> struct X { static int go() { return 1; } }; }
template <class T>
struct legacy::X<T, typename gt::when<sizeof(k(*(T *)nullptr)) == 1>::type> {
static int go() { return 2; } };
";
    let main = "#include \"h.h\"
int main() { return legacy::X<legacy::C>::go(); }
";
    for standard in STANDARDS {
        let run = run("marks", standard, main, &[("dep/a.h", dep), ("h.h", h)], "");
        same_value(standard, &run.root, &run.summary, 1);
        let plans = relations(&run);
        let one = &plans[0][0];
        assert_eq!(one.row, ("finding", "DerivedChanged"), "{standard}");
        assert_eq!(one.at, Some(("h.h", at(h, "legacy::X<T"))), "{standard}");
        assert_eq!((one.via, &*one.names), (("ordinary", Some("claim")), &[][..]));
        let [template, special] = &one.found[..] else { panic!("{one:?}") };
        assert_eq!(*template, ("legacy::X", true));
        assert!(special.0.starts_with("legacy::X<type-parameter-0-0, "), "{special:?}");
        assert_eq!(one.context, [("legacy::X", true)]);
        let files = [("a.h", dep), ("h.h", h), ("m.cpp", main)];
        let want = [
            ("pre", "X { static int go("),
            ("post", "legacy::X<T, typename gt::when<sizeof(k(*(T *"),
        ];
        assert_eq!(places(&run, &files)[0][0], want, "{standard}");
    }
}
