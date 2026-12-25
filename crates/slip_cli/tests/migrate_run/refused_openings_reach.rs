//! WP-726 (`spec/landed/migrate/WP-726.md`). A function stays with its opening,
//! and one of its parameter types moves. Argument-dependent lookup no longer
//! finds the function then. If a judgment refutes the image, that type stays,
//! and the rest still moves. If nothing calls the function like that, no
//! judgment refutes the image and the type moves.
//!
//! Each program returns 3, built with Clang and with GCC, before the run and in
//! what it publishes.
use super::refused_openings::{ENGINE, FN, Files, LADDERS, STANDARDS, header, run};
use super::wp630_known_base::both_gcc;
use super::wp636_stays::stays;

const FRAG: &str = "#pragma once\nnamespace legacy {\nstruct Frag {\n  int a = 1;\n};\n}\n";
const EQUAL: &str = "inline bool operator==(const Frag &a, const Frag &b) { return a.a == b.a; }\n";
const PICK: &str = "inline int pick(const Frag &) { return 3; }\n";
/// Only argument-dependent lookup finds the function that these call.
const COMPARE: &str = "#include <optional>
#include <tuple>
int main() {
  std::optional<legacy::Frag> a(legacy::Frag{}), b(a);
  return std::tie(a) == std::tie(b) ? 3 : 1;
}
";
const ASK: &str = "namespace other {
inline int pick(...) { return 1; }
template <class T> int ask(const T &t) { return pick(t); }
}
int main() { return other::ask(legacy::Frag{}); }
";
const NOT_CALLED: &str = "int main() { return legacy::Frag{}.a + 2; }\n";

const FRAG_STAYS: (&str, &str) = ("legacy::Frag", "adl_reach_lost");

/// `a.h` holds `function` beside a class that stays. If the table comes before
/// that opening, the opening cannot be cut and keeps its text.
fn program(function: &str, main: &str, table_first: bool) -> Files {
    let mut files = header(&[FN, function].concat(), true);
    let kind = "#include \"kind.h\"\n";
    let frag = "#include \"frag.h\"\n";
    let first = if table_first { [kind, frag].concat() } else { frag.into() };
    files[0].1 = files[0].1.replace(kind, &first);
    let last = if table_first { "" } else { kind };
    files.extend([("frag.h", FRAG.into()), ("m.cpp", format!("#include \"a.h\"\n{last}{main}"))]);
    files
}

/// The engine makes these stay, each for its reason after a judgment, and
/// publishes `engine`. The ladders have no such step and publish `ladders`.
fn ends(tag: &str, files: &Files, kept: &[(&str, &str)], engine: &[&str], ladders: &[&str]) {
    let gcc = both_gcc();
    let kept: Vec<_> =
        kept.iter().map(|&(name, reason)| (vec![name], reason, vec!["m.cpp"])).collect();
    for standard in STANDARDS {
        let ran = run(tag, files, standard, ENGINE, &gcc);
        assert_eq!(stays(&ran.summary), kept, "{tag} {standard}");
        assert_eq!(ran.stop(), "refusal_free", "{tag} {standard}");
        assert_eq!(ran.published(files), engine, "{tag} {standard}");
        let ran = run(tag, files, standard, LADDERS, &gcc);
        assert_eq!(ran.published(files), ladders, "{tag} {standard}");
    }
}

/// An `optional` compares two objects of `Frag`. With `Frag` moved it finds no
/// `operator==`, and the image does not compile.
#[test]
fn a_type_stays_with_the_operator_that_a_library_finds_through_it() {
    let files = program(EQUAL, COMPARE, true);
    ends("reach-equal", &files, &[FRAG_STAYS], &["kind.h"], &[]);
}

/// With `Frag` moved the call finds another function. The image compiles, and
/// the comparison refutes it.
#[test]
fn a_type_stays_with_the_function_that_another_would_replace() {
    let files = program(PICK, ASK, true);
    ends("reach-other", &files, &[FRAG_STAYS], &["kind.h"], &[]);
}

/// The table comes after the opening, which is cut. All of it moves.
#[test]
fn a_type_moves_with_the_operator_out_of_an_opening_that_is_cut() {
    let all = ["a.h", "frag.h", "kind.h", "m.cpp"];
    ends("reach-cut", &program(EQUAL, COMPARE, false), &[], &all, &all);
}

/// The operator stays, but nothing calls it. No judgment refutes the image.
#[test]
fn a_type_moves_away_from_an_operator_that_nothing_calls() {
    let all = ["a.h", "frag.h", "kind.h", "m.cpp"];
    ends("reach-none", &program(EQUAL, NOT_CALLED, true), &[], &all, &all);
}

/// `u.h` holds `text` in one opening, and `main` is the main file.
fn with_header(text: &str, main: &str) -> Files {
    let mut files = program(EQUAL, "", true);
    files.retain(|f| f.0 != "m.cpp");
    let text = format!(
        "#pragma once\n#include <optional>\n#include <tuple>\n#include \"a.h\"\n\
         namespace legacy {{\n{text}}}\n"
    );
    files.extend([("u.h", text), ("m.cpp", format!("#include \"u.h\"\n{main}"))]);
    files
}

/// A class that moves makes the call. The error is in its member, but the class
/// need not stay.
#[test]
fn a_class_moves_whose_member_calls_an_operator_that_stays() {
    let user = "class User {
  std::optional<Frag> f{Frag{}};
public:
  bool same() const { return std::tie(f) == std::tie(f); }
};
";
    let main = "int main() { return legacy::User().same() ? 3 : 1; }\n";
    let rest = ["kind.h", "m.cpp", "u.h"];
    ends("reach-caller", &with_header(user, main), &[FRAG_STAYS], &rest, &[]);
}

/// The program of the next two tests. `Frag` is the first type to stay, and the
/// reader is rejected again for `use`.
fn two_causes() -> Files {
    let user = "inline int use() { return MADE().n; }\n";
    let main = "int main() { return legacy::Frag{}.a + legacy::use(); }\n";
    with_header(user, main)
}

/// KNOWN LIMIT, not wanted behaviour. A macro of the read-only header names a
/// class that stays, so its user has to stay. Nothing calls the operator, but
/// the plan has it as one that `Frag` could reach, and `Frag` stays first. That
/// cures nothing. `Frag` could move: only `Kind` does.
#[test]
fn known_limit_a_type_stays_for_a_rejection_that_has_another_cause() {
    let kept = [FRAG_STAYS, ("legacy::use()", "diagnostic")];
    ends("reach-other-cause", &two_causes(), &kept, &["kind.h"], &[]);
}

/// The budget has one judgment left after the first image (WP-636). So all that
/// the rejected reader reads stays at once, and what it does not read is
/// published. If `Frag` stayed alone, the budget would end with the rejection for
/// `use`, and nothing would be published.
#[test]
fn the_last_stay_of_the_budget_is_not_for_the_type_alone() {
    let mut files = two_causes();
    files.push(("other.cpp", "namespace legacy {\nint other() { return 0; }\n}\n".into()));
    let options = ["--judged-control", "--judge-rounds", "2"];
    let gcc = both_gcc();
    for standard in STANDARDS {
        let ran = run("reach-last", &files, standard, &options, &gcc);
        let kept = stays(&ran.summary);
        let [(units, "inputs", mains)] = &kept[..] else { panic!("{standard}: {kept:?}") };
        assert!(units.contains(&"legacy::Frag") && units.contains(&"legacy::use()"), "{units:?}");
        assert_eq!(mains[..], ["m.cpp"], "{standard}");
        assert_eq!(ran.stop(), "refusal_free", "{standard}");
        assert_eq!(ran.published(&files), ["other.cpp"], "{standard}");
    }
}
