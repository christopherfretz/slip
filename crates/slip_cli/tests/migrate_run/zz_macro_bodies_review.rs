//! Review probes of the list of macro bodies. Each states the expected answer; those
//! that fail show a wrong row, a missing row or a wrong count.
use super::*;

const TWO: &str =
    "namespace legacy { inline int moved() { return 1; } inline int stays() { return 2; } }\n";
const MODES: [(&str, &[&str]); 2] = [("engine", ENGINE), ("ladders", LADDERS)];

fn check(tag: &str, policy: &str, main: &str, extra: &[(&str, &str)], expected: &[&str]) {
    for (mode, options) in MODES {
        for standard in ["c++17", "c++20", "c++23"] {
            let run = listed(&format!("zz-{tag}-{mode}"), standard, options, policy, main, extra);
            assert_eq!(run.lines(), expected, "{mode} {standard}: {}", run.stdout);
        }
    }
}

/// The body names the root in an argument of another macro.
#[test]
fn zz_the_root_in_an_argument_of_a_nested_macro() {
    let main = format!(
        "{TWO}#define ID(x) x\n#define M ID(legacy::stays())\n\
         int main() {{ return legacy::moved() + M; }}\n"
    );
    check("argument", STAY, &main, &[], &["m.cpp:3 M 1 stays legacy::stays()"]);
}

#[test]
fn zz_the_root_alone_as_an_argument() {
    let main = format!(
        "{TWO}#define Q(ns) ns::stays()\n#define M Q(legacy)\n\
         int main() {{ return legacy::moved() + M; }}\n"
    );
    check("leaf", STAY, &main, &[], &["m.cpp:3 M 1 stays legacy::stays()"]);
}

/// Two commands read `t.inc`, one of them without the definition. The answer must not
/// depend on the length of a comment.
#[test]
fn zz_the_answer_does_not_depend_on_the_order_of_the_blobs() {
    let header = format!(
        "#pragma once\n{}namespace other {{ namespace legacy {{ inline int stays() {{ return 3; }} }} }}\n",
        TWO
    );
    let main = "#include \"a.h\"\n#define W\n#include \"t.inc\"\n\
                namespace other { inline int x() { return D; } }\n#include \"t.inc\"\n\
                inline int y() { return D; }\nint b();\n\
                int main() { return legacy::moved() + other::x() + y() + b(); }\n";
    let second = "#include \"a.h\"\n#include \"t.inc\"\nint b() { return legacy::moved(); }\n";
    let mut wrong = Vec::new();
    for pad in 0..40 {
        let inc = format!(
            "//{}\n#ifdef W\n#undef D\n#define D legacy::stays()\n#endif\n",
            "x".repeat(pad)
        );
        let extra = [("a.h", header.as_str()), ("t.inc", inc.as_str()), ("b.cpp", second)];
        let run = listed(&format!("zz-order-{pad}"), "c++23", ENGINE, STAY, main, &extra);
        if run.other() == ["D"] {
            wrong.push(pad);
        }
    }
    assert!(wrong.is_empty(), "D names the root, and is not listed with a comment of {wrong:?}");
}

/// The body names `legacy::legacy`, which is `acme::legacy` in the image.
#[test]
fn zz_a_namespace_of_the_name_inside_the_root() {
    let main = "namespace legacy { inline int moved() { return 1; }\n\
                namespace legacy { inline int deep() { return 3; } }\n\
                #define D legacy::deep()\ninline int in() { return D; } }\n\
                int main() { return legacy::moved() + legacy::in(); }\n";
    check("inside", "", main, &[], &[]);
}

/// The second token is a local variable.
#[test]
fn zz_a_variable_beside_an_edited_name() {
    let main = format!(
        "{TWO}#define V (legacy::moved() + legacy)\nint main() {{ int legacy = 4; return V; }}\n"
    );
    check("variable", "", &main, &[], &[]);
}

/// A nested macro pastes the token: it names `legacy_1`.
#[test]
fn zz_a_token_that_a_nested_macro_pastes() {
    let main = format!(
        "{TWO}int legacy_1 = 5;\n#define J(a, b) a##b\n#define M J(legacy, _1)\n\
         int main() {{ return legacy::moved() + M; }}\n"
    );
    check("pasted", "", &main, &[], &["m.cpp:4 M possibly 1 no_reason_recorded"]);
}

/// Each group is taken once, and each macro in them is listed.
#[test]
fn zz_a_group_that_a_command_takes_in_one_of_two_readings_is_seen() {
    let main = format!(
        "{TWO}#define A\n#include \"x.inc\"\n#undef A\n#define B\n#include \"x.inc\"\n\
         int main() {{ return legacy::moved() + FA + FB; }}\n"
    );
    let inc = "#ifdef A\n#define FA legacy::stays()\n#endif\n\
               #ifdef B\n#define FB legacy::stays()\n#endif\n";
    let guard = "#ifndef G\n#define G\n#define HK legacy::stays()\n#endif\nint tail();\n";
    let twice = format!(
        "#include \"g.h\"\n#include \"g.h\"\n{TWO}int main() {{ return legacy::moved() + HK; }}\n"
    );
    let a = listed("zz-readings", "c++23", ENGINE, STAY, &main, &[("x.inc", inc)]);
    let b = listed("zz-guard", "c++23", ENGINE, STAY, &twice, &[("g.h", guard)]);
    assert_eq!(
        [a.count("skipped_groups"), b.count("skipped_groups")],
        [0, 0],
        "{}{}",
        a.stdout,
        b.stdout
    );
}

/// The definition of the second reading is the one that is expanded.
#[test]
fn zz_the_reason_of_a_definition_read_twice() {
    let main = format!(
        "{TWO}#include \"t.inc\"\n#include \"t.inc\"\nint main() {{ return legacy::moved() + T; }}\n"
    );
    let extra = [("t.inc", "#undef T\n#define T legacy::stays()\n")];
    check("second", STAY, &main, &extra, &["t.inc:2 T 1 stays legacy::stays()"]);
}

/// A `--rebuilt` file is never edited, and it is not owned.
#[test]
fn zz_a_rebuilt_file_is_not_owned() {
    let root = test_root("zz-macro-bodies-rebuilt-place");
    let reb = root.join("reb");
    fs::create_dir_all(&reb).unwrap();
    fs::write(reb.join("r.h"), "#pragma once\n#define R legacy::stays()\n").unwrap();
    let reb = reb.to_str().unwrap();
    let main =
        format!("#include \"{reb}/r.h\"\n{TWO}int main() {{ return legacy::moved() + R; }}\n");
    let options = ["--judged-control", "--rebuilt", reb];
    let run_root = test_root("zz-macro-bodies-rebuilt");
    let summary = run_with_standard(&run_root, "5", &main, STAY, &[], &options, "c++23");
    let report = summary.get("macro_bodies").unwrap();
    assert_eq!(rows(report, "rows").len(), 0, "{report:?}");
}

/// The run keeps the macro's header and cuts after its expansion. It records the cut,
/// so the row can say why the body was not edited.
#[test]
fn zz_the_reason_of_a_body_that_a_cut_follows() {
    let config =
        "#pragma once\n#define NS_BEGIN namespace legacy { namespace it {\n#define NS_END } }\n";
    let own = "#pragma once\n#include \"config.h\"\nNS_BEGIN\nstruct Node {\n  int toString() const;\n};\n\
               struct Leaf : Node {\n  int value() const;\n};\nNS_END\n";
    let main = "#include \"own.h\"\n\nusing namespace legacy;\nusing namespace it;\n\n\
                int Node::toString() const { return 1; }\n\
                int Leaf::value() const { return toString() + 1; }\n\
                int main() { return Leaf().value(); }\n";
    let extra = [("config.h", config), ("own.h", own)];
    let run = listed("zz-cut", "c++23", ENGINE, "", main, &extra);
    let lines = run.lines();
    assert_eq!(lines.len(), 1, "{}", run.stdout);
    assert!(!lines[0].contains("no_reason_recorded"), "{}", run.stdout);
}

/// Two commands with the same facts of the header are two commands.
#[test]
fn zz_two_commands_with_equal_facts_are_counted_twice() {
    let header = format!("#pragma once\n{TWO}#define K legacy::stays()\n");
    let second = "#include \"k.h\"\nint second() { return K; }\n";
    let third = "#include \"k.h\"\nint thirds() { return K; }\n";
    let main = "#include \"k.h\"\nint main() { return legacy::moved() + 0; }\n";
    let extra = [("k.h", header.as_str()), ("b.cpp", second), ("c.cpp", third)];
    check("equal", STAY, main, &extra, &["k.h:3 K 2 stays legacy::stays()"]);
}

/// The second definition of the place is expanded, and its token is pasted.
#[test]
fn zz_a_second_definition_that_only_pastes_is_expanded() {
    let main = format!(
        "{TWO}int legacy_1 = 5;\n#include \"p.inc\"\n#include \"p.inc\"\n\
         int main() {{ return legacy::moved() + P(_1); }}\n"
    );
    let extra = [("p.inc", "#undef P\n#define P(x) legacy##x\n")];
    check("pastes", "", &main, &extra, &["p.inc:2 P possibly 1 no_reason_recorded"]);
}

/// The first definition names `other::legacy`, the second the root.
#[test]
fn zz_a_second_definition_that_names_the_root_is_listed() {
    let main = format!(
        "{TWO}namespace other {{ namespace legacy {{ inline int stays() {{ return 3; }} }} }}\n\
         #include \"t.inc\"\nnamespace other {{ inline int x() {{ return D; }} }}\n\
         #include \"t.inc\"\nint main() {{ return legacy::moved() + other::x() + D; }}\n"
    );
    let extra = [("t.inc", "#undef D\n#define D legacy::stays()\n")];
    for (mode, options) in MODES {
        let run = listed(&format!("zz-partial-{mode}"), "c++23", options, STAY, &main, &extra);
        assert_eq!(run.lines().len(), 1, "{mode}: {}", run.stdout);
    }
}

/// `o::legacy` is `outer::legacy` through an alias.
#[test]
fn zz_the_root_through_an_alias_of_its_parent() {
    let main = format!(
        "namespace outer {{ {TWO}}}\nnamespace o = outer;\n#define M o::legacy::stays()\n\
         int main() {{ return outer::legacy::moved() + M; }}\n"
    );
    for (mode, options) in MODES {
        let options = [options, &["--from", "outer::legacy", "--to", "outer::acme"]].concat();
        let policy = "stay outer::legacy::stays()\n";
        let run = listed(&format!("zz-alias-{mode}"), "c++23", &options, policy, &main, &[]);
        assert_eq!(
            run.lines(),
            ["m.cpp:4 M possibly 1 stays outer::legacy::stays()"],
            "{mode}: {}",
            run.stdout
        );
    }
}

/// Five entities stay; the row names four and counts five.
#[test]
fn zz_five_entities_that_stay() {
    let main = "namespace legacy { inline int moved() { return 1; }\n\
                inline int a() { return 1; } inline int b() { return 1; } inline int c() { return 1; }\n\
                inline int d() { return 1; } inline int e() { return 1; } }\n\
                #define M legacy::a() + legacy::b() + legacy::c() + legacy::d() + legacy::e()\n\
                int main() { return legacy::moved() + M; }\n";
    let policy = "stay legacy::a()\nstay legacy::b()\nstay legacy::c()\nstay legacy::d()\nstay legacy::e()\n";
    let run = listed("zz-five", "c++23", ENGINE, policy, main, &[]);
    let kept = rows(run.report(), "rows")[0].get("kept").unwrap();
    assert_eq!(get_u64(kept, "count"), Some(5), "{}", run.stdout);
    assert!(run.stdout.contains("legacy::d() and 1 more\n"), "{}", run.stdout);
}

/// The header itself expands the macro, so the three commands record one blob of it.
#[test]
fn zz_three_commands_that_share_the_facts_of_a_header() {
    let header =
        format!("#pragma once\n{TWO}#define K legacy::stays()\ninline int k() {{ return K; }}\n");
    let second = "#include \"k.h\"\nint second() { return k(); }\n";
    let third = "#include \"k.h\"\nint thirds() { return k(); }\n";
    let main = "#include \"k.h\"\nint main() { return legacy::moved() + k(); }\n";
    let extra = [("k.h", header.as_str()), ("b.cpp", second), ("c.cpp", third)];
    check("shared", STAY, main, &extra, &["k.h:3 K 3 stays legacy::stays()"]);
}
