//! `slip_reduce::batch`: one edit set of the sets of several renames
//! (`spec/landed/edits/WP-1005.md` §3). Each set is made by reduce, from
//! shards written by hand. Work package WP-1005.

mod common;

use common::*;
use slip_model::editset::{Cause, EditSet, SetState};
use slip_reduce::batch::merge;

const A: &str = "/s/a.cc";
const B: &str = "/s/b.h";

/// The set of one rename: `subject`, its rule, and its claims in one shard.
fn set(subject: u8, rule: (&str, &str), claims: Vec<C>, name: &str) -> EditSet {
    let id = d(subject);
    let shard = ShardB::new(0).seed(id).rule(id, function_rule(rule.0, rule.1));
    let shard = claims.into_iter().fold(shard, |s, c| s.claim(c.subjects(&[id])));
    ok(&rename(), vec![shard], name)
}

fn to(path: &str, lo: u64, text: &str) -> C {
    replace(path, lo, lo + 1, vec![lit(text)])
}

fn places(set: &EditSet, of: &[slip_model::edits::Place]) -> Vec<(String, u64, u64)> {
    let path = |f: u64| String::from_utf8_lossy(&set.files[f as usize].path).into_owned();
    of.iter().map(|p| (path(p.file), p.lo, p.hi)).collect()
}

/// The edits, files and rules of both, whichever comes first.
#[test]
fn wp1005_two_accepted_sets_are_one() {
    let one = set(1, ("f", "g"), vec![to(A, 10, "g"), to(A, 30, "g")], "batch-one");
    let two = set(2, ("p", "q"), vec![to(A, 20, "q"), to(B, 5, "q")], "batch-two");
    let both = merge(&[one.clone(), two.clone()]).unwrap();
    assert_eq!(both.state, SetState::Accepted);
    assert_eq!(edits(&both), [e(A, 10, 11), e(A, 20, 21), e(A, 30, 31), e(B, 5, 6)]);
    assert_eq!(both.subjects.iter().filter(|s| s.rule.is_some()).count(), 2);
    assert_eq!((both.subjects.len(), both.refusals.len()), (2, 0));
    assert_eq!((counter(&both, "reduce.edits"), counter(&both, "reduce.files")), (4, 2));
    // The other order: only the shards that it names are the first set's.
    let other = merge(&[two, one.clone()]).unwrap();
    assert_eq!(EditSet { basis: both.basis, ..other }, both);
    let alone = merge(std::slice::from_ref(&one)).unwrap();
    assert_eq!((alone.edits, alone.rules, alone.files), (one.edits, one.rules, one.files));
}

/// What one rename must leave and another edits is no longer left.
#[test]
fn wp1005_a_kept_place_that_the_other_edits() {
    let one = set(
        1,
        ("f", "g"),
        vec![to(A, 10, "g"), keep(A, 20, 21), keep(A, 40, 41), unresolved(B, 5, 6)],
        "batch-keep",
    );
    let two = set(2, ("p", "q"), vec![to(A, 20, "q"), to(B, 5, "q")], "batch-edit");
    let both = merge(&[one, two]).unwrap();
    assert_eq!(both.state, SetState::Accepted);
    assert_eq!(places(&both, &both.kept), [e(A, 40, 41)]);
    assert_eq!(places(&both, &both.unresolved), []);
}

/// Two renames of one byte, and two rules of one key, are refused.
#[test]
fn wp1005_two_renames_that_do_not_stand_together() {
    let one = set(1, ("f", "g"), vec![to(A, 10, "g")], "batch-byte");
    let two = set(2, ("p", "q"), vec![to(A, 10, "q")], "batch-same-byte");
    let both = merge(&[one.clone(), two]).unwrap();
    assert_eq!((both.state, causes(&both)), (SetState::Refused, vec![Cause::Contested]));
    assert!(both.edits.is_empty());
    refusal_at(&both, Cause::Contested, A, 10, 11);

    let two = set(2, ("f", "q"), vec![to(A, 20, "q")], "batch-same-key");
    let both = merge(&[one, two]).unwrap();
    assert_eq!((both.state, causes(&both)), (SetState::Refused, vec![Cause::RuleConflict]));
}

/// One refused set refuses the whole, with its causes.
#[test]
fn wp1005_a_refused_set_refuses_the_batch() {
    let one = set(1, ("f", "g"), vec![to(A, 10, "g")], "batch-good");
    let two = set(2, ("p", "q"), vec![to(A, 20, "q"), refuse(B, 5, 6)], "batch-bad");
    assert_eq!(two.state, SetState::Refused);
    let both = merge(&[one, two.clone()]).unwrap();
    assert_eq!((both.state, causes(&both)), (SetState::Refused, causes(&two)));
    assert!(both.edits.is_empty());
}

/// Sets of two rounds, and a file with two contents, are errors.
#[test]
fn wp1005_sets_that_are_not_of_one_run() {
    let one = set(1, ("f", "g"), vec![to(A, 10, "g")], "batch-run");
    let mut two = set(2, ("p", "q"), vec![to(A, 20, "q")], "batch-round");
    two.round += 1;
    assert!(merge(&[one.clone(), two.clone()]).unwrap_err().contains("one round"));
    two.round -= 1;
    two.files[0].content = d(9);
    assert!(merge(&[one, two]).unwrap_err().contains("different bytes"));
    assert!(merge(&[]).is_err());
}
