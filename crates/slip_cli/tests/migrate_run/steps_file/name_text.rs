//! WP-963, `spec/landed/migrate/WP-963.md`: a string that the compiler makes from a
//! name changes with the name, and one line of the steps file accepts that.
use super::super::case_scratch;
use super::super::emitted_images::ABSENT;
use super::super::emitted_rows::clang_for_images;
use super::super::wp1088_directive_under_the_judge::judgments;
use super::*;
use std::collections::BTreeSet;

const LINE: &str = "waive-class name-text \"names in the log # only\"\n";
const FIRST: &str = "first";
const ONLY: &str = "only";
const MODES: [&str; 2] = [FIRST, ONLY];
const DIGEST: &str = "--outcome-digest";
const CROSS: &str = "--cross-check-compiled";
/// Reduced from real code: a read-only template that names its own function.
const LIB: &str = "#pragma once\n\
    void fail(const char *where);\n\
    template <class T> struct Ptr {\n\
      T *p;\n\
      T *operator->() const { if (!p) fail(__PRETTY_FUNCTION__); return p; }\n\
    };\n";
const JOB: &str = "#include \"dep/lib.h\"\n\
    void fail(const char *) {}\n\
    namespace legacy { struct Job { int n; }; int run(Ptr<Job> j) { return j->n; } }\n\
    int main() { legacy::Job job{7}; return legacy::run({&job}); }\n";
const ROW: &str = "Ptr<legacy::Job>::operator->() const";

fn program<'a>(root: &'a Path, standard: &'a str, digest: &'a str, main: &str) -> Program<'a> {
    Program {
        root,
        standard,
        names: ["legacy", "acme"],
        main: main.to_owned(),
        files: vec![("dep/lib.h", LIB.to_owned())],
        options: vec![DIGEST, digest],
        another: false,
        compiler: Rc::new(clang()),
    }
}

fn root(tag: &str, standard: &str, digest: &str) -> case_scratch::Scratch {
    test_root(&format!("wp963-{tag}-{standard}-{digest}"))
}

fn what(item: &Value) -> [&str; 3] {
    ["class", "kind", "label"].map(|key| text(item, key))
}

const CLASS: [&str; 3] = ["change/name_text", "name_text", "conflict"];

/// The components of the rows that the item has as evidence.
fn components(item: &Value) -> Vec<Vec<String>> {
    let evidence = get_field(item, "evidence").unwrap();
    let digest = match get_field(evidence, "digest") {
        Some(Value::Array(digest)) => &digest[..],
        _ => &[],
    };
    let names = |row: &Value| {
        let Some(Value::Array(names)) = get_field(row, "components") else { panic!("{row:?}") };
        names.iter().map(|name| name.as_str().unwrap().to_owned()).collect()
    };
    digest.iter().map(names).collect()
}

/// The readers and rows of `waived_name_text`, and its items.
fn waived(summary: &Value) -> ([u64; 2], &[Value]) {
    let waived = get_field(summary, "waived_name_text").unwrap();
    (["readers", "rows"].map(|key| get_u64(waived, key).unwrap()), rows(waived, "items"))
}

/// Without the line, one item has it as the only step that is no workaround, and no
/// file proposes it. With it the image is published, and each row is told.
#[test]
fn wp963_the_line_accepts_a_name_in_a_string() {
    for standard in STANDARDS {
        for digest in MODES {
            let root = root("line", standard, digest);
            let program = program(&root, standard, digest, JOB);
            let items = program.refused("");
            let [item] = &items[..] else { panic!("{items:?}") };
            assert_eq!(what(item), CLASS);
            let steps = rows(item, "resolutions");
            assert_eq!(steps.len(), 1, "{steps:?}");
            assert_eq!(text(&steps[0], "line"), "waive-class name-text \"<reason>\"");
            assert_ne!(get_field(&steps[0], "workaround"), Some(&Value::Bool(true)));
            let message = text(item, "message");
            assert!(message.starts_with("1 row(s) ") && message.contains(ROW), "{message}");
            for file in ["steps.proposed", "steps.next"] {
                let proposed = fs::read_to_string(root.join("rounds").join(file)).unwrap();
                assert!(!proposed.contains("waive"), "{proposed}");
            }

            let (out, summary) = program.published(LINE);
            let first =
                "moved 2/2, declared stays 0, waived 0, waived_name_text 1 readers / 1 rows";
            assert!(out.starts_with(first), "{out}");
            let count = "\nwaived_name_text 1 readers / 1 rows: \"names in the log # only\"\n";
            assert!(out.contains(count), "{out}");
            assert!(out.contains(&format!("\nname text of {ROW} at ")), "{out}");
            let (counts, items) = waived(&summary);
            assert_eq!((counts, items.len()), ([1, 1], 1));
            assert!(text(&items[0], "reader").ends_with("src/m.cpp"));
            assert_eq!(text(&items[0], "name"), ROW);
            assert!(text(&items[0], "file").ends_with("dep/lib.h"));
            let offset = LIB.find("operator->").unwrap() as u64;
            assert_eq!(get_u64(&items[0], "offset"), Some(offset));
            assert_eq!(get_u64(&summary, "not_decided"), Some(1), "{out}");
            assert_eq!(get_u64(&summary, "decided_by_digest"), Some(0), "{out}");
            let alone = get_u64(&summary, "front_end_reading_only");
            assert_eq!(alone, Some(u64::from(digest == ONLY)), "{out}");
            assert_eq!(program.values(), [7, 7]);
        }
    }
}

/// Without a digest nothing tells such a string, so the line fails the run. Nor does it
/// go with what no `waive` goes with.
#[test]
fn wp963_the_line_needs_the_digest() {
    let root = test_root("wp963-needs");
    let mut program = program(&root, "c++17", FIRST, JOB);
    program.published(LINE);
    let needs = "`waive-class` in line 1 of the steps file needs the outcome digest";
    for options in [&[DIGEST, "off"][..], &[]] {
        program.options = options.to_vec();
        // Without the option there is no digest, which is the compiler's run.
        let _judge = options.is_empty().then(by_compiler);
        program.fails(LINE, needs);
    }
    program.options = vec![DIGEST, FIRST, "--passes", "2"];
    program.fails(LINE, "`waive-class` in line 1 of the steps file ");
    program.options = vec![DIGEST, FIRST];
    program.fails(&LINE.replace("name-text", "position"), "the one class is `name-text`");
    program.fails(&LINE.repeat(2), "a second `waive-class name-text`");
}

/// The line changes no other run: one whose judge accepts every reader says that it
/// accepted none.
#[test]
fn wp963_a_run_that_needs_no_line_can_have_it() {
    let root = test_root("wp963-none");
    let main = "namespace legacy { int g() { return 7; } }\nint main() { return legacy::g(); }\n";
    let program = program(&root, "c++17", FIRST, main);
    let (without, _) = program.published("");
    let (out, summary) = program.published(LINE);
    let first = "moved 1/1, declared stays 0, waived 0";
    assert!(without.starts_with(&format!("{first}; ")), "{without}");
    assert!(out.starts_with(&format!("{first}, waived_name_text 0 readers / 0 rows; ")), "{out}");
    assert_eq!(waived(&summary), ([0, 0], &[][..]));
}

/// Two readers of one row are one item, and each is counted. A list of more rows than a
/// shard keeps of other differences is whole.
#[test]
fn wp963_every_row_of_every_reader_is_told() {
    let root = test_root("wp963-every");
    let mut main = JOB.replace("int main()", "int more();\nint main()");
    main = main.replace("legacy::run({&job})", "legacy::run({&job}) + more() - 1770");
    let mut program = program(&root, "c++17", FIRST, &main);
    let functions: Vec<_> = (0..60)
        .map(|n| format!("int f{n}() {{ return __PRETTY_FUNCTION__[0] == 'i' ? {n} : 0; }}\n"))
        .collect();
    let calls: Vec<_> = (0..60).map(|n| format!("legacy::f{n}()")).collect();
    let more = format!(
        "#include \"dep/lib.h\"\nnamespace legacy {{ struct Job {{ int n; }};\n{}}}\n\
         int more() {{ legacy::Job job{{0}}; return Ptr<legacy::Job>{{&job}}->n + {}; }}\n",
        functions.concat(),
        calls.join(" + ")
    );
    program.files.push(("n.cpp", more));
    let items = program.refused("");
    let classes: Vec<_> = items.iter().map(what).collect();
    assert!(!classes.is_empty() && classes.iter().all(|of| *of == CLASS), "{classes:?}");
    let messages: Vec<_> = items.iter().map(|item| text(item, "message")).collect();
    assert!(messages.iter().any(|said| said.contains("61 row(s) ")), "{messages:?}");
    let (out, summary) = program.published(LINE);
    let (counts, items) = waived(&summary);
    assert_eq!((counts, items.len()), ([2, 62], 62), "{out}");
    assert_eq!(items.iter().filter(|item| text(item, "name") == ROW).count(), 2);
    for n in 0..60 {
        let name = format!("legacy::f{n}()");
        assert!(items.iter().any(|item| text(item, "name") == name), "{name}");
        assert!(out.contains(&format!("name text of {name} at ")), "{name}: {out}");
    }
    assert_eq!(program.values(), [7, 7]);
}

/// Verify cannot decide a row of the reader. The digest could accept it, and so can the
/// line.
#[test]
fn wp963_a_reader_that_verify_leaves_open_is_accepted_where_a_digest_is() {
    for digest in MODES {
        let root = root("open", "c++17", digest);
        let mut program = equal(&root, "c++17", "other");
        program.main += "namespace legacy { const char *who() { return __PRETTY_FUNCTION__; } }\n";
        program.options = vec![DIGEST, digest];
        let items = program.refused("");
        assert_eq!(items.iter().map(what).collect::<Vec<_>>(), [CLASS]);
        let steps = rows(&items[0], "resolutions");
        assert_eq!(text(&steps[1], "line"), "stay legacy::who()");
        assert_eq!(get_field(&steps[1], "workaround"), Some(&Value::Bool(true)));
        let (_, summary) = program.published(LINE);
        assert_eq!(waived(&summary).0, [1, 1]);
        assert_eq!(program.values(), [7, 7]);
    }
}

/// Verify cannot decide a row of the reader, so under the cross-check an answer has to
/// confirm it, as it has to for an equal digest (WP-971). The line accepts it if the
/// compiler finds the strings alone, and not if nothing was compiled. Without the
/// cross-check nobody asks.
#[test]
fn wp981_the_line_accepts_no_reader_that_the_cross_check_does_not_confirm() {
    let allowed = format!("--allow-not-compiled={ABSENT}");
    for (tag, absent, more, published) in [
        ("compiled", false, &[CROSS][..], true),
        ("absent", true, &[CROSS, &allowed], false),
        ("not-asked", true, &[&allowed], true),
    ] {
        let root = root(&format!("cross-{tag}"), "c++17", ONLY);
        let mut program = equal(&root, "c++17", "other");
        program.main += "namespace legacy { const char *who() { return __PRETTY_FUNCTION__; } }\n";
        program.options = [&[DIGEST, ONLY], more].concat();
        if absent {
            program.compiler = Rc::new(Compiler { path: ABSENT.into(), ..clang() });
        }
        if published {
            let (_, summary) = program.published(LINE);
            assert_eq!(waived(&summary).0, [1, 1], "{tag}");
            continue;
        }
        let items = program.refused(LINE);
        assert_eq!(items, program.refused(""));
        assert!(items.iter().all(|item| what(item) != CLASS), "{items:?}");
        assert!(states(&items).iter().all(|state| *state == "open"), "{items:?}");
    }
}

/// Verify accepts the reader. Under the cross-check a command that was not compiled is
/// released by its option, as without the line, and one with other code is refused.
#[test]
fn wp981_the_cross_check_counts_for_the_line_where_verify_accepts() {
    let root_of = |tag: &str| root(tag, "c++17", ONLY);
    let allowed = format!("--allow-not-compiled={ABSENT}");
    let absent = root_of("cross-released");
    let mut released = program(&absent, "c++17", ONLY, JOB);
    released.compiler = Rc::new(Compiler { path: ABSENT.into(), ..clang() });
    released.options.extend([CROSS, &allowed]);
    let (code, out) = released.run(LINE);
    assert_eq!(code, 4, "{out}");
    let patch = fs::read_to_string(absent.join("final.patch")).unwrap();
    assert!(patch.starts_with(&format!("NOT COMPILED: 1 commands, {ABSENT}\n")), "{patch}");

    let value = "#ifndef VALUE\n#define VALUE 7\n#endif\nint value() { return VALUE; }\nint main()";
    let main = JOB.replace("int main()", value);
    let other = root_of("cross-code");
    let instead = format!("{ABSENT}={}", clang_for_images(&other, "-DVALUE=8"));
    let mut refused = program(&other, "c++17", ONLY, &main);
    refused.compiler = Rc::new(Compiler { path: ABSENT.into(), ..clang() });
    refused.options.extend(["--compiler", &instead]);
    refused.published(LINE);
    refused.options.push(CROSS);
    let items = refused.refused(LINE);
    assert!(items.iter().all(|item| what(item) != CLASS), "{items:?}");
}

/// The line is there, and the reader has one more difference: it is refused with the
/// items that it has without the line.
fn refused_as_without(tag: &str, main: &str, digest: &str, component: &[&str]) -> Vec<Value> {
    let root = root(tag, "c++17", digest);
    let program = program(&root, "c++17", digest, main);
    let without = program.refused("");
    let with = program.refused(LINE);
    assert_eq!(without, with, "{tag}");
    assert!(with.iter().all(|item| what(item) != CLASS), "{tag}: {with:?}");
    assert!(states(&with).iter().all(|state| *state == "open"), "{tag}: {with:?}");
    let all: Vec<_> = with.iter().flat_map(components).collect();
    assert!(all.iter().any(|row| row == component), "{tag}: {all:?}");
    with
}

/// Beside a string of the tokens as they are written, which the edits change, the line is
/// needed for the name's text, and accepts the reader (`spec/landed/migrate/WP-982.md` §1).
#[test]
fn wp982_a_written_name_in_a_string_needs_the_line_beside_a_name() {
    let main = JOB.replace(
        "int main()",
        "#define CHECK(x) ((x) ? 0 : (fail(#x), 1))\n\
         namespace legacy { inline int g() { return 7; } }\n\
         int checked() { return CHECK(legacy::g() == 7); }\nint main()",
    );
    for digest in MODES {
        let root = root("spelled", "c++17", digest);
        let program = program(&root, "c++17", digest, &main);
        let items = program.refused("");
        assert_eq!(items.iter().map(what).collect::<Vec<_>>(), [CLASS]);
        let rows = components(&items[0]);
        assert!(rows.contains(&vec!["spelled_text".to_owned()]), "{rows:?}");
        let (out, summary) = program.published(LINE);
        assert_eq!(waived(&summary).0, [1, 1], "{out}");
        let told = get_field(&summary, "accepted_spelled_text").unwrap();
        assert_eq!(get_u64(told, "rows"), Some(1), "{out}");
        assert_eq!(text(&super::rows(told, "items")[0], "name"), "checked()");
    }
}

/// The edits move the call on its line.
#[test]
fn wp963_a_position_is_refused() {
    let main = JOB.replace(
        "int main()",
        "namespace legacy { inline int g() { return 7; }\n\
         int at() { return legacy::g() + __builtin_COLUMN(); } }\nint main()",
    );
    for digest in MODES {
        let items = refused_as_without("position", &main, digest, &["position"]);
        assert_eq!(what(&items[0])[0], "proof");
    }
}

/// A call finds another function in the image.
#[test]
fn wp963_a_call_of_another_function_is_refused() {
    let dep = "#pragma once\nstruct B { };\nconstexpr int hit(const B &) { return 1; }\n\
               namespace acme { template <class T> constexpr int hit(const T &) { return 2; } }\n\
               template <class T> int asks(T t) { return hit(t); }\n";
    let main = JOB
        .replace(
            "void fail(const char *) {}\n",
            "#include \"dep/x.h\"\nvoid fail(const char *) {}\n",
        )
        .replace(
            "int main()",
            "namespace legacy { struct E : B { int v; }; }\n\
                  int other() { return asks(legacy::E{}); }\nint main()",
        );
    for digest in MODES {
        let root = root("callee", "c++17", digest);
        let mut program = program(&root, "c++17", digest, &main);
        program.files.push(("dep/x.h", dep.to_owned()));
        let items = program.refused("");
        assert_eq!(program.refused(LINE), items);
        let mut kinds: Vec<_> = items.iter().map(|item| text(item, "kind")).collect();
        assert_eq!(kinds == ["digest_different"], digest == ONLY, "{kinds:?}");
        kinds.extend(items.iter().flat_map(record_kinds));
        assert!(kinds.contains(&"DerivedChanged"), "{kinds:?}");
        assert!(items.iter().all(|item| what(item) != CLASS), "{items:?}");
    }
}

/// The digest finds a name's text alone, and the command's compiler finds other code:
/// it has another macro for the image. With the same value it finds a string alone. With
/// `only` it is not asked.
#[test]
fn wp963_other_code_is_refused_although_the_digest_has_a_name_alone() {
    let value = "#ifndef VALUE\n#define VALUE 7\n#endif\nint value() { return VALUE; }\nint main()";
    let main = JOB.replace("int main()", value);
    for (image, digest, published) in [("8", FIRST, false), ("7", FIRST, true), ("8", ONLY, true)] {
        let root = root(&format!("code-{image}"), "c++17", digest);
        let instead = format!("{ABSENT}={}", clang_for_images(&root, &format!("-DVALUE={image}")));
        let mut program = program(&root, "c++17", digest, &main);
        program.compiler = Rc::new(Compiler { path: ABSENT.into(), ..clang() });
        program.options.extend(["--compiler", &instead]);
        if published {
            program.published(LINE);
            continue;
        }
        let items = program.refused(LINE);
        assert_eq!(items, program.refused(""));
        assert_eq!(items.iter().map(what).collect::<Vec<_>>(), [["proof", "compiled", "gap"]]);
        let message = text(&items[0], "message");
        assert!(message.contains("the compiler emits something else"), "{message}");
    }
}

/// With `first` the compiler of the command has to say it. One that runs in its place,
/// and may be another, does not count: nothing in the name says which compiler it was.
#[test]
fn wp963_the_answer_of_another_compiler_does_not_count() {
    const UNKNOWN: &str = "/no/such/c++";
    let root = test_root("wp963-instead");
    let instead = format!("{UNKNOWN}={}", clang().path.display());
    let mut program = program(&root, "c++17", FIRST, JOB);
    program.compiler = Rc::new(Compiler { path: UNKNOWN.into(), ..clang() });
    program.options.extend(["--compiler", &instead]);
    let items = program.refused(LINE);
    assert_eq!(items.iter().map(what).collect::<Vec<_>>(), [["proof", "compiled", "gap"]]);
    program.options[1] = ONLY;
    program.published(LINE);
}

/// One reader is of the class, and the other has a position that changes: nothing is
/// published, and the first has no item (`spec/landed/migrate/WP-1146.md` §1).
#[test]
fn wp963_another_reader_that_is_refused_keeps_all_back() {
    let other = "#include \"dep/lib.h\"\nnamespace legacy { inline int g() { return 7; }\n\
                 int at() { return legacy::g() + __builtin_COLUMN(); } }\n";
    for digest in MODES {
        let root = root("two", "c++17", digest);
        let mut program = program(&root, "c++17", digest, JOB);
        program.files.push(("n.cpp", other.to_owned()));
        let items = program.refused("");
        assert_eq!(states(&items), ["open", "open"], "{items:?}");
        let items = program.refused(LINE);
        let said: Vec<_> = items.iter().map(|i| (text(i, "class"), text(i, "state"))).collect();
        assert_eq!(said, [("proof", "open")]);
    }
}

/// A moved name meets one of the destination in this unit, which nothing of the class is in.
const COLLIDES: [(&str, &str); 3] = [
    ("dep/lay.h", "#pragma once\nnamespace acme::lib { class Shape { public: int n = 2; }; }\n"),
    (
        "mock.h",
        "#pragma once\n#include \"dep/lay.h\"\nnamespace legacy {\n\
         namespace lib { class Shape; }\n\
         namespace proj { struct Mock { const lib::Shape *p = nullptr; int k = 1; }; }\n}\n",
    ),
    (
        "b.cpp",
        "#include \"mock.h\"\n\
         namespace legacy::proj { int get(const Mock &m) { return m.k; } }\n\
         int b() { legacy::proj::Mock m; acme::lib::Shape l; return legacy::proj::get(m) + l.n; }\n",
    ),
];

/// The list of the run's end and then those of its judgments.
fn lists(root: &Path) -> Vec<Value> {
    let dir = root.join("rounds");
    let read = |name: &str| fs::read(dir.join(name)).ok();
    let judged = (1..).map_while(|k| read(&format!("conflicts.judgment-{k}.json")));
    let all: Vec<_> = read("conflicts.json").into_iter().chain(judged).collect();
    all.iter().map(|list| json::parse(list).unwrap()).collect()
}

/// The main files of the readers of `item`, without their directory.
fn mains(item: &Value) -> Vec<&str> {
    let readers = get_field(item, "readers").unwrap();
    let first = rows(readers, "first").iter();
    first.map(|main| main.as_str().unwrap().rsplit('/').next().unwrap()).collect()
}

/// How many readers each of the lists accepts, and how many of them by the line.
fn accepted(list: &Value) -> (Option<u64>, Option<u64>) {
    let readers = get_field(list, "readers").unwrap();
    (get_u64(readers, "accepted"), get_u64(list, "waived_name_text"))
}

fn summary_of(root: &Path) -> Value {
    json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap()
}

/// `spec/landed/migrate/WP-1146.md` §1: another reader is refused, and the line accepts its
/// own all the same, in each judgment and at the end.
#[test]
fn wp1146_the_line_accepts_its_reader_whatever_refuses_another() {
    for digest in MODES {
        let root = test_root(&format!("wp1146-two-{digest}"));
        let mut program = program(&root, "c++23", digest, JOB);
        program.files.extend(COLLIDES.map(|(path, text)| (path, text.to_owned())));
        let without = program.refused("");
        for list in lists(&root) {
            assert_eq!(accepted(&list), (Some(0), None), "{list:?}");
            let of_class = rows(&list, "items").iter().filter(|item| what(item) == CLASS);
            assert_eq!(of_class.map(mains).collect::<Vec<_>>(), [["m.cpp"]], "{list:?}");
        }
        let said = [what(&without[0])[0], what(&without[0])[1], text(&without[0], "state")];
        assert_eq!(said, ["collision/binding", "denotes_other", "open"]);
        assert_eq!(get_field(&summary_of(&root), "waived_name_text"), None);

        let (code, out) = program.run(LINE);
        assert_eq!(code, 1, "{out}");
        program.nothing(&out);
        // What is left is what the other reader had.
        let left = without.iter().filter(|item| what(item) != CLASS);
        assert_eq!(program.items().iter().collect::<Vec<_>>(), left.collect::<Vec<_>>());
        let lists = lists(&root);
        assert!(lists.len() > 1, "{out}");
        for list in &lists {
            assert_eq!(accepted(list), (Some(1), Some(1)), "{list:?}");
            for item in rows(list, "items") {
                assert_eq!(mains(item), ["b.cpp"], "{item:?}");
                let steps = rows(item, "resolutions").iter();
                let mut lines = steps.filter_map(|step| get_str(step, "line"));
                assert!(!lines.any(|line| line.starts_with("waive-class")), "{item:?}");
            }
        }
        let count = "\nwaived_name_text 1 readers / 1 rows: \"names in the log # only\"\n";
        assert!(out.contains(count), "{out}");
        assert!(out.contains(&format!("\nname text of {ROW} at ")), "{out}");
        let table = "; 1 accepted for the texts in their outcome digests; 1 refused\n";
        assert!(out.contains(table), "{out}");
        assert!(!out.lines().any(|line| line.contains("not confirmed")), "{out}");
        let summary = summary_of(&root);
        let (counts, items) = waived(&summary);
        assert_eq!((counts, items.len()), ([1, 1], 1));
        assert!(text(&items[0], "reader").ends_with("src/m.cpp"));
    }
}

/// §1, MUST NOT ACT: beside the text of a name one more row of the reader differs, in one
/// reader the callee of a function and in another one a position. Under the line each is
/// refused with the items it has without it.
#[test]
fn wp1146_one_more_row_keeps_a_reader_refused_beside_an_accepted_one() {
    let callee = "#pragma once\nstruct B { };\nconstexpr int hit(const B &) { return 1; }\n\
                  namespace acme { template <class T> constexpr int hit(const T &) { return 2; } }\n\
                  template <class T> int asks(T t) { return hit(t); }\n";
    let c = "#include \"dep/lib.h\"\n#include \"dep/x.h\"\n\
             namespace legacy { struct C { int n; }; struct E : B { int v; };\n\
             int c(Ptr<C> p) { return p->n + asks(E{}); } }\n";
    let d = "#include \"dep/lib.h\"\nnamespace legacy { struct D { int n; };\n\
             inline int g() { return 7; }\n\
             int d(Ptr<D> p) { return p->n + legacy::g() + __builtin_COLUMN(); } }\n";
    for digest in MODES {
        let root = test_root(&format!("wp1146-more-{digest}"));
        let mut program = program(&root, "c++17", digest, JOB);
        let more = [("dep/x.h", callee), ("c.cpp", c), ("d.cpp", d)];
        program.files.extend(more.map(|(path, text)| (path, text.to_owned())));
        let without = program.refused("");
        let with = program.refused(LINE);
        let left = without.iter().filter(|item| what(item) != CLASS);
        assert_eq!(with.iter().collect::<Vec<_>>(), left.collect::<Vec<_>>());
        for list in lists(&root) {
            assert_eq!(accepted(&list), (Some(1), Some(1)), "{list:?}");
            let named: BTreeSet<_> = rows(&list, "items").iter().flat_map(mains).collect();
            assert_eq!(named, BTreeSet::from(["c.cpp", "d.cpp"]), "{list:?}");
        }
        assert_eq!(waived(&summary_of(&root)).0, [1, 1]);
    }
}

/// §1: the rule about spelled texts, which needs no line, counts for each reader.
/// The output no longer calls such a reader not confirmed where the run publishes nothing.
#[test]
fn wp1146_a_reader_of_spelled_texts_is_accepted_beside_a_refused_one() {
    let main = "void fail(const char *) {}\n#define CHECK(x) ((x) ? 0 : (fail(#x), 1))\n\
                namespace legacy { inline int g() { return 7; } }\n\
                int main() { return CHECK(legacy::g() == 7); }\n";
    for digest in MODES {
        let root = test_root(&format!("wp1146-spelled-{digest}"));
        let mut program = program(&root, "c++23", digest, main);
        program.files.extend(COLLIDES.map(|(path, text)| (path, text.to_owned())));
        let (code, out) = program.run("");
        assert_eq!(code, 1, "{out}");
        for list in lists(&root) {
            assert_eq!(accepted(&list), (Some(1), None), "{list:?}");
            assert!(rows(&list, "items").iter().all(|item| mains(item) == ["b.cpp"]), "{list:?}");
        }
        let summary = summary_of(&root);
        let told = get_field(&summary, "accepted_spelled_text").unwrap();
        assert_eq!(get_u64(told, "readers"), Some(1), "{out}");
        assert!(!out.lines().any(|line| line.contains("not confirmed")), "{out}");
    }
}

/// §1: the image is refused for what no reader has: the moved `hook` would become the one that
/// a read-only header declares. The reader of the class is accepted, and the list has the item
/// of the image.
#[test]
fn wp1146_an_image_that_is_refused_for_itself_leaves_the_reader_accepted() {
    let hook = "#pragma once\nnamespace acme { int hook(int); }\n";
    let main = JOB.replace(
        "int main() {",
        "namespace legacy { int hook(int x) { return x; } }\nint main() {",
    );
    for digest in MODES {
        let root = test_root(&format!("wp1146-image-{digest}"));
        let mut program = program(&root, "c++17", digest, &main);
        program.files.push(("dep/there.h", hook.to_owned()));
        program.files.push(("b.cpp", "#include \"dep/there.h\"\n".to_owned()));
        let items = program.refused(LINE);
        let kinds: Vec<_> = items.iter().map(|item| text(item, "kind")).collect();
        assert_eq!(kinds, ["ownership_merge"]);
        for list in lists(&root) {
            assert_eq!(accepted(&list), (Some(2), Some(1)), "{list:?}");
        }
        assert_eq!(waived(&summary_of(&root)).0, [1, 1]);
    }
}

/// §1, the same image with a reader of spelled texts, which need no line: it is accepted and has
/// no item. With `only` it had one of the kind `digest_different`, and was counted refused. With
/// `first` the records accepted it before too, and the test holds that nothing changed.
#[test]
fn wp1146_spelled_texts_have_no_item_in_an_image_refused_for_itself() {
    let main = "void fail(const char *) {}\n#define CHECK(x) ((x) ? 0 : (fail(#x), 1))\n\
                namespace legacy { inline int g() { return 7; } }\n\
                namespace legacy { int hook(int x) { return x; } }\n\
                int main() { return CHECK(legacy::g() == 7); }\n";
    let hook = "#pragma once\nnamespace acme { int hook(int); }\n";
    for digest in MODES {
        let root = test_root(&format!("wp1146-spelled-image-{digest}"));
        let mut program = program(&root, "c++17", digest, main);
        program.files.push(("dep/there.h", hook.to_owned()));
        program.files.push(("b.cpp", "#include \"dep/there.h\"\n".to_owned()));
        let (code, out) = program.run("");
        assert_eq!(code, 1, "{out}");
        program.nothing(&out);
        let lists = lists(&root);
        assert!(lists.len() > 1, "{out}");
        for list in &lists {
            let kinds: Vec<_> = rows(list, "items").iter().map(|item| text(item, "kind")).collect();
            assert_eq!(kinds, ["ownership_merge"], "{digest}: {out}");
            assert_eq!(accepted(list), (Some(2), None), "{digest}: {list:?}");
        }
        // With `first` the records accept the reader, and its texts are not asked about.
        let table = match digest {
            ONLY => "; 1 accepted for the texts in their outcome digests; 0 refused\n",
            _ => "; 0 accepted by the compiled comparison; 0 refused\n",
        };
        assert!(out.contains(table), "{digest}: {out}");
    }
}

/// §1, with WP-1128: in one unit the digest settles a name that finds another declaration, and
/// the line accepts another unit. The end accepts both, so the search ends on the first image.
/// Without the line nothing is published.
#[test]
fn wp1146_the_search_ends_on_an_image_that_the_line_and_a_settled_name_accept() {
    let main = "#include \"res.h\"\nusing namespace legacy;\nusing namespace legacy::inner;\n\
                int main() { Here h; Int i; Other o; return i.v + o.i.v; }\n";
    let res = "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy { struct Here {};\n\
               namespace inner { using Int = acme::Int; struct Other { Int i; }; } }\n";
    let dep = "#pragma once\nnamespace acme { struct Int { int v = 0; }; }\n";
    let job = JOB.replace("int main()", "int job()");
    for standard in STANDARDS {
        let root = test_root(&format!("wp1146-settled-{standard}"));
        let mut program = program(&root, standard, ONLY, main);
        let more = [("dep/dep.h", dep), ("res.h", res), ("job.cpp", &*job)];
        program.files.extend(more.map(|(path, text)| (path, text.to_owned())));
        let items = program.refused("");
        assert_eq!(items.iter().map(mains).collect::<Vec<_>>(), [["job.cpp"]]);
        assert_eq!(what(&items[0]), CLASS);

        let (out, summary) = program.published(LINE);
        assert_eq!(judgments(&summary), 1, "{out}");
        assert_eq!(waived(&summary).0, [1, 1]);
        let told = rows(&summary, "overruled_records").iter();
        let told: Vec<_> = told.map(|by| get_str(by, "reader").unwrap()).collect();
        assert!(matches!(told[..], [main] if main.ends_with("/m.cpp")), "{out}");
        assert_eq!(program.values(), [0, 0]);
    }
}
