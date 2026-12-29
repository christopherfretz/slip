//! WP-947, `spec/edits.md` §8.4: a rename over every build there is. A place
//! that spells the old name and that no build compiles does not refuse the
//! write. It is listed, and it is written too, unjudged, when every reader's
//! preprocessor dropped it with a macro argument.
use super::{Out, Tree};

const DEF: &str = "int f(int x) { return x + 1; }\n";
/// The library's `assert`, reduced.
const ASSERT: &str = "void fail();\n\
    #ifdef NDEBUG\n\
    #define assert(e) ((void)0)\n\
    #else\n\
    #define assert(e) ((e) ? (void)0 : fail())\n\
    #endif\n";

/// `src/a.cpp` of `text`, and one command for it per entry of `flags`.
fn tree(name: &str, text: &str, flags: &[&str]) -> Tree {
    let t = Tree::new(name);
    t.write("inc/assert.h", ASSERT);
    t.write("src/a.cpp", text);
    let dir = t.root.to_str().unwrap();
    let rows: Vec<String> = flags
        .iter()
        .enumerate()
        .map(|(i, f)| {
            format!(
                "{{\"directory\": \"{dir}\", \"file\": \"src/a.cpp\", \"output\": \"{i}.o\", \
                 \"command\": \"clang++ -std=c++17 -Iinc {f} -c src/a.cpp -o {i}.o\"}}"
            )
        })
        .collect();
    t.write("cdb.json", &format!("[\n{}\n]\n", rows.join(",\n")));
    t
}

/// `slip rename` of `f` to `f2` with `--write`, under a plan that declares
/// the closed world or does not.
fn rename(t: &Tree, closed: bool, extra: &[&str]) -> Out {
    rename_from(t, "f", closed, extra)
}

fn rename_from(t: &Tree, from: &str, closed: bool, extra: &[&str]) -> Out {
    let mut plan = vec!["plan", "--db", "cdb.json", "--store", "store"];
    plan.extend(closed.then_some("--closed-world"));
    let plan = t.slip(&plan);
    assert_eq!(plan.code(), Some(0), "{plan:?}");
    let id = plan.id("plan");
    let mut args = vec![
        "rename", "--plan", &id, "--from", from, "--to", "f2", "--owned", "src", "--store",
        "store", "-j", "2", "--write",
    ];
    args.extend_from_slice(extra);
    t.slip(&args)
}

/// The lines about places, with the tree's root cut off.
fn places(t: &Tree, out: &Out) -> Vec<String> {
    let root = format!("{}/", t.root.to_str().unwrap());
    let ours = |l: &&str| l.starts_with("renamed ") || l.starts_with("place ");
    out.stdout.lines().filter(ours).map(|l| l.replace(&root, "")).collect()
}

#[track_caller]
fn written(t: &Tree, out: &Out, text: &str, lines: &[&str]) {
    assert_eq!(places(t, out), lines, "{out:?}");
    assert_eq!(t.read("src/a.cpp"), text, "{out:?}");
    assert!(out.has_line("state verified"), "{out:?}");
    assert_eq!(out.code(), Some(0), "{out:?}");
}

fn asserted() -> String {
    format!("#include <assert.h>\n{DEF}void g(int x) {{ assert(f(x)); }}\n")
}

fn renamed(text: &str) -> String {
    text.replace("f(", "f2(").replace("if2(", "if(")
}

// 1. The argument every reader dropped is written, and said to be unjudged.
#[test]
fn wp947_a_dropped_assert_argument_is_written_unjudged() {
    let t = tree("wp947-assert", &asserted(), &["-DNDEBUG"]);
    let out = rename(&t, true, &[]);
    written(
        &t,
        &out,
        &renamed(&asserted()),
        &[
            "renamed 1 places; 1 written unjudged; 0 left",
            "place src/a.cpp:3:24: dropped_argument, not judged, compiled in no build",
        ],
    );
    assert!(out.has_line("state verified_with_residue"), "{out:?}");
}

// 2. An operand of `#` or `##` names something else: it is left.
#[test]
fn wp947_a_label_is_left() {
    let label = "#define LABEL(a, b) struct a##_##b {}; const char *n = #b;\nLABEL(T, f)\n";
    let t = tree("wp947-label", &format!("{DEF}{label}"), &[""]);
    let out = rename(&t, true, &[]);
    written(
        &t,
        &out,
        &format!("{}{label}", renamed(DEF)),
        &[
            "renamed 1 places; 0 written unjudged; 1 left",
            "place src/a.cpp:3:10: made_operand, left",
        ],
    );
}

// 3. A group no build enters is left.
#[test]
fn wp947_a_skipped_group_is_left() {
    let skipped = "#ifdef NEVER\nint n = f(1);\n#endif\n";
    let t = tree("wp947-skipped", &format!("{DEF}{skipped}"), &[""]);
    let out = rename(&t, true, &[]);
    written(
        &t,
        &out,
        &format!("{}{skipped}", renamed(DEF)),
        &["renamed 1 places; 0 written unjudged; 1 left", "place src/a.cpp:3:9: other, left"],
    );
}

// 4. Another entity of the same spelling is named in the file: whose name
// the dropped one is, no record says.
#[test]
fn wp947_beside_another_entitys_name_the_argument_is_left() {
    let head = "#include <assert.h>\nnamespace o { int f(int); }\n";
    let tail = "int h() { return o::f(1); }\nvoid g(int x) { assert(f(x)); }\n";
    let t = tree("wp947-other", &format!("{head}{DEF}{tail}"), &["-DNDEBUG"]);
    let out = rename(&t, true, &[]);
    written(
        &t,
        &out,
        &format!("{head}{}{tail}", renamed(DEF)),
        &[
            "renamed 1 places; 0 written unjudged; 1 left",
            "place src/a.cpp:5:24: dropped_argument, left",
        ],
    );
}

// The same of a name the parser received and that names no entity: here the
// namespace of an attribute.
#[test]
fn wp947_beside_a_name_of_nothing_the_argument_is_left() {
    let tail = "[[f::x]] int h();\n";
    let t = tree("wp947-received", &format!("{}{tail}", asserted()), &["-DNDEBUG"]);
    let out = rename(&t, true, &[]);
    let after = asserted().replace(DEF, &renamed(DEF));
    written(
        &t,
        &out,
        &format!("{after}{tail}"),
        &[
            "renamed 1 places; 0 written unjudged; 2 left",
            "place src/a.cpp:3:24: dropped_argument, left",
            "place src/a.cpp:4:3: other, left",
        ],
    );
}

// 5. A build that compiles the argument judges it.
#[test]
fn wp947_an_argument_one_build_compiles_is_judged() {
    let t = tree("wp947-both", &asserted(), &["-DNDEBUG", ""]);
    let out = rename(&t, true, &[]);
    written(&t, &out, &renamed(&asserted()), &["renamed 2 places; 0 written unjudged; 0 left"]);
    assert_eq!(super::last_state(&out), Some("verified"), "{out:?}");
}

// 6. An argument handed on to another macro was expanded: it is left.
#[test]
fn wp947_an_argument_handed_on_is_left() {
    let head = "#include <assert.h>\n#define CHECK(x) assert(x)\n";
    let tail = "void g(int x) { CHECK(f(x)); }\n";
    let t = tree("wp947-nested", &format!("{head}{DEF}{tail}"), &["-DNDEBUG"]);
    let out = rename(&t, true, &[]);
    written(
        &t,
        &out,
        &format!("{head}{}{tail}", renamed(DEF)),
        &["renamed 1 places; 0 written unjudged; 1 left", "place src/a.cpp:4:23: other, left"],
    );
}

// 7. With `--strict-residue`, and in an open world, nothing is written.
#[test]
fn wp947_strict_or_open_refuses_and_names_the_place() {
    for (name, closed, extra) in
        [("wp947-strict", true, &["--strict-residue"][..]), ("wp947-open", false, &[])]
    {
        let t = tree(name, &asserted(), &["-DNDEBUG"]);
        let out = rename(&t, closed, extra);
        assert_eq!(out.code(), Some(1), "{out:?}");
        assert_eq!(t.read("src/a.cpp"), asserted(), "{out:?}");
        assert_eq!(places(&t, &out), [""; 0], "{out:?}");
        let a = t.path("src/a.cpp");
        assert!(out.has_line(&format!("residue not_compiled: {}:3:24", a.display())), "{out:?}");
        assert!(out.stderr.contains("(residue 1) does not permit `--write`"), "{out:?}");
    }
}

// 8. A `dependent` place needs `--allow-residue`, whatever stands beside it.
#[test]
fn wp947_a_dependent_place_keeps_todays_gate() {
    let unit = "#include \"s.h\"\n#include <assert.h>\nvoid g(S s) { assert(s.f()); }\n";
    let header = "struct S {\n  int f() { return 1; }\n};\n";
    let call = "template <class T> int d(T t) { return t.f(); }\n";
    for (name, extra) in [
        ("wp947-dependent", &["--dependent", "leave"][..]),
        ("wp947-allowed", &["--dependent", "leave", "--allow-residue"]),
    ] {
        let t = tree(name, unit, &["-DNDEBUG"]);
        t.write("src/s.h", &format!("{header}{call}"));
        let out = rename_from(&t, "S::f", true, extra);
        assert_eq!(out.code(), Some(1), "{out:?}");
        assert_eq!(
            places(&t, &out),
            [
                "renamed 1 places; 1 written unjudged; 1 left",
                "place src/a.cpp:3:24: dropped_argument, not judged, compiled in no build",
                "place src/s.h:4:42: dependent, left",
            ]
        );
        assert!(out.has_line("residue: dependent 1, not_compiled 1,"), "{out:?}");
        let written = extra.contains(&"--allow-residue");
        assert_eq!(out.has_line("written 2 file(s)"), written, "{out:?}");
        assert_eq!(t.read("src/a.cpp"), if written { renamed(unit) } else { unit.to_owned() });
        let refused = out.stderr.contains("(residue 2) does not permit `--write`");
        assert_eq!(refused, !written, "{out:?}");
    }
}

// A place is dropped only if every reader of its file says so: one of the
// two readers of the header never enters the group it is in.
#[test]
fn wp947_a_place_only_one_reader_dropped_is_left() {
    let guarded = "#ifdef CHECKED\n#include <assert.h>\ninline void g(int x) { assert(f(x)); }\n\
                   #endif\n";
    let run = |name, flags: &[&str]| {
        let t = tree(name, "#include \"h.h\"\nint a = f(1);\n", flags);
        t.write("src/h.h", &format!("inline {DEF}{guarded}"));
        let out = rename(&t, true, &[]);
        assert_eq!(out.code(), Some(0), "{out:?}");
        assert_eq!(t.read("src/a.cpp"), "#include \"h.h\"\nint a = f2(1);\n", "{out:?}");
        (places(&t, &out), t.read("src/h.h"))
    };
    let (lines, header) = run("wp947-one", &["-DNDEBUG -DCHECKED", "-DNDEBUG"]);
    assert_eq!(
        lines,
        ["renamed 2 places; 0 written unjudged; 1 left", "place src/h.h:4:31: other, left",]
    );
    assert_eq!(header, format!("inline {}{guarded}", renamed(DEF)));
    // Both readers enter it: written, and counted for both.
    let (lines, header) = run("wp947-each", &["-DNDEBUG -DCHECKED", "-DNDEBUG -DCHECKED=2"]);
    assert_eq!(
        lines,
        [
            "renamed 2 places; 1 written unjudged; 0 left",
            "place src/h.h:4:31: dropped_argument, not judged, compiled in no build",
        ]
    );
    assert_eq!(header, format!("inline {}{}", renamed(DEF), renamed(guarded)));
}

// The edit set and the result say of a place what the report says.
#[test]
fn wp947_the_records_mark_the_unjudged_edit() {
    use slip_model::result::{Category, residue_reasons};
    let t = tree("wp947-records", &asserted(), &["-DNDEBUG"]);
    let out = rename(&t, true, &[]);
    let set = super::edit_set(&t, "store", &out.id("edits"));
    let marked: Vec<_> = set.edits.iter().map(|e| (e.is_unjudged(), e.subjects.len())).collect();
    assert_eq!(marked, [(false, 1), (true, 0)]);
    let id = out.id("result");
    let file = t.path("store").join("results").join(format!("{id}.rslt"));
    let result = super::TransformResult::from_bytes(&std::fs::read(file).unwrap()).unwrap();
    let residue: Vec<_> = result.residue.iter().map(|r| (r.category, r.reasons)).collect();
    let reasons = residue_reasons::DROPPED_ARGUMENT | residue_reasons::UNJUDGED;
    assert_eq!(residue, [(Category::NotCompiled, reasons)]);
    // A later `apply` of the stored result asks for the option.
    t.write("src/a.cpp", &asserted());
    let apply = ["apply", "--result", &id, "--write", "--store", "store"];
    assert_eq!(t.slip(&apply).code(), Some(1));
    assert_eq!(t.read("src/a.cpp"), asserted());
    let allowed = t.slip(&[&apply[..], &["--allow-residue"]].concat());
    assert_eq!(allowed.code(), Some(0), "{allowed:?}");
    assert_eq!(t.read("src/a.cpp"), renamed(&asserted()));
}

// `--strict-residue` and `--allow-residue` ask for opposite things.
#[test]
fn wp947_strict_and_allow_together_are_a_usage_error() {
    let t = tree("wp947-usage", &asserted(), &["-DNDEBUG"]);
    let out = rename(&t, true, &["--strict-residue", "--allow-residue"]);
    assert_eq!(out.code(), Some(2), "{out:?}");
    assert!(out.stderr.contains("`--allow-residue` and `--strict-residue`"), "{out:?}");
}
