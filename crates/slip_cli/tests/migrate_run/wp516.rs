//! Mapped keys are checked against an independent parse of the pre-image.
use super::wp463_ladders::{report, rows};
use super::wp515::trial;
use super::*;
use slip_digest::{Input, ReadOnly, records::records};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::keys::{KeyKind, RuleTable};
use std::collections::BTreeSet;

const MOVED: &str = "namespace legacy {constexpr int choose(long){return 1;}}";
const RESIDENT: &str = "namespace acme {constexpr int choose(int){return 2;}}";

fn targets(header: &str) -> BTreeSet<String> {
    let files = [("test.cpp", header)];
    let snippet = Snippet { files: &files, main: "test.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let input = Input {
            ast: p.ast,
            sm: p.sm,
            subject_path: &|f| p.path(f).unwrap_or_default().as_bytes().to_vec(),
            inclusions: Some(p.inclusions()),
        };
        records(&input, &RuleTable::new(vec![]).unwrap(), ReadOnly::NO_FILE, &[], &[], &[])
            .unwrap()
            .into_iter()
            .filter(|r| matches!(r.kind, KeyKind::Function | KeyKind::FunctionTemplate))
            .map(|r| r.id.to_string())
            .collect()
    })
    .unwrap()
}

pub(super) fn check_trial(header: &str, attempt: &Value, count: usize) {
    check_requested(header, attempt, count, &BTreeSet::from([get_str(attempt, "entity").unwrap()]));
}

pub(super) fn check_requested(
    header: &str,
    attempt: &Value,
    count: usize,
    requested: &BTreeSet<&str>,
) {
    let shadows = rows(attempt, "shadows");
    assert_eq!(shadows.len(), count, "{attempt:?}");
    let keys = rows(attempt, "created");
    assert_eq!(keys.len(), count + 1);
    let mut actual = BTreeSet::new();
    for shadow in shadows {
        let target = get_str(shadow, "target").unwrap();
        assert!(actual.insert(target.to_owned()));
        assert_eq!(shadow.get("widening"), Some(&Value::Bool(!requested.contains(target))));
        assert!(keys[1..].contains(shadow.get("key").unwrap()));
    }
    assert_eq!(actual, targets(header));
}

#[test]
fn wp516_template_and_two_residents_list_each_actual_target() {
    for (tag, residents, count, calls) in [
        ("template", "namespace acme {template<class T> int choose(T){return 2;}}", 2, 1),
        (
            "three",
            "namespace acme {constexpr int choose(int){return 2;} int choose(char){return 3;}}",
            3,
            112,
        ),
    ] {
        let root = test_root(&format!("wp516-{tag}"));
        let header = format!("{residents}\n{MOVED}");
        let mut body = String::new();
        for i in 0..calls {
            writeln!(body, "int v{i}=choose(1L);").unwrap();
        }
        let result = trial(&root, &header, &body, &[]);
        let [alias] = rows(report(&result), "aliases") else { panic!("{result:?}") };
        check_trial(&header, alias, count);
        assert_eq!(rows(alias, "sites").len(), calls);
        assert_eq!(get_u64(&result, "created_rechecks"), Some(1));
        assert_eq!(get_u64(&result, "widening_count"), Some((count - 1) as u64));
        let stdout = fs::read_to_string(root.join("stdout")).unwrap();
        assert_eq!(stdout.matches("widening declaration=").count(), count - 1);
        for w in rows(&result, "widening") {
            let id = |name| get_str(w, name).unwrap();
            assert!(stdout.contains(&format!(
                "widening declaration={} shadow={} target={}",
                id("declaration"),
                id("shadow"),
                id("target")
            )));
        }
    }
}

#[test]
fn wp516_resident_using_lists_its_target_without_exempting_a_removal() {
    let header = format!(
        "namespace imported {{int choose(int){{return 3;}}}}\nnamespace acme {{using imported::choose;}}\n{MOVED}"
    );
    let root = test_root("wp516-resident-using");
    let result = trial(&root, &header, "int value=choose(1L);", &[]);
    let l = report(&result);
    let attempt = &rows(l, "repairs")[0];
    check_trial(&header, attempt, 2);
    assert!(rows(l, "aliases").is_empty());
    assert!(
        rows(wp515::judged_alias(l, attempt), "refutations")
            .iter()
            .filter_map(|r| r.get("evidence"))
            .any(|e| get_str(e, "kind") == Some("Removed")
                && e.get("pre").and_then(|p| get_str(p, "node")) == Some("using_shadow"))
    );
    assert!(
        !fs::read_to_string(root.join("final.patch")).unwrap().contains("using ::acme::choose;")
    );
}

#[test]
fn wp516_dependent_call_with_no_selection_still_refuses_a_wider_set() {
    let root = test_root("wp516-dependent");
    let header = format!("{RESIDENT}\n{MOVED}");
    let result = trial(
        &root,
        &header,
        "template<class T> int test(T t){return choose(t);} int v=choose(1L);",
        &[],
    );
    let l = report(&result);
    check_trial(&header, &rows(l, "repairs")[0], 2);
    assert_eq!(get_u64(&result, "created_rechecks"), Some(1));
    assert!(rows(l, "aliases").is_empty());
    assert_eq!(get_u64(&result, "widening_count"), Some(0));
    assert!(
        !fs::read_to_string(root.join("final.patch")).unwrap().contains("using ::acme::choose;")
    );
}

#[test]
fn wp516_banked_alias_reports_the_widening_in_the_published_image() {
    let root = test_root("wp516-bank");
    let overloads = format!("{RESIDENT}\n{MOVED}");
    let header = format!(
        "{overloads}\nnamespace legacy {{ namespace Intrinsic {{ inline int old(){{return 1;}} }} }}\nnamespace legacy {{ namespace Intrinsic {{ inline int moved(){{return 3;}} }} }}\nnamespace legacy {{ inline int other(){{return 4;}} }}\n"
    );
    let result = wp438_judge::run_with_options(
        &root,
        "5",
        "#include \"def.h\"\nusing namespace legacy;\n#include \"gen.inc\"\n",
        "stay legacy::Intrinsic::old\n",
        &[("def.h", &header), ("gen.inc", "int z=Intrinsic::old();\nint a=choose(1L);\n")],
        &[
            "--site-ladders",
            "--passes",
            "3",
            "--rebuilt",
            root.join("src/gen.inc").to_str().unwrap(),
            "--declared",
            root.join("declared").to_str().unwrap(),
        ],
    );
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_str(&rows(&result, "passes")[0], "state"), Some("banked"));
    assert_eq!(get_u64(&result, "alias_count"), Some(1));
    assert_eq!(get_u64(&result, "created_rechecks"), Some(1));
    let [alias] = rows(report(&result), "aliases") else { panic!() };
    check_trial(&overloads, alias, 2);
    let declared = Declared::from_bytes(&fs::read(root.join("declared")).unwrap()).unwrap();
    assert_eq!(declared.created().len(), 3);
    for key in rows(alias, "created") {
        assert!(declared.created().contains(&Digest::from_hex(key.as_str().unwrap()).unwrap()));
    }
    let resident = rows(alias, "shadows")
        .iter()
        .find(|s| s.get("widening") == Some(&Value::Bool(true)))
        .unwrap();
    assert_eq!(get_u64(&result, "widening_count"), Some(1));
    let [w] = rows(&result, "widening") else { panic!() };
    assert_eq!(w.get("declaration"), rows(alias, "created").first());
    assert_eq!(w.get("shadow"), resident.get("key"));
    assert_eq!(w.get("target"), resident.get("target"));
    let stdout = fs::read_to_string(root.join("stdout")).unwrap();
    let field = |name| get_str(w, name).unwrap();
    assert!(stdout.contains("widening_count=1"));
    assert_eq!(stdout.matches("widening declaration=").count(), 1);
    assert!(stdout.contains(&format!(
        "widening declaration={} shadow={} target={}",
        field("declaration"),
        field("shadow"),
        field("target")
    )));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(patch.matches("using ::acme::choose;").count(), 1);
    wp343_compile_image(
        "wp516-bank",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}
