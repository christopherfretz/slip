//! WP-500. Check the actual bytes of nomination trials and the published image.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const SPARE: &str = "namespace legacy {int spare(){return 42;}}\n";

fn published(root: &Path, summary: &Value, files: &[&str]) -> String {
    assert_eq!(summary.get("closed_world"), Some(&Value::Bool(false)));
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"));
    assert!(rows(summary, "frozen_observers").is_empty());
    let gate = rows(summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert_eq!(get_u64(gate, "unverified"), Some(0));
    assert_eq!(rows(summary, "units").len(), files.len());
    assert!(rows(gate, "missing").is_empty() && rows(gate, "rejected").is_empty());
    let last = rows(report(summary), "blame").last().unwrap();
    assert!(rows(last, "refutations").is_empty());
    assert_eq!(last.get("overlay"), summary.get("overlay"));
    assert_eq!(last.get("verify_round"), gate.get("verify_round"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    wp343_compile_image(
        "wp500-directives",
        &root.join("src"),
        &root.join("vfs.json"),
        files,
        &patch,
    );
    patch
}

#[test]
fn wp500_unqualified_calls_reach_a_mover_and_a_stayer_in_the_same_namespace() {
    let root = test_root("wp500-staying-name");
    let source = "#include \"inner.h\"\nusing namespace legacy;\nusing namespace legacy::inner;\nint bad() { return moving() + keep(); }\n";
    let header = "namespace legacy { namespace inner { inline int moving(){return 4;} inline int keep(){return 5;} } }\n";
    let summary = run_with_options(
        &root,
        "10",
        source,
        "stay legacy::inner::keep\n",
        &[("inner.h", header), ("c.cpp", SPARE)],
        &["--site-ladders"],
    );
    let patch = published(&root, &summary, &["m.cpp", "c.cpp"]);
    assert!(
        patch.contains("+using namespace legacy::inner; using namespace ::acme::inner;"),
        "{patch}"
    );
    let ladder = report(&summary);
    assert_eq!(rows(ladder, "blame").len(), 1);
    let end = source.find("legacy::inner;").unwrap() + "legacy::inner;".len();
    assert!(rows(ladder, "sites").iter().any(|s| {
        get_str(s, "path").unwrap().ends_with("/m.cpp")
            && get_u64(s, "lo") == Some(end as u64)
            && get_str(s, "slot") == Some("After/2")
            && get_u64(s, "rung") == Some(1)
    }));
    let vfs = root.join("vfs.json");
    assert_image_contains(
        &vfs,
        "inner.h",
        "namespace acme { namespace inner { inline int moving()",
    );
    assert_image_contains(
        &vfs,
        "inner.h",
        "namespace legacy { namespace inner { inline int keep()",
    );
    assert_image_contains(&vfs, "m.cpp", "return moving() + keep();");
}

/// The existing acme nomination makes the bare name ambiguous only after
/// the move. The diagnostic must offer both visible views in source order.
#[test]
fn wp500_bare_directive_retries_staying_then_moved_at_rung_one() {
    let root = test_root("wp500-bare");
    let source = r#"namespace acme { struct Box {}; }
using namespace acme;
#include "inner.h"
using namespace legacy;
using namespace inner2;
int x=keep();
"#;
    let header = "namespace legacy { namespace inner2 { inline int moving(){return 4;} inline int keep(){return 5;} } }\n";
    let summary = run_with_options(
        &root,
        "10",
        source,
        "stay legacy::inner2::keep\n",
        &[("inner.h", header)],
        &["--site-ladders"],
    );
    let ladder = report(&summary);
    let [first, _] = rows(ladder, "blame") else { panic!("one retry: {ladder:?}") };
    let lo = source.find("inner2;").unwrap() as u64;
    assert!(rows(first, "refutations").iter().any(|r| {
        let at = r.get("target").unwrap();
        get_str(r, "reason") == Some("diagnostic")
            && get_str(r, "blame") == Some("unedited")
            && get_u64(at, "lo") == Some(lo)
            && get_u64(at, "hi") == Some(lo + 6)
            && get_str(r.get("evidence").unwrap(), "message")
                == Some("reference to 'inner2' is ambiguous")
    }));
    assert!(rows(ladder, "sites").iter().any(|s| {
        get_str(s, "path").unwrap().ends_with("/m.cpp")
            && get_u64(s, "lo") == Some(lo)
            && get_u64(s, "rung") == Some(1)
    }));
    let patch = published(&root, &summary, &["m.cpp"]);
    assert!(
        patch.contains("+using namespace ::legacy::inner2; using namespace ::acme::inner2;\n"),
        "{patch}"
    );
}

/// In m.cpp the first staying opening follows the directive. Trying
/// `::acme` makes `choice` ambiguous there and fails to name a namespace in
/// b.cpp. Neither reader supplies the R1 pair needed to try the guard.
#[test]
fn wp500_diagnostic_without_a_split_pair_skips_the_late_opening_guard() {
    let root = test_root("wp500-no-guard");
    let shared = "using namespace legacy;\nnamespace legacy { inline int hold(){return 7;} }\n";
    let summary = run_with_options(
        &root,
        "10",
        "#include \"move.h\"\n#include \"shared.h\"\nint choice(double); int x=choice(1.5);\n",
        "stay legacy::hold\nstay legacy::fixed\n",
        &[
            (
                "move.h",
                "namespace legacy { int moving(); }\nnamespace acme { int choice(double); }\n",
            ),
            ("shared.h", shared),
            ("b.cpp", "namespace legacy { int fixed(); }\n#include \"shared.h\"\n"),
            ("c.cpp", SPARE),
        ],
        &["--site-ladders"],
    );
    let ladder = report(&summary);
    let at = shared.find("legacy;").unwrap() as u64;
    let site = rows(ladder, "sites")
        .iter()
        .find(|s| {
            get_str(s, "path").unwrap().ends_with("/shared.h") && get_u64(s, "lo") == Some(at)
        })
        .unwrap();
    assert_eq!(get_u64(site, "candidates"), Some(2));
    let passes = rows(ladder, "blame");
    let trial = rows(&passes[1], "refutations");
    assert!(trial.iter().all(|r| get_str(r, "reason") == Some("diagnostic")));
    assert!(trial.iter().any(|r| {
        get_str(r, "blame") == Some("edited")
            && get_u64(r.get("target").unwrap(), "lo") == Some(at)
            && get_str(r.get("evidence").unwrap(), "message") == Some("expected namespace name")
    }));
    // The next judgment must be the original directive with the WP-518
    // anchor. A late guard would also disappear from the final rung if it
    // were tried and then withdrawn, so check the entire trial sequence.
    assert_eq!(passes.len(), 3);
    let [refuted] = rows(site, "refutations") else { panic!() };
    assert_eq!(refuted.get("verify_round"), passes[1].get("verify_round"));
    assert_eq!(get_u64(refuted, "rung"), Some(1));
    let elements = rows(ladder, "elements");
    let [retarget, anchor, _] = elements else { panic!("{elements:?}") };
    assert_eq!(get_str(retarget, "kind"), Some("directive_retarget"));
    assert_eq!(get_str(retarget, "state"), Some("reverted"));
    assert_eq!(retarget.get("verify_round"), passes[0].get("verify_round"));
    assert_eq!(get_str(anchor, "kind"), Some("namespace_anchor"));
    assert_eq!(get_str(anchor, "state"), Some("accepted"));
    assert_eq!(anchor.get("origin"), retarget.get("origin"));
    assert_eq!(anchor.get("verify_round"), passes[1].get("verify_round"));
    assert!(!elements.iter().any(|e| get_str(e, "kind") == Some("directive_pair")));
    assert_eq!(get_u64(site, "rung"), Some(0));
    assert_eq!(get_u64(ladder, "guard_count"), Some(0));
    let patch = published(&root, &summary, &["m.cpp", "b.cpp", "c.cpp"]);
    assert!(patch.contains("+namespace acme {int spare()"), "{patch}");
    assert!(patch.contains("+namespace acme { int moving(); }"), "{patch}");
    assert!(patch.contains("+namespace legacy {} using namespace legacy;"), "{patch}");
}
