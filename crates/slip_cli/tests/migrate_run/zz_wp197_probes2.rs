//! Review probes: later openings and mixed observers of a guarded nested pair.
use super::wp361_dir_residue::{round_sites, wp361_run_soft};
use super::{get_field, get_str, get_u64};
use slip_model::json::Value;

const RETAINED: &str =
    "#pragma once\nnamespace legacy::yaml { struct Node {}; void retained(); }\n";
/// A retained (read-only) later opening of the nested namespace.
const KEPT_LATE: &str = "#pragma once\nnamespace legacy { namespace yaml { int kept_late(); } }\n";

const IMPORTS: &str = "#include \"dep/yaml.h\"\nnamespace legacy { struct Moved {}; }\n\
                       using namespace legacy;\nusing namespace yaml;\nMoved *moved;\nNode *old;\n";

/// Runs the migration and returns (plan complete, refused in round 1, verify verdict).
fn outcome(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (bool, u64, Option<String>) {
    let (patch, verify, summary, clang) = wp361_run_soft(tag, files, tus, &[]);
    let refused = round_sites(&summary, 1, "directive_visibility_unknown");
    let verdict = get_str(&verify, "verdict").map(str::to_owned);
    let state = get_str(&summary, "plan_state").map(str::to_owned);
    let stop = get_str(&summary, "stop_reason").map(str::to_owned);
    let rounds = get_u64(&summary, "rounds_run");
    let groups: Vec<String> = match get_field(&verify, "findings").and_then(|f| get_field(f, "groups")) {
        Some(Value::Array(g)) => g.iter().filter_map(|g| get_str(g, "name")).map(str::to_owned).collect(),
        _ => Vec::new(),
    };
    eprintln!(
        "PROBE {tag}: state={state:?} stop={stop:?} rounds={rounds:?} refused_r1={refused} \
         verify={verdict:?} groups={groups:?} clang_fail={}",
        clang.len()
    );
    eprintln!("PROBE {tag}: clang={clang:?}");
    eprintln!("PROBE {tag}: patch=\n{patch}");
    assert!(clang.is_empty(), "{tag}: clang rejects the image: {clang:?}\n{patch}");
    let complete = state.as_deref() == Some("complete");
    (complete, refused, verdict)
}

fn assert_sound(tag: &str, (complete, _, verdict): (bool, u64, Option<String>)) {
    assert!(complete, "{tag}: plan did not complete");
    assert_ne!(verdict.as_deref(), Some("not_verified"), "{tag}: verify rejects the image");
}

/// Later reopening in the same TU: one moving opening, one retained opening
/// (read-only header) after the imports, plus a retained `yaml::` declarator head.
#[test]
fn zz_later_openings_same_tu_with_head() {
    let src = format!(
        "{IMPORTS}#include \"dep/late.h\"\nvoid yaml::retained() {{}}\n\
         namespace legacy {{ namespace yaml {{ int moves_late() {{ return kept_late(); }} }} }}\n\
         int r1 = moves_late() + kept_late();\n"
    );
    let tag = "zz-later-head";
    let o = outcome(tag, &[("dep/yaml.h", RETAINED), ("dep/late.h", KEPT_LATE), ("a.cpp", &src)], &["a.cpp"]);
    assert_sound(tag, o);
}

/// Same as above without a written `yaml::` head: the guard does not fire and
/// the stub is written; the moving and retained later openings must still resolve.
#[test]
fn zz_later_openings_same_tu_no_head() {
    let src = format!(
        "{IMPORTS}#include \"dep/late.h\"\n\
         namespace legacy {{ namespace yaml {{ int moves_late() {{ return kept_late(); }} }} }}\n\
         int r1 = moves_late() + kept_late();\n"
    );
    let tag = "zz-later-nohead";
    let o = outcome(tag, &[("dep/yaml.h", RETAINED), ("dep/late.h", KEPT_LATE), ("a.cpp", &src)], &["a.cpp"]);
    assert_sound(tag, o);
}

/// The moving reopening is in a later owned header, the retained one in a read-only header.
#[test]
fn zz_later_opening_in_header_with_head() {
    let late_h = "#pragma once\n#include \"dep/late.h\"\n\
                  namespace legacy { namespace yaml { inline int moves_late() { return kept_late(); } } }\n";
    let src = format!("{IMPORTS}#include \"late_owned.h\"\nvoid yaml::retained() {{}}\nint r1 = moves_late();\n");
    let tag = "zz-later-hdr";
    let o = outcome(
        tag,
        &[("dep/yaml.h", RETAINED), ("dep/late.h", KEPT_LATE), ("late_owned.h", late_h), ("a.cpp", &src)],
        &["a.cpp"],
    );
    assert_sound(tag, o);
}

/// Mixed observers of one header: a.cpp needs the new leg (reads a mover of the
/// nested namespace through the header's `using namespace yaml;`), b.cpp does not
/// but writes a retained `yaml::` declarator head. clang and verify on both.
#[test]
fn zz_mixed_observers_header_site() {
    let import_h = "#pragma once\n#include \"dep/yaml.h\"\nnamespace legacy { struct Moved {}; }\n\
                    using namespace legacy;\nusing namespace yaml;\n";
    let a = "#include \"import.h\"\nnamespace legacy::yaml { int new_leg() { return 3; } }\n\
             int needs = new_leg();\nMoved *m1;\n";
    let b = "#include \"import.h\"\nvoid yaml::retained() {}\nNode *n1;\nMoved *m2;\n";
    let tag = "zz-mixed";
    let o = outcome(
        tag,
        &[("dep/yaml.h", RETAINED), ("import.h", import_h), ("a.cpp", a), ("b.cpp", b)],
        &["a.cpp", "b.cpp"],
    );
    assert_sound(tag, o);
}

/// Mixed observers where the observer needing the new leg reads it through a
/// mover declared in another TU (no local opening), and the other has the head.
#[test]
fn zz_mixed_observers_remote_mover() {
    let import_h = "#pragma once\n#include \"dep/yaml.h\"\nnamespace legacy { struct Moved {}; }\n\
                    using namespace legacy;\nusing namespace yaml;\n";
    let movers_h = "#pragma once\nnamespace legacy::yaml { int remote(); }\n";
    let a = "#include \"import.h\"\n#include \"movers.h\"\nint needs = remote();\nMoved *m1;\n";
    let b = "#include \"import.h\"\nvoid yaml::retained() {}\nNode *n1;\n";
    let c = "#include \"movers.h\"\nnamespace legacy::yaml { int remote() { return 4; } }\n";
    let tag = "zz-mixed-remote";
    let o = outcome(
        tag,
        &[("dep/yaml.h", RETAINED), ("import.h", import_h), ("movers.h", movers_h), ("a.cpp", a), ("b.cpp", b), ("c.cpp", c)],
        &["a.cpp", "b.cpp", "c.cpp"],
    );
    assert_sound(tag, o);
}
