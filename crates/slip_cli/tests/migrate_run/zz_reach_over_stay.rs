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
