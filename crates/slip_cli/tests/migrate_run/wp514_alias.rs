//! WP-514. All the generated uses below rely on their pre-image lookup.
//! The split Intrinsic namespace prevents a broad paired directive (WP-379).
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const SPLIT: &str = "namespace legacy { struct AttributeSet { static int get(){return 1;} }; }\n\
namespace legacy { namespace Intrinsic { inline int old(){return 1;} } }\n\
namespace legacy { namespace Intrinsic { inline int moved(){return 3;} } }\n";
const STAY: &str = "stay legacy::Intrinsic::old\n";
const DIRECTIVE: &str = "using namespace legacy;\n#include \"gen.inc\"\n";
const OLD: &str = "int z=Intrinsic::old();\n";
const USE: &str = "AttributeSet v; int x=AttributeSet::get();\n";
const ALIAS: &str = " namespace legacy { using ::acme::AttributeSet; } ";

fn run(
    root: &Path,
    header: &str,
    source: &str,
    generated: &str,
    policy: &str,
    extra: &[(&str, &str)],
) -> Value {
    let def = format!("{header}namespace legacy {{ inline int other(){{return 4;}} }}\n");
    let mut files = vec![("def.h", def.as_str()), ("gen.inc", generated)];
    files.extend_from_slice(extra);
    let rebuilt = root.join("src/gen.inc");
    let second = root.join("src/two.inc");
    let mut opts = vec!["--site-ladders", "--rebuilt", rebuilt.to_str().unwrap()];
    if files.iter().any(|(path, _)| *path == "two.inc") {
        opts.extend(["--rebuilt", second.to_str().unwrap()]);
    }
    run_with_options(root, "5", &format!("#include \"def.h\"\n{source}"), policy, &files, &opts)
}

fn accepted(root: &Path, result: &Value, count: usize) {
    assert_eq!(get_str(result, "stop_reason"), Some("refusal_free"));
    let ladder = report(result);
    let [alias] = rows(ladder, "aliases") else { panic!("{ladder:?}") };
    assert_eq!(get_str(alias, "text"), Some(ALIAS));
    assert_eq!(rows(alias, "created").len(), 2);
    assert!(rows(ladder, "pins").is_empty());
    assert_eq!(rows(alias, "sites").len(), count);
    assert_eq!(rows(ladder, "repairs").len(), count);
    let first = &rows(ladder, "blame")[0];
    for r in rows(ladder, "repairs") {
        assert_eq!(get_str(r, "kind"), Some("old_spelling_alias"));
        assert_eq!(r.get("verify_round"), first.get("verify_round"));
        for k in ["entity", "insertion", "created", "text"] {
            assert_eq!(r.get(k), alias.get(k));
        }
        let skipped: Vec<_> =
            rows(r, "skipped").iter().map(|s| get_str(s, "kind").unwrap()).collect();
        assert_eq!(skipped, ["wrap", "forwarder"]);
    }
    let last = rows(ladder, "blame").last().unwrap();
    assert!(rows(last, "refutations").is_empty());
    assert_eq!(last.get("overlay"), result.get("overlay"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(patch.matches(ALIAS).count(), 1);
    assert!(!patch.contains("+++ gen.inc"));
    assert!(!patch.contains("+++ two.inc"));
    wp343_compile_image("wp514", &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
}

fn whole() -> String {
    format!("namespace acme {{ int resident; }}\n{SPLIT}")
}

#[test]
fn wp514_split_directive_reaches_the_mover_through_the_trial() {
    // Today's WP-255 verdict for this untouched file-scope nomination.
    // Revisit with WP-492 integration when its outcome can be proved.
    let root = test_root("wp514-split");
    let result = run(&root, SPLIT, DIRECTIVE, &format!("{OLD}{USE}"), STAY, &[]);
    let ladder = report(&result);
    assert_eq!(rows(ladder, "repairs").len(), 2);
    for r in rows(ladder, "repairs") {
        assert_eq!(get_str(r, "text"), Some(ALIAS));
        assert_eq!(r.get("insertion"), rows(ladder, "repairs")[0].get("insertion"));
    }
    assert!(rows(ladder, "pins").is_empty());
    assert!(rows(ladder, "aliases").is_empty());
    let findings = rows(&rows(ladder, "blame")[1], "refutations");
    assert_eq!(findings.len(), 2);
    for (f, kind, side) in [(&findings[0], "Removed", "pre"), (&findings[1], "Added", "post")] {
        let e = f.get("evidence").unwrap();
        assert_eq!(get_str(e, "kind"), Some(kind));
        assert_eq!(get_str(e.get(side).unwrap(), "node"), Some("using_directive"));
    }
    assert_eq!(get_str(&result, "stop_reason"), Some("incomplete_verification"));
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

#[test]
fn wp514_type_and_first_component_through_a_directive_share_an_alias() {
    let root = test_root("wp514-block");
    let source = format!("void func(){{\n{DIRECTIVE}}}\n");
    accepted(&root, &run(&root, SPLIT, &source, &format!("{OLD}{USE}"), STAY, &[]), 2);
    // The later directive keeps the nomination whole. It cannot affect
    // lookup in the include that precedes it.
    let root = test_root("wp514-whole");
    let source = format!("{DIRECTIVE}using namespace acme;\n");
    accepted(&root, &run(&root, &whole(), &source, &format!("{OLD}{USE}"), STAY, &[]), 2);
}

#[test]
fn wp514_one_alias_for_112_sites_in_one_or_two_files() {
    let uses = |range: std::ops::Range<usize>| {
        use std::fmt::Write;
        let mut s = String::new();
        for n in range {
            writeln!(s, "int v{n}=AttributeSet::get();").unwrap();
        }
        s
    };
    for cut in [112, 56] {
        let root = test_root(&format!("wp514-many-{cut}"));
        let mut source = DIRECTIVE.to_owned();
        let second = uses(cut..112);
        let mut extra = vec![];
        if cut < 112 {
            source.push_str("#include \"two.inc\"\n");
            extra.push(("two.inc", second.as_str()));
        }
        source.push_str("using namespace acme;\n");
        let result = run(&root, &whole(), &source, &format!("{OLD}{}", uses(0..cut)), STAY, &extra);
        accepted(&root, &result, 112);
        let sites = rows(&rows(report(&result), "aliases")[0], "sites");
        assert_eq!(
            sites.iter().filter(|s| get_str(s, "path").unwrap().ends_with("/gen.inc")).count(),
            cut
        );
    }
}

#[test]
fn wp514_captured_body_gets_an_alias_but_editable_text_and_a_moving_using_do_not() {
    let root = test_root("wp514-macro");
    let source = format!(
        "{DIRECTIVE}#define USE(acme) AttributeSet\nUSE(arg) v; int x=USE(arg)::get();\nusing namespace acme;\n"
    );
    accepted(&root, &run(&root, &whole(), &source, OLD, STAY, &[]), 1);
    for (tag, source, generated, want) in [
        (
            "editable",
            format!("{DIRECTIVE}{USE}"),
            OLD,
            "+::acme::AttributeSet v; int x=::acme::AttributeSet::get();",
        ),
        (
            "using",
            "namespace helper { using legacy::AttributeSet;\n#include \"gen.inc\"\n}\n".into(),
            USE,
            "using acme::AttributeSet;",
        ),
    ] {
        let root = test_root(&format!("wp514-{tag}"));
        let result = run(&root, SPLIT, &source, generated, STAY, &[]);
        assert!(rows(report(&result), "repairs").is_empty());
        assert!(rows(report(&result), "aliases").is_empty());
        assert!(fs::read_to_string(root.join("final.patch")).unwrap().contains(want));
    }
}

#[test]
fn wp514_unknown_enclosing_lookup_records_a_skip_for_each_hard_pin() {
    let root = test_root("wp514-unknown");
    let gen_text = format!("namespace legacy {{\n{OLD}{USE}}}\n");
    let result = run(&root, SPLIT, "#include \"gen.inc\"\n", &gen_text, STAY, &[]);
    let ladder = report(&result);
    assert!(rows(ladder, "aliases").is_empty());
    assert_eq!(rows(ladder, "pins").len(), 1);
    assert_eq!(rows(ladder, "repairs").len(), 2);
    for r in rows(ladder, "repairs") {
        assert_eq!(get_str(r, "kind"), Some("hard_pin"));
        let skipped = rows(r, "skipped");
        let kinds: Vec<_> = skipped.iter().map(|s| get_str(s, "kind").unwrap()).collect();
        assert_eq!(kinds, ["wrap", "forwarder", "old_spelling_alias", "co_location"]);
        assert_eq!(get_str(&skipped[2], "reason"), Some("route_unknown"));
    }
}

#[test]
fn wp514_other_reader_ambiguity_reverts_the_import() {
    let root = test_root("wp514-ambiguity");
    let header = "namespace acme { int Name(double); }\nnamespace legacy { inline int Name(int){return 1;} }\n";
    let other =
        "#include \"def.h\"\nint Name(double); using namespace legacy; int result=Name(0.4);\n";
    let result = run(
        &root,
        header,
        &format!("{DIRECTIVE}using namespace acme;\n"),
        "int value=Name(42);\n",
        "",
        &[("third.cpp", other)],
    );
    let ladder = report(&result);
    assert_eq!(get_str(&rows(ladder, "repairs")[0], "kind"), Some("old_spelling_alias"));
    assert!(rows(&rows(ladder, "blame")[1], "refutations").iter().any(|r| {
        get_str(r.get("target").unwrap(), "path").is_some_and(|s| s.ends_with("/third.cpp"))
            && get_str(r.get("evidence").unwrap(), "message")
                .is_some_and(|s| s.contains("ambiguous"))
    }));
    assert!(rows(ladder, "aliases").is_empty());
    assert_eq!(rows(ladder, "pins").len(), 1);
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.lines().any(|s| s.starts_with('+') && s.contains("Name")));
    wp343_compile_image(
        "wp514-ambiguity",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "third.cpp"],
        &patch,
    );
}

#[test]
fn wp514_adl_uses_the_existing_forwarder_without_an_old_spelling_trial() {
    let root = test_root("wp514-adl");
    let header = "namespace legacy { struct Arg {}; }\n\
                  namespace legacy { inline int f(Arg){return 1;} }\n";
    let result = run(
        &root,
        header,
        "legacy::Arg a;\n#include \"gen.inc\"\n",
        "int v = f(a);\n",
        "stay legacy::Arg\n",
        &[],
    );
    let ladder = report(&result);
    // ADL supplies its own bringer. The insertion can have identical
    // bytes, so check the repair selected and its exact origin.
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    let [repair] = rows(ladder, "repairs") else { panic!("{ladder:?}") };
    assert_eq!(get_str(repair, "kind"), Some("forwarder"));
    assert_eq!(get_u64(repair, "lo"), Some(8));
    assert!(rows(ladder, "aliases").is_empty());
    assert!(rows(ladder, "pins").is_empty());
}

#[test]
fn wp514_resident_overload_requires_the_complete_shadow_list() {
    // WP-516 will advertise the actual using and both shadows. Until
    // then this alias must be withdrawn even for the unchanged long call.
    let root = test_root("wp514-partial");
    let header = "namespace acme {constexpr int choose(int){return 2;}}\n\
namespace legacy {constexpr int choose(long){return 1;}}\n\
namespace legacy { namespace Intrinsic { inline int old(){return 1;} } }\n\
namespace legacy { namespace Intrinsic { inline int moved(){return 3;} } }\n";
    let result = run(&root, header, DIRECTIVE, &format!("{OLD}int a=choose(1L);\n"), STAY, &[]);
    let ladder = report(&result);
    assert_eq!(
        get_str(&rows(ladder, "repairs")[0], "text"),
        Some(" namespace legacy { using ::acme::choose; } ")
    );
    let findings = rows(&rows(ladder, "blame")[1], "refutations");
    for node in ["using_declaration", "using_shadow"] {
        assert!(
            findings.iter().filter_map(|f| f.get("evidence")).any(|e| {
                get_str(e, "kind") == Some("Added")
                    && e.get("post").and_then(|p| get_str(p, "node")) == Some(node)
            }),
            "{findings:?}"
        );
    }
    assert!(rows(ladder, "aliases").is_empty());
    assert!(
        !fs::read_to_string(root.join("final.patch")).unwrap().contains("using ::acme::choose;")
    );
}

fn hard_repairs<'a>(
    summary: &'a Value,
    generated: &str,
    name: &str,
    pins: usize,
    reasons: &[&str],
) -> &'a [Value] {
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"));
    let ladder = report(summary);
    assert!(rows(ladder, "aliases").is_empty());
    assert_eq!(rows(ladder, "pins").len(), pins);
    let repairs = rows(ladder, "repairs");
    assert_eq!(repairs.len(), reasons.len(), "{repairs:?}");
    for (repair, reason) in repairs.iter().zip(reasons) {
        assert_eq!(get_str(repair, "kind"), Some("hard_pin"), "{repair:?}");
        assert!(get_str(repair, "path").unwrap().ends_with("/gen.inc"));
        let lo = get_u64(repair, "lo").unwrap() as usize;
        let hi = get_u64(repair, "hi").unwrap() as usize;
        assert_eq!(&generated[lo..hi], name);
        let skipped = &rows(repair, "skipped")[2];
        assert_eq!(get_str(skipped, "kind"), Some("old_spelling_alias"));
        assert_eq!(get_str(skipped, "reason"), Some(*reason));
    }
    repairs
}

#[test]
fn wp514_one_unknown_route_vetoes_the_other_readers_complete_route() {
    // Keep the enclosing opening in rebuilt text too. In an editable
    // source the opening can move, changing which claims reach repair.
    let generated =
        format!("#ifdef NEST\nnamespace legacy {{\n#endif\n{OLD}{USE}#ifdef NEST\n}}\n#endif\n");
    let source = format!("{DIRECTIVE}using namespace acme;\n");
    let other = "#include \"def.h\"\n#define NEST\n#include \"gen.inc\"\n";
    let root = test_root("wp514-mixed-routes");
    let result = run(&root, &whole(), &source, &generated, STAY, &[("second.cpp", other)]);
    hard_repairs(&result, &generated, "AttributeSet", 1, &["route_unknown", "route_unknown"]);
}

#[test]
fn wp514_one_extent_selecting_two_movers_cannot_import_either() {
    let header = format!(
        "{}namespace legacy {{ inline int choose(int){{return 3;}} }}\n\
        namespace legacy {{ inline int choose(long){{return 4;}} }}\n",
        whole()
    );
    let generated = format!("static {OLD}static int value=choose(ARG);\n");
    let source = format!("#define ARG 1\n{DIRECTIVE}using namespace acme;\n");
    let other = format!("#include \"def.h\"\n#define ARG 1L\n{DIRECTIVE}using namespace acme;\n");
    let root = test_root("wp514-two-targets");
    let result = run(&root, &header, &source, &generated, STAY, &[("second.cpp", &other)]);
    let repairs = hard_repairs(&result, &generated, "choose", 2, &["multiple_targets"]);
    assert_eq!(rows(&repairs[0], "keys").len(), 2);
}

#[test]
fn wp514_a_pin_earlier_in_the_same_batch_blocks_the_direct_alias() {
    let generated = format!("namespace legacy {{\nAttributeSet a;\n}}\nAttributeSet b;\n{OLD}");
    let source = format!("{DIRECTIVE}using namespace acme;\n");
    let root = test_root("wp514-pinned-target");
    let result = run(&root, &whole(), &source, &generated, STAY, &[]);
    let repairs = hard_repairs(
        &result,
        &generated,
        "AttributeSet",
        1,
        &["route_unknown", "not_moving_subject"],
    );
    assert_eq!(repairs[0].get("verify_round"), repairs[1].get("verify_round"));
    assert_eq!(repairs[0].get("keys"), repairs[1].get("keys"));
}

#[test]
fn wp514_disagreeing_reader_skip_reasons_are_all_listed() {
    // One uneditable gen.inc read by two units: `m.cpp` includes the extent
    // inside `namespace legacy` (no complete route -> `route_unknown`) and
    // `second.cpp` reaches the moving `UsingShadowDecl` in split
    // `legacy::helper` through `using namespace legacy::helper;` (complete
    // route to a using-shadow -> `not_old_namespace_route`). Both hard-pin
    // attempts must report the full sorted `reasons` list on their
    // `old_spelling_alias` skipped entry.
    let header = "namespace legacy { struct AttributeSet { static int get(){return 1;} }; \
                  namespace helper { using legacy::AttributeSet; } }\n";
    let generated = format!(
        "#ifdef NEST\nnamespace legacy {{\n#else\nusing namespace legacy::helper;\n#endif\n{USE}#ifdef NEST\n}}\n#endif\n"
    );
    let source = "#define NEST\n#include \"gen.inc\"\n";
    let other = "#include \"def.h\"\n#include \"gen.inc\"\n";
    let root = test_root("wp514-disagreeing-skips");
    let result = run(&root, header, source, &generated, "", &[("second.cpp", other)]);
    let ladder = report(&result);
    assert!(rows(ladder, "aliases").is_empty());
    assert_eq!(rows(ladder, "pins").len(), 1);
    let hard_pins: Vec<_> =
        rows(ladder, "repairs").iter().filter(|r| get_str(r, "kind") == Some("hard_pin")).collect();
    assert_eq!(hard_pins.len(), 2, "expected two hard_pin attempts on gen.inc: {ladder:?}");
    for repair in hard_pins {
        assert!(get_str(repair, "path").unwrap().ends_with("/gen.inc"));
        let lo = get_u64(repair, "lo").unwrap() as usize;
        let hi = get_u64(repair, "hi").unwrap() as usize;
        assert_eq!(&generated[lo..hi], "AttributeSet");
        let skipped = &rows(repair, "skipped")[2];
        assert_eq!(get_str(skipped, "kind"), Some("old_spelling_alias"));
        assert_eq!(get_str(skipped, "reason"), Some("not_old_namespace_route"));
        let reasons: Vec<_> =
            rows(skipped, "reasons").iter().map(|v| v.as_str().unwrap()).collect();
        assert_eq!(
            reasons,
            ["not_old_namespace_route", "route_unknown"],
            "every reader alias skip reason must be listed in sorted order: {skipped:?}"
        );
    }
}
