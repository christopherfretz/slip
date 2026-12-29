//! WP-947 and WP-962, `spec/edits.md` §8.4: a rename over every build there
//! is. A place that spells the old name and that no build compiles does not
//! refuse the write. It is left and listed. With `--write-unjudged` one that
//! every reader's preprocessor dropped with a macro argument is written too,
//! unjudged.
use super::{Out, Tree};

/// The option that writes a dropped argument, unjudged.
const UNJUDGED: &[&str] = &["--write-unjudged"];
/// Without the option and with it: a test over both says that the option
/// does not reach its place.
const EITHER: [&[&str]; 2] = [&[], UNJUDGED];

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

/// The residue alone refused the write: exit 1 with `lines`, and each file of `files` (of the
/// tree, under `src/`) as it was.
#[track_caller]
fn refused(t: &Tree, out: &Out, files: &[(&str, &str)], lines: &[&str]) {
    assert_eq!(places(t, out), lines, "{out:?}");
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_eq!(super::last_state(out), Some("verified_with_residue"), "{out:?}");
    assert!(out.stderr.contains(") does not permit `--write`"), "{out:?}");
    for (file, text) in files {
        assert_eq!(&t.read(file), text, "{out:?}");
    }
}

// 1. The argument every reader dropped is left, and listed; with the option
// it is written, and said to be unjudged.
#[test]
fn wp947_a_dropped_assert_argument_is_written_unjudged() {
    let t = tree("wp947-assert", &asserted(), &["-DNDEBUG"]);
    let out = rename(&t, true, &[]);
    written(
        &t,
        &out,
        &asserted().replace(DEF, &renamed(DEF)),
        &[
            "renamed 1 places; 0 written unjudged; 1 left",
            "place src/a.cpp:3:24: dropped_argument, left",
        ],
    );
    assert!(out.has_line("state verified_with_residue"), "{out:?}");
    t.write("src/a.cpp", &asserted());
    let out = rename(&t, true, UNJUDGED);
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
    for (name, extra) in ["wp947-other", "wp947-other-unjudged"].into_iter().zip(EITHER) {
        let t = tree(name, &format!("{head}{DEF}{tail}"), &["-DNDEBUG"]);
        let out = rename(&t, true, extra);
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
}

// The same of a name the parser received and that no claim is about, here
// the namespace of an attribute. It is compiled: the gate of today.
#[test]
fn wp947_beside_a_name_of_nothing_the_argument_is_left() {
    let text = format!("{}[[f::x]] int h();\n", asserted());
    for (name, extra) in ["wp947-received", "wp947-received-unjudged"].into_iter().zip(EITHER) {
        let t = tree(name, &text, &["-DNDEBUG"]);
        let out = rename(&t, true, extra);
        let lines = [
            "renamed 1 places; 0 written unjudged; 2 left",
            "place src/a.cpp:3:24: dropped_argument, left",
            "place src/a.cpp:4:3: received, left",
        ];
        refused(&t, &out, &[("src/a.cpp", &text)], &lines);
        let out = rename(&t, true, &[&["--allow-residue"], extra].concat());
        assert_eq!(places(&t, &out), lines, "{out:?}");
        assert_eq!(t.read("src/a.cpp"), text.replace(DEF, &renamed(DEF)), "{out:?}");
    }
}

// A place a compiler reads and no claim is about stops the write: left as
// it is, `copy(f)` names nothing, or silently another `f`.
#[test]
fn wp947_a_received_place_keeps_todays_gate() {
    let cold = "__attribute__((cold)) void f() {}\n";
    let copy = "__attribute__((copy(f))) void g();\nvoid (*u)() = f;\n";
    let hot = "namespace n {\n__attribute__((hot)) void f() {}\n";
    for (name, from, text, line, edits) in [
        ("wp947-copy", "f", format!("{cold}{copy}"), 2, 2),
        ("wp947-copy-other", "n::f", format!("{cold}{hot}{copy}}}\n"), 4, 2),
    ] {
        let t = tree(name, &text, &[""]);
        let out = rename_from(&t, from, true, &[]);
        let place = format!("place src/a.cpp:{line}:21: received, left");
        let renamed = format!("renamed {edits} places; 0 written unjudged; 1 left");
        refused(&t, &out, &[("src/a.cpp", &text)], &[&renamed, &place]);
    }
}

// The same when the parser received the name through a macro, and when it
// was joined with nothing on the way.
#[test]
fn wp947_a_name_received_through_a_macro_keeps_todays_gate() {
    let tail = "void g();\nvoid (*u)() = f;\n";
    for (name, macros, attribute, at, class) in [
        ("wp947-id", "#define ID(x) x\n", "ID(f)", "3:24", "received"),
        ("wp947-body", "#define F f\n", "F", "2:11", "received"),
        ("wp947-cat", "#define CAT(a, b) a##b\n", "CAT(f, )", "3:25", "received"),
    ] {
        let text = format!("void f() {{}}\n{macros}__attribute__((copy({attribute}))) {tail}");
        let t = tree(name, &text, &[""]);
        let out = rename(&t, true, &[]);
        let place = format!("place src/a.cpp:{at}: {class}, left");
        let lines = ["renamed 2 places; 0 written unjudged; 1 left", place.as_str()];
        refused(&t, &out, &[("src/a.cpp", &text)], &lines);
    }
}

// A `#pragma` is read by the compiler, and no record says what it names:
// written on the line, or in the operand of `_Pragma`.
#[test]
fn wp947_a_name_in_a_pragma_keeps_todays_gate() {
    let head = "void f() {}\n";
    for (name, tail, at) in [
        ("wp947-pragma", "#pragma redefine_extname f q\n", "2:26"),
        ("wp947-pragma-op", "#define P(x) _Pragma(#x)\nP(redefine_extname f q)\n", "3:20"),
    ] {
        let text = format!("{head}{tail}");
        let t = tree(name, &text, &[""]);
        let out = rename(&t, true, &[]);
        let place = format!("place src/a.cpp:{at}: not_classified, left");
        let lines = ["renamed 1 places; 0 written unjudged; 1 left", place.as_str()];
        refused(&t, &out, &[("src/a.cpp", &text)], &lines);
    }
}

// The preprocessor's own directives, a macro nobody expands and a macro of
// the old name are read by no compiler proper: listed, and written.
#[test]
fn wp947_a_name_only_the_preprocessor_reads_is_left() {
    let tail = "#if f\n#endif\n#define UNUSED f(1)\n#ifdef f\n#endif\n\
                #define f(x) (x)\nint n = f(1);\n#undef f\n";
    let t = tree("wp947-directives", &format!("{DEF}{tail}"), &[""]);
    let out = rename(&t, true, &[]);
    written(
        &t,
        &out,
        &format!("{}{tail}", renamed(DEF)),
        &[
            "renamed 1 places; 0 written unjudged; 6 left",
            "place src/a.cpp:2:5: other, left",
            "place src/a.cpp:4:16: other, left",
            "place src/a.cpp:5:8: other, left",
            "place src/a.cpp:7:9: other, left",
            "place src/a.cpp:8:9: other, left",
            "place src/a.cpp:9:8: other, left",
        ],
    );
}

// A header that one reader enters by another of its names is one file: what
// that reader received there stands.
#[test]
fn wp947_a_place_received_under_another_name_of_the_file_keeps_todays_gate() {
    let header = "#include <assert.h>\ninline void g() { assert(f(1)); }\n\
                  #ifdef COPY\n__attribute__((copy(f))) void c();\n#endif\n";
    let text = format!("{DEF}#ifdef COPY\n#include \"z.h\"\n#else\n#include \"h.h\"\n#endif\n");
    for (name, extra) in ["wp947-two-names", "wp947-two-names-unjudged"].into_iter().zip(EITHER) {
        let t = tree(name, &text, &["-DNDEBUG", "-DNDEBUG -DCOPY"]);
        t.write("src/h.h", header);
        std::fs::hard_link(t.path("src/h.h"), t.path("src/z.h")).unwrap();
        let out = rename(&t, true, extra);
        let lines = [
            "renamed 1 places; 0 written unjudged; 2 left",
            "place src/h.h:2:26: dropped_argument, left",
            "place src/h.h:4:21: received, left",
        ];
        refused(&t, &out, &[("src/a.cpp", &text), ("src/h.h", header)], &lines);
    }
}

// A byte-order mark moves no offset: classed and written as any other.
#[test]
fn wp947_a_file_with_a_byte_order_mark_is_written() {
    let text = format!("\u{feff}{}", asserted());
    let t = tree("wp947-bom", &text, &["-DNDEBUG"]);
    let out = rename(&t, true, &[]);
    written(
        &t,
        &out,
        &text.replace(DEF, &renamed(DEF)),
        &[
            "renamed 1 places; 0 written unjudged; 1 left",
            "place src/a.cpp:3:24: dropped_argument, left",
        ],
    );
    t.write("src/a.cpp", &text);
    let out = rename(&t, true, UNJUDGED);
    written(
        &t,
        &out,
        &renamed(&text),
        &[
            "renamed 1 places; 1 written unjudged; 0 left",
            "place src/a.cpp:3:24: dropped_argument, not judged, compiled in no build",
        ],
    );
}

// Bytes that are not UTF-8 are replaced on loading, which moves the offsets
// after them: no place of the file is classed, and none is edited.
#[test]
fn wp947_a_recoded_file_is_not_classed() {
    let header: &[u8] =
        b"// J\xF6rg\n#include <assert.h>\ninline void g(int x) { assert(f(x)); }\n";
    let unit = format!("{DEF}#include \"h.h\"\nint u = f(1);\n");
    for (name, extra) in ["wp947-latin1", "wp947-latin1-unjudged"].into_iter().zip(EITHER) {
        let t = tree(name, &unit, &["-DNDEBUG"]);
        std::fs::write(t.path("src/h.h"), header).unwrap();
        let lines = [
            "renamed 2 places; 0 written unjudged; 1 left",
            "place src/h.h:3:31: not_classified, left",
        ];
        let out = rename(&t, true, extra);
        refused(&t, &out, &[("src/a.cpp", &unit)], &lines);
        assert_eq!(std::fs::read(t.path("src/h.h")).unwrap(), header);
        let out = rename(&t, true, &[&["--allow-residue"], extra].concat());
        assert_eq!(places(&t, &out), lines, "{out:?}");
        assert_eq!(t.read("src/a.cpp"), renamed(&unit), "{out:?}");
        assert_eq!(std::fs::read(t.path("src/h.h")).unwrap(), header);
    }
}

// A reader that did not parse says nothing of any place: the option is
// asked for, and no argument is written unjudged.
#[test]
fn wp947_beside_a_reader_without_a_parse_nothing_is_unjudged() {
    let lines = [
        "renamed 1 places; 0 written unjudged; 1 left",
        "place src/a.cpp:3:24: dropped_argument, left",
    ];
    let run = |name, extra: &[&str]| {
        let t = tree(name, &asserted(), &["-DNDEBUG"]);
        t.write("src/b.cpp", "int x = ;\n");
        let dir = t.root.to_str().unwrap();
        let rows = ["a", "b"].map(|u| {
            format!(
                "{{\"directory\": \"{dir}\", \"file\": \"src/{u}.cpp\", \"command\": \
                 \"clang++ -std=c++17 -Iinc -DNDEBUG -c src/{u}.cpp\"}}"
            )
        });
        t.write("cdb.json", &format!("[\n{}\n]\n", rows.join(",\n")));
        let out = rename(&t, true, extra);
        (t, out)
    };
    for (names, extra) in [
        ["wp947-unparsed", "wp947-unparsed-allowed"],
        ["wp947-unparsed-unjudged", "wp947-unparsed-allowed-unjudged"],
    ]
    .into_iter()
    .zip(EITHER)
    {
        let (t, out) = run(names[0], &[&["--allow-unparsed"], extra].concat());
        refused(&t, &out, &[("src/a.cpp", &asserted())], &lines);
        let allowed = [&["--allow-unparsed", "--allow-residue"], extra].concat();
        let (t, out) = run(names[1], &allowed);
        assert_eq!(places(&t, &out), lines, "{out:?}");
        assert_eq!(t.read("src/a.cpp"), asserted().replace(DEF, &renamed(DEF)), "{out:?}");
    }
}

// A dropped argument that calls a macro of the old name is not the
// function's.
#[test]
fn wp947_beside_a_macro_of_the_name_the_argument_is_left() {
    let head = "#include <assert.h>\n";
    let tail = "#define f(x) (x)\nvoid g(int y) { assert(f(y)); }\n#undef f\n";
    let text =
        |f: &str| format!("{head}{}int u = {f}(1);\n{tail}", DEF.replace("f(", &format!("{f}(")));
    for (name, extra) in ["wp947-macro", "wp947-macro-unjudged"].into_iter().zip(EITHER) {
        let t = tree(name, &text("f"), &["-DNDEBUG"]);
        let out = rename(&t, true, extra);
        written(
            &t,
            &out,
            &text("f2"),
            &[
                "renamed 2 places; 0 written unjudged; 3 left",
                "place src/a.cpp:4:9: other, left",
                "place src/a.cpp:5:24: other, left",
                "place src/a.cpp:6:8: other, left",
            ],
        );
    }
}

// Beside a name of that spelling that no reader resolved, whose name the
// dropped one is, no record says.
#[test]
fn wp947_beside_an_unresolved_name_the_argument_is_left() {
    let text = "#include <assert.h>\nstruct S { bool f() const { return true; } };\n\
                bool g(S s) { assert(s.f()); return s.f(); }\n\
                template <class T> void t(T a) { a.f(); }\n";
    for (name, extra) in ["wp947-unresolved", "wp947-unresolved-unjudged"].into_iter().zip(EITHER) {
        let t = tree(name, text, &["-DNDEBUG"]);
        let out = rename_from(&t, "S::f", true, &[&["--dependent", "leave"], extra].concat());
        let lines = [
            "renamed 2 places; 0 written unjudged; 2 left",
            "place src/a.cpp:3:24: dropped_argument, left",
            "place src/a.cpp:4:36: dependent, left",
        ];
        refused(&t, &out, &[("src/a.cpp", text)], &lines);
    }
}

// A file with another name gets no unjudged edit: `apply` would refuse the
// whole run for it.
#[test]
fn wp947_a_file_with_two_names_is_left() {
    let unit = format!("{DEF}#include \"h.h\"\nint u = f(1);\n");
    let header = "#include <assert.h>\ninline void g(int x) { assert(f(x)); }\n";
    for (name, extra) in ["wp947-linked", "wp947-linked-unjudged"].into_iter().zip(EITHER) {
        let t = tree(name, &unit, &["-DNDEBUG"]);
        t.write("src/h.h", header);
        std::fs::hard_link(t.path("src/h.h"), t.path("src/h_link.h")).unwrap();
        let out = rename(&t, true, extra);
        written(
            &t,
            &out,
            &renamed(&unit),
            &[
                "renamed 2 places; 0 written unjudged; 1 left",
                "place src/h.h:2:31: dropped_argument, left",
            ],
        );
        assert_eq!(t.read("src/h.h"), header);
    }
}

// A stated limit: no record says whose name a dropped token is, and no
// record of the file gives the spelling to another entity (the member is
// declared in a header, and used in this file only where it is dropped).
// With the option it is written, and listed as judged by no build. Every
// build there is still compiles; one without `-DNDEBUG` would not. Without
// the option it is left, which is right here.
#[test]
fn limit_wp947_a_dropped_member_of_the_same_name_is_written_unjudged() {
    let text = |f: &str, member: &str| {
        format!(
            "#include <assert.h>\n#include \"s.h\"\nint {f}(int x) {{ return x; }}\n\
             int u = {f}(1);\nvoid g(S s) {{ assert(s.{member}()); }}\n"
        )
    };
    let t = tree("wp947-limit-member", &text("f", "f"), &["-DNDEBUG"]);
    t.write("src/s.h", "struct S { bool f() const { return true; } };\n");
    let out = rename(&t, true, &[]);
    written(
        &t,
        &out,
        &text("f2", "f"),
        &[
            "renamed 2 places; 0 written unjudged; 1 left",
            "place src/a.cpp:5:24: dropped_argument, left",
        ],
    );
    t.write("src/a.cpp", &text("f", "f"));
    let out = rename(&t, true, UNJUDGED);
    written(
        &t,
        &out,
        &text("f2", "f2"),
        &[
            "renamed 2 places; 1 written unjudged; 0 left",
            "place src/a.cpp:5:24: dropped_argument, not judged, compiled in no build",
        ],
    );
    assert_eq!(t.read("src/s.h"), "struct S { bool f() const { return true; } };\n");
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
    for (name, extra) in ["wp947-nested", "wp947-nested-unjudged"].into_iter().zip(EITHER) {
        let t = tree(name, &format!("{head}{DEF}{tail}"), &["-DNDEBUG"]);
        let out = rename(&t, true, extra);
        written(
            &t,
            &out,
            &format!("{head}{}{tail}", renamed(DEF)),
            &["renamed 1 places; 0 written unjudged; 1 left", "place src/a.cpp:4:23: other, left"],
        );
    }
}

// 7. With `--strict-residue`, and in an open world, nothing is written;
// `--write-unjudged` opens no open world.
#[test]
fn wp947_strict_or_open_refuses_and_names_the_place() {
    for (name, closed, extra) in [
        ("wp947-strict", true, &["--strict-residue"][..]),
        ("wp947-open", false, &[]),
        ("wp947-open-unjudged", false, UNJUDGED),
    ] {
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
    let left = [
        "renamed 1 places; 0 written unjudged; 2 left",
        "place src/a.cpp:3:24: dropped_argument, left",
        "place src/s.h:4:42: dependent, left",
    ];
    let unjudged = [
        "renamed 1 places; 1 written unjudged; 1 left",
        "place src/a.cpp:3:24: dropped_argument, not judged, compiled in no build",
        "place src/s.h:4:42: dependent, left",
    ];
    for (name, extra, lines) in [
        ("wp947-dependent", &[][..], left),
        ("wp947-allowed", &["--allow-residue"], left),
        ("wp947-dependent-unjudged", UNJUDGED, unjudged),
        ("wp947-allowed-unjudged", &["--allow-residue", "--write-unjudged"], unjudged),
    ] {
        let t = tree(name, unit, &["-DNDEBUG"]);
        t.write("src/s.h", &format!("{header}{call}"));
        let out = rename_from(&t, "S::f", true, &[&["--dependent", "leave"], extra].concat());
        assert_eq!(out.code(), Some(1), "{out:?}");
        assert_eq!(places(&t, &out), lines, "{out:?}");
        assert!(out.has_line("residue: dependent 1, not_compiled 1,"), "{out:?}");
        let written = extra.contains(&"--allow-residue");
        let edited = lines == unjudged;
        let files = if edited { "written 2 file(s)" } else { "written 1 file(s)" };
        assert_eq!(out.has_line(files), written, "{out:?}");
        let ours = if written && edited { renamed(unit) } else { unit.to_owned() };
        assert_eq!(t.read("src/a.cpp"), ours, "{out:?}");
        assert_eq!(t.read("src/s.h").contains("int f2()"), written, "{out:?}");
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
    let run = |name, flags: &[&str], extra: &[&str]| {
        let t = tree(name, "#include \"h.h\"\nint a = f(1);\n", flags);
        t.write("src/h.h", &format!("inline {DEF}{guarded}"));
        let out = rename(&t, true, extra);
        assert_eq!(out.code(), Some(0), "{out:?}");
        assert_eq!(t.read("src/a.cpp"), "#include \"h.h\"\nint a = f2(1);\n", "{out:?}");
        (places(&t, &out), t.read("src/h.h"))
    };
    let one = ["-DNDEBUG -DCHECKED", "-DNDEBUG"];
    for (name, extra) in ["wp947-one", "wp947-one-unjudged"].into_iter().zip(EITHER) {
        let (lines, header) = run(name, &one, extra);
        assert_eq!(
            lines,
            ["renamed 2 places; 0 written unjudged; 1 left", "place src/h.h:4:31: other, left",]
        );
        assert_eq!(header, format!("inline {}{guarded}", renamed(DEF)));
    }
    // Both readers enter it: dropped, and with the option written, counted
    // for both.
    let each = ["-DNDEBUG -DCHECKED", "-DNDEBUG -DCHECKED=2"];
    let (lines, header) = run("wp947-each", &each, &[]);
    assert_eq!(
        lines,
        [
            "renamed 2 places; 0 written unjudged; 1 left",
            "place src/h.h:4:31: dropped_argument, left",
        ]
    );
    assert_eq!(header, format!("inline {}{guarded}", renamed(DEF)));
    let (lines, header) = run("wp947-each-unjudged", &each, UNJUDGED);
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
    let dropped = residue_reasons::DROPPED_ARGUMENT;
    let only_judged = asserted().replace(DEF, &renamed(DEF));
    for (name, extra, edits, reasons, text) in [
        ("wp947-records-left", &[][..], &[(false, 1)][..], dropped, only_judged),
        (
            "wp947-records",
            UNJUDGED,
            &[(false, 1), (true, 0)],
            dropped | residue_reasons::UNJUDGED,
            renamed(&asserted()),
        ),
    ] {
        let t = tree(name, &asserted(), &["-DNDEBUG"]);
        let out = rename(&t, true, extra);
        let set = super::edit_set(&t, "store", &out.id("edits"));
        let marked: Vec<_> =
            set.edits.iter().map(|e| (e.is_unjudged(), e.subjects.len())).collect();
        assert_eq!(marked, edits, "{out:?}");
        let id = out.id("result");
        let file = t.path("store").join("results").join(format!("{id}.rslt"));
        let result = super::TransformResult::from_bytes(&std::fs::read(file).unwrap()).unwrap();
        let residue: Vec<_> = result.residue.iter().map(|r| (r.category, r.reasons)).collect();
        assert_eq!(residue, [(Category::NotCompiled, reasons)], "{out:?}");
        // A later `apply` of the stored result asks for the option.
        t.write("src/a.cpp", &asserted());
        let apply = ["apply", "--result", &id, "--write", "--store", "store"];
        assert_eq!(t.slip(&apply).code(), Some(1));
        assert_eq!(t.read("src/a.cpp"), asserted());
        let allowed = t.slip(&[&apply[..], &["--allow-residue"]].concat());
        assert_eq!(allowed.code(), Some(0), "{allowed:?}");
        assert_eq!(t.read("src/a.cpp"), text);
    }
}

// `--strict-residue` and `--allow-residue` ask for opposite things.
#[test]
fn wp947_strict_and_allow_together_are_a_usage_error() {
    let t = tree("wp947-usage", &asserted(), &["-DNDEBUG"]);
    let out = rename(&t, true, &["--strict-residue", "--allow-residue"]);
    assert_eq!(out.code(), Some(2), "{out:?}");
    assert!(out.stderr.contains("`--allow-residue` and `--strict-residue`"), "{out:?}");
}

// WP-962: what one database leaves, a database of the debug build judges,
// alone and beside the other: the place is renamed as any other, without an
// option, and with it nothing is left for it to write.
#[test]
fn wp962_a_debug_database_judges_a_dropped_argument() {
    let left = ["renamed 1 places; 0 written unjudged; 1 left"];
    let judged = ["renamed 2 places; 0 written unjudged; 0 left"];
    let release = tree("wp962-release", &asserted(), &["-DNDEBUG"]);
    let out = rename(&release, true, &[]);
    assert_eq!(places(&release, &out)[..1], left, "{out:?}");
    assert_eq!(release.read("src/a.cpp"), asserted().replace(DEF, &renamed(DEF)), "{out:?}");
    for (name, flags, extra) in [
        ("wp962-both", &["-DNDEBUG", ""][..], &[][..]),
        ("wp962-debug", &[""], &[]),
        ("wp962-both-unjudged", &["-DNDEBUG", ""], UNJUDGED),
    ] {
        let t = tree(name, &asserted(), flags);
        let out = rename(&t, true, extra);
        written(&t, &out, &renamed(&asserted()), &judged);
        assert_eq!(super::last_state(&out), Some("verified"), "{out:?}");
        let set = super::edit_set(&t, "store", &out.id("edits"));
        assert!(set.edits.iter().all(|e| !e.is_unjudged()), "{out:?}");
    }
}

// WP-962: `--write-unjudged` asks for more than `--strict-residue` permits.
#[test]
fn wp962_unjudged_and_strict_together_are_a_usage_error() {
    let t = tree("wp962-usage", &asserted(), &["-DNDEBUG"]);
    let out = rename(&t, true, &["--write-unjudged", "--strict-residue"]);
    assert_eq!(out.code(), Some(2), "{out:?}");
    assert!(out.stderr.contains("`--write-unjudged` and `--strict-residue`"), "{out:?}");
    assert_eq!(t.read("src/a.cpp"), asserted(), "{out:?}");
}
