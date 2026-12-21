//! The rooted candidate is a trial. The selected enumerator determines
//! its side even when a single definition supplies several readers.
use super::wp438_judge::run_configured;
use super::wp463_ladders::{report, rows};
use super::*;
use slip_model::{Plan, Shard};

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

fn run(tag: &str, shared: &str, main: &str, other: &str, reverse: bool) -> (Value, Value, String) {
    let root = test_root(tag);
    let dir = root.join("rounds");
    let summary = run_configured(
        &root,
        "6",
        main,
        "",
        &[("dep/a.h", DEP), ("a.hpp", shared), ("b.cpp", other)],
        &["--site-ladders", "--no-old-spelling-aliases", "--rounds-dir", dir.to_str().unwrap()],
        |db| {
            if reverse {
                write_cdb(
                    db.parent().unwrap(),
                    oracle::oracle().as_command_word(),
                    &["b.cpp", "m.cpp"],
                );
            }
        },
    );
    let pass = &rows(report(&summary), "blame")[0];
    let round = get_u64(pass, "verify_round").unwrap();
    let first =
        json::parse(&fs::read(dir.join(format!("site-ladders-{round}.json"))).unwrap()).unwrap();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    (summary, first.get("site_ladders").unwrap().clone(), patch)
}

fn body(tag: &str, member: &str, reverse: bool) -> (Value, Value, String) {
    let a = "#include \"a.hpp\"\nnamespace legacy { int spare; }\nint f(int x){switch(x){CASE(first) return 1;} return 0;}\n";
    let b = format!(
        "#include \"a.hpp\"\nint g(int x){{switch(x){{CASE({member}) return 1;}} return 0;}}\n"
    );
    run(tag, &format!("{SHARED}{BODY}"), a, &b, reverse)
}

fn head(first: &Value) -> &Value {
    rows(first, "sites")
        .iter()
        .find(|s| {
            get_str(s, "path").unwrap().ends_with("a.hpp")
                && get_u64(s, "lo") == Some((SHARED.len() + BODY.find("Intrinsic").unwrap()) as u64)
        })
        .unwrap()
}

#[test]
fn wp520_both_readers_deliver_movers_through_a_split_namespace() {
    for reverse in [false, true] {
        let (summary, first, patch) = body("wp520-same", "second", reverse);
        let site = head(&first);
        assert_eq!(get_u64(site, "candidates"), Some(1));
        assert!(rows(site, "classes").contains(&Value::Str("spell_rejected".into())));
        assert!(rows(&first, "ledger_skips").is_empty());
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        assert_eq!(rows(report(&summary), "blame").len(), 1);
        assert!(rows(report(&summary), "pins").is_empty());
        assert!(patch.contains("+#define CASE(x) case ::acme::Intrinsic::x:"), "{patch}");
    }
}

#[test]
fn wp520_mixed_readers_skip_the_disproved_head_and_judge_the_pin() {
    for reverse in [false, true] {
        let (summary, first, patch) = body("wp520-mixed", "keep", reverse);
        let site = head(&first);
        assert_eq!(get_u64(site, "candidates"), Some(0));
        let [skip] = rows(&first, "ledger_skips") else { panic!("expected one body skip") };
        for key in ["path", "lo", "hi"] {
            assert_eq!(skip.get(key), site.get(key));
        }
        assert_eq!(get_str(skip, "cause"), Some("uses_disagree"));
        let [a, b] = rows(skip, "deliveries") else { panic!("{skip:?}") };
        for field in ["reader", "member"] {
            assert_ne!(get_str(a, field).unwrap(), get_str(b, field).unwrap());
        }
        assert_ne!(a.get("moving").unwrap(), b.get("moving").unwrap());
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        assert_eq!(rows(report(&summary), "blame").len(), 2);
        assert_eq!(rows(report(&summary), "pins").len(), 1);
        assert!(patch.contains("+namespace acme { int spare; }"), "{patch}");
        assert!(!patch.contains("+#define CASE"));
    }
}

#[test]
fn wp520_argument_needs_the_same_binding_in_every_reader() {
    // Both definitions block the nominal split query. The function-like
    // one leaves the actual rooted spelling alone, the object-like one
    // changes it into a well-formed reference to another enumerator.
    for bad in [false, true] {
        for reverse in [false, true] {
            let shared = format!(
                r"{SHARED}#ifdef BAD
#define acme alt
namespace alt {{ namespace Intrinsic {{ enum Wrong {{first=9}}; }} }}
#else
#define acme(...) abc
#endif
#define CHECK(x) (x)
inline int check(){{return CHECK(Intrinsic::first);}}
"
            );
            let a = "#include \"a.hpp\"\nnamespace legacy { int spare; }\n";
            let b = if bad { "#define BAD\n#include \"a.hpp\"\n" } else { "#include \"a.hpp\"\n" };
            let (summary, first, patch) = run("wp520-argument", &shared, a, b, reverse);
            let site = rows(&first, "sites")
                .iter()
                .find(|s| get_u64(s, "lo") == Some(shared.find("Intrinsic::first").unwrap() as u64))
                .unwrap();
            assert_eq!(get_u64(site, "candidates"), Some(1));
            assert_eq!(rows(site, "classes"), [Value::Str("spell_rejected".into())]);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
            assert!(patch.contains("+namespace acme { int spare; }"), "{patch}");
            assert_eq!(rows(report(&summary), "pins").len(), usize::from(bad));
            if bad {
                assert_eq!(get_str(site, "comparison"), Some("refuted"));
                assert_eq!(get_u64(site, "rung"), Some(0));
                let [vote] = rows(site, "refutations") else { panic!("{site:?}") };
                assert_eq!(get_str(vote, "reason"), Some("binding"));
                assert_eq!(get_u64(vote, "rung"), Some(1));
                assert!(!patch.contains("+inline int check"));
            } else {
                assert_eq!(get_str(site, "comparison"), Some("confirmed"));
                assert!(patch.contains("CHECK(::acme::Intrinsic::first)"), "{patch}");
            }
        }
    }
}

#[test]
fn wp520_staying_members_keep_the_old_root_in_both_macro_forms() {
    let shared = format!("{SHARED}{BODY}#define CHECK(x) (x)\n");
    let a = "#include \"a.hpp\"\nint f(int x){switch(x){CASE(keep) return 1;}return CHECK(Intrinsic::keep);}\n";
    let (summary, _, patch) = run("wp520-staying", &shared, a, "#include \"a.hpp\"\n", false);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(rows(report(&summary), "pins").is_empty());
    assert!(patch.contains("+#define CASE(x) case ::legacy::Intrinsic::x:"), "{patch}");
    assert!(patch.contains("CHECK(::legacy::Intrinsic::keep)"), "{patch}");
}

#[test]
fn wp520_readonly_definition_is_never_a_landing_for_a_trial() {
    let root = test_root("wp520-readonly");
    let source = format!(
        "{SHARED}#include \"dep/body.h\"\nint f(int x){{switch(x){{CASE(first) return 1;}} return 0;}}\n"
    );
    let summary = run_configured(
        &root,
        "6",
        &source,
        "",
        &[("dep/a.h", DEP), ("dep/body.h", BODY)],
        &["--site-ladders", "--no-old-spelling-aliases"],
        |_| {},
    );
    let result = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    let rejected = &rows(&rows(result, "blame")[0], "refutations")[0];
    assert!(
        rows(rejected.get("evidence").unwrap(), "sites").iter().any(|location| get_str(
            location, "path"
        )
        .unwrap()
        .ends_with("/dep/body.h"))
    );
    assert!(
        !rows(result, "sites").iter().any(|s| get_str(s, "path").unwrap().ends_with("/dep/body.h"))
    );
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

#[test]
fn wp520_two_expansions_in_one_reader_can_disagree() {
    let shared = format!("{SHARED}{BODY}");
    let a =
        "#include \"a.hpp\"\nint f(int x){switch(x){CASE(first) CASE(keep) return 1;}return 0;}\n";
    let (_, first, patch) = run("wp520-expansions", &shared, a, "#include \"a.hpp\"\n", false);
    assert_eq!(get_u64(head(&first), "candidates"), Some(0));
    let [skip] = rows(&first, "ledger_skips") else { panic!("expected one body skip") };
    assert_eq!(get_str(skip, "cause"), Some("uses_disagree"));
    let [a, b] = rows(skip, "deliveries") else { panic!("{skip:?}") };
    assert_eq!(get_str(a, "reader").unwrap(), get_str(b, "reader").unwrap());
    assert_ne!(get_str(a, "member").unwrap(), get_str(b, "member").unwrap());
    assert!(!patch.contains("+#define CASE"));
}

// Upstream `rows.rs::body_site` / `sites.rs::body_token` keep read-only
// `dep/body.h` out of `site_ladders` before any body trial is reached;
// `rows.rs::wp520_body_site_and_argument_site_refuse_readonly_files` pins
// those upstream owned-file gates directly.
#[test]
fn wp520_readonly_both_readers_moving_keeps_dep_body_out_of_ladders() {
    let root = test_root("wp520-readonly-both-movers");
    let dir = root.join("rounds");
    let a = "#include \"a.hpp\"\n#include \"dep/body.h\"\nnamespace legacy { int spare; }\nint f(int x){switch(x){CASE(first) return 1;} return 0;}\n";
    let b = "#include \"a.hpp\"\n#include \"dep/body.h\"\nint g(int x){switch(x){CASE(second) return 1;} return 0;}\n";
    let summary = run_configured(
        &root,
        "6",
        a,
        "",
        &[("dep/a.h", DEP), ("dep/body.h", BODY), ("a.hpp", SHARED), ("b.cpp", b)],
        &["--site-ladders", "--no-old-spelling-aliases", "--rounds-dir", dir.to_str().unwrap()],
        |_| {},
    );
    let pass = &rows(report(&summary), "blame")[0];
    let round = get_u64(pass, "verify_round").unwrap();
    let first =
        json::parse(&fs::read(dir.join(format!("site-ladders-{round}.json"))).unwrap()).unwrap();
    let ladders = first.get("site_ladders").unwrap();
    for s in rows(ladders, "sites") {
        assert!(
            !get_str(s, "path").unwrap().ends_with("/dep/body.h"),
            "read-only dep/body.h must never enter site_ladders (blocked upstream by rows.rs:2085 body_site / rows.rs:1153 head_site and guarded at claims.rs:1084,:1326): {s:?}"
        );
    }
    // Check map shards directly: no claim or `admit_image_lookup_failed: `
    // trial report may be emitted for read-only dep/body.h.
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let plan_id = Digest::from_hex(get_str(&summary, "plan").unwrap()).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
    let map_rounds = rows(&summary, "rounds").len().max(1) as u64;
    for map_round in 1..=map_rounds {
        for entry in &plan.observers {
            if let Some(bytes) =
                store.read_shard(&plan_id, Phase::Map, map_round, &entry.id).unwrap()
            {
                let shard = Shard::from_bytes(&bytes).unwrap();
                if let Some(edits) = shard.edits {
                    for c in &edits.claims {
                        if let Some(file) = edits.files.get(c.file as usize)
                            && file.path.ends_with(b"/dep/body.h")
                        {
                            assert!(
                                !c.notes.iter().any(|n| n == b"admit_body_trial"),
                                "read-only dep/body.h claim must not carry admit_body_trial: {c:?}"
                            );
                        }
                    }
                    for r in &edits.reports {
                        if let Some(place) = r.place
                            && let Some(file) = edits.files.get(place.file as usize)
                            && file.path.ends_with(b"/dep/body.h")
                        {
                            assert!(
                                !r.message.starts_with(b"admit_image_lookup_failed: "),
                                "read-only dep/body.h must not emit trial lookup note: {r:?}"
                            );
                        }
                    }
                }
            }
        }
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("dep/body.h"), "{patch}");
}

#[test]
fn wp520_guarded_staying_expansion_is_incomplete_and_emits_no_uses_disagree_skip() {
    let a = "#include \"a.hpp\"\nnamespace legacy { int spare; }\nint f(int x){switch(x){CASE(first) return 1;} return 0;}\n";
    // Defining `legacy` as a macro after including `a.hpp` triggers H5
    // `captured` (`l.guard = Some(Guard { reason: MacroBody, cause: "captured" })`)
    // on the staying reader's landing while keeping the macro tokens plain
    // (`site_reads.guard == None`).
    let b = "#include \"a.hpp\"\n#define legacy 0\nint g(int x){switch(x){CASE(keep) return 1;} return 0;}\n";
    let (summary, first, patch) =
        run("wp520-guarded-landing", &format!("{SHARED}{BODY}"), a, b, false);
    let site = head(&first);
    assert_eq!(
        get_u64(site, "candidates"),
        Some(0),
        "guarded reader makes trial incomplete: {site:?}"
    );
    assert!(
        rows(&first, "ledger_skips").is_empty(),
        "guarded staying landing must not establish a uses_disagree ledger_skips row: {first:?}"
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(patch.contains("+namespace acme { int spare; }"), "{patch}");
    assert!(!patch.contains("+#define CASE"), "{patch}");
}
