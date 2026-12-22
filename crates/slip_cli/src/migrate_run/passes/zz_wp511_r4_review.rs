//! Review probe (round 4): the state written on a pass that a replay
//! discards, for a step_back and for a forced undo.
use super::*;
use slip_reduce::ladder::{Base as Start, Piece, Proposal, Proposals, Rung};

const F: Digest = Digest([1; 32]);
const G: Digest = Digest([2; 32]);

fn at(lo: u64) -> Site {
    Site::Range(Range { path: b"/source.h".to_vec(), lo, hi: lo + 1 })
}

fn frame() -> Frame {
    let mut proposals = Proposals::default();
    for (lo, key) in [(0, F), (2, F), (4, F), (6, G)] {
        proposals.add(Proposal {
            site: at(lo),
            subjects: vec![key],
            rungs: (1u8..=4)
                .map(|r| (u32::from(r), Rung::replace(vec![Piece::Literal(vec![r])])))
                .collect(),
            unit: if lo < 4 { vec![at(0), at(2)] } else { vec![] },
        });
    }
    Frame {
        map_round: 1,
        ladders: proposals.reduce(|_, _| Start { rank: u32::MAX, start: false }),
        offers: super::super::judge_sites::Offers::default(),
        base: None,
        retained: BTreeSet::new(),
        heads: BTreeSet::new(),
        movers: BTreeSet::from([F, G]),
        stayed: BTreeSet::new(),
        creations: Creations::default(),
        declared: Declared::none(),
    }
}

fn state(row: &Value) -> Option<&str> {
    row.get("state").and_then(Value::as_str)
}

/// A replay that truncates pass 2 marks it `stepped_back`; when the same
/// replay is forced (the sweep bound is reached), the spec says `undone`.
/// The refuted pass itself stays `banked` either way.
#[test]
fn zz_wp511_r4_forced_undo_marks_the_discarded_pass_undone() {
    let bound = 10;
    for (sweeps, expected) in [(bound - 2, "stepped_back"), (bound - 1, "undone")] {
        let mut frames = vec![frame(), frame()];
        let mut log = Log { sweeps, ..Log::default() };
        for pass in 1..=2u64 {
            log.rows.push(json_obj(vec![
                ("pass", json_u64(pass)),
                ("state", Value::Str("banked".into())),
            ]));
        }
        let hits = BTreeSet::from([Origin { pass: 1, site: at(4), rung: 1 }]);
        let forced = expected == "undone";
        assert_eq!(respond(&mut frames, &mut log, &hits, &BTreeSet::new(), bound), Some((1, forced)));
        assert_eq!(state(&log.rows[0]), Some("banked"), "{:?}", log.rows);
        assert_eq!(state(&log.rows[1]), Some(expected), "{:?}", log.rows);
    }
}
