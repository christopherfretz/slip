//! Review probes on the pass driver (head only).
use super::wp438_judge::run_with_options;
use super::zz_review_314_ladder_placement::{closed_ladder_run, closed_ladder_run_with};
use super::*;

#[test]
fn zz_review_314_closed_world_placement_passes_one_and_two() {
    for (label, extra) in [
        ("zz314-p1", &["--site-ladders", "--passes", "1"][..]),
        ("zz314-p2", &["--site-ladders", "--passes", "2"][..]),
    ] {
        let (status, stderr, patch) = closed_ladder_run(label, extra);
        assert_eq!(status, 0, "{label}: {stderr}");
        assert!(patch.contains("acme::move()"), "{label}: {patch}");
    }
}

const TEMPLATE: &str = "namespace legacy { template<class T> int f(T*){return 0;} }";
const SHARED: &str = "#define FUN ::legacy::f\nstatic int use(){return FUN(legacy::h());}\n";

fn shared(root: &Path) -> (Value, Vec<u8>) {
    let command = |decl: &str, shadow: &str| {
        format!(
            "{decl}\nnamespace legacy {{ inline int* h(){{return nullptr;}} }}\nnamespace sub {{ namespace acme {{{shadow}}}\n#include \"shared.h\"\n}}\n"
        )
    };
    let v = run_with_options(
        root,
        "4",
        &command(TEMPLATE, ""),
        "",
        &[("b.cpp", &command(TEMPLATE, " int h(); ")), ("shared.h", SHARED)],
        &["--site-ladders", "--passes", "2", "--assert-flatten-i4"],
    );
    (v, fs::read(root.join("final.patch")).unwrap())
}

fn strip(v: &Value) -> Value {
    match v {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .filter(|(k, _)| !k.contains("wall") && !k.contains("ns") && k != "phases" && !k.contains("peak") && !k.contains("cpu"))
                .map(|(k, v)| (k.clone(), strip(v)))
                .collect(),
        ),
        Value::Array(rows) => Value::Array(rows.iter().map(strip).collect()),
        other => other.clone(),
    }
}

/// Two runs of the same input publish the same bytes and list the same passes.
#[test]
fn zz_review_314_two_runs_are_deterministic() {
    let root = test_root("zz314-det");
    let (a, pa) = shared(&root);
    let (b, pb) = shared(&root);
    assert_eq!(pa, pb);
    for field in ["passes", "replays", "sweeps", "sweep_bound", "overlay", "stayer_census", "sides", "changed_files"] {
        let (x, y) = (a.get(field).map(strip), b.get(field).map(strip));
        assert_eq!(x, y, "{field}");
    }
}

#[test]
fn zz_review_314_qualified_passes_two() {
    let cond = "#if 1\ninline int together() { return 4; }\n\
    inline int guarded() { return 5; }\n#endif\ninline int later_hold() { return 6; }\n";
    let ((status, stderr, patch), qualified) =
        closed_ladder_run_with("zz314-qp2", &["--site-ladders", "--passes", "2"], cond);
    assert!(qualified);
    assert_eq!(status, 0, "{stderr}");
    let _ = patch;
}
