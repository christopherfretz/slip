//! WP-1089, `spec/landed/migrate/WP-1089.md`: a list of names that each source reads through
//! a macro of its own. One source needs a path at the name, and another one declares or
//! pastes the name there, which no other text can do. The programs are reduced from the way
//! that LLVM's `.def` files are read.
use super::conflict_list::{at, items, readers, records, strings, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp636_stays::values;
use super::*;

/// Finds the names of `legacy` without a path, and stays.
const OLD: (&str, &str) =
    ("dep/old.h", "namespace legacy { struct Dep {}; }\nusing namespace legacy;\n");
const TYPES: (&str, &str) = (
    "types.h",
    "#pragma once
namespace legacy { struct Base {}; struct Alpha : Base {}; struct Mid : Base {}; }\n",
);
const NODES: (&str, &str) = (
    "nodes.def",
    "#ifndef ABSTRACT
#define ABSTRACT(X) X
#endif
NODE(Alpha, Base)
ABSTRACT(NODE(Mid, Base))
#undef NODE
#undef ABSTRACT\n",
);
/// Needs `::acme::` at each name of the list. It returns 2.
const COUNT: &str = "#include \"dep/old.h\"
#include \"types.h\"
int total = 0
#define NODE(T, B) + (int)sizeof(T)
#include \"nodes.def\"
;
int main() { return total; }\n";
/// Declares each name of the list.
const FWD: (&str, &str) = (
    "fwd.h",
    "#pragma once
namespace legacy {
#define NODE(T, B) struct T;
#include \"nodes.def\"
}\n",
);
/// Pastes each name of the list, and names it too.
const VISIT: [(&str, &str); 2] = [
    (
        "visit.h",
        "#pragma once
#include \"types.h\"
namespace legacy { struct Visitor {
#define NODE(T, B) bool visit##T(T *) { return true; }
#include \"nodes.def\"
}; }\n",
    ),
    ("visit.cpp", "#include \"visit.h\"\nlegacy::Visitor v;\n"),
];
/// The two places of the list.
const PLACES: [(&str, u64, u64); 2] = [("nodes.def", 4, 6), ("nodes.def", 5, 15)];

struct Ended {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
    summary: Value,
}

/// Runs to the end, and compares what the program returns before and after.
fn run(tag: &str, main: &str, files: &[(&str, &str)], value: i32) -> Ended {
    run_values(tag, main, files, [value; 2], ("3", &["--outcome-digest", "only"]))
}

/// The same for a program that returns something else after, with a limit of judgments (none
/// is given if it is empty) and the options of the digest.
fn run_values(
    tag: &str,
    main: &str,
    files: &[(&str, &str)],
    returned: [i32; 2],
    (limit, digest): (&str, &[&str]),
) -> Ended {
    let root = test_root(&format!("wp1089-{tag}"));
    let rounds = root.join("rounds");
    let rounds = ["--rounds-dir", rounds.to_str().unwrap()];
    let options = [&["--judged-control"], digest, &rounds].concat();
    let (code, said, summary) =
        run_to_end(&root, limit, main, "", files, (&options, "c++23"), |_| {});
    values("c++23", &root, &summary, returned);
    Ended { root, code, said, summary }
}

/// All is published, and the patch has each of `lines`.
fn published(tag: &str, main: &str, files: &[(&str, &str)], value: i32, lines: &[&str]) {
    let Ended { root, code, said, summary } = run(tag, main, files, value);
    assert_eq!(
        (code, get_str(&summary, "stop_reason")),
        (0, Some("refusal_free")),
        "{tag}: {said}"
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    for line in lines {
        assert!(patch.contains(line), "{tag}: {patch}");
    }
}

/// An item: its kind, whether it is `after` another one, the place, and its readers, with a
/// blank between them.
type Item<'a> = (&'a str, bool, (&'a str, u64, u64), &'a str);

/// Nothing is published. The readers that are accepted, not parsed and refused, and all of
/// the items.
fn refused(
    tag: &str,
    main: &str,
    files: &[(&str, &str)],
    value: i32,
    ended: [u64; 3],
    want: &[Item<'_>],
) -> Value {
    let Ended { root, code, said, summary } = run(tag, main, files, value);
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{tag}: {said}");
    assert!(!root.join("final.patch").exists(), "{tag}: {said}");
    let list = json::parse(file(&root, "conflicts.json").as_bytes()).unwrap();
    let count = get_field(&list, "readers").unwrap();
    let count = ["accepted", "not_parsed", "refused"].map(|key| get_u64(count, key).unwrap());
    assert_eq!(count, ended, "{tag}: {said}");
    let names: Vec<_> = items(&list).iter().map(|item| strings(readers(item), "first")).collect();
    let row = |(item, names): (_, &Vec<&str>)| {
        let names: Vec<_> = names.iter().map(|name| name.rsplit('/').next().unwrap()).collect();
        (what(item)[1].to_owned(), get_str(item, "after").is_some(), at(item), names.join(" "))
    };
    let got: Vec<_> = items(&list).iter().zip(&names).map(row).collect();
    let got = got.iter().map(|(kind, after, at, name)| (&**kind, *after, *at, &**name));
    assert_eq!(got.collect::<Vec<Item<'_>>>(), want, "{tag}: {said}");
    list
}

const CLASH: &str = "place_read_two_ways";

/// Each place of the list keeps its text: the source that needs a path is refused for it, and
/// every other one is accepted.
fn held(tag: &str, files: &[(&str, &str)], accepted: u64) -> Value {
    let error = "sema_undeclared_var_use";
    let want = [
        (CLASH, false, PLACES[0], "m.cpp"),
        (CLASH, false, PLACES[1], "m.cpp"),
        (error, true, PLACES[0], "m.cpp"),
        (error, true, PLACES[1], "m.cpp"),
    ];
    let files = [&[OLD, TYPES, NODES], files].concat();
    refused(tag, COUNT, &files, 2, [accepted, 1, 0], &want)
}

/// One source declares, one pastes and one needs a path. The first two were refused.
#[test]
fn wp1089_a_name_that_one_source_declares_and_one_pastes_is_not_edited_for_a_third() {
    let fwd = "#include \"fwd.h\"\n#include \"types.h\"\nlegacy::Mid *held = nullptr;\n";
    held("list", &[&VISIT[..], &[FWD, ("fwd.cpp", fwd)]].concat(), 2);
}

/// Without the other two, the source that needs a path has it.
#[test]
fn wp1089_a_list_that_nobody_holds_is_edited() {
    let lines = ["+NODE(::acme::Alpha, Base)\n+ABSTRACT(NODE(::acme::Mid, Base))\n"];
    published("alone", COUNT, &[OLD, TYPES, NODES], 2, &lines);
}

/// The second source reads the name twice, so its text is rooted, and the first one's is
/// not. Both have an edit, and that is no clash.
#[test]
fn wp1089_two_edits_that_differ_in_the_root_alone_are_no_clash() {
    let main = "#include \"types.h\"
int far();
int total = 0
#define NODE(T) + (int)sizeof(T)
#include \"nodes.def\"
;
int main() { return total + far(); }\n";
    let far = "#include \"types.h\"
static int total = 0
#define NODE(T) + (int)sizeof(T) + (int)alignof(T)
#include \"nodes.def\"
;
int far() { return total; }\n";
    let files = [TYPES, ("nodes.def", "NODE(legacy::Mid)\n#undef NODE\n"), ("far.cpp", far)];
    published("root", main, &files, 3, &["-NODE(legacy::Mid)\n+NODE(acme::Mid)\n"]);
}

/// The source that pastes the name holds it alone. The item says what each reader needs.
#[test]
fn wp1089_a_name_that_one_source_pastes_is_not_edited() {
    let list = held("pasted", &VISIT, 1);
    let item = &items(&list)[0];
    assert_eq!(what(item), ["spelling", CLASH, "gap", "not_parsed"]);
    assert_eq!(
        get_str(item, "message").unwrap(),
        "one place of a macro is read as entities that need different text, so it keeps its own: \
         legacy::Alpha needs `::acme::Alpha`; legacy::Alpha stays `Alpha`, since a reader \
         declares or pastes the name, or finds a local one"
    );
    let texts = get_field(item, "texts").and_then(Value::as_array).unwrap();
    let text = |of: &Value| {
        let edit = get_field(of, "edit").and_then(Value::as_bool).unwrap();
        (get_str(of, "text").unwrap().to_owned(), edit, get_u64(of, "readers").unwrap())
    };
    let texts: Vec<_> = texts.iter().map(text).collect();
    assert_eq!(texts, [("Alpha".to_owned(), false, 1), ("::acme::Alpha".to_owned(), true, 1)]);
}

/// The class is declared again: that name is a reference for the front end.
#[test]
fn wp1089_a_name_that_one_source_declares_again_is_not_edited() {
    let fwd = "#include \"types.h\"\n#include \"fwd.h\"\nlegacy::Mid *held = nullptr;\n";
    held("again", &[FWD, ("fwd.cpp", fwd)], 1);
}

/// Another source, whose function has `body` with the list in it.
fn function(body: &str) -> String {
    format!("#include \"types.h\"\n{}\n", body.replace("LIST", "\n#include \"nodes.def\"\n"))
}

/// The list makes local variables, and the same macro reads them.
#[test]
fn wp1089_a_name_that_one_source_declares_in_a_function_is_not_edited() {
    let local = function("int hold() {\n#define NODE(T, B) int T = 0; (void)T;LISTreturn 0; }");
    held("local", &[("hold.cpp", &local)], 1);
}

/// Without the edit the first source calls another function. It is refused for that: the item
/// is the digest's, and what verify's records find is in it (WP-1084).
#[test]
fn wp1089_a_held_name_that_finds_another_function_is_not_published() {
    let main = "#include \"dep/old.h\"
#include \"types.h\"
int Mid(long) { return 5; }
int total = 0
#define NODE(T, B) + T(0)
#include \"nodes.def\"
;
int main() { return total; }\n";
    let old = format!("{}int Mid(long);\n", OLD.1);
    let types = "#pragma once\nnamespace legacy { inline int Mid(int) { return 1; } }\n";
    let nodes = NODES.1.replace("NODE(Alpha, Base)\n", "");
    let local = function("int hold() {\n#define NODE(T, B) int T = 1; (void)T;LISTreturn 0; }");
    let files = [("dep/old.h", &*old), ("types.h", types), ("nodes.def", &nodes)];
    let want = [
        (CLASH, false, ("nodes.def", 4, 15), "m.cpp"),
        ("digest_different", true, ("m.cpp", 4, 5), "m.cpp"),
    ];
    let held = [&files[..], &[("hold.cpp", &local)]].concat();
    let list = refused("other", main, &held, 1, [1, 0, 1], &want);
    let digest = &items(&list)[1];
    let [found] = records(digest) else { panic!("{digest:?}") };
    assert_eq!((get_str(found, "kind"), at(found)), (Some("Changed"), ("nodes.def", 4, 1)));
    let lines = ["+ABSTRACT(NODE(::acme::Mid, Base))\n"];
    published("other-alone", main, &files, 1, &lines);
}

/// The other source has no edit at a name, and what it reads there is as good with a path.
fn reads_with_a_path(tag: &str, other: &str) {
    let other = function(other);
    let lines = ["+NODE(::acme::Alpha, Base)\n+ABSTRACT(NODE(::acme::Mid, Base))\n"];
    published(tag, COUNT, &[OLD, TYPES, NODES, ("other.cpp", &other)], 2, &lines);
}

#[test]
fn wp1089_a_using_declaration_in_a_function_holds_no_name() {
    reads_with_a_path(
        "using",
        "int other() { using legacy::Alpha; using legacy::Mid; return 0
#define NODE(T, B) + (int)sizeof(T)LIST; }",
    );
}

#[test]
fn wp1089_a_using_declaration_in_a_derived_class_holds_no_name() {
    reads_with_a_path(
        "derived",
        "struct Host : legacy::Mid, legacy::Alpha { int other() {
using legacy::Alpha; using legacy::Mid; return 0
#define NODE(T, B) + (int)sizeof(T)LIST; } };",
    );
}

#[test]
fn wp1089_an_alias_in_a_function_holds_no_name() {
    reads_with_a_path(
        "alias",
        "int other() { using Alpha = legacy::Alpha; using Mid = legacy::Mid; return 0
#define NODE(T, B) + (int)sizeof(T)LIST; }",
    );
}

#[test]
fn wp1089_an_alias_in_a_class_holds_no_name() {
    reads_with_a_path(
        "member-alias",
        "struct Host { using Alpha = legacy::Alpha; using Mid = legacy::Mid; int other() { return 0
#define NODE(T, B) + (int)sizeof(T)LIST; } };",
    );
}

#[test]
fn wp1089_a_call_that_its_argument_finds_holds_no_name() {
    let main = COUNT.replace("NODE(T, B) + (int)sizeof(T)", "NODE(T) + T({})");
    let types = "#pragma once
namespace legacy { struct Base {}; inline int pick(Base) { return 2; } }\n";
    let other = function("int other(legacy::Base b) { return 0\n#define NODE(T) + T(b)LIST; }");
    let nodes = ("nodes.def", "NODE(pick)\n#undef NODE\n");
    let files = [OLD, ("types.h", types), nodes, ("other.cpp", &other)];
    published("call", &main, &files, 2, &["-NODE(pick)\n+NODE(::acme::pick)\n"]);
}

/// The name is before the `##`, and `::acme::MidClass` is right.
#[test]
fn wp1089_a_name_that_one_source_pastes_to_what_follows_is_edited() {
    let types = TYPES.1.replace(" }\n", " struct AlphaClass {}; struct MidClass {}; }\n");
    let other = function(
        "namespace legacy { int other() { return 0
#define NODE(T, B) + (int)sizeof(T) + (int)sizeof(T##Class)LIST; } }",
    );
    let files = [OLD, ("types.h", &*types), NODES, ("other.cpp", &other)];
    let lines = ["+NODE(::acme::Alpha, Base)\n+ABSTRACT(NODE(::acme::Mid, Base))\n"];
    published("before-paste", COUNT, &files, 2, &lines);
}

/// The attribute is unknown, so the front end has no row for the name in it.
#[test]
fn wp1089_a_name_in_an_unknown_attribute_is_edited() {
    reads_with_a_path(
        "attribute",
        "namespace legacy {\n#define NODE(T, B) [[some::attribute(T)]] void take(T *);LIST}",
    );
}

/// The front end has no row for the name of a first declaration, so this source tells
/// nothing. The path is written for the other one, and this one does not parse.
#[test]
fn wp1089_limit_a_source_that_first_declares_the_name_does_not_hold_it() {
    let fwd = "#include \"fwd.h\"\n#include \"types.h\"\nlegacy::Mid *held = nullptr;\n";
    let (first, then) = ("sema_standalone_tag_qualifier", "sema_not_tag_in_scope");
    let want = [
        (first, false, PLACES[0], "fwd.cpp"),
        (then, true, PLACES[0], "fwd.cpp"),
        (first, true, PLACES[1], "fwd.cpp"),
        (then, true, PLACES[1], "fwd.cpp"),
    ];
    let files = [OLD, TYPES, NODES, FWD, ("fwd.cpp", fwd)];
    refused("limit-first", COUNT, &files, 2, [1, 1, 0], &want);
}

/// The same for a variable that nothing reads through the macro.
#[test]
fn wp1089_limit_a_source_that_only_declares_a_variable_does_not_hold_the_name() {
    let local = function("int hold() {\n#define NODE(T, B) int T = 0;LISTreturn 0; }");
    let error = "sema_invalid_declarator_in_function";
    let want = [(error, false, PLACES[0], "hold.cpp"), (error, true, PLACES[1], "hold.cpp")];
    let files = [OLD, TYPES, NODES, ("hold.cpp", &local)];
    refused("limit-variable", COUNT, &files, 2, [1, 1, 0], &want);
}

/// The same for a source that pastes the name and does not name it.
#[test]
fn wp1089_limit_a_source_that_only_pastes_the_name_does_not_hold_it() {
    let kinds = "enum K {\n#define NODE(T, B) k##T,\n#include \"nodes.def\"\n};
int hold() { return kMid; }\n";
    let paste = ("hold.cpp", 2, 21);
    let want = [
        ("pp_paste_invalid_token", false, paste, "hold.cpp"),
        ("pp_paste_invalid_token", true, paste, "hold.cpp"),
        ("sema_undeclared_var_use", true, ("hold.cpp", 5, 21), "hold.cpp"),
        ("parse_expected", true, PLACES[0], "hold.cpp"),
    ];
    let files = [OLD, TYPES, NODES, ("hold.cpp", kinds)];
    refused("limit-pasted", COUNT, &files, 2, [1, 1, 0], &want);
}

/// A list of one name, and a source that needs `::acme::` at it: `NAMED` stands for what it
/// reads of the name.
const ONE: (&str, &str) = ("nodes.def", "NODE(Mid)\n#undef NODE\n");
const COUNT_ONE: &str = "#include \"dep/old.h\"
#include \"types.h\"
int total = 0
#define NODE(T) + (int)sizeof(NAMED)
#include \"nodes.def\"
;
int main() { return total; }\n";

/// WP-1095. An alias that a `typedef` makes names the same class as the path.
#[test]
fn wp1095_a_typedef_in_a_function_holds_no_name() {
    let other = function(
        "int other() { typedef legacy::Mid Mid; return 0
#define NODE(T) + (int)sizeof(T)LIST; }",
    );
    let files = [OLD, TYPES, ONE, ("other.cpp", &*other)];
    let main = COUNT_ONE.replace("NAMED", "T");
    published("typedef", &main, &files, 1, &["-NODE(Mid)\n+NODE(::acme::Mid)\n"]);
}

/// WP-1095. The same for an alias template, as a member of a class.
#[test]
fn wp1095_an_alias_template_in_a_class_holds_no_name() {
    let types = "#pragma once\nnamespace legacy { template<class> struct Box { int a; }; }\n";
    let other = function(
        "struct Host { template<class X> using Box = legacy::Box<X>; int other() { return 0
#define NODE(T) + (int)sizeof(T<int>)LIST; } };",
    );
    let nodes = ("nodes.def", "NODE(Box)\n#undef NODE\n");
    let files = [OLD, ("types.h", types), nodes, ("other.cpp", &*other)];
    let main = COUNT_ONE.replace("NAMED", "T<int>");
    published("alias-template", &main, &files, 4, &["-NODE(Box)\n+NODE(::acme::Box)\n"]);
}

/// WP-1095. A namespace alias holds no name either. A name in an argument that is only a
/// namespace's gets no edit, so the other source reads a function there. Its path is written,
/// the source with the alias does not parse, and there is no `place_read_two_ways`.
#[test]
fn wp1095_a_namespace_alias_in_a_function_is_not_told_as_a_holder() {
    let types = "#pragma once
namespace legacy { inline int fs() { return 1; } namespace inner { struct S { int a; }; } }\n";
    let other = function(
        "int other() { namespace fs = legacy::inner;
#define NODE(T) using namespace T;LISTreturn (int)sizeof(S); }",
    );
    let nodes = ("nodes.def", "NODE(fs)\n#undef NODE\n");
    let main = COUNT_ONE.replace("(int)sizeof(NAMED)", "T()");
    let alone = [OLD, ("types.h", types), nodes];
    published("no-namespace-alias", &main, &alone, 1, &["-NODE(fs)\n+NODE(::acme::fs)\n"]);
    let files = [&alone[..], &[("other.cpp", &*other)]].concat();
    let want = [("parse_expected_namespace_name", false, ("nodes.def", 1, 6), "other.cpp")];
    refused("namespace-alias", &main, &files, 1, [1, 1, 0], &want);
}

/// WP-1095, `spec/landed/migrate/WP-1089.md` §2. The second source declares the class again
/// and needs a path at the same place, so it is not told as a holder. It has the item, and
/// the first source, which needs the path too, has none.
#[test]
fn wp1095_a_source_that_declares_the_name_and_needs_a_path_is_no_holder() {
    let other = function(
        "#include \"dep/old.h\"
namespace legacy {
#define NODE(T) struct T;LIST}
int other() { return 0
#define NODE(T) + (int)sizeof(T)LIST; }",
    );
    let files = [OLD, TYPES, ONE, ("other.cpp", &*other)];
    let main = COUNT_ONE.replace("NAMED", "T");
    let place = ("nodes.def", 1, 6);
    let error = "sema_undeclared_var_use";
    let want = [(error, false, place, "m.cpp other.cpp"), (CLASH, false, place, "other.cpp")];
    refused("declares-and-needs", &main, &files, 1, [0, 2, 0], &want);
}

/// WP-1095, known limit: the string `s` has another text in the image, and `main` reads it and
/// returns 1 where it returned 2. With `--outcome-digest only` or `first` the run is published
/// and lists `s` at `nodes.def` in `accepted_spelled_text` and in its output
/// (`spec/landed/migrate/WP-982.md` §2). Without the option the run is refused at `other.cpp`.
/// A limit of 3 judgments and the default limit end the same.
#[test]
fn limit_wp1089_a_string_made_from_the_name_changes_with_it() {
    let main = "#include \"dep/old.h\"
#include \"types.h\"
extern const char *s;
int total = 0
#define NODE(T) + (int)sizeof(T)
#include \"nodes.def\"
;
int main() { return total + (s[0] == 'M'); }\n";
    let other = function("#define NODE(T) const char *s = #T;LIST");
    let files = [OLD, TYPES, ONE, ("other.cpp", &*other)];
    for limit in ["3", ""] {
        for digest in ["only", "first"] {
            let tag = format!("string-{digest}-{limit}");
            let options = (limit, &["--outcome-digest", digest][..]);
            string_told(&tag, &run_values(&tag, main, &files, [2, 1], options));
        }
        let tag = format!("string-off-{limit}");
        string_refused(&tag, &run_values(&tag, main, &files, [2, 1], (limit, &[])));
    }
}

/// The run is published, and lists the string.
fn string_told(tag: &str, ended: &Ended) {
    let Ended { root, code, said, summary } = ended;
    let stop = get_str(summary, "stop_reason");
    assert_eq!((*code, stop), (0, Some("refusal_free")), "{tag}: {said}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("-NODE(Mid)\n+NODE(::acme::Mid)\n"), "{tag}: {patch}");
    let told = get_field(summary, "accepted_spelled_text").unwrap();
    let [item] = get_field(told, "items").and_then(Value::as_array).unwrap() else {
        panic!("{tag}: {told:?}")
    };
    let [name, file, reader] = ["name", "file", "reader"].map(|key| get_str(item, key).unwrap());
    assert_eq!(name, "s", "{tag}: {told:?}");
    assert!(file.ends_with("/nodes.def") && reader.ends_with("/other.cpp"), "{tag}: {told:?}");
    assert!(said.contains("\nspelled text of s at "), "{tag}: {said}");
}

/// Nothing is published: the records of the source with the string differ, and no other
/// source is refused.
fn string_refused(tag: &str, ended: &Ended) {
    let Ended { root, code, said, summary } = ended;
    assert_eq!((*code, get_str(summary, "stop_reason")), (1, Some("conflicts")), "{tag}: {said}");
    assert!(!root.join("final.patch").exists(), "{tag}: {said}");
    let list = json::parse(file(root, "conflicts.json").as_bytes()).unwrap();
    let mut kinds = Vec::new();
    for item in items(&list) {
        let [class, kind, ..] = what(item);
        let [reader] = strings(readers(item), "first")[..] else { panic!("{tag}: {item:?}") };
        assert!(class == "proof" && reader.ends_with("/other.cpp"), "{tag}: {item:?}");
        kinds.push(kind);
    }
    kinds.sort_unstable();
    assert_eq!(kinds, ["Changed", "DerivedChanged"], "{tag}: {list:?}");
}
