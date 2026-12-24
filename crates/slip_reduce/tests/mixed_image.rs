//! Normative tests for mixed-image basis refusal in `slip_reduce`
//! (`spec/edits.md` §8, M4; WP-464).
//!
//! Mixing shards from different base images in one reduce invocation is an
//! internal consistency error (`ReduceError::Input`), never a site outcome or
//! plan-time refusal. A homogeneous set of shards all carrying the same
//! `base_image` reduces normally and emits a non-flat `EditSet` (`flat: None`).

mod common;

use common::*;
use slip_model::Status;
use slip_model::editset::SetState;
use slip_reduce::ReduceError;

const A: &str = "/s/a.cc";

fn input_error(r: Result<slip_reduce::Reduced, ReduceError>) -> String {
    match r {
        Err(ReduceError::Input { message, .. }) => message,
        other => panic!("expected ReduceError::Input (internal consistency error), got {other:?}"),
    }
}

#[test]
fn m4_reduce_refuses_mixed_image_basis_none_and_some() {
    let mut s0 =
        ShardB::new(0).seed(d(1)).claim(replace(A, 0, 1, vec![lit("x")]).subjects(&[d(1)])).build();
    s0.base_image = None;

    let mut s1 =
        ShardB::new(1).seed(d(1)).claim(replace(A, 0, 1, vec![lit("x")]).subjects(&[d(1)])).build();
    s1.base_image = Some(d(0xaa));

    let msg = input_error(run(&script(), &Store::new(vec![s0, s1]), "mixed_none_some"));
    assert!(msg.contains("mixed-image basis"), "expected mixed-image basis error, got: {msg}");
}

#[test]
fn m4_reduce_refuses_mixed_image_basis_two_distinct_images() {
    let mut s0 =
        ShardB::new(0).seed(d(1)).claim(replace(A, 0, 1, vec![lit("x")]).subjects(&[d(1)])).build();
    s0.base_image = Some(d(0x11));

    let mut s1 =
        ShardB::new(1).seed(d(1)).claim(replace(A, 0, 1, vec![lit("x")]).subjects(&[d(1)])).build();
    s1.base_image = Some(d(0x22));

    let msg = input_error(run(&script(), &Store::new(vec![s0, s1]), "mixed_two_images"));
    assert!(msg.contains("mixed-image basis"), "expected mixed-image basis error, got: {msg}");
}

#[test]
fn m4_reduce_refuses_mixed_image_basis_even_when_one_shard_diagnosed() {
    let mut s0 =
        ShardB::new(0).seed(d(1)).claim(replace(A, 0, 1, vec![lit("x")]).subjects(&[d(1)])).build();
    s0.base_image = Some(d(0x11));

    let mut s1 = ShardB::new(1).status(Status::Diagnosed).build();
    s1.base_image = Some(d(0x22));

    let msg = input_error(run(&script(), &Store::new(vec![s0, s1]), "mixed_diagnosed"));
    assert!(msg.contains("mixed-image basis"), "expected mixed-image basis error, got: {msg}");
}

/// The pool writes a failed shard for a job without an answer. It names no
/// image, and that is no reading of T(0).
#[test]
fn wp758_a_failed_shard_observed_no_image() {
    let mut s0 =
        ShardB::new(0).seed(d(1)).claim(replace(A, 0, 1, vec![lit("x")]).subjects(&[d(1)])).build();
    s0.base_image = Some(d(0x77));
    let s1 = ShardB::new(1).status(Status::Failed).build();

    let reduced = run(&script(), &Store::new(vec![s0, s1]), "failed_no_image").unwrap();
    assert_eq!(reduced.edits.edits.len(), 1);
}

#[test]
fn m4_reduce_accepts_homogeneous_base_image_and_emits_non_flat() {
    let mut s0 =
        ShardB::new(0).seed(d(1)).claim(replace(A, 0, 1, vec![lit("x")]).subjects(&[d(1)])).build();
    s0.base_image = Some(d(0x77));

    let mut s1 =
        ShardB::new(1).seed(d(1)).claim(replace(A, 0, 1, vec![lit("x")]).subjects(&[d(1)])).build();
    s1.base_image = Some(d(0x77));

    let reduced = run(&script(), &Store::new(vec![s0, s1]), "homogeneous_image")
        .expect("homogeneous base_image reduces cleanly");
    assert_eq!(reduced.edits.state, SetState::Accepted);
    assert!(reduced.edits.flat.is_none(), "reduce never emits a flat EditSet (Condition 1)");
    assert_eq!(reduced.edits.edits.len(), 1);
}

#[test]
fn m4_mixed_image_basis_across_runs_is_refused() {
    let mk = |i: usize, img: u8| {
        let mut s = ShardB::new(i)
            .seed(d(1))
            .claim(replace(A, 0, 1, vec![lit("x")]).subjects(&[d(1)]))
            .build();
        s.base_image = Some(d(img));
        s
    };
    let store = Store::new(vec![mk(0, 0x11), mk(1, 0x11), mk(2, 0x22)]);
    let mut o = options("m4_mixed_runs");
    o.fan_in = 2;
    let msg = input_error(slip_reduce::reduce(&script(), REQUEST, PLAN, 0, &store, &o));
    assert!(msg.contains("mixed-image basis"), "{msg}");
}
