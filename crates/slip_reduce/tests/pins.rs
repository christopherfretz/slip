//! Pin-set join in `slip_reduce` (shard section 46 -> EDTS section 3; WP-193).

mod common;

use std::collections::{BTreeMap, BTreeSet};

use slip_model::edits::TokenRange;
use slip_model::edits::{
    Claim, Edits, InsertClaim, InsertStance, Piece, PinEntry, PinSite, Place, Reason, Role,
    SCHEME as EDITS_SCHEME, Side, Stance, Subject, tiers,
};
use slip_model::editset::{Cause, InsertSite, SetState};
use slip_model::migrate::Consulted;
use slip_model::transform::{Ownership, Script, Transform, TransformKind};
use slip_model::{Digest, EditSet, FileRef, Outcome, Phase, Shard, Status};
use slip_reduce::{
    Options, ResidueOptions, ResidueRange, Shards, reduce, reduce_guarded_with_residue,
};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn file(path: &[u8], size: u64, content: u8) -> FileRef {
    FileRef { path: path.to_vec(), size, content: d(content) }
}

fn request() -> (Transform, Digest) {
    let t = Transform {
        kind: TransformKind::Script,
        ownership: Ownership {
            owned: vec![b"/src".to_vec()],
            readonly: Vec::new(),
            rebuilt: Vec::new(),
        },
        indivisible: true,
        rename: None,
        batch: Vec::new(),
        script: Some(Script {
            id: d(0xaa),
            file: b"/src/migrate.cc".to_vec(),
            options: Vec::new(),
            steps: 1,
            bytes: 1,
            depth: 1,
        }),
    };
    let id = slip_model::hash::content_digest(&t.to_bytes());
    (t, id)
}

fn seed(id: Digest, name: &str) -> Subject {
    Subject { id, rule: None, role: Role::Seed, of: Vec::new(), flags: 0, display: name.to_owned() }
}

fn refuse(file: u64, lo: u64, hi: u64, reason: Reason, subjects: Vec<Digest>) -> Claim {
    Claim {
        file,
        lo,
        hi,
        stance: Stance::Refuse,
        pieces: Vec::new(),
        subjects,
        reason,
        tiers: tiers::T2,
        macro_site: None,
        votes: 1,
        notes: Vec::new(),
    }
}

fn make_shard(
    obs: Digest,
    req_id: Digest,
    files: Vec<FileRef>,
    subjects: Vec<Subject>,
    claims: Vec<Claim>,
    insertions: Vec<InsertClaim>,
    pins: Option<Vec<PinEntry>>,
) -> (Digest, Vec<u8>) {
    let mut edits = Edits {
        scheme: EDITS_SCHEME,
        transform: req_id,
        failure: None,
        files: files.clone(),
        subjects,
        links: Vec::new(),
        claims,
        groups: Vec::new(),
        reports: Vec::new(),
        changed: Vec::new(),
        renamed: Vec::new(),
        instances: Vec::new(),
        insertions,
        insert_groups: Vec::new(),
        free_in: None,
    };
    edits.normalise();
    let shard = Shard {
        observer: obs,
        phase: Phase::Map,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(files),
        counters: Vec::new(),
        digests: None,
        verdict: None,
        edits: Some(edits),
        binding: None,
        rule_use: None,
        spellings: None,
        names: None,
        negatives: None,
        found: None,
        rebuilt_use: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        differing_rows: None,
        outcome_digest: None,
        spelling_answers: None,
        symbols: None,
        pins,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        token_homes: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        uncovered: None,
        fresh_name: None,
        fresh_names: None,
        line_edits: None,
        base_image: None,
    };
    let bytes = shard.to_bytes();
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), shard);
    (obs, bytes)
}

/// [`make_shard`] with section 41 (`consulted`), a namespace migration's: the
/// shard carries a pin vocabulary (WP-193 FR4, OPEN-1).
fn with_consulted((obs, bytes): (Digest, Vec<u8>)) -> (Digest, Vec<u8>) {
    let mut shard = Shard::from_bytes(&bytes).unwrap();
    shard.consulted = Some(Consulted { basis: d(0x77), keys: Vec::new() });
    let bytes = shard.to_bytes();
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), shard);
    (obs, bytes)
}

struct VecShards(Vec<(Digest, Vec<u8>)>);

impl Shards for VecShards {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.0[index].1.clone()))
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.0[index].0
    }
}

/// A completed map offers one independent edit and one refusal with no pin.
fn reduce_residue(
    name: &str,
    dropped: &BTreeSet<ResidueRange>,
    edit: (u64, u64),
    pins: Vec<Digest>,
) -> EditSet {
    let (mut request, _) = request();
    request.script.as_mut().unwrap().file = b"<migrate>".to_vec();
    let request_id = slip_model::hash::content_digest(&request.to_bytes());
    let mut claims = vec![
        refuse(0, 10, 20, Reason::Crossing, Vec::new()),
        Claim {
            stance: Stance::Replace,
            reason: Reason::None,
            pieces: vec![Piece::Literal(b"x".to_vec())],
            ..refuse(0, edit.0, edit.1, Reason::None, Vec::new())
        },
    ];
    let mut entries = vec![PinEntry {
        site: PinSite::Range(Place { file: 0, lo: 10, hi: 20 }),
        pins: Vec::new(),
        reasons: vec![Reason::Crossing],
    }];
    let subjects = pins.iter().map(|&key| seed(key, "legacy::held()")).collect();
    if !pins.is_empty() {
        claims.push(refuse(0, 40, 50, Reason::MacroBody, pins.clone()));
        entries.push(PinEntry {
            site: PinSite::Range(Place { file: 0, lo: 40, hi: 50 }),
            pins,
            reasons: vec![Reason::MacroBody],
        });
    }
    let shards = VecShards(vec![with_consulted(make_shard(
        d(1),
        request_id,
        vec![file(b"/src/a.h", 100, 2)],
        subjects,
        claims,
        Vec::new(),
        Some(entries),
    ))]);
    let options = common::options(name);
    let policy = ResidueOptions {
        budget: 2,
        readers: &BTreeMap::new(),
        expected: &BTreeMap::new(),
        dropped,
    };
    let reduced = reduce_guarded_with_residue(
        &request,
        request_id,
        d(9),
        1,
        &shards,
        &options,
        None,
        Some(&policy),
    )
    .unwrap();
    common::assert_clean(&options.scratch);
    reduced.edits
}

fn assert_residue_refused(set: &EditSet) {
    assert_eq!(set.state, SetState::Refused, "{}", set.residue.len());
    assert!(set.residue.is_empty());
    assert!(set.edits.is_empty());
    common::refusal_at(set, Cause::SiteRefused, "/src/a.h", 10, 20);
}

#[test]
fn residue_admits_an_exact_dropped_proposal_with_an_independent_edit() {
    let dropped = BTreeSet::from([(b"/src/a.h".to_vec(), 10, 20)]);
    let set = reduce_residue("residue-control", &dropped, (20, 22), Vec::new());
    assert_eq!(set.state, SetState::Accepted);
    let [site] = set.residue.as_slice() else { panic!("expected one residue site") };
    assert_eq!((&site.path[..], site.lo, site.hi), (&b"/src/a.h"[..], 10, 20));
    assert_eq!(common::edits(&set), vec![common::e("/src/a.h", 20, 22)]);
}

#[test]
fn residue_rejects_a_dropped_proposal_outside_the_admitted_range() {
    let dropped = BTreeSet::from([(b"/src/a.h".to_vec(), 11, 20)]);
    let set = reduce_residue("residue-uncovered-proposal", &dropped, (20, 22), Vec::new());
    assert_residue_refused(&set);
}

#[test]
fn residue_rejects_a_live_edit_overlapping_the_admitted_range() {
    let set = reduce_residue("residue-live-edit", &BTreeSet::new(), (12, 14), Vec::new());
    assert_residue_refused(&set);
}

#[test]
fn residue_rejects_a_remaining_refusal_with_pins() {
    let set = reduce_residue("residue-pinned", &BTreeSet::new(), (20, 22), vec![d(7)]);
    assert_residue_refused(&set);
    common::refusal_at(&set, Cause::SiteRefused, "/src/a.h", 40, 50);
}

#[test]
#[allow(clippy::too_many_lines)]
fn reduce_unions_pin_sets_across_observers_and_preserves_pin_none() {
    let (req, req_id) = request();
    let f = file(b"/src/a.h", 100, 0x11);
    let k1 = d(0x10);
    let k2 = d(0x20);
    let k3 = d(0x30);

    // Observer 1 refuses [10, 20) pinning {k1}, [30, 40) with `pin none`, and insert @50 pinning {k3}.
    let s1 = make_shard(
        d(0x01),
        req_id,
        vec![f.clone()],
        vec![seed(k1, "legacy::a()"), seed(k3, "legacy::c()")],
        vec![
            refuse(0, 10, 20, Reason::MacroBody, vec![k1]),
            refuse(0, 30, 40, Reason::Crossing, Vec::new()),
        ],
        vec![InsertClaim {
            file: 0,
            at: 50,
            side: Side::Before,
            rank: 0,
            stance: InsertStance::Refuse,
            token: None,
            pieces: Vec::new(),
            subjects: vec![k3],
            reason: Reason::Directive,
            tiers: tiers::T0,
            macro_site: None,
            votes: 1,
            notes: Vec::new(),
        }],
        Some(vec![
            PinEntry {
                site: PinSite::Range(Place { file: 0, lo: 10, hi: 20 }),
                pins: vec![k1],
                reasons: vec![Reason::MacroBody],
            },
            PinEntry {
                site: PinSite::Range(Place { file: 0, lo: 30, hi: 40 }),
                pins: Vec::new(),
                reasons: vec![Reason::Crossing],
            },
            PinEntry {
                site: PinSite::Insert(InsertSite { file: 0, at: 50, side: Side::Before, rank: 0 }),
                pins: vec![k3],
                reasons: vec![Reason::Directive],
            },
        ]),
    );

    // Observer 2 refuses [10, 20) pinning {k2} for another reason (N-B2: both reasons
    // survive), votes Replace on [30, 40) (overridden by obs 1's refuse).
    let s2 = make_shard(
        d(0x02),
        req_id,
        vec![f],
        vec![seed(k2, "legacy::b()")],
        vec![
            refuse(0, 10, 20, Reason::IncludeSplit, vec![k2]),
            Claim {
                file: 0,
                lo: 30,
                hi: 40,
                stance: Stance::Replace,
                pieces: vec![Piece::Identifier { text: b"acme".to_vec(), key: None }],
                subjects: vec![k2],
                reason: Reason::None,
                tiers: tiers::T0,
                macro_site: None,
                votes: 1,
                notes: Vec::new(),
            },
        ],
        Vec::new(),
        Some(vec![PinEntry {
            site: PinSite::Range(Place { file: 0, lo: 10, hi: 20 }),
            pins: vec![k2],
            reasons: vec![Reason::IncludeSplit],
        }]),
    );

    let dir = common::scratch("pins_union");
    let shards = VecShards(vec![s1.clone(), s2.clone()]);
    let reduced = reduce(&req, req_id, d(0x99), 1, &shards, &Options::new(dir.clone())).unwrap();
    let set = reduced.edits;
    assert_eq!(set.state, SetState::Refused);
    assert!(set.refusals.iter().any(|r| r.cause == Cause::SiteRefused && r.lo == 10));
    assert!(set.refusals.iter().any(|r| r.cause == Cause::SiteRefused && r.lo == 30));
    assert_eq!(
        set.pins,
        vec![
            PinEntry {
                site: PinSite::Range(Place { file: 0, lo: 10, hi: 20 }),
                pins: vec![k1, k2],
                reasons: vec![Reason::MacroBody, Reason::IncludeSplit],
            },
            PinEntry {
                site: PinSite::Range(Place { file: 0, lo: 30, hi: 40 }),
                pins: Vec::new(),
                reasons: vec![Reason::Crossing]
            },
            PinEntry {
                site: PinSite::Insert(InsertSite { file: 0, at: 50, side: Side::Before, rank: 0 }),
                pins: vec![k3],
                reasons: vec![Reason::Directive],
            },
        ]
    );
    // Binary round-trip of EDTS with section 3.
    let bytes = set.to_bytes();
    assert_eq!(EditSet::from_bytes(&bytes).unwrap(), set);

    // Observer-order independence: reversing shard order yields identical EDTS pins!
    let dir_rev = common::scratch("pins_union_rev");
    let shards_rev = VecShards(vec![s2, s1]);
    let reduced_rev =
        reduce(&req, req_id, d(0x99), 1, &shards_rev, &Options::new(dir_rev)).unwrap();
    assert_eq!(reduced_rev.edits.pins, set.pins);
}

#[test]
fn reduce_omits_edts_section_3_when_no_shard_has_pins() {
    let (req, req_id) = request();
    let f = file(b"/src/a.h", 100, 0x11);
    let k1 = d(0x10);
    let s1 = make_shard(
        d(0x01),
        req_id,
        vec![f],
        vec![seed(k1, "legacy::a()")],
        vec![refuse(0, 10, 20, Reason::MacroBody, vec![k1])],
        Vec::new(),
        None,
    );
    let dir = common::scratch("pins_absent");
    let reduced =
        reduce(&req, req_id, d(0x99), 1, &VecShards(vec![s1]), &Options::new(dir)).unwrap();
    assert!(reduced.edits.pins.is_empty());
    let bytes = reduced.edits.to_bytes();
    let reader =
        slip_model::container::Reader::open(&bytes, EditSet::KIND, EditSet::VERSION).unwrap();
    assert!(reader.section(3).is_none());
}

#[test]
#[allow(clippy::too_many_lines)]
fn reduce_pin_none_absorbs_nonempty_in_both_observer_orders() {
    // SF4 (`spec/migrate.md` §8.3): an empty pin set (`pin none`) means incurable
    // and absorbs any non-empty pin set at the same site (`Some([]) ∪ Some(x) = Some([])`),
    // independent of observer order, while remaining distinct from an absent pin set (`None`).
    let (req, req_id) = request();
    let f = file(b"/src/a.h", 100, 0x11);
    let k1 = d(0x10);
    let k2 = d(0x20);

    // Observer 1 refuses [10, 20) with `pin none` (incurable) and insert @50 with {k2}.
    let s1 = make_shard(
        d(0x01),
        req_id,
        vec![f.clone()],
        vec![seed(k1, "legacy::a()"), seed(k2, "legacy::b()")],
        vec![refuse(0, 10, 20, Reason::NestedOpening, vec![k1])],
        vec![InsertClaim {
            file: 0,
            at: 50,
            side: Side::Before,
            rank: 0,
            stance: InsertStance::Refuse,
            token: None,
            pieces: Vec::new(),
            subjects: vec![k2],
            reason: Reason::Directive,
            tiers: tiers::T0,
            macro_site: None,
            votes: 1,
            notes: Vec::new(),
        }],
        Some(vec![
            PinEntry {
                site: PinSite::Range(Place { file: 0, lo: 10, hi: 20 }),
                pins: Vec::new(),
                reasons: vec![Reason::NestedOpening],
            },
            PinEntry {
                site: PinSite::Insert(InsertSite { file: 0, at: 50, side: Side::Before, rank: 0 }),
                pins: vec![k2],
                reasons: vec![Reason::Directive],
            },
        ]),
    );

    // Observer 2 refuses [10, 20) with {k1} and insert @50 with `pin none`.
    let s2 = make_shard(
        d(0x02),
        req_id,
        vec![f],
        vec![seed(k1, "legacy::a()"), seed(k2, "legacy::b()")],
        vec![refuse(0, 10, 20, Reason::MacroBody, vec![k1])],
        vec![InsertClaim {
            file: 0,
            at: 50,
            side: Side::Before,
            rank: 0,
            stance: InsertStance::Refuse,
            token: None,
            pieces: Vec::new(),
            subjects: vec![k2],
            reason: Reason::Directive,
            tiers: tiers::T0,
            macro_site: None,
            votes: 1,
            notes: Vec::new(),
        }],
        Some(vec![
            PinEntry {
                site: PinSite::Range(Place { file: 0, lo: 10, hi: 20 }),
                pins: vec![k1],
                reasons: vec![Reason::MacroBody],
            },
            PinEntry {
                site: PinSite::Insert(InsertSite { file: 0, at: 50, side: Side::Before, rank: 0 }),
                pins: Vec::new(),
                reasons: vec![Reason::Directive],
            },
        ]),
    );

    let dir_fwd = common::scratch("pins_absorb_fwd");
    let fwd = reduce(
        &req,
        req_id,
        d(0x99),
        1,
        &VecShards(vec![s1.clone(), s2.clone()]),
        &Options::new(dir_fwd),
    )
    .unwrap();
    let dir_rev = common::scratch("pins_absorb_rev");
    let rev =
        reduce(&req, req_id, d(0x99), 1, &VecShards(vec![s2, s1]), &Options::new(dir_rev)).unwrap();

    let expected = vec![
        PinEntry {
            site: PinSite::Range(Place { file: 0, lo: 10, hi: 20 }),
            pins: Vec::new(),
            reasons: vec![Reason::MacroBody, Reason::NestedOpening],
        },
        PinEntry {
            site: PinSite::Insert(InsertSite { file: 0, at: 50, side: Side::Before, rank: 0 }),
            pins: Vec::new(),
            reasons: vec![Reason::Directive],
        },
    ];
    assert_eq!(fwd.edits.pins, expected);
    assert_eq!(rev.edits.pins, expected);
    // Empty pin sets (`Some([])`) are still written to EDTS section 3 (distinct from absent).
    let bytes = fwd.edits.to_bytes();
    let reader =
        slip_model::container::Reader::open(&bytes, EditSet::KIND, EditSet::VERSION).unwrap();
    assert!(reader.section(3).is_some());
    assert_eq!(EditSet::from_bytes(&bytes).unwrap(), fwd.edits);
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "tests both unselected-only and mixed selected/unselected cases"
)]
fn reduce_drops_unselected_subject_refusals_and_their_pin_entries() {
    // SF3: a refusal whose subjects are all unselected (`Role::Candidate` not linked
    // to any `Seed`) is dropped by `outcome.rs`, and its pin entry MUST NOT appear in
    // `EditSet.pins` (nor in EDTS section 3 when no selected refusal remains).
    let (req, req_id) = request();
    let f = file(b"/src/a.h", 100, 0x11);
    let k_sel = d(0x10);
    let k_unsel = d(0x20);
    let unsel_subject = Subject {
        id: k_unsel,
        rule: None,
        role: Role::Candidate,
        of: Vec::new(),
        flags: 0,
        display: "legacy::unselected()".to_owned(),
    };

    // Case 1: only unselected refusals (range + insertion) alongside a selected replace ->
    // Accepted, 0 refusals, 0 pins, EDTS section 3 omitted on wire!
    let s_only_unsel = make_shard(
        d(0x01),
        req_id,
        vec![f.clone()],
        vec![seed(k_sel, "legacy::selected()"), unsel_subject.clone()],
        vec![
            Claim {
                file: 0,
                lo: 0,
                hi: 6,
                stance: Stance::Replace,
                pieces: vec![Piece::Identifier { text: b"acme".to_vec(), key: None }],
                subjects: vec![k_sel],
                reason: Reason::None,
                tiers: tiers::T0,
                macro_site: None,
                votes: 1,
                notes: Vec::new(),
            },
            refuse(0, 10, 20, Reason::MacroBody, vec![k_unsel]),
        ],
        vec![InsertClaim {
            file: 0,
            at: 50,
            side: Side::Before,
            rank: 0,
            stance: InsertStance::Refuse,
            token: None,
            pieces: Vec::new(),
            subjects: vec![k_unsel],
            reason: Reason::Directive,
            tiers: tiers::T0,
            macro_site: None,
            votes: 1,
            notes: Vec::new(),
        }],
        Some(vec![
            PinEntry {
                site: PinSite::Range(Place { file: 0, lo: 10, hi: 20 }),
                pins: vec![k_unsel],
                reasons: vec![Reason::MacroBody],
            },
            PinEntry {
                site: PinSite::Insert(InsertSite { file: 0, at: 50, side: Side::Before, rank: 0 }),
                pins: vec![k_unsel],
                reasons: vec![Reason::Directive],
            },
        ]),
    );

    let dir1 = common::scratch("pins_unselected_only");
    let res1 =
        reduce(&req, req_id, d(0x99), 1, &VecShards(vec![s_only_unsel]), &Options::new(dir1))
            .unwrap();
    assert_eq!(res1.edits.state, SetState::Accepted);
    assert!(res1.edits.refusals.is_empty());
    assert!(res1.edits.insertions.refusals.is_empty());
    assert!(res1.edits.pins.is_empty());
    let bytes1 = res1.edits.to_bytes();
    let reader1 =
        slip_model::container::Reader::open(&bytes1, EditSet::KIND, EditSet::VERSION).unwrap();
    assert!(reader1.section(3).is_none());

    // Case 2: one selected refusal + one unselected refusal -> only the selected
    // refusal and its pin entry survive into EDTS section 3.
    let s_mixed = make_shard(
        d(0x02),
        req_id,
        vec![f],
        vec![seed(k_sel, "legacy::selected()"), unsel_subject],
        vec![
            refuse(0, 10, 20, Reason::MacroBody, vec![k_sel]),
            refuse(0, 30, 40, Reason::Crossing, vec![k_unsel]),
        ],
        Vec::new(),
        Some(vec![
            PinEntry {
                site: PinSite::Range(Place { file: 0, lo: 10, hi: 20 }),
                pins: vec![k_sel],
                reasons: vec![Reason::MacroBody],
            },
            PinEntry {
                site: PinSite::Range(Place { file: 0, lo: 30, hi: 40 }),
                pins: vec![k_unsel],
                reasons: vec![Reason::Crossing],
            },
        ]),
    );

    let dir2 = common::scratch("pins_unselected_mixed");
    let res2 =
        reduce(&req, req_id, d(0x99), 1, &VecShards(vec![s_mixed]), &Options::new(dir2)).unwrap();
    assert_eq!(res2.edits.state, SetState::Refused);
    assert_eq!(
        res2.edits.pins,
        vec![PinEntry {
            site: PinSite::Range(Place { file: 0, lo: 10, hi: 20 }),
            pins: vec![k_sel],
            reasons: vec![Reason::MacroBody],
        }]
    );
    assert!(res2.edits.pins_of(PinSite::Range(Place { file: 0, lo: 30, hi: 40 })).is_none());
    assert_eq!(EditSet::from_bytes(&res2.edits.to_bytes()).unwrap(), res2.edits);
}

fn stance(lo: u64, hi: u64, stance: Stance, subjects: Vec<Digest>) -> Claim {
    let pieces = if stance == Stance::Replace {
        vec![Piece::Identifier { text: b"acme".to_vec(), key: None }]
    } else {
        Vec::new()
    };
    Claim {
        file: 0,
        lo,
        hi,
        stance,
        pieces,
        subjects,
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: Vec::new(),
    }
}

fn insertion(stance: InsertStance, subjects: Vec<Digest>) -> InsertClaim {
    let insert = stance == InsertStance::Insert;
    InsertClaim {
        file: 0,
        at: 50,
        side: Side::Before,
        rank: 0,
        stance,
        token: insert.then_some(TokenRange { lo: 50, hi: 54 }),
        pieces: if insert {
            vec![Piece::Literal(b"} namespace legacy {".to_vec())]
        } else {
            Vec::new()
        },
        subjects,
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: Vec::new(),
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn reduce_a_contested_claim_pins_its_subjects_only_under_a_pin_vocabulary() {
    // WP-193 FR4, OPEN-1 (`spec/migrate.md` §8.3): observer 1 keeps [30, 40) and the
    // insertion site @50; observers 2 and 3 replace [30, 40) with one text (subjects
    // {k2} and {k1}), and observer 2 inserts @50 (subjects {k3}). Under a pin
    // vocabulary (section 41) each `contested` refusal pins the union of the
    // subjects of the claim it rejects, with no reason; without one, no pin entry,
    // and the edit set is what it was before fix round 4.
    let (req, req_id) = request();
    let f = file(b"/src/a.h", 100, 0x11);
    let (k1, k2, k3) = (d(0x10), d(0x20), d(0x30));
    let shards = |vocab: bool| {
        let s1 = make_shard(
            d(0x01),
            req_id,
            vec![f.clone()],
            Vec::new(),
            vec![stance(30, 40, Stance::Keep, Vec::new())],
            vec![insertion(InsertStance::Keep, Vec::new())],
            None,
        );
        let s2 = make_shard(
            d(0x02),
            req_id,
            vec![f.clone()],
            vec![seed(k2, "legacy::b()"), seed(k3, "legacy::c()")],
            vec![stance(30, 40, Stance::Replace, vec![k2])],
            vec![insertion(InsertStance::Insert, vec![k3])],
            None,
        );
        let s3 = make_shard(
            d(0x03),
            req_id,
            vec![f.clone()],
            vec![seed(k1, "legacy::a()")],
            vec![stance(30, 40, Stance::Replace, vec![k1])],
            Vec::new(),
            None,
        );
        let all = [s1, s2, s3];
        if vocab { all.map(with_consulted).to_vec() } else { all.to_vec() }
    };

    let dir = common::scratch("pins_contested_vocab");
    let set = reduce(&req, req_id, d(0x99), 1, &VecShards(shards(true)), &Options::new(dir))
        .unwrap()
        .edits;
    assert_eq!(set.state, SetState::Refused);
    assert!(set.refusals.iter().any(|r| r.cause == Cause::Contested && r.lo == 30));
    assert!(set.insertions.refusals.iter().any(|r| r.cause == Cause::Contested && r.at == 50));
    assert_eq!(
        set.pins,
        vec![
            PinEntry {
                site: PinSite::Range(Place { file: 0, lo: 30, hi: 40 }),
                pins: vec![k1, k2],
                reasons: Vec::new(),
            },
            PinEntry {
                site: PinSite::Insert(InsertSite { file: 0, at: 50, side: Side::Before, rank: 0 }),
                pins: vec![k3],
                reasons: Vec::new(),
            },
        ]
    );
    assert_eq!(EditSet::from_bytes(&set.to_bytes()).unwrap(), set);
    // Observer-order independence.
    let mut rev = shards(true);
    rev.reverse();
    let dir = common::scratch("pins_contested_vocab_rev");
    let set_rev = reduce(&req, req_id, d(0x99), 1, &VecShards(rev), &Options::new(dir)).unwrap();
    assert_eq!(set_rev.edits.pins, set.pins);

    // No vocabulary: the same refusals, no section 3.
    let dir = common::scratch("pins_contested_plain");
    let plain = reduce(&req, req_id, d(0x99), 1, &VecShards(shards(false)), &Options::new(dir))
        .unwrap()
        .edits;
    assert_eq!(plain.refusals, set.refusals);
    assert_eq!(plain.insertions.refusals, set.insertions.refusals);
    assert!(plain.pins.is_empty());
    let bytes = plain.to_bytes();
    let reader =
        slip_model::container::Reader::open(&bytes, EditSet::KIND, EditSet::VERSION).unwrap();
    assert!(reader.section(3).is_none());

    // A shard without the vocabulary among them: the claims it made pin nothing.
    let mut mixed = shards(true);
    mixed[2] = shards(false).remove(2);
    let dir = common::scratch("pins_contested_mixed_vocab");
    let m = reduce(&req, req_id, d(0x99), 1, &VecShards(mixed), &Options::new(dir)).unwrap().edits;
    assert_eq!(
        m.pins,
        vec![PinEntry {
            site: PinSite::Insert(InsertSite { file: 0, at: 50, side: Side::Before, rank: 0 }),
            pins: vec![k3],
            reasons: Vec::new(),
        }]
    );
}

/// WP-297 design stop 5. Both observers vote at the same root name, and
/// the certifying observer also votes for both halves of its wrap.
#[test]
fn refuse_beats_replace_same_root() {
    let (req, req_id) = request();
    let file = file(b"/src/a.h", 100, 0x11);
    let subject = d(0x10);
    let root = Place { file: 0, lo: 10, hi: 16 };
    let pin = PinEntry {
        site: PinSite::Range(root),
        pins: vec![subject],
        reasons: vec![Reason::StayNotHonoured],
    };
    let lead = insertion(InsertStance::Insert, vec![subject]);
    let trail = InsertClaim {
        at: 60,
        side: Side::After,
        token: Some(TokenRange { lo: 59, hi: 60 }),
        pieces: vec![Piece::Literal(b"} namespace acme {".to_vec())],
        ..lead.clone()
    };
    let certified = with_consulted(make_shard(
        d(1),
        req_id,
        vec![file.clone()],
        vec![seed(subject, "legacy::move_me()")],
        vec![stance(root.lo, root.hi, Stance::Replace, vec![subject])],
        vec![lead, trail],
        None,
    ));
    let refused = with_consulted(make_shard(
        d(2),
        req_id,
        vec![file],
        vec![seed(subject, "legacy::move_me()")],
        vec![refuse(0, root.lo, root.hi, Reason::StayNotHonoured, vec![subject])],
        Vec::new(),
        Some(vec![pin.clone()]),
    ));
    let reduce_case = |tag, shards| {
        reduce(&req, req_id, d(0x99), 1, &VecShards(shards), &Options::new(common::scratch(tag)))
            .unwrap()
            .edits
    };
    let allowed = reduce_case("wp297-wrap-certified", vec![certified.clone()]);
    assert_eq!(allowed.state, SetState::Accepted, "{allowed:?}");
    assert_eq!(allowed.edits.len(), 1);
    assert_eq!(allowed.insertions.edits.len(), 2);

    for (tag, shards) in [
        ("wp297-wrap-refused", vec![certified.clone(), refused.clone()]),
        ("wp297-wrap-refused-reversed", vec![refused, certified]),
    ] {
        let set = reduce_case(tag, shards);
        assert_eq!(set.state, SetState::Refused, "{set:?}");
        assert!(set.edits.is_empty() && set.insertions.edits.is_empty(), "{set:?}");
        let refusal = set
            .refusals
            .iter()
            .find(|r| r.file == Some(root.file) && r.lo == root.lo && r.hi == root.hi)
            .unwrap_or_else(|| panic!("missing root refusal: {set:?}"));
        assert_eq!(refusal.cause, Cause::SiteRefused);
        assert_eq!(refusal.reason, Reason::StayNotHonoured);
        assert_eq!(refusal.first, [d(2)]);
        assert_eq!(set.pins, std::slice::from_ref(&pin));
    }
}

/// A divisible request must drop the entire group tied to a refused root.
/// The two insertions name a different entity from the refused replacement.
#[test]
fn refused_root_drops_group_with_disjoint_subjects() {
    use slip_model::edits::GroupMember;

    let (mut req, _) = request();
    req.indivisible = false;
    let req_id = slip_model::hash::content_digest(&req.to_bytes());
    let input = file(b"/src/a.h", 100, 0x11);
    let (mover, other, stayer) = (d(0x10), d(0x20), d(0x30));
    let lead = insertion(InsertStance::Insert, vec![stayer]);
    let trail = InsertClaim {
        at: 60,
        side: Side::After,
        token: Some(TokenRange { lo: 59, hi: 60 }),
        pieces: vec![Piece::Literal(b"} namespace acme {".to_vec())],
        ..lead.clone()
    };
    let (observer, bytes) = with_consulted(make_shard(
        d(1),
        req_id,
        vec![input.clone()],
        vec![seed(mover, "legacy::m()"), seed(other, "legacy::o()"), seed(stayer, "legacy::s()")],
        vec![
            stance(10, 16, Stance::Replace, vec![mover]),
            stance(70, 76, Stance::Replace, vec![other]),
        ],
        vec![lead, trail],
        None,
    ));
    let mut grouped = Shard::from_bytes(&bytes).unwrap();
    grouped.edits.as_mut().unwrap().insert_groups =
        vec![vec![GroupMember::Replace(0), GroupMember::Insert(0), GroupMember::Insert(1)]];
    let certified = (observer, grouped.to_bytes());
    // A second replacement in the same group uses the stayer too. The direct
    // refusal already removes the root replacement, so this second member
    // exercises propagation to an otherwise live replacement.
    let edits = grouped.edits.as_mut().unwrap();
    edits.claims.insert(1, stance(20, 26, Stance::Replace, vec![stayer]));
    edits.insert_groups[0].insert(1, GroupMember::Replace(1));
    let certified_with_replace = (observer, grouped.to_bytes());
    let root = Place { file: 0, lo: 10, hi: 16 };
    let pin = PinEntry {
        site: PinSite::Range(root),
        pins: vec![mover],
        reasons: vec![Reason::StayNotHonoured],
    };
    let refused = with_consulted(make_shard(
        d(2),
        req_id,
        vec![input],
        vec![seed(mover, "legacy::m()")],
        vec![refuse(0, 10, 16, Reason::StayNotHonoured, vec![mover])],
        Vec::new(),
        Some(vec![pin.clone()]),
    ));

    let reduce_case = |tag: &str, shards| {
        reduce(&req, req_id, d(0x99), 1, &VecShards(shards), &Options::new(common::scratch(tag)))
            .unwrap()
            .edits
    };
    let ranges = |set: &EditSet| set.edits.iter().map(|e| (e.file, e.lo, e.hi)).collect::<Vec<_>>();
    let shapes = [
        ("insertions", certified, vec![(0, 10, 16), (0, 70, 76)]),
        ("extra-replace", certified_with_replace, vec![(0, 10, 16), (0, 20, 26), (0, 70, 76)]),
    ];
    for (shape, certified, accepted_ranges) in shapes {
        let allowed =
            reduce_case(&format!("wp297-group-{shape}-certified"), vec![certified.clone()]);
        assert_eq!(allowed.state, SetState::Accepted, "{allowed:?}");
        assert_eq!(ranges(&allowed), accepted_ranges);
        assert_eq!(allowed.insertions.edits.len(), 2);

        for (order, shards) in [
            ("forward", vec![certified.clone(), refused.clone()]),
            ("reverse", vec![refused.clone(), certified]),
        ] {
            let set = reduce_case(&format!("wp297-group-{shape}-{order}"), shards);
            assert_eq!(ranges(&set), [(0, 70, 76)], "{shape}: {set:?}");
            assert!(set.insertions.edits.is_empty(), "{shape}: {set:?}");
            let refusal = set
                .refusals
                .iter()
                .find(|r| r.file == Some(0) && r.lo == 10 && r.hi == 16)
                .unwrap_or_else(|| panic!("missing root refusal: {set:?}"));
            assert_eq!(refusal.cause, Cause::SiteRefused);
            assert_eq!(refusal.reason, Reason::StayNotHonoured);
            assert_eq!(refusal.first, [d(2)]);
        }
    }
}
