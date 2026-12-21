//! Review probes for the rooted macro trials.
use super::wp438_judge::run_configured;
use super::wp463_ladders::{report, rows};
use super::*;

const DEP: &str = "namespace legacy { namespace Intrinsic { enum Keeper {keep=42}; } }\n";
const SHARED: &str = r#"#include "dep/a.h"
namespace legacy { namespace Intrinsic {
#if 1
enum ID {first, second};
#endif
} }
using namespace legacy;
"#;
const BODY: &str = "#define CASE(x) case Intrinsic::x:\n";

fn run(tag: &str, shared: &str, main: &str, other: &str) -> (Value, Value, String) {
    let root = test_root(tag);
    let dir = root.join("rounds");
    let summary = run_configured(
        &root,
        "6",
        main,
        "",
        &[("dep/a.h", DEP), ("a.hpp", shared), ("b.cpp", other)],
        &["--site-ladders", "--no-old-spelling-aliases", "--rounds-dir", dir.to_str().unwrap()],
        |_| {},
    );
    let pass = &rows(report(&summary), "blame")[0];
    let round = get_u64(pass, "verify_round").unwrap();
    let first =
        json::parse(&fs::read(dir.join(format!("site-ladders-{round}.json"))).unwrap()).unwrap();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    (summary, first.get("site_ladders").unwrap().clone(), patch)
}

/// Body form of the binding attack: reader b defines `acme` as another
/// namespace that has an enumerator of the same name, so the rooted body
/// `case ::acme::Intrinsic::x:` parses in b but binds alt's enumerator.
/// Both readers deliver a MOVING member, so no uses_disagree skip applies.
/// The rooted definition must not be published.
#[test]
fn zz_wp520_body_rooted_write_rebinding_in_one_reader_is_not_published() {
    let shared = format!(
        "{SHARED}{BODY}#ifdef BAD\n#define acme alt\nnamespace alt {{ namespace Intrinsic {{ enum Wrong {{first=9, second=8}}; }} }}\n#endif\n"
    );
    let a = "#include \"a.hpp\"\nnamespace legacy { int spare; }\nint f(int x){switch(x){CASE(first) return 1;} return 0;}\n";
    let b = "#define BAD\n#include \"a.hpp\"\nint g(int x){switch(x){CASE(second) return 1;} return 0;}\n";
    let (summary, first, patch) = run("zz-wp520-body-bad", &shared, a, b);
    eprintln!("SUMMARY {summary:?}");
    eprintln!("FIRST {first:?}");
    eprintln!("PATCH {patch}");
    let blame = rows(report(&summary), "blame").len();
    eprintln!("BLAME_PASSES {blame}");
    assert!(!patch.contains("+#define CASE(x) case ::acme::Intrinsic::x:"), "{patch}");
    assert!(blame <= 3, "judge passes {blame}");
}
