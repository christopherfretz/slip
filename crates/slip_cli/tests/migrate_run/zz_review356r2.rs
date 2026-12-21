//! Review probes for WP-518 round 2 (widened withdrawal retries).
use super::wp438_judge::run_with_options;
use super::wp463_ladders::rows;
use super::*;

const WRITER: &str = r#"namespace legacy { int fixed(){return 5;} }
#include "lib.h"
#include "inner.h"
using namespace legacy;
using namespace legacy::inner;
namespace legacy { int both() { return 0; } }
int bad() { return moving()+fixed(); }
"#;
const CONFIG: &str = "#define OPEN namespace legacy { namespace inner {\n#define CLOSE } }\n";
const INNER: &str = "#include \"config.h\"\nOPEN\nstatic_assert(true);\nCLOSE\n\
                     namespace legacy { namespace inner { inline int moving(){return 4;} } }\n";
const LIB: &str = "namespace legacy { int both(); int sibling(); }\n";
const B: &str = "#include \"bridge.h\"\n#include \"lib.h\"\nnamespace legacy {int unrelated(){return both();}}\n\
                 namespace legacy { int hop(){return 2;} }\n";
const C: &str = "#include \"lib.h\"\nnamespace legacy {int extra(){return both();}}\n\
                 namespace legacy {int spare(){return 42;}}\n";
const BRIDGE: &str = "namespace legacy { int hop(); }\n";
const E: &str = "#include \"bridge.h\"\nnamespace legacy {int far(){return hop();}}\n";
const D: &str = "#include \"config.h\"\nnamespace legacy { int lonely(){return 1;} }\nint d(){return legacy::lonely();}\n";

struct Outcome {
    stop: Option<String>,
    patch: String,
    frozen: Vec<String>,
    events: Vec<(String, Vec<String>, Option<u64>)>,
    start: Vec<(String, Option<u64>)>,
}

fn run(tag: &str, inputs: &[(&str, &str)]) -> Outcome {
    let root = test_root(&format!("zz-review356r2-{tag}"));
    let summary =
        run_with_options(&root, "1", WRITER, "stay legacy::fixed\n", inputs, &["--site-ladders"]);
    let src = root.join("src");
    let prefix = format!("{}/", src.to_str().unwrap());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap().replace(&prefix, "");
    let ladder = rows(&summary, "rounds")[0].get("site_ladders").unwrap();
    let elements = rows(ladder, "elements");
    let events = rows(ladder.get("withdrawal").unwrap(), "events")
        .iter()
        .map(|e| {
            let el = &elements[get_u64(e, "element").unwrap() as usize];
            let mut files: Vec<String> = rows(e, "files")
                .iter()
                .map(|f| f.as_str().unwrap().replace(&prefix, ""))
                .collect();
            files.sort();
            (get_str(el, "state").unwrap_or("").to_owned(), files, get_u64(el, "harmed"))
        })
        .collect();
    let base = |u: &Value| {
        get_str(u, "main_path").unwrap().rsplit('/').next().unwrap().to_owned()
    };
    let frozen = rows(&summary, "frozen_observers")
        .iter()
        .map(|f| format!("{}:{}", base(f), get_str(f, "cause").unwrap_or("")))
        .collect();
    let mut start: Vec<_> = rows(&summary, "units")
        .iter()
        .map(|u| (base(u), get_u64(u, "withdrawal_start_verify_round")))
        .collect();
    start.sort();
    let out = Outcome {
        stop: get_str(&summary, "stop_reason").map(str::to_owned),
        patch,
        frozen,
        events,
        start,
    };
    eprintln!(
        "ZZ {tag}: stop={:?} frozen={:?}\nevents={:?}\nstart={:?}\n{}",
        out.stop, out.frozen, out.events, out.start, out.patch
    );
    out
}

/// Attack 4 (rung order dependent on reader order): the two-retry
/// widening fixture in two compile-database orders must end the same way.
#[test]
fn zz_review356r2_widening_is_reader_order_independent() {
    let forward = [
        ("config.h", CONFIG),
        ("inner.h", INNER),
        ("lib.h", LIB),
        ("bridge.h", BRIDGE),
        ("b.cpp", B),
        ("c.cpp", C),
        ("e.cpp", E),
        ("d.cpp", D),
    ];
    let reversed = [
        ("config.h", CONFIG),
        ("inner.h", INNER),
        ("lib.h", LIB),
        ("bridge.h", BRIDGE),
        ("d.cpp", D),
        ("e.cpp", E),
        ("c.cpp", C),
        ("b.cpp", B),
    ];
    let a = run("forward", &forward);
    let b = run("reversed", &reversed);
    assert_eq!(a.stop.as_deref(), Some("refusal_free"));
    assert!(a.patch.contains("+namespace acme { int lonely()"), "{}", a.patch);
    assert_eq!(a.stop, b.stop);
    assert_eq!(a.patch, b.patch);
    assert_eq!(a.frozen, b.frozen);
    assert_eq!(a.events, b.events);
    assert_eq!(a.start, b.start);
}
