//! WP-950, `spec/landed/migrate/WP-950.md`: a redefinition is a conflict by equal
//! keys, and a run that stops on one plans again to list what it hides.
use super::conflict_list::{STANDARDS, at, entities, id, is_reason_after, items, strings};
use super::one_pass::ONE_PASS;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::*;
use std::collections::BTreeSet;

/// The exit code, the summary, the list and the output of a run.
pub(super) fn run(
    root: &Path,
    main: &str,
    files: &[(&str, &str)],
    standard: &str,
    more: &[&str],
) -> (i32, Value, Option<Value>, String) {
    run_with(root, "", main, files, standard, more)
}

/// The same with a policy.
pub(super) fn run_with(
    root: &Path,
    policy: &str,
    main: &str,
    files: &[(&str, &str)],
    standard: &str,
    more: &[&str],
) -> (i32, Value, Option<Value>, String) {
    let rounds = root.join("rounds");
    let own = ["--from", "old", "--to", "neu", "--rounds-dir", rounds.to_str().unwrap()];
    let mut options = [ONE_PASS, &own, more].concat();
    if !more.contains(&"-j") {
        options.extend(["-j", "1"]);
    }
    let (code, _, summary) =
        run_to_end(root, "40", main, policy, files, (&options, standard), |_| {});
    let list = fs::read(rounds.join("conflicts.json")).ok();
    let list = list.map(|bytes| json::parse(&bytes).unwrap());
    // Nothing is written of any image, and the tree is as it was.
    if code != 0 {
        for file in ["final.patch", "vfs.json"] {
            assert!(!root.join(file).exists(), "{file}");
        }
    }
    for (name, text) in files.iter().chain([&("m.cpp", main)]) {
        assert_eq!(fs::read_to_string(root.join("src").join(name)).unwrap(), *text);
    }
    (code, summary, list, fs::read_to_string(root.join("stdout")).unwrap())
}

/// The same for a run that ends with a list.
pub(super) fn listed(
    root: &Path,
    main: &str,
    files: &[(&str, &str)],
    standard: &str,
    more: &[&str],
) -> (Value, String) {
    let (code, summary, list, out) = run(root, main, files, standard, more);
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{out}");
    let list = list.unwrap_or_else(|| panic!("{out}"));
    // What stays only to look past a collision moves in the plan that was proposed.
    let census = get_field(&summary, "stayer_census").unwrap();
    assert_eq!(get_u64(census, "unexplained"), Some(0), "{census:?}");
    let causes = get_field(census, "pinned_by_class").unwrap();
    assert_eq!(get_u64(causes, "look_past"), None, "{census:?}");
    assert_eq!(get_u64(&list, "declared_stays"), Some(0));
    let count = items(&list).len();
    assert!(out.ends_with(&format!(
        "{count} cause(s) in {}\n",
        root.join("rounds/conflicts.json").display()
    )));
    let of = |label| items(&list).iter().filter(|i| get_str(i, "label") == Some(label)).count();
    let said = ["conflict", "gap"].map(|label| get_u64(&list, label));
    assert_eq!(said, ["conflict", "gap"].map(|label| Some(of(label) as u64)));
    (list, out)
}

/// The plans after the first, and what stayed in them.
pub(super) fn past(list: &Value) -> (u64, Vec<&str>) {
    let header = get_field(list, "look_past").unwrap();
    (get_u64(header, "plans").unwrap(), strings(header, "stays"))
}

/// Class, kind and state.
pub(super) fn of(item: &Value) -> [&str; 3] {
    ["class", "kind", "state"].map(|key| get_str(item, key).unwrap())
}

pub(super) fn seen_past(item: &Value) -> Vec<&str> {
    get_field(item, "seen_past").map_or_else(Vec::new, |_| strings(item, "seen_past"))
}

fn owned(item: &Value) -> Vec<Value> {
    rows(item, "entities").iter().map(|e| get_field(e, "owned").unwrap().clone()).collect()
}

pub(super) const CLASS: &str = "collision/declaration";
pub(super) const REDEFINED: [&str; 3] = [CLASS, "sema_redefinition", "looked_past"];

#[test]
fn wp950_two_classes_of_one_reader_are_two_collisions() {
    let taken = "#pragma once\nnamespace neu { struct T { int v; }; struct U { int v; }; }\n";
    let main = "#include \"dep/neu.h\"\nnamespace old { struct T {}; struct U {}; }\n\
                int main() { old::T t; old::U u; (void)t; (void)u; }\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp950-two-{standard}"));
        let (list, _) = listed(&root, main, &[("dep/neu.h", taken)], standard, &[]);
        let [t, u] = items(&list) else { panic!("{list:?}") };
        for (item, name, column) in [(t, "T", 24), (u, "U", 37)] {
            assert_eq!((of(item), get_str(item, "label")), (REDEFINED, Some("conflict")));
            assert_eq!(at(item), ("m.cpp", 2, column));
            let (mover, met) = (format!("old::{name}"), format!("neu::{name}"));
            assert_eq!(
                entities(item),
                [[&*mover, "subject", "moves"], [&*met, "other", "read_only"]]
            );
            assert_eq!(owned(item), [Value::Bool(true), Value::Null]);
            let kinds: Vec<_> =
                rows(item, "entities").iter().map(|e| get_str(e, "kind").unwrap()).collect();
            assert_eq!(kinds, ["class", "class"]);
            assert!(seen_past(item).is_empty());
        }
        assert_eq!(past(&list), (1, vec!["old::T", "old::U"]));
    }
}

const HIDES: &str = "#pragma once\nnamespace neu { struct T { int v; }; \
                     inline int pick(char) { return 1; } }\n";
const HIDDEN: &str = "#include \"dep/neu.h\"\nnamespace old { struct T {}; }\n\
                      namespace old { inline int pick(unsigned char) { return 2; } }\n\
                      int main() { old::T t; (void)t; char c = 0; return old::pick(c) - 2; }\n";

#[test]
fn wp950_a_cause_behind_a_collision_is_seen_past_it() {
    for standard in STANDARDS {
        let mut ids = Vec::new();
        let root = test_root(&format!("wp950-behind-{standard}"));
        for more in [["-j", "1"], ["-j", "4"]] {
            if root.join("store").exists() {
                fs::remove_dir_all(root.join("store")).unwrap();
            }
            let (list, _) = listed(&root, HIDDEN, &[("dep/neu.h", HIDES)], standard, &more);
            let [t, pick, beside] = items(&list) else { panic!("{list:?}") };
            is_reason_after(beside, pick);
            assert_eq!(seen_past(beside), [id(t)]);
            assert_eq!(of(t), REDEFINED);
            assert_eq!(of(pick), ["collision/binding", "denotes_other", "open"]);
            assert_eq!((seen_past(t), seen_past(pick)), (vec![], vec![id(t)]));
            assert_eq!(past(&list), (1, vec!["old::T"]));
            ids.push([t, pick].map(|item| id(item).to_owned()));
        }
        assert_eq!(ids[0], ids[1], "one worker and four");
        // On the store of the run before: what stayed there stays in no other run.
        let off = ["--look-past", "0"];
        let (list, _) = listed(&root, HIDDEN, &[("dep/neu.h", HIDES)], standard, &off);
        let [t] = items(&list) else { panic!("{list:?}") };
        assert_eq!((of(t), id(t)), ([CLASS, "sema_redefinition", "open"], &*ids[0][0]));
        assert_eq!(past(&list), (0, vec![]));
    }
}

#[test]
fn wp950_one_function_defined_in_both_is_a_collision() {
    let taken = "#pragma once\nnamespace neu { inline bool isA(char c) { return c == 'a'; } }\n";
    let main = "#include \"dep/neu.h\"\n\
                namespace old { inline bool isA(char c) { return c == 'A'; } }\n\
                int main() { return old::isA('b'); }\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp950-function-{standard}"));
        let (list, _) = listed(&root, main, &[("dep/neu.h", taken)], standard, &[]);
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!(of(item), REDEFINED);
        let named = entities(item);
        assert_eq!([named[0][1], named[1][1]], ["subject", "other"], "{named:?}");
        assert!(named[0][0].starts_with("old::isA"), "{named:?}");
        assert!(named[1][0].starts_with("neu::isA"), "{named:?}");
    }
}

/// Two declarations are named, and their keys differ.
#[test]
fn wp950_a_failed_call_with_candidates_is_no_collision() {
    let taken = "#pragma once\nnamespace neu { struct P {}; inline int pick(P) { return 1; } }\n";
    let main = "#include \"dep/neu.h\"\nnamespace old { struct A { operator neu::P() const \
                { return {}; } operator int() const { return 0; } };\n\
                inline int pick(int) { return 2; }\n\
                inline int use() { return pick(A{}); } }\n\
                int main() { return old::use() - 2; }\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp950-call-{standard}"));
        let (list, _) = listed(&root, main, &[("dep/neu.h", taken)], standard, &[]);
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!(of(item), ["spelling", "sema_ovl_ambiguous_call", "open"]);
        assert_eq!(get_str(item, "label"), Some("gap"));
        assert_eq!(past(&list), (0, vec![]));
    }
}

const TAKEN: &str = "#pragma once\nnamespace neu { struct T { int v; }; }\n";
const TWO: &str = "#include \"dep/neu.h\"\nnamespace old { struct T {}; struct V { int v; }; }\n\
                   int main() { old::T t; old::V v{0}; (void)t; return v.v; }\n";
const ONE: &str = "#include \"dep/neu.h\"\nnamespace old { struct T {}; }\n\
                   int main() { old::T t; (void)t; }\n";

/// The summary and the output of a run, but for what `--look-past` adds: the items
/// behind a collision and their number, the marks of what was looked past. What is
/// measured differs from run to run.
fn proposed(root: &Path, main: &str, taken: &str, standard: &str, more: &[&str]) -> [String; 2] {
    if root.join("store").exists() {
        fs::remove_dir_all(root.join("store")).unwrap();
    }
    let files = [("dep/neu.h", taken)];
    let (_, summary, _, out) = run(root, main, &files, standard, more);
    let lines = out.lines().filter(|line| !line.contains(" cause(s) in "));
    let list = |line: &&str| !["conflict ", "gap ", "  "].iter().any(|s| line.starts_with(s));
    let lines: Vec<_> = lines.filter(list).collect();
    [format!("{:#?}", unmeasured(&summary)), lines.join("\n")]
}

fn unmeasured(of: &Value) -> Value {
    match of {
        Value::Object(fields) => {
            let left_out = ["look_past", "conflicts", "emitted_time", "verify_cpu_ns", "wall_ns"];
            let measured = |key: &str| left_out.contains(&key) || key.starts_with("peak_rss");
            let kept = fields.iter().filter(|(key, _)| !measured(key));
            Value::Object(kept.map(|(k, v)| (k.clone(), unmeasured(v))).collect())
        }
        Value::Array(all) => Value::Array(all.iter().map(unmeasured).collect()),
        other => other.clone(),
    }
}

/// The report is that of the plan that was proposed, whatever the others say.
#[test]
fn wp950_the_report_is_that_of_the_first_plan() {
    let programs = [
        ("two", TAKEN, TWO),
        ("one", TAKEN, ONE),
        ("hidden", HIDES, HIDDEN),
        ("chain", CHAIN[0], CHAIN[1]),
    ];
    for standard in STANDARDS {
        for (tag, taken, main) in programs {
            let root = test_root(&format!("wp950-report-{tag}-{standard}"));
            let [with, without] = [&[][..], &["--look-past", "0"]]
                .map(|more| proposed(&root, main, taken, standard, more));
            assert_eq!(with[1], without[1], "{tag}");
            let differs = with[0].lines().zip(without[0].lines()).find(|(a, b)| a != b);
            assert_eq!(differs, None, "{tag}");
            assert_eq!(with[0].lines().count(), without[0].lines().count(), "{tag}");
        }
    }
}

/// With `T` in its place every reader accepts the image, and still nothing is
/// published.
#[test]
fn wp950_an_accepted_plan_that_looks_past_is_not_published() {
    for standard in STANDARDS {
        // In the second program nothing is left to move.
        for (tag, main) in [("two", TWO), ("one", ONE)] {
            let root = test_root(&format!("wp950-accepted-{tag}-{standard}"));
            let (list, out) = listed(&root, main, &[("dep/neu.h", TAKEN)], standard, &[]);
            let [t] = items(&list) else { panic!("{list:?}") };
            assert_eq!((of(t), past(&list)), (REDEFINED, (1, vec!["old::T"])), "{tag}");
            // The report is that of the plan that was proposed.
            assert!(out.contains("0 decided_by_compiler_differing_rows, 1 not_decided"), "{out}");
            assert!(out.contains("\njudged control: rejected, "), "{out}");
        }
    }
}

/// Each collision is there only when the one before it is out of the way: a
/// refused definition leaves the type that the next one is declared with.
const CHAIN: [&str; 2] = [
    "#pragma once\nnamespace neu { struct T { long v; }; inline char f(int) { return 1; }\n\
     inline int g(int) { return 1; } }\n",
    "#include \"dep/neu.h\"\nnamespace old { struct T { int v; };\n\
     inline int f(decltype(T::v)) { return 2; }\n\
     inline int g(decltype(f(0))) { return 3; } }\nint main() { return old::g(1) - 3; }\n",
];

#[test]
fn wp950_no_more_plans_are_made_than_asked_for() {
    let [taken, main] = CHAIN;
    for standard in STANDARDS {
        for (most, plans) in [("0", 0), ("1", 1), ("2", 2), ("3", 3)] {
            let root = test_root(&format!("wp950-chain-{most}-{standard}"));
            let more = ["--look-past", most];
            let (list, _) = listed(&root, main, &[("dep/neu.h", taken)], standard, &more);
            let found: Vec<_> = items(&list).iter().filter(|i| of(i)[0] == CLASS).collect();
            assert_eq!(past(&list).0, plans, "{list:?}");
            assert_eq!(found.len() as u64, (plans + 1).min(3), "{list:?}");
            for (n, item) in found.iter().enumerate() {
                let state = if (n as u64) < plans { "looked_past" } else { "open" };
                assert_eq!(of(item)[2], state, "{list:?}");
                let before: BTreeSet<_> = found[..n].iter().map(|i| id(i)).collect();
                assert_eq!(seen_past(item).into_iter().collect::<BTreeSet<_>>(), before);
            }
        }
    }
}

#[test]
fn wp950_an_owned_destination_is_named_with_its_side() {
    let files = [("n.h", "#pragma once\nnamespace neu { struct T { int v; }; }\n")];
    let main = "#include \"n.h\"\nnamespace old { struct T {}; }\n\
                int main() { old::T t; neu::T n{0}; (void)t; return n.v; }\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp950-owned-{standard}"));
        let (list, _) = listed(&root, main, &files, standard, &[]);
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!(of(item), REDEFINED);
        assert_eq!(
            entities(item),
            [["old::T", "subject", "moves"], ["neu::T", "other", "destination"]]
        );
        assert_eq!(owned(item), [Value::Bool(true), Value::Bool(true)]);
    }
}

/// One name and two keys. C++ lets a function and a class be declared together,
/// and refuses an alias beside a class.
#[test]
fn wp950_entities_of_two_kinds_have_two_keys() {
    let taken = "#pragma once\nnamespace neu { struct T { int v; }; }\n";
    let function = "#include \"dep/neu.h\"\nnamespace old { inline int T(char) { return 0; } }\n\
                    int main() { return old::T('a'); }\n";
    let alias = "#include \"dep/neu.h\"\nnamespace old { using T = int; }\n\
                 int main() { old::T t = 0; return t; }\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp950-kinds-function-{standard}"));
        let (code, _, list, out) = run(&root, function, &[("dep/neu.h", taken)], standard, &[]);
        assert_eq!((code, list), (0, None), "{out}");
        let root = test_root(&format!("wp950-kinds-alias-{standard}"));
        let (list, _) = listed(&root, alias, &[("dep/neu.h", taken)], standard, &[]);
        // The other two items are what the refused alias leads to.
        let first = &items(&list)[0];
        assert_eq!(of(first), ["spelling", "sema_redefinition_different_typedef", "open"]);
        assert!(items(&list).iter().all(|item| of(item)[0] == "spelling"), "{list:?}");
        assert_eq!(past(&list), (0, vec![]));
    }
}

/// The plans share `--judge-rounds`.
#[test]
fn wp950_no_plan_is_made_that_no_judgment_is_left_for() {
    let root = test_root("wp950-budget");
    let rounds = root.join("rounds");
    let own = ["--from", "old", "--to", "neu", "--rounds-dir", rounds.to_str().unwrap()];
    let options = [ONE_PASS, &own].concat();
    let files = [("dep/neu.h", HIDES)];
    let (code, out, _) = run_to_end(&root, "1", HIDDEN, "", &files, (&options, "c++17"), |_| {});
    let list = json::parse(&fs::read(rounds.join("conflicts.json")).unwrap()).unwrap();
    assert_eq!((code, past(&list)), (1, (0, vec![])), "{out}");
    assert_eq!(items(&list).len(), 1, "{list:?}");
}

#[test]
fn wp950_a_collision_is_seen_through_an_expansion() {
    // One macro has the name as its argument, and the other one in its body.
    let def = "#pragma once\n#define DEF struct T { int v; };\n";
    let taken = "#pragma once\nnamespace neu { DEF }\n";
    let body = "#include \"def.h\"\n#include \"dep/neu.h\"\nnamespace old { DEF }\nint main() { old::T t{0}; return t.v; }\n";
    let argument = "#include \"def.h\"\n#include \"dep/neu.h\"\n#define DECL(N) struct N {};\n\
                    namespace old { DECL(T) }\nint main() { old::T t; (void)t; }\n";
    for standard in STANDARDS {
        for (tag, main) in [("body", body), ("argument", argument)] {
            let root = test_root(&format!("wp950-macro-{tag}-{standard}"));
            let (list, _) =
                listed(&root, main, &[("dep/neu.h", taken), ("def.h", def)], standard, &[]);
            let [item] = items(&list) else { panic!("{tag}: {list:?}") };
            assert_eq!(of(item), REDEFINED, "{tag}");
            let named = entities(item);
            assert_eq!(named[..2].iter().map(|e| e[0]).collect::<Vec<_>>(), ["old::T", "neu::T"]);
        }
    }
}

/// No reader sees both, so each of them parses.
#[test]
fn wp950_two_declarations_that_no_reader_sees_together_collide() {
    let a = "namespace old { struct T { int v; }; }\nint a() { return old::T{1}.v; }\n";
    let main = "#include \"dep/neu.h\"\nint main() { return neu::T{0}.v; }\n";
    let taken = "#pragma once\nnamespace neu { struct T { int v; }; }\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp950-apart-{standard}"));
        let files = [("dep/neu.h", taken), ("a.cpp", a)];
        let (list, _) = listed(&root, main, &files, standard, &[]);
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!(of(item), [CLASS, "ownership_merge", "looked_past"]);
        assert_eq!(
            entities(item),
            [["old::T", "subject", "moves"], ["neu::T", "other", "read_only"]]
        );
        assert_eq!(past(&list), (1, vec!["old::T"]));
    }
}

/// The two readers include the two headers in another order, so the front end
/// refuses another one of the two in each.
#[test]
fn wp950_a_collision_is_one_item_from_both_sides() {
    let taken = "#pragma once\nnamespace neu { struct T { int v; }; }\n";
    let t = "#pragma once\nnamespace old { struct T {}; }\n";
    let main = "#include \"t.h\"\n#include \"dep/neu.h\"\nint main() {}\n";
    let a = "#include \"dep/neu.h\"\n#include \"t.h\"\n";
    let files = [("dep/neu.h", taken), ("t.h", t), ("a.cpp", a)];
    let root = test_root("wp950-sides");
    let (list, _) = listed(&root, main, &files, "c++17", &[]);
    let [item] = items(&list) else { panic!("{list:?}") };
    assert_eq!((of(item), at(item)), (REDEFINED, ("t.h", 2, 24)));
    assert_eq!(get_u64(get_field(item, "readers").unwrap(), "count"), Some(2));
}

/// With `--placement-assumptions` the counts of the summary are those of the plan
/// that was proposed.
#[test]
fn wp950_the_assumption_counts_are_those_of_the_first_plan() {
    let taken = "#pragma once\nnamespace neu { struct V { int v; }; }\n";
    let main = "#include \"dep/neu.h\"\ninline int plain_func() { return 1; }\n\
                #ifndef WP217_ALIAS\n#define WP217_ALIAS plain_func\n#endif\n\
                inline int use_alias() { return WP217_ALIAS(); }\n\
                #ifdef WP217_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n\
                #define WRAP }\nWRAP\n#endif\n\
                namespace old {\nstruct V { int v; };\nint move() { return 1; }\n}\n\
                int main() { return old::move() + use_alias() - 2; }\n";
    let counted = |most: &str| {
        let root = test_root(&format!("wp950-assumptions-{most}"));
        let more = ["--placement-assumptions", "--look-past", most];
        let (_, summary, _, _) = run(&root, main, &[("dep/neu.h", taken)], "c++17", &more);
        format!("{:?}", get_field(&summary, "assumptions").unwrap())
    };
    assert_eq!(counted("2"), counted("0"));
}

#[test]
fn wp950_look_past_is_an_option_of_the_judged_run() {
    let said = |more: &[&str]| {
        let root = test_root("wp950-usage");
        let mut args = os(&["migrate", "run", "--db", "none", "--from", "a", "--to", "b"]);
        args.extend(os(&["--owned"]));
        args.push(root.as_os_str().to_owned());
        args.extend(os(more));
        let (code, _, err) = run_slip_env(&args, Some("1"));
        (code, err)
    };
    let (code, err) = said(&["--site-ladders", "--look-past", "1"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("`--look-past` requires `--judged-control`"), "{err}");
    let (code, err) = said(&["--judged-control", "--back-out", "--look-past", "1"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("`--look-past` is not for `--back-out`"), "{err}");
}
