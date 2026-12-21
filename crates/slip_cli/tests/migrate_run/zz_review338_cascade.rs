//! Review probe (WP-500 item 3). Same fixture as
//! `wp500_a_withdrawal_can_reject_two_previously_clean_readers`: one judge
//! choice, so the directive pair cannot be tried and m.cpp is withdrawn.
//! The brief: a withdrawal whose recheck turns a parsing reader into a
//! failing one was not a repair. Either the dependent writes go in the same
//! step, or the withdrawal is not applied and the reader keeps its original
//! finding; a reader frozen by a cascade is named as such, with the event
//! that started it, not as `verify_rejected` alone.
use super::wp438_judge::run_with_options;
use super::*;

const SPLIT_WRITER: &str = r#"namespace legacy { int fixed(){return 5;} }
#include "lib.h"
#include "inner.h"
using namespace legacy;
using namespace legacy::inner;
namespace legacy { int both() { return 0; } }
int bad() { return moving()+fixed(); }
"#;
const SPLIT_INPUTS: [(&str, &str); 5] = [
    ("config.h", "#define OPEN namespace legacy { namespace inner {\n#define CLOSE } }\n"),
    (
        "inner.h",
        "#include \"config.h\"\nOPEN\nstatic_assert(true);\nCLOSE\n\
                 namespace legacy { namespace inner { inline int moving(){return 4;} } }\n",
    ),
    ("lib.h", "namespace legacy { int both(); int sibling(); }\n"),
    ("b.cpp", "#include \"lib.h\"\nnamespace legacy {int unrelated(){return both();}}\n"),
    (
        "c.cpp",
        "#include \"lib.h\"\nnamespace legacy {int extra(){return both();}}\n\
                 namespace legacy {int spare(){return 42;}}\n",
    ),
];

fn rows<'a>(object: &'a Value, name: &str) -> &'a [Value] {
    object.get(name).and_then(Value::as_array).unwrap_or(&[])
}

#[test]
fn zz_review338_withdrawal_does_not_break_clean_readers() {
    let root = test_root("zz-review338-cascade");
    let summary = run_with_options(
        &root,
        "1",
        SPLIT_WRITER,
        "stay legacy::fixed\n",
        &SPLIT_INPUTS,
        &["--site-ladders"],
    );
    let round = &rows(&summary, "rounds")[0];
    let ladder = round.get("site_ladders").unwrap();
    let events = rows(ladder.get("withdrawal").unwrap(), "events");
    let writer = rows(&summary, "units")
        .iter()
        .find(|r| get_str(r, "main_path").unwrap().ends_with("m.cpp"))
        .unwrap()
        .get("observer")
        .unwrap()
        .clone();
    // (a) No withdrawal event may reject a reader other than the one whose
    // own finding started the withdrawal: b.cpp and c.cpp parsed and
    // accepted the first image.
    for (i, event) in events.iter().enumerate() {
        for reader in rows(event, "rejected_readers") {
            assert_eq!(reader, &writer, "event {i} rejects a previously clean reader: {events:?}");
        }
    }
    // (b) A reader frozen after a withdrawal is not reported as
    // `verify_rejected` alone.
    for reader in rows(&summary, "units") {
        if reader.get("observer") != Some(&writer) {
            assert_ne!(
                rows(reader, "refusal_reasons"),
                [Value::Str("verify_rejected".into())],
                "cascade-frozen reader reported as verify_rejected alone: {reader:?}"
            );
        }
    }
}

/// Review probe (brief TESTS item 1): the split namespace keeps a NAMED
/// entity that cannot move (policy), and the reader uses a moved and a
/// staying name of `legacy::inner` unqualified through the two directives.
#[test]
fn zz_review338_staying_name_in_split_namespace_stays_visible() {
    let root = test_root("zz-review338-staying");
    let src = "#include \"inner.h\"\nusing namespace legacy;\nusing namespace legacy::inner;\nint bad() { return moving() + keep(); }\n";
    let files = [
        (
            "inner.h",
            "namespace legacy { namespace inner { inline int moving(){return 4;} inline int keep(){return 5;} } }\n",
        ),
        ("c.cpp", "namespace legacy {int spare(){return 42;}}\n"),
    ];
    let summary = run_with_options(
        &root,
        "10",
        src,
        "stay legacy::inner::keep\n",
        &files,
        &["--site-ladders"],
    );
    let frozen = rows(&summary, "frozen_observers");
    assert!(frozen.is_empty(), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("acme::inner"), "{patch}");
    eprintln!(
        "ZZPATCH\n{patch}\nZZBLAME {:?}",
        rows(&summary, "rounds")[0].get("site_ladders").and_then(|l| l.get("blame"))
    );
    assert!(
        !patch.contains("-using namespace legacy::inner;\n+using namespace acme::inner;"),
        "{patch}"
    );
    wp343_compile_image(
        "zz-review338-staying",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "c.cpp"],
        &patch,
    );
}
