//! WP-504. Each diagnosed image has neither a digest nor a verdict.
#[path = "../../../../tests/common/ctor_errors.rs"]
mod cases;
#[path = "../common/wp504_overlay.rs"]
pub(super) mod wp504_overlay;

use cases::{BASE, Case, DELEGATION, DMI, DUPLICATE, IMPLICIT, MEMBER, MISSING, TEMPLATE};

use super::{Fixture, assert_verdict, u64_at};

#[test]
fn wp504_incomplete_initializers_on_either_side_exclude_verification() {
    for case in [MISSING, BASE, MEMBER, DUPLICATE, IMPLICIT, DELEGATION, TEMPLATE, DMI] {
        check(&case);
    }
}

fn check(c: &Case) {
    let label = c.0;
    let [good, bad, other] = c.sources();
    for (case, pre, post, verdict, state) in [
        ("clean", &good, &good, "verified", "verified"),
        ("post", &good, &bad, "not_verified", "not_parsed"),
        ("pre", &bad, &good, "not_verified", "unverifiable"),
        ("both", &bad, &other, "not_verified", "never_parsed"),
    ] {
        let f = Fixture::new(&format!("wp504-{label}-{case}"));
        f.write("s/r.cpp", pre);
        f.write("post/r.cpp", post);
        f.db(&["r.cpp"]);
        let plan = f.parse();
        let (out, report) = f.verify_report(
            &plan,
            &["--root", &Fixture::text(&f.path("s")), "--post", &Fixture::text(&f.path("post"))],
        );
        assert_verdict(&out, &report, verdict);
        assert_eq!(u64_at(&report, &format!("observers.{state}")), 1, "{label}-{case}: {out:?}");
        let id = f.observers(&plan)[0].0;
        for (phase, src) in [("map", pre), ("verify", post)] {
            let (shard, _) = f.shard(&plan, phase, 0, &id);
            assert_eq!(shard.outcome.errors == 0, src == &good, "{phase}: {src}");
            assert_eq!(shard.digests.is_some(), src == &good, "{phase}: {src}");
            if src != &good {
                assert!(shard.verdict.is_none(), "{phase}: {src}");
            }
        }
    }
}

fn small_stack_plan(f: &Fixture) -> String {
    f.db(&["r.cpp"]);
    let db = std::fs::read_to_string(f.path("cdb.json")).unwrap();
    let command = db.replace("clang++ ", "clang++ -fkiln-stack-size=16M ");
    assert_ne!(command, db);
    f.write("cdb.json", &command);
    f.parse()
}

/// The parse can finish with 16 MiB, but entering `with_input` would
/// fail the job's stack check (model §8.5). This distinguishes skipping
/// the tree walk from discarding a digest at the later status check.
#[test]
fn wp504_diagnosed_trees_skip_the_digest_stack_check() {
    let [_, pre, post] = MISSING.sources();
    let f = Fixture::new("wp504-small-stack");
    f.write("s/r.cpp", &pre);
    f.write("post/r.cpp", &post);
    let plan = small_stack_plan(&f);
    let (out, report) = f.verify_report(
        &plan,
        &["--root", &Fixture::text(&f.path("s")), "--post", &Fixture::text(&f.path("post"))],
    );
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(u64_at(&report, "observers.never_parsed"), 1, "{out:?}");
    let id = f.observers(&plan)[0].0;
    for phase in ["map", "verify"] {
        let (shard, _) = f.shard(&plan, phase, 0, &id);
        assert_eq!(shard.outcome.errors, 1, "{phase}");
        assert!(shard.digests.is_none() && shard.verdict.is_none(), "{phase}");
    }
}

/// Overlay verification has a separate post-image walk. Both inputs
/// diagnose, so check the exact overlay binding as well as the verdict.
#[test]
fn wp504_diagnosed_overlay_reports_the_error_on_a_small_stack() {
    use slip_exec::store::{Access, Store};

    let [_, pre, post] = MISSING.sources();
    let f = Fixture::new("wp504-overlay-small-stack");
    let path = f.write("s/r.cpp", &pre);
    let plan = small_stack_plan(&f);
    let store = Store::open(&f.path("store"), Access::Shared).unwrap();
    let (overlay_id, _) = wp504_overlay::publish(&store, &path, &pre, &post);
    let (out, report) = f.verify_report(&plan, &["--overlay", &overlay_id.to_string()]);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(u64_at(&report, "observers.never_parsed"), 1, "{out:?}");
    let (shard, _) = f.shard(&plan, "verify", 0, &f.observers(&plan)[0].0);
    assert_eq!(shard.binding.unwrap().overlay, Some(overlay_id));
    assert_eq!(shard.outcome.errors, 1);
    assert!(shard.digests.is_none() && shard.verdict.is_none());
}
