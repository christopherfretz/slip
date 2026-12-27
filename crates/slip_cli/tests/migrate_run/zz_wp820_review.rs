//! Review probes for WP-820 cut (b). They print what a run reports, and
//! hold the census and the shared helper to two claims of the text.
use super::wp463_ladders::{report, rows};
use super::wp571_split::{OPEN, Run, USER as SPLIT_USER, migrate_limited};
use super::wp636_stays::kept_by_the_ledger;
use super::*;

const JUDGED: &[&str] = &["--judged-control", "--closed-world"];
const ALONE: &str = "namespace legacy { int solo() { return 1; } struct Alone { int v; }; }
int n() { return legacy::solo() + legacy::Alone{2}.v; }\n";
const USER: &str = "#include \"h.h\"
int p() { return legacy::spare() + legacy::Extra{5}.v; }\n";

fn show(tag: &str, run: &Run) {
    let census = get_field(&run.summary, "stayer_census").unwrap();
    eprintln!("ZZ {tag} stop={} movers={:?}", run.stop(), run.side("movers").len());
    for key in ["by_rule", "pinned_by_class", "followers", "movers", "stayers"] {
        if let Some(v) = census.get(key) {
            eprintln!("ZZ {tag} {key}={v:?}");
        }
    }
    if let Some(list) = census.get("rows").and_then(Value::as_array) {
        for row in list {
            eprintln!(
                "ZZ {tag} row name={:?} rule={:?} cause={:?} follows={}",
                get_str(row, "name"),
                get_str(row, "rule"),
                get_str(row, "cause"),
                row.get("follows").is_some()
            );
        }
    }
    if let Some(c) = report(&run.summary).get("judged_control") {
        for hold in c.get("holds").and_then(Value::as_array).into_iter().flatten() {
            let names = |k: &str| {
                rows(hold, k)
                    .iter()
                    .map(|r| {
                        format!(
                            "{:?}:{:?}",
                            get_str(r, "name"),
                            get_str(r, "why").or(get_str(r, "edge"))
                        )
                    })
                    .collect::<Vec<_>>()
            };
            eprintln!("ZZ {tag} hold keys={:?} tied={:?}", names("keys"), names("tied"));
        }
        eprintln!("ZZ {tag} refused_stay={}", c.get("refused_stay").is_some());
    }
}

/// The program of the brief, with its alias of the namespace.
#[test]
fn zz_wp820_brief_census_program() {
    let h = "#pragma once
namespace legacy { inline int h() { return 2; } }
namespace legacy { inline int spare() { return 4; } }
namespace legacy { struct Extra { int v; }; }\n";
    let main = "#include \"h.h\"
namespace L = legacy;
namespace legacy { int mine() { return 0; } }
int n(); int p();
int main() { return L::h() + legacy::mine() + n() + p(); }\n";
    for standard in ["c++17", "c++20", "c++23"] {
        let tag = format!("zz-brief-census-{standard}");
        let flags = [&*format!("-std={standard}")];
        let extra = [("h.h", h), ("n.cpp", ALONE), ("p.cpp", USER)];
        let run = migrate_limited("40", &flags, &tag, main, &extra, "", JUDGED);
        show(&tag, &run);
    }
}

/// The program of the brief for a stay that the fold refuses.
#[test]
fn zz_wp820_brief_refused_stay_program() {
    let h = "#pragma once
struct Gl {};
namespace legacy { inline int h() { return 2; } struct F { friend Gl; int a = 0; }; }\n";
    let main = "#include \"h.h\"
namespace L = legacy;
int main() { return L::h(); }\n";
    for standard in ["c++17", "c++20", "c++23"] {
        let tag = format!("zz-brief-refused-{standard}");
        let flags = [&*format!("-std={standard}")];
        let run = migrate_limited("40", &flags, &tag, main, &[("h.h", h)], "", JUDGED);
        eprintln!("ZZ {tag} patch_empty={}", run.patch.is_empty());
        show(&tag, &run);
    }
}

/// A tied entity keeps the rule of the fold's own edge. Its `hold:tie` cause is
/// in its row and in no class of `pinned_by_class`.
#[test]
fn zz_wp820_a_tie_cause_is_in_no_class() {
    let tied = "struct Gl {};\n\
                namespace legacy { struct F { friend Gl; friend void f(); }; }\n";
    let main = format!(
        "{OPEN}#define BOTH(N) OPEN {{ }} namespace N {{ void f() {{}} }}\nBOTH(legacy)\n{tied}"
    );
    let tag = "zz-tie-c++20";
    let run = migrate_limited(
        "5",
        &["-std=c++20"],
        tag,
        &main,
        &[("b.cpp", SPLIT_USER)],
        "",
        &["--judged-control"],
    );
    show(tag, &run);
    let census = get_field(&run.summary, "stayer_census").unwrap();
    let list = rows(census, "rows");
    let friend = list.iter().find(|r| get_str(r, "name") == Some("legacy::F")).unwrap();
    assert_eq!(get_str(friend, "cause"), Some("hold:tie:other"));
    assert_eq!(get_str(friend, "rule"), Some("S7:dependent_to_primary"));
    let classes = get_field(census, "pinned_by_class").unwrap();
    assert!(classes.get("hold:tie:other").is_none(), "{census:?}");
}

/// Of several passes the census keeps what the published pass held. The shared
/// helper of WP-820 is asked about the same run.
#[test]
fn zz_wp820_a_run_with_passes_goes_through_the_helper() {
    let dep = "#pragma once
namespace legacy { constexpr int only() { return 1; } struct Only { int v = 1; int get() const { return v; } }; }
#define K() only()
#define TYPE() Only
";
    let main = "#include \"dep/dep.h\"
namespace legacy { int f() { return K(); } int g() { return 1; } }
int main() { return legacy::f() + legacy::g(); }\n";
    let tag = "zz-passes-c++20";
    let run = migrate_limited(
        "40",
        &["-std=c++20"],
        tag,
        main,
        &[("dep/dep.h", dep)],
        "",
        &["--judged-control", "--passes", "3"],
    );
    show(tag, &run);
    eprintln!("ZZ {tag} passes={:?}", run.summary.get("passes"));
    kept_by_the_ledger(&run.summary, &[]);
}
