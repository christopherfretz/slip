//! Review probes for WP-726. Each states the end that the package text gives.
use super::built::gcc;
use super::refused_openings::{ENGINE, FN, Files, LADDERS, MASK, header, run};
use super::*;

const OTHER: &str = "class Other {\npublic:\n  int o = 2;\n};\n";

/// The only opening of all three classes. Its directive declares `Fn`, which
/// stays, and `Mask`, so its cut is refused.
fn one_header() -> Files {
    let list = "#define BOTH class Fn; class Mask;\nBOTH\n";
    let mut files = header(&[list, FN, MASK, OTHER].concat(), false);
    let main = "#include \"a.h\"\nint main() { return legacy::Mask().bits + \
                legacy::Other().o; }\n";
    files.push(("m.cpp", main.into()));
    files
}

/// WP-726: "the census has it with the reason of the refusal". The opening of
/// `Mask` and `Other` is refused as `stay_not_honoured`, so neither moves.
#[test]
fn zz_a_mover_with_no_written_opening_is_named_with_the_refusal() {
    let gcc = gcc("a refused opening in one header");
    for mode in [ENGINE, LADDERS] {
        let ran = run("zz-named", &one_header(), "c++17", mode, gcc.as_ref());
        let census = ran.summary.get("stayer_census").unwrap();
        let rows: Vec<_> = wp463_ladders::rows(census, "rows")
            .iter()
            .map(|r| (get_str(r, "name").unwrap(), get_str(r, "rule").unwrap()))
            .collect();
        for name in ["legacy::Mask", "legacy::Other"] {
            let rule = rows.iter().find(|r| r.0 == name).unwrap().1;
            assert!(rule.contains("stay_not_honoured"), "{mode:?} {name}: {rows:?}");
        }
    }
}

/// WP-726: "The ordinary mode ... can publish less than the other two modes".
/// It publishes `Other` here, and the other two modes publish nothing.
#[test]
fn zz_no_mode_publishes_less_than_the_ordinary_one() {
    let gcc = gcc("a refused opening in one header");
    let files = one_header();
    let ends: Vec<_> = [&[][..], ENGINE, LADDERS]
        .iter()
        .map(|mode| {
            let ran = run("zz-modes", &files, "c++17", mode, gcc.as_ref());
            let census = ran.summary.get("stayer_census").unwrap();
            get_u64(census, "movers").unwrap()
        })
        .collect();
    assert!(ends[1] >= ends[0] && ends[2] >= ends[0], "ordinary, engine, ladders: {ends:?}");
}

/// Each directive declares `Fn`, which stays, and one mover. The other mover
/// of each opening can move once the named one stays.
const FIRST: &str = "namespace legacy {
#define TWO1 class Fn; class A1;
TWO1
class A1 { public: int v = 1; };
class A2 { public: int v = 0; };
}
";
const SECOND: &str = "namespace legacy {
#define TWO2 class Fn; class B1;
TWO2
class B1 { public: int v = 2; };
class B2 { public: int v = 0; };
}
";
const USES: &str = "#pragma once
namespace legacy {
class A1; class A2; class B1; class B2;
int of(const A1 &); int of(const A2 &); int of(const B1 &); int of(const B2 &);
}
";

fn four(headers: Files) -> Files {
    let mut main: String =
        headers.iter().map(|f| format!("#include \"{}\"\n", f.0)).collect::<String>();
    main += "#include \"u.h\"\n";
    for c in ["A1", "A2", "B1", "B2"] {
        main += &format!("int legacy::of(const {c} &x) {{ return x.v; }}\n");
    }
    main += "int main() { return legacy::of(legacy::A1()) + legacy::of(legacy::A2()) + \
             legacy::of(legacy::B1()) + legacy::of(legacy::B2()); }\n";
    let mut files = headers;
    files.extend([("u.h", USES.into()), ("m.cpp", main)]);
    files
}

fn only_the_named_stay(tag: &str, files: &Files, kept: &str) {
    let gcc = gcc("two refused openings");
    for mode in [ENGINE, LADDERS] {
        let ran = run(tag, files, "c++17", mode, gcc.as_ref());
        assert_eq!(ran.kept(), [kept], "{mode:?}");
    }
}

/// Passes. Red if `refused_before` is keyed by the file alone.
#[test]
fn zz_two_openings_of_one_file_each_have_a_first_step() {
    let text = ["#pragma once\n#include \"dep.h\"\n", FIRST, SECOND].concat();
    let kept = "a.h: A1 (stay_not_honoured, named), a.h: B1 (stay_not_honoured, named)";
    only_the_named_stay("zz-one-file", &four(vec![("a.h", text)]), kept);
}

/// Passes. Red if `refused_before` is keyed by the offset alone.
#[test]
fn zz_openings_at_one_offset_of_two_files_each_have_a_first_step() {
    let text = |body| ["#pragma once\n#include \"dep.h\"\n", body].concat();
    let kept = "a.h: A1 (stay_not_honoured, named), b.h: B1 (stay_not_honoured, named)";
    let headers = vec![("a.h", text(FIRST)), ("b.h", text(SECOND))];
    only_the_named_stay("zz-one-offset", &four(headers), kept);
}

/// Passes. Red without `moved.extend(written)` in `Projection::openings`: then
/// `Other` stays, and `Mask` is left to the judgment.
#[test]
fn zz_an_opening_that_a_macro_body_writes_counts_as_written() {
    let both = "#define BOTH class Fn; class Mask;\nBOTH\n";
    let mut files = header(&[both, FN, MASK, OTHER].concat(), false);
    let c = "#pragma once\n#define FWD namespace legacy { class Mask; }\nFWD\n\
             namespace legacy { class Other; int size(const Other &); }\n";
    let main = "#include \"c.h\"\n#include \"a.h\"\n\
                int legacy::size(const Other &m) { return m.o; }\n\
                int main() { return legacy::Mask().bits + legacy::size(legacy::Other()); }\n";
    files.extend([("c.h", c.into()), ("m.cpp", main.into())]);
    only_the_named_stay("zz-body", &files, "a.h: Mask (stay_not_honoured, named)");
}
