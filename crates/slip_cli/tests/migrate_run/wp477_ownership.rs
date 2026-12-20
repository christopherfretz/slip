//! Cross-observer conflicts can exist even when each command parses and
//! no individual reader rejects the proposed image.
use super::*;

const HOOK: &str = "namespace legacy { int hook(int x){return x;} }\n";
const SPARE: &str = "namespace legacy { int spare(){return 0;} }\n";
const DEP: &str = "namespace acme { int hook(int); }\n";
const INCLUDE: &str = "#include \"dep/d.h\"\n";

fn rows<'a>(object: &'a Value, name: &str) -> &'a [Value] {
    object.get(name).and_then(Value::as_array).unwrap()
}

/// Use the default publication path and exactly two commands. Only B
/// includes the dependency. A always has an unrelated movable definition.
fn run(tag: &str, a: &str, b: &str, dependency: &str, header: Option<&str>) -> (String, Value) {
    let root = test_root(&format!("wp477-{tag}"));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    fs::write(src.join("m.cpp"), format!("{a}{SPARE}")).unwrap();
    fs::write(src.join("b.cpp"), b).unwrap();
    fs::write(dep.join("d.h"), dependency).unwrap();
    if let Some(text) = header {
        fs::write(src.join("hook.h"), text).unwrap();
    }
    let commands = ["m.cpp", "b.cpp"];
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &commands);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    let patch = root.join("patch");
    let vfs = root.join("vfs");
    let summary = root.join("summary");
    for (flag, path) in [
        ("--db", &db),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &root.join("store")),
        ("--summary", &summary),
        ("--relative-to", &src),
        ("--vfs", &vfs),
        ("--patch", &patch),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = json::parse(&fs::read(summary).unwrap()).unwrap();
    let patch = fs::read_to_string(patch).unwrap();
    assert_eq!(rows(&summary, "units").len(), 2);
    if get_str(&summary, "overlay").is_some() {
        wp343_compile_image(tag, &src, &vfs, &commands, &patch);
    }
    (patch, summary)
}

fn published(patch: &str, summary: &Value, movers: usize, stayers: usize) {
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(get_str(summary, "overlay").is_some());
    assert!(patch.contains("+namespace acme { int spare()"), "{patch}");
    let sides = summary.get("sides").unwrap();
    assert_eq!(rows(sides, "movers").len(), movers, "{patch}");
    assert_eq!(rows(sides, "stayers").len(), stayers, "{patch}");
    let gate = rounds_of(summary).last().unwrap().get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty());
    assert!(rows(gate, "no_pre_image").is_empty());
    assert_eq!(get_u64(gate, "unverified"), Some(0), "{gate:?}");
}

fn merge(summary: &Value) {
    let rounds = rounds_of(summary);
    assert!(rounds.len() >= 2, "the proposed merge must be rejudged");
    let first = rounds[0].get("publication").unwrap();
    assert!(rows(first, "rejected").is_empty(), "the fold supplies this refutation");
    assert_eq!(get_u64(first, "pins_added"), Some(1));
    assert!(rows(summary, "frozen_observers").is_empty());
    let classes = summary.get("stayer_census").unwrap().get("pinned_by_class").unwrap();
    assert_eq!(get_u64(classes, "ownership_merge"), Some(1));
    let [issue] = rows(summary, "refutations") else { panic!("{summary:?}") };
    assert_eq!(get_str(issue, "cause"), Some("ownership_merge"));
    assert_eq!(get_u64(issue, "round"), Some(1));
    let made_key = issue.get("made_key").unwrap();
    assert_ne!(issue.get("key"), Some(made_key));
    assert_eq!(issue.get("entity"), Some(made_key));
    assert_eq!(issue.get("pin"), Some(made_key));
    assert!(rows(summary.get("sides").unwrap(), "stayers").contains(made_key));
    for (side, suffix) in [("made", "/m.cpp"), ("fixed", "/dep/d.h")] {
        let place = issue.get(side).unwrap();
        assert!(get_str(place, "file").unwrap().ends_with(suffix));
        assert_eq!(get_u64(place, "line"), Some(1));
        assert!(get_u64(place, "column").unwrap() > 0);
    }
}

#[test]
fn wp477_merge_refutes_the_definition_with_and_without_a_dependency_call() {
    for (tag, call) in [("merge", ""), ("merge-call", "int read(){return acme::hook(1);}\n")] {
        let (patch, summary) = run(tag, HOOK, &format!("{INCLUDE}{call}"), DEP, None);
        published(&patch, &summary, 1, 1);
        assert!(!patch.contains("+namespace acme { int hook"));
        merge(&summary);
        let issue = &rows(&summary, "refutations")[0];
        assert_eq!(get_u64(issue.get("fixed").unwrap(), "column"), Some(22));
    }
}

#[test]
fn wp477_template_merge_holds_the_template_only() {
    let a = "namespace legacy { template<class T> T id(T x){return x;} }\n";
    let dependency = "namespace acme { template<class T> T id(T); }\n";
    let (patch, summary) = run("template", a, INCLUDE, dependency, None);
    published(&patch, &summary, 1, 1);
    assert!(!patch.contains("+namespace acme { template"));
    merge(&summary);
}

#[test]
fn wp477_dependency_declaration_prevents_a_split() {
    let (patch, summary) =
        run("split", HOOK, INCLUDE, "namespace legacy { int hook(int); }\n", None);
    published(&patch, &summary, 1, 1);
    assert!(!patch.contains("+namespace acme { int hook"));
    // S1 already sees both declarations of one entity before any write.
    let seeds = rounds_of(&summary)[0].get("stay_seeds_by_rule").unwrap();
    assert_eq!(get_u64(seeds, "S1"), Some(1));
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
}

#[test]
fn wp477_distinct_overloads_move_unless_the_call_changes_target() {
    let dependency = "namespace acme { int hook(long); }\n";
    let header = "namespace legacy { inline int hook(int x){return x;} }\n";
    let include = "#include \"hook.h\"\n";
    for (tag, argument) in [("long", "1L"), ("int", "1")] {
        let b = format!("{INCLUDE}{include}int read(){{return acme::hook({argument});}}\n");
        let (patch, summary) = run(tag, include, &b, dependency, Some(header));
        let first = rounds_of(&summary)[0].get("publication").unwrap();
        if argument == "1L" {
            published(&patch, &summary, 2, 0);
            assert!(patch.contains("+namespace acme { inline int hook"));
            assert!(rows(first, "rejected").is_empty());
        } else {
            published(&patch, &summary, 1, 1);
            assert!(!patch.contains("+namespace acme { inline int hook"));
            let [reader] = rows(first, "rejected") else { panic!("{first:?}") };
            assert!(get_str(reader, "main").unwrap().ends_with("/b.cpp"));
        }
        assert!(rows(&summary, "refutations").iter().all(|issue| {
            get_str(issue, "cause").is_some_and(|cause| !cause.starts_with("ownership_"))
        }));
    }
}

#[test]
fn wp477_one_pin_holds_a_shared_declaration_but_releases_its_neighbour() {
    let source = "namespace legacy { int hook=1, sibling=2; }\n";
    let (patch, summary) =
        run("closure", source, INCLUDE, "namespace acme { extern int hook; }\n", None);
    published(&patch, &summary, 1, 2);
    assert!(!patch.contains("+namespace acme { int hook"));
    merge(&summary);
}

#[test]
fn wp477_pinning_a_definition_does_not_hold_the_whole_opening() {
    let a = "namespace legacy { int hook(int x){return x;} int beside(){return 1;} }\n";
    let (patch, summary) = run("opening", a, INCLUDE, DEP, None);
    published(&patch, &summary, 2, 1);
    merge(&summary);
    let words = patch.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("namespace legacy { int hook(int x)"));
    assert!(words.contains("namespace acme { int beside()"));
}

#[test]
fn wp477_unattributed_ownership_publishes_nothing() {
    // The skipped dependency opener leaves pending evidence with no made
    // declaration to charge. Both commands still parse.
    let dep = "#ifdef Y_H
#define DEP_SKIP_Y 1
#endif
#ifndef DEP_SKIP_Y
#include \"missing.h\"
namespace depns { int off(); }
#endif
namespace depns { void consume(int); }
";
    let b = "#define Y_H 1\n#include \"dep/d.h\"\nint user2(){return 2;}\n";
    let (patch, summary) = run("pending", "", b, dep, None);
    assert_eq!(get_str(&summary, "stop_reason"), Some("unattributed_ownership"));
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
    assert!(patch.is_empty());
    let [issue] = rows(&summary, "refutations") else { panic!("{summary:?}") };
    assert_eq!(get_str(issue, "cause"), Some("ownership_pending"));
    assert_eq!(issue.get("entity"), Some(&Value::Null));
    assert_eq!(issue.get("pin"), Some(&Value::Null));
    assert_eq!(issue.get("observer"), unit(&summary, "/b.cpp").get("observer"));
}
