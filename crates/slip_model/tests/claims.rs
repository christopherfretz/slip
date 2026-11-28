//! Binary and JSON round-trip and invariant tests for typed claims and
//! `Declared.assumptions` (section id 3 on `DECL`). Work package WP-186.

use slip_model::claims::{
    AssumedSite, AssumedValue, AssumptionError, BytePlace, ClaimKind, FloatFormatTag, LogicalOp,
    RootAssumption, RootShape, TypedClaim, claims_from_json, claims_to_json, decode_claims_section,
    encode_claims_section, encode_root_assumption,
};
use slip_model::container::{HEADER_LEN, Writer};
use slip_model::declared::{Declared, DeclaredError};
use slip_model::formats::{dump, undump};
use slip_model::json::{self, Value};
use slip_model::wire::{Encoder, ErrorKind};

fn sample_assumptions() -> Vec<RootAssumption> {
    vec![
        RootAssumption::new(
            RootShape::new("Switch::isOn", vec![AssumedValue::Bytes(b"fast_path".to_vec())]),
            AssumedValue::Bool(true),
            "fast_path flag retired on",
        ),
        RootAssumption::new(
            RootShape::new(
                "acme::level",
                vec![AssumedValue::Signed(-1), AssumedValue::Unsigned(4)],
            ),
            AssumedValue::Signed(2),
            "production level pinned to 2",
        ),
        RootAssumption::new(
            RootShape::new("acme::scale", vec![]),
            AssumedValue::f64_val(-0.0),
            "negative zero preserved",
        ),
        RootAssumption::new(
            RootShape::new("acme::tag", vec![AssumedValue::NullPtr]),
            AssumedValue::NullPtr,
            "null sentinel",
        ),
    ]
}

fn decl_with_sections(sections: &[(u64, &[u8])]) -> Vec<u8> {
    let mut w = Writer::new(*b"DECL", 2);
    for (id, p) in sections {
        w.section(*id, p);
    }
    w.finish()
}

fn empty_declared_payload() -> Vec<u8> {
    vec![0, 0, 0, 0, 0, 0]
}

#[test]
fn declared_assumptions_binary_and_json_round_trip() {
    let x = Declared::none().with_assumptions(sample_assumptions()).unwrap();
    x.validate().unwrap();
    let bytes = x.to_bytes();
    let back = Declared::from_bytes(&bytes).unwrap();
    assert_eq!(back, x);
    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"assumptions\""), "{text}");
    let v = json::parse(text.as_bytes()).unwrap();
    assert_eq!(Declared::from_json(&v).unwrap(), x);
    assert_eq!(undump(&v).unwrap(), bytes);
}

#[test]
fn declared_without_assumptions_omits_section_3() {
    let x = Declared::none();
    let bytes = x.to_bytes();
    let text = dump(&bytes).unwrap();
    assert!(!text.contains("\"assumptions\""), "{text}");
    assert_eq!(bytes, decl_with_sections(&[(1, &empty_declared_payload())]));
}

#[test]
fn declared_assumptions_rejects_empty_section_3() {
    let empty_sec = [0u8];
    let bytes = decl_with_sections(&[(1, &empty_declared_payload()), (3, &empty_sec)]);
    let err = Declared::from_bytes(&bytes).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert_eq!(err.what, "assumptions section is empty");
    assert_eq!(err.offset, HEADER_LEN + 1 + 1 + 6 + 1 + 1);

    let mut v = Declared::none().with_assumptions(sample_assumptions()).unwrap().to_json();
    let Value::Object(top) = &mut v else { unreachable!() };
    let Value::Object(secs) = &mut top[2].1 else { unreachable!() };
    secs[1].1 = Value::Array(vec![]);
    let jerr = Declared::from_json(&v).unwrap_err();
    assert_eq!(jerr.path, "sections.assumptions");
    assert_eq!(jerr.message, "assumptions section is empty");
}

#[test]
fn declared_assumptions_rejects_unsorted_duplicate_empty_and_non_canonical_float() {
    let mut a = sample_assumptions();
    a.swap(0, 1);
    assert_eq!(
        Declared::none().with_assumptions(a.clone()),
        Err(DeclaredError::Assumptions(AssumptionError::NotAscending { index: 1 }))
    );

    // Binary + JSON check for unsorted assumptions.
    let mut e = Encoder::new();
    e.count(a.len());
    for item in &a {
        encode_root_assumption(&mut e, item);
    }
    let bytes = decl_with_sections(&[(1, &empty_declared_payload()), (3, e.as_bytes())]);
    let err = Declared::from_bytes(&bytes).unwrap_err();
    assert_eq!(
        (err.kind, err.what),
        (ErrorKind::Malformed, "assumptions are not strictly ascending")
    );

    // Duplicate shape.
    let dup = vec![
        RootAssumption::new(RootShape::new("f", vec![]), AssumedValue::Bool(true), "r1"),
        RootAssumption::new(RootShape::new("f", vec![]), AssumedValue::Bool(false), "r2"),
    ];
    assert_eq!(
        Declared::none().with_assumptions(dup.clone()),
        Err(DeclaredError::Assumptions(AssumptionError::DuplicateShape { first: 0, second: 1 }))
    );
    let mut e = Encoder::new();
    e.count(dup.len());
    for item in &dup {
        encode_root_assumption(&mut e, item);
    }
    let bytes = decl_with_sections(&[(1, &empty_declared_payload()), (3, e.as_bytes())]);
    let err = Declared::from_bytes(&bytes).unwrap_err();
    assert_eq!(
        (err.kind, err.what),
        (ErrorKind::Malformed, "duplicate assumption for one root shape")
    );

    // Empty callee.
    assert_eq!(
        Declared::none().with_assumptions(vec![RootAssumption::new(
            RootShape::new("", vec![]),
            AssumedValue::Bool(true),
            "r"
        )]),
        Err(DeclaredError::Assumptions(AssumptionError::EmptyCallee { index: 0 }))
    );

    // Empty reason.
    assert_eq!(
        Declared::none().with_assumptions(vec![RootAssumption::new(
            RootShape::new("f", vec![]),
            AssumedValue::Bool(true),
            ""
        )]),
        Err(DeclaredError::Assumptions(AssumptionError::EmptyReason { index: 0 }))
    );

    // Non-canonical float padding bits (x87 80-bit float with bit 80 set).
    let bad_float = AssumedValue::Float { format: FloatFormatTag::X87Extended, bits: 1u128 << 80 };
    assert_eq!(
        Declared::none().with_assumptions(vec![RootAssumption::new(
            RootShape::new("f", vec![]),
            bad_float.clone(),
            "r"
        )]),
        Err(DeclaredError::Assumptions(AssumptionError::NonCanonicalFloat { index: 0 }))
    );
    let mut e = Encoder::new();
    e.count(1);
    encode_root_assumption(
        &mut e,
        &RootAssumption::new(RootShape::new("f", vec![]), bad_float, "r"),
    );
    let bytes = decl_with_sections(&[(1, &empty_declared_payload()), (3, e.as_bytes())]);
    let err = Declared::from_bytes(&bytes).unwrap_err();
    assert_eq!(
        (err.kind, err.what),
        (ErrorKind::Malformed, "float value has non-zero padding bits")
    );
}

#[test]
fn typed_claims_binary_and_json_round_trip() {
    let claims = vec![
        TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: BytePlace::new(b"a.cpp", 10, 20),
            assumed: vec![AssumedSite {
                place: BytePlace::new(b"a.cpp", 10, 20),
                shape: RootShape::new("flag", vec![AssumedValue::Signed(1)]),
                value: AssumedValue::Bool(true),
            }],
        },
        TypedClaim {
            kind: ClaimKind::Decided(false),
            place: BytePlace::new(b"a.cpp", 30, 45),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Constant(AssumedValue::Unsigned(42)),
            place: BytePlace::new(b"a.cpp", 50, 60),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::SameValue { landed: BytePlace::new(b"a.cpp", 70, 75) },
            place: BytePlace::new(b"a.cpp", 70, 73),
            assumed: vec![],
        },
    ];
    let bytes = encode_claims_section(&claims);
    assert_eq!(decode_claims_section(&bytes).unwrap(), claims);

    let j = claims_to_json(&claims);
    let text = json::write_pretty(&j).unwrap();
    let parsed = json::parse(text.as_bytes()).unwrap();
    assert_eq!(claims_from_json(&parsed).unwrap(), claims);
}

#[test]
fn typed_claims_reject_unsorted_and_duplicate_assumed_sites() {
    let s1 = AssumedSite {
        place: BytePlace::new(b"a.cpp", 10, 20),
        shape: RootShape::new("f", vec![]),
        value: AssumedValue::Bool(true),
    };
    let s2 = AssumedSite {
        place: BytePlace::new(b"a.cpp", 25, 35),
        shape: RootShape::new("g", vec![]),
        value: AssumedValue::Bool(false),
    };
    let unsorted = vec![TypedClaim {
        kind: ClaimKind::Decided(true),
        place: BytePlace::new(b"a.cpp", 0, 50),
        assumed: vec![s2.clone(), s1.clone()],
    }];
    let err = decode_claims_section(&encode_claims_section(&unsorted)).unwrap_err();
    assert_eq!(
        (err.kind, err.what),
        (ErrorKind::Malformed, "assumed sites are not strictly ascending by place")
    );
    let jerr = claims_from_json(&claims_to_json(&unsorted)).unwrap_err();
    assert_eq!(jerr.path, "[0].assumed[1]");

    let dup = vec![TypedClaim {
        kind: ClaimKind::Decided(true),
        place: BytePlace::new(b"a.cpp", 0, 50),
        assumed: vec![s1.clone(), s1],
    }];
    let err = decode_claims_section(&encode_claims_section(&dup)).unwrap_err();
    assert_eq!(
        (err.kind, err.what),
        (ErrorKind::Malformed, "duplicate assumed site for one place")
    );
    let jerr = claims_from_json(&claims_to_json(&dup)).unwrap_err();
    assert_eq!(jerr.path, "[0].assumed[1]");
}
