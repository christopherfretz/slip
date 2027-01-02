//! WP-945, `spec/landed/migrate/WP-945.md`: the list of the causes for which a
//! judged run published nothing.
use super::one_pass::{ONE_PASS, by_compiler};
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
    let rounds = rounds.to_str().unwrap();
    let own = ["--from", "old", "--to", "neu", "-j", workers, "--rounds-dir", rounds];
    let options = [ONE_PASS, &own].concat();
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

/// What an item of the digest has of verify's records: all of it.
pub(super) fn records(item: &Value) -> &[Value] {
    records_in(item)
}

/// The kinds of [`records`], sorted.
pub(super) fn record_kinds(item: &Value) -> Vec<&str> {
    let mut kinds: Vec<_> = records(item).iter().map(|r| get_str(r, "kind").unwrap()).collect();
    kinds.sort_unstable();
    kinds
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
        // What the records find is in the item of the digest (WP-1084).
        let [digest] = items(&list) else { panic!("{list:?}") };
        let [record] = records(digest) else { panic!("{list:?}") };
        assert_eq!((record_kinds(digest), at(record)), (vec!["DerivedChanged"], ("asks.h", 3, 43)));
        assert_eq!(what(digest)[..2], ["proof", "digest_different"]);
        let _judge = by_compiler();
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
    // digest refuses with an item without a symbol: see WP-1020.
    let _judge = by_compiler();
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
    // The argument is in the use itself.
    assert_eq!([t, u].map(|item| get_field(item, "uses")), [None; 2]);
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
    let own = ["--from", "old", "--to", "neu", "--rounds-dir", rounds.to_str().unwrap()];
    let options = [ONE_PASS, &own, more].concat();
    let (code, out, _) = run_to_end(root, "40", main, policy, files, (&options, "c++17"), |_| {});
    assert_eq!(code, 1, "{out}");
    let list = json::parse(&fs::read(rounds.join("conflicts.json")).unwrap()).unwrap();
    (list, fs::read_to_string(rounds.join("conflicts.txt")).unwrap())
}

/// The same where the digest does not judge, so that what the records find is an item. Where it
/// does, that is in the items of the digest, `n` of them, and the binding of a name to an entity
/// of the destination is first (WP-1084).
fn found_by_records(name: &str, main: &str, files: &[(&str, &str)], n: usize) -> (Value, String) {
    let (list, text) = listed(&test_root(&format!("{name}-digest")), main, files, "", &[]);
    let of_digest = |item: &&Value| what(item)[1].starts_with("digest_");
    let (digest, others): (Vec<_>, Vec<_>) = items(&list).iter().partition(of_digest);
    assert_eq!(digest.len(), n, "{text}");
    assert!(digest.iter().all(|item| !records(item).is_empty()), "{text}");
    // A name whose place the image leaves open is an item beside them (WP-1133).
    let beside = [["collision/binding", "denotes_other"], ["proof", "slot"]];
    assert!(
        others.iter().all(|item| beside.iter().any(|one| what(item).starts_with(one))),
        "{text}"
    );
    let _judge = by_compiler();
    listed(&test_root(name), main, files, "", &[])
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
    let (list, text) = found_by_records("wp945-instance", main, &files, 1);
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
    let (list, _) = found_by_records("wp945-using", main, &files, 1);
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
    // digest accepts what the records refuse: see WP-1020.
    let _judge = by_compiler();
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
/// namespace: another one in each of the two readers. What is gone and what is new is one
/// item. Each reader's plan writes its own full name there, and the image has the first in
/// the order of the texts (WP-1145): `::old::vend`, which both readers can parse.
#[test]
fn wp945_a_using_directive_has_no_side() {
    let header = "#include \"dep/far.h\"\nnamespace old { namespace zub {\n\
                  using namespace vend;\ninline int h() { return v; }\n} }\n";
    let files = [
        ("dep/far.h", "#pragma once\nnamespace old { namespace vend { enum E { v = 1 }; } }\n"),
        (
            "dep/near.h",
            "namespace old { namespace zub { namespace vend { enum N { v = 1 }; } } }\n",
        ),
        ("u.h", header),
        ("b.cpp", "#include \"dep/near.h\"\n#include \"u.h\"\nint b() { return old::zub::h(); }\n"),
    ];
    let main = "#include \"u.h\"\nint m() { return old::zub::h(); }\n";
    let (list, _) = found_by_records("wp945-directive", main, &files, 1);
    let kinds: Vec<_> = items(&list).iter().map(|item| get_str(item, "kind").unwrap()).collect();
    assert_eq!(kinds, ["using_directive", "Changed"], "{list:?}");
    let mut all = items(&list).iter().flat_map(|item| rows(item, "entities"));
    let name = Some("old::zub::<using_directive old::zub::vend>");
    let removed = all.find(|e| get_str(e, "name") == name).unwrap();
    assert_eq!(get_str(removed, "kind"), Some("using_directive"));
    assert_eq!(get_str(removed, "side"), Some("unknown"));
    assert_eq!(get_field(removed, "owned"), Some(&Value::Null));
}

/// A part of the namespace that stays is declared after the directive, and nothing is found
/// in it. The records have another directive, the digest has the same program (WP-1045).
#[test]
fn wp945_a_using_directive_before_a_part_that_stays_is_published() {
    let main = "#include \"x.h\"\nusing namespace old;\nusing namespace sub;\n\
                #include \"dep/other.h\"\n";
    let x = "#include \"dep/d.h\"\nnamespace old { namespace sub { int f() { return 4; } } \
             int g() { return 1; } }\n";
    let files = [
        ("x.h", x),
        ("dep/d.h", "namespace old { int dep(); }\n"),
        ("dep/other.h", "namespace old { namespace sub { int keep(); } }\n"),
    ];
    let root = test_root("wp945-later");
    let options = [ONE_PASS, &["--from", "old", "--to", "neu"]].concat();
    let (code, out, _) = run_to_end(&root, "40", main, "", &files, (&options, "c++17"), |_| {});
    assert_eq!(code, 0, "{out}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let written = "\n-using namespace old;\n+using namespace old; using namespace ::neu;\n \
                   using namespace sub;\n";
    assert!(patch.contains(written), "{patch}");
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

/// The seven main files of [`seven`].
const SEVEN: [&str; 7] = ["a1.cpp", "a2.cpp", "a3.cpp", "a4.cpp", "a5.cpp", "a6.cpp", "m.cpp"];

/// The one item of a run in which all seven readers of `header` are refused for one cause, and
/// the text. Both JSON forms name the seven (`spec/landed/migrate/WP-945.md` §3).
fn seven(name: &str, header: &str, files: &[(&str, &str)], more: &[&str]) -> (Value, String) {
    let user = |main: &'static str| {
        let f = main.trim_end_matches(".cpp");
        (main, format!("#include \"t.h\"\nint {f}() {{ return other(); }}\n"))
    };
    let users: Vec<_> = SEVEN[..6].iter().copied().map(user).collect();
    let mut files = [files, &[("t.h", header)]].concat();
    files.extend(users.iter().map(|(name, text)| (*name, &**text)));
    let main = "#include \"t.h\"\nint main() { return other() - 1; }\n";
    let root = test_root(name);
    let (list, text) = listed(&root, main, &files, "", more);
    let of_judgment = fs::read(root.join("rounds/conflicts.judgment-1.json")).unwrap();
    for list in [&list, &json::parse(&of_judgment).unwrap()] {
        let [item] = items(list) else { panic!("{text}") };
        assert_eq!(get_u64(readers(item), "count"), Some(7), "{text}");
        let named = ["all_readers", "first"].map(|key| strings(readers(item), key));
        let named = named.map(|mains| mains.into_iter().map(base).collect::<Vec<_>>());
        assert_eq!(named, [&SEVEN[..], &SEVEN[..5]], "{text}");
    }
    (items(&list)[0].clone(), text)
}

fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap()
}

/// The text names the first five and the witness where the causes are not told apart, and the
/// first three for an item of the digest. Each has the count.
#[test]
fn wp1146_the_json_names_every_reader_of_an_item_and_the_text_the_first() {
    use std::os::unix::fs::PermissionsExt;
    let dep = "#pragma once\nstruct B { };\nconstexpr int hit(const B &) { return 1; }\n\
               namespace neu { template <class T> constexpr int hit(const T &) { return 2; } }\n\
               template <class T> int asks(T t) { return hit(t); }\n";
    let header = "#pragma once\n#include \"dep/x.h\"\nnamespace old { struct E : B { int v; }; }\n\
                  inline int other() { return asks(old::E{}); }\n";
    let (_, text) = seven("wp1146-seven", header, &[("dep/x.h", dep)], &[]);
    let line = text.lines().find(|line| line.trim().starts_with("readers: 7 (")).unwrap();
    assert_eq!(line.matches(".cpp").count(), 3, "{line}");

    let _judge = by_compiler();
    let own = test_root("wp1146-seven-own");
    let wrapper = own.join("clang++");
    let real = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let script = format!(
        "#!/bin/sh\ncase \"$PWD\" in */emitted/image/*) echo 't.h:3: error: a cause' >&2; \
         exit 1;;\nesac\nexec {real} \"$@\"\n"
    );
    fs::write(&wrapper, script).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let header = "#pragma once\nnamespace old { inline int f() { return 1; } }\n\
                  inline int other() { return old::f(); }\n";
    let compiler = format!("--compiler={real}={}", wrapper.display());
    let (item, text) = seven("wp1146-seven-rejected", header, &[], &[&compiler]);
    assert_eq!(what(&item)[..2], ["proof", "compiled/image_rejected"]);
    let mut want: BTreeSet<_> = SEVEN[..5].iter().copied().collect();
    want.insert(base(get_str(readers(&item), "witness").unwrap()));
    let shown = SEVEN.into_iter().filter(|main| text.contains(&format!("/{main}")));
    assert_eq!(shown.collect::<BTreeSet<_>>(), want, "{text}");
    assert!(text.contains("7 reader(s)"), "{text}");
}

/// The compiler rejects the image for two reasons in two files. Its words are not
/// read, so the item says that it can be several causes, and has what the compiler
/// said of each reader that it names.
#[test]
fn wp945_what_the_compiler_rejects_is_one_item_with_a_line_for_each_reader() {
    use std::os::unix::fs::PermissionsExt;
    // digest accepts: see WP-1020.
    let _judge = by_compiler();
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

/// The image is in a directory of the process, which is gone after the run. Neither the
/// evidence nor the line that is printed has it.
#[test]
fn wp945_two_runs_of_a_tree_that_the_compiler_rejects_have_one_list() {
    use std::os::unix::fs::PermissionsExt;
    // digest accepts: see WP-1020.
    let _judge = by_compiler();
    let own = test_root("wp945-retur-own");
    let wrapper = own.join("clang++");
    let real = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let script = format!(
        "#!/bin/sh\ncase \"$PWD\" in */emitted/image/*) exec {real} -Dreturn=retur \"$@\";; esac\n\
         exec {real} \"$@\"\n"
    );
    fs::write(&wrapper, script).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let neu = "#pragma once\nnamespace neu { inline int z() { return 0; } }\n";
    let t =
        "#pragma once\n#include \"dep/neu.h\"\nnamespace old { inline int f() { return 2; } }\n";
    let main = "#include \"t.h\"\nint m() { return old::f(); }\n";
    let files = [("dep/neu.h", neu), ("t.h", t)];
    let compiler = format!("--compiler={real}={}", wrapper.display());
    let root = test_root("wp945-retur");
    let run = || {
        let (list, text) = listed(&root, main, &files, "", &[&compiler]);
        // Nor has a report of the run.
        for file in fs::read_dir(root.join("rounds")).unwrap().map(|file| file.unwrap().path()) {
            let said = fs::read(&file).unwrap_or_default();
            assert!(!String::from_utf8_lossy(&said).contains("/emitted/image/"), "{file:?}");
        }
        fs::remove_dir_all(root.join("store")).unwrap();
        (list, fs::read(root.join("rounds/conflicts.json")).unwrap(), text)
    };
    let (one, two) = (run(), run());
    let [item] = items(&one.0) else { panic!("{}", one.2) };
    assert_eq!(what(item), ["proof", "compiled/image_rejected", "gap", "refused"]);
    let [named] = rows(readers(item), "named") else { panic!("{}", one.2) };
    let main = Path::new(get_str(named, "reader").unwrap());
    let line = get_str(named, "first_error").unwrap();
    let file = main.with_file_name("dep").join("neu.h");
    assert!(line.starts_with(&format!("{}:2:", file.display())), "{line}");
    assert_eq!((one.1, one.2), (two.1, two.2));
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
    listed(&root, main, &files, "", &[]);
    assert!(names.iter().all(|name| rounds.join(name).exists()));
    let options = ["--from", "old", "--to", "neu", "--rounds-dir", rounds.to_str().unwrap()];
    let options = [&options[..], ONE_PASS].concat();
    let parse = (&options[..], "c++17");
    let (code, out) = run_text(&root, "40", main, "no such line\n", &files, parse, |_| {});
    assert_ne!(code, 0, "{out}");
    assert!(names.iter().all(|name| !rounds.join(name).exists()), "{out}");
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

/// The body of the macro is one place, and the two declarations that its uses define
/// again are two causes: each collision has a mover of its own. (The front end records
/// no use of a macro without parentheses.)
#[test]
fn wp945_two_declarations_through_one_macro_are_two_items() {
    let neu = "#pragma once\nnamespace neu { struct T {}; namespace a { struct T {}; } }\n";
    let main = "#include \"dep/neu.h\"\n#define DECL() struct T {};\n\
                namespace old { DECL() }\nnamespace old { namespace a { DECL() } }\nint main() {}\n";
    let root = test_root("wp945-body");
    let (list, text) = listed(&root, main, &[("dep/neu.h", neu)], "", &[]);
    let [t, u] = items(&list) else { panic!("{text}") };
    assert_eq!([at(t), at(u)], [("m.cpp", 2, 23); 2], "{text}");
    assert_eq!([entities(t)[0][0], entities(u)[0][0]], ["old::T", "old::a::T"], "{text}");
    assert_ne!(id(t), id(u), "{text}");
    let declared = |item| place(get_field(item, "declaration").unwrap());
    assert_eq!([declared(t), declared(u)], [("neu.h", 2, 24), ("neu.h", 2, 51)], "{text}");
    assert_eq!([used(t), used(u)], [(1, vec![("m.cpp", 3, 17)]), (1, vec![("m.cpp", 4, 31)])]);
}

/// How often the macro is used that has the error in its body, and the first places.
fn used(item: &Value) -> (u64, Vec<(&str, u64, u64)>) {
    (get_u64(item, "uses").unwrap(), rows(item, "used_at").iter().map(place).collect())
}

/// One call in the body of a macro is one cause, however often the macro is used.
#[test]
fn wp945_a_call_in_the_body_of_a_macro_is_one_item_for_all_uses() {
    let neu = "#pragma once\nnamespace neu { inline int f(int v) { return v; } }\n";
    let nested = "#define OUTER() CALL()\n";
    for (tag, more, macro_name, uses) in [("one", "", "CALL", 5), ("nested", nested, "OUTER", 50)] {
        let t = format!(
            "#pragma once\n#include \"dep/neu.h\"\n\
             namespace old {{ inline int f(char v) {{ return v; }} }}\n\
             #define CALL() old::f(1L)\n{more}"
        );
        let user = |i| format!("int u{i}() {{ return {macro_name}(); }}\n");
        let main: String = (0..uses).map(user).collect();
        let main = format!("#include \"t.h\"\n{main}");
        let files = [("dep/neu.h", neu), ("t.h", &*t)];
        let (list, text) = listed(&test_root(&format!("wp945-uses-{tag}")), &main, &files, "", &[]);
        let [item] = items(&list) else { panic!("{text}") };
        assert_eq!(what(item), ["spelling", "sema_ovl_ambiguous_call", "gap", "not_parsed"]);
        assert_eq!((at(item).0, at(item).1), ("t.h", 4), "{text}");
        let (count, first) = used(item);
        assert_eq!(count, uses, "{text}");
        assert_eq!(first, [2, 3, 4, 5, 6].map(|line| ("m.cpp", line, 19)), "{text}");
        let line = text.lines().find_map(|l| l.trim().strip_prefix("used at ")).unwrap();
        assert!(line.starts_with(&format!("{uses} places: ")), "{text}");
        assert_eq!(line.matches("m.cpp:").count(), 5, "{text}");
        assert!(line.ends_with("m.cpp:6:19"), "{text}");
    }
}

/// Two errors of one kind in one use of a macro are at two places of its body.
#[test]
fn wp945_two_errors_in_the_body_of_a_macro_are_two_items() {
    let neu = "#pragma once\nnamespace neu { inline long f(char) { return 1; } \
               inline long g(char) { return 1; } }\n";
    let t = "#pragma once\n#include \"dep/neu.h\"\n\
             #define CHECK() static_assert(sizeof(old::f((char)1)) == sizeof(int), \"f\"); \
             static_assert(sizeof(old::g((char)1)) == sizeof(int), \"g\")\n\
             namespace old { inline int f(unsigned char) { return 2; } \
             inline int g(unsigned char) { return 2; } }\nCHECK();\n";
    let main = "#include \"t.h\"\nint m() { return 1; }\n";
    let files = [("dep/neu.h", neu), ("t.h", t)];
    let (list, text) = listed(&test_root("wp945-checks"), main, &files, "", &[]);
    let [f, g] = items(&list) else { panic!("{text}") };
    assert_eq!([at(f), at(g)], [("t.h", 3, 31), ("t.h", 3, 91)], "{text}");
    assert_eq!([used(f), used(g)], [(1, vec![("t.h", 5, 1)]), (1, vec![("t.h", 5, 1)])]);
    // The name in the first one has two more letters in the image.
    let image = get_field(get_field(g, "place").unwrap(), "image").map(place);
    assert_eq!(image, Some(("t.h", 3, 93)), "{text}");
    assert!(text.contains("  used at 1 place: "), "{text}");
}

/// One call of a header finds more candidates in one reader than in the other. It is one
/// cause. Two calls through one macro with other candidates each are two.
#[test]
fn wp945_the_candidates_of_a_call_tell_only_the_uses_of_a_macro_apart() {
    let neu = "#pragma once\nnamespace neu { inline int f(int v) { return v; } \
               namespace a { inline int f(int v) { return v; } } }\n";
    let more = "#pragma once\nnamespace neu { inline int f(short v) { return v; } }\n";
    let f = "inline int f(char v) { return v; } inline int h() { return CALL; }";
    let plain = format!("namespace old {{ {} }}\n", f.replace("CALL", "f(1L)"));
    let twice = f.replace("CALL", "CALL()");
    let twice =
        format!("#define CALL() f(1L)\nnamespace old {{ {twice} namespace a {{ {twice} }} }}\n");
    let other = "#include \"dep/e.h\"\n#include \"t.h\"\nint b() { return 1; }\n";
    let main = "#include \"t.h\"\nint a() { return 1; }\n";
    for (tag, t, files, readers_of) in
        [("plain", plain, 4, vec![2]), ("macro", twice, 2, vec![1; 2])]
    {
        let t = format!("#pragma once\n#include \"dep/neu.h\"\n{t}");
        let all = [("dep/neu.h", neu), ("t.h", &*t), ("dep/e.h", more), ("b.cpp", other)];
        let root = test_root(&format!("wp945-candidates-{tag}"));
        let (list, text) = listed(&root, main, &all[..files], "", &[]);
        let kinds = items(&list).iter().map(|item| get_str(item, "kind"));
        assert!(kinds.into_iter().all(|kind| kind == Some("sema_ovl_ambiguous_call")), "{text}");
        let counts: Vec<_> =
            items(&list).iter().map(|item| get_u64(readers(item), "count").unwrap()).collect();
        assert_eq!(counts, readers_of, "{text}");
    }
}

/// The run has a reason of its own for the spelling at this place. It has the key of
/// `g` without a file, and is the cause that the reader's item has.
#[test]
fn wp945_a_reason_of_the_run_with_a_file_local_key_is_no_item_of_its_own() {
    let g = "namespace old { inline namespace v1 { static int g(int) { return 3; } \
             static int g(long) { return 4; } } }\n";
    let t = G_H.split_inclusive('\n').take(3).chain([g]).collect::<String>();
    let main = "#include \"t.h\"\nint a() { char c = 0; return old::g(old::pick(c)); }\n";
    let other = format!("{g}int b() {{ return old::g(1); }}\n");
    let files = [("dep/neu.h", LONG_PICK), ("t.h", &*t), ("n.cpp", &*other)];
    let (list, text) = found_by_records("wp945-local-run", main, &files, 1);
    let kinds: Vec<_> = items(&list).iter().map(|i| (what(i)[1], what(i)[2], at(i))).collect();
    let [pick, g] = [37, 30].map(|column| ("m.cpp", 2, column));
    assert_eq!(kinds, [("denotes_other", "conflict", pick), ("denotes_other", "gap", g)], "{text}");
}

/// A file declares both `g` before the header that defines them, and another reader
/// has that header alone. Two files that the reader reads have a unit of the key then:
/// nothing says which it is, so nothing is said of it but its name.
#[test]
fn wp945_a_file_local_entity_that_two_files_can_have_is_a_gap_without_a_side() {
    let t = format!(
        "{}namespace old {{ static int g(int); static int g(long); }}\n#include \"b.h\"\n",
        G_H.split_inclusive('\n').take(3).collect::<String>()
    );
    let g = G_H.lines().last().unwrap();
    let b = format!("#pragma once\n{g}\n");
    let other = "#include \"b.h\"\nint b() { return old::g(1) + old::g(1L); }\n";
    let main = "#include \"t.h\"\nint a() { char c = 0; return old::g(old::pick(c)); }\n";
    let files = [("dep/neu.h", LONG_PICK), ("t.h", &*t), ("b.h", &*b), ("n.cpp", other)];
    let (list, text) = found_by_records("wp945-local-apart", main, &files, 1);
    let mut all = items(&list).iter().filter(|item| at(item) == ("m.cpp", 2, 30));
    let g = all.next().unwrap_or_else(|| panic!("{text}"));
    assert_eq!(what(g), ["proof", "denotes_other", "gap", "refused"], "{text}");
    let subjects: BTreeSet<_> =
        entities(g).into_iter().filter(|e| e[1] == "subject").map(|e| (e[0], e[2])).collect();
    assert_eq!(subjects, [("old::g(int)", "unknown"), ("neu::g(long)", "unknown")].into());
    for entity in rows(g, "entities").iter().filter(|e| get_str(e, "role") == Some("subject")) {
        assert_eq!(get_field(entity, "owned"), Some(&Value::Null), "{text}");
        assert_eq!(get_field(entity, "local_to"), Some(&Value::Null), "{text}");
    }
    let message = "the name of a file-local entity old::g(int) is bound to a file-local entity \
                   neu::g(long)";
    assert_eq!(get_str(g, "message"), Some(message));
    assert!(text.contains(message) && !has_key(&text), "{text}");
    assert_eq!(get_u64(&list, "conflict"), Some(1), "{text}");
}

/// Whether `text` has a key in it: 64 hexadecimal digits.
fn has_key(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_hexdigit()).any(|word| word.len() >= 64)
}

const G_H: &str = "#pragma once\n#include \"dep/neu.h\"\n\
     namespace old { inline int pick(unsigned char) { return 2; } }\n\
     namespace old { static int g(int) { return 3; } static int g(long) { return 4; } }\n";
const LONG_PICK: &str = "#pragma once\nnamespace neu { inline long pick(char) { return 1; } }\n";

/// Both `g` are local to their file and move. Another file with the same two names is
/// not read by the reader, so it changes nothing.
#[test]
fn wp945_a_name_between_two_file_local_movers_is_a_gap() {
    let main = "#include \"t.h\"\nint a() { char c = 0; return old::g(old::pick(c)); }\n";
    let other = "namespace old { static int g(int) { return 5; } static int g(long) { return 6; } }\n\
                 int b() { return old::g(1); }\n";
    let files = [("dep/neu.h", LONG_PICK), ("t.h", G_H), ("n.cpp", other)];
    for (tag, count) in [("alone", 2), ("twice", 3)] {
        let name = format!("wp945-local-{tag}");
        let (list, text) = found_by_records(&name, main, &files[..count], 1);
        let of = |label| {
            let mut all = items(&list).iter().filter(move |i| get_str(i, "label") == Some(label));
            let first = all.next().unwrap_or_else(|| panic!("no {label}: {text}"));
            assert!(all.next().is_none(), "{text}");
            first
        };
        assert_eq!(items(&list).len(), 2, "{text}");
        let (pick, g) = (of("conflict"), of("gap"));
        assert_eq!((at(pick), at(g)), (("m.cpp", 2, 37), ("m.cpp", 2, 30)), "{text}");
        assert_eq!(what(g), ["proof", "denotes_other", "gap", "refused"]);
        let subjects = |item| {
            let all = entities(item).into_iter().filter(|e| e[1] == "subject");
            all.map(|e| (e[0], e[2])).collect::<BTreeSet<_>>()
        };
        assert_eq!(subjects(g), [("old::g(int)", "moves"), ("old::g(long)", "moves")].into());
        for entity in rows(g, "entities").iter().filter(|e| get_str(e, "role") == Some("subject")) {
            assert!(get_str(entity, "local_to").unwrap().ends_with("/t.h"), "{text}");
        }
        let messages = items(&list).iter().map(|i| get_str(i, "message").unwrap());
        assert!(!messages.chain([&*text]).any(has_key), "{text}");
    }
}

/// WP-1045: a place has only what the readers of its own file find there. `z.h` comes after
/// `a.h` and is as long, so its name is as far from the start. `z.cpp` never reads `a.h`.
#[test]
fn wp1045_a_place_is_refused_by_the_readers_of_its_file_alone() {
    let both = "#pragma once\nnamespace neu {\ninline int pick(char) { return 1; }\n\
        inline int qick(char) { return 1; }\n}\n";
    let header = |name: &str, of: &str| {
        format!(
            "#pragma once\n#include \"dep/neu.h\"\n\
             namespace old {{ inline int {name}(unsigned char) {{ return 2; }} }}\n\
             inline int {of}_use() {{ char c = 0; return old::{name}(c) - 2; }}\n"
        )
    };
    let (a, z) = (header("pick", "a"), header("qick", "z"));
    let files = [
        ("dep/neu.h", both),
        ("a.h", &*a),
        ("z.h", &*z),
        ("a.cpp", "#include \"a.h\"\nint a() { return a_use(); }\n"),
        ("z.cpp", "#include \"z.h\"\nint z() { return z_use(); }\n"),
    ];
    let main = "int a();\nint z();\nint main() { return a() + z(); }\n";
    let root = test_root("wp1045-own-file");
    let (list, _) = judged(&root, main, &files, ("c++17", "1"));
    for (header, reader) in [("a.h", "a.cpp"), ("z.h", "z.cpp")] {
        let of: Vec<_> = items(&list).iter().filter(|item| at(item).0 == header).collect();
        assert!(!of.is_empty(), "{header}: {list:?}");
        let tried: Vec<_> = of.iter().flat_map(|item| rows(item, "tried")).collect();
        assert!(!tried.is_empty(), "{header}: {of:?}");
        for entry in tried {
            let of = readers(entry);
            assert_eq!(get_u64(of, "count"), Some(1), "{header}: {entry:?}");
            let first = strings(of, "first")[0].rsplit('/').next();
            assert_eq!(first, Some(reader), "{header}: {entry:?}");
        }
    }
}
