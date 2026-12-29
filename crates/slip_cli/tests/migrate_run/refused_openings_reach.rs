//! WP-726 (`spec/landed/migrate/WP-726.md`). A function stays with its opening,
//! and one of its parameter types moves. Argument-dependent lookup no longer
//! finds the function then, and a judgment refutes the image.
//!
//! KNOWN LOSS in the programs that call such a function: if the type stayed too,
//! the rest could move. The engine and the ladders publish nothing. Each program
//! returns 3, built with Clang and with GCC.
use super::refused_openings::{ENGINE, FN, Files, LADDERS, ORDINARY, STANDARDS, header, run};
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

/// The ladders publish nothing. The ordinary mode keeps the type with `function`
/// and publishes the rest: `kind.h`, and the caller `first`. The engine makes
/// `first` stay, if there is one, for a diagnostic, and then all that `m.cpp`
/// reads, `function` and the type with it. Without `first` the file `m.cpp`
/// names the type, which stays alone, and `kind.h` is published (WP-934).
fn the_ladders_publish_nothing(tag: &str, files: &Files, first: Option<&str>, function: &str) {
    let gcc = both_gcc();
    for standard in STANDARDS {
        let ran = run(tag, files, standard, ENGINE, &gcc);
        let mut kept = stays(&ran.summary);
        if let Some(first) = first {
            assert_eq!(kept.remove(0), (vec![first], "diagnostic", vec!["m.cpp"]), "{standard}");
            let [(units, "inputs", mains)] = &mut kept[..] else { panic!("{standard}: {kept:?}") };
            units.sort_unstable();
            assert_eq!(units[..], ["legacy::Frag", "legacy::Kind", function], "{tag} {standard}");
            assert_eq!(mains[..], ["m.cpp"], "{tag} {standard}");
            assert_eq!(ran.stop(), "base_verified", "{tag} {standard}");
            assert_eq!(ran.published(files), [""; 0], "{tag} {standard}");
        } else {
            let named = (vec!["legacy::Frag"], "named", vec!["m.cpp"]);
            assert_eq!(kept, [named], "{tag} {standard}");
            assert_eq!(ran.stop(), "refusal_free", "{tag} {standard}");
            assert_eq!(ran.published(files), ["kind.h"], "{tag} {standard}");
        }
        let ran = run(tag, files, standard, LADDERS, &gcc);
        assert_eq!(ran.published(files), [""; 0], "{tag} {standard}");
        let ran = run(tag, files, standard, ORDINARY, &gcc);
        let rest = if first.is_some() { &["kind.h", "m.cpp", "u.h"][..] } else { &["kind.h"] };
        assert_eq!(ran.published(files), rest, "{tag} {standard}");
    }
}

fn all_is_published(tag: &str, files: &Files) {
    let gcc = both_gcc();
    for standard in STANDARDS {
        for mode in [ENGINE, LADDERS] {
            let ran = run(tag, files, standard, mode, &gcc);
            assert_eq!(ran.stop(), "refusal_free", "{tag} {standard} {mode:?}");
            let all = ["a.h", "frag.h", "kind.h", "m.cpp"];
            assert_eq!(ran.published(files), all, "{tag} {standard} {mode:?}");
        }
    }
}

const OPERATOR: &str = "legacy::operator==(const legacy::Frag &, const legacy::Frag &)";

/// An `optional` compares two objects of `Frag`. With `Frag` moved it finds no
/// `operator==`, and the image does not compile. `m.cpp` names `Frag`, which
/// stays, and `Kind` moves (WP-934).
#[test]
fn an_operator_that_a_library_finds_through_a_type_holds_back_the_type() {
    the_ladders_publish_nothing("reach-equal", &program(EQUAL, COMPARE, true), None, OPERATOR);
}

/// With `Frag` moved the call finds another function. The image compiles, and
/// the comparison refutes it. `Frag` stays, and `Kind` moves (WP-934).
#[test]
fn a_function_that_another_would_replace_holds_back_the_type() {
    let pick = "legacy::pick(const legacy::Frag &)";
    the_ladders_publish_nothing("reach-other", &program(PICK, ASK, true), None, pick);
}

/// A class that moves makes the call. The error is in its member.
/// WP-795 has to change this end: `Frag` stays, and `User` and `Kind` move.
#[test]
fn known_loss_a_class_whose_member_calls_an_operator_that_stays_holds_back_the_file() {
    let mut files = program(EQUAL, "", true);
    files.retain(|f| f.0 != "m.cpp");
    let user = "#pragma once
#include <optional>
#include <tuple>
#include \"a.h\"
namespace legacy {
class User {
  std::optional<Frag> f{Frag{}};
public:
  bool same() const { return std::tie(f) == std::tie(f); }
};
}
";
    let main = "#include \"u.h\"\nint main() { return legacy::User().same() ? 3 : 1; }\n";
    files.extend([("u.h", user.into()), ("m.cpp", main.into())]);
    the_ladders_publish_nothing("reach-caller", &files, Some("legacy::User"), OPERATOR);
}

/// The table comes after the opening, which is cut. All of it moves.
#[test]
fn a_type_moves_with_the_operator_out_of_an_opening_that_is_cut() {
    all_is_published("reach-cut", &program(EQUAL, COMPARE, false));
}

/// The operator stays, but nothing calls it. No judgment refutes the image.
#[test]
fn a_type_moves_away_from_an_operator_that_nothing_calls() {
    all_is_published("reach-none", &program(EQUAL, NOT_CALLED, true));
}
