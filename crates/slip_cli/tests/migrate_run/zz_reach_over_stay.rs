//! Review probes for WP-726, `adl_reach_lost`.
use super::built::gcc;
use super::refused_openings::{ENGINE, FN, Files, LADDERS, ORDINARY, STANDARDS, header, run};
use super::wp636_stays::stays;
use super::*;

const KIND: &str = "#include \"kind.h\"\n";

/// `a.h` cannot be cut and holds one function for each of six types of
/// `frag.h`. Nothing calls them. `use` names a class that stays through a
/// macro of the dependency, so the first image has one error, in `use`.
fn unrelated_error() -> Files {
    let each = |text: fn(usize) -> String| (0..6).map(text).collect::<String>();
    let functions = each(|i| format!("inline int pick(const T{i} &) {{ return 3; }}\n"));
    let types = each(|i| format!("struct T{i} {{ int a = {i}; }};\n"));
    let mut files = header(&[FN, &functions].concat(), true);
    files[0].1 = files[0].1.replace(KIND, &[KIND, "#include \"frag.h\"\n"].concat());
    let user = "#pragma once\n#include \"a.h\"\nnamespace legacy {\n\
                inline int use() { return MADE().n; }\n}\n";
    let main = "#include \"u.h\"\nint main() { return legacy::T1{}.a + legacy::use(); }\n";
    files.extend([
        ("frag.h", format!("#pragma once\nnamespace legacy {{\n{types}}}\n")),
        ("u.h", user.into()),
        ("m.cpp", main.into()),
    ]);
    files
}

/// Red: the six types stay first (`adl_reach_lost`), then `use`. Only `Kind`
/// moves. Without the rule `use` stays alone and the six types move.
#[test]
fn zz_an_error_that_names_a_unit_does_not_keep_six_types_back() {
    let gcc = gcc("a refused opening with a function for each type");
    let files = unrelated_error();
    for standard in STANDARDS {
        let ran = run("zz-over-stay", &files, standard, ENGINE, gcc.as_slice());
        assert_eq!(stays(&ran.summary), [(vec!["legacy::use()"], "diagnostic", vec!["m.cpp"])]);
        let census = ran.summary.get("stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(7), "{standard}");
    }
}

/// Green. Six functions stay in an opening that cannot be cut, and the three
/// modes publish the same patch: `spec/landed/migrate/WP-726.md`, "The modes
/// differ", says that they agree on no image beside a refused opening.
#[test]
fn zz_the_three_modes_can_agree_beside_a_refused_opening() {
    let gcc = gcc("a refused opening with a function for each type");
    let mut files = unrelated_error();
    files.retain(|f| !["u.h", "m.cpp"].contains(&f.0));
    let main = "#include \"a.h\"\nint main() { return legacy::T1{}.a + 2; }\n";
    files.push(("m.cpp", main.into()));
    for mode in [ENGINE, LADDERS, ORDINARY] {
        let ran = run("zz-agree", &files, "c++17", mode, gcc.as_slice());
        assert_eq!(ran.published(&files), ["a.h", "frag.h", "kind.h", "m.cpp"], "{mode:?}");
        let census = ran.summary.get("stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(7), "{mode:?}");
    }
}

/// Red for `0f.h`. Another reader has a header that declares `pick` too. The
/// lost reaches have one row for each function and type, that of the first
/// file by name, so `Frag` stays alone only if `a.h` comes first. With `0f.h`
/// all that `m.cpp` reads stays, `Kind` too.
#[test]
fn zz_the_name_of_a_header_of_another_reader_changes_nothing() {
    let gcc = gcc("a function that stays and is declared in two headers");
    let frag = "#pragma once\nnamespace legacy {\nstruct Frag { int a = 1; };\n}\n";
    let again = "#pragma once\n#include \"frag.h\"\nnamespace legacy {\n\
                 int pick(const Frag &);\nstruct Zed { int z = 0; };\n}\n";
    let main = "#include \"a.h\"\nnamespace other {\ninline int pick(...) { return 1; }\n\
                template <class T> int ask(const T &t) { return pick(t); }\n}\n\n\
                int main() { return other::ask(legacy::Frag{}); }\n";
    for name in ["z.h", "0f.h"] {
        let pick = "inline int pick(const Frag &) { return 3; }\n";
        let mut files = header(&[FN, pick].concat(), true);
        files[0].1 = files[0].1.replace(KIND, &[KIND, "#include \"frag.h\"\n"].concat());
        let other = format!("#include \"{name}\"\nint g() {{ return legacy::Zed{{}}.z; }}\n");
        files.extend([("frag.h", frag.into()), (name, again.into()), ("m.cpp", main.into())]);
        files.push(("n.cpp", other));
        for standard in STANDARDS {
            let ran = run("zz-name", &files, standard, ENGINE, gcc.as_slice());
            let last = Some((vec!["legacy::Frag"], "adl_reach_lost", vec!["m.cpp"]));
            assert_eq!(stays(&ran.summary).pop(), last, "{name} {standard}");
        }
    }
}

/// Green, and the only test that `out_of_reach` asks for the function's file:
/// `m.cpp` is refuted, and does not read `b.h`. So `Pal` moves, though the
/// function that is found through it stays in `b.h`.
#[test]
fn zz_a_type_of_a_file_that_the_rejected_reader_does_not_read_moves() {
    let gcc = gcc("two functions that stay, each for its own reader");
    let type_of = |name: &str| {
        format!("#pragma once\nnamespace legacy {{\nstruct {name} {{ int a = 1; }};\n}}\n")
    };
    let cut = |name: &str, own: &str| {
        let function = format!("inline int pick(const {name} &) {{ return 3; }}\n");
        let text = header(&[FN, &function].concat(), true)[0].1.clone();
        text.replace(KIND, &format!("{KIND}#include \"{own}\"\n"))
    };
    let main = "#include \"a.h\"\nnamespace other {\ninline int pick(...) { return 1; }\n\
                template <class T> int ask(const T &t) { return pick(t); }\n}\n\
                int main() { return other::ask(legacy::Frag{}); }\n";
    let mut files = header(FN, true);
    files[0].1 = cut("Frag", "frag.h");
    files.push(("b.h", cut("Pal", "pal.h")));
    files.extend([("frag.h", type_of("Frag")), ("pal.h", type_of("Pal"))]);
    files.push(("m.cpp", main.into()));
    files.push(("n.cpp", "#include \"b.h\"\nint g() { return legacy::Pal{}.a; }\n".into()));
    for standard in STANDARDS {
        let ran = run("zz-file", &files, standard, ENGINE, gcc.as_slice());
        let kept = [(vec!["legacy::Frag"], "adl_reach_lost", vec!["m.cpp"])];
        assert_eq!(stays(&ran.summary), kept, "{standard}");
    }
}
