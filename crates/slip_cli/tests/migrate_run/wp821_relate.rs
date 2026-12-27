//! WP-821. What each row of a rejected reader refers to, as the planner and
//! the survey recorded it in the sources (`spec/landed/migrate/WP-821.md`).
use super::wp463_ladders::rows;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::{control, first_rejection, same_value};
use super::*;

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
        for via in ["named", "ordinary", "adl", "unknown"] {
            let count = listed.iter().filter(|r| r.via.0 == via).count() as u64;
            assert_eq!(get_u64(totals, via), Some(count), "{via}: {plan:?}");
        }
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
        via: (get_str(row, "via").unwrap(), get_str(row, "record")),
        found: entities("found"),
        bringers: entities("bringers"),
        context: entities("context"),
        joined: is(row, "uses_joined"),
    }
}

fn is(row: &Value, key: &str) -> bool {
    row.get(key) == Some(&Value::Bool(true))
}

fn at(text: &str, what: &str) -> u64 {
    text.find(what).unwrap() as u64
}

/// The brief's first program. The read-only call finds one function for each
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

/// The brief's second program: a lookup row answers, for the planner makes no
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
            via: ("adl", Some("lookup")),
            found: vec![("legacy::take(legacy::Arg)", true)],
            bringers: vec![("legacy::Arg", false)],
            context: vec![],
            joined: false,
        };
        assert_eq!(relations(&run), [[want()], [want()]], "{standard}");
    }
}

/// The brief's third program publishes its first image, so no row is there to
/// relate.
#[test]
fn wp821_a_published_image_has_no_relations() {
    for standard in STANDARDS {
        let run = added(standard);
        assert_eq!(run.stop(), "refusal_free");
        assert_eq!(relations(&run), Vec::<Vec<_>>::new(), "{standard}");
    }
}

/// The third program with a better match in the destination, which takes both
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
        let of = |row, offset, via| Relation {
            row,
            at: Some(("m.cpp", offset)),
            via,
            found: vec![("legacy::operator+(const legacy::C &, const legacy::C &)", true)],
            bringers: vec![],
            context: vec![],
            joined: false,
        };
        let [one, two] = ["legacy::operator+(a", "legacy::operator+(b"].map(|s| at(&main, s));
        let slot = |offset| of(("binding", ""), offset, ("named", None));
        let name = one + "legacy::".len() as u64;
        let finding = of(("finding", "Changed"), name, ("ordinary", Some("claim")));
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
            via: ("unknown", None),
            found: vec![],
            bringers: vec![],
            context: vec![],
            joined: false,
        };
        assert_eq!(relations(&run)[0], [want], "{standard}");
    }
}
