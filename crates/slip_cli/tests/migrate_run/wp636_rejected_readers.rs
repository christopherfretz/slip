//! WP-636. What a rejected reader costs when no unit of its own can cure it,
//! and what the run costs when a reader has many errors.
use super::wp463_ladders::rows;
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::{causes, control, same_value, stays};
use super::*;
use std::collections::BTreeSet;

/// With the default budget. The program returns `value` before and after.
fn run(tag: &str, standard: &str, main: &str, extra: &[(&str, &str)], value: i32) -> Run {
    within("40", tag, standard, main, extra, value)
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
    run
}

/// The judgments of all searches of the run.
fn passes(run: &Run) -> usize {
    rows(&run.summary, "judge_passes").len()
}

const OWN: &str = "#pragma once\nnamespace legacy { inline int h() { return 2; } }\n";
const ALONE: &str = "namespace legacy { int solo() { return 1; } struct Alone { int v; }; }
int n() { return legacy::solo() + legacy::Alone{2}.v; }\n";

/// `n.cpp` shares nothing with `m.cpp`, whose use of `h` nobody can respell:
/// the name of an alias, and the text of a read-only macro. `h` is not in
/// `m.cpp`, so all that `m.cpp` reads stays, after a mover of its own has been
/// tried.
#[test]
fn wp636_a_rejected_reader_costs_what_it_reads_and_not_the_run() {
    let alias =
        "#include \"h.h\"\nnamespace L = legacy;\nint n();\nint main() { return L::h() + n(); }\n";
    let own = "#include \"h.h\"\nnamespace L = legacy;
namespace legacy { int mine() { return 0; } }\nint n();
int main() { return L::h() + legacy::mine() + n(); }\n";
    let by_macro = "#include \"h.h\"\n#include \"dep/dep.h\"\nint n();
int main() { return CALL() + n(); }\n";
    let dep = "#pragma once\n#define CALL() legacy::h()\n";
    let [expected, undeclared] =
        ["expected namespace name", "use of undeclared identifier 'legacy'"]
            .map(|why| format!("diagnostic: {why}: all that m.cpp reads: legacy::h()"));
    let mine = "diagnostic: expected namespace name: all of m.cpp: legacy::mine()".to_owned();
    for standard in ["c++17", "c++20", "c++23"] {
        for (name, main, then) in [
            ("alias", alias, vec![&expected]),
            ("own", own, vec![&mine, &expected]),
            ("macro", by_macro, vec![&undeclared]),
        ] {
            let extra = [("h.h", OWN), ("dep/dep.h", dep), ("n.cpp", ALONE)];
            let run = run(name, standard, main, &extra, 5);
            assert_eq!(run.stop(), "refusal_free", "{name}: {:?}", run.summary);
            assert_eq!(causes(&run.root, &run.summary).iter().collect::<Vec<_>>(), then, "{name}");
            assert_eq!(run.side("movers").len(), 2, "{name}");
            assert_eq!(passes(&run), then.len() + 1, "{name}");
        }
    }
}

/// The printed text has the file that holds back most first, whichever file
/// the run read first. Two that hold back the same are in the order of their
/// paths.
#[test]
fn wp636_the_file_that_holds_back_most_is_printed_first() {
    let header = |space: &str, count: usize| {
        let units = (0..count).map(|i| format!("inline int u{i}() {{ return 1; }} "));
        let units: String = units.collect();
        format!("#pragma once\nnamespace legacy {{ namespace {space} {{ {units}}} }}\n")
    };
    for (a, m) in [(1, 2), (2, 1), (1, 1)] {
        let [of_a, of_m] = [header("a", a), header("m", m)];
        let main = "#include \"m.h\"\nnamespace L = legacy;\nint a();\nint n();
int main() { return L::m::u0() + a() + n(); }\n";
        let other = "#include \"a.h\"\nnamespace L = legacy;\nint a() { return L::a::u0(); }\n";
        let extra = [("m.h", &*of_m), ("a.h", &*of_a), ("a.cpp", other), ("n.cpp", ALONE)];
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

/// The first error is the one that was reported first, not the one in the file
/// whose name comes first. `S` loses its base in the header, so its users in
/// `m.cpp` have errors too. Only `S` stays, whatever the header is called.
#[test]
fn wp636_the_first_error_does_not_depend_on_the_name_of_a_file() {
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
    let users: String =
        (0..6).map(|i| format!("int f{i}(T t) {{ return t.v + {i}; }}\n")).collect();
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
/// first one left. The report counts the judgments of both.
#[test]
fn wp636_two_searches_share_one_budget_and_one_count() {
    for standard in ["c++20", "c++23"] {
        let main = functions(3);
        let run = within("2", "budget", standard, &main, &[("dep/dep.h", ONLY)], 5);
        assert_eq!(run.stop(), "budget_exhausted", "{:?}", run.summary);
        assert!(run.patch.is_empty(), "{}", run.patch);
        assert_eq!(causes(&run.root, &run.summary), ["diagnostic: legacy::f0()"]);
        let control = control(&run.summary);
        assert_eq!(get_u64(control, "judgments"), Some(1));
        assert_eq!(get_u64(&rows(control, "stays")[0], "judgments"), Some(1));
        assert_eq!(passes(&run), 2);
    }
}

/// A script that reads only the summary sees that an image was rejected, by
/// which reader, for which row, and what stayed for it. That is so if nothing
/// is left to publish, which ends like a run with nothing to do, and if
/// the rest is published.
#[test]
fn wp636_the_summary_names_the_rejection_that_a_stay_answers() {
    let use_ = "#include \"h.h\"\nnamespace L = legacy;\n";
    let alone = format!("{use_}int main() {{ return L::h(); }}\n");
    let beside = format!("{use_}int n();\nint main() {{ return L::h() + n(); }}\n");
    for standard in ["c++17", "c++20", "c++23"] {
        for (name, main, extra, stop, movers, value) in [
            ("fields-none", &alone, &[("h.h", OWN)][..], "base_verified", 0, 2),
            ("fields-rest", &beside, &[("h.h", OWN), ("n.cpp", ALONE)], "refusal_free", 2, 5),
        ] {
            let run = run(name, standard, main, extra, value);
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
                ["legacy::h()", "inputs"]
            );
            let [of] = rows(stay, "files") else { panic!("{stay:?}") };
            assert_eq!(
                ["main", "reason", "why"].map(|key| get_str(of, key).unwrap()),
                [file, "inputs", "diagnostic: expected namespace name"]
            );
            assert_eq!(get_u64(of, "held"), Some(1));
            let why = stay.get("unpublished").unwrap();
            assert_eq!(why.get("publishable"), Some(&Value::Bool(false)));
            let [reader] = rows(why, "readers") else { panic!("{stay:?}") };
            assert_eq!(get_str(reader, "main"), Some(file));
            let [row] = rows(reader, "rows") else { panic!("{reader:?}") };
            // An id with the path of the scratch in it.
            assert!(Digest::from_hex(get_str(row, "row").unwrap()).is_some(), "{row:?}");
            assert_eq!(get_str(row, "reason"), Some("diagnostic"));
            let evidence = row.get("evidence").unwrap();
            assert_eq!(get_str(evidence, "message"), Some("expected namespace name"));
            let [site] = rows(evidence, "sites") else { panic!("{row:?}") };
            assert_eq!(get_str(site, "path"), Some(file));
            assert_eq!(get_u64(site, "lo"), main.find("legacy").map(|at| at as u64), "{site:?}");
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
    let file = "#include \"h.h\"\nnamespace L = legacy;\nint main() { return L::h(); }\n";
    let unit = "#include \"dep/dep.h\"\nnamespace legacy { int f() { return K() + 1; } }
int main() { return legacy::f(); }\n";
    let nothing = "#include \"dep/dep.h\"\nint main() { return legacy::only() + 1; }\n";
    let extra = [("h.h", OWN), ("dep/dep.h", ONLY)];
    for standard in ["c++20", "c++23"] {
        for (name, main, extra, lines) in [
            (
                "said-file",
                file,
                &extra[..1],
                "judged control: nothing to publish, 1 judgment(s)
first rejected /m.cpp: diagnostic: expected namespace name",
            ),
            (
                "said-unit",
                unit,
                &extra[1..],
                "judged control: nothing to publish, 1 judgment(s)
first rejected /m.cpp: diagnostic",
            ),
            (
                "said-nothing",
                nothing,
                &extra[1..],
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
        let passes = rows(&run.summary, "passes");
        let states: Vec<_> = passes.iter().map(|pass| get_str(pass, "state").unwrap()).collect();
        assert_eq!(states, ["banked", "no_advance"]);
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        assert_eq!(said(&run), "judged control: published, 1 judgment(s)");
        assert_eq!(run.side("movers").len(), 1);
    }
}
