//! Review probes for WP-726 without the rule for types found through a function.
//! All are green: each pins an end that this head has. The last program is one
//! that `--site-ladders` publishes on main and not here.
use super::refused_openings::{ENGINE, FN, Files, LADDERS, MASK, ORDINARY, STANDARDS, header, run};
use super::wp630_known_base::both_gcc;
use super::wp636_stays::stays;
use super::*;

const KIND: &str = "#include \"kind.h\"\n";
const FRAG: &str = "#pragma once\nnamespace legacy {\nstruct Frag { int a = 1; };\n}\n";
const PICK: &str = "inline int pick(const Frag &) { return 3; }\n";
const ASK: &str = "#include \"a.h\"\nnamespace other {\ninline int pick(...) { return 1; }
template <class T> int ask(const T &t) { return pick(t); }\n}
int main() { return other::ask(legacy::Frag{}); }\n";

fn movers(ran: &refused_openings::Ran) -> Option<u64> {
    get_u64(ran.summary.get("stayer_census").unwrap(), "movers")
}

/// `a.h` cannot be cut and holds uncalled functions, each for a type of
/// `frag.h`. `use` names a class that stays through a macro of the dependency.
fn unrelated_error(functions: &str, types: &str, main: &str) -> Files {
    let mut files = header(&[FN, functions].concat(), true);
    files[0].1 = files[0].1.replace(KIND, &[KIND, "#include \"frag.h\"\n"].concat());
    let user = "#pragma once\n#include \"made.h\"\n#include \"a.h\"\nnamespace legacy {
inline int use() { return MADE().n; }\n}\n";
    files.extend([
        ("../dep/made.h", "#pragma once\n#define MADE() Fn{}\n".into()),
        ("frag.h", format!("#pragma once\nnamespace legacy {{\n{types}}}\n")),
        ("u.h", user.into()),
        ("m.cpp", format!("#include \"u.h\"\nint main() {{ return {main} + legacy::use(); }}\n")),
    ]);
    files
}

/// The engine and the ordinary mode publish 7 of 14 and 5 of 8 units, and the
/// ladders nothing: only the engine has a step after a rejection that keeps the
/// unit round an error.
#[test]
fn zz_the_engine_can_publish_where_the_ladders_do_not() {
    let gcc = both_gcc();
    let each = |text: fn(usize) -> String, n| (0..n).map(text).collect::<String>();
    let pick: fn(usize) -> String = |i| format!("inline int pick(const T{i} &) {{ return 3; }}\n");
    let six = each(|i| format!("struct T{i} {{ int a = {i}; }};\n"), 6);
    let tied = "struct T0 { int a = 0; };\nstruct T1 { int a = 0; };
class D0 { friend struct T0; public: int d = 0; };\nstruct D1 : T1 { int e = 1; };\n";
    for (tag, files, moved) in [
        ("zz-six", unrelated_error(&each(pick, 6), &six, "legacy::T1{}.a"), 7),
        ("zz-tied", unrelated_error(&each(pick, 2), tied, "legacy::D0().d + legacy::D1().e"), 5),
    ] {
        for standard in STANDARDS {
            let engine = run(tag, &files, standard, ENGINE, &gcc);
            let kept = [(vec!["legacy::use()"], "diagnostic", vec!["m.cpp"])];
            assert_eq!(stays(&engine.summary), kept, "{tag} {standard}");
            assert_eq!(movers(&engine), Some(moved), "{tag} {standard}");
            let plain = run(tag, &files, standard, ORDINARY, &gcc);
            assert_eq!(movers(&plain), Some(moved), "{tag} {standard}");
            let ladders = run(tag, &files, standard, LADDERS, &gcc);
            assert_eq!(ladders.published(&files), [""; 0], "{tag} {standard}");
        }
    }
}

/// The program of `reach-other`. The ordinary mode publishes `kind.h`, and the
/// other two nothing. `kind.h` is written text outside the refused opening.
#[test]
fn zz_only_the_ordinary_mode_publishes_beside_a_function_found_through_a_type() {
    let gcc = both_gcc();
    let mut files = header(&[FN, PICK].concat(), true);
    files[0].1 = files[0].1.replace(KIND, &[KIND, "#include \"frag.h\"\n"].concat());
    files.extend([("frag.h", FRAG.into()), ("m.cpp", ASK.into())]);
    for standard in STANDARDS {
        for (mode, changed) in [(ENGINE, &[][..]), (LADDERS, &[]), (ORDINARY, &["kind.h"])] {
            let ran = run("zz-reach", &files, standard, mode, &gcc);
            assert_eq!(ran.published(&files), changed, "{standard} {mode:?}");
        }
    }
}

/// A header that only another reader reads declares `pick` too. Its name
/// changes nothing in the engine.
#[test]
fn zz_the_name_of_a_header_of_another_reader_changes_nothing() {
    let gcc = both_gcc();
    let again = "#pragma once\n#include \"frag.h\"\nnamespace legacy {
int pick(const Frag &);\nstruct Zed { int z = 0; };\n}\n";
    for standard in STANDARDS {
        let ends = ["z.h", "0f.h"].map(|name| {
            let mut files = header(&[FN, PICK].concat(), true);
            files[0].1 = files[0].1.replace(KIND, &[KIND, "#include \"frag.h\"\n"].concat());
            let other = format!("#include \"{name}\"\nint g() {{ return legacy::Zed{{}}.z; }}\n");
            files.extend([("frag.h", FRAG.into()), (name, again.into()), ("m.cpp", ASK.into())]);
            files.push(("n.cpp", other));
            let ran = run("zz-name", &files, standard, ENGINE, &gcc);
            let units = stays(&ran.summary).into_iter().map(|stay| {
                let mut units: Vec<_> = stay.0.into_iter().map(str::to_owned).collect();
                units.sort_unstable();
                (units, stay.1.to_owned())
            });
            (ran.kept(), units.collect::<Vec<_>>(), movers(&ran))
        });
        assert_eq!(ends[0], ends[1], "{standard}");
        assert_eq!(ends[0].2, Some(1), "{standard}");
    }
}

/// A concept over `Mask`, whose first opening cannot be cut, and eight units
/// that have nothing to do with it. With the rule the ladders publish nothing.
/// With two passes the rule is off and they publish what they publish on main:
/// 8 of 12 units. The engine publishes the same 8 with the rule.
#[test]
fn zz_the_ladders_publish_nothing_beside_a_concept_over_a_kept_class() {
    let gcc = both_gcc();
    let each = |text: fn(usize) -> String| (0..6).map(text).collect::<String>();
    let types = each(|i| format!("struct T{i} {{ int a = {i}; }};\n"));
    let uses = each(|i| format!(" + legacy::T{i}{{}}.a"));
    let concept = "template <class T> concept HasBits = requires(T t) { t.bits; };\n";
    let mut files = header(&[FN, MASK, concept].concat(), true);
    let main = format!(
        "#include \"x.h\"\nint legacy::cc(const Mask &m) {{ return hb(m); }}
int main() {{ return legacy::cc(legacy::Mask()) - 18{uses} + legacy::Z{{}}.z; }}\n"
    );
    let user = "#pragma once\n#include \"a.h\"\n#include \"c.h\"\n#include \"t.h\"
namespace legacy {\ntemplate <HasBits T> int hb(const T &t) { return t.bits + 5; }\n}\n";
    let again = "#pragma once\nnamespace legacy {\nclass Mask;\nint cc(const Mask &);\n}\n";
    files.extend([
        ("c.h", again.into()),
        (
            "t.h",
            format!("#pragma once\nnamespace legacy {{\n{types}struct Z {{ int z = 0; }};\n}}\n"),
        ),
        ("x.h", user.into()),
        ("m.cpp", main),
    ]);
    let two = [LADDERS, &["--passes", "2"]].concat();
    for standard in ["c++20", "c++23"] {
        for (mode, moved) in [(ENGINE, 8), (LADDERS, 0), (&two[..], 8)] {
            let ran = run("zz-concept", &files, standard, mode, &gcc);
            assert_eq!(movers(&ran), Some(moved), "{standard} {mode:?}");
        }
    }
}

/// One macro invocation divides `f`. After that judgment `f` stays, the opening
/// of `a.h` cannot be cut round it, and `Mask` stays in a second plan of the
/// rule. The ladders still report the split that they found before that plan.
#[test]
fn zz_a_split_found_before_a_plan_of_the_rule_is_still_reported() {
    let gcc = both_gcc();
    let mut files = header("int f();\nclass Mask {\npublic:\n  int bits = 0;\n};\n", true);
    let main = "#include \"c.h\"\n#include \"a.h\"
#define OPEN namespace legacy
#define BOTH(M) OPEN { int f(); } namespace M { int f() { return 3; } }
BOTH(legacy)
namespace legacy { int g(const Mask &m) { return m.bits; } }
int main() { return legacy::f() + legacy::g(legacy::Mask()); }\n";
    let named = "#pragma once\nnamespace legacy {\nclass Mask;\nint g(const Mask &);\n}\n";
    files.extend([("c.h", named.into()), ("m.cpp", main.into())]);
    for standard in STANDARDS {
        let ran = run("zz-late-split", &files, standard, LADDERS, &gcc);
        assert_eq!(movers(&ran), Some(2), "{standard}");
        let found = ran.summary.get("refutations").and_then(Value::as_array).unwrap();
        let found = found.iter().map(|r| (get_str(r, "cause"), get_str(r, "name")));
        let split = [(Some("split"), Some("legacy::f()"))];
        assert_eq!(found.collect::<Vec<_>>(), split, "{standard}");
    }
}
