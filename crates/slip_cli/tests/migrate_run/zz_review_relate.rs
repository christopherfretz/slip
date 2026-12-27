//! Review probe for WP-821. Each test states what a relation should not say.
//! They fail at the head that was reviewed.
use super::wp463_ladders::rows;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::control;
use super::*;

const JUDGED: &[&str] = &["--judged-control", "--closed-world"];

fn run(tag: &str, main: &str, extra: &[(&str, &str)], policy: &str) -> Run {
    let tag = format!("zz-review-{tag}");
    migrate_limited("40", &["-std=c++20"], &tag, main, extra, policy, JUDGED)
}

/// The names that the relations give as `found` for the rows of this kind.
fn found(run: &Run, kind: &str) -> Vec<String> {
    let mut all = Vec::new();
    for plan in rows(control(&run.summary), "relations") {
        for row in rows(plan, "rows") {
            if get_str(row, "kind") == Some(kind) {
                for entity in rows(row, "found") {
                    all.push(get_str(entity, "name").unwrap().to_owned());
                }
            }
        }
    }
    all
}

/// The call `f(t, 0)` in `gt::call` is `gt::f` in the sources. The image makes
/// it ambiguous, and the error has a note at `legacy::f`.
#[test]
fn zz_review_an_ambiguous_call_does_not_refer_to_what_it_never_found() {
    let header = "#pragma once
namespace acme { struct D { int v; }; }
namespace gt { inline int f(acme::D d, long) { return d.v; }
template <class T> int call(T t) { return f(t, 0); } }
";
    let local = "#pragma once
#include \"dep/a.h\"
namespace legacy { inline int f(acme::D d, long) { return d.v + 100; } }
";
    let main = "#include \"h.h\"
int main() { return gt::call(acme::D{1}) + legacy::f(acme::D{2}, 0); }
";
    let run = run("note", main, &[("dep/a.h", header), ("h.h", local)], "");
    let got = found(&run, "diagnostic");
    assert!(!got.contains(&"legacy::f(acme::D, long)".to_owned()), "{got:?}");
}

/// The finding at `f(c)` is about the call. `legacy::caller` holds the call.
#[test]
fn zz_review_a_finding_does_not_refer_to_the_function_that_holds_it() {
    let header = "#pragma once
namespace acme { template <class T> int f(T &) { return 7; } }
";
    let local = "#pragma once
namespace legacy { struct C { int v; }; inline int f(const C &c) { return c.v; }
inline int caller() { C c{2}; return f(c); } }
";
    let main = "#include \"dep/a.h\"
#include \"h.h\"
int main() { return legacy::caller(); }
";
    let run = run("holder", main, &[("dep/a.h", header), ("h.h", local)], "");
    let got = found(&run, "finding");
    assert!(!got.contains(&"legacy::caller()".to_owned()), "{got:?}");
}

/// Passes at the reviewed head. Two readers ask at one place of a shared header,
/// and each must get the claim of its own plan. It fails if the claims of one
/// reader are used for all.
#[test]
fn zz_review_each_reader_has_the_claims_of_its_own_plan() {
    let header = "#pragma once
namespace legacy {}
#define CALL(F) legacy::F()
";
    let local = "#pragma once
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
    let extra = [("dep/a.h", header), ("h.h", local), ("n.cpp", other)];
    let run = run("readers", main, &extra, "");
    let mut all = Vec::new();
    for plan in rows(control(&run.summary), "relations") {
        for row in rows(plan, "rows") {
            let reader = get_str(row, "reader").unwrap().rsplit('/').next().unwrap();
            for entity in rows(row, "found") {
                all.push((reader.to_owned(), get_str(entity, "name").unwrap().to_owned()));
            }
        }
    }
    all.sort();
    all.dedup();
    let want = [("m.cpp", "legacy::a()"), ("n.cpp", "legacy::b()")];
    let want = want.map(|(r, n)| (r.to_owned(), n.to_owned()));
    assert_eq!(all, want);
}
