//! Round trips and reader guards for WP-196 fact & basis payloads
//! (`FACT_KIND_S5_DECLS = 56`, `BASIS_KIND_CAPTURE = 57`,
//! `BASIS_KIND_OPCAPTURE = 58`, `BASIS_KIND_OPCAPTURE_ALL = 59`).

use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::migrate::{
    ArrivalEntry, ArrivalMover, BASIS_KIND_CAPTURE, BASIS_KIND_OPCAPTURE, BASIS_KIND_OPCAPTURE_ALL,
    CAPTURE_FLAG_FROM_ARRIVAL, CAPTURE_FLAG_FROM_SHADOW, CAPTURE_FLAG_HAS_FUNCTION,
    CAPTURE_FLAG_HAS_GREEDY_TEMPLATE, CAPTURE_FLAG_HAS_NAMESPACE, CAPTURE_FLAG_HAS_NON_FUNCTION,
    CAPTURE_FLAG_MERGE_ONLY, CaptureEntry, CapturePart, FACT_KIND_S5_DECLS, FactBlob,
    FileBasisPart, OpCaptureAllPart, OpCaptureEntry, OpCapturePart, S5DeclsFact, S5DestName,
    S5MoverDecl, is_plain_capture_ident,
};
use slip_model::wire::ErrorKind;

fn d(n: u8) -> Digest {
    content_digest(&[n])
}

#[test]
fn plain_capture_ident_rejects_operators_and_invalid() {
    assert!(is_plain_capture_ident(b"helper"));
    assert!(is_plain_capture_ident(b"_x1"));
    assert!(is_plain_capture_ident(b"detail"));
    assert!(!is_plain_capture_ident(b""));
    assert!(!is_plain_capture_ident(b"1abc"));
    assert!(!is_plain_capture_ident(b"operator=="));
    assert!(!is_plain_capture_ident(b"operator+"));
    assert!(!is_plain_capture_ident(b"operator|"));
    assert!(!is_plain_capture_ident(b"operator\"\"_x"));
    assert!(!is_plain_capture_ident(b"operator new"));
    assert!(!is_plain_capture_ident(b"a\0b"));
}

#[test]
fn s5_decls_round_trip_and_guards() {
    let mut k1 = d(1);
    let mut k2 = d(2);
    if k1 > k2 {
        std::mem::swap(&mut k1, &mut k2);
    }
    let fact = S5DeclsFact {
        movers: vec![
            S5MoverDecl {
                key: k1,
                unit: k1,
                namespace_path: vec![b"legacy".to_vec()],
                ident: b"compute".to_vec(),
                name: "legacy::compute(int)".to_owned(),
                func_relocated_key: Some(d(10)),
                is_hidden_friend: false,
            },
            S5MoverDecl {
                key: k2,
                unit: d(20),
                namespace_path: vec![b"legacy".to_vec()],
                ident: b"describe".to_vec(),
                name: "legacy::describe(legacy::C)".to_owned(),
                func_relocated_key: Some(d(11)),
                is_hidden_friend: true,
            },
        ],
        dest_names: vec![S5DestName {
            ns_path: vec![b"acme".to_vec()],
            ident: b"compute".to_vec(),
            func_key: Some(d(10)),
            name: "acme::compute(int)".to_owned(),
        }],
    };
    fact.validate().unwrap();
    let row = fact.into_row();
    assert_eq!(row.kind, FACT_KIND_S5_DECLS);
    assert_eq!(S5DeclsFact::from_bytes(&row.payload).unwrap(), fact);

    // Embedded in a FactBlob round-trips cleanly.
    let blob = FactBlob::new(b"/src/a.cpp".to_vec(), vec![row]);
    let blob_bytes = blob.to_bytes();
    assert_eq!(FactBlob::from_bytes(&blob_bytes).unwrap(), blob);

    // Empty fact rejected.
    let empty = S5DeclsFact { movers: vec![], dest_names: vec![] };
    assert!(empty.validate().is_err());
    assert_eq!(S5DeclsFact::from_bytes(&[0, 0]).unwrap_err().kind, ErrorKind::Malformed);

    // Unsorted movers rejected.
    let mut unsorted = fact.clone();
    unsorted.movers.reverse();
    assert!(unsorted.validate().is_err());

    // Empty name / empty namespace rejected.
    let mut bad_name = fact.clone();
    bad_name.movers[0].name.clear();
    assert!(bad_name.validate().is_err());
    let mut bad_ns = fact;
    bad_ns.dest_names[0].ns_path.clear();
    assert!(bad_ns.validate().is_err());
}

#[test]
fn capture_part_round_trip_and_guards() {
    let mut u1 = d(1);
    let mut u2 = d(2);
    if u1 > u2 {
        std::mem::swap(&mut u1, &mut u2);
    }
    let part = CapturePart {
        entries: vec![
            CaptureEntry {
                ident: b"detail".to_vec(),
                flags: CAPTURE_FLAG_HAS_NAMESPACE | CAPTURE_FLAG_MERGE_ONLY,
            },
            CaptureEntry {
                ident: b"helper".to_vec(),
                flags: CAPTURE_FLAG_HAS_FUNCTION
                    | CAPTURE_FLAG_HAS_NON_FUNCTION
                    | CAPTURE_FLAG_FROM_ARRIVAL,
            },
            CaptureEntry { ident: b"legacy".to_vec(), flags: CAPTURE_FLAG_FROM_SHADOW },
            CaptureEntry { ident: b"swap".to_vec(), flags: CAPTURE_FLAG_HAS_GREEDY_TEMPLATE },
        ],
        shadowed_roots: vec![b"acme".to_vec(), b"legacy".to_vec()],
        arrivals: vec![ArrivalEntry {
            ident: b"helper".to_vec(),
            movers: vec![
                ArrivalMover { unit: u1, post_ns: vec![b"acme".to_vec()] },
                ArrivalMover { unit: u2, post_ns: vec![b"acme".to_vec(), b"sub".to_vec()] },
            ],
        }],
    };
    part.validate().unwrap();
    assert!(part.entry(b"detail").unwrap().is_merge_only());
    assert!(part.entry(b"helper").unwrap().has_non_function());
    assert!(part.is_root_shadowed(b"acme"));
    assert!(!part.is_root_shadowed(b"other"));
    assert_eq!(part.arrival(b"helper").unwrap().movers.len(), 2);

    let row = part.into_row();
    assert_eq!(row.kind, BASIS_KIND_CAPTURE);
    assert_eq!(CapturePart::from_bytes(&row.payload).unwrap(), part);

    // Operator name in CapturePart is rejected (09 §6.2 R5).
    let op_part = CapturePart {
        entries: vec![CaptureEntry {
            ident: b"operator==".to_vec(),
            flags: CAPTURE_FLAG_HAS_FUNCTION,
        }],
        shadowed_roots: vec![],
        arrivals: vec![],
    };
    assert!(op_part.validate().is_err());

    // Invalid flag combinations rejected.
    let bad_zero = CapturePart {
        entries: vec![CaptureEntry { ident: b"x".to_vec(), flags: 0 }],
        shadowed_roots: vec![],
        arrivals: vec![],
    };
    assert!(bad_zero.validate().is_err());
    let bad_reserved = CapturePart {
        entries: vec![CaptureEntry { ident: b"x".to_vec(), flags: 0x81 }],
        shadowed_roots: vec![],
        arrivals: vec![],
    };
    assert!(bad_reserved.validate().is_err());
    let bad_merge = CapturePart {
        entries: vec![CaptureEntry {
            ident: b"x".to_vec(),
            flags: CAPTURE_FLAG_HAS_NAMESPACE
                | CAPTURE_FLAG_HAS_NON_FUNCTION
                | CAPTURE_FLAG_MERGE_ONLY,
        }],
        shadowed_roots: vec![],
        arrivals: vec![],
    };
    assert!(bad_merge.validate().is_err());

    // Empty CapturePart rejected.
    assert_eq!(CapturePart::from_bytes(&[0, 0, 0]).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn opcapture_and_opcapture_all_round_trip_and_guards() {
    let opcap = OpCapturePart {
        entries: vec![
            OpCaptureEntry {
                name: b"operator==".to_vec(),
                namespaces: vec![
                    vec![b"acme".to_vec()],
                    vec![b"acme".to_vec(), b"sub".to_vec()],
                ],
            },
            OpCaptureEntry { name: b"swap".to_vec(), namespaces: vec![vec![b"acme".to_vec()]] },
        ],
    };
    opcap.validate().unwrap();
    let r1 = opcap.into_row();
    assert_eq!(r1.kind, BASIS_KIND_OPCAPTURE);
    assert_eq!(OpCapturePart::from_bytes(&r1.payload).unwrap(), opcap);

    let opall = OpCaptureAllPart {
        names: vec![b"operator==".to_vec(), b"operator|".to_vec(), b"swap".to_vec()],
    };
    opall.validate().unwrap();
    assert!(opall.contains(b"operator|"));
    assert!(!opall.contains(b"operator+"));
    let r2 = opall.into_row();
    assert_eq!(r2.kind, BASIS_KIND_OPCAPTURE_ALL);
    assert_eq!(OpCaptureAllPart::from_bytes(&r2.payload).unwrap(), opall);

    // Embedded in a FileBasisPart round-trips cleanly.
    let fp = FileBasisPart {
        file: b"/src/a.cpp".to_vec(),
        blocks: vec![],
        extensions: vec![r1, r2],
    };
    let bytes = fp.to_bytes();
    assert_eq!(FileBasisPart::from_bytes(&bytes).unwrap(), fp);

    // Empty rows rejected.
    assert_eq!(OpCapturePart::from_bytes(&[0]).unwrap_err().kind, ErrorKind::Malformed);
    assert_eq!(OpCaptureAllPart::from_bytes(&[0]).unwrap_err().kind, ErrorKind::Malformed);
}
