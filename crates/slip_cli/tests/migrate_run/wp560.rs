//! WP-560. The old root can open in a read-only dependency after use.
//! The first two proposals must be judged before adding an empty opening.
use super::wp463_ladders::{report, rows};
use super::wp558::{
    AFTER, BEFORE, BITS, HEADER, INCLUDE, OLD, no_anchor_trial, with_later_directive,
};
use super::*;

fn run(label: &str, header: &str, order: &[&str], nested: bool) -> (Value, String) {
    let root = test_root(label);
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    let ns = if nested { "outer::legacy" } else { "legacy" };
    let to = if nested { "outer::acme" } else { "acme" };
    fs::write(src.join("bits.h"), BITS.replace("legacy", ns)).unwrap();
    fs::write(src.join("shared.h"), header).unwrap();
    fs::write(dep.join("old.h"), OLD.replace("legacy", ns)).unwrap();
    fs::write(src.join("m.cpp"), AFTER).unwrap();
    if order.contains(&"b.cpp") {
        fs::write(src.join("b.cpp"), BEFORE).unwrap();
    }
    let db = write_cdb(&src, oracle::oracle().as_command_word(), order);
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        ns,
        "--to",
        to,
        "-j",
        "1",
        "--judged-control",
        "--judge-rounds",
        "20",
    ]);
    let summary = root.join("summary.json");
    let vfs = root.join("vfs.json");
    let patch = root.join("final.patch");
    let policy = root.join("policy");
    fs::write(&policy, "").unwrap();
    for (flag, file) in [
        ("--db", &db),
        ("--policy", &policy),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &root.join("store")),
        ("--relative-to", &src),
        ("--summary", &summary),
        ("--vfs", &vfs),
        ("--patch", &patch),
    ] {
        args.extend([flag.into(), file.as_os_str().into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let result = json::parse(&fs::read(summary).unwrap()).unwrap();
    let patch = fs::read_to_string(patch).unwrap();
    wp343_compile_image("wp560", &src, &vfs, order, &patch);
    (result, patch)
}

fn published(result: &Value, patch: &str, count: u64) {
    assert_eq!(get_str(result, "stop_reason"), Some("refusal_free"), "{patch}");
    assert_eq!(get_u64(result, "pins_added"), Some(0));
    assert!(rows(result, "frozen_observers").is_empty());
    assert_eq!(get_u64(result, "namespace_anchor_count"), Some(count));
    assert_eq!(rows(result, "namespace_anchor_residue").len() as u64, count);
    let ladder = report(result);
    let control = ladder.get("judged_control").unwrap();
    assert_eq!(get_str(control, "stop"), Some("published"));
    assert_eq!(get_u64(control, "judgments"), Some(4));
    assert!(control.get("directive_skips").is_none());
    assert_eq!(control.get("withdrawal_trial"), Some(&Value::Null));
    let generations = rows(control, "generations");
    assert_eq!(generations.len(), 3);
    let mut openings = 0;
    for unit in rows(control, "units") {
        let deltas = rows(unit, "deltas");
        let added =
            deltas.iter().filter(|d| get_str(d, "repair") == Some("namespace_anchor")).count();
        if added == 0 {
            continue;
        }
        openings += added as u64;
        assert_eq!(get_str(unit, "state"), Some("accepted"));
        assert!(deltas.iter().any(|d| get_str(d, "kind") == Some("step")));
        let id = unit.get("id").unwrap();
        for (i, generation) in generations.iter().enumerate() {
            assert_eq!(rows(generation, "proposed").contains(id), i == 2);
        }
    }
    assert_eq!(openings, count);
    let blame = rows(ladder, "blame");
    assert_eq!(blame.len(), 4);
    for prior in &blame[..2] {
        assert!(
            rows(prior, "refutations").iter().any(|r| get_str(r, "reason") == Some("diagnostic"))
        );
    }
    for kind in ["Removed", "Added"] {
        assert!(
            rows(&blame[2], "refutations")
                .iter()
                .any(|r| get_str(r.get("evidence").unwrap(), "kind") == Some(kind))
        );
    }
    assert_eq!(blame[3].get("overlay"), result.get("overlay"));
    assert!(rows(&blame[3], "refutations").is_empty());
}

fn anchor(row: &Value, header: &str, first: &str, written: &str, ns: &str) {
    let slot = row.get("insertion").unwrap();
    assert_eq!(get_str(slot, "slot"), Some("Before/2"));
    assert!(get_str(slot, "path").unwrap().ends_with("/shared.h"));
    assert_eq!(get_u64(slot, "lo"), Some(header.find(first).unwrap() as u64));
    let at = row.get("origin").unwrap();
    assert_eq!(get_str(at, "path"), get_str(slot, "path"));
    assert_eq!(get_u64(at, "lo"), Some(header.find(written).unwrap() as u64));
    assert_eq!(get_str(row, "namespace"), Some(ns));
    assert_eq!(rows(row, "created").len(), ns.split("::").count());
}

#[test]
fn wp560_anonymous_header_keeps_both_nominations_after_two_refutations() {
    let (result, patch) = run("wp560-late", HEADER, &["m.cpp"], false);
    published(&result, &patch, 1);
    let row = &rows(&result, "namespace_anchor_residue")[0];
    anchor(row, HEADER, "namespace {", "legacy;", "legacy");
    assert_eq!(get_str(row, "text"), Some("namespace legacy {}"));
    assert!(
        patch.contains(
            "+namespace legacy {} namespace {\n+using namespace legacy; using namespace ::acme;\n"
        ),
        "{patch}"
    );
    assert_eq!(patch.matches("namespace legacy {}").count(), 1);
    assert!(patch.contains("+namespace acme { struct Bits"), "{patch}");
}

#[test]
fn wp560_outer_lexical_opening_precedes_named_nested_and_rooted_directives() {
    for (name, opening, written) in [
        ("named", "namespace detail {", "legacy"),
        ("nested", "namespace detail { namespace inner {", "::legacy"),
        ("compact", "namespace detail::inner {", "legacy"),
        ("rooted", "namespace {", "::legacy"),
        ("shadowed", "namespace detail { namespace legacy { struct Local {}; }", "::legacy"),
    ] {
        let mut header = HEADER
            .replace("namespace {", opening)
            .replace("namespace legacy;", &format!("namespace {written};"));
        if name == "nested" {
            header.push_str("}\n");
        }
        let (result, patch) = run(&format!("wp560-{name}"), &header, &["m.cpp"], false);
        published(&result, &patch, 1);
        anchor(
            &rows(&result, "namespace_anchor_residue")[0],
            &header,
            opening,
            &format!("{written};"),
            "legacy",
        );
        assert!(patch.contains(&format!("+namespace legacy {{}} {opening}")), "{patch}");
        assert!(
            patch.contains(&format!("+using namespace {written}; using namespace ::acme;")),
            "{patch}"
        );
    }
}

#[test]
fn wp560_qualified_nominee_reopens_the_full_path() {
    for (label, opening) in
        [("wp560-qualified", "namespace {"), ("wp560-qualified-named", "namespace detail {")]
    {
        let header = HEADER
            .replace("namespace {", opening)
            .replace("namespace legacy;", "namespace outer::legacy;");
        let (result, patch) = run(label, &header, &["m.cpp"], true);
        published(&result, &patch, 1);
        anchor(
            &rows(&result, "namespace_anchor_residue")[0],
            &header,
            opening,
            "outer::legacy;",
            "outer::legacy",
        );
        let prefix = "+namespace outer { namespace legacy {} } ";
        assert!(patch.contains(&format!("{prefix}{opening}")), "{patch}");
        assert!(
            patch.contains("+using namespace outer::legacy; using namespace ::outer::acme;"),
            "{patch}"
        );
    }
}

#[test]
fn wp560_mixed_readers_judge_one_patch_in_either_order() {
    let mut patches = Vec::new();
    for order in [["m.cpp", "b.cpp"], ["b.cpp", "m.cpp"]] {
        let (result, patch) = run("wp560-mixed", HEADER, &order, false);
        published(&result, &patch, 1);
        assert_eq!(rows(&result, "units").len(), 2);
        assert_eq!(patch.matches("using namespace ::acme;").count(), 1, "{patch}");
        assert_eq!(patch.matches("namespace legacy {}").count(), 1);
        patches.push(patch);
    }
    assert_eq!(patches[0], patches[1]);
}

#[test]
fn wp560_two_lexical_openings_in_one_header_are_both_listed() {
    let header =
        format!("{HEADER}namespace detail {{\nusing namespace legacy;\ninline Bits sample;\n}}\n");
    let (result, patch) = run("wp560-two", &header, &["m.cpp"], false);
    published(&result, &patch, 2);
    let anchors = rows(&result, "namespace_anchor_residue");
    anchor(&anchors[0], &header, "namespace {", "legacy;", "legacy");
    assert_eq!(get_u64(anchors[1].get("insertion").unwrap(), "lo"), Some(HEADER.len() as u64));
    assert_eq!(
        get_u64(anchors[1].get("origin").unwrap(), "lo"),
        Some(header.rfind("legacy;").unwrap() as u64)
    );
    assert_eq!(patch.matches("namespace legacy {}").count(), 2, "{patch}");
}

#[test]
fn wp560_an_unqualified_local_namespace_is_not_the_global_nominee() {
    let header = "#include \"bits.h\"\nnamespace detail { namespace legacy { struct Local {}; }\nusing namespace legacy;\ninline Local v; }\n";
    let (result, patch) = run("wp560-shadow", header, &["m.cpp"], false);
    assert_eq!(get_u64(&result, "namespace_anchor_count"), Some(0));
    assert!(patch.contains("+namespace acme { struct Bits"));
    assert!(!patch.contains("shared.h"), "{patch}");
}

#[test]
fn wp560_macro_directives_preserve_the_uneditable_reason() {
    for written in
        ["#define VIEW using namespace legacy;\nVIEW", "#define NAME legacy\nusing namespace NAME;"]
    {
        let header = HEADER.replace("using namespace legacy;", written);
        let (result, patch) = run("wp560-macro", &header, &["m.cpp"], false);
        assert_eq!(get_u64(&result, "namespace_anchor_count"), Some(0));
        assert!(!patch.contains("namespace legacy {}"));
        let control = report(&result).get("judged_control").unwrap();
        no_anchor_trial(control);
        assert!(
            rows(control, "directive_skips")
                .iter()
                .any(|r| get_str(r, "reason") == Some("uneditable"))
        );
    }
}

#[test]
fn wp560_no_extra_opening_for_a_passing_directive() {
    for (name, header, round) in
        [("wp560-none", HEADER.to_owned(), 1), ("wp560-second", with_later_directive(), 3)]
    {
        let root = test_root(name);
        let result = wp438_judge::run_with_options(
            &root,
            "20",
            INCLUDE,
            "",
            &[("bits.h", BITS), ("shared.h", &header), ("dep/old.h", OLD)],
            &["--judged-control"],
        );
        assert_eq!(get_u64(&result, "judge_rounds"), Some(round));
        assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
        assert_eq!(get_u64(&result, "namespace_anchor_count"), Some(0));
        let control = report(&result).get("judged_control").unwrap();
        no_anchor_trial(control);
    }
}

#[test]
fn wp560_an_outer_opening_in_an_includer_supplies_no_anchor() {
    let root = test_root("wp560-no-token");
    let source =
        "#include \"bits.h\"\nnamespace {\n#include \"shared.h\"\n}\n#include \"dep/old.h\"\n";
    let header =
        "using namespace legacy;\ntemplate<class F> void each(unsigned n, F f) { f(Bits{n}); }\n";
    let result = wp438_judge::run_with_options(
        &root,
        "20",
        source,
        "",
        &[("bits.h", BITS), ("shared.h", header), ("dep/old.h", OLD)],
        &["--judged-control"],
    );
    assert_eq!(get_u64(&result, "namespace_anchor_count"), Some(0));
    assert_eq!(get_str(&result, "stop_reason"), Some("base_verified"));
    let control = report(&result).get("judged_control").unwrap();
    no_anchor_trial(control);
}
