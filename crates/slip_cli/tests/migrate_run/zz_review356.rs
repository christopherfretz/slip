//! Review probes for WP-518 (directive anchor rung and judged withdrawal).
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const DEP: &str = "namespace legacy { int anchor(); }\n";
const EXTRA: &str = "namespace legacy { int spare(){return 4;} }\n";

fn kinds(ladder: &Value) -> Vec<(String, String)> {
    rows(ladder, "elements")
        .iter()
        .map(|e| {
            (get_str(e, "kind").unwrap_or("").to_owned(), get_str(e, "state").unwrap_or("").to_owned())
        })
        .collect()
}

/// Attack 1: a directive inside an enclosing namespace or a linkage block.
/// An anchor written there would open a different namespace (`outer::legacy`)
/// or sit in a block; the rung must be skipped (`enclosing_scope`) and the
/// pin must follow, publishing a compiling image.
fn enclosing(shape: &str) {
    let root = test_root(&format!("zz-review356-{shape}"));
    let (shared, m, b, c) = match shape {
        "namespace" => (
            "namespace legacy { inline int moving(){return 4;} }\nnamespace outer { using namespace legacy; }\nnamespace legacy { inline int unrelated(){return 2;} }\n",
            "#include \"shared.h\"\nnamespace outer { int x(){return moving();} }\n",
            "#include \"shared.h\"\nnamespace outer { int b(){return moving();} }\n",
            "#include \"dep/anchor.h\"\nnamespace acme { int pick(int); }\nint pick(int);\n#include \"shared.h\"\nnamespace outer { int c(){return pick(1);} }\n",
        ),
        _ => (
            "namespace legacy { inline int moving(){return 4;} }\nextern \"C++\" { using namespace legacy; }\nnamespace legacy { inline int unrelated(){return 2;} }\n",
            "#include \"shared.h\"\nint x(){return moving();}\n",
            "#include \"shared.h\"\nint b(){return moving();}\n",
            "#include \"dep/anchor.h\"\nnamespace acme { int pick(int); }\nint pick(int);\n#include \"shared.h\"\nint c(){return pick(1);}\n",
        ),
    };
    let result = run_with_options(
        &root,
        "8",
        &format!("{m}{EXTRA}"),
        "",
        &[("dep/anchor.h", DEP), ("shared.h", shared), ("b.cpp", b), ("c.cpp", c)],
        &["--site-ladders"],
    );
    let ladder = report(&result);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    eprintln!(
        "ZZ {shape}: stop={:?} pins={:?} anchors={:?} elements={:?}\nskips={:?}\n{patch}",
        get_str(&result, "stop_reason"),
        get_u64(&result, "pins_added"),
        get_u64(&result, "namespace_anchor_count"),
        kinds(ladder),
        rows(ladder, "elements")
            .iter()
            .map(|e| e.get("skipped").cloned())
            .collect::<Vec<_>>()
    );
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(&result, "namespace_anchor_count"), Some(0));
    assert!(!patch.contains("namespace legacy {}"), "{patch}");
    let pin = rows(ladder, "elements")
        .iter()
        .find(|e| get_str(e, "kind") == Some("hard_pin"))
        .unwrap_or_else(|| panic!("no pin: {:?}", kinds(ladder)));
    let [skip] = rows(pin, "skipped") else { panic!("{pin:?}") };
    assert_eq!(get_str(skip, "reason"), Some("enclosing_scope"));
    assert_eq!(rows(pin, "keys").len(), 1);
    assert!(rows(&result, "frozen_observers").is_empty());
    assert!(rows(ladder.get("withdrawal").unwrap(), "events").is_empty());
    assert!(patch.contains("+namespace acme { inline int unrelated()"), "{patch}");
    wp343_compile_image(
        "zz-review356",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp", "c.cpp"],
        &patch,
    );
}

#[test]
fn zz_review356_namespace_scope_directive_skips_the_anchor_and_pins() {
    enclosing("namespace");
}

#[test]
fn zz_review356_linkage_block_directive_skips_the_anchor_and_pins() {
    enclosing("linkage");
}

const SPLIT_WRITER: &str = r#"namespace legacy { int fixed(){return 5;} }
#include "lib.h"
#include "inner.h"
using namespace legacy;
using namespace legacy::inner;
namespace legacy { int both() { return 0; } }
int bad() { return moving()+fixed(); }
"#;

/// Judged withdrawal: the WP-500 cascade fixture plus one independent
/// reader (d.cpp) that shares no file with the others. Reverting the
/// harmful withdrawal must not cost d.cpp its accepted move.
#[test]
fn zz_review356_reverted_withdrawal_keeps_an_independent_readers_move() {
    let root = test_root("zz-review356-independent");
    let inputs: [(&str, &str); 6] = [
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
        ("d.cpp", "namespace legacy { int lonely(){return 1;} }\nint d(){return legacy::lonely();}\n"),
    ];
    let summary = run_with_options(
        &root,
        "1",
        SPLIT_WRITER,
        "stay legacy::fixed\n",
        &inputs,
        &["--site-ladders"],
    );
    let ladder = rows(&summary, "rounds")[0].get("site_ladders").unwrap();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    eprintln!(
        "ZZ independent: stop={:?} overlay={:?} elements={:?}\nevents={:?}\n{patch}",
        get_str(&summary, "stop_reason"),
        summary.get("overlay"),
        kinds(ladder),
        rows(ladder.get("withdrawal").unwrap(), "events")
    );
    let d = rows(&summary, "units")
        .iter()
        .find(|u| get_str(u, "main_path").unwrap().ends_with("/d.cpp"))
        .unwrap();
    eprintln!("ZZ d.cpp unit: {d:?}");
    assert!(patch.contains("+namespace acme { int lonely()"), "d.cpp lost its move: {patch}");
}
