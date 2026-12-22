//! Normative format and invariant tests for multi-pass M4 (`spec/edits.md` §8,
//! WP-464):
//! - `IMAG` v1 store object (`ImageObject`) binary + JSON + `dump`/`undump` +
//!   `content_id` round-trips and validation invariants.
//! - `EDTS` critical section 5 (`flat` / `FlatSet` / `EditProvenance`),
//!   Condition 1 (zero-width `Edit` rejected on non-flat sets, allowed only on
//!   flat sets with non-empty pieces and never meeting replace endpoints), and
//!   byte-identical non-flat `EDTS` encoding.
//! - `SHRD` critical section 51 (`base_image`), Map-only invariant, and
//!   byte-identical one-pass `SHRD` encoding when `base_image: None`.

use slip_model::container::{Reader, Writer};
use slip_model::edits::{MacroSite, Piece, Side, TokenRange, tiers};
use slip_model::editset::{
    Edit, EditProvenance, EditSet, FIRST_MAX, FlatSet, InsertionOrigin, ProvenanceSite,
    SetInsertions, SetState,
};
use slip_model::formats::{content_id, dump, undump};
use slip_model::hash::content_digest;
use slip_model::image::ImageObject;
use slip_model::json;
use slip_model::overlay::ResidueSite;
use slip_model::{Digest, FileRef, Phase, Shard};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn file_ref(path: &[u8], size: u64) -> FileRef {
    FileRef { path: path.to_vec(), size, content: content_digest(path) }
}

fn minimal_accepted_set(files: Vec<FileRef>, edits: Vec<Edit>, flat: Option<FlatSet>) -> EditSet {
    EditSet {
        scheme: slip_model::edits::SCHEME,
        plan: d(1),
        round: 1,
        transform: d(2),
        basis: d(3),
        state: SetState::Accepted,
        files,
        subjects: Vec::new(),
        rules: Vec::new(),
        edits,
        groups: Vec::new(),
        changed: Vec::new(),
        kept: Vec::new(),
        unresolved: Vec::new(),
        unresolved_reasons: Vec::new(),
        refusals: Vec::new(),
        reports: Vec::new(),
        failures: Vec::new(),
        unparsed: Vec::new(),
        counters: Vec::new(),
        instances: Vec::new(),
        insertions: SetInsertions::default(),
        pins: Vec::new(),
        residue: Vec::new(),
        flat,
    }
}

fn basic_edit(file: u64, lo: u64, hi: u64, pieces: Vec<Piece>) -> Edit {
    Edit {
        file,
        lo,
        hi,
        pieces,
        subjects: Vec::new(),
        tiers: tiers::T0,
        macro_site: None,
        notes: Vec::new(),
        observers: 1,
        votes: 1,
        first: vec![d(9)],
    }
}

fn minimal_map_shard(base_image: Option<Digest>) -> Shard {
    let text = format!(
        "{{\"kind\": \"SHRD\", \"version\": 2, \"sections\": {{\"header\": {{\"observer\": \"{}\", \
         \"phase\": \"map\", \"round\": 1}}, \"outcome\": {{\"status\": \"ok\", \"errors\": 0, \
         \"warnings\": 0, \"message\": \"\"}}, \"counters\": []}}}}",
        d(2)
    );
    let mut s = Shard::from_json(&json::parse(text.as_bytes()).unwrap()).unwrap();
    s.base_image = base_image;
    s
}

fn roundtrip_json(bytes: &[u8]) -> Vec<u8> {
    let dumped = dump(bytes).unwrap();
    let value = json::parse(dumped.as_bytes()).unwrap();
    undump(&value).unwrap()
}

// ---------------------------------------------------------------------------
// IMAG v1 container and invariants

#[test]
fn m4_imag_round_trip_binary_json_and_content_id() {
    let img1 = ImageObject {
        plan: d(1),
        pass: 1,
        flat: d(2),
        overlay: d(3),
        base: None,
        declared: d(4),
        residue: vec![ResidueSite {
            path: b"/s/a.cc".to_vec(),
            lo: 10,
            hi: 20,
            expected_entities: vec![d(0x55)],
            reasons: vec!["dependent".to_owned()],
            observers: vec![d(0x66)],
        }],
    };
    let bytes1 = img1.to_bytes();
    assert_eq!(ImageObject::from_bytes(&bytes1).unwrap(), img1);
    assert_eq!(roundtrip_json(&bytes1), bytes1);
    assert_eq!(
        content_id(&bytes1).unwrap(),
        Reader::open(&bytes1, *b"IMAG", 1).unwrap().content_id()
    );

    let img2 = ImageObject {
        plan: d(1),
        pass: 2,
        flat: d(5),
        overlay: d(6),
        base: Some(content_id(&bytes1).unwrap()),
        declared: d(7),
        residue: vec![
            ResidueSite {
                path: b"/s/a.cc".to_vec(),
                lo: 5,
                hi: 9,
                expected_entities: Vec::new(),
                reasons: vec!["macro".to_owned()],
                observers: vec![d(0x11)],
            },
            ResidueSite {
                path: b"/s/b.h".to_vec(),
                lo: 1,
                hi: 4,
                expected_entities: vec![d(0x22)],
                reasons: vec!["dependent".to_owned()],
                observers: vec![d(0x11), d(0x12)],
            },
        ],
    };
    let bytes2 = img2.to_bytes();
    assert_eq!(ImageObject::from_bytes(&bytes2).unwrap(), img2);
    assert_eq!(roundtrip_json(&bytes2), bytes2);
}

#[test]
fn m4_imag_validation_rejects_bad_pass_base_and_residue() {
    let base_ok = ImageObject {
        plan: d(1),
        pass: 1,
        flat: d(2),
        overlay: d(3),
        base: None,
        declared: d(4),
        residue: Vec::new(),
    };
    assert!(base_ok.validate().is_ok());

    // pass == 0 refused.
    let mut bad = base_ok.clone();
    bad.pass = 0;
    assert!(bad.validate().is_err());

    // pass == 1 with base: Some refused.
    let mut bad = base_ok.clone();
    bad.base = Some(d(9));
    assert!(bad.validate().is_err());

    // pass > 1 with base: None refused.
    let mut bad = base_ok.clone();
    bad.pass = 2;
    bad.base = None;
    assert!(bad.validate().is_err());

    // Non-canonical residue path refused.
    let mut bad = base_ok.clone();
    bad.residue.push(ResidueSite {
        path: b"relative/a.cc".to_vec(),
        lo: 0,
        hi: 1,
        expected_entities: Vec::new(),
        reasons: vec!["cat".to_owned()],
        observers: vec![d(1)],
    });
    assert!(bad.validate().is_err());

    // Inverted residue range refused.
    let mut bad = base_ok.clone();
    bad.residue.push(ResidueSite {
        path: b"/s/a.cc".to_vec(),
        lo: 5,
        hi: 3,
        expected_entities: Vec::new(),
        reasons: vec!["cat".to_owned()],
        observers: vec![d(1)],
    });
    assert!(bad.validate().is_err());

    // Unsorted residue sites refused.
    let mut bad = base_ok.clone();
    bad.residue.push(ResidueSite {
        path: b"/s/b.cc".to_vec(),
        lo: 0,
        hi: 2,
        expected_entities: Vec::new(),
        reasons: vec!["cat".to_owned()],
        observers: vec![d(1)],
    });
    bad.residue.push(ResidueSite {
        path: b"/s/a.cc".to_vec(),
        lo: 0,
        hi: 2,
        expected_entities: Vec::new(),
        reasons: vec!["cat".to_owned()],
        observers: vec![d(1)],
    });
    assert!(bad.validate().is_err());
}

// ---------------------------------------------------------------------------
// EDTS section 5 (flat) + Condition 1 invariants

#[test]
fn m4_edts_flat_section_5_round_trip_and_uncapped_provenance() {
    let notes: Vec<Vec<u8>> = (0..12).map(|i| format!("note-{i:02}").into_bytes()).collect();
    let prov = EditProvenance {
        origins: vec![
            ProvenanceSite {
                pass: 1,
                file: 0,
                lo: 5,
                hi: 5,
                rung: 0,
                insertion: Some(InsertionOrigin {
                    at: 5,
                    side: Side::Before,
                    rank: 10,
                    token: TokenRange { lo: 5, hi: 9 },
                    inline: false,
                }),
            },
            ProvenanceSite {
                pass: 2,
                file: 0,
                lo: 5,
                hi: 5,
                rung: 3,
                insertion: Some(InsertionOrigin {
                    at: 5,
                    side: Side::After,
                    rank: 20,
                    token: TokenRange { lo: 1, hi: 5 },
                    inline: true,
                }),
            },
        ],
        subjects: vec![d(0x10), d(0x20)],
        tiers: tiers::T0 | tiers::T1,
        macro_sites: vec![
            MacroSite { name_start: 5, name: b"M1".to_vec() },
            MacroSite { name_start: 6, name: b"M2".to_vec() },
        ],
        notes: notes.clone(),
    };
    let mut e = basic_edit(0, 5, 5, vec![Piece::Literal(b"int x;\n".to_vec())]);
    e.subjects = prov.subjects.clone();
    e.tiers = prov.tiers;
    e.macro_site = prov.macro_sites.first().cloned();
    e.notes = prov.notes.iter().take(FIRST_MAX).cloned().collect();

    let set = minimal_accepted_set(
        vec![file_ref(b"/s/a.cc", 20)],
        vec![e],
        Some(FlatSet { cancelled: Vec::new(), provenance: vec![prov] }),
    );
    let bytes = set.to_bytes();
    let r = Reader::open(&bytes, *b"EDTS", 6).unwrap();
    assert!(r.section(5).is_some(), "flat EditSet must write EDTS critical section 5");
    let decoded = EditSet::from_bytes(&bytes).unwrap();
    assert_eq!(decoded, set);
    assert_eq!(decoded.flat.as_ref().unwrap().provenance[0].notes.len(), 12);
    assert_eq!(decoded.flat.as_ref().unwrap().provenance[0].macro_sites.len(), 2);
    assert!(decoded.has_insertions());
    assert_eq!(decoded.insertion_count(), 2);

    // JSON dump / undump round-trip preserves section 5 byte for byte.
    assert_eq!(roundtrip_json(&bytes), bytes);
}

#[test]
fn m4_cond1_non_flat_rejects_zero_width_and_omits_section_5() {
    // Non-flat set with normal edit omits section 5 (byte-identical to main).
    let normal = minimal_accepted_set(
        vec![file_ref(b"/s/a.cc", 20)],
        vec![basic_edit(0, 2, 5, vec![Piece::Literal(b"bar".to_vec())])],
        None,
    );
    let bytes = normal.to_bytes();
    let r = Reader::open(&bytes, *b"EDTS", 6).unwrap();
    assert!(r.section(5).is_none(), "non-flat EditSet must omit section 5");
    assert_eq!(EditSet::from_bytes(&bytes).unwrap(), normal);

    // Non-flat set holding a zero-width Edit (`lo == hi`) is rejected by
    // validate() AND by from_bytes() when forged onto the wire.
    let zw = basic_edit(0, 5, 5, vec![Piece::Literal(b"x".to_vec())]);
    let bad = minimal_accepted_set(vec![file_ref(b"/s/a.cc", 20)], vec![zw.clone()], None);
    let err = bad.validate().unwrap_err();
    assert!(err.contains("range is empty"), "expected empty-range rejection, got: {err}");

    // Forge wire bytes: encode a valid flat set with a zero-width edit, then
    // strip section 5 so it parses as a non-flat set -> from_bytes MUST reject.
    let flat_valid = minimal_accepted_set(
        vec![file_ref(b"/s/a.cc", 20)],
        vec![zw.clone()],
        Some(FlatSet {
            cancelled: Vec::new(),
            provenance: vec![EditProvenance::from_edit(1, 0, &zw)],
        }),
    );
    let flat_bytes = flat_valid.to_bytes();
    let fr = Reader::open(&flat_bytes, *b"EDTS", 6).unwrap();
    let mut w = Writer::new(*b"EDTS", fr.version());
    for id in fr.ids() {
        if id != 5 {
            w.section(id, fr.section(id).unwrap());
        }
    }
    let forged = w.finish();
    assert!(
        EditSet::from_bytes(&forged).is_err(),
        "forged non-flat EDTS containing a zero-width Edit must be rejected on read"
    );
}

#[test]
fn m4_flat_geometry_and_provenance_invariants_enforced() {
    let f = vec![file_ref(b"/s/a.cc", 20)];

    // Zero-width edit with empty pieces rejected even on a flat set.
    let empty_zw = basic_edit(0, 5, 5, Vec::new());
    let bad = minimal_accepted_set(
        f.clone(),
        vec![empty_zw.clone()],
        Some(FlatSet {
            cancelled: Vec::new(),
            provenance: vec![EditProvenance::from_edit(1, 0, &empty_zw)],
        }),
    );
    assert!(bad.validate().is_err());

    // Zero-width edit at `p` meeting a replace `[a, p)` rejected on flat set.
    let rep_before = basic_edit(0, 2, 5, vec![Piece::Literal(b"a".to_vec())]);
    let zw = basic_edit(0, 5, 5, vec![Piece::Literal(b"b".to_vec())]);
    let bad = minimal_accepted_set(
        f.clone(),
        vec![rep_before.clone(), zw.clone()],
        Some(FlatSet {
            cancelled: Vec::new(),
            provenance: vec![
                EditProvenance::from_edit(1, 0, &rep_before),
                EditProvenance::from_edit(1, 0, &zw),
            ],
        }),
    );
    assert!(bad.validate().is_err());

    // Zero-width edit at `p` meeting a replace `[p, b)` rejected on flat set.
    let rep_after = basic_edit(0, 5, 8, vec![Piece::Literal(b"c".to_vec())]);
    let bad = minimal_accepted_set(
        f.clone(),
        vec![zw.clone(), rep_after.clone()],
        Some(FlatSet {
            cancelled: Vec::new(),
            provenance: vec![
                EditProvenance::from_edit(1, 0, &zw),
                EditProvenance::from_edit(1, 0, &rep_after),
            ],
        }),
    );
    assert!(bad.validate().is_err());

    // Provenance length mismatch rejected.
    let bad = minimal_accepted_set(
        f.clone(),
        vec![rep_before.clone()],
        Some(FlatSet { cancelled: Vec::new(), provenance: Vec::new() }),
    );
    assert!(bad.validate().is_err());

    // Origin pass == 0 rejected.
    let mut bad_prov = EditProvenance::from_edit(1, 0, &rep_before);
    bad_prov.origins[0].pass = 0;
    let bad = minimal_accepted_set(
        f.clone(),
        vec![rep_before.clone()],
        Some(FlatSet { cancelled: Vec::new(), provenance: vec![bad_prov] }),
    );
    assert!(bad.validate().is_err());

    // Empty file (`size == 0`) with zero-width flat edit at `0..0` is VALID.
    let empty_file = vec![file_ref(b"/s/empty.h", 0)];
    let zw0 = basic_edit(0, 0, 0, vec![Piece::Literal(b"// hello\n".to_vec())]);
    let ok_empty = minimal_accepted_set(
        empty_file,
        vec![zw0.clone()],
        Some(FlatSet {
            cancelled: Vec::new(),
            provenance: vec![EditProvenance::from_edit(1, 0, &zw0)],
        }),
    );
    assert!(ok_empty.validate().is_ok());
    assert_eq!(EditSet::from_bytes(&ok_empty.to_bytes()).unwrap(), ok_empty);
}

// ---------------------------------------------------------------------------
// SHRD section 51 (base_image)

#[test]
fn m4_shrd_section_51_base_image_round_trip_and_map_only() {
    // Absent base_image omits section 51 completely (one-pass byte-identical).
    let s_none = minimal_map_shard(None);
    let b_none = s_none.to_bytes();
    assert!(Reader::open(&b_none, *b"SHRD", 2).unwrap().section(51).is_none());
    assert_eq!(Shard::from_bytes(&b_none).unwrap(), s_none);

    // Present base_image writes critical section 51 and round-trips in binary + JSON.
    let s_img = minimal_map_shard(Some(d(0xab)));
    let b_img = s_img.to_bytes();
    assert!(Reader::open(&b_img, *b"SHRD", 2).unwrap().section(51).is_some());
    assert_eq!(Shard::from_bytes(&b_img).unwrap(), s_img);
    assert_eq!(roundtrip_json(&b_img), b_img);

    // Phase::Verify with base_image: Some is refused.
    let mut s_verify = minimal_map_shard(Some(d(0xab)));
    s_verify.phase = Phase::Verify;
    assert!(s_verify.validate().is_err());
}

#[test]
fn m4_live_and_cancelled_rows_enforce_each_provenance_field() {
    let edit = basic_edit(0, 3, 5, vec![Piece::Literal(b"new".to_vec())]);
    let mut row = EditProvenance::from_edit(1, 0, &edit);
    let mut insertion = row.origins[0];
    insertion.pass = 2;
    insertion.hi = insertion.lo;
    insertion.insertion = Some(InsertionOrigin {
        at: 3,
        side: Side::Before,
        rank: 1,
        token: TokenRange { lo: 3, hi: 4 },
        inline: true,
    });
    row.origins.push(insertion);
    let set = minimal_accepted_set(
        vec![file_ref(b"/h", 8)],
        vec![edit],
        Some(FlatSet { provenance: vec![row.clone()], cancelled: vec![row] }),
    );
    set.validate().unwrap();
    let reject = |name: &str, corrupt: fn(&mut EditProvenance)| {
        for live in [true, false] {
            let mut broken = set.clone();
            let flat = broken.flat.as_mut().unwrap();
            corrupt(if live { &mut flat.provenance[0] } else { &mut flat.cancelled[0] });
            assert!(broken.validate().is_err(), "{name} accepted, live={live}");
        }
    };
    reject("no origins", |r| r.origins.clear());
    reject("duplicate origin", |r| r.origins.push(r.origins[1]));
    reject("pass zero", |r| r.origins[0].pass = 0);
    reject("dangling file", |r| r.origins[0].file = 1);
    reject("inverted range", |r| r.origins[0].hi = 1);
    reject("insertion range", |r| r.origins[1].hi += 1);
    reject("insertion offset", |r| r.origins[1].insertion.as_mut().unwrap().at -= 1);
    reject("empty token", |r| r.origins[1].insertion.as_mut().unwrap().token.hi = 3);
    reject("before past token start", |r| r.origins[1].insertion.as_mut().unwrap().token.lo = 2);
    reject("after before token end", |r| {
        r.origins[1].insertion.as_mut().unwrap().side = Side::After;
    });
    reject("subject order", |r| r.subjects = vec![d(1), d(1)]);
    reject("tiers zero", |r| r.tiers = 0);
    reject("unknown tier", |r| r.tiers = tiers::ALL + 1);
    reject("tier zero macro", |r| {
        r.macro_sites = vec![MacroSite { name_start: 0, name: b"M".to_vec() }];
    });
    reject("macro order", |r| {
        r.tiers = tiers::T1;
        r.macro_sites = vec![MacroSite { name_start: 0, name: b"M".to_vec() }; 2];
    });
    reject("note order", |r| r.notes = vec![b"z".to_vec(), b"a".to_vec()]);
}
