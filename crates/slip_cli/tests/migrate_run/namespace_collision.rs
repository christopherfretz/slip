//! WP-997 (`spec/landed/migrate/WP-997.md`): a namespace that lands beside another entity
//! of its name is one conflict that names both declarations.
use super::conflict_list::{at, entities, id, items, readers, strings, what};
use super::conflict_resolutions::{file, shell, steps};
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::*;

const ENGINE: &[&str] = &[
    "--closed-world",
    "--placement-assumptions",
    "--judged-control",
    "--unlisted-readonly",
    "--from",
    "old",
    "--to",
    "neu",
];
const FORMAT: &str = "namespace old {\nnamespace format { inline int width() { return 3; } }\n}\n";
const B: &str = "#include \"f.h\"\nint b() { return old::format::width(); }\n";
const TEMPLATE: &str = "namespace neu {\ntemplate <class T> int format(T) { return 1; }\n}\n";
const STAY: &str = "stay old::format::*";
const BY_HAND: &str = "rename the namespace in the source by hand, then run again";
const DIFFERENT: &str = "sema_redefinition_different_kind";
/// What a namespace can do about it.
const STEPS: [[Option<&str>; 3]; 2] =
    [[Some("rename"), None, None], [Some("stay"), Some(STAY), None]];
const ONLY_IF: &str = "only if the namespace has to keep its old root";

/// A reader of both headers. `value` is 1.
fn main_of(value: &str) -> String {
    format!(
        "#include \"dep/d.h\"\n#include \"f.h\"\n\
         int main() {{ return old::format::width() + {value} - 4; }}\n"
    )
}

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
    stop: String,
}

fn run(name: &str, policy: &str, files: &[(&str, &str)]) -> Ran {
    run_with(test_root(&format!("wp997-{name}")), ENGINE, policy, files)
}

/// The same from the root `roots[0]` to `roots[1]`.
fn run_between(name: &str, roots: [&str; 2], files: &[(&str, &str)]) -> Ran {
    let root = test_root(&format!("wp997-{name}"));
    let (switches, _) = ENGINE.split_at(ENGINE.len() - 4);
    run_with(root, &[switches, &["--from", roots[0], "--to", roots[1]]].concat(), "", files)
}

fn run_with(
    root: case_scratch::Scratch,
    engine: &[&str],
    policy: &str,
    files: &[(&str, &str)],
) -> Ran {
    let [rounds, declared] = ["rounds", "declared"].map(|f| root.join(f).display().to_string());
    let own = ["--rounds-dir", &rounds, "--declared", &declared];
    let options: Vec<_> = engine.iter().chain(&own).copied().collect();
    let [(_, main), rest @ ..] = files else { panic!("no file") };
    let (code, said, summary) =
        run_to_end(&root, "40", main, policy, rest, (&options, "c++23"), |_| ());
    for (file, text) in [&[("m.cpp", *main)], rest].concat() {
        assert_eq!(fs::read_to_string(root.join("src").join(file)).unwrap(), text, "{said}");
    }
    let stop = get_str(&summary, "stop_reason").unwrap().to_owned();
    Ran { root, code, said, stop }
}

impl Ran {
    /// Exit 1, a list, and no output file.
    fn list(&self) -> Value {
        assert_eq!((self.code, &self.stop[..]), (1, "conflicts"), "{}", self.said);
        for file in ["final.patch", "vfs.json", "declared"] {
            assert!(!self.root.join(file).exists(), "{file}: {}", self.said);
        }
        json::parse(file(&self.root, "conflicts.json").as_bytes()).unwrap()
    }

    fn patch(&self) -> String {
        assert_eq!((self.code, &self.stop[..]), (0, "refusal_free"), "{}", self.said);
        assert!(!self.root.join("rounds/conflicts.json").exists());
        fs::read_to_string(self.root.join("final.patch")).unwrap()
    }
}

/// The one conflict of the list. Every other item is after it.
fn one(list: &Value) -> &Value {
    let conflicts = items(list).iter().filter(|item| what(item)[2] == "conflict");
    let conflicts: Vec<_> = conflicts.collect();
    let [item] = conflicts[..] else { panic!("{list:?}") };
    assert_eq!(what(item)[0], "collision/declaration", "{list:?}");
    assert_eq!(get_u64(item, "order"), Some(1));
    for other in items(list).iter().filter(|other| id(other) != id(item)) {
        assert_eq!(get_str(other, "after"), Some(id(item)), "{list:?}");
    }
    item
}

fn declaration(item: &Value) -> (&str, u64) {
    let of = get_field(item, "declaration").unwrap();
    let path = get_str(of, "file").unwrap();
    (path.rsplit('/').next().unwrap(), get_u64(of, "line").unwrap())
}

fn opened(item: &Value) -> [Option<u64>; 2] {
    ["openings", "opening_files"].map(|key| get_u64(item, key))
}

fn count(item: &Value) -> Option<u64> {
    get_u64(readers(item), "count")
}

fn kinds(item: &Value) -> Vec<&str> {
    rows(item, "entities").iter().map(|e| get_str(e, "kind").unwrap()).collect()
}

#[test]
fn wp997_a_namespace_beside_a_function_template_is_one_conflict() {
    let main = main_of("neu::format(0)");
    let files = [("m.cpp", &main[..]), ("dep/d.h", TEMPLATE), ("f.h", FORMAT), ("b.cpp", B)];
    let ran = run("template", "", &files);
    let list = ran.list();
    let item = one(&list);
    assert_eq!(what(item), ["collision/declaration", DIFFERENT, "conflict", "not_parsed"]);
    let sides = [["old::format", "subject", "moves"], ["neu::format", "other", "read_only"]];
    assert_eq!(
        (entities(item), kinds(item)),
        (sides.to_vec(), vec!["namespace", "function_template"])
    );
    assert_eq!((at(item), declaration(item)), (("f.h", 2, 11), ("d.h", 2)));
    assert_eq!((opened(item), count(item)), ([Some(1); 2], Some(1)));
    assert_eq!(steps(item), STEPS);
    let [by_hand, stay] = rows(item, "resolutions") else { panic!("{item:?}") };
    assert_eq!([by_hand, stay].map(|step| get_str(step, "when")), [None, Some(ONLY_IF)]);
    assert_eq!(get_str(by_hand, "effect"), Some(BY_HAND));
    // The use only follows, and is no root of its own.
    let [_, next] = items(&list) else { panic!("{list:?}") };
    assert_eq!(what(next)[..2], ["spelling", "sema_ambiguous_reference"]);
    // The next plan is that in which all of the namespace stays.
    assert_eq!(get_str(item, "state"), Some("looked_past"));
    let past = get_field(&list, "look_past").unwrap();
    assert_eq!(strings(past, "stays"), ["old::format::width()"]);
    // Nobody has decided that the namespace stays, so no file proposes it.
    for name in ["steps.proposed", "steps.next"] {
        assert_eq!(file(&ran.root, name), "", "{name}");
    }
    let text = file(&ran.root, "conflicts.txt");
    for line in [
        "  1 opening(s) in 1 file(s)\n",
        "  subject old::format (namespace): moves\n  other neu::format (function_template): read_only\n",
        &format!("  > {BY_HAND}\n  > {STAY} ({ONLY_IF})\n"),
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
}

/// The kind of the other declaration is what the front end says of it.
#[test]
fn wp997_each_kind_of_entity_beside_a_namespace_is_a_conflict() {
    for (kind, name, there, value) in [
        ("function", "neu::format(int)", "inline int format(int) { return 1; }", "neu::format(0)"),
        ("class", "neu::format", "struct format { int v; };", "neu::format{1}.v"),
        (
            "class_template",
            "neu::format",
            "template <class T> struct format { T v; };",
            "neu::format<int>{1}.v",
        ),
        ("variable", "neu::format", "inline int format = 1;", "neu::format"),
        ("alias", "neu::format", "using format = int;", "neu::format(1)"),
        ("enumerator", "neu::format", "enum E { format = 1 };", "neu::format"),
        ("namespace_alias", "neu::format", "namespace format = ::other;", "neu::format::v"),
        ("using_declaration", "neu::format", "using ::other::format;", "neu::format(0)"),
    ] {
        let there = format!(
            "namespace other {{ inline int v = 1; inline int format(int) {{ return 1; }} }}\n\
             namespace neu {{\n{there}\n}}\n"
        );
        let main = main_of(value);
        let files = [("m.cpp", &main[..]), ("dep/d.h", &there), ("f.h", FORMAT), ("b.cpp", B)];
        let list = run(kind, "", &files).list();
        let item = one(&list);
        assert_eq!(what(item)[1], DIFFERENT, "{kind}");
        let sides = [["old::format", "subject", "moves"], [name, "other", "read_only"]];
        assert_eq!((entities(item), kinds(item)), (sides.to_vec(), vec!["namespace", kind]));
        assert_eq!((at(item), declaration(item)), (("f.h", 2, 11), ("d.h", 3)), "{kind}");
        assert_eq!((steps(item), count(item)), (STEPS.to_vec(), Some(1)), "{kind}");
    }
}

/// The mover is the other entity, and it has the steps that it has beside its own kind.
#[test]
fn wp997_an_entity_that_lands_beside_a_namespace_is_a_conflict() {
    let there = "namespace neu {\nnamespace format { inline int width() { return 3; } }\n}\n";
    for (kind, name, here, value, mut expected) in [
        (
            "function",
            "old::format(int)",
            "inline int format(int) { return 1; }",
            "old::format(0)",
            vec!["rename old::format format_old function", "stay old::format(int)"],
        ),
        (
            "class",
            "old::format",
            "struct format { int v; };",
            "old::format{1}.v",
            vec!["rename old::format format_old class", "stay old::format"],
        ),
        // An enumerator moves with its enumeration.
        ("enumeration", "old::E", "enum E { format = 1 };", "old::format", vec!["stay old::E"]),
    ] {
        let main = format!(
            "#include \"dep/d.h\"\n#include \"f.h\"\n\
             int main() {{ return neu::format::width() + {value} - 4; }}\n"
        );
        let here = format!("namespace old {{\n{here}\n}}\n");
        let files = [("m.cpp", &main[..]), ("dep/d.h", there), ("f.h", &here)];
        let ran = run(&format!("reverse-{kind}"), "", &files);
        let list = ran.list();
        let item = one(&list);
        let sides = [[name, "subject", "moves"], ["neu::format", "other", "read_only"]];
        assert_eq!((entities(item), kinds(item)), (sides.to_vec(), vec![kind, "namespace"]));
        assert_eq!((at(item).0, at(item).1, declaration(item)), ("f.h", 2, ("d.h", 2)), "{kind}");
        assert_eq!(opened(item), [None; 2], "{kind}");
        let lines: Vec<_> = steps(item).iter().filter_map(|step| step[1]).collect();
        expected.dedup();
        assert_eq!(lines, expected, "{kind}");
    }
}

/// §2: only a namespace of the moving root moves. A function lands beside a namespace that
/// the destination has in an owned file, and its item is what it is without the collision
/// of another namespace, in another reader or in the same one.
#[test]
fn wp997_a_namespace_of_the_destination_does_not_move() {
    for (name, from, to) in [
        ("roots", "old", "neu"),
        // The two are in one namespace, which is of neither. A run takes no other nesting.
        ("siblings", "old::in", "old::out"),
    ] {
        let there = format!("namespace {to} {{\ninline int aa(int) {{ return 1; }}\n}}\n");
        let space =
            format!("namespace {to} {{\nnamespace bb {{ inline int w() {{ return 2; }} }}\n}}\n");
        let moving =
            format!("namespace {from} {{\nnamespace aa {{ inline int x() {{ return 3; }} }}\n}}\n");
        let function = format!("namespace {from} {{\ninline int bb(int) {{ return 4; }}\n}}\n");
        let headers =
            [("aa.h", &there[..]), ("nb.h", &space), ("f.h", &moving), ("g.h", &function)];
        let b = format!(
            "#include \"nb.h\"\n#include \"g.h\"\n\
             int b() {{ return ::{from}::bb(0) + ::{to}::bb::w(); }}\n"
        );
        let value = format!("::{from}::aa::x() + ::{to}::aa(0)");
        let two = format!(
            "#include \"aa.h\"\n#include \"f.h\"\nint b();\n\
             int main() {{ return {value} + b() - 10; }}\n"
        );
        let one = format!(
            "#include \"aa.h\"\n#include \"f.h\"\n{b}int main() {{ return {value} + b() - 10; }}\n"
        );
        let alone = "int b();\nint main() { return b() - 6; }\n";
        let (subject, other) = (format!("{from}::bb(int)"), format!("{to}::bb"));
        // The item of the function, and what the run proposes.
        let of = |case: &str, files: &[(&str, &str)]| {
            let files = [files, &headers[..]].concat();
            let ran = run_between(&format!("{name}-{case}"), [from, to], &files);
            let list = ran.list();
            let found = items(&list).iter().find(|item| {
                what(item)[2] == "conflict" && entities(item)[0][..2] == [&subject[..], "subject"]
            });
            let item = found.unwrap_or_else(|| panic!("{name} {case}: {list:?}"));
            let same = ["id", "class", "kind", "place", "declaration", "entities", "resolutions"];
            // Each run has a directory of its own.
            let here = ran.root.display().to_string();
            let same = same.map(|key| format!("{:?}", get_field(item, key)).replace(&here, ""));
            assert_eq!(entities(item)[1][..2], [&other[..], "other"], "{name} {case}");
            assert_ne!(entities(item)[1][2], "moves", "{name} {case}");
            assert_eq!(opened(item), [None; 2], "{name} {case}");
            let conflicts = items(&list).iter().filter(|item| what(item)[2] == "conflict").count();
            (same, conflicts, file(&ran.root, "steps.proposed"))
        };
        let (expected, conflicts, proposed) = of("alone", &[("m.cpp", alone), ("b.cpp", &b)]);
        let leaf = from.rsplit("::").next().unwrap();
        let rename = format!("rename {from}::bb bb_{leaf} function\n");
        assert_eq!((conflicts, &proposed), (1, &rename), "{name}");
        // In one reader the error of the function is not the first, and only a first one has
        // its step proposed.
        for (case, files, proposed) in [
            ("two", &[("m.cpp", &two[..]), ("b.cpp", &b)][..], &rename[..]),
            ("one", &[("m.cpp", &one)], ""),
        ] {
            let expected = (expected.clone(), 2, proposed.to_owned());
            assert_eq!(of(case, files), expected, "{name} {case}");
        }
    }
}

#[test]
fn wp997_two_namespaces_of_one_name_merge() {
    let there = "namespace neu {\nnamespace format { inline int one() { return 1; } }\n}\n";
    let main = main_of("neu::format::one()");
    let files = [("m.cpp", &main[..]), ("dep/d.h", there), ("f.h", FORMAT), ("b.cpp", B)];
    let patch = run("merge", "", &files).patch();
    assert!(patch.contains("\n+namespace neu {\n"), "{patch}");
    assert!(patch.contains("\n+int b() { return neu::format::width(); }"), "{patch}");
}

#[test]
fn wp997_a_nested_namespace_is_named_with_its_path() {
    let there = "namespace neu { namespace a {\ninline int format(int) { return 1; }\n} }\n";
    let here = FORMAT.replace("old {", "old { namespace a {").replace("\n}\n", "\n} }\n");
    let main = main_of("neu::a::format(0)").replace("old::", "old::a::");
    let files = [("m.cpp", &main[..]), ("dep/d.h", there), ("f.h", &here)];
    let list = run("nested", "", &files).list();
    let item = one(&list);
    let sides =
        [["old::a::format", "subject", "moves"], ["neu::a::format(int)", "other", "read_only"]];
    assert_eq!(entities(item), sides);
    assert_eq!(steps(item)[1][1], Some("stay old::a::format::*"));
}

/// What each reader has first is not what the item says: neither which of the openings,
/// nor which of the two headers.
#[test]
fn wp997_the_openings_and_the_readers_of_one_namespace_are_one_item() {
    let more = "namespace old {\nnamespace format { inline int more() { return 1; } }\n\
                namespace format { inline int last() { return 1; } }\n}\n";
    let main = main_of("neu::format(0)");
    let c = "#include \"more.h\"\n#include \"f.h\"\n#include \"dep/d.h\"\n\
             int c() { return old::format::more() + neu::format(0); }\n";
    let own = "#include \"more.h\"\nint d() { return old::format::last(); }\n";
    let files = [
        ("m.cpp", &main[..]),
        ("dep/d.h", TEMPLATE),
        ("f.h", FORMAT),
        ("more.h", more),
        ("c.cpp", c),
        ("d.cpp", own),
        ("b.cpp", B),
    ];
    let list = run("openings", "", &files).list();
    let item = one(&list);
    assert_eq!((opened(item), count(item)), ([Some(3), Some(2)], Some(2)));
    assert_eq!((at(item), declaration(item)), (("f.h", 2, 11), ("d.h", 2)));
    // The other two readers have no such declaration, and nothing speaks against them.
    let of = get_field(&list, "readers").unwrap();
    assert_eq!(["total", "accepted", "not_parsed"].map(|key| get_u64(of, key).unwrap()), [4, 2, 2]);
}

/// Both are owned. The function can be renamed, but no line of the steps file does that.
#[test]
fn wp997_an_owned_entity_beside_the_namespace_can_be_renamed() {
    let there = "namespace neu {\ninline int format(int) { return 1; }\n}\n";
    let main = main_of("neu::format(0)").replace("dep/d.h", "d.h");
    let files = [("m.cpp", &main[..]), ("d.h", there), ("f.h", FORMAT)];
    let ran = run("owned", "", &files);
    let list = ran.list();
    let item = one(&list);
    let sides = [["old::format", "subject", "moves"], ["neu::format(int)", "other", "destination"]];
    assert_eq!(entities(item), sides);
    let rename = [Some("rename"), Some("rename neu::format format_old function"), None];
    assert_eq!(steps(item), [STEPS[0], rename, STEPS[1]]);
    assert_eq!(file(&ran.root, "steps.proposed"), "");
    // The printed command, then the same move.
    let command = get_str(&rows(item, "resolutions")[1], "command").unwrap();
    let (code, said) = shell(&ran.root, command);
    assert_eq!(code, 0, "{command}\n{said}");
    let [main, there] =
        ["m.cpp", "d.h"].map(|f| fs::read_to_string(ran.root.join("src").join(f)).unwrap());
    assert!(there.contains("format_old(int)"), "{there}");
    let files = [("m.cpp", &main[..]), ("d.h", &there), ("f.h", FORMAT)];
    let patch = run("owned-renamed", "", &files).patch();
    assert!(patch.contains("return neu::format::width() + neu::format_old(0)"), "{patch}");
}

/// The line written by hand into the steps file. The rest of the source moves.
#[test]
fn wp997_the_namespace_stays_by_the_line_of_its_item() {
    let main = main_of("neu::format(0)");
    let own = "#include \"f.h\"\nnamespace old { int own() { return format::width(); } }\n";
    let files = [("m.cpp", &main[..]), ("dep/d.h", TEMPLATE), ("f.h", FORMAT), ("own.cpp", own)];
    let list = run("stay-list", "", &files).list();
    assert_eq!(steps(one(&list))[1][1], Some(STAY));
    let patch = run("stay", &format!("{STAY}\n"), &files).patch();
    assert!(patch.contains("own.cpp") && !patch.contains("--- f.h"), "{patch}");
    assert!(
        patch.contains("\n+namespace neu { int own() { return ::old::format::width(); } }"),
        "{patch}"
    );
}

/// The name alone binds no namespace, so the list does not offer it.
#[test]
fn limit_wp997_the_name_of_a_namespace_is_no_target_of_stay() {
    let main = main_of("neu::format(0)");
    let files = [("m.cpp", &main[..]), ("dep/d.h", TEMPLATE), ("f.h", FORMAT)];
    let ran = run("stay-name", "stay old::format\n", &files);
    assert_eq!((ran.code, &ran.stop[..]), (1, "fold_error"), "{}", ran.said);
    assert!(ran.said.contains("stay old::format names no entity"), "{}", ran.said);
}

/// A part of the namespace stays, or a macro opens it: then an edit writes the opening
/// that the error is of, at no place of the source.
#[test]
fn wp997_an_opening_that_an_edit_wrote_is_one_of_its_namespace() {
    let main = main_of("neu::format(0)");
    let split = FORMAT.replace("{ inline", "{ inline int kept() { return 1; }\ninline");
    let nested = split
        .replace("inline int width()", "namespace deep { inline int width()")
        .replace("3; } }", "3; } } using deep::width; }");
    let opened_by = "#define OPEN namespace old { namespace format {\n\
                     #define CLOSE } }\nOPEN\ninline int width() { return 3; }\nCLOSE\n";
    let kept = "stay old::format::kept()\n";
    for (name, here, policy, stays) in [
        ("split", &split[..], kept, &["old::format::width()"][..]),
        ("deep", &nested, kept, &["old::format::deep::width()", "old::format::width"]),
        ("macro", opened_by, "", &["old::format::width()"]),
    ] {
        let files = [("m.cpp", &main[..]), ("dep/d.h", TEMPLATE), ("f.h", here)];
        let list = run(name, policy, &files).list();
        let item = one(&list);
        let sides = [["old::format", "subject", "moves"], ["neu::format", "other", "read_only"]];
        assert_eq!(entities(item)[..2], sides, "{name}");
        assert_eq!((steps(item), opened(item)), (STEPS.to_vec(), [Some(1); 2]), "{name}");
        assert_eq!(strings(get_field(&list, "look_past").unwrap(), "stays"), stays, "{name}");
    }
}

/// One macro opens namespaces of that name in several places, and two of them collide.
/// Each item is of the two declarations of its own error.
#[test]
fn wp997_a_macro_that_opens_two_namespaces_does_not_mix_them() {
    let there = "namespace neu {\ntemplate <class T> int format(T) { return 1; }\n\
                 namespace sub { struct format { int v; }; }\n}\n";
    let main = main_of("neu::format(0)");
    for (name, macro_) in [("object", "NS"), ("function", "NS()")] {
        let here = "#define NS namespace format {\n\
                    namespace aaa { NS inline int width() { return 3; } } }\n\
                    namespace old { NS inline int width() { return 3; } } }\n\
                    namespace old { namespace sub { NS inline int o() { return 3; } } } }\n";
        let here = here.replace("NS ", &format!("{macro_} "));
        let files = [("m.cpp", &main[..]), ("dep/d.h", there), ("f.h", &here)];
        let list = run(&format!("macro-{name}"), "", &files).list();
        let conflicts = items(&list).iter().filter(|item| what(item)[2] == "conflict");
        let found: Vec<_> =
            conflicts.map(|item| (at(item).1, declaration(item).1, entities(item))).collect();
        let pair = |old, neu| vec![[old, "subject", "moves"], [neu, "other", "read_only"]];
        let expected = [
            (3, 2, pair("old::format", "neu::format")),
            (4, 3, pair("old::sub::format", "neu::sub::format")),
        ];
        assert_eq!(found.len(), 2, "{name}: {list:?}");
        assert!(expected.iter().all(|item| found.contains(item)), "{name}: {found:?}");
    }
}

/// No line binds a namespace that has no unit.
#[test]
fn wp997_an_empty_namespace_is_renamed_by_hand() {
    let here = "namespace old {\nnamespace format {}\ninline int width() { return 3; }\n}\n";
    let main = main_of("neu::format(0)").replace("format::width", "width");
    let files = [("m.cpp", &main[..]), ("dep/d.h", TEMPLATE), ("f.h", here)];
    let ran = run("empty", "", &files);
    let list = ran.list();
    assert_eq!(steps(one(&list)), STEPS[..1]);
    assert_eq!(file(&ran.root, "steps.proposed"), "");
}

/// Known loss: of an alias of a namespace or a using-declaration that comes after the
/// namespace, the front end gives no declaration, or names another one. The error stays
/// a gap, as it was.
#[test]
fn limit_wp997_an_alias_or_a_using_declaration_after_the_namespace_stays_a_gap() {
    let main = "#include \"f.h\"\n#include \"dep/d.h\"\n\
                int main() { return old::format::width() - 3; }\n";
    for (name, there, kind) in [
        ("alias", "namespace format = ::other;", "sema_redefinition"),
        ("using", "using ::other::format;", "sema_using_decl_conflict"),
    ] {
        let there = format!(
            "namespace other {{ inline int format(int) {{ return 1; }} }}\n\
             namespace neu {{\n{there}\n}}\n"
        );
        let files = [("m.cpp", main), ("dep/d.h", &there), ("f.h", FORMAT)];
        let list = run(&format!("late-{name}"), "", &files).list();
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!(what(item), ["spelling", kind, "gap", "not_parsed"], "{name}");
        assert_eq!((at(item).0, at(item).1), ("d.h", 3), "{name}");
    }
}

/// Known loss: the survey has no opening for a namespace that a macro writes whole, and
/// the front end names the enumerator of a scoped enumeration, which is of another scope.
#[test]
fn limit_wp997_a_namespace_that_a_macro_writes_whole_and_a_using_enum_stay_a_gap() {
    let whole = "#define NS(body) namespace format { body }\n\
                 namespace old { NS(inline int width() { return 3; }) }\n";
    let scoped = "namespace neu {\nenum class E { format = 1 }; using enum E;\n}\n";
    for (name, there, here, value) in [
        ("whole", TEMPLATE, whole, "neu::format(0)"),
        ("using-enum", scoped, FORMAT, "int(neu::format)"),
    ] {
        let main = main_of(value);
        let files = [("m.cpp", &main[..]), ("dep/d.h", there), ("f.h", here)];
        let list = run(name, "", &files).list();
        assert!(items(&list).iter().all(|item| what(item)[2] == "gap"), "{name}: {list:?}");
        assert_eq!(what(&items(&list)[0])[..2], ["spelling", DIFFERENT], "{name}");
    }
}

/// Known loss: of an alias template that lands beside a namespace the list has no other
/// declaration and no rename, only that it can stay.
#[test]
fn limit_wp997_an_alias_template_beside_a_namespace_stays_a_gap() {
    let there = "namespace neu {\nnamespace format { inline int width() { return 3; } }\n}\n";
    let here = "namespace old {\ntemplate <class T> using format = T;\n}\n";
    let main = "#include \"dep/d.h\"\n#include \"f.h\"\n\
                int main() { return neu::format::width() + old::format<int>(1) - 4; }\n";
    let files = [("m.cpp", main), ("dep/d.h", there), ("f.h", here)];
    let list = run("alias-template", "", &files).list();
    let item = &items(&list)[0];
    assert_eq!(what(item), ["spelling", DIFFERENT, "gap", "not_parsed"], "{list:?}");
    assert_eq!((at(item).0, at(item).1), ("f.h", 2));
    assert_eq!(steps(item), [[Some("stay"), Some("stay old::format"), None]]);
}
