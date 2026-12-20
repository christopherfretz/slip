//! Review probes: each condition of the matched-pending-default rule
//! refuses on its own when every other condition holds.
use super::*;

fn refused(c: &Case, what: &str) {
    assert!(c.run().is_err(), "{what}: waived");
    assert!(!c.not_waived().is_empty(), "{what}: not_waived empty");
}

#[test]
fn zz_wp486_kinds_must_be_equal_on_both_sides() {
    let mut c = pending_default();
    c.post[0].kinds = vec![KeyKind::Function];
    refused(&c, "Specialisation vs Function");
}

#[test]
fn zz_wp486_kind_must_be_a_function_or_specialisation() {
    let mut c = pending_default();
    for k in [&mut c.pre[0], &mut c.post[0]] {
        k.kinds = vec![KeyKind::Substitution];
    }
    refused(&c, "Substitution on both sides");
}

#[test]
fn zz_wp486_subst_kind_must_be_default_argument() {
    let mut c = pending_default();
    for k in [&mut c.pre[0], &mut c.post[0]] {
        k.subst_kind = "class".into();
    }
    refused(&c, "subst_kind class on both sides");
}

#[test]
fn zz_wp486_positions_must_be_nonempty_on_both_sides() {
    let mut c = pending_default();
    for k in [&mut c.pre[0], &mut c.post[0]] {
        k.pending_defaults = vec![];
    }
    refused(&c, "empty on both sides");
}
