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

/// A always has an unrelated movable definition. B includes the dependency.
fn run(tag: &str, a: &str, b: &str, dependency: &str, header: Option<&str>) -> (String, Value) {
    run_with(&[], tag, a, b, dependency, (header, None))
}

/// [`run`] counting with builds that the database does not show: the closed
/// world carries no row for a skipped group that an owned macro decides.
fn run_open(
    tag: &str,
    a: &str,
    b: &str,
    dependency: &str,
    header: Option<&str>,
) -> (String, Value) {
    run_with(&["--open-world"], tag, a, b, dependency, (header, None))
}

/// The extra command `reader` can enter a dependency arm that B skips.
fn run_with(
    options: &[&str],
    tag: &str,
    a: &str,
    b: &str,
    dependency: &str,
    (header, reader): (Option<&str>, Option<&str>),
) -> (String, Value) {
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
    fs::write(dep.join("nested.h"), "// dependency\n").unwrap();
    let mut commands = vec!["m.cpp", "b.cpp"];
    if let Some(text) = reader {
        fs::write(src.join("c.cpp"), text).unwrap();
        commands.push("c.cpp");
    }
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &commands);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    args.extend(os(options));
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
    assert_eq!(rows(&summary, "units").len(), commands.len());
    if get_str(&summary, "overlay").is_some() {
        wp343_compile_image(tag, &src, &vfs, &commands, &patch);
    }
    (patch, summary)
}

fn published(patch: &str, summary: &Value, movers: usize, stayers: usize) {
    published_with_unverified(patch, summary, movers, stayers, 0);
}

fn published_with_unverified(
    patch: &str,
    summary: &Value,
    movers: usize,
    stayers: usize,
    unverified: u64,
) {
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
    assert_eq!(get_u64(gate, "unverified"), Some(unverified), "{gate:?}");
}

fn merge(summary: &Value) {
    merge_at(summary, 1);
}

fn merge_at(summary: &Value, fixed_line: u64) {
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
    assert_eq!(get_str(issue, "kind"), Some("merge"));
    assert_eq!(get_u64(issue, "round"), Some(1));
    let made_key = issue.get("made_key").unwrap();
    assert_ne!(issue.get("key"), Some(made_key));
    assert_eq!(issue.get("entity"), Some(made_key));
    assert_eq!(issue.get("pin"), Some(made_key));
    assert!(rows(summary.get("sides").unwrap(), "stayers").contains(made_key));
    for (side, suffix, line) in [("made", "/m.cpp", 1), ("fixed", "/dep/d.h", fixed_line)] {
        let place = issue.get(side).unwrap();
        assert!(get_str(place, "file").unwrap().ends_with(suffix));
        assert_eq!(get_u64(place, "line"), Some(line));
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

const SKIP: &str = "#define Y_H 1\n#include \"dep/d.h\"\nint user2(){return 2;}\n";

fn carried_by_b(summary: &Value, suffix: &str, lines: &[u64]) {
    let carried = rows(summary, "carried_pending");
    assert_eq!(get_u64(summary, "carried_pending_count"), Some(lines.len() as u64));
    assert_eq!(carried.len(), lines.len());
    let mut found = Vec::new();
    for row in carried {
        assert_eq!(row.get("observer"), unit(summary, "/b.cpp").get("observer"));
        assert_eq!(
            rows(row, "causes"),
            [Value::Str("unsupported ownership/skipped-group-reads-owned-macro".into())]
        );
        let place = row.get("place").unwrap();
        assert!(get_str(place, "file").unwrap().ends_with(suffix));
        assert_eq!(get_u64(place, "column"), Some(1));
        found.push(get_u64(place, "line").unwrap());
    }
    found.sort_unstable();
    assert_eq!(found, lines);
}

#[test]
fn wp477_skipped_dependency_keeps_every_opener_for_one_unverified_observer_open_world() {
    let dep = "#ifndef Y_H\n#include \"missing.h\"\n#endif\n".repeat(2);
    let (patch, summary) = run_open("pending", "", SKIP, &dep, None);
    published_with_unverified(&patch, &summary, 1, 0, 1);
    assert!(rows(&summary, "refutations").is_empty());
    carried_by_b(&summary, "/dep/d.h", &[1, 4]);
}

#[test]
fn wp477_only_an_observer_entering_the_skipped_arm_can_establish_a_merge_open_world() {
    let dep = "#ifdef Y_H
#define DEP_SKIP_Y 1
#endif
#ifndef DEP_SKIP_Y
#include \"nested.h\"
namespace acme { int hook(int); }
#endif
";
    // A defines hook. B skips the only declaration it could merge with.
    let (patch, summary) = run_open("hidden", HOOK, SKIP, dep, None);
    published_with_unverified(&patch, &summary, 2, 0, 1);
    assert!(patch.contains("+namespace acme { int hook"));
    assert!(rows(&summary, "refutations").is_empty());
    carried_by_b(&summary, "/dep/d.h", &[4]);

    // C sees the declaration. B's pending row must survive the repair
    // exactly once, without hiding the merge or holding spare.
    let (patch, summary) =
        run_with(&["--open-world"], "observed", HOOK, SKIP, dep, (None, Some(INCLUDE)));
    published_with_unverified(&patch, &summary, 1, 1, 1);
    assert!(!patch.contains("+namespace acme { int hook"));
    merge_at(&summary, 6);
    carried_by_b(&summary, "/dep/d.h", &[4]);
}

#[test]
fn wp477_carried_opener_follows_an_edit_earlier_in_the_owned_header_open_world() {
    // A shortens the namespace name by two bytes. B reaches the same
    // header via a read-only include chain and skips the nested include.
    let a = "#define A_H 1\n#include \"hook.h\"\n";
    let dep = "#include \"../hook.h\"\n";
    let header = "#ifdef A_H
namespace legacy { inline int f(){return 2;} }
#endif
#ifndef Y_H
#include \"dep/nested.h\"
#endif
";
    let (patch, summary) = run_open("shift", a, SKIP, dep, Some(header));
    published_with_unverified(&patch, &summary, 2, 0, 1);
    assert!(patch.contains("+namespace acme { inline int f()"));
    assert!(rows(&summary, "refutations").is_empty());
    carried_by_b(&summary, "/hook.h", &[4]);
}

#[test]
fn wp477_edited_owned_definition_refutes_its_mover_before_the_row_can_be_carried_open_world() {
    // The writer expands the macro. B only checks whether it is defined.
    // Its conditional and causes are byte-for-byte the same either way.
    let writer = "namespace legacy { int target(){return 1;} }
#include \"hook.h\"
int use(){return Y_H;}
";
    let reader = "#include \"hook.h\"\n#include \"dep/d.h\"\nint observe(){return 1;}\n";
    let dep = "#ifndef Y_H\n#include \"nested.h\"\n#endif\n";
    let (patch, summary) =
        run_open("root-edit", writer, reader, dep, Some("#define Y_H legacy::target()\n"));
    let [issue] = rows(&summary, "refutations") else { panic!("{summary:?}") };
    assert_eq!(get_str(issue, "cause"), Some("ownership_pending"));
    assert_eq!(get_u64(issue, "round"), Some(1));
    assert!(get_str(issue, "entity").is_some());
    assert_eq!(issue.get("pin"), issue.get("entity"));
    assert_eq!(issue.get("observer"), unit(&summary, "/b.cpp").get("observer"));
    assert!(!patch.contains("+namespace acme { int target"), "{patch}");
    assert!(!patch.contains("+#define"), "{patch}");
    assert!(patch.contains("+namespace acme { int spare"), "{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    carried_by_b(&summary, "/dep/d.h", &[1]);

    let (patch, summary) = run_open("root-stable", writer, reader, dep, Some("#define Y_H 1\n"));
    assert!(rows(&summary, "refutations").is_empty());
    assert!(patch.contains("+namespace acme { int target"), "{patch}");
    assert!(patch.contains("+namespace acme { int spare"), "{patch}");
    carried_by_b(&summary, "/dep/d.h", &[1]);
}

/// The programs of the test above in the closed world: a skipped group holds
/// back neither the edit of the definition it reads nor its mover.
#[test]
fn wp710_an_edited_owned_definition_moves_past_a_skipped_group() {
    let writer = "namespace legacy { int target(){return 1;} }
#include \"hook.h\"
int use(){return Y_H;}
";
    let reader = "#include \"hook.h\"\n#include \"dep/d.h\"\nint observe(){return 1;}\n";
    let dep = "#ifndef Y_H\n#include \"nested.h\"\n#endif\n";
    for (tag, edited) in [("closed-edit", true), ("closed-stable", false)] {
        let hook = if edited { "#define Y_H legacy::target()\n" } else { "#define Y_H 1\n" };
        let (patch, summary) = run(tag, writer, reader, dep, Some(hook));
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        assert!(patch.contains("+namespace acme { int target"), "{patch}");
        assert!(patch.contains("+namespace acme { int spare"), "{patch}");
        assert_eq!(patch.contains("+#define Y_H "), edited, "{patch}");
        group_let_through(&summary, "/dep/d.h", 1, 1);
    }
}

#[test]
fn wp477_preexisting_skipped_dependency_does_not_withhold_spare_open_world() {
    let dep = "#ifdef Y_H
#define DEP_SKIP_Y 1
#endif
#ifndef DEP_SKIP_Y
#include \"missing.h\"
namespace depns { int off(); }
#endif
namespace depns { void consume(int); }
";
    let (patch, summary) = run_open("skip-dep", "", SKIP, dep, None);
    published_with_unverified(&patch, &summary, 1, 0, 1);
    assert!(rows(&summary, "refutations").is_empty());
    carried_by_b(&summary, "/dep/d.h", &[4]);
}

#[test]
fn wp477_judge_path_never_publishes_a_merge() {
    let root = test_root("wp477-judge");
    let summary = wp438_judge::run_with_options(
        &root,
        "4",
        &format!("{}{HOOK}", wp438_judge::SOURCE),
        "",
        &[("dep/d.h", DEP), ("b.cpp", "#include \"dep/d.h\"\nint user(){return 0;}\n")],
        &[],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let first = &rounds_of(&summary)[0];
    assert!(!rows(first, "judge_passes").is_empty(), "{first:?}");
    assert!(patch.contains("acme::pick"), "{patch}");
    assert!(!patch.contains("namespace acme { int hook"), "{patch}");
    let [issue] = rows(&summary, "refutations") else { panic!("{summary:?}") };
    assert_eq!(get_str(issue, "cause"), Some("ownership_merge"));
    assert_eq!(issue.get("pin"), issue.get("made_key"));
    assert_eq!(get_u64(issue, "round"), Some(1));
}

#[test]
fn wp477_merge_holds_the_owned_declaration_and_definition() {
    let a = format!("#include \"hook.h\"\n{HOOK}int local(){{return legacy::hook(2);}}\n");
    let b = format!("{INCLUDE}int read(){{return acme::hook(1);}}\n");
    let (patch, summary) =
        run("header", &a, &b, DEP, Some("namespace legacy { int hook(int); }\n"));
    published(&patch, &summary, 1, 1);
    assert!(!patch.contains("namespace acme { int hook"), "{patch}");
    assert!(!patch.contains("acme::hook"), "{patch}");
    let [issue] = rows(&summary, "refutations") else { panic!("{summary:?}") };
    assert_eq!(get_str(issue, "cause"), Some("ownership_merge"));
    assert_eq!(issue.get("pin"), issue.get("made_key"));
}

#[test]
fn wp477_every_conflict_is_repaired_beyond_the_display_limit() {
    use std::fmt::Write as _;
    // The standalone verifier displays at most 64 findings by default.
    let n = 65;
    let mut a = String::new();
    let mut dep = String::new();
    for i in 0..n {
        writeln!(a, "namespace legacy {{ int hook{i}(int x){{return x;}} }}").unwrap();
        writeln!(dep, "namespace acme {{ int hook{i}(int); }}").unwrap();
    }
    let (patch, summary) = run("many", &a, INCLUDE, &dep, None);
    published(&patch, &summary, 1, n);
    assert!(!patch.contains("namespace acme { int hook"), "{patch}");
    let issues = rows(&summary, "refutations");
    assert_eq!(issues.len(), n);
    let mut pins = std::collections::BTreeSet::new();
    for issue in issues {
        assert_eq!(get_str(issue, "cause"), Some("ownership_merge"));
        assert_eq!(get_u64(issue, "round"), Some(1));
        assert_eq!(issue.get("pin"), issue.get("made_key"));
        assert!(pins.insert(get_str(issue, "pin").unwrap()));
    }
    assert_eq!(get_u64(&summary, "pins_added"), Some(n as u64));
}

#[test]
fn wp477_an_ambiguous_macro_edit_stops_before_pinning_a_separate_merge_open_world() {
    // A would move hook and write two targets in one macro. B reads
    // that definition while skipping a group. C sees hook's collision.
    // No single edit can take responsibility for B's changed evidence.
    let writer = "namespace legacy { int target(){return 1;} }
namespace legacy { int other(){return 2;} }
namespace legacy { int hook(int x){return x;} }
#include \"hook.h\"
int use(){return Y_H;}
";
    let reader = "#include \"hook.h\"\n#include \"dep/d.h\"\nint observe(){return 1;}\n";
    let dep = "#ifndef Y_H
#include \"nested.h\"
#endif
#ifdef THIRD
namespace acme { int hook(int); }
#endif
";
    let (patch, summary) = run_with(
        &["--open-world"],
        "ambiguous",
        writer,
        reader,
        dep,
        (
            Some("#define Y_H (legacy::target() + legacy::other())\n"),
            Some("#define THIRD 1\n#include \"dep/d.h\"\n"),
        ),
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("unattributed_ownership"));
    assert_eq!(rounds_of(&summary).len(), 1);
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
    assert!(get_str(&summary, "overlay").is_none());
    assert!(patch.is_empty(), "{patch}");
    let issues = rows(&summary, "refutations");
    assert_eq!(issues.len(), 2);
    for issue in issues {
        assert_eq!(issue.get("pin"), Some(&Value::Null));
        match get_str(issue, "cause") {
            Some("ownership_merge") => {
                assert!(get_str(issue, "made_key").is_some());
                assert_eq!(issue.get("entity"), issue.get("made_key"));
            }
            Some("ownership_pending") => {
                assert_eq!(issue.get("entity"), Some(&Value::Null));
                assert_eq!(issue.get("observer"), unit(&summary, "/b.cpp").get("observer"));
            }
            _ => panic!("{issue:?}"),
        }
    }
    assert_ne!(issues[0].get("cause"), issues[1].get("cause"));
}
