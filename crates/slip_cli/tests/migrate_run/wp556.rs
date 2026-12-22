//! WP-556. A generated file is outside the compilation database. Check
//! both the field type and the constructor in the braced initializer.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;
use std::collections::BTreeMap;

const GENERATED: &str =
    "struct Entry { legacy::Label name; };\nEntry items[] = {{legacy::Label(\"cpu\")}};\n";

fn generated(root: &Path, limit: &str, disabled: bool) -> Value {
    let inc = root.join("src/gen.inc");
    let mut args = vec!["--judged-control", "--rebuilt", inc.to_str().unwrap()];
    if disabled {
        args.push("--no-old-spelling-aliases");
    }
    run_with_options(
        root,
        limit,
        "#include \"def.h\"\n#include \"gen.inc\"\n",
        "stay legacy::other\n",
        &[
            (
                "def.h",
                "namespace legacy { struct Label { Label(const char*) {} }; }\nnamespace legacy { int other(); }\n",
            ),
            ("gen.inc", GENERATED),
        ],
        &args,
    )
}

fn evidence(summary: &Value) -> &Value {
    let control = report(summary).get("judged_control").unwrap();
    let offers = control.get("site_offers").unwrap();
    let rounds = rows(offers, "rounds");
    assert_eq!(
        rounds.len() as u64,
        get_u64(control, "judgments").unwrap() + get_u64(control, "reader_retries").unwrap()
    );
    let mut counts = BTreeMap::<String, u64>::new();
    for round in rounds {
        for row in rows(round, "sites") {
            let replies = rows(row, "repairs");
            assert!(!replies.is_empty());
            for reply in replies {
                assert_ne!(reply.get("unit").is_some(), reply.get("reason").is_some());
                if let Some(reason) = get_str(reply, "reason") {
                    assert_ne!(reason, "unexplained");
                    *counts.entry(reason.into()).or_default() += 1;
                }
            }
        }
    }
    let summary = offers.get("by_reason").unwrap();
    for (why, count) in counts {
        assert_eq!(get_u64(summary, &why), Some(count));
    }
    offers
}

#[test]
fn wp556_generated_field_and_initializer_explain_the_old_spelling_offer() {
    for disabled in [false, true] {
        let root = test_root(&format!("wp556-gen-{disabled}"));
        let summary = generated(&root, "40", disabled);
        let offers = evidence(&summary);
        let first = &rows(offers, "rounds")[0];
        let observer = rows(&summary, "units")[0].get("observer");
        if disabled {
            // Without old-name records the carets are on Label, outside
            // the legacy token. Both diagnostics remain unlocated.
            let [row] = rows(first, "sites") else { panic!("{first:?}") };
            assert_eq!(row.get("reader"), observer);
            assert_eq!(row.get("site"), Some(&Value::Null));
            assert_eq!(get_u64(row, "unlocated_rows"), Some(2));
            let [reply] = rows(row, "repairs") else { panic!() };
            assert_eq!(get_str(reply, "reason"), Some("no_recorded_rejected_range"));
            assert_eq!(summary.get("overlay"), Some(&Value::Null));
            continue;
        }
        for (lo, _) in GENERATED.match_indices("legacy::Label") {
            let row = rows(first, "sites")
                .iter()
                .find(|row| {
                    let at = row.get("site").unwrap();
                    get_str(at, "path").is_some_and(|p| p.ends_with("/gen.inc"))
                        && get_u64(at, "lo") == Some(lo as u64)
                })
                .unwrap_or_else(|| panic!("{first:?}"));
            assert_eq!(row.get("reader"), observer);
            let alias = rows(row, "repairs")
                .iter()
                .find(|r| get_str(r, "kind") == Some("old_spelling_alias"))
                .unwrap_or_else(|| panic!("{row:?}"));
            let control = report(&summary).get("judged_control").unwrap();
            let [unit] = rows(control, "units") else { panic!("{control:?}") };
            assert_eq!(alias.get("unit"), unit.get("id"));
            assert_eq!(get_str(unit, "state"), Some("accepted"));
            assert_eq!(get_u64(&summary, "alias_count"), Some(1));
        }
    }
}

#[test]
fn wp556_the_budget_explains_a_control_without_a_trial() {
    let root = test_root("wp556-budget");
    let summary = generated(&root, "1", false);
    let offers = evidence(&summary);
    assert_eq!(rows(offers, "rounds").len(), 1);
    assert!(get_u64(offers.get("by_reason").unwrap(), "budget").unwrap() > 0);
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
}

#[test]
fn wp556_a_staying_overload_explains_why_the_generated_call_gets_no_import() {
    let root = test_root("wp556-stays");
    let inc = root.join("src/gen.inc");
    let summary = run_with_options(
        &root,
        "40",
        "#include \"def.h\"\n#include \"gen.inc\"\n",
        "stay legacy::Name(double)\n",
        &[
            (
                "def.h",
                "namespace acme { int Name(bool); }\nnamespace legacy { inline int Name(int){return 1;} }\nnamespace legacy { int Name(double); }\nnamespace legacy { inline int other(){return 4;} }\n",
            ),
            ("gen.inc", "int value=legacy::Name(true);"),
        ],
        &["--judged-control", "--rebuilt", inc.to_str().unwrap()],
    );
    let offers = evidence(&summary);
    let first = &rows(offers, "rounds")[0];
    let call = rows(first, "sites")
        .iter()
        .find(|r| {
            let at = r.get("site").unwrap();
            get_str(at, "path").is_some_and(|p| p.ends_with("/gen.inc"))
                && get_u64(at, "lo") == Some(10)
        })
        .unwrap_or_else(|| panic!("{first:?}"));
    assert!(
        rows(call, "repairs").iter().any(|r| get_str(r, "kind") == Some("old_spelling_alias")
            && get_str(r, "reason") == Some("same_name_stays")),
        "{call:?}"
    );
    assert_eq!(get_u64(&summary, "alias_count"), Some(0));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    assert!(!patch.contains("using ::acme::Name;"));
}
