use super::*;
use crate::Shards;
use crate::fold::{Body, FoldOptions, NoFiles, Wraps, Written, fold};
use crate::ladder::Range;
use slip_model::migrate::{MigrateRule, StayEntry};
use slip_model::transform::Ownership;

struct Empty;
impl Shards for Empty {
    fn len(&self) -> usize {
        0
    }
    fn observer(&self, _: usize) -> Digest {
        unreachable!()
    }
    fn open(&self, _: usize) -> Result<Option<Vec<u8>>, String> {
        unreachable!()
    }
}

fn key(n: u8) -> Digest {
    Digest([n; 32])
}

/// A fold in which each of `stays` stays by its rule and arm, with the ties `ties`.
fn plan(stays: &[(u8, StayReason, &str)], ties: &[(u8, u8)]) -> FoldOutput {
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let files = Ownership { owned: vec![b"/src".to_vec()], readonly: vec![] };
    let mut options = FoldOptions::new(rule, files, Wraps::Wired);
    let mut out = fold(&Empty, &BTreeMap::new(), &NoFiles, &mut options).unwrap();
    let mut table = Physical::default();
    for &(a, b) in ties {
        table.tie(key(a), key(b));
    }
    out.physical = Some(table);
    for &(n, rule, arm) in stays {
        out.stay_set.entries.push(StayEntry { key: key(n), reasons: vec![rule] });
        out.stay_why.push(StayWhy {
            key: key(n),
            name: format!("legacy::e{n}"),
            rule: Some(rule),
            arm: arm.into(),
            via: vec![],
            via_count: 0,
            at: None,
        });
        if rule != StayReason::S1Dependency {
            out.stayer_units.push(key(n));
        }
    }
    out
}

/// The roots with their followers, and how many followers there are in all.
fn counted(out: &FoldOutput) -> (Vec<(u8, u64)>, usize) {
    let of = out.stay_roots().unwrap();
    (of.roots.iter().map(|r| (r.why.key.0[0], r.followers)).collect(), of.followers.len())
}

const S2: (StayReason, &str) = (StayReason::S2DeclaredOnly, "declared_only");
const PIN: (StayReason, &str) = (StayReason::S6Pin, "pin");
const TIE: (StayReason, &str) = (StayReason::S7Primary, "primary_to_dependent");
const FRIEND: (StayReason, &str) = (StayReason::PhysicalFriend, "physical_friend");

fn stay(n: u8, (rule, arm): (StayReason, &'static str)) -> (u8, StayReason, &'static str) {
    (n, rule, arm)
}

/// The first path of a follower names one root. The ties lead from each of the two to it.
#[test]
fn wp1068_a_follower_counts_for_each_root_that_reaches_it_and_once_in_all() {
    let stays = [
        stay(1, S2),
        stay(2, FRIEND),
        stay(3, TIE),
        stay(4, PIN),
        stay(5, PIN),
        stay(6, PIN),
        stay(7, TIE),
    ];
    // 1 - 2 - 3 - 4, and 6 - 7. Nothing is tied to 5.
    let out = plan(&stays, &[(1, 2), (2, 3), (3, 4), (6, 7)]);
    assert_eq!(counted(&out), (vec![(1, 2), (4, 2), (6, 1), (5, 0)], 3));
    // The ties go on through a root.
    let out = plan(&stays, &[(1, 2), (2, 5), (5, 3), (3, 7)]);
    assert_eq!(counted(&out), (vec![(1, 3), (5, 3), (4, 0), (6, 0)], 3));
}

/// What the judge kept back stays in the report and is not in the stay set. An entity
/// that its unit's text writes is neither a root nor a follower.
#[test]
fn wp1068_only_what_the_fold_keeps_by_a_rule_is_a_root() {
    let text = (StayReason::S7Primary, UNIT_TEXT);
    let mut out = plan(&[stay(1, PIN), stay(2, text), stay(3, TIE)], &[(1, 3)]);
    out.stay_why.push(StayWhy { key: key(9), rule: None, ..out.stay_why[0].clone() });
    out.stay_why.push(StayWhy { key: key(8), ..out.stay_why[0].clone() });
    assert_eq!(counted(&out), (vec![(1, 1)], 1));
    out.physical = None;
    assert!(out.stay_roots().is_none());
}

/// A dependency stays always. It is a root only if something of the program follows it.
#[test]
fn wp1068_a_dependency_is_a_root_only_with_followers() {
    let dependency = (StayReason::S1Dependency, "dependency");
    let stays = [stay(1, dependency), stay(2, dependency), stay(3, FRIEND)];
    assert_eq!(counted(&plan(&stays, &[(2, 3)])), (vec![(2, 1)], 1));
}

/// An owned unit that a dependency declares too stays by the same rule. It is one of the
/// units that the run accounts for, so it is a root without followers too.
#[test]
fn wp1068_an_owned_unit_that_is_a_dependency_too_is_a_root_without_followers() {
    let dependency = (StayReason::S1Dependency, "dependency");
    let mut out = plan(&[stay(1, dependency), stay(2, dependency)], &[]);
    out.stayer_units.push(key(2));
    assert_eq!(counted(&out), (vec![(2, 0)], 0));
}

#[test]
fn wp1068_the_direct_followers_have_the_kind_of_their_tie() {
    let mut table = Physical::default();
    for (a, b) in [(1, 2), (1, 3), (2, 4), (1, 5)] {
        table.tie(key(a), key(b));
    }
    table.edge_kinds.insert(unordered_link(key(1), key(3)), "friend_first");
    let mut body = Body::default();
    body.subjects.extend([1, 6].map(key));
    let site = Range { path: b"/a.h".to_vec(), lo: 1, hi: 2 };
    table.bodies.sites.insert(site.clone(), body);
    let row = |n, lo| Written {
        lo,
        hi: lo + 1,
        keys: BTreeSet::from([key(n)]),
        root_name: None,
        root_close: None,
    };
    table.declarations = [(b"/a.h".to_vec(), vec![row(3, 5), row(2, 9)])].into();
    let among: BTreeSet<_> = [2, 3, 4, 6].map(key).into();
    // Without a name the place decides. 5 is no follower, and 4 is not tied to 1.
    let tied = [(key(6), "shared_text"), (key(3), "friend_first"), (key(2), "other")];
    assert_eq!(table.directly_tied(&key(1), &among), tied);
    // Such a body is not written, so it ties nothing.
    table.bodies.sites.get_mut(&site).unwrap().reason = Some("test".into());
    assert_eq!(table.directly_tied(&key(1), &among), tied[1..]);
}

#[test]
fn wp1068_the_place_is_that_of_the_longest_declaration() {
    let row = |lo, hi| Written {
        lo,
        hi,
        keys: BTreeSet::from([key(1)]),
        root_name: None,
        root_close: None,
    };
    let declarations = [
        (b"/a.h".to_vec(), vec![row(3, 10)]),
        (b"/b.h".to_vec(), vec![row(2, 5), row(20, 90), row(100, 170)]),
    ];
    let table = Physical { declarations: declarations.into(), ..Physical::default() };
    let places = table.places(&BTreeSet::from([key(1), key(2)]));
    assert_eq!(places, BTreeMap::from([(key(1), (&b"/b.h"[..], 20))]));
}

/// A tie with one direction leads from the unit to what follows it, and on from there. The
/// roots of two such units are not joined by it.
#[test]
fn wp1123_what_a_macro_writes_follows_its_user_and_not_the_other_way() {
    let local = (StayReason::S7Primary, macro_locals::LOCAL);
    let user = (StayReason::S7Primary, macro_locals::USER);
    let stays = [stay(1, PIN), stay(2, local), stay(3, user), stay(4, TIE), stay(5, PIN)];
    let mut out = plan(&stays, &[(3, 4)]);
    let table = out.physical.as_mut().unwrap();
    table.follow(key(1), key(2), macro_locals::LOCAL);
    table.follow(key(5), key(2), macro_locals::LOCAL);
    table.follow(key(2), key(3), macro_locals::USER);
    assert_eq!(counted(&out), (vec![(1, 3), (5, 3)], 3));
    let of = out.stay_roots().unwrap();
    assert_eq!(of.followers, [2, 3, 4].map(key).into());
    let held = |n, among: &[u8]| {
        let among = among.iter().copied().map(key).collect();
        out.physical.as_ref().unwrap().followers_of(&key(n), &among)
    };
    assert_eq!(held(1, &[2, 4, 9]), [2, 4].map(key).into());
    assert_eq!(held(3, &[1, 2, 4]), [4].map(key).into());
    let tied = out.physical.as_ref().unwrap().directly_tied(&key(1), &of.followers);
    assert_eq!(tied, [(key(2), macro_locals::LOCAL)]);
}
