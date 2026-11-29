//! Pure unit tests for `slip_verify::claims` (`Declared` assumption checks
//! and root-site matching without Kiln). Work package WP-186.

use slip_model::claims::{
    AssumedSite, AssumedValue, BytePlace, ClaimKind, RootAssumption, RootShape, TypedClaim,
};
use slip_model::declared::Declared;
use slip_verify::claims::{
    FindingReason, RootSiteReport, match_assumed_sites, validate_claim_assumptions,
};

#[test]
fn validate_claim_rejects_undeclared_and_mismatched_assumptions() {
    let shape = RootShape::new("Switch::isOn", vec![AssumedValue::Signed(1)]);
    let other_shape = RootShape::new("Switch::isOn", vec![AssumedValue::Signed(2)]);
    let decl = Declared::none()
        .with_assumptions(vec![RootAssumption::new(
            shape.clone(),
            AssumedValue::Bool(true),
            "retired",
        )])
        .unwrap();

    // Matching assumption passes.
    let ok = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: BytePlace::new(b"a.cpp", 0, 10),
        assumed: vec![AssumedSite {
            place: BytePlace::new(b"a.cpp", 0, 10),
            shape: shape.clone(),
            value: AssumedValue::Bool(true),
        }],
    };
    assert!(validate_claim_assumptions(&ok, &decl).is_ok());

    // Undeclared assumption fails with UndeclaredAssumption.
    let undecl = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: BytePlace::new(b"a.cpp", 0, 10),
        assumed: vec![AssumedSite {
            place: BytePlace::new(b"a.cpp", 2, 8),
            shape: other_shape.clone(),
            value: AssumedValue::Bool(true),
        }],
    };
    assert_eq!(
        validate_claim_assumptions(&undecl, &decl).map_err(|b| *b),
        Err((
            FindingReason::UndeclaredAssumption { shape: other_shape },
            BytePlace::new(b"a.cpp", 2, 8),
        ))
    );

    // Value mismatch fails with AssumptionValueMismatch.
    let wrong_val = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: BytePlace::new(b"a.cpp", 0, 10),
        assumed: vec![AssumedSite {
            place: BytePlace::new(b"a.cpp", 2, 8),
            shape: shape.clone(),
            value: AssumedValue::Bool(false),
        }],
    };
    assert_eq!(
        validate_claim_assumptions(&wrong_val, &decl).map_err(|b| *b),
        Err((
            FindingReason::AssumptionValueMismatch {
                shape,
                declared: AssumedValue::Bool(true),
                claimed: AssumedValue::Bool(false),
            },
            BytePlace::new(b"a.cpp", 2, 8),
        ))
    );
}

#[test]
fn match_assumed_sites_rejects_non_root_site() {
    let shape = RootShape::new("flag", vec![]);
    let roots = vec![RootSiteReport {
        place: BytePlace::new(b"a.cpp", 10, 16),
        expr_id: 0,
        shape: shape.clone(),
        value: AssumedValue::Bool(true),
        dropped_calls: vec![],
    }];
    let ok_site = AssumedSite {
        place: BytePlace::new(b"a.cpp", 10, 16),
        shape: shape.clone(),
        value: AssumedValue::Bool(true),
    };
    assert_eq!(match_assumed_sites(&[ok_site], &roots).unwrap().len(), 1);

    let bogus_site = AssumedSite {
        place: BytePlace::new(b"a.cpp", 50, 56),
        shape: shape.clone(),
        value: AssumedValue::Bool(true),
    };
    assert_eq!(
        match_assumed_sites(&[bogus_site], &roots).map_err(|b| *b),
        Err((FindingReason::AssumedSiteNotARoot { shape }, BytePlace::new(b"a.cpp", 50, 56)))
    );
}
