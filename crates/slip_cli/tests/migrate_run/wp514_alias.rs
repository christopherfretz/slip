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
    run_with_limit(root, "5", header, source, generated, policy, extra)
}

fn run_with_limit(
    root: &Path,
    limit: &str,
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
    run_with_options(root, limit, &format!("#include \"def.h\"\n{source}"), policy, &files, &opts)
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
    // The directed repair fails on Intrinsic. Only after restoring the
    // original nomination does the alias get its own comparison.
    let [pair, import] = rows(ladder, "elements") else { panic!() };
    assert_eq!(get_str(pair, "kind"), Some("directive_pair"));
    assert_eq!(get_str(pair, "state"), Some("reverted"));
    assert_eq!(rows(pair, "requesters").len(), count);
    assert_eq!(get_str(import, "state"), Some("accepted"));
    let first = &rows(ladder, "blame")[2];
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
    // WP-515 pairs the two directive findings through the exact witnesses.
    let root = test_root("wp514-split");
    let result = run(&root, SPLIT, DIRECTIVE, &format!("{OLD}{USE}"), STAY, &[]);
    accepted(&root, &result, 2);
    assert_eq!(get_u64(report(&result), "judge_rounds"), Some(4));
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
        assert_eq!(get_u64(&result, "alias_count"), Some(0));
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
    // The two uses lose the same declaration, but only the first
    // diagnostic can request a hard pin. The second is a follow-on.
    let first = &rows(ladder, "blame")[0];
    let diagnostics = rows(first, "refutations");
    assert_eq!(diagnostics.len(), 2);
    let mut offsets = Vec::new();
    for d in diagnostics {
        assert_eq!(get_str(d, "reason"), Some("diagnostic"));
        if d.get("evidence").unwrap().get("first") == Some(&Value::Bool(true)) {
            offsets.push(get_u64(d.get("target").unwrap(), "lo").unwrap());
        }
    }
    assert_eq!(offsets, [gen_text.find("AttributeSet").unwrap() as u64]);
    let repairs = rows(ladder, "repairs");
    assert_eq!(repairs.len(), offsets.len());
    assert_eq!(get_u64(&repairs[0], "lo"), Some(offsets[0]));
    for r in repairs {
        assert_eq!(get_str(r, "kind"), Some("hard_pin"));
        let skipped = rows(r, "skipped");
        let kinds: Vec<_> = skipped.iter().map(|s| get_str(s, "kind").unwrap()).collect();
        assert_eq!(kinds, ["wrap", "forwarder", "old_spelling_alias", "co_location"]);
        assert_eq!(get_str(&skipped[2], "reason"), Some("route_unknown"));
    }
}

#[test]
fn wp514_other_reader_ambiguity_reverts_the_import() {
    wp517::ambiguity(false);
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
    // WP-516 replaces the provisional pair with the three judged keys.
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
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    let [alias] = rows(ladder, "aliases") else { panic!("{ladder:?}") };
    assert_eq!(rows(alias, "created").len(), 3);
    assert_eq!(rows(alias, "shadows").len(), 2);
    assert_eq!(get_u64(&result, "widening_count"), Some(1));
    assert_eq!(get_u64(&result, "created_rechecks"), Some(1));
    assert!(rows(ladder, "pins").is_empty());
    assert!(
        fs::read_to_string(root.join("final.patch")).unwrap().contains("using ::acme::choose;")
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
    // The second use is a follow for both readers. Only a first diagnostic earns a pin.
    hard_repairs(&result, &generated, "AttributeSet", 1, &["route_unknown"]);
    let first = &rows(report(&result), "blame")[0];
    assert_eq!(get_u64(first, "sites_refuted"), Some(2));
}

const OVERLOADS: &str = "namespace legacy { inline int choose(int){return 3;} }\n\
    namespace legacy { inline int choose(long){return 4;} }\n";

fn both_targets(root: &Path, result: &Value, declarations: &str, kind: &str) {
    assert_eq!(get_str(result, "stop_reason"), Some("refusal_free"));
    let ladder = report(result);
    assert_eq!(get_u64(ladder, "unserved_site_count"), Some(0));
    assert!(rows(ladder, "unserved_sites").is_empty());
    assert!(rows(ladder, "pins").is_empty());
    let [repair] = rows(ladder, "repairs") else { panic!("{ladder:?}") };
    assert_eq!(get_str(repair, "kind"), Some(kind));
    let requested = rows(repair, "shadows").iter().map(|s| get_str(s, "target").unwrap()).collect();
    // Check both distinct IDs against an independent parse of the declarations.
    wp516::check_requested(declarations, repair, 2, &requested);
    assert_eq!(get_u64(result, "widening_count"), Some(0));
    let mut accepted = rows(ladder, "elements").iter().filter(|e| get_str(e, "kind") == Some(kind));
    assert_eq!(get_str(accepted.next().unwrap(), "state"), Some("accepted"));
    assert!(accepted.next().is_none());
    if kind == "old_spelling_alias" {
        let [alias] = rows(ladder, "aliases") else { panic!("{ladder:?}") };
        assert_eq!(rows(alias, "sites").len(), 1);
        assert_eq!(alias.get("shadows"), repair.get("shadows"));
        assert_eq!(alias.get("created"), repair.get("created"));
    } else {
        assert!(rows(ladder, "aliases").is_empty());
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(patch.matches("using ::acme::choose;").count(), 1, "{patch}");
    assert!(!patch.contains("+++ gen.inc"));
    let last = rows(ladder, "blame").last().unwrap();
    assert!(rows(last, "refutations").is_empty());
    assert_eq!(last.get("overlay"), result.get("overlay"));
}

#[test]
fn wp549_one_extent_selecting_two_movers_imports_the_overload_set() {
    let header = format!("{}{OVERLOADS}", whole());
    let generated = format!("static {OLD}static int value=choose(ARG);\n");
    let source = format!("#define ARG 1\n{DIRECTIVE}using namespace acme;\n");
    let other = format!("#include \"def.h\"\n#define ARG 1L\n{DIRECTIVE}using namespace acme;\n");
    let root = test_root("wp514-two-targets");
    let result = run(&root, &header, &source, &generated, STAY, &[("second.cpp", &other)]);
    both_targets(&root, &result, OVERLOADS, "old_spelling_alias");
    let [first, second, _] = rows(report(&result), "elements") else { panic!("{result:?}") };
    for pair in [first, second] {
        assert_eq!(get_str(pair, "kind"), Some("directive_pair"));
        assert_eq!(get_str(pair, "state"), Some("reverted"));
    }
    wp511_alias::verified_readers(&root, &result);
}

#[test]
fn wp549_one_macro_body_imports_every_overload_in_one_or_two_readers() {
    // A replacement would capture the parameter. Both calls need the
    // written qualifier and the import must follow the later declaration.
    let body = "#define CALL(acme) legacy::choose(acme)\n";
    let template =
        OVERLOADS.replace("inline int choose(long)", "template<class T> inline int choose(T)");
    for (tag, separate, declarations) in [
        ("one", false, OVERLOADS),
        ("two", true, OVERLOADS),
        ("template", false, template.as_str()),
    ] {
        let root = test_root(&format!("wp549-body-{tag}"));
        let mut source =
            "#include \"call.h\"\nstatic int a=CALL(1);\n#include \"gen.inc\"\n".to_owned();
        let mut extra = vec![("call.h", body)];
        if separate {
            extra.push((
                "second.cpp",
                "#include \"def.h\"\n#include \"call.h\"\nstatic int b=CALL(1L);\n",
            ));
        } else {
            source.push_str("static int b=CALL(1L);\n");
        }
        let result = run(&root, declarations, &source, "", "", &extra);
        both_targets(&root, &result, declarations, "old_spelling_alias");
        let ladder = report(&result);
        let request = &rows(ladder, "repairs")[0];
        assert!(get_str(request, "path").unwrap().ends_with("/call.h"));
        let lo = get_u64(request, "lo").unwrap() as usize;
        let hi = get_u64(request, "hi").unwrap() as usize;
        assert_eq!(&body[lo..hi], "legacy::choose");
        assert_eq!(
            get_u64(request.get("insertion").unwrap(), "lo"),
            Some(declarations.trim_end().len() as u64)
        );
        assert!(!fs::read_to_string(root.join("final.patch")).unwrap().contains("+++ call.h"));
        if separate {
            wp511_alias::verified_readers(&root, &result);
        }
    }
}

#[test]
fn wp549_one_macro_request_cannot_publish_a_partial_shadow_set() {
    // Physical order picks b.h. Only the long overload is visible at that cut.
    let root = test_root("wp549-partial");
    let (a, b) = OVERLOADS.split_once('\n').unwrap();
    let result = run(
        &root,
        "#include \"b.h\"\n#include \"a.h\"\n",
        "#include \"call.h\"\nstatic int a=CALL(1);\n#include \"gen.inc\"\n",
        "",
        "",
        &[
            ("a.h", a),
            ("b.h", b),
            ("call.h", "#define CALL(acme) legacy::choose(acme)\n"),
            ("second.cpp", "#include \"def.h\"\n#include \"call.h\"\nstatic int b=CALL(1L);\n"),
        ],
    );
    let ladder = report(&result);
    let [attempt] = rows(ladder, "repairs") else { panic!("{ladder:?}") };
    assert_eq!(get_str(attempt, "kind"), Some("old_spelling_alias"));
    assert!(get_str(attempt.get("insertion").unwrap(), "path").unwrap().ends_with("/b.h"));
    assert!(attempt.get("shadows").is_none());
    assert!(rows(ladder, "aliases").is_empty());
    assert_eq!(get_u64(&result, "alias_count"), Some(0));
}

#[test]
fn wp549_one_adl_forwarder_requests_both_selected_overloads() {
    let root = test_root("wp549-adl");
    let header = "namespace legacy { struct Arg {}; }\n\
                  namespace legacy { inline int choose(Arg,int){return 3;} }\n\
                  namespace legacy { inline int choose(Arg,long){return 4;} }\n";
    let result = run(
        &root,
        header,
        "static legacy::Arg a;\n#define ARG 1\n#include \"gen.inc\"\n",
        "static int value=choose(a,ARG);\n",
        "stay legacy::Arg\n",
        &[(
            "second.cpp",
            "#include \"def.h\"\nstatic legacy::Arg a;\n#define ARG 1L\n#include \"gen.inc\"\n",
        )],
    );
    both_targets(&root, &result, header, "forwarder");
    wp511_alias::verified_readers(&root, &result);
}

#[test]
fn wp549_one_extent_selecting_from_two_namespaces_keeps_multiple_targets() {
    let header = format!(
        "{}namespace legacy {{ namespace Alpha {{ inline int choose(int){{return 3;}} }} }}\n\
         namespace legacy {{ namespace Beta {{ inline int choose(long){{return 4;}} }} }}\n\
         namespace legacy {{ namespace Alpha {{ inline int keep(){{return 2;}} }} }}\n\
         namespace legacy {{ namespace Beta {{ inline int keep(){{return 1;}} }} }}\n",
        whole()
    );
    let generated = format!(
        "static {OLD}using namespace legacy::Alpha;\nusing namespace legacy::Beta;\nstatic int value=choose(ARG);\n"
    );
    let source = format!("#define ARG 1\n{DIRECTIVE}using namespace acme;\n");
    let other = format!("#include \"def.h\"\n#define ARG 1L\n{DIRECTIVE}using namespace acme;\n");
    let policy = format!("{STAY}stay legacy::Alpha::keep\nstay legacy::Beta::keep\n");
    let root = test_root("wp549-two-namespaces");
    // Leave room for a refuted co-location and both reserved controls
    // before the two hard pins are allowed to run.
    let result = run_with_limit(
        &root,
        "12",
        &header,
        &source,
        &generated,
        &policy,
        &[("second.cpp", &other)],
    );
    let ladder = report(&result);
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert!(rows(ladder, "aliases").is_empty());
    assert_eq!(rows(ladder, "pins").len(), 2);
    let repair = &rows(ladder, "repairs")[0];
    let lo = get_u64(repair, "lo").unwrap() as usize;
    let hi = get_u64(repair, "hi").unwrap() as usize;
    assert_eq!(&generated[lo..hi], "choose");
    let skipped = &rows(repair, "skipped")[2];
    assert_eq!(get_str(skipped, "kind"), Some("old_spelling_alias"));
    assert_eq!(get_str(skipped, "reason"), Some("multiple_targets"));
    assert!(!fs::read_to_string(root.join("final.patch")).unwrap().contains("::choose;"));
}

#[test]
fn wp514_an_import_can_clear_the_deferred_pin_in_another_reader() {
    // Each site needs its own first diagnostic under WP-510. Keep the
    // second reader from seeing the first failure in this same batch.
    let generated = format!(
        "#ifndef SECOND\nnamespace legacy {{\nAttributeSet a;\n}}\n#else\nAttributeSet b;\n#endif\n{OLD}"
    );
    let source = format!("{DIRECTIVE}using namespace acme;\n");
    let root = test_root("wp514-pinned-target");
    let other = format!("#include \"def.h\"\n#define SECOND\n{source}");
    let result = run(&root, &whole(), &source, &generated, STAY, &[("second.cpp", &other)]);
    accepted(&root, &result, 1);
    assert_eq!(get_u64(&result, "alias_served_site_count"), Some(1));
    let [row] = rows(&result, "alias_served_sites") else { panic!() };
    assert_eq!(get_str(row, "reason"), Some("rebuilt"));
    assert_eq!(get_u64(row, "alias"), Some(0));
    let site = row.get("site").unwrap();
    assert_eq!(get_str(site, "path"), root.join("src/gen.inc").to_str());
    let lo = generated.rfind("AttributeSet").unwrap() as u64;
    assert_eq!(get_u64(site, "lo"), Some(lo));
    assert_eq!(get_u64(site, "hi"), Some(lo + 12));
    assert_eq!(get_u64(&rows(&result, "rounds")[0], "movers"), Some(3));

    // Keep the same-batch pin control by placing the directive beyond
    // the editor's reach. The second use must then ask for an alias.
    let root = test_root("wp514-pinned-rebuilt");
    let generated = format!("using namespace legacy;\n{generated}");
    let source = "#include \"gen.inc\"\nusing namespace acme;\n";
    let other = format!("#include \"def.h\"\n#define SECOND\n{source}");
    let result = run(&root, &whole(), source, &generated, STAY, &[("second.cpp", &other)]);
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
