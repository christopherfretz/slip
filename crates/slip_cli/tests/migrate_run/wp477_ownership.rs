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
    run_with_reader(tag, a, b, dependency, header, None)
}

/// The extra command can enter a dependency arm that B skips.
fn run_with_reader(
    tag: &str,
    a: &str,
    b: &str,
    dependency: &str,
    header: Option<&str>,
    reader: Option<&str>,
) -> (String, Value) {
    let units = if reader.is_some() { 3 } else { 2 };
    let (root, (code, said)) = migrate(tag, a, b, dependency, header, reader);
    assert_eq!(code, 0, "{tag}: {said}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(rows(&summary, "units").len(), units);
    let commands = &["m.cpp", "b.cpp", "c.cpp"][..units];
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), commands, &patch);
    (patch, summary)
}

/// The causes for which the same run publishes nothing ([`causes_of`]).
fn refused(
    tag: &str,
    a: &str,
    b: &str,
    dependency: &str,
    header: Option<&str>,
    reader: Option<&str>,
) -> Vec<String> {
    let (root, ended) = migrate(tag, a, b, dependency, header, reader);
    causes_of(&root, &ended)
}

fn migrate(
    tag: &str,
    a: &str,
    b: &str,
    dependency: &str,
    header: Option<&str>,
    reader: Option<&str>,
) -> (case_scratch::Scratch, (i32, String)) {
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
    for (flag, path) in [
        ("--db", &db),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &root.join("store")),
        ("--summary", &root.join("summary.json")),
        ("--relative-to", &src),
        ("--vfs", &root.join("vfs.json")),
        ("--patch", &root.join("final.patch")),
        ("--rounds-dir", &root.join("rounds")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    args.extend(os(&ONE_PASS));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    (root, (code, format!("{out}\n{err}")))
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

#[test]
fn wp477_a_merge_with_and_without_a_dependency_call_is_a_conflict() {
    for (tag, call) in [("merge", ""), ("merge-call", "int read(){return acme::hook(1);}\n")] {
        let causes = refused(tag, HOOK, &format!("{INCLUDE}{call}"), DEP, None, None);
        assert_eq!(causes, ["ownership_merge m.cpp:1"]);
    }
}

#[test]
fn wp477_a_template_merge_is_a_conflict() {
    let a = "namespace legacy { template<class T> T id(T x){return x;} }\n";
    let dependency = "namespace acme { template<class T> T id(T); }\n";
    assert_eq!(
        refused("template", a, INCLUDE, dependency, None, None),
        ["ownership_merge m.cpp:1"]
    );
}

#[test]
fn wp477_dependency_declaration_prevents_a_split() {
    let (patch, summary) =
        run("split", HOOK, INCLUDE, "namespace legacy { int hook(int); }\n", None);
    published(&patch, &summary, 1, 1);
    assert!(!patch.contains("+namespace acme { int hook"));
}

#[test]
fn wp477_distinct_overloads_move_unless_the_call_changes_target() {
    let dependency = "namespace acme { int hook(long); }\n";
    let header = Some("namespace legacy { inline int hook(int x){return x;} }\n");
    let include = "#include \"hook.h\"\n";
    let b = |argument: &str| {
        format!("{INCLUDE}{include}int read(){{return acme::hook({argument});}}\n")
    };
    let (patch, summary) = run("long", include, &b("1L"), dependency, header);
    published(&patch, &summary, 2, 0);
    assert!(patch.contains("+namespace acme { inline int hook"));
    assert_eq!(
        refused("int", include, &b("1"), dependency, header, None),
        // The function is live in one of the images alone (WP-1092).
        ["denotes_other b.cpp:3", "digest_unknown hook.h:1"]
    );
}

#[test]
fn wp477_a_merge_of_one_declarator_of_two_is_a_conflict() {
    let source = "namespace legacy { int hook=1, sibling=2; }\n";
    let dependency = "namespace acme { extern int hook; }\n";
    assert_eq!(
        refused("closure", source, INCLUDE, dependency, None, None),
        ["ownership_merge m.cpp:1"]
    );
}

#[test]
fn wp477_a_merge_beside_another_mover_is_a_conflict() {
    let a = "namespace legacy { int hook(int x){return x;} int beside(){return 1;} }\n";
    assert_eq!(refused("opening", a, INCLUDE, DEP, None, None), ["ownership_merge m.cpp:1"]);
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
fn wp477_skipped_dependency_keeps_every_opener_for_one_unverified_observer() {
    let dep = "#ifndef Y_H\n#include \"missing.h\"\n#endif\n".repeat(2);
    let (patch, summary) = run("pending", "", SKIP, &dep, None);
    published_with_unverified(&patch, &summary, 1, 0, 1);
    assert!(rows(&summary, "refutations").is_empty());
    carried_by_b(&summary, "/dep/d.h", &[1, 4]);
}

#[test]
fn wp477_only_an_observer_entering_the_skipped_arm_can_establish_a_merge() {
    let dep = "#ifdef Y_H
#define DEP_SKIP_Y 1
#endif
#ifndef DEP_SKIP_Y
#include \"nested.h\"
namespace acme { int hook(int); }
#endif
";
    // A defines hook. B skips the only declaration it could merge with.
    let (patch, summary) = run("hidden", HOOK, SKIP, dep, None);
    published_with_unverified(&patch, &summary, 2, 0, 1);
    assert!(patch.contains("+namespace acme { int hook"));
    assert!(rows(&summary, "refutations").is_empty());
    carried_by_b(&summary, "/dep/d.h", &[4]);

    // C sees the declaration, and B's pending row does not hide the merge.
    assert_eq!(
        refused("observed", HOOK, SKIP, dep, None, Some(INCLUDE)),
        ["ownership_merge m.cpp:1"]
    );
}

#[test]
fn wp477_carried_opener_follows_an_edit_earlier_in_the_owned_header() {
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
    let (patch, summary) = run("shift", a, SKIP, dep, Some(header));
    published_with_unverified(&patch, &summary, 2, 0, 1);
    assert!(patch.contains("+namespace acme { inline int f()"));
    assert!(rows(&summary, "refutations").is_empty());
    carried_by_b(&summary, "/hook.h", &[4]);
}

#[test]
fn wp477_an_edited_owned_definition_is_a_conflict_and_not_a_carried_row() {
    // The writer expands the macro. B only checks whether it is defined.
    // Its conditional and causes are byte-for-byte the same either way.
    let writer = "namespace legacy { int target(){return 1;} }
#include \"hook.h\"
int use(){return Y_H;}
";
    let reader = "#include \"hook.h\"\n#include \"dep/d.h\"\nint observe(){return 1;}\n";
    let dep = "#ifndef Y_H\n#include \"nested.h\"\n#endif\n";
    let edited = Some("#define Y_H legacy::target()\n");
    assert_eq!(
        refused("root-edit", writer, reader, dep, edited, None),
        ["ownership_pending hook.h:1"]
    );

    let (patch, summary) = run("root-stable", writer, reader, dep, Some("#define Y_H 1\n"));
    assert!(rows(&summary, "refutations").is_empty());
    assert!(patch.contains("+namespace acme { int target"), "{patch}");
    assert!(patch.contains("+namespace acme { int spare"), "{patch}");
    carried_by_b(&summary, "/dep/d.h", &[1]);
}

#[test]
fn wp477_preexisting_skipped_dependency_does_not_withhold_spare() {
    let dep = "#ifdef Y_H
#define DEP_SKIP_Y 1
#endif
#ifndef DEP_SKIP_Y
#include \"missing.h\"
namespace depns { int off(); }
#endif
namespace depns { void consume(int); }
";
    let (patch, summary) = run("skip-dep", "", SKIP, dep, None);
    published_with_unverified(&patch, &summary, 1, 0, 1);
    assert!(rows(&summary, "refutations").is_empty());
    carried_by_b(&summary, "/dep/d.h", &[4]);
}

#[test]
fn wp477_a_merge_beside_a_judged_reader_is_a_conflict() {
    let causes = wp438_judge::refused_once(
        &test_root("wp477-judge"),
        &format!("{}{HOOK}", wp438_judge::SOURCE),
        "",
        &[("dep/d.h", DEP), ("b.cpp", "#include \"dep/d.h\"\nint user(){return 0;}\n")],
    );
    assert_eq!(causes, ["ownership_merge m.cpp:19"]);
}

#[test]
fn wp477_a_merge_through_an_owned_declaration_is_a_conflict() {
    let a = format!("#include \"hook.h\"\n{HOOK}int local(){{return legacy::hook(2);}}\n");
    let b = format!("{INCLUDE}int read(){{return acme::hook(1);}}\n");
    let header = Some("namespace legacy { int hook(int); }\n");
    assert_eq!(refused("header", &a, &b, DEP, header, None), ["ownership_merge hook.h:1"]);
}

#[test]
fn wp477_every_conflict_is_named_beyond_the_display_limit() {
    use std::fmt::Write as _;
    // The standalone verifier displays at most 64 findings by default.
    let n = 65;
    let mut a = String::new();
    let mut dep = String::new();
    for i in 0..n {
        writeln!(a, "namespace legacy {{ int hook{i}(int x){{return x;}} }}").unwrap();
        writeln!(dep, "namespace acme {{ int hook{i}(int); }}").unwrap();
    }
    let causes = refused("many", &a, INCLUDE, &dep, None, None);
    assert_eq!(causes.len(), n, "{causes:?}");
}

#[test]
fn wp477_an_ambiguous_macro_edit_beside_a_separate_merge_is_a_conflict() {
    // A would move hook and write two targets in one macro. B reads
    // that definition while skipping a group. C sees hook's collision.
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
    let header = Some("#define Y_H (legacy::target() + legacy::other())\n");
    let third = Some("#define THIRD 1\n#include \"dep/d.h\"\n");
    assert_eq!(
        refused("ambiguous", writer, reader, dep, header, third),
        ["ownership_merge m.cpp:3", "ownership_pending"]
    );
}
