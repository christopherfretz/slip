//! WP-558. A directive can see an opening in an earlier include, never
//! one read later. Every reader judges the same physical replacement.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

pub(super) const BITS: &str = "namespace legacy { struct Bits { unsigned width; }; }\n";
pub(super) const HEADER: &str = "#include \"bits.h\"\nnamespace {\nusing namespace legacy;\ntemplate<class F> void each(unsigned n, F f) { f(Bits{n}); }\n}\n";
pub(super) const OLD: &str = "namespace legacy { int spare(); }\n";
pub(super) const INCLUDE: &str = "#include \"shared.h\"\n";
pub(super) const AFTER: &str = "#include \"shared.h\"\n#include \"dep/old.h\"\n";
pub(super) const BEFORE: &str = "#include \"dep/old.h\"\n#include \"shared.h\"\n";

// This second, pre-existing directive is after the read-only opening.
// It supplies the old view for the whole-nomination check in this file
// and scope, but cannot repair lookup at the first directive.
pub(super) fn with_later_directive() -> String {
    format!("{HEADER}#include \"dep/old.h\"\nnamespace {{ using namespace legacy; }}\n")
}

fn run(label: &str, header: &str, source: &str, old: &str, other: Option<&str>) -> (Value, String) {
    run_mode(label, header, source, old, other, &["--judged-control"])
}

// WP-560 adds a third form. Turning namespace anchors off pins the bare
// late-opening boundary of the original two forms.
fn run_mode(
    label: &str,
    header: &str,
    source: &str,
    old: &str,
    other: Option<&str>,
    options: &[&str],
) -> (Value, String) {
    let root = test_root(label);
    let mut files = vec![("bits.h", BITS), ("shared.h", header), ("dep/old.h", old)];
    if let Some(b) = other {
        files.push(("b.cpp", b));
    }
    let summary = run_with_options(&root, "20", source, "", &files, options);
    let control = report(&summary).get("judged_control").unwrap();
    assert_eq!(get_str(control, "stop"), Some("published"), "{control:?}");
    assert_eq!(get_field(&summary, "overlay"), control.get("control").unwrap().get("overlay"));
    assert!(rows(control, "failure_readers").is_empty());
    assert_eq!(rows(&summary, "units").len(), if other.is_some() { 2 } else { 1 });
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    (summary, patch)
}

fn new_only(summary: &Value, patch: &str) {
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{patch}");
    assert!(rows(summary, "frozen_observers").is_empty());
    assert!(patch.contains("+namespace acme { struct Bits"), "{patch}");
    assert_eq!(
        patch.lines().filter(|line| line.starts_with("+using namespace")).collect::<Vec<_>>(),
        ["+using namespace ::acme;"]
    );
    let ladder = report(summary);
    let control = ladder.get("judged_control").unwrap();
    assert_eq!(get_u64(control, "judgments"), Some(3));
    assert_eq!(control.get("withdrawal_trial"), Some(&Value::Null));
    let steps = rows(control, "units");
    assert_eq!(steps.len(), 2);
    for state in ["accepted", "withdrawn"] {
        assert_eq!(steps.iter().filter(|u| get_str(u, "state") == Some(state)).count(), 1);
    }
    assert!(control.get("directive_skips").is_none());
    let generations = rows(control, "generations");
    assert_eq!(rows(&generations[0], "rejected").len(), 1);
    assert!(rows(&generations[1], "rejected").is_empty());
    let site = rows(ladder, "sites")
        .iter()
        .find(|s| {
            get_u64(s, "rung") == Some(2) && get_str(s, "path").unwrap().ends_with("/shared.h")
        })
        .unwrap();
    assert_eq!(get_u64(site, "candidates"), Some(2));
    let failed = &rows(ladder, "blame")[1];
    assert!(rows(failed, "refutations").iter().any(|r| {
        get_str(r, "blame") == Some("edited")
            && r.get("target").and_then(|at| get_u64(at, "lo")) == get_u64(site, "lo")
    }));
}

#[test]
fn wp558_anonymous_header_loses_the_old_root_before_the_directive() {
    let (summary, patch) = run("wp558-late", &with_later_directive(), INCLUDE, OLD, None);
    new_only(&summary, &patch);
}

#[test]
fn wp558_a_later_directive_in_the_reader_cannot_repair_the_header() {
    // The template and its instantiation share the unnamed namespace,
    // but the later directive is at file scope in the reader.
    let source = format!(
        "{AFTER}using namespace legacy;\n\
         namespace {{\nunsigned w() {{ unsigned n = 0; each(1u, [&](Bits b) {{ n = b.width; }}); return n; }}\n}}\n\
         unsigned call() {{ return w(); }}\n"
    );
    let (summary, patch) = run_mode(
        "wp558-reader-directive",
        HEADER,
        &source,
        OLD,
        None,
        &["--judged-control", "--no-namespace-anchors"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    assert!(patch.is_empty(), "{patch}");
    let control = report(&summary).get("judged_control").unwrap();
    assert!(
        rows(control, "directive_skips").iter().any(|skip| {
            let site = skip.get("site").unwrap();
            get_str(skip, "reason") == Some("no_common_directive_form")
                && get_str(site, "path").unwrap().ends_with("/shared.h")
                && get_u64(site, "lo") == Some(HEADER.find("legacy;").unwrap() as u64)
        }),
        "{control:?}"
    );
}

#[test]
fn wp558_bare_late_opening_rejects_the_new_only_nomination() {
    // Parsing now succeeds, but the new directive omits the later
    // dependency from its whole-namespace reading. Verify still decides.
    for (name, header) in [
        ("wp558-bare", HEADER.into()),
        ("wp558-in-header", format!("{HEADER}#include \"dep/old.h\"\n")),
        ("wp558-rooted", HEADER.replace("namespace legacy;", "namespace ::legacy;")),
        ("wp558-named", HEADER.replace("namespace {", "namespace detail {")),
    ] {
        let main = if name == "wp558-in-header" { INCLUDE } else { AFTER };
        let (summary, patch) = run_mode(
            name,
            &header,
            main,
            OLD,
            None,
            &["--judged-control", "--no-namespace-anchors"],
        );
        rejected_nomination(&summary, &patch, 1);
    }
}

pub(super) fn no_anchor_trial(control: &Value) {
    let mut deltas = rows(control, "units").iter().flat_map(|unit| rows(unit, "deltas"));
    assert!(
        !deltas.any(|delta| get_str(delta, "repair") == Some("namespace_anchor")),
        "{control:?}"
    );
}

fn rejected_nomination(summary: &Value, patch: &str, readers: usize) {
    assert_eq!(get_u64(summary, "namespace_anchor_count"), Some(0));
    assert_eq!(summary.get("namespace_anchors"), Some(&Value::Bool(false)));
    assert_eq!(get_str(summary, "stop_reason"), Some("base_verified"));
    assert!(patch.is_empty());
    let ladder = report(summary);
    let control = ladder.get("judged_control").unwrap();
    no_anchor_trial(control);
    let [skip] = rows(control, "directive_skips") else { panic!("{control:?}") };
    assert_eq!(get_str(skip, "reason"), Some("no_common_directive_form"));
    let at = skip.get("site").unwrap();
    let refusals = rows(&rows(ladder, "blame")[2], "refutations");
    assert_eq!(refusals.len(), readers * 2);
    for (kind, side) in [("Removed", "pre"), ("Added", "post")] {
        let answers = refusals
            .iter()
            .filter(|r| {
                let ev = r.get("evidence").unwrap();
                r.get("target") == Some(at)
                    && get_str(ev, "kind") == Some(kind)
                    && get_str(ev.get(side).unwrap(), "node") == Some("using_directive")
            })
            .map(|r| get_str(r, "reader").unwrap())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(answers.len(), readers);
    }
}

#[test]
fn wp558_mixed_openings_alone_do_not_waive_a_reader_regression() {
    let (summary, patch) = run_mode(
        "wp558-no-common",
        HEADER,
        AFTER,
        OLD,
        Some(BEFORE),
        &["--judged-control", "--no-namespace-anchors"],
    );
    rejected_nomination(&summary, &patch, 2);
    let units = rows(report(&summary).get("judged_control").unwrap(), "units");
    assert!(
        units
            .iter()
            .any(|u| get_str(u, "state") == Some("refuted") && rows(u, "deltas").len() == 2)
    );
}

#[test]
fn wp558_no_old_opening_anywhere_needs_no_retry() {
    let (summary, patch) = run("wp558-no-old", HEADER, INCLUDE, OLD, None);
    assert!(patch.contains("+using namespace acme;"), "{patch}");
    assert_eq!(get_u64(&summary, "judge_rounds"), Some(1));
    assert!(rows(&summary, "frozen_observers").is_empty());
}

#[test]
fn wp558_readonly_opening_before_the_header_keeps_both_views() {
    let source = format!("{BEFORE}int f(){{return spare();}}\n");
    let (summary, patch) = run("wp558-early", HEADER, &source, OLD, None);
    assert!(patch.contains("+using namespace legacy; using namespace ::acme;"), "{patch}");
    assert!(patch.contains("+namespace acme { struct Bits"), "{patch}");
    assert_eq!(get_u64(&summary, "judge_rounds"), Some(1));
    assert!(rows(&summary, "frozen_observers").is_empty());
}

#[test]
fn wp558_shared_header_retires_the_extra_insertion_with_the_new_name() {
    let (summary, patch) = run(
        "wp558-shared",
        &with_later_directive(),
        INCLUDE,
        &format!("#pragma once\n{OLD}"),
        Some(BEFORE),
    );
    new_only(&summary, &patch);
    let units = rows(report(&summary).get("judged_control").unwrap(), "units");
    assert!(units.iter().any(|u| rows(u, "deltas").len() == 2));
}

fn conflict(label: &str, old: &str, use_old: &str) {
    let source = format!("{BEFORE}{use_old}\n");
    let (summary, patch) = run(label, HEADER, AFTER, old, Some(&source));
    old_view_in_use(&summary, &patch);
}

fn old_view_in_use(summary: &Value, patch: &str) {
    let control = report(summary).get("judged_control").unwrap();
    no_anchor_trial(control);
    let [skip] = rows(control, "directive_skips") else { panic!("{control:?}") };
    assert_eq!(get_str(skip, "reason"), Some("old_directive_view_in_use"));
    let site = skip.get("site").unwrap();
    assert!(get_str(site, "path").unwrap().ends_with("/shared.h"));
    assert_eq!(get_u64(site, "lo"), Some(HEADER.find("legacy;").unwrap() as u64));
    assert_eq!(rows(control, "units").len(), 1, "no new-only trial");
    assert_eq!(get_str(summary, "stop_reason"), Some("base_verified"));
    assert!(patch.is_empty(), "{patch}");
}

#[test]
fn wp558_shared_header_cannot_drop_a_reader_selected_old_name() {
    conflict("wp558-needed", OLD, "int f(){return spare();}");
}

#[test]
fn wp558_template_selection_and_adl_competitor_keep_the_old_view() {
    conflict(
        "wp558-template",
        "namespace legacy { int spare(int); }\n",
        "template<class T> int f(T x){return spare(x);}\nint g(){return f(1);}",
    );
    conflict(
        "wp558-adl",
        "namespace args { struct T {}; int spare(T,...); }\nnamespace legacy { int spare(args::T,int); }\n",
        "template<class T> int f(T x){return spare(x,1);}\nint g(){return f(args::T{});}",
    );
}

// The first directive supplies the old overload between the include
// and the second directive. The second cannot participate in that lookup.
fn overload_between_directives(label: &str, lookup: &str, call: &str) {
    let header = format!(
        "{HEADER}long spare(long);\n#include \"dep/old.h\"\n{lookup}\n\
         namespace {{ using namespace legacy; }}\n"
    );
    let old = "namespace legacy { int spare(int); }\n";
    let source = format!("{INCLUDE}long q() {{ return {call}; }}\n");
    let (summary, patch) = run(label, &header, &source, old, None);
    old_view_in_use(&summary, &patch);
}

#[test]
fn wp558_a_selected_old_overload_keeps_the_first_directive() {
    // Removing the view would silently select the global spare(long).
    overload_between_directives(
        "wp558-old-selected",
        "inline long pick() { return spare(1); }",
        "pick()",
    );
}

#[test]
fn wp558_an_old_overload_found_but_not_selected_keeps_the_first_directive() {
    // The long argument selects the global overload. Lookup still found
    // the old candidate through this directive.
    overload_between_directives(
        "wp558-old-found",
        "inline long pick() { return spare(1L); }",
        "pick()",
    );
}

#[test]
fn wp558_template_definition_lookup_keeps_the_first_directive() {
    overload_between_directives(
        "wp558-template-lookup",
        "template<class T> long tpick(T t) { return spare(t); }",
        "tpick(1)",
    );
}

#[test]
fn wp558_uninstantiated_definitions_keep_the_first_directive() {
    for (label, lookup) in [
        ("wp558-dependent", "template<class T> long tpick(T t) { return spare(t); }"),
        (
            "wp558-dependent-member",
            "template<class T> struct Pick { long get(T t) { return spare(t); } };",
        ),
    ] {
        overload_between_directives(label, lookup, "0");
    }
}

#[test]
fn wp558_operator_lookup_keeps_the_first_directive() {
    // Without the old view, the global overload can win silently.
    let old = "struct G;\nnamespace legacy { int operator+(const G&, int); }\n";
    let template = "template<class T> long tadd(T t) { return t + 1; }";
    for (label, lookup, call) in [
        ("wp558-op", "inline long add(G g) { return g + 1; }", "add(g)"),
        ("wp558-op-inst", template, "tadd(g)"),
        ("wp558-op-def", template, "0"),
    ] {
        let header = format!(
            "{HEADER}struct G {{}};\nlong operator+(G, long);\n#include \"dep/old.h\"\n\
             {lookup}\nnamespace {{ using namespace legacy; }}\n"
        );
        let source = format!("{INCLUDE}long q() {{ G g; return {call}; }}\n");
        let (summary, patch) = run(label, &header, &source, old, None);
        old_view_in_use(&summary, &patch);
    }
}

#[test]
fn wp558_an_enumerator_keeps_the_old_view() {
    conflict(
        "wp558-enum",
        "namespace legacy { enum { kSpare = 3 }; }\n",
        "int f() { return kSpare; }",
    );
}

#[test]
fn wp558_a_macro_declared_function_keeps_the_old_view() {
    conflict(
        "wp558-macro",
        "#define DECL int spare();\nnamespace legacy { DECL }\n",
        "int f() { return spare(); }",
    );
}

#[test]
fn wp558_a_typedef_keeps_the_old_view() {
    conflict("wp558-typedef", "namespace legacy { typedef int Spare; }\n", "Spare f();");
}

#[test]
fn wp558_a_nested_namespace_qualifier_keeps_the_old_view() {
    conflict(
        "wp558-nested",
        "namespace legacy { namespace detail { int spare(); } }\n",
        "int f() { return detail::spare(); }",
    );
}

#[test]
fn wp558_alias_and_using_declaration_have_their_own_paths() {
    let alias = HEADER
        .replace("using namespace legacy;", "namespace L = legacy;")
        .replace("f(Bits", "f(L::Bits");
    let (summary, patch) = run("wp558-alias", &alias, AFTER, OLD, None);
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    assert!(patch.is_empty());
    assert_eq!(get_u64(&summary, "judge_rounds"), Some(2));
    let using = HEADER.replace("using namespace legacy;", "using legacy::Bits;");
    let (summary, patch) = run("wp558-using", &using, AFTER, OLD, None);
    assert_eq!(get_u64(&summary, "judge_rounds"), Some(1));
    assert!(patch.contains("+using acme::Bits;"), "{patch}");
    assert!(!patch.contains("using namespace"));
}
