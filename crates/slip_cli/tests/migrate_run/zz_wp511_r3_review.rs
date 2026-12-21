//! Review probe (round 3): what the published report says about an
//! old_spelling_alias that pass 2 banked and the final replay discarded.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::rows;
use super::*;

fn replay_fixture(name: &str) -> (case_scratch::Scratch, Value) {
    let root = test_root(name);
    let declared = root.join("declared");
    let rebuilt = root.join("src/gen.inc");
    let wrap = "namespace acme { using S=int; }\n\
                namespace legacy { struct S; int other(){return 0;} }\n\
                int main(){return legacy::other();}\n";
    let reader = |shadow: &str, with_gen: bool| {
        let inc = if with_gen { "#include \"gen.inc\"\n" } else { "" };
        format!(
            "#include \"defs.h\"\nnamespace legacy {{ inline int* h(){{return nullptr;}} }}\n\
             namespace sub {{ namespace acme {{{shadow}}}\n#include \"shared.h\"\n}}\n{inc}"
        )
    };
    let main = reader("", true);
    let second = reader("int h();", false);
    let result = run_with_options(
        &root,
        "5",
        &main,
        "",
        &[
            ("b.cpp", &second),
            ("defs.h", "namespace legacy { template<class T> int f(T*){return 0;} }\n"),
            (
                "shared.h",
                "#define FUN f\nstatic int use(){using namespace legacy; return FUN(legacy::h());}\n",
            ),
            ("gen.inc", "int gen_use(){return legacy::f((int*)0);}\n"),
            ("replay.cpp", wrap),
        ],
        &[
            "--site-ladders",
            "--passes",
            "2",
            "--rebuilt",
            rebuilt.to_str().unwrap(),
            "--declared",
            declared.to_str().unwrap(),
        ],
    );
    (root, result)
}

/// Dumps the parts of the summary that describe aliases, passes and the
/// replay, to the file named by ZZ_DUMP when set.
#[test]
fn zz_wp511_r3_dump_replayed_alias_report() {
    let (_root, result) = replay_fixture("zz-wp511-r3-dump");
    let mut out = String::new();
    for (i, round) in rows(&result, "rounds").iter().enumerate() {
        let ladders = round.get("site_ladders");
        out.push_str(&format!(
            "round {i}: publication={} aliases={:?}\n",
            round.get("publication").is_some(),
            ladders.and_then(|l| l.get("aliases")),
        ));
    }
    out.push_str(&format!("passes={:?}\n", result.get("passes")));
    out.push_str(&format!("replays={:?}\n", result.get("replays")));
    out.push_str(&format!("alias_count={:?}\n", get_u64(&result, "alias_count")));
    out.push_str(&format!("created_units={:?}\n", result.get("created_units")));
    if let Some(path) = std::env::var_os("ZZ_DUMP") {
        fs::write(path, &out).unwrap();
    }
    eprintln!("{out}");
    // What the coordinator asked after round 2: the alias that the replay
    // discarded is absent from the report. The last round record carries the
    // publication (its edits and edit set are rewritten to the published set),
    // so its alias list must not name an insertion the published image lacks.
    let rounds = rows(&result, "rounds");
    let last = rounds.last().unwrap();
    assert!(last.get("publication").is_some());
    assert_eq!(get_u64(&result, "alias_count"), Some(0));
    let listed = rows(last.get("site_ladders").unwrap(), "aliases");
    assert!(
        listed.is_empty(),
        "the publishing round lists an alias the replay dropped: {listed:?}"
    );
}
