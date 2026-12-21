//! WP-517. A trial can be rejected even when its requester first appeared
//! in a follow-on diagnostic. Compare the published image with a policy stay.
use super::wp438_judge::run_configured;
use super::wp463_ladders::{report, rows};
use super::*;

fn ambiguous_image(reverse: bool, stay: bool) -> String {
    let root = test_root("wp517-ambiguity");
    let header = "namespace acme { int Name(double); }\n\
                  namespace legacy { inline int Name(int){return 1;} }\n\
                  namespace legacy { inline int other(){return 4;} }\n";
    let source = "#include \"def.h\"\nusing namespace legacy;\n#include \"gen.inc\"\nusing namespace acme;\n";
    let other =
        "#include \"def.h\"\nint Name(double); using namespace legacy; int result=Name(0.4);\n";
    let generated = root.join("src/gen.inc");
    let result = run_configured(
        &root,
        "5",
        source,
        if stay { "stay legacy::Name\n" } else { "" },
        &[("def.h", header), ("gen.inc", "int value=Name(42);\n"), ("third.cpp", other)],
        &["--site-ladders", "--rebuilt", generated.to_str().unwrap()],
        |db| {
            if reverse {
                write_cdb(
                    db.parent().unwrap(),
                    oracle::oracle().as_command_word(),
                    &["third.cpp", "m.cpp"],
                );
            }
        },
    );
    let ladder = report(&result);
    let blame = rows(ladder, "blame");
    if stay {
        assert!(rows(ladder, "pins").is_empty());
    } else {
        assert_eq!(get_str(&rows(ladder, "repairs")[0], "kind"), Some("old_spelling_alias"));
        assert!(rows(&blame[1], "refutations").iter().any(|r| {
            get_str(r.get("target").unwrap(), "path").is_some_and(|s| s.ends_with("/third.cpp"))
                && get_str(r.get("evidence").unwrap(), "message")
                    .is_some_and(|s| s.contains("ambiguous"))
        }));
        assert_eq!(rows(ladder, "pins").len(), 1);
        assert!((2..=5).contains(&get_u64(ladder, "judge_rounds").unwrap()));
    }
    assert!(rows(ladder, "aliases").is_empty());
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert!(rows(&result, "frozen_observers").is_empty());
    assert!(get_str(&result, "overlay").is_some());
    assert_eq!(blame.last().unwrap().get("overlay"), result.get("overlay"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { inline int other(){return 4;} }"), "{patch}");
    assert!(!patch.lines().any(|s| s.starts_with('+') && s.contains("Name")));
    wp343_compile_image(
        "wp517-ambiguity",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "third.cpp"],
        &patch,
    );
    patch
}

pub(super) fn ambiguity(reverse: bool) {
    let expected = ambiguous_image(reverse, true);
    assert_eq!(ambiguous_image(reverse, false), expected);
}

#[test]
fn wp517_reversed_ambiguity_matches_the_pre_pinned_image() {
    ambiguity(true);
}
