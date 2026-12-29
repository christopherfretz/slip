//! WP-945, `spec/landed/migrate/WP-945.md`: the list of the causes for which a
//! judged run published nothing.
use super::wp438_judge::{run_text, run_to_end};
use super::wp463_ladders::rows;
use super::*;
use std::collections::BTreeSet;

pub(super) const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const DECIDED: [&str; 4] = [
    "decided_by_records",
    "decided_by_compiler_equal_rows",
    "decided_by_compiler_differing_rows",
    "not_decided",
];
/// The destination has both names already.
pub(super) const TAKEN: &str =
    "#pragma once\nnamespace neu { struct T { int v; }; struct U { int v; }; }\n";
pub(super) const T_H: &str =
    "#pragma once\n#include \"dep/neu.h\"\nnamespace old { struct T {}; }\n";
const U_H: &str = "#pragma once\n#include \"dep/neu.h\"\nnamespace old { struct U {}; }\n";
pub(super) const PICK: &str =
    "#pragma once\nnamespace neu { inline int pick(char) { return 1; } }\n";

/// The list of a run that judges one image with `workers`, and the last line
/// that it prints. Each refused reader is in the list.
pub(super) fn judged(
    root: &Path,
    main: &str,
    files: &[(&str, &str)],
    (standard, workers): (&str, &str),
) -> (Value, String) {
    judged_with(root, main, "", files, (standard, workers))
}

/// The same with a policy.
pub(super) fn judged_with(
    root: &Path,
    main: &str,
    policy: &str,
    files: &[(&str, &str)],
    parse: (&str, &str),
) -> (Value, String) {
    let (code, summary, out) = run_with(root, main, policy, files, parse);
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{out}");
    let lines: Vec<_> = out.lines().rev().take(2).collect();
    let [line, causes] = lines[..] else { panic!("{out}") };
    assert!(causes.starts_with("conflicts: nothing is published; "), "{out}");
    let list = json::parse(&fs::read(root.join("rounds/conflicts.json")).unwrap()).unwrap();
    let control = wp463_ladders::report(&summary).get("judged_control").unwrap().clone();
    let refused = rows(control.get("unpublished").unwrap(), "readers");
    assert!(!refused.is_empty(), "{control:?}");
    let named: BTreeSet<_> =
        items(&list).iter().flat_map(|item| strings(readers(item), "first")).collect();
    for reader in refused.iter().take(5) {
        assert!(named.contains(get_str(reader, "main").unwrap()), "{list:?}");
    }
    let count = |key| get_u64(get_field(&list, "readers").unwrap(), key).unwrap();
    let not_accepted = count("not_parsed") + count("refused") + count("no_verdict");
    assert_eq!(not_accepted, refused.len() as u64, "{list:?}");
    assert_eq!(count("total") - count("accepted"), not_accepted, "{list:?}");
    assert_eq!(get_u64(&list, "version"), Some(1));
    // The counts of WP-942 are those of the summary, and of the same image.
    let decided = DECIDED.map(|key| get_u64(&list, key).unwrap());
    assert_eq!(decided, DECIDED.map(|key| get_u64(&summary, key).unwrap()));
    assert_eq!((decided[3], decided.iter().sum()), (not_accepted, count("total")), "{list:?}");
    (list, line.to_owned())
}

/// The exit code, the summary and the output.
fn run(
    root: &Path,
    main: &str,
    files: &[(&str, &str)],
    parse: (&str, &str),
) -> (i32, Value, String) {
    run_with(root, main, "", files, parse)
}

pub(super) fn run_with(
    root: &Path,
    main: &str,
    policy: &str,
    files: &[(&str, &str)],
    (standard, workers): (&str, &str),
) -> (i32, Value, String) {
    let rounds = root.join("rounds");
    let options = [
        "--judged-control",
        "--closed-world",
        "--from",
        "old",
        "--to",
        "neu",
        "-j",
        workers,
        "--rounds-dir",
        rounds.to_str().unwrap(),
    ];
    let parse = (&options[..], standard);
    let (code, _, summary) = run_to_end(root, "40", main, policy, files, parse, |_| {});
    (code, summary, fs::read_to_string(root.join("stdout")).unwrap())
}

pub(super) fn items(list: &Value) -> &[Value] {
    rows(list, "items")
}

pub(super) fn readers(item: &Value) -> &Value {
    get_field(item, "readers").unwrap()
}

pub(super) fn strings<'a>(of: &'a Value, key: &str) -> Vec<&'a str> {
    rows(of, key).iter().map(|v| v.as_str().unwrap()).collect()
}

pub(super) fn id(item: &Value) -> &str {
    get_str(item, "id").unwrap()
}

/// Class, kind, label and what is blocked.
pub(super) fn what(item: &Value) -> [&str; 4] {
    ["class", "kind", "label", "blocks"].map(|key| get_str(item, key).unwrap())
}

/// File name, line and column of a place.
fn place(of: &Value) -> (&str, u64, u64) {
    let file = get_str(of, "file").unwrap().rsplit('/').next().unwrap();
    (file, get_u64(of, "line").unwrap(), get_u64(of, "column").unwrap())
}

pub(super) fn at(item: &Value) -> (&str, u64, u64) {
    place(get_field(item, "place").unwrap())
}

pub(super) fn entities(item: &Value) -> Vec<[&str; 3]> {
    let listed = rows(item, "entities").iter();
    listed.map(|e| ["name", "role", "side"].map(|key| get_str(e, key).unwrap())).collect()
}

const REDEFINED: [&str; 4] =
    ["collision/declaration", "sema_redefinition", "conflict", "not_parsed"];

#[test]
fn wp945_the_readers_of_one_cause_are_one_item() {
    let user =
        |n: &str| format!("#include \"t.h\"\nint {n}() {{ old::T t; (void)t; return 1; }}\n");
    let (a, b) = (user("a"), user("b"));
    let files = [("dep/neu.h", TAKEN), ("t.h", T_H), ("a.cpp", &*a), ("b.cpp", &*b)];
    for standard in STANDARDS {
        let root = test_root(&format!("wp945-one-{standard}"));
        let (list, line) = judged(&root, &user("m"), &files, (standard, "1"));
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!(what(item), REDEFINED);
        assert_eq!((get_u64(item, "order"), get_field(item, "after")), (Some(1), None));
        assert_eq!(get_str(item, "state"), Some("looked_past"));
        assert_eq!(get_u64(readers(item), "count"), Some(3));
        let mains = strings(readers(item), "first");
        let ends: Vec<_> = mains.iter().map(|m| m.rsplit('/').next().unwrap()).collect();
        assert_eq!(ends, ["a.cpp", "b.cpp", "m.cpp"]);
        assert_eq!(get_str(readers(item), "witness"), Some(mains[0]));
        assert_eq!(at(item), ("t.h", 3, 24));
        let pair = [["old::T", "subject", "moves"], ["neu::T", "other", "read_only"]];
        assert_eq!(entities(item), pair);
        assert_eq!((get_u64(&list, "conflict"), get_u64(&list, "gap")), (Some(1), Some(0)));
        // The last line names the file, and the text has the same item.
        let file = root.join("rounds/conflicts.json");
        assert_eq!(line, format!("1 cause(s) in {}", file.display()));
        let text = fs::read_to_string(root.join("rounds/conflicts.txt")).unwrap();
        assert!(text.contains(&format!(
            "\n{} conflict collision/declaration (sema_redefinition), looked past\n",
            id(item)
        )));
        // Nothing is written of the image.
        assert!(!root.join("final.patch").exists());
    }
}

#[test]
fn wp945_a_later_error_of_a_reader_comes_after_its_first() {
    let main = "#include \"dep/neu.h\"\nnamespace old { struct T {}; }\n\
                namespace old { struct U {}; }\nint main() { old::T t; old::U u; (void)t; (void)u; }\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp945-two-{standard}"));
        let (list, _) = judged(&root, main, &[("dep/neu.h", TAKEN)], (standard, "1"));
        let [first, second] = items(&list) else { panic!("{list:?}") };
        assert_eq!([what(first), what(second)], [REDEFINED; 2]);
        assert_eq!([at(first), at(second)], [("m.cpp", 2, 24), ("m.cpp", 3, 24)]);
        assert_eq!((get_u64(first, "order"), get_field(first, "after")), (Some(1), None));
        assert_eq!(
            (get_u64(second, "order"), get_str(second, "after")),
            (Some(2), Some(id(first)))
        );
    }
}

/// An error that is the first of one reader is a root, also where it is a later
/// one of another.
#[test]
fn wp945_two_causes_are_two_roots_with_the_larger_first() {
    let user = |h: &str, n: &str| format!("#include \"{h}\"\nint {n}() {{ return 1; }}\n");
    let two = [user("t.h", "a"), user("t.h", "b")];
    let (one, both) = (user("u.h", "c"), "#include \"t.h\"\n#include \"u.h\"\n");
    let mut files = vec![("dep/neu.h", TAKEN), ("t.h", T_H), ("u.h", U_H), ("a.cpp", &two[0])];
    files.extend([("b.cpp", &*two[1]), ("c.cpp", &one)]);
    for standard in STANDARDS {
        for (tag, more, counts) in
            [("apart", None, [2, 1]), ("both", Some(("d.cpp", both)), [3, 2])]
        {
            let root = test_root(&format!("wp945-roots-{tag}-{standard}"));
            let files: Vec<_> = files.iter().copied().chain(more).collect();
            let (list, _) = judged(&root, "int main() {}\n", &files, (standard, "1"));
            let [t, u] = items(&list) else { panic!("{list:?}") };
            assert_eq!([at(t), at(u)], [("t.h", 3, 24), ("u.h", 3, 24)], "{tag}");
            for (item, count) in [t, u].into_iter().zip(counts) {
                assert_eq!((what(item), get_u64(item, "order")), (REDEFINED, Some(1)), "{tag}");
                assert_eq!(get_u64(readers(item), "count"), Some(count), "{tag}");
            }
        }
    }
}

#[test]
fn wp945_an_id_is_that_of_its_place_and_not_of_the_run() {
    let user = |n: &str| format!("#include \"t.h\"\nint {n}() {{ return 1; }}\n");
    let (a, b) = (user("a"), user("b"));
    let above = T_H.replace("namespace", "\nnamespace");
    let root = test_root("wp945-identity");
    // The command of a rename has the options of the run, and so the number of workers.
    let bytes = |workers: &str| {
        ["conflicts.json", "conflicts.txt"].map(|f| {
            let text = fs::read_to_string(root.join("rounds").join(f)).unwrap();
            text.replace(&format!(" -j {workers} "), " -j N ")
        })
    };
    let mut seen = Vec::new();
    let mut written = Vec::new();
    for (header, main, workers) in [
        (T_H, "int main() {}\n", "1"),
        (T_H, "int main() {}\n", "4"),
        (T_H, "int main() { return 0; }\n", "4"),
        (&above, "int main() { return 0; }\n", "4"),
    ] {
        let files = [("dep/neu.h", TAKEN), ("t.h", header), ("a.cpp", &a), ("b.cpp", &b)];
        if root.join("store").exists() {
            fs::remove_dir_all(root.join("store")).unwrap();
        }
        let (list, _) = judged(&root, main, &files, ("c++17", workers));
        let [item] = items(&list) else { panic!("{list:?}") };
        seen.push((id(item).to_owned(), get_str(item, "evidence").unwrap().to_owned(), at(item).1));
        written.push(bytes(workers));
    }
    assert_eq!(written[0], written[1], "one worker and four");
    assert_eq!(seen[0], seen[2], "an edit of another file");
    assert_eq!((seen[2].2, seen[3].2), (3, 4));
    assert_ne!(seen[2].0, seen[3].0, "a line above the place");
}

#[test]
fn wp945_a_name_that_finds_the_destination_is_a_conflict() {
    // In the last program the call keeps its text and changes what it finds.
    let old =
        "#include \"dep/neu.h\"\nnamespace old { inline int pick(unsigned char) { return 2; } ";
    let far = "}\nint main() { char c = 0; return old::pick(c) - 2; }\n";
    let near =
        "\ninline int use(char c) { return pick(c); } }\nint main() { return old::use(1) - 2; }\n";
    let pair = [
        ["neu::pick(char)", "subject", "read_only"],
        ["old::pick(unsigned char)", "subject", "moves"],
    ];
    for standard in STANDARDS {
        for (tag, end, place) in [("far", far, ("m.cpp", 3, 33)), ("near", near, ("m.cpp", 3, 33))]
        {
            let root = test_root(&format!("wp945-pick-{tag}-{standard}"));
            let main = format!("{old}{end}");
            let (list, _) = judged(&root, &main, &[("dep/neu.h", PICK)], (standard, "1"));
            let [item] = items(&list) else { panic!("{tag}: {list:?}") };
            assert_eq!(what(item), ["collision/binding", "denotes_other", "conflict", "refused"]);
            assert_eq!((at(item), get_u64(item, "order")), (place, Some(1)), "{tag}");
            let found = entities(item);
            let subjects: BTreeSet<_> = found.iter().filter(|e| e[1] == "subject").collect();
            assert_eq!(subjects, pair.iter().collect(), "{tag}: {found:?}");
            let owned: Vec<_> = rows(item, "entities")
                .iter()
                .map(|e| (get_str(e, "side").unwrap(), get_field(e, "owned").unwrap().clone()))
                .filter(|(side, _)| *side == "read_only")
                .collect();
            assert_eq!(owned, [("read_only", Value::Null)]);
            assert_eq!((get_u64(&list, "conflict"), get_u64(&list, "gap")), (Some(1), Some(0)));
        }
    }
}

/// Verify gives no pair for a name of an instantiation, so its item is a gap.
/// The function is owned and outside of what moves.
#[test]
fn wp945_a_row_without_both_entities_is_a_gap() {
    let dep = "#pragma once\nstruct B {};\nconstexpr int hit(const B &) { return 1; }\n\
               namespace neu { template <class T> constexpr int hit(const T &) { return 2; } }\n";
    let asks = "#pragma once\n#include \"dep/x.h\"\n\
                template <class T> int asks(T t) { return hit(t); }\n";
    let main = "#include \"asks.h\"\nnamespace old { struct E : B { int v; }; }\n\
                int main() { return asks(old::E{}) - 1; }\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp945-asks-{standard}"));
        let files = [("dep/x.h", dep), ("asks.h", asks)];
        let (list, _) = judged(&root, main, &files, (standard, "1"));
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!(what(item), ["proof", "DerivedChanged", "gap", "refused"]);
        assert_eq!(at(item), ("asks.h", 3, 43));
        let [asks] = rows(item, "entities") else { panic!("{item:?}") };
        // The plan does not list the template, so nothing says where its instance is.
        assert_eq!(
            (get_str(asks, "role"), get_str(asks, "side")),
            (Some("enclosing"), Some("unknown"))
        );
        assert_eq!(get_field(asks, "owned"), Some(&Value::Null));
    }
}

/// Verify accepts these readers, and the comparison of the emitted code does not.
#[test]
fn wp945_a_refusal_of_the_emitted_code_is_one_item_with_its_symbol() {
    let said = "#pragma once\nnamespace old { struct E {}; }\n\
                template <class T> inline const char *said() { return __PRETTY_FUNCTION__; }\n";
    let user =
        |n: &str| format!("#include \"said.h\"\nconst char *{n}() {{ return said<old::E>(); }}\n");
    let (a, b) = (user("a"), user("b"));
    for standard in STANDARDS {
        let root = test_root(&format!("wp945-emitted-{standard}"));
        let files = [("said.h", said), ("a.cpp", &*a), ("b.cpp", &*b)];
        let (list, _) = judged(&root, "int main() {}\n", &files, (standard, "1"));
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!(what(item), ["proof", "compiled", "gap", "refused"]);
        assert_eq!(get_u64(readers(item), "count"), Some(2));
        assert_eq!(get_field(item, "place"), Some(&Value::Null));
        assert!(get_str(item, "symbol").unwrap().starts_with("_Z4saidIN3old1EEE"), "{item:?}");
    }
}

/// An error in the body of a macro is where the macro's argument is written.
/// Both arguments have their own item.
#[test]
fn wp945_an_error_of_an_expansion_is_put_where_its_name_is_written() {
    let main = "#include \"dep/neu.h\"\n#define DECL(N) struct N {};\n\
                namespace old { DECL(T) DECL(U) }\nint main() { old::T t; (void)t; }\n";
    let root = test_root("wp945-macro");
    let (list, _) = judged(&root, main, &[("dep/neu.h", TAKEN)], ("c++17", "1"));
    let [t, u] = items(&list) else { panic!("{list:?}") };
    assert_eq!([what(t), what(u)], [REDEFINED; 2]);
    assert_eq!([at(t), at(u)], [("m.cpp", 3, 22), ("m.cpp", 3, 30)]);
    assert_eq!(get_str(u, "after"), Some(id(t)));
}

/// One cause that the readers reach through different headers.
#[test]
fn wp945_a_cause_is_one_item_through_every_includer() {
    let through = "#pragma once\n#include \"t.h\"\n";
    let files = [
        ("dep/neu.h", TAKEN),
        ("t.h", T_H),
        ("x.h", through),
        ("y.h", through),
        ("a.cpp", "#include \"x.h\"\n"),
        ("b.cpp", "#include \"y.h\"\n"),
    ];
    let root = test_root("wp945-includers");
    let (list, _) = judged(&root, "int main() {}\n", &files, ("c++17", "1"));
    let [item] = items(&list) else { panic!("{list:?}") };
    assert_eq!((at(item), get_u64(readers(item), "count")), (("t.h", 3, 24), Some(2)));
}

/// A run that publishes has no list, and removes the one of the run before it.
#[test]
fn wp945_a_run_that_publishes_leaves_no_list() {
    let root = test_root("wp945-published");
    let main = "#include \"t.h\"\nint main() { old::T t; (void)t; }\n";
    let taken = [("dep/neu.h", TAKEN), ("t.h", T_H)];
    judged(&root, main, &taken, ("c++17", "1"));
    fs::remove_dir_all(root.join("store")).unwrap();
    let free = [("dep/neu.h", "#pragma once\n"), ("t.h", T_H)];
    let (code, summary, out) = run(&root, main, &free, ("c++17", "1"));
    assert_eq!(code, 0, "{out}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(!out.contains("conflicts.json"), "{out}");
    for file in ["conflicts.json", "conflicts.txt", "steps.proposed", "steps.next"] {
        assert!(!root.join("rounds").join(file).exists(), "{file}");
    }
}

/// The list and the text of a run with more options that publishes nothing.
fn listed(
    root: &Path,
    main: &str,
    files: &[(&str, &str)],
    policy: &str,
    more: &[&str],
) -> (Value, String) {
    let rounds = root.join("rounds");
    let mut options =
        vec!["--judged-control", "--closed-world", "--from", "old", "--to", "neu", "--rounds-dir"];
    options.push(rounds.to_str().unwrap());
    options.extend(more);
    let (code, out, _) = run_to_end(root, "40", main, policy, files, (&options, "c++17"), |_| {});
    assert_eq!(code, 1, "{out}");
    let list = json::parse(&fs::read(rounds.join("conflicts.json")).unwrap()).unwrap();
    (list, fs::read_to_string(rounds.join("conflicts.txt")).unwrap())
}

/// Each entity of the list, by its name, with its side and whether it is owned.
fn sides(list: &Value) -> BTreeSet<(Option<&str>, &str, bool)> {
    let all = items(list).iter().flat_map(|item| rows(item, "entities"));
    all.map(|e| {
        let owned = get_field(e, "owned") == Some(&Value::Bool(true));
        (get_str(e, "name"), get_str(e, "side").unwrap(), owned)
    })
    .collect()
}

/// Every owned unit moves, and so does the template of the instance.
#[test]
fn wp945_an_instance_is_on_the_side_of_its_template() {
    let t = "#pragma once\n#include \"dep/neu.h\"\nnamespace old { inline int pick(unsigned char) \
             { return 2; } template<class T> int call(T t) { return old::pick(t); } }\n";
    let main = "#include \"t.h\"\nint m() { return old::call((char)1); }\n";
    let files = [("dep/neu.h", PICK), ("t.h", t)];
    let (list, text) = listed(&test_root("wp945-instance"), main, &files, "", &[]);
    assert_eq!(get_u64(&list, "owned"), get_u64(&list, "proposed"), "{text}");
    let sides = sides(&list);
    assert!(sides.iter().all(|(_, side, _)| *side != "stays"), "{list:?}");
    let instance = |(name, side, owned): &(Option<&str>, &str, bool)| {
        name.is_some_and(|name| name.contains("call<char>")) && *side == "moves" && *owned
    };
    assert!(sides.iter().any(instance), "{list:?}");
}

/// A using-declaration of a source file is no unit of the plan. It is on the side
/// of what it names. What the image has in its place names something else.
#[test]
fn wp945_a_using_declaration_is_on_the_side_of_what_it_names() {
    let t = "#pragma once\n#include \"dep/neu.h\"\n\
             namespace old { inline int pick(unsigned char) { return 2; } }\n";
    let main = "#include \"t.h\"\nusing old::pick;\nint m() { char c = 0; return pick(c); }\n";
    let files = [("dep/neu.h", PICK), ("t.h", t)];
    let (list, _) = listed(&test_root("wp945-using"), main, &files, "", &[]);
    let sides = sides(&list);
    assert!(sides.iter().all(|(_, side, _)| *side != "stays"), "{sides:?}");
    for wanted in [
        (Some("<using old::pick>"), "moves", true),
        (Some("<shadow neu::pick(char)>"), "unknown", false),
        (Some("<using neu::pick>"), "unknown", false),
    ] {
        assert!(sides.contains(&wanted), "{wanted:?}: {sides:?}");
    }
}

/// A namespace with an attribute is an entity, and in no plan. It can be opened in
/// other files than the one of its finding.
#[test]
fn wp945_a_namespace_has_no_side() {
    let open = "#pragma once\nnamespace old { inline int dep() { return 1; } }\n";
    let marked = open.replace("old", "old [[deprecated]]");
    let class = "{ struct T {}; }\nint m() { return old::dep(); }\n";
    let main = |old: &str| format!("#include \"dep/o.h\"\nnamespace {old} {class}");
    for (tag, dep, main) in
        [("own", open, main("old [[deprecated]]")), ("dep", &*marked, main("old"))]
    {
        let root = test_root(&format!("wp945-namespace-{tag}"));
        let (list, _) = listed(&root, &main, &[("dep/o.h", dep)], "", &[]);
        assert!(sides(&list).contains(&(Some("old"), "unknown", false)), "{tag}: {list:?}");
        assert!(sides(&list).iter().all(|(_, side, _)| *side != "stays"), "{tag}: {list:?}");
        let mut all = items(&list).iter().flat_map(|item| rows(item, "entities"));
        let namespace = all.find(|e| get_str(e, "name") == Some("old")).unwrap();
        assert_eq!(get_str(namespace, "kind"), Some("namespace"), "{tag}");
    }
}

/// The directive of a source file is in no plan either, and what it names is a
/// namespace.
#[test]
fn wp945_a_using_directive_has_no_side() {
    let main = "#include \"x.h\"\nusing namespace old;\nusing namespace sub;\n\
                #include \"dep/other.h\"\n";
    let x = "#include \"dep/d.h\"\nnamespace old { namespace sub { int f() { return 4; } } \
             int g() { return 1; } }\n";
    let files = [
        ("x.h", x),
        ("dep/d.h", "namespace old { int dep(); }\n"),
        ("dep/other.h", "namespace old { namespace sub { int keep(); } }\n"),
    ];
    let (list, _) = listed(&test_root("wp945-directive"), main, &files, "", &[]);
    let kinds: BTreeSet<_> = items(&list).iter().map(|item| get_str(item, "kind")).collect();
    assert_eq!(kinds, [Some("Added"), Some("Removed")].into());
    let mut all = items(&list).iter().flat_map(|item| rows(item, "entities"));
    let removed = all.find(|e| get_str(e, "name") == Some("<using_directive old::sub>")).unwrap();
    assert_eq!(get_str(removed, "kind"), Some("using_directive"));
    assert_eq!(get_str(removed, "side"), Some("unknown"));
    assert_eq!(get_field(removed, "owned"), Some(&Value::Null));
}

const PASTE: &str = "#define CAT2(a, b) a##b\n#define CAT(a, b) CAT2(a, b)\n";

/// A destination with `T0` to `T19`.
fn twenty() -> String {
    let taken: Vec<_> = (0..20).map(|i| format!("struct T{i} {{}};")).collect();
    format!("#pragma once\nnamespace neu {{ {} }}\n", taken.join(" "))
}

/// The error of a pasted name has no caret. It is where the macro is used, and
/// about the declaration that it names. No record has the key of a pasted name, so the
/// collision is not shown to be one.
#[test]
fn wp945_each_pasted_name_is_an_item() {
    let neu = twenty();
    let old: Vec<_> = (0..20).map(|i| format!("struct CAT(T, {i}) {{}};")).collect();
    let old = old.join("\n");
    for (tag, define) in [("one", "#define CAT(a, b) a##b\n"), ("two", PASTE)] {
        let t =
            format!("#pragma once\n#include \"dep/neu.h\"\n{define}namespace old {{\n{old}\n}}\n");
        let files = [("dep/neu.h", &*neu), ("t.h", &*t)];
        let main = "#include \"t.h\"\nint m() { return 1; }\n";
        let root = test_root(&format!("wp945-pasted-{tag}"));
        let (list, text) = listed(&root, main, &files, "", &[]);
        assert_eq!(items(&list).len(), 20, "{text}");
        assert_eq!(items(&list).iter().map(id).collect::<BTreeSet<_>>().len(), 20);
        let first = 4 + define.lines().count() as u64;
        let mut lines: Vec<_> = items(&list).iter().map(|item| at(item).1).collect();
        lines.sort_unstable();
        assert_eq!(lines, (first..first + 20).collect::<Vec<_>>(), "{text}");
        for item in items(&list) {
            assert_eq!(
                what(item),
                ["spelling", "sema_redefinition", "gap", "not_parsed"],
                "{text}"
            );
            assert_eq!(place(get_field(item, "declaration").unwrap()).0, "neu.h", "{text}");
        }
    }
}

/// `SUF` is the number of the reader if `own`, and else 0.
fn pasted_readers(tag: &str, own: bool) -> (Value, String) {
    let neu = twenty();
    let t = format!(
        "#pragma once\n#include \"dep/neu.h\"\n{PASTE}namespace old {{ struct CAT(T, SUF) {{}}; }}\n"
    );
    let user = |i: usize| {
        let suffix = if own { i } else { 0 };
        (format!("a{i:02}.cpp"), format!("#define SUF {suffix}\n#include \"t.h\"\n"))
    };
    let users: Vec<_> = (1..20).map(user).collect();
    let mut files = vec![("dep/neu.h", &*neu), ("t.h", &*t)];
    files.extend(users.iter().map(|(name, text)| (&**name, &**text)));
    let main = "#define SUF 0\n#include \"t.h\"\nint main() {}\n";
    listed(&test_root(&format!("wp945-{tag}")), main, &files, "", &[])
}

/// One place with another entity in each reader is as many causes, and with the
/// same one it is one.
#[test]
fn wp945_a_pasted_name_is_one_item_for_each_entity() {
    for (tag, own, count, each) in [("own", true, 20, 1), ("same", false, 1, 20)] {
        let (list, text) = pasted_readers(tag, own);
        assert_eq!(items(&list).len(), count, "{text}");
        for item in items(&list) {
            assert_eq!(get_u64(readers(item), "count"), Some(each), "{text}");
        }
    }
}

/// One error in twenty readers, each with its own class around it.
fn many() -> (Value, String) {
    let neu = "#pragma once\nnamespace neu { inline long pick(char) { return 1; } }\n";
    let t = format!(
        "#pragma once\n#include \"dep/neu.h\"\n{PASTE}namespace old {{\n\
         inline int pick(unsigned char) {{ return 2; }}\n\
         struct CAT(T, SUF) {{ static_assert(sizeof(pick((char)1)) == sizeof(int), \"\"); }};\n}}\n"
    );
    let user = |i| (format!("a{i:02}.cpp"), format!("#define SUF {i}\n#include \"t.h\"\n"));
    let users: Vec<_> = (1..20).map(user).collect();
    let mut files = vec![("dep/neu.h", neu), ("t.h", &*t)];
    files.extend(users.iter().map(|(name, text)| (&**name, &**text)));
    let main = "#define SUF 0\n#include \"t.h\"\nint main() {}\n";
    listed(&test_root("wp945-many"), main, &files, "", &[])
}

/// An item has five readers by name and twelve entities that are no subjects. The
/// text counts all that it does not show.
#[test]
fn wp945_what_an_item_leaves_out_is_counted() {
    let (list, text) = many();
    let [item] = items(&list) else { panic!("{text}") };
    let first = strings(readers(item), "first").len();
    assert_eq!((get_u64(readers(item), "count"), first), (Some(20), 5), "{text}");
    let around = |e: &&Value| get_str(e, "role") != Some("subject");
    assert_eq!(rows(item, "entities").iter().filter(around).count(), 12, "{text}");
    let all = rows(item, "entities").len() as u64 + get_u64(item, "entities_omitted").unwrap();
    assert!(all >= 20, "{text}");
    let shown = text.matches(": moves").count() as u64;
    let more = text.lines().find_map(|line| line.trim().strip_prefix("and ")).unwrap();
    let more: u64 = more.trim_end_matches(" more").parse().unwrap();
    assert_eq!(shown + more, all, "{text}");
}

/// The compiler rejects the image for two reasons in two files. Its words are not
/// read, so the item says that it can be several causes, and has what the compiler
/// said of each reader that it names.
#[test]
fn wp945_what_the_compiler_rejects_is_one_item_with_a_line_for_each_reader() {
    use std::os::unix::fs::PermissionsExt;
    let own = test_root("wp945-rejected-own");
    let wrapper = own.join("clang++");
    let real = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let script = format!(
        "#!/bin/sh\ncase \"$PWD\" in */emitted/image/*)\n  case \"$*\" in\n  \
         *a.cpp*) echo 't.h:3: error: cause one' >&2; exit 1;;\n  \
         *m.cpp*) echo 'u.h:3: error: cause two' >&2; exit 1;;\n  esac;;\nesac\n\
         exec {real} \"$@\"\n"
    );
    fs::write(&wrapper, script).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let neu = "#pragma once\nnamespace neu { inline int z() { return 0; } }\n";
    let header = |f: &str| {
        format!(
            "#pragma once\n#include \"dep/neu.h\"\nnamespace old {{ inline int {f}() {{ return 2; }} }}\n"
        )
    };
    let (t, u) = (header("f"), header("g"));
    let a = "#include \"t.h\"\nint a() { return old::f(); }\n";
    let files = [("dep/neu.h", neu), ("t.h", &*t), ("u.h", &*u), ("a.cpp", a)];
    let main = "#include \"u.h\"\nint m() { return old::g(); }\n";
    let compiler = format!("--compiler={real}={}", wrapper.display());
    let (list, text) = listed(&test_root("wp945-rejected"), main, &files, "", &[&compiler]);
    let [item] = items(&list) else { panic!("{text}") };
    assert_eq!(what(item), ["proof", "compiled/image_rejected", "gap", "refused"]);
    assert_eq!(get_u64(readers(item), "count"), Some(2));
    assert_eq!(get_str(item, "causes"), Some("not told apart"));
    assert_eq!(get_field(item, "message"), None);
    let named: Vec<_> = rows(readers(item), "named")
        .iter()
        .map(|r| {
            let main = get_str(r, "reader").unwrap().rsplit('/').next().unwrap();
            (main, get_str(r, "first_error").unwrap())
        })
        .collect();
    let said = [("a.cpp", "t.h:3: error: cause one"), ("m.cpp", "u.h:3: error: cause two")];
    assert_eq!(named, said);
    assert!(text.contains("\n  causes not told apart\n"), "{text}");
    for (main, line) in said {
        assert!(text.contains(&format!("{main}: {line}\n")), "{text}");
    }
}

#[test]
fn wp945_the_text_has_the_header_of_the_list() {
    let main = "#include \"t.h\"\nint m() { return 1; }\n";
    let files = [("dep/neu.h", TAKEN), ("t.h", T_H)];
    let (list, text) = listed(&test_root("wp945-header"), main, &files, "", &[]);
    let header = text.split("\n\n").next().unwrap();
    for (name, _) in get_field(&list, "classes").unwrap().as_object().unwrap() {
        let count = get_u64(get_field(&list, "classes").unwrap(), name).unwrap();
        assert!(header.contains(&format!("{count} {name}")), "{name}: {header}");
    }
    for name in DECIDED {
        let count = get_u64(&list, name).unwrap();
        assert!(header.contains(&format!("{count} {name}")), "{name}: {header}");
    }
}

/// The policy file cannot be read, so the run ends before it has read anything
/// else. The list of the run before it is gone.
#[test]
fn wp945_a_run_that_fails_early_leaves_no_list() {
    let root = test_root("wp945-stale");
    let main = "#include \"t.h\"\nint m() { return 1; }\n";
    let files = [("dep/neu.h", TAKEN), ("t.h", T_H)];
    let rounds = root.join("rounds");
    let names = ["conflicts.json", "conflicts.txt"];
    for judged in [true, false] {
        listed(&root, main, &files, "", &[]);
        assert!(names.iter().all(|name| rounds.join(name).exists()));
        let mut options =
            vec!["--from", "old", "--to", "neu", "--rounds-dir", rounds.to_str().unwrap()];
        options.extend(["--judged-control", "--closed-world"].iter().filter(|_| judged));
        let parse = (&options[..], "c++17");
        let (code, out) = run_text(&root, "40", main, "no such line\n", &files, parse, |_| {});
        assert_ne!(code, 0, "{out}");
        assert!(names.iter().all(|name| !rounds.join(name).exists()), "{judged}: {out}");
        fs::remove_dir_all(root.join("store")).unwrap();
    }
}

/// The call of `g` finds another function because the type of its argument
/// changes. Both move, so this is no conflict with the destination.
#[test]
fn wp945_a_name_that_goes_from_one_mover_to_another_is_a_gap() {
    let neu = "#pragma once\nnamespace neu { inline long pick(char) { return 1; } }\n";
    let t = "#pragma once\n#include \"dep/neu.h\"\n\
             namespace old { inline int pick(unsigned char) { return 2; }\n\
             inline int g(int) { return 3; } inline int g(long) { return 4; } }\n";
    let main = "#include \"t.h\"\nint a() { char c = 0; return old::g(old::pick(c)); }\n";
    let files = [("dep/neu.h", neu), ("t.h", t)];
    let (list, text) = listed(&test_root("wp945-movers"), main, &files, "", &[]);
    let mut labels: Vec<_> =
        items(&list).iter().map(|item| get_str(item, "label").unwrap()).collect();
    labels.sort_unstable();
    assert_eq!(labels, ["conflict", "gap"], "{text}");
}

/// The same tree in two places has the same list. Eight entities of it are local to
/// their file: an order by a key with the path in it is another one in each place.
#[test]
fn wp945_a_list_does_not_depend_on_where_the_tree_is() {
    let each = |of: &dyn Fn(u32) -> String| (0..8).map(of).collect::<Vec<_>>().join(" ");
    let main = format!(
        "#include \"dep/neu.h\"\n#include \"t.h\"\nnamespace old {{ {} }}\n\
         int m() {{ char c = 0; return {}; }}\n",
        each(&|i| format!("static int pick{i}(unsigned char) {{ return 2; }}")),
        each(&|i| format!("old::pick{i}(c) +")).trim_end_matches('+'),
    );
    let bad = "#include \"dep/taken.h\"\nnamespace old { struct T {}; }\n";
    let t = "#pragma once\n#include \"dep/neu.h\"\n\
             namespace old { inline int get(unsigned char) { return 2; }\n\
             template<class T> int call(T t) { return old::get(t); } }\n";
    let calls = "#include \"t.h\"\nint c() { return old::call((char)1); }\n";
    let neu = format!(
        "#pragma once\nnamespace neu {{ {}\ninline int get(char) {{ return 1; }} }}\n",
        each(&|i| format!("inline int pick{i}(char) {{ return 1; }}")),
    );
    let files = [
        ("dep/neu.h", &*neu),
        ("dep/taken.h", TAKEN),
        ("t.h", t),
        ("a.cpp", bad),
        ("c.cpp", calls),
    ];
    let run = |name: &str| {
        let root = test_root(name);
        let (list, text) = listed(&root, &main, &files, "", &[]);
        let json = fs::read_to_string(root.join("rounds/conflicts.json")).unwrap();
        let root = root.to_str().unwrap().to_owned();
        (list, [json, text].map(|said| said.replace(&root, "")))
    };
    let (one, two) = (run("wp945-here"), run("wp945-in-another-place"));
    assert!(items(&one.0).len() >= 10, "{}", one.1[1]);
    let ids = |list| items(list).iter().map(|item| id(item).to_owned()).collect::<Vec<_>>();
    assert_eq!(ids(&one.0), ids(&two.0));
    let all = items(&one.0).iter().flat_map(|item| rows(item, "entities"));
    let local = |e: &&Value| get_field(e, "local_to").is_some();
    let local: BTreeSet<_> =
        all.filter(local).map(|e| (get_str(e, "name"), get_str(e, "side"))).collect();
    assert_eq!(local.len(), 8, "{local:?}");
    assert!(local.contains(&(Some("old::pick0(unsigned char)"), Some("moves"))), "{local:?}");
    assert_eq!(one.1, two.1);
}

/// A collision is where the name of the mover is written, which for the body of a macro
/// is one place for all of its uses. Each use is an item of its own.
#[test]
fn wp945_a_collision_in_the_body_of_a_macro_is_an_item_for_each_use() {
    let neu = "#pragma once\nnamespace neu { struct T {}; namespace a { struct T {}; } }\n";
    let main = "#include \"dep/neu.h\"\n#define DECL() struct T {};\n\
                namespace old { DECL() }\nnamespace old { namespace a { DECL() } }\nint main() {}\n";
    let root = test_root("wp945-body");
    let (list, text) = listed(&root, main, &[("dep/neu.h", neu)], "", &[]);
    let [t, u] = items(&list) else { panic!("{text}") };
    assert_eq!([at(t), at(u)], [("m.cpp", 2, 23); 2], "{text}");
    assert_eq!([entities(t)[0][0], entities(u)[0][0]], ["old::T", "old::a::T"], "{text}");
    assert_ne!(id(t), id(u), "{text}");
}
