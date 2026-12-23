//! WP-574 (`spec/migrate.md` §2.2): ties that make ties, copies in a header that the
//! staying and the moving file both include, and the known limit of `using enum`.
use super::*;

const DETAIL: &str = "using namespace detail;";
const N1: &str = "using namespace n1;";
/// The last line of a program whose `g` another file defines.
const MAIN: &str = "int g();\nint main() { return g(); }\n";
/// `f`, which stays by policy, with `unit` beside it.
fn beside_f(unit: &str) -> String {
    format!("namespace legacy {{ int f() {{ return 0; }} {unit} }}\n")
}

/// Holding the first directive keeps the block it shares with the second one, so the
/// second is tied in the next pass. Every pass's ties are listed.
#[test]
fn wp574_a_tie_that_makes_a_tie_keeps_both() {
    let a = format!(
        "{}// apart\n// apart\nnamespace legacy {{ {DETAIL} {N1} }}\n// apart\n// apart\n\
         namespace legacy {{ {N1} int m() {{ return sizeof(E); }} }}\n\
         int main() {{ return legacy::m(); }}\n",
        beside_f(DETAIL)
    );
    both("chain", &[("a.cpp", &a)], STAY_F, |image| {
        assert_eq!(image.runs, 1);
        assert_eq!(ties(image), (2, 2));
        accepted(image);
    });
}

/// Three passes of ties, each made by the one before it, and each in another file.
#[test]
fn wp574_three_passes_of_ties_across_files_keep_all() {
    let third = "namespace third { struct G { char c[3]; }; }\n";
    let a = beside_f(DETAIL) + MAIN;
    let b = format!("namespace legacy {{ {DETAIL} {N1} }}\n");
    let c = format!("{third}namespace legacy {{ {N1} using namespace third; }}\n");
    let d = format!(
        "{third}namespace legacy {{ using namespace third; int m() {{ return sizeof(G); }} }}\n\
         int g() {{ return legacy::m(); }}\n"
    );
    let files = [("a.cpp", a.as_str()), ("b.cpp", &b), ("c.cpp", &c), ("d.cpp", &d)];
    both("chain-files", &files, STAY_F, |image| {
        assert_eq!(image.runs, 3);
        assert_eq!(ties(image), (3, 3));
        accepted(image);
    });
}

/// One header holds the assert in an opening that moves. The file that keeps a copy
/// beside `f` and the file that keeps none both include it, and call what moves.
#[test]
fn wp574_an_assert_in_a_shared_header_moves_by_its_own_place() {
    let unit = "static_assert(true);";
    let shared = "namespace legacy { inline int shared() { return 4; } }\n";
    let h = format!("#pragma once\nnamespace legacy {{ {unit} }}\n// apart\n// apart\n{shared}");
    let a = format!("#include \"h.h\"\n{}{MAIN}", beside_f(unit));
    let b = "#include \"h.h\"\nnamespace legacy { int elsewhere() { return shared(); } }\n\
             int g() { return legacy::elsewhere(); }\n";
    both("shared-assert", &[("a.cpp", &a), ("b.cpp", b), ("h.h", &h)], STAY_F, |image| {
        assert_eq!(image.runs, 4);
        let want = [
            "+namespace acme { int elsewhere() { return shared(); } }",
            "+int g() { return acme::elsewhere(); }",
            "+namespace acme { static_assert(true); }",
            "+namespace acme { inline int shared() { return 4; } }",
        ];
        assert_eq!(added(image), want, "{}", image.patch);
        assert_eq!(ties(image), (0, 0));
        // Both read the header's moved copy, whose key the copy beside `f` keeps.
        let stale = |file: &str| (file.to_owned(), vec!["stale".to_owned()]);
        assert_eq!(no_verdict(image), [stale("a.cpp"), stale("b.cpp")]);
    });
}

/// The same with a using-directive: the header's copy is held for both files, and the
/// names they find through it are the same ones.
#[test]
fn wp574_a_directive_in_a_shared_header_is_tied() {
    let global = "struct E { char c[2]; };\n";
    let h = format!(
        "#pragma once\n{global}namespace legacy {{ {N1} }}\n// apart\n// apart\n\
         namespace legacy {{ int shared(); }}\n"
    );
    let a =
        format!("#include \"h.h\"\n{}int main() {{ return legacy::shared(); }}\n", beside_f(N1));
    let b = "#include \"h.h\"\nnamespace legacy { int shared() { return sizeof(E); } }\n";
    both("shared-directive", &[("a.cpp", &a), ("b.cpp", b), ("h.h", &h)], STAY_F, |image| {
        assert_eq!(image.runs, 1);
        let want = [
            "+int main() { return acme::shared(); }",
            "+namespace acme { int shared() { return sizeof(::legacy::n1::E); } }",
            "+namespace acme { int shared(); }",
        ];
        assert_eq!(added(image), want, "{}", image.patch);
        assert_eq!(ties(image), (1, 1));
        accepted(image);
    });
}

/// The header holds the staying copy, beside its `f`, and a file that includes it holds
/// the moving one before a function: that copy is held alone.
#[test]
fn wp574_a_directive_that_stays_in_a_shared_header_ties_its_includers() {
    let h = format!(
        "#pragma once\nnamespace legacy {{ inline int f() {{ return 0; }} {DETAIL} }}\n\
         // apart\n// apart\nnamespace legacy {{ inline int shared() {{ return inner; }} }}\n"
    );
    let a = format!("#include \"h.h\"\n{MAIN}");
    let b = format!(
        "#include \"h.h\"\nnamespace legacy {{ {DETAIL} int elsewhere() {{ return shared(); }} }}\n\
         int g() {{ return legacy::elsewhere(); }}\n"
    );
    both("shared-stay", &[("a.cpp", &a), ("b.cpp", &b), ("h.h", &h)], STAY_F, |image| {
        assert_eq!(image.runs, 4);
        let held = "+namespace acme { } namespace legacy { using namespace detail; } \
                    namespace acme { int elsewhere() { return shared(); } }";
        assert_eq!(added(image)[0], held, "{}", image.patch);
        assert_eq!(ties(image), (1, 1));
        accepted(image);
    });
}

/// Known limit of `using enum`, not a rule: a kept function finds an enumerator through
/// it, so it stays, but no members fact records it as a unit, and the fold of an
/// ordinary run stops. Nothing is published. The site ladders publish a right image.
/// Whoever lifts the limit turns the first half into the second.
#[test]
fn known_limit_wp574_a_using_enum_beside_stayers_stops_the_run() {
    let a = "namespace legacy { enum class Q { q0, q1 }; }\n// apart\n// apart\n\
             namespace legacy { int f() { return 0; } using enum Q; int fa() { return (int)q1; } }\n\
             int main() { return legacy::fa(); }\n";
    let files = [("a.cpp", a)];
    let policy = "stay legacy::f\nstay legacy::fa\n";
    let stopped = migrate("using-enum", &[], &files, policy);
    let (code, stdout, err) = &stopped.ended;
    assert_eq!(*code, 1, "{stdout}\n{err}");
    let round = rounds_of(&stopped.summary).last().unwrap();
    assert_eq!(get_str(round, "fold_error"), Some("unit_unknown"), "{round:?}");
    assert_eq!(get_str(&stopped.summary, "overlay"), None);
    assert_eq!(fs::read_to_string(stopped.root.join("final.patch")).unwrap(), "");
    let image = run("using-enum", LADDERS, &files, policy);
    assert_eq!(image.runs, 1);
    assert!(added(&image).iter().any(|line| line.contains("using enum ::acme::Q;")));
    assert_eq!(no_verdict(&image), [("a.cpp".to_owned(), vec!["stale".to_owned()])]);
}

/// The tied directive lies in a linkage block, which no cut can split, so the definition
/// of `w` stays with it. Its declaration in another file stays too: with the site
/// ladders the image is the accepted one, and links. The ordinary run publishes nothing.
/// In the second program the tie in the block is made by another tie. In the third a stay
/// by policy keeps the block, and nothing is tied.
#[test]
fn wp574_a_tie_in_a_linkage_block_splits_no_entity() {
    let a = beside_f(DETAIL) + MAIN;
    let direct = linkage_block(DETAIL, "inner");
    let made = linkage_block(N1, "sizeof(E) + 3");
    let policy = linkage_block("int st() { return 0; }", "4");
    let d = format!("namespace legacy {{ {DETAIL} {N1} }}\n");
    let one = [("a.cpp", a.as_str()), ("b.cpp", &direct), ("c.cpp", USES_W)];
    let two = [("a.cpp", a.as_str()), ("b.cpp", &made), ("c.cpp", USES_W), ("d.cpp", &d)];
    let three = [("a.cpp", a.as_str()), ("b.cpp", &policy), ("c.cpp", USES_W)];
    for (tag, files, stays) in [
        ("linkage", &one[..], STAY_F),
        ("linkage-chain", &two, STAY_F),
        ("linkage-policy", &three, "stay legacy::f\nstay legacy::st\n"),
    ] {
        let ordinary = migrate(tag, &[], files, stays);
        assert_eq!(ordinary.ended.0, 0, "{tag}: {:?}", ordinary.ended);
        assert_eq!(get_str(&ordinary.summary, "overlay"), None, "{tag}");
        let image = run(tag, LADDERS, files, stays);
        assert_eq!(image.runs, 4);
        assert_eq!(image.verdict, "verified", "{tag}: {}\n{}", image.patch, image.verify);
    }
}

/// `w` in a linkage block beside `unit`.
fn linkage_block(unit: &str, value: &str) -> String {
    format!(
        "namespace legacy {{\nextern \"C++\" {{\n{unit}\nint w() {{ return {value}; }}\n}}\n}}\n"
    )
}
const USES_W: &str = "namespace legacy { int w(); }\nint g() { return legacy::w(); }\n";

/// With ladders, and after a split, a run publishes only an image whose readers verify
/// accepts (WP-571).
/// The reader of an assert on two sides is accepted there: its own comparison agrees,
/// and only the run is `stale`. So the split is repaired, the rest moves, and the reader
/// is listed as in a run without a split.
#[test]
fn wp574_a_repaired_split_beside_an_assert_on_two_sides_publishes() {
    let unit = "static_assert(true);";
    let a = beside_f(DETAIL) + MAIN;
    let b = linkage_block(DETAIL, "inner");
    let x = format!("namespace legacy {{ int x() {{ return 0; }} {unit} }}\n");
    let y = moving(unit);
    let files =
        [("a.cpp", a.as_str()), ("b.cpp", &b), ("c.cpp", USES_W), ("x.cpp", &x), ("y.cpp", &y)];
    let policy = "stay legacy::f\nstay legacy::x\n";
    for (mode, splits) in [(&[][..], 0), (LADDERS, 1)] {
        let image = run("split-and-assert", mode, &files, policy);
        assert_eq!(image.runs, 4);
        assert_eq!(get_str(&image.summary, "stop_reason"), Some("refusal_free"));
        let refuted = get_field(&image.summary, "refutations").unwrap().as_array().unwrap();
        assert_eq!(refuted.len(), splits, "{refuted:?}");
        assert!(refuted.iter().all(|row| get_str(row, "cause") == Some("split")), "{refuted:?}");
        let want = [
            "+namespace acme { static_assert(true); }",
            "+namespace acme { int elsewhere() { return 0; } }",
        ];
        assert_eq!(added(&image), want, "{}", image.patch);
        assert_eq!(no_verdict(&image), [("y.cpp".to_owned(), vec!["stale".to_owned()])]);
    }
}
