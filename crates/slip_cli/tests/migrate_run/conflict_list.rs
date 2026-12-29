//! WP-945, `spec/landed/migrate/WP-945.md`: the list of the causes for which a
//! judged run published nothing.
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::*;
use std::collections::BTreeSet;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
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

const REDEFINED: [&str; 4] = ["spelling", "sema_redefinition", "gap", "not_parsed"];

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
        assert_eq!(get_str(item, "state"), Some("open"));
        assert_eq!(get_u64(readers(item), "count"), Some(3));
        let mains = strings(readers(item), "first");
        let ends: Vec<_> = mains.iter().map(|m| m.rsplit('/').next().unwrap()).collect();
        assert_eq!(ends, ["a.cpp", "b.cpp", "m.cpp"]);
        assert_eq!(get_str(readers(item), "witness"), Some(mains[0]));
        assert_eq!(at(item), ("t.h", 3, 24));
        assert_eq!(entities(item), [["old::T", "enclosing", "moves"]]);
        assert_eq!((get_u64(&list, "conflict"), get_u64(&list, "gap")), (Some(0), Some(1)));
        // The last line names the file, and the text has the same item.
        let file = root.join("rounds/conflicts.json");
        assert_eq!(line, format!("1 cause(s) in {}", file.display()));
        let text = fs::read_to_string(root.join("rounds/conflicts.txt")).unwrap();
        assert!(text.contains(&format!("\n{} gap spelling (sema_redefinition)\n", id(item))));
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
    let bytes = || {
        ["conflicts.json", "conflicts.txt"].map(|f| fs::read(root.join("rounds").join(f)).unwrap())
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
        written.push(bytes());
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
        assert_eq!(
            (get_str(asks, "role"), get_str(asks, "side")),
            (Some("enclosing"), Some("stays"))
        );
        assert_eq!(get_field(asks, "owned"), Some(&Value::Bool(true)));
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
