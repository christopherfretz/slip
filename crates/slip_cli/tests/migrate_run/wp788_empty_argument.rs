//! WP-788. A macro of an owned file writes a namespace before a name that `##`
//! makes from an argument, and one call leaves the argument empty: clang's
//! `case tok::kw_##NAME:` under `CASE(, 9)`. No token is pasted there. The name
//! ends where the `##` chain of the definition ends, as in the other calls.
use super::wp571_split::{Run, migrate_limited};
use super::wp636_stays::same_value;

/// The destination has a function that the root has too. It stays, so the root
/// is not renamed as a whole, and a directive cannot stand for the qualifier.
const DEP: &str = "#pragma once
namespace acme { struct Dense { int d; };
inline int size(Dense x) { return x.d; } inline int stayer() { return 2; } }\n";
const TOK: &str = "enum Kind { unknown, kw_alpha, kw_beta, kw_ };";
const CASE: &str = "#define CASE(NAME, V) case tok::kw_##NAME: return V;\n";
const SUM: &str = "inline int sum(int a, int b = 0) { return a + b; }\n";
const BOTH: &str = "CASE(alpha, 3) CASE(, 9)";
/// `kw_alpha` has 3 and `kw_` has 9 in each program that has both.
const SCORE: &str = "f(tok::kw_alpha) + 2 * f(tok::kw_)";

/// One reader: the macros, the calls in its `switch`, and what `main` returns.
#[derive(Clone, Copy)]
struct Program {
    name: &'static str,
    macros: &'static str,
    calls: &'static str,
    score: &'static str,
    value: i32,
}

const fn both(name: &'static str, macros: &'static str, calls: &'static str) -> Program {
    Program { name, macros, calls, score: SCORE, value: 21 }
}

/// One call pastes the whole chain, and one has an empty argument.
const BESIDE_A_NAMED_CALL: &[Program] = &[
    both("first", CASE, BOTH),
    both(
        "last",
        "#define CASE(V, NAME) case tok::kw_##NAME: return V;\n",
        "CASE(3, alpha) CASE(9, )",
    ),
    both(
        "middle",
        "#define CASE(A, NAME, B) case tok::kw_##NAME: return A + B;\n",
        "CASE(1, alpha, 2) CASE(4, , 5)",
    ),
    both("comment", CASE, "CASE(alpha, 3) CASE(/*Empty*/, 9)"),
    both(
        "two",
        "#define CASE(N, M, V) case tok::kw_##N##M: return V;\n",
        "CASE(al, pha, 3) CASE(, , 9)",
    ),
    both(
        "stringized",
        "#define CASE(N, V) case tok::kw_##N: return V * int(sizeof(#N)) / int(sizeof(#N));\n",
        BOTH,
    ),
    both(
        "nested",
        "#define CASE(NAME, V) case tok::kw_##NAME: return V;\n#define OUTER(N, V) CASE(N, V)\n",
        "OUTER(alpha, 3) OUTER(, 9)",
    ),
    both(
        "variadic",
        "#define CASE(V, ...) case tok::kw_##__VA_ARGS__: return V;\n",
        "CASE(3, alpha) CASE(9, )",
    ),
    both(
        "comma-paste",
        "#define CASE(N, V, ...) case tok::kw_##N: return sum(V, ##__VA_ARGS__);\n",
        "CASE(alpha, 1, 2) CASE(, 9)",
    ),
    both(
        "va-opt",
        "#define CASE(N, V, ...) case tok::kw_##N: return sum(V __VA_OPT__(,) __VA_ARGS__);\n",
        "CASE(alpha, 1, 2) CASE(, 9)",
    ),
    both(
        "va-opt-pasted",
        "#define CASE(V, ...) case tok::kw_ ## __VA_OPT__(alpha): return V;\n",
        "CASE(3, 1) CASE(9)",
    ),
    both("owned-header", "#include \"m.h\"\n", BOTH),
    both(
        "included-twice",
        "#define X(N, V) + int(tok::kw_##N) * V * 0\nstatic const int none = 0\n#include \"x.def\"\n;\n",
        "\n#define X(N, V) case tok::kw_##N: return V + none;\n#include \"x.def\"\n",
    ),
];

/// No call of the reader pastes the whole chain, or the name that is left when
/// an argument is empty is not a token of the macro.
const WITHOUT_A_WHOLE_PASTE: &[Program] = &[
    Program { score: "f(tok::kw_)", value: 9, ..both("only-empty", CASE, "CASE(, 9)") },
    Program {
        score: "f(tok::kw_)",
        value: 9,
        ..both("empty-before", "#define CASE(N, V) case tok::N##kw_: return V;\n", "CASE(, 9)")
    },
    Program {
        score: "f(tok::kw_alpha) + 2 * f(tok::kw_beta)",
        ..both(
            "shorter",
            "#define CASE(N, M, V) case tok::kw_##N##M: return V;\n",
            "CASE(al, pha, 3) CASE(beta, , 9)",
        )
    },
    both(
        "argument-left",
        "#define CASE(N, M, V) case tok::N##M: return V;\n",
        "CASE(kw_al, pha, 3) CASE(kw_, , 9)",
    ),
];

const BETA: &str = "f(tok::kw_alpha) + 2 * f(tok::kw_beta)";

/// The controls, and forms with `__VA_OPT__` beside `##`: one that has the
/// qualifier in the group, and ones where two names end at one place.
const PUBLISHED: &[Program] = &[
    Program { score: BETA, ..both("named", CASE, "CASE(alpha, 3) CASE(beta, 9)") },
    Program {
        score: BETA,
        ..both(
            "named-two",
            "#define CASE(N, M, V) case tok::kw_##N##M: return V;\n",
            "CASE(al, pha, 3) CASE(be, ta, 9)",
        )
    },
    Program {
        score: BETA,
        ..both(
            "named-arguments",
            "#define CASE(N, M, V) case tok::N##M: return V;\n",
            "CASE(kw_al, pha, 3) CASE(kw_be, ta, 9)",
        )
    },
    Program {
        score: BETA,
        ..both(
            "qualifier-in-the-group",
            "#define CASE(N, ...) case __VA_OPT__(tok::kw_) ## N: return __VA_ARGS__;\n",
            "CASE(alpha, 3) CASE(beta, 9)",
        )
    },
    Program {
        score: "f(tok::kw_alpha)",
        value: 3,
        ..both(
            "two-names",
            "#define CASE(N, V, ...) case tok::kw_ ## __VA_OPT__(alpha + 0 * tok::kw_) ## N: return V;\n",
            "CASE(beta, 3, 1)",
        )
    },
    Program {
        score: "f(tok::kw_alpha)",
        value: 3,
        ..both(
            "two-entities",
            "#define CASE(N, V, ...) case tok::kw_ ## __VA_OPT__(alpha + 0 * tik::kw_) ## N: return V;\n",
            "CASE(alpha, 3, 1)",
        )
    },
];

/// The namespace `other` has a `tok` of its own, and one call is in it.
const OTHER: &str =
    "namespace other { namespace tok { enum Kind { unknown, kw_alpha = 5, kw_ = 6 }; }
static int g(int k) { switch (k) { CALL default: return 1; } } }\n";

fn header(rest: &str) -> String {
    format!(
        "#pragma once\nnamespace legacy {{ namespace tok {{ {TOK} }}
namespace tik {{ enum Kind {{ none, kw_alpha }}; }}
inline int stayer() {{ return 1; }} }}
namespace acme {{ struct Resident {{ int r; }}; }}\n{rest}"
    )
}

fn reader(p: &Program, behind: &str) -> String {
    format!(
        "#include \"dep/d.h\"\n#include \"a.h\"\n{SUM}using namespace legacy;\n{}\
         static int f(int k) {{\n  switch (k) {{\n  {}\n  default: return 0;\n  }}\n}}\n{behind}\
         int main() {{ return {}; }}\n",
        p.macros, p.calls, p.score
    )
}

fn migrate(tag: &str, mode: &str, standard: &str, main: &str, extra: &[(&str, &str)]) -> Run {
    let (rounds, option) =
        if mode == "engine" { ("40", "--judged-control") } else { ("20", "--site-ladders") };
    let tag = format!("wp788-{tag}-{mode}-{standard}");
    let options = ["--closed-world", option];
    migrate_limited(rounds, &[&format!("-std={standard}")], &tag, main, extra, "", &options)
}

/// Runs the program in both modes at both standards. `ends` is how the engine
/// and the ladders end. `moved` publishes the respelled macro. `held` is an
/// image in which the enumeration and the macro stay as they were, or none.
fn ends(tag: &str, main: &str, extra: &[(&str, &str)], ends: [&str; 2], value: i32) -> Vec<Run> {
    let header = header("");
    let calls = "X(alpha, 3)\nX(, 9)\n#undef X\n";
    let mut files = vec![("dep/d.h", DEP), ("a.h", &*header), ("m.h", CASE), ("x.def", calls)];
    files.retain(|(path, _)| main.contains(path) && !extra.iter().any(|(p, _)| p == path));
    files.extend(extra);
    let (mut runs, mut wrong) = (Vec::new(), Vec::new());
    for standard in ["c++20", "c++23"] {
        for (mode, end) in ["engine", "ladders"].into_iter().zip(ends) {
            let run = migrate(tag, mode, standard, main, &files);
            let at = format!("{tag} {mode} {standard}");
            let left = !run.patch.contains("::acme::tok::");
            let seen = match (run.stop(), left) {
                ("refusal_free" | "base_verified", true) => "held",
                ("refusal_free", false) => "moved",
                (stop, _) => stop,
            };
            if seen != end {
                wrong.push(format!("{at}: {seen}, not {end}\n{}", run.patch));
            }
            same_value(standard, &run.root, &run.summary, value);
            runs.push(run);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    runs
}

const STAYS: [&str; 2] = ["held"; 2];
const MOVES: [&str; 2] = ["moved"; 2];

/// The qualifier is respelled, and nothing beside it in the macro.
fn respelled(programs: &[Program]) {
    for p in programs {
        for run in ends(p.name, &reader(p, ""), &[], MOVES, p.value) {
            for line in p.macros.lines().chain(p.calls.lines()).chain(CASE.lines()) {
                let new = line.replace("tok::", "::acme::tok::").replace("tik::", "::acme::tik::");
                let there = run.patch.contains(&format!("-{line}\n"));
                let written = run.patch.contains(&format!("+{new}\n"));
                assert_eq!(there, written, "{}: {line}\n{}", p.name, run.patch);
                let mine = !p.macros.contains("m.h") && line != CASE.trim_end();
                assert!(there || !mine || new == line, "{}: {line}\n{}", p.name, run.patch);
            }
        }
    }
}

#[test]
fn wp788_an_empty_argument_beside_a_named_one_is_published() {
    respelled(BESIDE_A_NAMED_CALL);
}

#[test]
fn wp788_a_reader_without_a_whole_paste_is_published() {
    respelled(WITHOUT_A_WHOLE_PASTE);
}

#[test]
fn wp788_the_forms_without_an_empty_argument_are_published() {
    respelled(PUBLISHED);
}

/// Two readers of one macro. One has only empty calls, or a `tok` of its own.
fn two_readers(calls: [&str; 2], other: bool) -> (String, String) {
    let [mine, theirs] = calls;
    let main = format!(
        "#include \"dep/d.h\"\n#include \"a.h\"\n#include \"m.h\"\nusing namespace legacy;\n\
         int g(int);\nstatic int f(int k) {{ switch (k) {{ {mine} default: return 0; }} }}\n\
         int main() {{ return f(1) + 2 * g(3); }}\n"
    );
    let opened = if other {
        format!("namespace alt {{ namespace tok {{ {TOK} }} }}\nusing namespace alt;\n")
    } else {
        "#include \"a.h\"\nusing namespace legacy;\n".to_owned()
    };
    let second = format!(
        "#include \"dep/d.h\"\n#include \"m.h\"\n{opened}\
         int g(int k) {{ switch (k) {{ {theirs} default: return 0; }} }}\n"
    );
    (main, second)
}

/// The first reader pastes the whole chain, the second only has empty calls.
#[test]
fn wp788_two_readers_with_and_without_an_empty_argument_agree() {
    let (main, second) = two_readers(["CASE(alpha, 3)", "CASE(, 9)"], false);
    ends("split", &main, &[("n.cpp", &second)], MOVES, 21);
    let second = second.replace("CASE(, 9)", "CASE(beta, 9)").replace("g(int k)", "g(int k0)");
    let second = second.replace("switch (k)", "switch (k0 - 1)");
    ends("split-named", &main, &[("n.cpp", &second)], MOVES, 21);
}

/// STAYS REFUSED: for the second reader the macro names another entity.
///
/// LIMIT: with a name in each call the qualifier is respelled for the first
/// reader, the second is rejected there, and it reads nothing that moves. So
/// nothing is left to hold back, and the engine ends as `rejected`.
#[test]
fn wp788_a_macro_whose_readers_disagree_is_not_published() {
    let (main, second) = two_readers(["CASE(alpha, 3) CASE(, 5)", "CASE(, 9)"], true);
    ends("disagree", &main, &[("n.cpp", &second)], STAYS, 21);
    let (main, second) = two_readers(["CASE(alpha, 3) CASE(beta, 5)", "CASE(, 9)"], true);
    let second = second.replace("CASE(, 9)", "CASE(alpha, 4) CASE(beta, 8)");
    let main = main.replace("g(3)", "g(1)");
    ends("disagree-named", &main, &[("n.cpp", &second)], ["rejected", "held"], 11);
}

/// STAYS REFUSED: one of the two calls names an entity of another namespace.
#[test]
fn wp788_a_call_that_names_another_entity_is_not_published() {
    let here = "f(tok::kw_alpha) + 2 * other::g(6)";
    for (theirs, p) in [
        ("CASE(, 9)", Program { score: here, ..both("empty-there", CASE, "CASE(alpha, 3)") }),
        (
            "CASE(alpha, 9)",
            Program {
                score: "f(tok::kw_) + 2 * other::g(5)",
                ..both("named-there", CASE, "CASE(, 3)")
            },
        ),
        (
            "CASE(, 9)",
            Program { score: here, ..both("both-here", CASE, "CASE(alpha, 3) CASE(, 4)") },
        ),
    ] {
        ends(p.name, &reader(&p, &OTHER.replace("CALL", theirs)), &[], STAYS, p.value);
    }
}

/// STAYS REFUSED: the destination has a `tok::kw_` beside the moved one.
#[test]
fn wp788_the_same_name_in_the_destination_is_not_published() {
    let dep = format!("{DEP}namespace acme {{ namespace tok {{ enum Dep {{ kw_ = 7 }}; }} }}\n");
    ends("destination", &reader(&BESIDE_A_NAMED_CALL[0], ""), &[("dep/d.h", &dep)], STAYS, 21);
}

/// The destination has a `tok` with other enumerators, and the full path is
/// right for each call, also where one stood in the destination and named that
/// `tok` before.
#[test]
fn wp788_a_tok_of_the_destination_with_other_names_is_no_clash() {
    let dep = format!("{DEP}namespace acme {{ namespace tok {{ enum Dep {{ other = 7 }}; }} }}\n");
    ends("other-name", &reader(&BESIDE_A_NAMED_CALL[0], ""), &[("dep/d.h", &dep)], MOVES, 21);
    let score = "f(tok::kw_alpha) + 2 * acme::g(7)";
    let p = Program { score, ..both("called-there", CASE, "CASE(alpha, 3)") };
    let there =
        "namespace acme { static int g(int k) { switch (k) { CASE(, 9) default: return 1; } } }\n";
    let own = header("").replace(", kw_ }", " }");
    let files = [("dep/d.h", &*dep.replace("other", "kw_")), ("a.h", &*own)];
    ends(p.name, &reader(&p, there), &files, MOVES, 21);
}

/// STAYS REFUSED, with an empty argument and without: the macro is in a
/// read-only file, and nothing is written there.
#[test]
fn wp788_a_read_only_macro_is_not_edited() {
    for (tag, calls, score) in
        [("read-only", BOTH, SCORE), ("read-only-named", "CASE(alpha, 3) CASE(beta, 9)", BETA)]
    {
        let p = Program { score, ..both(tag, "#include \"dep/m.h\"\n", calls) };
        ends(tag, &reader(&p, ""), &[("dep/m.h", CASE)], STAYS, 21);
    }
}
