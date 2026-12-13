//! The M1 cut runs only on synthetic migration requests and preserves the
//! normal table and geometry for every site outside its chosen reasons.

mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use common::{
    ShardB, Store, copy, d, e, edits, keep, lit, ok, refusal_at, refuse, replace, run, script,
};
use slip_model::edits::{
    InsertClaim, InsertStance, PinEntry, PinSite, Place, Reason, Severity, Side, tiers,
};
use slip_model::editset::{Cause, InsertSite, SetState};
use slip_model::transform::Transform;
use slip_model::{EditSet, Shard};

const FILE: &str = "/s/a.cc";

fn audit(set: &EditSet, lo: u64, hi: u64, message: &[u8]) -> bool {
    set.reports.iter().any(|r| {
        r.report.place.is_some_and(|p| (p.file, p.lo, p.hi) == (0, lo, hi))
            && set.files[0].path == FILE.as_bytes()
            && r.report.severity == Severity::Note
            && !r.report.attached
            && r.report.message == message
    })
}

#[test]
fn m1_forced_keeps() {
    // The switches belong to the process. Child tests isolate them even when
    // this test binary runs in parallel with another experiment.
    let Ok(mode) = std::env::var("SLIP_M1_REDUCE_TEST") else {
        for mode in ["off", "f4", "f4-rebuilt", "f5"] {
            let mut child = proc::program(std::env::current_exe().unwrap());
            child.args(["--exact", "m1_forced_keeps", "--nocapture"]);
            child.env("SLIP_M1_REDUCE_TEST", mode);
            child.env_remove("SLIP_CF_FORCE");
            child.env_remove("SLIP_CF_TARGET");
            child.env_remove("SLIP_CF_FORCE_MACRO");
            if mode.starts_with("f4") {
                child.env("SLIP_CF_FORCE", "1");
                child.env("SLIP_CF_TARGET", "lib-support-slice");
            }
            if mode == "f4-rebuilt" {
                child.env("SLIP_CF_TARGET", "tp.dependency-stays");
            }
            if mode == "f5" {
                child.env("SLIP_CF_FORCE_MACRO", "1");
            }
            let out = child.output().unwrap();
            assert!(
                out.status.success(),
                "{mode}: {}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        return;
    };

    let mut request = script();
    request.indivisible = true;
    request.script.as_mut().unwrap().file = b"<migrate>".to_vec();

    check_divergence(&request, mode.starts_with("f4"));
    check_refusal_reasons(&request, mode == "f4-rebuilt", mode == "f5");
}

fn check_divergence(request: &Transform, forced: bool) {
    let shards =
        || {
            vec![
                ShardB::new(0)
                    .claim(replace(FILE, 10, 20, vec![copy(FILE, 70, 85)]))
                    .claim(replace(FILE, 75, 90, vec![lit("disjoint")])),
                ShardB::new(1).claim(replace(FILE, 10, 20, vec![lit("competing")])),
            ]
        };
    let set = ok(request, shards(), "m1-divergent");
    let divergent = b"probe m1 f4.divergent";
    assert_eq!(audit(&set, 10, 20, divergent), forced);
    if forced {
        assert_eq!(set.state, SetState::Accepted);
        assert_eq!(set.kept, vec![Place { file: 0, lo: 10, hi: 20 }]);
        assert_eq!(edits(&set), vec![e(FILE, 75, 90)]);
        assert!(set.refusals.is_empty() && set.pins.is_empty());

        let mut crossing = shards();
        crossing.push(ShardB::new(2).claim(replace(FILE, 15, 25, vec![lit("crossing")])));
        let crossed = ok(request, crossing, "m1-kept-geometry");
        let refusal = refusal_at(&crossed, Cause::Contested, FILE, 15, 25);
        assert_eq!(refusal.other, Some(Place { file: 0, lo: 10, hi: 20 }));
        assert!(crossed.edits.is_empty(), "the remaining group is still indivisible");

        let ordinary = ok(&script(), shards(), "m1-ordinary-request");
        refusal_at(&ordinary, Cause::Divergent, FILE, 10, 20);
        assert!(!audit(&ordinary, 10, 20, divergent));

        let contested = ok(
            request,
            vec![
                ShardB::new(0).claim(replace(FILE, 10, 20, vec![lit("new")])),
                ShardB::new(1).claim(keep(FILE, 10, 20)),
            ],
            "m1-contested",
        );
        refusal_at(&contested, Cause::Contested, FILE, 10, 20);
        assert!(!audit(&contested, 10, 20, divergent));
    } else {
        refusal_at(&set, Cause::Divergent, FILE, 10, 20);
        refusal_at(&set, Cause::Overlap, FILE, 75, 90);
    }
}

fn check_refusal_reasons(request: &Transform, force_rebuilt: bool, force_f5: bool) {
    let pins = Store::new(vec![rebuilt_refusals(), macro_insertion_refusal()]);
    let set = run(request, &pins, "m1-pin-reasons").unwrap().edits;
    let rebuilt = b"probe m1 f4.rebuilt";
    let macro_body = b"probe m1 f5.macro_body";
    let visibility = b"probe m1 f5.directive_visibility_unknown";
    assert_eq!(audit(&set, 20, 30, rebuilt), force_rebuilt);
    assert_eq!(audit(&set, 40, 40, visibility), force_f5);
    assert_eq!(audit(&set, 50, 60, macro_body), force_f5);
    assert_eq!(set.insertions.kept.len(), usize::from(force_f5));
    assert_eq!(set.kept.len(), usize::from(force_rebuilt) + usize::from(force_f5));
    assert_eq!(set.pins.len(), 4 - usize::from(force_rebuilt) - 2 * usize::from(force_f5));
    // The complete reason set, including the later-sorting unrelated reason,
    // must survive even when the displayed Rebuilt reason is forced.
    let mixed = refusal_at(&set, Cause::SiteRefused, FILE, 80, 90);
    assert_eq!(mixed.reason, Reason::Rebuilt);
    assert!(!audit(&set, 80, 90, rebuilt));
}

fn rebuilt_refusals() -> Shard {
    let reason = Reason::Rebuilt;
    let mut shard = ShardB::new(0)
        .seed(d(1))
        .claim(refuse(FILE, 20, 30).reason(reason))
        .claim(refuse(FILE, 80, 90).reason(reason))
        .build();
    shard.pins = Some(vec![
        PinEntry {
            site: PinSite::Range(Place { file: 0, lo: 20, hi: 30 }),
            pins: vec![d(1)],
            reasons: vec![reason],
        },
        PinEntry {
            site: PinSite::Range(Place { file: 0, lo: 80, hi: 90 }),
            pins: vec![d(1)],
            reasons: vec![reason],
        },
    ]);
    shard
}

fn macro_insertion_refusal() -> Shard {
    let mut shard = ShardB::new(1)
        .seed(d(2))
        .claim(refuse(FILE, 50, 60).reason(Reason::MacroBody))
        .claim(refuse(FILE, 80, 90).reason(Reason::DirectiveVisibilityUnknown))
        .build();
    let site = InsertSite { file: 0, at: 40, side: Side::Before, rank: 0 };
    shard.edits.as_mut().unwrap().insertions.push(InsertClaim {
        file: site.file,
        at: site.at,
        side: site.side,
        rank: site.rank,
        stance: InsertStance::Refuse,
        token: None,
        pieces: Vec::new(),
        subjects: Vec::new(),
        reason: Reason::DirectiveVisibilityUnknown,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: Vec::new(),
    });
    shard.pins = Some(vec![
        PinEntry {
            site: PinSite::Range(Place { file: 0, lo: 50, hi: 60 }),
            pins: vec![d(2)],
            reasons: vec![Reason::MacroBody],
        },
        PinEntry {
            site: PinSite::Range(Place { file: 0, lo: 80, hi: 90 }),
            pins: vec![d(2)],
            reasons: vec![Reason::DirectiveVisibilityUnknown],
        },
        PinEntry {
            site: PinSite::Insert(site),
            pins: vec![d(2)],
            reasons: vec![Reason::DirectiveVisibilityUnknown],
        },
    ]);
    shard
}
