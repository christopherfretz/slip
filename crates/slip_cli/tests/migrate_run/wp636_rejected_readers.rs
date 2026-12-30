//! WP-636. What a rejected reader costs when no unit of its own can cure it,
//! and what the run costs when a reader has many errors.
use super::built::{gcc, with_linker};
use super::wp463_ladders::{report, rows};
use super::wp571_split::{Run, migrate_limited};
use super::wp584_operators::write_image;
use super::wp636_stays::{
    answered, causes, control, kept_by_the_ledger, rejection, same_value, stays,
};
use super::*;
use std::collections::BTreeSet;

/// With the default budget. The program returns `value` before and after.
fn run(tag: &str, standard: &str, main: &str, extra: &[(&str, &str)], value: i32) -> Run {
    within("40", tag, standard, main, extra, value)
}

/// The same without the comparison of compiled code.
fn run_by_records(
    tag: &str,
    standard: &str,
    main: &str,
    extra: &[(&str, &str)],
    value: i32,
) -> Run {
    let tag = format!("wp636-readers-{tag}-{standard}-records");
    let flags = [&*format!("-std={standard}")];
    let options = ["--judged-control", "--records-only"];
    let run = migrate_limited("40", &flags, &tag, main, extra, "", &options);
    same_value(standard, &run.root, &run.summary, value);
    if ["refusal_free", "base_verified"].contains(&run.stop()) {
        kept_by_the_ledger(&run.summary, &[]);
    }
    run
}

fn within(
    budget: &str,
    tag: &str,
    standard: &str,
    main: &str,
    extra: &[(&str, &str)],
    value: i32,
) -> Run {
    let tag = format!("wp636-readers-{tag}-{standard}");
    let flags = [&*format!("-std={standard}")];
    let run = migrate_limited(budget, &flags, &tag, main, extra, "", &["--judged-control"]);
    same_value(standard, &run.root, &run.summary, value);
    if ["refusal_free", "base_verified"].contains(&run.stop()) {
        kept_by_the_ledger(&run.summary, &[]);
    }
    run
}

/// The judgments of all searches of the run.
fn passes(run: &Run) -> usize {
    rows(&run.summary, "judge_passes").len()
}

const OWN: &str = "#pragma once\nnamespace legacy { inline int h() { return 2; } }\n";
pub(super) const ALONE: &str =
    "namespace legacy { int solo() { return 1; } struct Alone { int v; }; }
int n() { return legacy::solo() + legacy::Alone{2}.v; }\n";

/// Read-only, so nobody can respell what it expands to.
const CALL: &str = "#pragma once\n#define CALL() legacy::h()\n";
/// The same without parameters. No mark says where such a macro is used, so an
/// error in it has no place (WP-898), and what its reader has stays.
const BARE: &str = "#pragma once\n#define CALL legacy::h()\n";
const CALLER: &str = "#include \"h.h\"\n#include \"dep/dep.h\"\n";
const LOST: &str = "use of undeclared identifier 'legacy'";

/// `n.cpp` shares nothing with `m.cpp`, whose use of `h` nobody can respell:
/// it is the text of a read-only macro. An invocation has a refused place, and
/// `h` alone stays (WP-898). A macro without parameters has none. `h` is not in
/// `m.cpp`, so all that `m.cpp` reads stays, after a mover of its own has been tried.
#[test]
fn wp636_a_rejected_reader_costs_what_it_reads_and_not_the_run() {
    let _back_out = back_out::back_out();
    let by_macro = format!("{CALLER}int n();\nint main() {{ return CALL() + n(); }}\n");
    let own = format!(
        "{CALLER}namespace legacy {{ int mine() {{ return 0; }} }}\nint n();
int main() {{ return CALL() + legacy::mine() + n(); }}\n"
    );
    let all = |why: &str| format!("diagnostic: {why}: all that m.cpp reads: legacy::h()");
    let mine = format!("diagnostic: {LOST}: all of m.cpp: legacy::mine()");
    for standard in ["c++17", "c++20", "c++23"] {
        for (name, main, then) in [
            ("own", &own, vec![mine.clone(), all("no member named 'h' in namespace 'legacy'")]),
            ("macro", &by_macro, vec![all(LOST)]),
        ] {
            let main = &main.replace("CALL()", "CALL");
            let extra = [("h.h", OWN), ("dep/dep.h", BARE), ("n.cpp", ALONE)];
            let run = run(name, standard, main, &extra, 5);
            assert_eq!(run.stop(), "refusal_free", "{name}: {:?}", run.summary);
            assert_eq!(causes(&run.root, &run.summary), then, "{name}");
            assert_eq!(run.side("movers").len(), 2, "{name}");
            assert_eq!(passes(&run), then.len() + 1, "{name}");
        }
        for (name, main, movers) in [("own-call", &own, 3), ("macro-call", &by_macro, 2)] {
            let extra = [("h.h", OWN), ("dep/dep.h", CALL), ("n.cpp", ALONE)];
            let run = run(name, standard, main, &extra, 5);
            assert_eq!(run.stop(), "refusal_free", "{name}: {:?}", run.summary);
            assert_eq!(causes(&run.root, &run.summary), ["refuted_name: legacy::h()"], "{name}");
            assert_eq!(run.side("movers").len(), movers, "{name}");
            assert_eq!(passes(&run), 2, "{name}");
        }
    }
}

/// An alias of the moving namespace was such a cause until its target was
/// respelled. These programs were the examples of the tests around this one,
/// and nothing stays in them now.
#[test]
fn wp636_a_reader_with_an_alias_of_the_moving_namespace_is_not_rejected() {
    let use_ = "#include \"h.h\"\nnamespace L = legacy;\n";
    let alone = format!("{use_}int main() {{ return L::h(); }}\n");
    let beside = format!("{use_}int n();\nint main() {{ return L::h() + n(); }}\n");
    let own = format!(
        "{use_}namespace legacy {{ int mine() {{ return 0; }} }}\nint n();
int main() {{ return L::h() + legacy::mine() + n(); }}\n"
    );
    let two = "#include \"m.h\"\nnamespace L = legacy;\nint a();\nint n();
int main() { return L::m::u0() + a() + n(); }\n";
    let other = "#include \"a.h\"\nnamespace L = legacy;\nint a() { return L::a::u0(); }\n";
    let (one_a, two_m) = (units_in("a", 1), units_in("m", 2));
    let extra = [("h.h", OWN), ("n.cpp", ALONE)];
    let headers = [("m.h", &*two_m), ("a.h", &*one_a), ("a.cpp", other), ("n.cpp", ALONE)];
    for standard in ["c++17", "c++20", "c++23"] {
        for (name, main, extra, movers, value) in [
            ("alone", &*alone, &extra[..1], 1, 2),
            ("beside", &beside, &extra, 3, 5),
            ("own", &own, &extra, 4, 5),
            ("two-readers", two, &headers, 5, 5),
        ] {
            let run = run(&format!("alias-{name}"), standard, main, extra, value);
            assert_eq!(run.stop(), "refusal_free", "{name}: {:?}", run.summary);
            assert!(rows(control(&run.summary), "stays").is_empty(), "{name}: {:?}", run.summary);
            assert_eq!(said(&run), "judged control: published, 1 judgment(s)", "{name}");
            assert_eq!(run.side("movers").len(), movers, "{name}");
            assert!(run.patch.contains("+namespace L = ::acme;"), "{name}: {}", run.patch);
        }
    }
}

/// Two rules in one run. Nothing can verify `a.cpp`, so what it reads stays: the
/// function that both files declare. No edit reaches `a.cpp` then, and its rows
/// say nothing of the move (WP-623). That does not excuse `m.cpp`. There the
/// moved `h(...)` is found by the argument's type and the kept `h(int)` is not,
/// and the image that has them apart is refused too. The compiled code names `A`
/// then (WP-863), so it stays as well, and `h(...)` moves alone. In the twin nothing is
/// apart. An `asm` in `a.cpp` with a linkage name can say what no digest has, so
/// that file is judged although no edit reaches it, and the run ends there. With
/// another text (WP-921) it ends as the twin does. All this is with
/// `--records-only`: the comparison decides `a.cpp`, so nothing stays and nothing is
/// apart.
#[test]
fn wp636_a_reader_that_became_unchanged_does_not_excuse_another() {
    let _back_out = back_out::back_out();
    let undecided = "static_assert([] { return 4; }() == 4);\n";
    let a = |first: &str| {
        format!(
            "{first}{undecided}namespace legacy {{ int h(int); }}
int other() {{ return legacy::h(0) - 7; }}\n"
        )
    };
    let m = |others: &str, call: &str| {
        format!(
            "namespace legacy {{
struct A {{ int x; operator int() const {{ return x; }} }};
{others}int h(int) {{ return 7; }}
}}
template <class T> int c(T a) {{ return {call}(a); }}
int other();\nint main() {{ return c(legacy::A{{1}}) + other(); }}\n"
        )
    };
    let apart = m("int h(...) { return 50; }\n", "h");
    let twin = m("", "legacy::h");
    let first = ["a.cpp: unverified: Indeterminate"];
    let kept = "unsupported local/closure-owner: all that a.cpp reads: legacy::h(int)";
    let rest = "emitted: legacy::A";
    let gcc = gcc("the image that has the overloads apart");
    for standard in ["c++20", "c++23"] {
        for (name, main, a, stop, stays) in [
            ("apart", &apart, a(""), "refusal_free", &[kept, rest][..]),
            ("twin", &twin, a(""), "refusal_free", &[kept]),
            ("asm", &twin, a("asm(\".globl _Zunused\");\n"), "rejected", &[kept]),
            ("asm-other", &twin, a("asm(\".globl unused_label\");\n"), "refusal_free", &[kept]),
        ] {
            let tag = format!("unchanged-{name}");
            let compared = run(&tag, standard, main, &[("a.cpp", &a)], 7);
            assert_eq!(compared.stop(), "refusal_free", "{name}: {:?}", compared.summary);
            assert!(causes(&compared.root, &compared.summary).is_empty(), "{name}");
            let all = if name == "apart" { 3 } else { 2 };
            assert_eq!([compared.side("movers").len(), compared.side("stayers").len()], [all, 0]);
            let readers = get_field(&compared.summary, "emitted_readers").unwrap();
            assert_eq!(get_u64(readers, "decided_by_compiler"), Some(1), "{name}: {readers:?}");
            let run = run_by_records(&tag, standard, main, &[("a.cpp", &a)], 7);
            let control = control(&run.summary);
            let overruled: Vec<_> =
                rows(control, "overruled").iter().map(|r| get_str(r, "main").unwrap()).collect();
            if name == "asm" {
                assert_eq!(run.stop(), stop, "{:?}", run.summary);
                assert_eq!(causes(&run.root, &run.summary), stays);
                assert_eq!(rejection(control.get("unpublished").unwrap()), first);
                assert!(overruled.is_empty(), "{overruled:?}");
                continue;
            }
            answered(&run.root, &run.summary, &first, stop, stays);
            assert!(matches!(overruled[..], [main] if main.ends_with("/a.cpp")), "{overruled:?}");
            assert_eq!(run.side("movers").len(), 1);
            if name != "apart" {
                continue;
            }
            // The image that the second refusal is for, beside the published one.
            fs::rename(run.root.join("image"), run.root.join("published")).unwrap();
            let image = &rows(report(&run.summary), "blame")[1];
            let image = write_image(&run.root, get_str(image, "overlay").unwrap());
            let mut compilers = vec![oracle::oracle().link()];
            compilers.extend(gcc.iter().map(with_linker));
            for compiler in &mut compilers {
                let program = run.root.join("wrong");
                let units = [image.join("m.cpp"), run.root.join("src/a.cpp")];
                compiler.arg(format!("-std={standard}")).arg("-w").args(units);
                let out = compiler.arg("-o").arg(&program).output().unwrap();
                assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                assert_eq!(proc::program(&program).status().unwrap().code(), Some(50));
            }
        }
    }
}

/// A header with `count` functions in `legacy::space`.
fn units_in(space: &str, count: usize) -> String {
    let units = (0..count).map(|i| format!("inline int u{i}() {{ return 1; }} "));
    let units: String = units.collect();
    format!("#pragma once\nnamespace legacy {{ namespace {space} {{ {units}}} }}\n")
}

/// The printed text has the file that holds back most first, whichever file
/// the run read first. Two that hold back the same are in the order of their
/// paths. The macros have no parameters: of an invocation only the name would
/// stay, and no file (WP-898).
#[test]
fn wp636_the_file_that_holds_back_most_is_printed_first() {
    let _back_out = back_out::back_out();
    let dep = "#pragma once\n#define A legacy::a::u0()\n#define M legacy::m::u0()\n";
    let main = "#include \"m.h\"\n#include \"dep/dep.h\"\nint a();\nint n();
int main() { return M + a() + n(); }\n";
    let other = "#include \"a.h\"\n#include \"dep/dep.h\"\nint a() { return A; }\n";
    for (a, m) in [(1, 2), (2, 1), (1, 1)] {
        let [of_a, of_m] = [units_in("a", a), units_in("m", m)];
        let extra = [
            ("m.h", &*of_m),
            ("a.h", &*of_a),
            ("a.cpp", other),
            ("n.cpp", ALONE),
            ("dep/dep.h", dep),
        ];
        let run = run(&format!("order-{a}-{m}"), "c++23", main, &extra, 5);
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        assert_eq!(rows(control(&run.summary), "stays").len(), 1, "{:?}", run.summary);
        let text = fs::read_to_string(run.root.join("stdout")).unwrap();
        let at = |file: &str| text.find(&format!("/{file} reads: ")).unwrap();
        assert_eq!(at("a.cpp") < at("m.cpp"), a >= m, "{text}");
    }
}

const ONLY: &str = "#pragma once
namespace legacy { constexpr int only() { return 1; } struct Only { int v = 1; int get() const { return v; } }; }
#define K() only()
#define TYPE() Only
";

const UNRELATED: &str = "inline int unrelated() { return 2; }";

/// `count` functions that each use a macro whose name is lost, and one more.
fn functions(count: usize) -> String {
    let each: Vec<_> = (0..count).map(|i| format!("int f{i}() {{ return K(); }}\n")).collect();
    let sum: Vec<_> = (0..count).map(|i| format!("legacy::f{i}() + ")).collect();
    let (each, sum) = (each.concat(), sum.concat());
    format!(
        "#include \"dep/dep.h\"\nnamespace legacy {{\n{each}int unrelated() {{ return 2; }}\n}}\n\
         int main() {{ return {sum}legacy::unrelated(); }}\n"
    )
}

/// The first error of a reader is tried alone. If it is rejected again, then
/// what is around all its errors stays: three searches, however many it has.
#[test]
fn wp636_the_searches_do_not_grow_with_the_errors_of_a_reader() {
    let _back_out = back_out::back_out();
    for standard in ["c++20", "c++23"] {
        for count in [3, 45] {
            let main = functions(count);
            let tag = format!("many-{count}");
            let run = run(&tag, standard, &main, &[("dep/dep.h", ONLY)], count as i32 + 2);
            assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
            let stays = stays(&run.summary);
            let [(first, "diagnostic", _), (rest, "diagnostic", _)] = &stays[..] else {
                panic!("{stays:?}")
            };
            assert_eq!(*first, ["legacy::f0()"]);
            let rest: BTreeSet<_> = rest.iter().map(|name| (*name).to_owned()).collect();
            assert_eq!(rest, (1..count).map(|i| format!("legacy::f{i}()")).collect());
            assert_eq!(run.side("movers").len(), 1);
            assert_eq!(passes(&run), 3);
        }
    }
}

/// `count` functions, of which each stay makes the next one lose a name that
/// only a read-only macro writes. No two errors exist at once.
pub(super) fn chain(count: usize) -> [String; 2] {
    let last = count - 1;
    let uses: Vec<_> = (0..last).map(|i| format!("#define C{i}() f{i}()\n")).collect();
    let each: Vec<_> =
        (0..last).map(|i| format!("int f{}() {{ return C{i}(); }}\n", i + 1)).collect();
    let (uses, each) = (uses.concat(), each.concat());
    let main = format!(
        "#include \"dep/dep.h\"\nnamespace legacy {{\nint f0() {{ return K(); }}\n{each}}}\n\
         int n();\nint main() {{ return legacy::f{last}() + n(); }}\n"
    );
    [format!("{ONLY}{uses}"), main]
}

/// Each function of a chain costs a search. If the chain is longer than the
/// budget, the last judgment is for a plan in which all that the rejected file
/// reads stays, so `n.cpp` is published. `alone` functions stay one after the
/// other.
#[test]
fn wp636_a_chain_of_stays_does_not_end_the_run_for_another_file() {
    let _back_out = back_out::back_out();
    for (standard, budget, count, searches, alone) in [
        ("c++17", 40, 45, 40, 38),
        ("c++20", 40, 45, 40, 38),
        ("c++23", 40, 45, 40, 38),
        ("c++20", 40, 20, 21, 20),
        ("c++20", 6, 4, 5, 4),
        ("c++20", 5, 4, 5, 3),
        ("c++20", 4, 4, 4, 2),
        ("c++20", 2, 4, 2, 0),
    ] {
        let [dep, main] = chain(count);
        let extra = [("dep/dep.h", &*dep), ("n.cpp", ALONE)];
        let tag = format!("chain-{count}");
        let run = within(&budget.to_string(), &tag, standard, &main, &extra, 4);
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        assert_eq!(passes(&run), searches, "{tag} {budget}");
        let causes = causes(&run.root, &run.summary);
        for (i, cause) in causes[..alone].iter().enumerate() {
            assert_eq!(*cause, format!("diagnostic: legacy::f{i}()"));
        }
        let whole = causes[alone..].iter().map(|cause| cause.contains("all that m.cpp reads: "));
        let whole: Vec<_> = whole.collect();
        assert_eq!(whole, vec![true; searches - 1 - alone], "{causes:?}");
        assert_eq!(run.side("movers").len(), 2, "{tag} {budget}");
    }
}

/// The same if each search takes two judgments: `acme::` is ambiguous in
/// `n.cpp`, so it needs the second spelling, and each plan starts at the first.
/// As many are left for the last plan. STATED LIMIT: with a budget of 3 only
/// one is left for it after the first search, and nothing is published.
#[test]
fn wp636_the_last_plan_of_a_chain_has_as_many_judgments_as_a_search_took() {
    let _back_out = back_out::back_out();
    let alone = "namespace legacy { int k() { return 3; } }
namespace other { namespace acme { int k(); } }
using namespace other;
int n() { return legacy::k(); }
";
    let [dep, main] = chain(10);
    let extra = [("dep/dep.h", &*dep), ("n.cpp", alone)];
    for standard in ["c++17", "c++20", "c++23"] {
        let run = within("8", "chain-steps", standard, &main, &extra, 4);
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        let stays = rows(control(&run.summary), "stays").iter();
        let took: Vec<_> = stays.map(|stay| get_u64(stay, "judgments").unwrap()).collect();
        assert_eq!((took, passes(&run)), (vec![2, 2, 2], 8));
        let causes = causes(&run.root, &run.summary);
        assert_eq!(causes[..2], ["diagnostic: legacy::f0()", "diagnostic: legacy::f1()"]);
        assert!(causes[2].contains("all that m.cpp reads: "), "{causes:?}");
        assert!(run.patch.contains("+int n() { return ::acme::k(); }"), "{}", run.patch);
        assert_eq!(run.side("movers").len(), 1);
        let run = within("3", "chain-steps-3", standard, &main, &extra, 4);
        assert_eq!(run.stop(), "budget_exhausted", "{:?}", run.summary);
        assert!(run.patch.is_empty() && passes(&run) == 3, "{}", run.patch);
    }
}

/// `b.cpp` has its first error after the first stay, which is for `m.cpp`. It
/// goes alone all the same: the errors in `g` and `h` follow from it.
#[test]
fn wp636_the_first_error_goes_alone_for_each_reader() {
    let _back_out = back_out::back_out();
    let own = "#pragma once\nnamespace legacy { int f0(); }\n";
    let dep = format!("{ONLY}#define C0() f0()\n");
    let main = "#include \"dep/dep.h\"
#include \"f0.h\"
namespace legacy { int f0() { return K(); } }
int b();
int main() { return legacy::f0() + b(); }
";
    let b = "#include \"dep/dep.h\"
#include \"f0.h\"
namespace legacy { struct W { using type = decltype(C0()); };
int g() { return W::type{} + 1; }
int h() { W::type t = 2; return t; } }
int b() { return legacy::g() + legacy::h(); }
";
    let extra = [("dep/dep.h", &*dep), ("f0.h", own), ("b.cpp", b)];
    for standard in ["c++17", "c++20", "c++23"] {
        let run = run("each", standard, main, &extra, 4);
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        let stays = ["diagnostic: legacy::f0()", "diagnostic: legacy::W"];
        assert_eq!(causes(&run.root, &run.summary), stays);
        assert_eq!(run.side("movers").len(), 2);
    }
}

/// The finding is for a member of the unnamed union and names no unit that
/// moves. Its place is in `C`, so `C` stays and not the whole file.
#[test]
fn wp636_a_finding_inside_a_class_keeps_that_class_alone() {
    let _back_out = back_out::back_out();
    let dep = "#pragma once
namespace legacy { struct B { char c[4]; }; }
namespace acme { struct B { char c[5]; }; }
#define SIZE() ((int)sizeof(B))
";
    let main = "#include \"dep/dep.h\"
namespace legacy { struct C { union { char c[SIZE()]; }; };
int f() { return (int)sizeof(C); } inline int other() { return 3; } }
int main() { return legacy::f() + legacy::other(); }
";
    for standard in ["c++17", "c++20", "c++23"] {
        let run = run("inside", standard, main, &[("dep/dep.h", dep)], 7);
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        assert_eq!(causes(&run.root, &run.summary), ["finding: legacy::C"]);
        assert_eq!(run.side("movers").len(), 2);
    }
}

/// The first error is the one that was reported first, not the one in the file
/// whose name comes first. `S` loses its base in the header, so its users in
/// `m.cpp` have errors too. Only `S` stays, whatever the header is called.
#[test]
fn wp636_the_first_error_does_not_depend_on_the_name_of_a_file() {
    let _back_out = back_out::back_out();
    for standard in ["c++17", "c++20", "c++23"] {
        for (header, more, moved) in [("a.h", "", 3), ("z.h", "", 3), ("z.h", UNRELATED, 4)] {
            let owned = format!(
                "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy {{ struct S : TYPE() {{}}; {more} }}\n"
            );
            let last = if more.is_empty() { "" } else { " + legacy::unrelated() - 2" };
            let main = format!(
                "#include \"{header}\"
namespace legacy {{
int f(S s) {{ return s.v; }}
int g(S s) {{ return s.v + 1; }}
int h(S s) {{ return s.v + 2; }}
}}
int main() {{ return legacy::f({{}}) + legacy::g({{}}) + legacy::h({{}}){last}; }}
"
            );
            let tag = format!("name-{moved}-{header}");
            let run = run(&tag, standard, &main, &[(header, &owned), ("dep/dep.h", ONLY)], 6);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            assert_eq!(causes(&run.root, &run.summary), ["diagnostic: legacy::S"], "{tag}");
            assert_eq!(run.side("movers").len(), moved, "{tag}");
        }
    }
}

/// An error causes others: the alias has no type, so its users have errors
/// too. Only the alias stays.
#[test]
fn wp636_an_error_that_another_one_causes_keeps_nothing_back() {
    let _back_out = back_out::back_out();
    let main = "#include \"dep/dep.h\"
namespace legacy { struct W { using type = TYPE(); };
int g() { return W::type{}.v; }
int h() { W::type t; return t.get(); } }
int main() { return legacy::g() + legacy::h(); }
";
    for standard in ["c++20", "c++23"] {
        let run = run("caused", standard, main, &[("dep/dep.h", ONLY)], 2);
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        assert_eq!(causes(&run.root, &run.summary), ["diagnostic: legacy::W"]);
        assert_eq!(run.side("movers").len(), 2);
    }
}

/// The errors of the users have places of their own. They are still caused by
/// the first one, which is in the text of the alias. The search with all
/// proposals ends at the same six movers.
#[test]
fn wp636_the_users_of_a_type_that_is_lost_do_not_stay_for_their_own_errors() {
    let _back_out = back_out::back_out();
    let users: String = (0..6)
        .fold(String::new(), |all, i| all + &format!("int f{i}(T t) {{ return t.v + {i}; }}\n"));
    let calls: Vec<_> = (0..6).map(|i| format!("legacy::f{i}({{}})")).collect();
    let main = format!(
        "#include \"h.h\"\nnamespace legacy {{\n{users}}}\nint main() {{ return {}; }}\n",
        calls.join(" + ")
    );
    let owned = "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy { using T = TYPE(); }\n";
    let extra = [("h.h", owned), ("dep/dep.h", ONLY)];
    for standard in ["c++17", "c++20", "c++23"] {
        let run = run("users", standard, &main, &extra, 21);
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        assert_eq!(causes(&run.root, &run.summary), ["diagnostic: legacy::T"]);
        let flags = [&*format!("-std={standard}")];
        let tag = format!("wp636-readers-users-ladders-{standard}");
        let ladders = migrate_limited("40", &flags, &tag, &main, &extra, "", &["--site-ladders"]);
        same_value(standard, &ladders.root, &ladders.summary, 21);
        assert_eq!(run.side("movers").len(), 6);
        assert_eq!(run.side("movers"), ladders.side("movers"));
    }
}

/// STATED LIMIT, not wanted behaviour. With a second cause in the file, the
/// users of the alias stay with it, although the alias would be enough.
#[test]
fn wp636_limit_after_the_first_error_the_errors_that_others_cause_count_too() {
    let _back_out = back_out::back_out();
    let main = "#include \"dep/dep.h\"
namespace legacy { int first() { return K(); }
struct W { using type = TYPE(); };
int g() { return W::type{}.v; }
int h() { W::type t; return t.get(); }
int unrelated() { return 2; } }
int main() { return legacy::first() + legacy::g() + legacy::h() + legacy::unrelated(); }
";
    for standard in ["c++20", "c++23"] {
        let run = run("two-causes", standard, main, &[("dep/dep.h", ONLY)], 5);
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        let all = "diagnostic: legacy::W; diagnostic: legacy::g(); diagnostic: legacy::h()";
        assert_eq!(causes(&run.root, &run.summary), ["diagnostic: legacy::first()", all]);
        assert_eq!(run.side("movers").len(), 1);
    }
}

/// `--judge-rounds` is the budget of the run: the second search has what the
/// first one left. The report counts the judgments of both. Only one is left,
/// so it is for the last stay.
#[test]
fn wp636_two_searches_share_one_budget_and_one_count() {
    let _back_out = back_out::back_out();
    for standard in ["c++20", "c++23"] {
        let main = functions(3);
        let run = within("2", "budget", standard, &main, &[("dep/dep.h", ONLY)], 5);
        assert_eq!(run.stop(), "base_verified", "{:?}", run.summary);
        assert!(run.patch.is_empty(), "{}", run.patch);
        assert_eq!(
            causes(&run.root, &run.summary),
            ["diagnostic: use of undeclared identifier 'only': all that m.cpp reads: \
              legacy::f0(); legacy::f1(); legacy::f2(); legacy::unrelated()"]
        );
        let control = control(&run.summary);
        assert_eq!(get_u64(control, "judgments"), Some(1));
        assert_eq!(get_u64(&rows(control, "stays")[0], "judgments"), Some(1));
        assert_eq!(passes(&run), 2);
    }
}

/// A script that reads only the summary sees that an image was rejected, by
/// which reader, for which row, and what stayed for it. That is so if nothing
/// is left to publish, which ends like a run with nothing to do, and if
/// the rest is published. At an invocation the name stays, and no file (WP-898).
#[test]
fn wp636_the_summary_names_the_rejection_that_a_stay_answers() {
    let _back_out = back_out::back_out();
    let alone = format!("{CALLER}int main() {{ return CALL(); }}\n");
    let beside = format!("{CALLER}int n();\nint main() {{ return CALL() + n(); }}\n");
    let lost = format!("diagnostic: {LOST}");
    let extra = [("h.h", OWN), ("dep/dep.h", CALL), ("n.cpp", ALONE)];
    for standard in ["c++17", "c++20", "c++23"] {
        for (name, main, extra, stop, movers, value) in [
            ("fields-none", &alone, &extra[..2], "base_verified", 0, 2),
            ("fields-rest", &beside, &extra, "refusal_free", 2, 5),
            ("fields-none-bare", &alone, &extra[..2], "base_verified", 0, 2),
            ("fields-rest-bare", &beside, &extra, "refusal_free", 2, 5),
        ] {
            let bare = name.ends_with("-bare");
            let mut extra = extra.to_vec();
            let text = if bare { BARE } else { CALL };
            extra[1].1 = text;
            let main = &if bare { main.replace("CALL()", "CALL") } else { main.clone() };
            let run = run(name, standard, main, &extra, value);
            let summary = &run.summary;
            assert_eq!(run.stop(), stop, "{name}: {summary:?}");
            assert_eq!(run.side("movers").len(), movers, "{name}");
            assert_eq!(rows(summary, "changed_files").is_empty(), movers == 0, "{name}");
            let [stay] = rows(control(summary), "stays") else { panic!("{summary:?}") };
            let file = run.root.join("src/m.cpp");
            let file = file.to_str().unwrap();
            let [unit] = rows(stay, "units") else { panic!("{stay:?}") };
            assert_eq!(
                ["name", "reason"].map(|key| get_str(unit, key).unwrap()),
                ["legacy::h()", if bare { "inputs" } else { "refuted_name" }]
            );
            if bare {
                let [of] = rows(stay, "files") else { panic!("{stay:?}") };
                assert_eq!(
                    ["main", "reason", "why"].map(|key| get_str(of, key).unwrap()),
                    [file, "inputs", &lost]
                );
                assert_eq!(get_u64(of, "held"), Some(1));
            } else {
                assert!(rows(stay, "files").is_empty(), "{stay:?}");
            }
            let why = stay.get("unpublished").unwrap();
            assert_eq!(why.get("publishable"), Some(&Value::Bool(false)));
            let [reader] = rows(why, "readers") else { panic!("{stay:?}") };
            assert_eq!(get_str(reader, "main"), Some(file));
            let [row] = rows(reader, "rows") else { panic!("{reader:?}") };
            // An id with the path of the scratch in it.
            assert!(Digest::from_hex(get_str(row, "row").unwrap()).is_some(), "{row:?}");
            assert_eq!(get_str(row, "reason"), Some("diagnostic"));
            let evidence = row.get("evidence").unwrap();
            assert_eq!(get_str(evidence, "message"), Some(LOST));
            // The name in the macro, and the use of the macro.
            let dep = run.root.join("src/dep/dep.h");
            let want = [(dep.to_str().unwrap(), text.find("legacy")), (file, main.find("CALL"))];
            let want = &want[..if bare { 1 } else { 2 }];
            let sites = rows(evidence, "sites");
            assert_eq!(sites.len(), want.len(), "{row:?}");
            for (site, &(path, at)) in sites.iter().zip(want) {
                assert_eq!(get_str(site, "path"), Some(path));
                assert_eq!(get_u64(site, "lo"), at.map(|at| at as u64), "{site:?}");
            }
        }
    }
}

/// The lines about the judged control that the run printed.
fn said(run: &Run) -> String {
    let text = fs::read_to_string(run.root.join("stdout")).unwrap();
    let ours = |l: &&str| ["judged control:", "first rejected"].iter().any(|s| l.starts_with(s));
    let lines: Vec<_> = text.lines().filter(ours).collect();
    lines.join("\n").replace(run.root.join("src").to_str().unwrap(), "")
}

/// A run that writes nothing does not print that it published. The reader is
/// named with the cause if its file is what stays, and with the kind of its
/// first row if a unit is. A run with nothing to move has no reader to name.
#[test]
fn wp636_a_run_that_writes_nothing_does_not_print_published() {
    let _back_out = back_out::back_out();
    let name = format!("{CALLER}int main() {{ return CALL(); }}\n");
    let file = name.replace("CALL()", "CALL");
    let unit = "#include \"dep/dep.h\"\nnamespace legacy { int f() { return K() + 1; } }
int main() { return legacy::f(); }\n";
    let nothing = "#include \"dep/dep.h\"\nint main() { return legacy::only() + 1; }\n";
    let extra = [("h.h", OWN), ("dep/dep.h", BARE), ("dep/dep.h", ONLY)];
    let call = [("h.h", OWN), ("dep/dep.h", CALL)];
    for standard in ["c++20", "c++23"] {
        for (name, main, extra, lines) in [
            (
                "said-file",
                &*file,
                &extra[..2],
                "judged control: nothing to publish, 1 judgment(s)
first rejected /m.cpp: diagnostic: use of undeclared identifier 'legacy'",
            ),
            (
                "said-name",
                &name,
                &call,
                "judged control: nothing to publish, 1 judgment(s)
first rejected /m.cpp: diagnostic",
            ),
            (
                "said-unit",
                unit,
                &extra[2..],
                "judged control: nothing to publish, 1 judgment(s)
first rejected /m.cpp: diagnostic",
            ),
            (
                "said-nothing",
                nothing,
                &extra[2..],
                "judged control: nothing to publish, 1 judgment(s)",
            ),
        ] {
            let run = run(name, standard, main, extra, 2);
            assert_eq!(said(&run), lines, "{name}");
            assert_eq!(run.stop(), "base_verified", "{name}: {:?}", run.summary);
            assert_eq!(get_str(control(&run.summary), "stop"), Some("published"), "{name}");
        }
    }
}

/// Of several passes the lines are about the one that is published. The last
/// one here has nothing to move any more, and that is not said of the run.
#[test]
fn wp636_a_pass_with_nothing_to_move_does_not_hide_the_published_one() {
    let _back_out = back_out::back_out();
    let main = "#include \"dep/dep.h\"
namespace legacy { int f() { return K(); } int g() { return 1; } }
int main() { return legacy::f() + legacy::g(); }\n";
    let options = ["--judged-control", "--passes", "3"];
    let extra = [("dep/dep.h", ONLY)];
    for standard in ["c++20", "c++23"] {
        let flags = [&*format!("-std={standard}")];
        let tag = format!("wp636-readers-passes-{standard}");
        let run = migrate_limited("40", &flags, &tag, main, &extra, "", &options);
        same_value(standard, &run.root, &run.summary, 2);
        kept_by_the_ledger(&run.summary, &[]);
        let passes = rows(&run.summary, "passes");
        let states: Vec<_> = passes.iter().map(|pass| get_str(pass, "state").unwrap()).collect();
        assert_eq!(states, ["banked", "no_advance"]);
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        assert_eq!(said(&run), "judged control: published, 1 judgment(s)");
        assert_eq!(run.side("movers").len(), 1);
    }
}
