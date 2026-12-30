//! `spec/verify.md` §3, §4, §4.1, §4.2 and §6 over unit lists written by
//! hand. Each test names the
//! step or sentence it covers.

use slip_model::digests::{
    AltDigests, AltGroupSum, Alternate, Digests, Group, GroupClass, SCHEME, Unit, alt_group_units,
    group_digest, tu_alt_digest, tu_digest,
};
use slip_model::keys::Key;
use slip_model::names::NamesEntry;
use slip_model::relaxed::{KeptPart, MemberContent};
use slip_model::verdict::{
    Finding, FindingKind, OneSidedDerived, OneSidedSide, Verdict, VerdictKind,
};
use slip_model::{Digest, Outcome, Phase, Shard, Status};
use slip_verify::compare::{NO_REASON, REASON_MAX, contents_differ};
use slip_verify::{
    AtSums, CompareError, Comparison, Exemptions, at_sums, comparable, compare_groups,
    compare_groups_kept, compare_groups_with_alternates, names_changed, taken_alternates,
    unverifiable, verdict, verified,
};

use FindingKind::{
    Added, Changed, DerivedChanged, DerivedIndeterminate, DerivedOnlyPost, DerivedOnlyPre,
    Indeterminate, Removed, SideEffectUnplaced,
};
use GroupClass::{Declared, Derived, Tu};

// ---------------------------------------------------------------------------
// Helpers

fn key(n: u8) -> Digest {
    let mut b = [0u8; 32];
    b[0] = 0x10;
    b[1] = n;
    Digest(b)
}

fn dg(n: u8) -> Digest {
    let mut b = [0u8; 32];
    b[0] = 0x20;
    b[1] = n;
    Digest(b)
}

fn u(k: u8, d: u8) -> Unit {
    Unit { key: key(k), digest: dg(d), flags: 0 }
}

fn ui(k: u8, d: u8) -> Unit {
    Unit { key: key(k), digest: dg(d), flags: Unit::INDETERMINATE }
}

/// A unit marked "emitted unreferenced" (WP-155).
fn ue(k: u8, d: u8) -> Unit {
    Unit { key: key(k), digest: dg(d), flags: Unit::EMITTED }
}

/// A well-formed group: units sorted, `count` and `digest` computed.
fn group(class: GroupClass, file: &str, units: &[Unit]) -> Group {
    let mut units = units.to_vec();
    units.sort_unstable();
    units.dedup();
    Group {
        class,
        file: file.as_bytes().to_vec(),
        count: units.len() as u64,
        indeterminate: units.iter().filter(|u| u.is_indeterminate()).count() as u64,
        digest: group_digest(&units),
        units: Some(units),
    }
}

fn decl(file: &str, units: &[Unit]) -> Group {
    group(Declared, file, units)
}

fn deriv(file: &str, units: &[Unit]) -> Group {
    group(Derived, file, units)
}

fn tu(units: &[Unit]) -> Group {
    group(Tu, "", units)
}

fn run(pre: &[Group], post: &[Group], ex: &Exemptions) -> Comparison {
    let p: Vec<&Group> = pre.iter().collect();
    let q: Vec<&Group> = post.iter().collect();
    compare_groups(&p, &q, ex).expect("well-formed groups")
}

fn plain(pre: &[Group], post: &[Group]) -> Comparison {
    run(pre, post, &Exemptions::none())
}

fn ex(changed: &[u8], created: &[u8], removed: &[u8]) -> Exemptions {
    let keys = |l: &[u8]| {
        let mut v: Vec<Digest> = l.iter().map(|&n| key(n)).collect();
        v.sort_unstable();
        v
    };
    Exemptions::new(keys(changed), keys(created), keys(removed)).unwrap()
}

fn f(kind: FindingKind, k: u8, file: &str, pre: Option<u8>, post: Option<u8>) -> Finding {
    Finding {
        kind,
        key: Some(key(k)),
        file: file.as_bytes().to_vec(),
        pre: pre.map(dg),
        post: post.map(dg),
        name: String::new(),
        location: None,
    }
}

fn os(side: OneSidedSide, k: u8, file: &str) -> OneSidedDerived {
    OneSidedDerived {
        side,
        key: key(k),
        file: file.as_bytes().to_vec(),
        name: String::new(),
        site_file: Vec::new(),
        line: 0,
        column: 0,
    }
}

fn none() -> Comparison {
    Comparison {
        findings: vec![],
        only_pre: 0,
        only_post: 0,
        one_sided_derived: vec![],
        used: vec![],
        operands_one_sided: 0,
        notes: vec![],
        accepted: vec![],
        sets_only: vec![],
        assertion_pairs: vec![],
        found_differs: vec![],
        relaxed_stats: slip_verify::RelaxedStats::default(),
        unproven: Vec::new(),
        indeterminate_attempts: Vec::new(),
        recorded_part_differs: 0,
    }
}

/// Without the context of step 2r no record says that a `derived_changed` row
/// differs only in what could be found (WP-908): its key is in `found_differs`.
fn only(findings: Vec<Finding>) -> Comparison {
    let derived = findings.iter().filter(|f| f.kind == DerivedChanged);
    let mut found_differs: Vec<_> = derived.filter_map(|f| f.key).collect();
    found_differs.sort_unstable();
    let relaxed_stats = slip_verify::RelaxedStats {
        found_differs: found_differs.len() as u64,
        ..slip_verify::RelaxedStats::default()
    };
    Comparison { findings, found_differs, relaxed_stats, ..none() }
}

/// `c` with the derived keys `keys`, ascending, in `found_differs` too: those of
/// undecided rows whose units differ (WP-908).
fn and_found(mut c: Comparison, keys: &[u8]) -> Comparison {
    c.found_differs.extend(keys.iter().map(|&n| key(n)));
    c.found_differs.sort_unstable();
    c.relaxed_stats.found_differs = c.found_differs.len() as u64;
    c
}

fn used(keys: &[u8]) -> Comparison {
    Comparison { used: keys.iter().map(|&n| key(n)).collect(), ..none() }
}

/// The verdict is valid under `slip_model`'s invariants
/// (`spec/model.md` §8.3), as the section of a verify shard; and,
/// field by field, under the rules of §6 that this crate relies on.
fn check_valid(v: &Verdict) {
    let shard = Shard {
        observer: dg(1),
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: None,
        counters: vec![],
        digests: Some(Digests { scheme: SCHEME, tu: tu_digest(&[]), groups: vec![], alt: None }),
        verdict: Some(v.clone()),
        edits: None,
        binding: None,
        rule_use: None,
        spellings: None,
        names: Some(slip_model::names::Names::default()),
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
        pins: None,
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
    if let Err(e) = shard.validate() {
        panic!("verdict rejected by slip_model: {e}\n{v:?}");
    }
    match v.kind {
        VerdictKind::Verified => {
            assert_eq!(v.total, 0);
            assert!(v.findings.is_empty());
            assert!(v.reason.is_empty());
        }
        VerdictKind::Mismatch => {
            assert!(v.total >= 1);
            assert!(v.reason.is_empty());
        }
        VerdictKind::Unverifiable => {
            assert!(!v.reason.is_empty());
            assert_eq!(v.total, 0);
            assert!(v.findings.is_empty());
        }
    }
    assert!(v.reason.len() <= REASON_MAX);
    assert!(v.findings.len() as u64 <= v.total);
    for w in v.findings.windows(2) {
        assert!(
            (w[0].kind.rank(), &w[0].file, w[0].key) <= (w[1].kind.rank(), &w[1].file, w[1].key)
        );
        if w[0].key.is_some() {
            assert!((w[0].kind, w[0].key) != (w[1].kind, w[1].key), "one finding per kind and key");
        }
    }
    for x in &v.findings {
        match x.kind {
            Indeterminate => {}
            Changed | DerivedChanged | DerivedIndeterminate | SideEffectUnplaced => {
                assert!(x.key.is_some());
            }
            Removed | DerivedOnlyPre => assert!(x.key.is_some() && x.post.is_none()),
            Added | DerivedOnlyPost => assert!(x.key.is_some() && x.pre.is_none()),
        }
    }
    assert!(v.used.windows(2).all(|w| w[0] < w[1]));
}

// ---------------------------------------------------------------------------
// §4: plain equality

// §4 "verified when there is no finding": equal images.
#[test]
fn s4_equal_images_have_no_finding() {
    let a = [decl("/a.h", &[u(1, 1), u(2, 2)]), deriv("/a.h", &[u(3, 3)]), tu(&[u(4, 4)])];
    assert_eq!(plain(&a, &a), none());
    assert_eq!(plain(&[], &[]), none());
}

// ---------------------------------------------------------------------------
// §4 step 2 and §2.2: each finding, each exemption preventing exactly its own

// §4 step 2: both non-empty and different is `changed`, prevented only by `changed`.
#[test]
fn s4_2_changed_and_its_exemption() {
    let pre = [decl("/a.h", &[u(1, 1), u(2, 2)])];
    let post = [decl("/a.h", &[u(1, 9), u(2, 2)])];
    let found = only(vec![f(Changed, 1, "/a.h", Some(1), Some(9))]);
    assert_eq!(plain(&pre, &post), found);
    assert_eq!(run(&pre, &post, &ex(&[1], &[], &[])), used(&[1]));
    assert_eq!(
        run(&pre, &post, &ex(&[], &[1], &[1])),
        found,
        "created/removed do not prevent changed"
    );
    assert_eq!(run(&pre, &post, &ex(&[2], &[], &[])), found, "another key's exemption");
}

// §4 step 2: Q(k) empty is `removed`, prevented only by `removed`.
#[test]
fn s4_2_removed_and_its_exemption() {
    let pre = [decl("/a.h", &[u(1, 1), u(2, 2)])];
    let post = [decl("/a.h", &[u(2, 2)])];
    let found = only(vec![f(Removed, 1, "/a.h", Some(1), None)]);
    assert_eq!(plain(&pre, &post), found);
    assert_eq!(run(&pre, &post, &ex(&[], &[], &[1])), used(&[1]));
    assert_eq!(
        run(&pre, &post, &ex(&[1], &[1], &[])),
        found,
        "changed/created do not prevent removed"
    );
}

// §4 step 2: P(k) empty is `added`, prevented only by `created`.
#[test]
fn s4_2_added_and_its_exemption() {
    let pre = [decl("/a.h", &[u(2, 2)])];
    let post = [decl("/a.h", &[u(1, 1), u(2, 2)])];
    let found = only(vec![f(Added, 1, "/a.h", None, Some(1))]);
    assert_eq!(plain(&pre, &post), found);
    assert_eq!(run(&pre, &post, &ex(&[], &[1], &[])), used(&[1]));
    assert_eq!(
        run(&pre, &post, &ex(&[1], &[], &[1])),
        found,
        "changed/removed do not prevent added"
    );
}

// §2.2, §6 `used`: an exemption that prevented nothing is not used; only
// the ones that did are, sorted.
#[test]
fn s4_2_used_holds_exactly_the_exemptions_that_prevented_a_finding() {
    let pre = [decl("/a.h", &[u(1, 1), u(2, 2), u(3, 3), u(5, 5)])];
    let post = [decl("/a.h", &[u(1, 9), u(2, 2), u(4, 4), u(5, 5)])];
    // 1 changed, 3 removed, 4 added; 2 and 5 equal.
    let e = ex(&[1, 2, 3], &[4, 5], &[3, 5]);
    assert_eq!(run(&pre, &post, &e), used(&[1, 3, 4]));
    // Without the exemption for 4 the others still are used and 4 is found.
    let e = ex(&[1], &[], &[3]);
    let c = run(&pre, &post, &e);
    assert_eq!(c.used, vec![key(1), key(3)]);
    assert_eq!(c.findings, vec![f(Added, 4, "/a.h", None, Some(4))]);
}

// §2.2: an exemption for a key that differs in no way is not used.
#[test]
fn s4_2_unneeded_exemptions_are_not_used() {
    let a = [decl("/a.h", &[u(1, 1)])];
    assert_eq!(run(&a, &a, &ex(&[1], &[1], &[1])), none());
}

// ---------------------------------------------------------------------------
// §4 step 1: indeterminate

type Case = (Vec<Unit>, Vec<Unit>, &'static str, Option<u8>, Option<u8>);

// §4 step 1: an indeterminate unit in the pre-image only, the post-image
// only, and both; never prevented by any exemption, never `used`. §6:
// `pre`/`post` are the digest of the key's indeterminate unit in that
// image, absent where the image has none; `file` is that of the first
// group holding an indeterminate unit, pre-image first.
#[test]
fn s4_1_indeterminate_on_either_side_is_never_exempt() {
    let all = ex(&[1], &[1], &[1]);
    // (pre units, post units, expected file, pre digest, post digest)
    let cases: [Case; 7] = [
        (vec![ui(1, 1)], vec![u(1, 1)], "/p.h", Some(1), None), // pre only, same digest
        (vec![u(1, 1)], vec![ui(1, 1)], "/q.h", None, Some(1)), // post only
        (vec![ui(1, 1)], vec![ui(1, 1)], "/p.h", Some(1), Some(1)), // both, equal
        (vec![ui(1, 1)], vec![ui(1, 2)], "/p.h", Some(1), Some(2)), // both, different
        (vec![ui(1, 1)], vec![], "/p.h", Some(1), None),        // pre only, absent after
        (vec![], vec![ui(1, 1)], "/q.h", None, Some(1)),        // post only, absent before
        (vec![ui(1, 1), u(1, 2)], vec![u(1, 2)], "/p.h", Some(1), None), // one of two units
    ];
    for (n, (p, q, file, dp, dq)) in cases.into_iter().enumerate() {
        let pre = [decl("/p.h", &p), decl("/x.h", &[u(7, 7)])];
        let post = [decl("/q.h", &q), decl("/x.h", &[u(7, 7)])];
        let mut found = only(vec![f(Indeterminate, 1, file, dp, dq)]);
        found.recorded_part_differs = u64::from(n == 3);
        assert_eq!(plain(&pre, &post), found, "case {n}");
        assert_eq!(run(&pre, &post, &all), found, "case {n} with every exemption");
    }
}

// §4 step 1: "the key takes no further part": one finding per key, even
// with several indeterminate units of it, and no step-2 finding beside it.
#[test]
fn s4_1_one_indeterminate_finding_per_key() {
    let pre = [decl("/a.h", &[ui(1, 1), ui(1, 2)]), decl("/b.h", &[ui(1, 1)])];
    let post = [decl("/a.h", &[u(1, 3)])];
    let c = plain(&pre, &post);
    // §6: three indeterminate occurrences before, none after: no digest.
    assert_eq!(c.findings, vec![f(Indeterminate, 1, "/a.h", None, None)]);
}

/// WP-609: the recorded parts of a key differ if each image has an
/// indeterminate unit of it that the other has not. A key with such a unit in
/// one image only does not count, also when its digest differs from that of
/// the complete unit beside it: the constant for what was not recorded is a
/// difference by itself.
#[test]
fn wp609_recorded_parts_differ_only_between_two_indeterminate_units() {
    let cases = [
        (vec![ui(1, 1)], vec![ui(1, 2)], 1),
        (vec![ui(1, 1)], vec![ui(1, 1)], 0),
        (vec![ui(1, 1)], vec![u(1, 2)], 0),
        (vec![u(1, 1)], vec![ui(1, 2)], 0),
        (vec![ui(1, 1)], vec![], 0),
        (vec![], vec![ui(1, 1)], 0),
        // Another copy is in one image only; another digest in each is not.
        (vec![ui(1, 1)], vec![ui(1, 1), ui(1, 2)], 0),
        (vec![ui(1, 1), ui(1, 2)], vec![ui(1, 1), ui(1, 3)], 1),
        // A complete unit beside them says nothing of the indeterminate ones.
        (vec![ui(1, 1), u(1, 5)], vec![ui(1, 1), u(1, 6)], 0),
        // One count for each key.
        (vec![ui(1, 1), ui(2, 1)], vec![ui(1, 2), ui(2, 2)], 2),
    ];
    for (n, (p, q, count)) in cases.into_iter().enumerate() {
        for place in [decl, deriv] {
            let c = plain(&[place("/a.h", &p)], &[place("/a.h", &q)]);
            assert_eq!(c.recorded_part_differs, count, "case {n}");
        }
    }
}

// ---------------------------------------------------------------------------
// §3: the multiset; §4 step 2 with several units of one key

// §3 multiplicity: a content-keyed unit in two groups, 2 against 2.
#[test]
fn s3_multiplicity_two_against_two() {
    let pre = [decl("/a.h", &[u(1, 1)]), decl("/b.h", &[u(1, 1)])];
    let post = [decl("/a.h", &[u(1, 1)]), decl("/c.h", &[u(1, 1)])];
    assert_eq!(plain(&pre, &post), none());
}

// §4 step 2 on differences: two equal copies against one is `removed`
// (R = {d1}, A = {}), and the `removed` exemption prevents it, the
// `changed` one does not. §6: `pre` is the one element of R, and `file`
// the first group that differs (/a.h: /b.h is the same in both).
#[test]
fn s4_2_two_equal_copies_against_one_is_removed() {
    let pre = [decl("/a.h", &[u(1, 1)]), decl("/b.h", &[u(1, 1)])];
    let post = [decl("/b.h", &[u(1, 1)])];
    let found = only(vec![f(Removed, 1, "/a.h", Some(1), None)]);
    assert_eq!(plain(&pre, &post), found);
    assert_eq!(run(&pre, &post, &ex(&[], &[], &[1])), used(&[1]));
    assert_eq!(run(&pre, &post, &ex(&[1], &[1], &[])), found, "changed/created do not prevent");
}

// §4 step 2 on differences: one copy against two is `added` (R = {},
// A = {d1}), prevented by `created` only. §6: the pre-image has no group
// that differs holding the key, so `file` is the post-image's (/a.h).
#[test]
fn s4_2_one_copy_against_two_is_added() {
    let pre = [decl("/b.h", &[u(1, 1)])];
    let post = [decl("/a.h", &[u(1, 1)]), decl("/b.h", &[u(1, 1)])];
    let found = only(vec![f(Added, 1, "/a.h", None, Some(1))]);
    assert_eq!(plain(&pre, &post), found);
    assert_eq!(run(&pre, &post, &ex(&[], &[1], &[])), used(&[1]));
    assert_eq!(run(&pre, &post, &ex(&[1], &[], &[1])), found, "changed/removed do not prevent");
}

// §4 step 2, §6: `{d1, d2}` against `{d1}` is `removed` with `pre = d2`.
#[test]
fn s4_2_two_digests_against_one_is_removed_with_pre_the_difference() {
    let pre = [tu(&[u(1, 1), u(1, 2)])];
    let post = [tu(&[u(1, 1)])];
    assert_eq!(plain(&pre, &post), only(vec![f(Removed, 1, "", Some(2), None)]));
    assert_eq!(plain(&post, &pre), only(vec![f(Added, 1, "", None, Some(2))]));
}

// §4 step 2, §6: `{d1}` against `{d2, d3}` is `changed` with `pre = d1` and
// `post` absent (A has two elements).
#[test]
fn s4_2_one_digest_against_two_others_is_changed_with_post_absent() {
    let pre = [tu(&[u(1, 1)])];
    let post = [tu(&[u(1, 2), u(1, 3)])];
    assert_eq!(plain(&pre, &post), only(vec![f(Changed, 1, "", Some(1), None)]));
    assert_eq!(plain(&post, &pre), only(vec![f(Changed, 1, "", None, Some(1))]));
    // R(k) counts multiplicity: two equal copies removed is not one element.
    let pre = [decl("/a.h", &[u(1, 1)]), decl("/b.h", &[u(1, 1)])];
    let post = [decl("/a.h", &[u(1, 2)])];
    assert_eq!(plain(&pre, &post), only(vec![f(Changed, 1, "/a.h", None, Some(2))]));
}

// §4 step 2: two different units of one key on one side (merged
// namespaces that are not the same), classified by the differences.
#[test]
fn s4_2_two_units_of_one_key() {
    let two = [tu(&[u(1, 1), u(1, 2)])];
    assert_eq!(plain(&two, &two), none());
    let one = [tu(&[u(1, 1)])];
    assert_eq!(plain(&one, &two), only(vec![f(Added, 1, "", None, Some(2))]));
    assert_eq!(plain(&two, &one), only(vec![f(Removed, 1, "", Some(2), None)]));
    let other = [tu(&[u(1, 1), u(1, 3)])];
    assert_eq!(plain(&two, &other), only(vec![f(Changed, 1, "", Some(2), Some(3))]));
    let neither = [tu(&[u(1, 3), u(1, 4)])];
    assert_eq!(plain(&two, &neither), only(vec![f(Changed, 1, "", None, None)]));
}

// §4.1, last paragraph of §4.1: a declared unit that moved between groups
// compares equal.
#[test]
fn s4_declared_unit_moved_between_groups() {
    let pre = [decl("/a.h", &[u(1, 1), u(2, 2)]), decl("/b.h", &[u(3, 3)])];
    let post = [decl("/a.h", &[u(2, 2)]), decl("/b.h", &[u(1, 1), u(3, 3)])];
    assert_eq!(plain(&pre, &post), none());
}

// §3: the `tu` group's units and the declared ones are one multiset D.
#[test]
fn s3_tu_group_is_compared_with_the_declared_ones() {
    let pre = [decl("/a.h", &[u(1, 1)]), tu(&[u(2, 2)])];
    let post = [decl("/a.h", &[u(2, 2)]), tu(&[u(1, 1)])];
    assert_eq!(plain(&pre, &post), none());
    let post = [decl("/a.h", &[u(2, 3)]), tu(&[u(1, 1)])];
    assert_eq!(plain(&pre, &post), only(vec![f(Changed, 2, "", Some(2), Some(3))]));
    // But a derived unit is not in D: a declared key that became derived
    // is not equal, it is step 4's `changed`, with `file` from D.
    let post = [deriv("/a.h", &[u(2, 2)]), tu(&[u(1, 1)])];
    let c = plain(&pre, &post);
    assert_eq!(c.findings, vec![f(Changed, 2, "", Some(2), None)]);
}

// ---------------------------------------------------------------------------
// §4 step 3: derived units

// §4 step 3: both and equal (also with multiplicity): nothing.
#[test]
fn s4_3_derived_both_equal() {
    let pre = [deriv("/a.h", &[u(1, 1)]), deriv("/b.h", &[u(1, 1)])];
    let post = [deriv("/b.h", &[u(1, 1)]), deriv("/c.h", &[u(1, 1)])];
    assert_eq!(plain(&pre, &post), none());
}

// §4 step 3: both and different is `derived_changed`, which no exemption prevents.
#[test]
fn s4_3_derived_both_different() {
    let pre = [deriv("/a.h", &[u(1, 1)])];
    let post = [deriv("/a.h", &[u(1, 2)])];
    let found = only(vec![f(DerivedChanged, 1, "/a.h", Some(1), Some(2))]);
    assert_eq!(plain(&pre, &post), found);
    assert_eq!(run(&pre, &post, &ex(&[1], &[1], &[1])), found);
    // Multiplicity counts for derived units too, on the differences: two
    // equal copies against one is R = {d1}, A = {}, a one-sided count.
    let pre = [deriv("/a.h", &[u(1, 1)]), deriv("/b.h", &[u(1, 1)])];
    let post = [deriv("/a.h", &[u(1, 1)])];
    assert_eq!(
        plain(&pre, &post),
        Comparison {
            only_pre: 1,
            one_sided_derived: vec![os(OneSidedSide::Pre, 1, "/b.h")],
            ..none()
        }
    );
    assert_eq!(
        plain(&post, &pre),
        Comparison {
            only_post: 1,
            one_sided_derived: vec![os(OneSidedSide::Post, 1, "/b.h")],
            ..none()
        }
    );
    // And two copies against one other digest is `derived_changed`.
    let post = [deriv("/a.h", &[u(1, 2)])];
    assert_eq!(plain(&pre, &post), only(vec![f(DerivedChanged, 1, "/a.h", None, Some(2))]));
}

// §4 step 3: both, one indeterminate, is `derived_indeterminate` (whether
// or not the digests differ), which no exemption prevents. §6: `pre`/`post`
// from the indeterminate unit of that image only.
#[test]
fn s4_3_derived_both_one_indeterminate() {
    let cases = [
        (ui(1, 1), u(1, 1), Some(1), None, &[][..]),
        (u(1, 1), ui(1, 2), None, Some(2), &[1]),
        (ui(1, 1), ui(1, 1), Some(1), Some(1), &[]),
    ];
    for (p, q, dp, dq, found) in cases {
        let pre = [deriv("/a.h", &[p])];
        let post = [deriv("/a.h", &[q])];
        let found = and_found(only(vec![f(DerivedIndeterminate, 1, "/a.h", dp, dq)]), found);
        assert_eq!(plain(&pre, &post), found);
        assert_eq!(run(&pre, &post, &ex(&[1], &[1], &[1])), found);
    }
}

// WP-908 (`spec/landed/migrate/WP-908.md` §1): what the walk recorded of an
// undecided row is decided. If the units differ, whichever of them has the gap, the
// key is in `found_differs`; if they are equal it is not.
#[test]
fn wp908_an_undecided_row_whose_units_differ_is_found() {
    let found = |pre: &[Unit], post: &[Unit]| {
        let of =
            |units: &[Unit]| if units.is_empty() { vec![] } else { vec![deriv("/a.h", units)] };
        let [there, back] = [(pre, post), (post, pre)].map(|(p, q)| plain(&of(p), &of(q)));
        assert_eq!(there.found_differs, back.found_differs);
        assert_eq!(there.relaxed_stats.found_differs, there.found_differs.len() as u64);
        assert!(there.findings.iter().all(|f| f.kind == DerivedIndeterminate));
        !there.found_differs.is_empty()
    };
    assert!(!found(&[ui(1, 1)], &[ui(1, 1)]));
    assert!(!found(&[ui(1, 1), u(1, 2)], &[ui(1, 1), u(1, 2)]));
    assert!(found(&[ui(1, 1)], &[ui(1, 2)]));
    assert!(found(&[u(1, 1)], &[ui(1, 2)]));
    assert!(found(&[], &[ui(1, 1)]));
    // The gap is in a unit that both have, and another unit differs beside it.
    assert!(found(&[ui(1, 1), u(1, 2)], &[ui(1, 1), u(1, 3)]));
}

// WP-937: successful substitutions that keep the same and differ in what was tried
// are findings as before, and not counted as what was found. Every other difference
// is counted.
#[test]
fn wp937_a_key_that_keeps_the_same_is_not_counted() {
    // (key, digest, what is kept)
    type Row = (u8, u8, u8);
    let of = |rows: &[Row]| {
        let row = |&(k, d, kept)| KeptPart { key: key(k), digest: dg(d), kept: dg(kept) };
        rows.iter().map(row).collect::<Vec<_>>()
    };
    let count = |pre: &[Unit], post: &[Unit], rows: [&[Row]; 2]| {
        let (pre, post) = ([deriv("/a.h", pre)], [deriv("/a.h", post)]);
        let compared = |p: &[Group], q: &[Group], [r, s]: [&[Row]; 2]| {
            let (p, q): (Vec<_>, Vec<_>) = (p.iter().collect(), q.iter().collect());
            compare_groups_kept(&p, &q, &[], &Exemptions::none(), None, [&of(r), &of(s)]).unwrap()
        };
        let there = compared(&pre, &post, rows);
        let back = compared(&post, &pre, [rows[1], rows[0]]);
        assert_eq!(there.found_differs, back.found_differs);
        assert_eq!(there.relaxed_stats.found_differs, there.found_differs.len() as u64);
        // Nothing else says that a row was given.
        let mut without = compared(&pre, &post, [&[], &[]]);
        assert!(!without.findings.is_empty() && !without.found_differs.is_empty());
        without.found_differs.clone_from(&there.found_differs);
        without.relaxed_stats.found_differs = there.relaxed_stats.found_differs;
        assert_eq!(there, without);
        there.found_differs.len()
    };
    let (one, other): ([Row; 1], [Row; 1]) = ([(1, 1, 9)], [(1, 2, 9)]);
    // Decided, undecided in both images, and in one.
    assert_eq!(count(&[u(1, 1)], &[u(1, 2)], [&one, &other]), 0);
    assert_eq!(count(&[ui(1, 1)], &[ui(1, 2)], [&one, &other]), 0);
    assert_eq!(count(&[u(1, 1)], &[ui(1, 2)], [&one, &other]), 0);
    // Another part is kept, or one image has no such row (an attempt), or two.
    assert_eq!(count(&[u(1, 1)], &[u(1, 2)], [&one, &[(1, 2, 8)]]), 1);
    assert_eq!(count(&[u(1, 1)], &[u(1, 2)], [&one, &[]]), 1);
    assert_eq!(count(&[u(1, 1)], &[u(1, 2)], [&one, &[(1, 2, 9), (1, 2, 10)]]), 1);
    // The rows are of another key.
    assert_eq!(count(&[u(1, 1)], &[u(1, 2)], [&[(2, 1, 9)], &[(2, 2, 9)]]), 1);
    // The unit of an attempt, which has no row, differs beside it; and so does another
    // unit of the key.
    assert_eq!(count(&[u(1, 1), u(1, 3)], &[u(1, 2), u(1, 4)], [&one, &other]), 1);
    let both: [&[Row]; 2] = [&[(1, 1, 9), (1, 3, 8)], &[(1, 2, 9), (1, 4, 7)]];
    assert_eq!(count(&[u(1, 1), u(1, 3)], &[u(1, 2), u(1, 4)], both), 1);
    let both: [&[Row]; 2] = [&[(1, 1, 9), (1, 3, 8)], &[(1, 2, 8), (1, 4, 9)]];
    assert_eq!(count(&[u(1, 1), u(1, 3)], &[u(1, 2), u(1, 4)], both), 0);
    // A key beside it is counted for itself.
    assert_eq!(count(&[u(1, 1), u(2, 1)], &[u(1, 2), u(2, 2)], [&one, &other]), 1);
}

// WP-908: a member of a class instance that is keyed by its content has another key
// if another function is selected in it. Of a class with such members in both images,
// those that one image alone has differ; what only a dropped candidate made does not.
#[test]
fn wp908_another_content_in_a_class_of_both_images_is_found() {
    let of = |rows: &[(u8, u8)]| {
        let row = |&(class, member)| MemberContent { class: key(class), key: key(member) };
        rows.iter().map(row).collect::<Vec<_>>()
    };
    let differ = |pre: &[(u8, u8)], post: &[(u8, u8)]| {
        let there = contents_differ(&of(pre), &of(post));
        assert_eq!(there, contents_differ(&of(post), &of(pre)));
        there
    };
    assert_eq!(differ(&[], &[]), []);
    assert_eq!(differ(&[(1, 5), (1, 6)], &[(1, 5), (1, 6)]), []);
    assert_eq!(differ(&[(1, 5)], &[(1, 6)]), [key(5), key(6)]);
    assert_eq!(differ(&[(1, 5), (1, 7)], &[(1, 6), (1, 7)]), [key(5), key(6)]);
    // Two alike of which one differs now: one key is new, and none is gone.
    assert_eq!(differ(&[(1, 5), (1, 5)], &[(1, 5), (1, 6)]), [key(6)]);
    // The class is in one image only, or each image has a class of its own.
    assert_eq!(differ(&[(1, 5)], &[(1, 5), (2, 6)]), []);
    assert_eq!(differ(&[(1, 5)], &[(2, 6)]), []);

    let mut c = plain(&[deriv("/a.h", &[u(1, 1), u(2, 1)])], &[deriv("/a.h", &[u(1, 1), u(2, 2)])]);
    c.found(vec![key(5), key(2)]);
    assert_eq!(c.found_differs, [key(2), key(5)]);
    assert_eq!(c.relaxed_stats.found_differs, 2);
}

// §4 step 3: a derived key on one side only is counted, not a finding.
#[test]
fn s4_3_derived_one_side_only_is_counted() {
    let pre = [deriv("/a.h", &[u(1, 1), u(2, 2), u(3, 3), u(5, 5)])];
    let post = [deriv("/a.h", &[u(2, 2), u(5, 5)]), deriv("/b.h", &[u(4, 4), u(6, 6)])];
    let c = plain(&pre, &post);
    assert_eq!(
        c,
        Comparison {
            only_pre: 2,
            only_post: 2,
            one_sided_derived: vec![
                os(OneSidedSide::Pre, 1, "/a.h"),
                os(OneSidedSide::Pre, 3, "/a.h"),
                os(OneSidedSide::Post, 4, "/b.h"),
                os(OneSidedSide::Post, 6, "/b.h"),
            ],
            ..none()
        }
    );
    // Counted per key, not per unit.
    let pre = [deriv("/a.h", &[u(1, 1), u(1, 2)]), deriv("/b.h", &[u(1, 1)])];
    assert_eq!(
        plain(&pre, &[]),
        Comparison {
            only_pre: 1,
            one_sided_derived: vec![os(OneSidedSide::Pre, 1, "/a.h")],
            ..none()
        }
    );
    assert_eq!(
        plain(&[], &pre),
        Comparison {
            only_post: 1,
            one_sided_derived: vec![os(OneSidedSide::Post, 1, "/a.h")],
            ..none()
        }
    );
}

// §4 step 3: "every key that has a unit with the indeterminate flag in Vp
// or in Vq is one finding derived_indeterminate": also when the other image
// does not have the key, and then it is not counted in only_pre/only_post.
#[test]
fn s4_3_derived_indeterminate_on_one_side_only_is_a_finding_not_counted() {
    let pre = [deriv("/a.h", &[u(1, 1), ui(3, 3)])];
    let post = [deriv("/b.h", &[ui(4, 4), u(6, 6)])];
    assert_eq!(
        plain(&pre, &post),
        Comparison {
            findings: vec![
                f(DerivedIndeterminate, 3, "/a.h", Some(3), None),
                f(DerivedIndeterminate, 4, "/b.h", None, Some(4)),
            ],
            only_pre: 1,
            only_post: 1,
            one_sided_derived: vec![
                os(OneSidedSide::Pre, 1, "/a.h"),
                os(OneSidedSide::Post, 6, "/b.h"),
            ],
            used: vec![],
            operands_one_sided: 0,
            notes: vec![],
            accepted: vec![],
            sets_only: vec![],
            assertion_pairs: vec![],
            found_differs: vec![key(3), key(4)],
            relaxed_stats: slip_verify::RelaxedStats {
                found_differs: 2,
                ..slip_verify::RelaxedStats::default()
            },
            unproven: Vec::new(),
            indeterminate_attempts: Vec::new(),
            recorded_part_differs: 0,
        }
    );
    // No exemption prevents it.
    let c = run(&pre, &post, &ex(&[3, 4], &[3, 4], &[3, 4]));
    assert_eq!(c.findings.len(), 2);
    assert!(c.used.is_empty());
}

// §4 step 3 (WP-155): a derived key one image has, with a unit of it that
// only that image has marked "emitted unreferenced", is one finding,
// `derived_only_pre` or `derived_only_post`, once per key; an unmarked one
// is counted as before. §6: `pre`/`post` from the difference.
#[test]
fn s4_3_emitted_one_sided_key_is_a_finding() {
    let pre = [deriv("/a.h", &[ue(1, 1), u(2, 2), u(5, 5)])];
    let post = [deriv("/a.h", &[u(5, 5)]), deriv("/b.h", &[ue(4, 4), u(6, 6)])];
    assert_eq!(
        plain(&pre, &post),
        Comparison {
            findings: vec![
                f(DerivedOnlyPre, 1, "/a.h", Some(1), None),
                f(DerivedOnlyPost, 4, "/b.h", None, Some(4)),
            ],
            only_pre: 1,
            only_post: 1,
            one_sided_derived: vec![
                os(OneSidedSide::Pre, 2, "/a.h"),
                os(OneSidedSide::Post, 6, "/b.h"),
            ],
            used: vec![],
            operands_one_sided: 0,
            notes: vec![],
            accepted: vec![],
            sets_only: vec![],
            assertion_pairs: vec![],
            found_differs: vec![],
            relaxed_stats: slip_verify::RelaxedStats::default(),
            unproven: Vec::new(),
            indeterminate_attempts: Vec::new(),
            recorded_part_differs: 0,
        }
    );
    // Once per key, whatever its multiplicity; `pre` absent with two.
    let pre = [deriv("/a.h", &[ue(1, 1), ue(1, 2)]), deriv("/b.h", &[u(1, 1)])];
    assert_eq!(plain(&pre, &[]), only(vec![f(DerivedOnlyPre, 1, "/a.h", None, None)]));
    // Mirrored.
    assert_eq!(plain(&[], &pre), only(vec![f(DerivedOnlyPost, 1, "/a.h", None, None)]));
}

// §4 step 3 (WP-609): a derived key with an indeterminate unit is one
// `derived_indeterminate`, and it is counted in `recorded_part_differs` when
// one image alone has a unit of it marked "emitted unreferenced".
#[test]
fn s4_3_an_emitted_unit_of_one_image_differs_in_its_recorded_part() {
    let marked = |k: u8, d: u8| Unit { flags: Unit::INDETERMINATE | Unit::EMITTED, ..u(k, d) };
    let count = |pre: &[Unit], post: &[Unit]| {
        let of =
            |units: &[Unit]| if units.is_empty() { vec![] } else { vec![deriv("/a.h", units)] };
        let [there, back] = [(pre, post), (post, pre)].map(|(p, q)| plain(&of(p), &of(q)));
        assert_eq!(there.recorded_part_differs, back.recorded_part_differs);
        let kinds: Vec<_> = there.findings.iter().map(|f| f.kind).collect();
        assert_eq!(kinds, [DerivedIndeterminate]);
        there.recorded_part_differs
    };
    // In one image, with the mark and without it.
    assert_eq!(count(&[], &[marked(1, 1)]), 1);
    assert_eq!(count(&[], &[ui(1, 1)]), 0);
    // Beside a unit that both images have: the marked one is the new one,
    // complete or not, or it is the one that both have.
    assert_eq!(count(&[u(1, 1)], &[u(1, 1), marked(1, 2)]), 1);
    assert_eq!(count(&[ui(1, 1)], &[ui(1, 1), ue(1, 2)]), 1);
    assert_eq!(count(&[marked(1, 1)], &[marked(1, 1), u(1, 2)]), 0);
    // In both images: a gap in one of them only says nothing (§4 step 3).
    assert_eq!(count(&[u(1, 1)], &[marked(1, 2)]), 0);
    assert_eq!(count(&[marked(1, 1)], &[marked(1, 1)]), 0);
    // The unit that both have is in a group that is the same: the group is
    // not among those that are opened (§4.1), and the count is the same.
    let same = deriv("/b.h", &[u(1, 1)]);
    let post = [same.clone(), deriv("/a.h", &[marked(1, 2)])];
    assert_eq!(plain(&[same], &post).recorded_part_differs, 1);
    assert_eq!(plain(&[], &post[1..]).recorded_part_differs, 1);
}

// §4 step 3 (WP-156 fix round 5): an operand unit (flag bit 2) on one
// side only is a finding `derived_changed`, counted in
// `operands_one_sided`, unless its parent (the unit whose key it is
// `Key::operands_of`) is on that side only too: then it goes with its
// parent and is counted as any one-sided derived key. A parent in no
// group given is in groups outside `G`, which both images have alike.
#[test]
fn s4_3_operand_unit_on_one_side_only() {
    let op = Key::operands_of(key(1)).id();
    let uo = |d: u8| Unit { key: op, digest: dg(d), flags: Unit::OPERAND };
    let found = |file: &str, pre: Option<u8>, post: Option<u8>| Comparison {
        operands_one_sided: 1,
        ..only(vec![Finding {
            kind: DerivedChanged,
            key: Some(op),
            file: file.as_bytes().to_vec(),
            pre: pre.map(dg),
            post: post.map(dg),
            name: String::new(),
            location: None,
        }])
    };
    // The parent in both images, given.
    let pre = [decl("/a.h", &[u(1, 1)]), deriv("/a.h", &[uo(9)])];
    let post = [decl("/a.h", &[u(1, 1)])];
    assert_eq!(plain(&pre, &post), found("/a.h", Some(9), None));
    assert_eq!(plain(&post, &pre), found("/a.h", None, Some(9)));
    // The parent in both images with different digests.
    let post = [decl("/a.h", &[u(1, 2)])];
    let mut c = plain(&pre, &post);
    assert_eq!(c.operands_one_sided, 1);
    assert_eq!(c.findings.remove(1), found("/a.h", Some(9), None).findings[0]);
    // The parent in no group given: outside `G`, in both images.
    let pre = [deriv("/a.h", &[uo(9)])];
    assert_eq!(plain(&pre, &[]), found("/a.h", Some(9), None));
    assert_eq!(plain(&[], &pre), found("/a.h", None, Some(9)));
    // The parent on the other side only: no image has both.
    let post = [deriv("/b.h", &[u(1, 1)])];
    let c = plain(&pre, &post);
    assert_eq!(c.findings, found("/a.h", Some(9), None).findings);
    assert_eq!((c.only_pre, c.only_post, c.operands_one_sided), (0, 1, 1));
    // The parent removed with it (here a derived parent, counted too).
    let pre = [deriv("/a.h", &[u(1, 1), uo(9)])];
    let mut pre_entries = vec![
        os(OneSidedSide::Pre, 1, "/a.h"),
        OneSidedDerived {
            side: OneSidedSide::Pre,
            key: op,
            file: b"/a.h".to_vec(),
            name: String::new(),
            site_file: Vec::new(),
            line: 0,
            column: 0,
        },
    ];
    pre_entries.sort_by(|a, b| (a.side, &a.file, a.key).cmp(&(b.side, &b.file, b.key)));
    let post_entries: Vec<OneSidedDerived> = pre_entries
        .iter()
        .cloned()
        .map(|mut e| {
            e.side = OneSidedSide::Post;
            e
        })
        .collect();
    assert_eq!(
        plain(&pre, &[]),
        Comparison { only_pre: 2, one_sided_derived: pre_entries, ..none() }
    );
    assert_eq!(
        plain(&[], &pre),
        Comparison { only_post: 2, one_sided_derived: post_entries, ..none() }
    );
    // A declared parent removed with it: the parent's finding only.
    let pre = [decl("/a.h", &[u(1, 1)]), deriv("/a.h", &[uo(9)])];
    let c = plain(&pre, &[]);
    assert_eq!(c.findings, vec![f(Removed, 1, "/a.h", Some(1), None)]);
    assert_eq!((c.only_pre, c.operands_one_sided), (1, 0));
    // The same unit without the flag: any one-sided derived key.
    let pre = [decl("/a.h", &[u(1, 1)]), deriv("/a.h", &[Unit { flags: 0, ..uo(9) }])];
    let post = [decl("/a.h", &[u(1, 1)])];
    assert_eq!(
        plain(&pre, &post),
        Comparison {
            only_pre: 1,
            one_sided_derived: vec![OneSidedDerived {
                side: OneSidedSide::Pre,
                key: op,
                file: b"/a.h".to_vec(),
                name: String::new(),
                site_file: Vec::new(),
                line: 0,
                column: 0,
            }],
            ..none()
        }
    );
}

// §4 step 3 (WP-155): the mark is read on a unit only that image has. A
// marked unit both images have, beside one unmarked that only one has, is
// a count; a key both images have is `derived_changed` whatever its marks;
// a mark on the other image's units says nothing.
#[test]
fn s4_3_the_mark_is_read_on_the_difference_only() {
    // Key 1: (1,1) marked in both, (1,2) only in pre, unmarked: counted.
    let pre = [deriv("/a.h", &[ue(1, 1), u(1, 2)])];
    let post = [deriv("/a.h", &[ue(1, 1)])];
    assert_eq!(
        plain(&pre, &post),
        Comparison {
            only_pre: 1,
            one_sided_derived: vec![os(OneSidedSide::Pre, 1, "/a.h")],
            ..none()
        }
    );
    // The same unit, marked in one image only: no difference at all.
    let pre = [deriv("/a.h", &[ue(1, 1), u(2, 2)])];
    let post = [deriv("/a.h", &[u(1, 1), u(2, 2)])];
    assert_eq!(plain(&pre, &post), none());
    assert_eq!(plain(&post, &pre), none());
    // Both images have the key, digests differ: derived_changed only.
    let pre = [deriv("/a.h", &[ue(1, 1)])];
    let post = [deriv("/a.h", &[ue(1, 2)])];
    assert_eq!(plain(&pre, &post), only(vec![f(DerivedChanged, 1, "/a.h", Some(1), Some(2))]));
    // A one-sided unmarked key beside a marked key the other image has.
    let pre = [deriv("/a.h", &[u(1, 1)]), deriv("/b.h", &[ue(2, 2)])];
    let post = [deriv("/b.h", &[ue(2, 2)])];
    assert_eq!(
        plain(&pre, &post),
        Comparison {
            only_pre: 1,
            one_sided_derived: vec![os(OneSidedSide::Pre, 1, "/a.h")],
            ..none()
        }
    );
    assert_eq!(
        plain(&post, &pre),
        Comparison {
            only_post: 1,
            one_sided_derived: vec![os(OneSidedSide::Post, 1, "/a.h")],
            ..none()
        }
    );
}

// §4 step 3 (WP-155): an indeterminate one-sided key stays
// `derived_indeterminate`, marked or not (a marked one is counted in
// `recorded_part_differs`, WP-609); no exemption applies to the new findings;
// a marked declared unit is read as an unmarked one.
#[test]
fn s4_3_emitted_with_indeterminate_exemptions_and_declared_units() {
    let marked_indeterminate =
        Unit { key: key(3), digest: dg(3), flags: Unit::INDETERMINATE | Unit::EMITTED };
    let pre = [deriv("/a.h", &[marked_indeterminate])];
    let counted = |row| and_found(Comparison { recorded_part_differs: 1, ..only(vec![row]) }, &[3]);
    assert_eq!(plain(&pre, &[]), counted(f(DerivedIndeterminate, 3, "/a.h", Some(3), None)));
    assert_eq!(plain(&[], &pre), counted(f(DerivedIndeterminate, 3, "/a.h", None, Some(3))));
    // No exemption prevents derived_only_pre or derived_only_post.
    let pre = [deriv("/a.h", &[ue(1, 1)])];
    let post = [deriv("/a.h", &[ue(2, 2)])];
    let c = run(&pre, &post, &ex(&[1, 2], &[1, 2], &[1, 2]));
    assert_eq!(
        c,
        only(vec![
            f(DerivedOnlyPre, 1, "/a.h", Some(1), None),
            f(DerivedOnlyPost, 2, "/a.h", None, Some(2)),
        ])
    );
    // A marked declared unit: removed, added, changed, each exemptible, as
    // if unmarked.
    let pre = [decl("/a.h", &[ue(1, 1), ue(2, 2)])];
    let post = [decl("/a.h", &[ue(2, 3), ue(4, 4)])];
    let unmarked_pre = [decl("/a.h", &[u(1, 1), u(2, 2)])];
    let unmarked_post = [decl("/a.h", &[u(2, 3), u(4, 4)])];
    assert_eq!(plain(&pre, &post), plain(&unmarked_pre, &unmarked_post));
    assert_eq!(run(&pre, &post, &ex(&[2], &[4], &[1])), used(&[1, 2, 4]));
    // Step 4 takes a key declared in one image and derived (marked) in
    // the other: `changed`, no derived_only_*.
    let pre = [decl("/a.h", &[u(1, 1)])];
    let post = [deriv("/b.h", &[ue(1, 2)])];
    assert_eq!(plain(&pre, &post), only(vec![f(Changed, 1, "/a.h", Some(1), None)]));
}

// §4 step 1b (WP-631): a friend an instantiation defines, in either image,
// is one finding that no exemption prevents, also when the two images are
// equal. The friend's own `removed` or `added` is not a second one; any
// other finding stays.
#[test]
fn s4_1b_a_friend_an_instantiation_defines() {
    let friend = key(1);
    let id = Key::injected_friend(friend).id();
    let unit = Unit { key: id, digest: dg(1), flags: Unit::INJECTED_FRIEND | Unit::INDETERMINATE };
    let with = |own: &[Unit]| vec![decl("/a.h", own), tu(&[u(9, 9), unit])];
    let without = |own: &[Unit]| vec![decl("/a.h", own), tu(&[u(9, 9)])];
    let of = |pre, post| Finding { key: Some(id), ..f(SideEffectUnplaced, 0, "", pre, post) };
    let keys = |mut v: Vec<Digest>| {
        v.sort();
        v
    };
    let all = keys(vec![friend, id]);
    let all = Exemptions::new(all.clone(), all.clone(), all).unwrap();
    for ex in [Exemptions::none(), all] {
        let found = |p: &[Group], q: &[Group]| run(p, q, &ex);
        let (own, other) = ([u(1, 1), u(2, 2)], [u(2, 2)]);
        assert_eq!(found(&with(&own), &with(&own)), only(vec![of(Some(1), Some(1))]));
        assert_eq!(found(&with(&own), &without(&own)), only(vec![of(Some(1), None)]));
        assert_eq!(found(&without(&own), &with(&own)), only(vec![of(None, Some(1))]));
        assert_eq!(found(&without(&own), &without(&own)), none());
        // The friend itself is in one image only.
        for (p, q, one) in [
            (with(&own), without(&other), of(Some(1), None)),
            (without(&other), with(&own), of(None, Some(1))),
        ] {
            assert_eq!(found(&p, &q).findings, [one]);
        }
    }
    // Another entity's row, and the friend's own change, stay.
    let ex = Exemptions::none();
    let got = run(&with(&[u(1, 1), u(2, 2)]), &without(&[u(1, 3)]), &ex).findings;
    let changed = f(Changed, 1, "/a.h", Some(1), Some(3));
    assert_eq!(got, [changed, f(Removed, 2, "/a.h", Some(2), None), of(Some(1), None)]);
}

// digest.md §11 (WP-155): the mark is part of no group digest, so a group
// that differs only by marks has the sum it had, and is not in `G`.
#[test]
fn s4_1_the_mark_is_part_of_no_sum() {
    assert_eq!(group_digest(&[ue(1, 1), u(2, 2)]), group_digest(&[u(1, 1), u(2, 2)]));
    assert_ne!(group_digest(&[ui(1, 1)]), group_digest(&[u(1, 1)]));
    let pre = Digests {
        scheme: SCHEME,
        tu: tu_digest(&[]),
        groups: vec![deriv("/a.h", &[ue(1, 1)])],
        alt: None,
    };
    let post = Digests {
        scheme: SCHEME,
        tu: tu_digest(&[]),
        groups: vec![deriv("/a.h", &[u(1, 1)])],
        alt: None,
    };
    let pre = Digests { tu: tu_digest(&pre.groups), ..pre };
    let post = Digests { tu: tu_digest(&post.groups), ..post };
    assert_eq!(pre.tu, post.tu);
}

// ---------------------------------------------------------------------------
// §4 step 4: declared in one image, derived in the other

fn counts(findings: Vec<Finding>, only_pre: u64, only_post: u64, used: &[u8]) -> Comparison {
    let used = used.iter().map(|&n| key(n)).collect();
    Comparison { only_pre, only_post, used, ..only(findings) }
}

// §4 step 4, both directions: declared before and derived after (an
// explicit specialisation removed, its uses now instantiating the primary
// template) is `changed`, not `removed`; derived before and declared after
// is `changed`, not `added`. §6: `pre`/`post` and `file` from D, where the
// finding was found. Step 3 does not count the key.
#[test]
fn s4_4_declared_on_one_side_derived_on_the_other_is_changed() {
    // Key 2 beside it, a plain one-sided derived key, is still counted.
    let d = [decl("/a.h", &[u(1, 1)]), deriv("/t.cpp", &[u(2, 2)])];
    let v = [deriv("/t.cpp", &[u(1, 5)])];
    assert_eq!(
        plain(&d, &v),
        Comparison {
            one_sided_derived: vec![os(OneSidedSide::Pre, 2, "/t.cpp")],
            ..counts(vec![f(Changed, 1, "/a.h", Some(1), None)], 1, 0, &[])
        }
    );
    assert_eq!(
        plain(&v, &d),
        Comparison {
            one_sided_derived: vec![os(OneSidedSide::Post, 2, "/t.cpp")],
            ..counts(vec![f(Changed, 1, "/a.h", None, Some(1))], 0, 1, &[])
        }
    );
    // The same digest on both sides changes nothing: the units are not
    // compared (a written unit against a made one).
    let v = [deriv("/t.cpp", &[u(1, 1)])];
    assert_eq!(
        plain(&d, &v),
        Comparison {
            one_sided_derived: vec![os(OneSidedSide::Pre, 2, "/t.cpp")],
            ..counts(vec![f(Changed, 1, "/a.h", Some(1), None)], 1, 0, &[])
        }
    );
    assert_eq!(
        plain(&v, &d),
        Comparison {
            one_sided_derived: vec![os(OneSidedSide::Post, 2, "/t.cpp")],
            ..counts(vec![f(Changed, 1, "/a.h", None, Some(1))], 0, 1, &[])
        }
    );
}

// §4 step 4 and §2.2: only `changed` prevents it, and is then used;
// `removed` and `created` do not prevent it and are not used by it, so an
// observer that needed only them reports them unused (§2.2, §9.2).
#[test]
fn s4_4_only_changed_prevents_it() {
    let d = [decl("/a.h", &[u(1, 1)])];
    let v = [deriv("/a.h", &[u(1, 1)])];
    let found = |pre: Option<u8>, post: Option<u8>| vec![f(Changed, 1, "/a.h", pre, post)];
    for (pre, post, dp, dq) in [(&d, &v, Some(1), None), (&v, &d, None, Some(1))] {
        assert_eq!(run(pre, post, &ex(&[1], &[], &[])), counts(vec![], 0, 0, &[1]));
        assert_eq!(run(pre, post, &ex(&[1], &[1], &[1])), counts(vec![], 0, 0, &[1]));
        for e in [ex(&[], &[], &[1]), ex(&[], &[1], &[]), ex(&[], &[1], &[1]), ex(&[2], &[], &[])] {
            assert_eq!(run(pre, post, &e), counts(found(dp, dq), 0, 0, &[]), "{e:?}");
        }
    }
}

// §4 step 4 with the derived unit indeterminate: `changed` (prevented by
// `changed` only) and, beside it, step 3's `derived_indeterminate`, which
// nothing prevents; not counted.
#[test]
fn s4_4_with_the_derived_unit_indeterminate() {
    let d = [decl("/a.h", &[u(1, 1)])];
    let v = [deriv("/t.cpp", &[ui(1, 4)])];
    assert_eq!(
        plain(&d, &v),
        and_found(
            counts(
                vec![
                    f(Changed, 1, "/a.h", Some(1), None),
                    f(DerivedIndeterminate, 1, "/t.cpp", None, Some(4)),
                ],
                0,
                0,
                &[],
            ),
            &[1]
        )
    );
    assert_eq!(
        plain(&v, &d),
        and_found(
            counts(
                vec![
                    f(Changed, 1, "/a.h", None, Some(1)),
                    f(DerivedIndeterminate, 1, "/t.cpp", Some(4), None),
                ],
                0,
                0,
                &[],
            ),
            &[1]
        )
    );
    assert_eq!(
        run(&d, &v, &ex(&[1], &[1], &[1])),
        and_found(
            counts(vec![f(DerivedIndeterminate, 1, "/t.cpp", None, Some(4))], 0, 0, &[1]),
            &[1]
        )
    );
}

// §4 step 4 with a multiplicity: the derived unit in two groups is one
// finding and no count; two copies of a declared unit against one, with
// the derived unit beside the one, is still step 2's `removed` turned
// `changed` (step 2 is stated on the differences).
#[test]
fn s4_4_with_a_multiplicity() {
    let d = [decl("/a.h", &[u(1, 1)])];
    let v = [deriv("/b.h", &[u(1, 2)]), deriv("/c.h", &[u(1, 2)])];
    assert_eq!(plain(&d, &v), counts(vec![f(Changed, 1, "/a.h", Some(1), None)], 0, 0, &[]));
    assert_eq!(plain(&v, &d), counts(vec![f(Changed, 1, "/a.h", None, Some(1))], 0, 0, &[]));
    let two = [decl("/a.h", &[u(1, 1)]), decl("/b.h", &[u(1, 1)])];
    let one = [decl("/a.h", &[u(1, 1)]), deriv("/c.h", &[u(1, 2)])];
    assert_eq!(plain(&two, &one), counts(vec![f(Changed, 1, "/b.h", Some(1), None)], 0, 0, &[]));
    assert_eq!(plain(&one, &two), counts(vec![f(Changed, 1, "/b.h", None, Some(1))], 0, 0, &[]));
    // Without the derived unit it is `removed` and `added` as before.
    let one = [decl("/a.h", &[u(1, 1)])];
    assert_eq!(plain(&two, &one).findings, vec![f(Removed, 1, "/b.h", Some(1), None)]);
    assert_eq!(plain(&one, &two).findings, vec![f(Added, 1, "/b.h", None, Some(1))]);
}

// §4 step 4 with the key under a collision: a collision makes every unit of
// the key indeterminate (digest.md §3.4, §10). In D, step 1 takes the key:
// one `indeterminate`, no `changed`, and step 4 does not apply, so step 3
// counts the derived unit as one-sided. In V, step 4 applies and step 3's
// `derived_indeterminate` stands beside it.
#[test]
fn s4_4_with_the_key_under_a_collision() {
    let d = [decl("/a.h", &[ui(1, 1), ui(1, 2)])];
    let v = [deriv("/t.cpp", &[u(1, 3)])];
    assert_eq!(
        plain(&d, &v),
        Comparison {
            one_sided_derived: vec![os(OneSidedSide::Post, 1, "/t.cpp")],
            ..counts(vec![f(Indeterminate, 1, "/a.h", None, None)], 0, 1, &[])
        }
    );
    assert_eq!(
        run(&v, &d, &ex(&[1], &[1], &[1])),
        Comparison {
            one_sided_derived: vec![os(OneSidedSide::Pre, 1, "/t.cpp")],
            ..counts(vec![f(Indeterminate, 1, "/a.h", None, None)], 1, 0, &[])
        }
    );
    let d = [decl("/a.h", &[u(1, 1)])];
    let v = [deriv("/t.cpp", &[ui(1, 3), ui(1, 4)])];
    assert_eq!(
        plain(&d, &v),
        and_found(
            counts(
                vec![
                    f(Changed, 1, "/a.h", Some(1), None),
                    f(DerivedIndeterminate, 1, "/t.cpp", None, None),
                ],
                0,
                0,
                &[],
            ),
            &[1]
        )
    );
}

// Step 1 comes before step 4: a declared unit that is indeterminate (one
// unit, no collision: a pending one), the key derived in the other image,
// and `changed` declared for it. The finding is `indeterminate`, which no
// exemption prevents; `changed` is not used; the derived unit is counted
// by step 3, since step 4 did not take the key. Not verified, either way.
#[test]
fn s4_4_step_1_comes_first() {
    let d = [decl("/a.h", &[ui(1, 1)])];
    let v = [deriv("/t.cpp", &[u(1, 3)])];
    let changed = ex(&[1], &[], &[]);
    let found = run(&d, &v, &changed);
    assert_eq!(
        found,
        Comparison {
            one_sided_derived: vec![os(OneSidedSide::Post, 1, "/t.cpp")],
            ..counts(vec![f(Indeterminate, 1, "/a.h", Some(1), None)], 0, 1, &[])
        }
    );
    assert_eq!(verdict(found, dg(2), dg(3), 8).kind, VerdictKind::Mismatch);
    let found = run(&v, &d, &changed);
    assert_eq!(
        found,
        Comparison {
            one_sided_derived: vec![os(OneSidedSide::Pre, 1, "/t.cpp")],
            ..counts(vec![f(Indeterminate, 1, "/a.h", None, Some(1))], 1, 0, &[])
        }
    );
    assert_eq!(verdict(found, dg(2), dg(3), 8).kind, VerdictKind::Mismatch);
    // With every exemption: still not verified.
    let all = ex(&[1], &[1], &[1]);
    assert_eq!(verdict(run(&d, &v, &all), dg(2), dg(3), 8).kind, VerdictKind::Mismatch);
}

// §4 step 4 is read on the differences of V, as steps 2 and 3 are (§4.1):
// a derived unit of the key that both images have equally does not make a
// `removed` a `changed`; one the post-image has besides does. (Not an input
// the walk makes: a key with a determinate declared unit has no derived
// unit in its image.) And a key whose derived units differ both ways is
// `changed` by step 4 and `derived_changed` by step 3.
#[test]
fn s4_4_is_read_on_the_differences_of_v() {
    let pre = [decl("/a.h", &[u(1, 1)]), deriv("/t.cpp", &[u(1, 5)])];
    let post = [deriv("/t.cpp", &[u(1, 5)])];
    assert_eq!(plain(&pre, &post), counts(vec![f(Removed, 1, "/a.h", Some(1), None)], 0, 0, &[]));
    assert_eq!(plain(&post, &pre), counts(vec![f(Added, 1, "/a.h", None, Some(1))], 0, 0, &[]));
    let post = [deriv("/t.cpp", &[u(1, 5)]), deriv("/u.cpp", &[u(1, 5)])];
    assert_eq!(plain(&pre, &post), counts(vec![f(Changed, 1, "/a.h", Some(1), None)], 0, 0, &[]));
    assert_eq!(plain(&post, &pre), counts(vec![f(Changed, 1, "/a.h", None, Some(1))], 0, 0, &[]));
    let post = [deriv("/t.cpp", &[u(1, 6)])];
    assert_eq!(
        plain(&pre, &post),
        counts(
            vec![
                f(Changed, 1, "/a.h", Some(1), None),
                f(DerivedChanged, 1, "/t.cpp", Some(5), Some(6)),
            ],
            0,
            0,
            &[],
        )
    );
    // A `changed` of step 2 is not touched by step 4: the derived unit
    // beside it is step 3's alone, and counted.
    let pre = [decl("/a.h", &[u(1, 1)])];
    let post = [decl("/a.h", &[u(1, 2)]), deriv("/t.cpp", &[u(1, 5)])];
    assert_eq!(
        plain(&pre, &post),
        Comparison {
            one_sided_derived: vec![os(OneSidedSide::Post, 1, "/t.cpp")],
            ..counts(vec![f(Changed, 1, "/a.h", Some(1), Some(2))], 0, 1, &[])
        }
    );
}

// §4 steps 1 and 3 are separate: a key indeterminate in D does not affect
// the comparison of the same key in V.
#[test]
fn s4_declared_and_derived_of_one_key_are_compared_separately() {
    let pre = [decl("/a.h", &[ui(1, 1)]), deriv("/a.h", &[u(1, 1)])];
    let post = [decl("/a.h", &[ui(1, 1)]), deriv("/a.h", &[u(1, 2)])];
    assert_eq!(
        plain(&pre, &post),
        // In the order of findings by rank (§6): derived_changed first.
        only(vec![
            f(DerivedChanged, 1, "/a.h", Some(1), Some(2)),
            f(Indeterminate, 1, "/a.h", Some(1), Some(1)),
        ])
    );
}

// ---------------------------------------------------------------------------
// §6: file of a finding, order of findings

// §6 `file`: the first group, in (class, file) order, among the groups
// that differ, holding a unit of the key in the pre-image; else in the
// post-image.
#[test]
fn s6_file_of_a_finding() {
    let pre = [decl("/b.h", &[u(1, 1)]), decl("/c.h", &[u(1, 1)])];
    let post = [decl("/a.h", &[u(1, 2)])];
    assert_eq!(plain(&pre, &post).findings[0].file, b"/b.h");
    let post = [decl("/z.h", &[u(1, 2)]), decl("/y.h", &[u(1, 2)])];
    assert_eq!(plain(&[], &post).findings[0].file, b"/y.h");
    // By class first: a declared group comes before the `tu` group, whose
    // file is empty.
    let pre = [decl("/z.h", &[u(1, 1)]), tu(&[u(1, 1)])];
    let post = [decl("/z.h", &[u(1, 2)]), tu(&[u(1, 2)])];
    assert_eq!(plain(&pre, &post), only(vec![f(Changed, 1, "/z.h", None, None)]));
}

// §6 `file`: a key with a unit in a group that differs and one in a group
// that does not: the group that differs, although the other comes first.
#[test]
fn s6_file_skips_a_group_that_does_not_differ() {
    let pre = [decl("/a.h", &[u(1, 1)]), decl("/b.h", &[u(1, 1), u(2, 2)])];
    let post = [decl("/a.h", &[u(1, 1)]), decl("/b.h", &[u(1, 2), u(2, 2)])];
    assert_eq!(plain(&pre, &post), only(vec![f(Changed, 1, "/b.h", Some(1), Some(2))]));
    // The same with the derived class.
    let pre = [deriv("/a.h", &[u(1, 1)]), deriv("/b.h", &[u(1, 1), u(2, 2)])];
    let post = [deriv("/a.h", &[u(1, 1)]), deriv("/b.h", &[u(1, 2), u(2, 2)])];
    assert_eq!(plain(&pre, &post), only(vec![f(DerivedChanged, 1, "/b.h", Some(1), Some(2))]));
}

// §6 `file`: a moved unit beside a real difference. Key 3 moved from /c.h
// to /a.h (no finding of its own) and so /a.h differs; key 1's copy in
// /b.h changed, its copy in /a.h did not. The first group that differs and
// holds key 1 in the pre-image is /a.h, which is what is reported.
#[test]
fn s6_file_with_a_moved_unit_beside_a_real_difference() {
    let pre = [
        decl("/a.h", &[u(1, 1)]),
        decl("/b.h", &[u(1, 1), u(2, 2)]),
        decl("/c.h", &[u(3, 3), u(4, 4)]),
    ];
    let post = [
        decl("/a.h", &[u(1, 1), u(3, 3)]),
        decl("/b.h", &[u(1, 2), u(2, 2)]),
        decl("/c.h", &[u(4, 4)]),
    ];
    assert_eq!(plain(&pre, &post), only(vec![f(Changed, 1, "/a.h", Some(1), Some(2))]));
    // A group whose units differ only in a flag differs too (§6: "units",
    // flags included): key 2 became indeterminate in /a.h, so /a.h is
    // reported for key 1 although key 1's copy there did not change.
    let pre2 = [decl("/a.h", &[u(1, 1), u(2, 2)]), decl("/b.h", &[u(1, 1)])];
    let post2 = [decl("/a.h", &[u(1, 1), ui(2, 2)]), decl("/b.h", &[u(1, 3)])];
    assert_eq!(
        plain(&pre2, &post2),
        only(vec![
            f(Changed, 1, "/a.h", Some(1), Some(3)),
            f(Indeterminate, 2, "/a.h", None, Some(2)),
        ])
    );
    // Without the move, /a.h does not differ and /b.h is reported.
    let post = [decl("/a.h", &[u(1, 1)]), decl("/b.h", &[u(1, 2), u(2, 2)]), pre[2].clone()];
    assert_eq!(plain(&pre, &post), only(vec![f(Changed, 1, "/b.h", Some(1), Some(2))]));
}

// §6 `file` for an indeterminate key: the first group holding an
// indeterminate unit of the key, in the pre-image if it has one, whether
// or not that group differs.
#[test]
fn s6_file_of_an_indeterminate_key() {
    let a = decl("/a.h", &[u(1, 1)]);
    let b = decl("/b.h", &[ui(1, 2)]);
    let same = [a.clone(), b.clone()];
    assert_eq!(plain(&same, &same), only(vec![f(Indeterminate, 1, "/b.h", Some(2), Some(2))]));
    // Not in the pre-image: the post-image's.
    let post = [a.clone(), decl("/c.h", &[ui(1, 3)])];
    assert_eq!(
        plain(std::slice::from_ref(&a), &post),
        only(vec![f(Indeterminate, 1, "/c.h", None, Some(3))])
    );
    // Pre-image first, even when the post-image's group comes first.
    let pre = [a.clone(), decl("/c.h", &[ui(1, 3)])];
    let post = [decl("/a.h", &[ui(1, 1)])];
    let mut found = only(vec![f(Indeterminate, 1, "/c.h", Some(3), Some(1))]);
    found.recorded_part_differs = 1;
    assert_eq!(plain(&pre, &post), found);
    // Derived.
    let pre = [deriv("/a.h", &[u(1, 1)]), deriv("/b.h", &[ui(1, 2)])];
    assert_eq!(plain(&pre, &pre), only(vec![f(DerivedIndeterminate, 1, "/b.h", Some(2), Some(2))]));
}

// §6: findings ordered by rank, then file, then key; `derived_changed`
// (rank 3) before `indeterminate` (rank 4).
#[test]
fn s6_order_of_findings() {
    let pre = [
        decl("/a.h", &[u(9, 1), u(4, 4)]),
        decl("/b.h", &[u(1, 1), u(5, 5)]),
        deriv("/a.h", &[u(20, 1)]),
        deriv("/b.h", &[u(21, 1), ui(22, 1)]),
    ];
    let post = [
        decl("/a.h", &[u(9, 2), u(3, 3), ui(6, 6)]),
        decl("/b.h", &[u(1, 2), u(2, 2)]),
        deriv("/a.h", &[u(20, 2), u(22, 1)]),
        deriv("/b.h", &[u(21, 2)]),
    ];
    let c = plain(&pre, &post);
    let kinds: Vec<(FindingKind, &[u8], u8)> =
        c.findings.iter().map(|x| (x.kind, x.file.as_slice(), x.key.unwrap().0[1])).collect();
    let expect: Vec<(FindingKind, &[u8], u8)> = vec![
        (Changed, b"/a.h", 9),
        (Changed, b"/b.h", 1),
        (Removed, b"/a.h", 4),
        (Removed, b"/b.h", 5),
        (Added, b"/a.h", 3),
        (Added, b"/b.h", 2),
        (DerivedChanged, b"/a.h", 20),
        (DerivedChanged, b"/b.h", 21),
        (Indeterminate, b"/a.h", 6),
        (DerivedIndeterminate, b"/b.h", 22),
    ];
    assert_eq!(kinds, expect);
    // Within one kind and file, by key.
    let pre = [decl("/a.h", &[u(3, 1), u(1, 1), u(2, 1)])];
    let c = plain(&pre, &[]);
    let keys: Vec<u8> = c.findings.iter().map(|x| x.key.unwrap().0[1]).collect();
    assert_eq!(keys, vec![1, 2, 3]);
}

/// A key of a wide range, apart from those of `key`.
fn wide(n: u32) -> Digest {
    let mut b = [0u8; 32];
    b[0] = 0x30;
    b[1..5].copy_from_slice(&n.to_be_bytes());
    Digest(b)
}

/// Ten thousand indeterminate units, half declared and half derived, on
/// both sides, all in the file `/a.h`, which sorts before `/z.h`.
fn ten_thousand_indeterminate() -> (Vec<Unit>, Vec<Unit>) {
    let ind = |n: u32| Unit { key: wide(n), digest: dg(1), flags: Unit::INDETERMINATE };
    ((0..5000).map(ind).collect(), (5000..10_000).map(ind).collect())
}

// §6 "a `derived_changed` finding is within the first `limit` (and the
// first `locate`) however many indeterminate units the observer has"
// (verify.md "Tests": compare.rs, the order of findings by rank).
#[test]
fn derived_changed_is_within_the_limit() {
    let (d, v) = ten_thousand_indeterminate();
    // `z`: declared units of `/z.h`; `digest`: that of the derived unit.
    let image = |z: &[Unit], digest: u8| {
        let mut groups = vec![
            decl("/a.h", &d),
            deriv("/a.h", &v),
            // The derived unit whose digest differs, in a file after `/a.h`.
            deriv("/z.h", &[u(1, digest)]),
        ];
        if !z.is_empty() {
            groups.push(decl("/z.h", z));
        }
        groups
    };
    let (pre, post) = (image(&[], 1), image(&[], 2));
    let derived_changed = f(DerivedChanged, 1, "/z.h", Some(1), Some(2));
    let c = plain(&pre, &post);
    assert_eq!(c.findings.len(), 10_001);
    let v64 = verdict(c.clone(), dg(100), dg(101), 64);
    check_valid(&v64);
    assert_eq!(v64.total, 10_001);
    assert_eq!(v64.findings.len(), 64);
    assert_eq!(v64.findings[0], derived_changed);
    assert!(v64.findings[1..].iter().all(|x| x.kind == Indeterminate));
    let v1 = verdict(c, dg(100), dg(101), 1);
    check_valid(&v1);
    assert_eq!(v1.findings, vec![derived_changed.clone()]);

    // With one changed (2), one removed (3) and one added (4) unit beside
    // it: those three, then it, then the indeterminate ones.
    let pre = image(&[u(2, 1), u(3, 1)], 1);
    let post = image(&[u(2, 2), u(4, 1)], 2);
    let c = plain(&pre, &post);
    let four = vec![
        f(Changed, 2, "/z.h", Some(1), Some(2)),
        f(Removed, 3, "/z.h", Some(1), None),
        f(Added, 4, "/z.h", None, Some(1)),
        derived_changed,
    ];
    let v64 = verdict(c.clone(), dg(100), dg(101), 64);
    check_valid(&v64);
    assert_eq!(v64.total, 10_004);
    assert_eq!(v64.findings[..4], four[..]);
    assert!(v64.findings[4..].iter().all(|x| x.kind == Indeterminate));
    let v4 = verdict(c, dg(100), dg(101), 4);
    check_valid(&v4);
    assert_eq!(v4.findings, four);
}

/// xorshift64 with a fixed seed, as `tests/groups.rs`.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// One image of generated units: per key, up to two units, each in a
/// declared, derived or `tu` group of one of three files, with one of
/// three digests, indeterminate one time in eight. No group holds a key
/// twice.
fn generated(rng: &mut Rng, keys: u8) -> Vec<Group> {
    const FILES: [&str; 3] = ["/a.h", "/b.h", "/c.h"];
    let mut by_group: std::collections::BTreeMap<(GroupClass, &str), Vec<Unit>> =
        std::collections::BTreeMap::new();
    for k in 0..keys {
        for _ in 0..rng.below(3) {
            let class = [Declared, Derived, Tu][rng.below(3) as usize];
            let file = if class == Tu { "" } else { FILES[rng.below(3) as usize] };
            let units = by_group.entry((class, file)).or_default();
            if units.iter().any(|x| x.key == key(k)) {
                continue;
            }
            let digest = rng.below(3) as u8;
            units.push(if rng.below(8) == 0 { ui(k, digest) } else { u(k, digest) });
        }
    }
    by_group.into_iter().map(|((class, file), units)| group(class, file, &units)).collect()
}

/// §4 over all units, by key, without groups and without any order of
/// findings: the `(kind, key)` of every finding, sorted by number. A
/// reference for what the comparison finds, independent of how it sorts.
fn reference(pre: &[Group], post: &[Group]) -> (Vec<(FindingKind, Digest)>, u64, u64) {
    use std::collections::BTreeMap;
    // key -> (declared?) -> [pre digests, post digests], and indeterminate.
    type Sides = ([Vec<Digest>; 2], bool);
    let mut d: BTreeMap<Digest, Sides> = BTreeMap::new();
    let mut v: BTreeMap<Digest, Sides> = BTreeMap::new();
    for (side, image) in [pre, post].into_iter().enumerate() {
        for g in image {
            let m = if g.class == Derived { &mut v } else { &mut d };
            for x in g.units.as_ref().unwrap() {
                let e = m.entry(x.key).or_default();
                e.0[side].push(x.digest);
                e.1 |= x.is_indeterminate();
            }
        }
    }
    let differences = |p: &[Digest], q: &[Digest]| {
        let minus = |a: &[Digest], b: &[Digest]| {
            let mut b = b.to_vec();
            a.iter().any(|x| match b.iter().position(|y| y == x) {
                Some(i) => {
                    b.remove(i);
                    false
                }
                None => true,
            })
        };
        (minus(p, q), minus(q, p))
    };
    let mut out = Vec::new();
    // Step 4: what V has of the key only in the pre-image, only in the post-image.
    let v_differs = |k: &Digest| v.get(k).map_or((false, false), |([p, q], _)| differences(p, q));
    let mut taken = std::collections::BTreeSet::new();
    for (k, ([p, q], ind)) in &d {
        if *ind {
            out.push((Indeterminate, *k));
            continue;
        }
        let (only_v_pre, only_v_post) = v_differs(k);
        match differences(p, q) {
            (true, true) => out.push((Changed, *k)),
            (true, false) if only_v_post => {
                out.push((Changed, *k));
                taken.insert(*k);
            }
            (false, true) if only_v_pre => {
                out.push((Changed, *k));
                taken.insert(*k);
            }
            (true, false) => out.push((Removed, *k)),
            (false, true) => out.push((Added, *k)),
            (false, false) => {}
        }
    }
    let (mut only_pre, mut only_post) = (0, 0);
    for (k, ([p, q], ind)) in &v {
        if *ind {
            out.push((DerivedIndeterminate, *k));
            continue;
        }
        match differences(p, q) {
            (true, true) => out.push((DerivedChanged, *k)),
            _ if taken.contains(k) => {}
            (true, false) => only_pre += 1,
            (false, true) => only_post += 1,
            (false, false) => {}
        }
    }
    out.sort();
    (out, only_pre, only_post)
}

// §6, the order of findings, over generated images (a fixed seed): the
// findings are ascending by `(rank, file, key)`, and re-sorted by the
// former order `(kind, file, key)` they are a permutation of the
// comparison's findings by kind and key, none lost, none doubled, none
// of another kind (checked against a reference that does not sort).
#[test]
fn s6_order_by_rank_is_a_permutation() {
    let mut rng = Rng(0x5eed_0055_0000_0de5);
    let mut ranks_together = 0;
    let mut step4 = 0;
    for case in 0..2000 {
        let keys = 1 + rng.below(24) as u8;
        let (pre, post) = (generated(&mut rng, keys), generated(&mut rng, keys));
        let c = plain(&pre, &post);
        let order = |x: &Finding| (x.kind.rank(), x.file.clone(), x.key);
        assert!(
            c.findings.windows(2).all(|w| order(&w[0]) < order(&w[1])),
            "case {case}: not strictly ascending by (rank, file, key)"
        );
        let mut former = c.findings.clone();
        former.sort_by(|a, b| (a.kind, &a.file, a.key).cmp(&(b.kind, &b.file, b.key)));
        let mut by_rank_again = former.clone();
        by_rank_again.sort_by_key(order);
        assert_eq!(by_rank_again, c.findings, "case {case}: one set of findings, two orders");
        let mut found: Vec<(FindingKind, Digest)> =
            former.iter().map(|x| (x.kind, x.key.unwrap())).collect();
        found.sort();
        let (expected, only_pre, only_post) = reference(&pre, &post);
        assert_eq!(found, expected, "case {case}");
        assert_eq!((c.only_pre, c.only_post), (only_pre, only_post), "case {case}: counts");
        if expected.iter().any(|&(kind, k)| {
            kind == Changed && expected.binary_search(&(DerivedChanged, k)).is_err() && {
                let in_d = |g: &[Group]| {
                    g.iter().any(|x| {
                        x.class != Derived && x.units.as_ref().unwrap().iter().any(|y| y.key == k)
                    })
                };
                in_d(&pre) != in_d(&post)
            }
        }) {
            step4 += 1;
        }
        let kinds: Vec<FindingKind> = c.findings.iter().map(|x| x.kind).collect();
        if kinds.contains(&Indeterminate) && kinds.contains(&DerivedChanged) {
            ranks_together += 1;
        }
        check_valid(&verdict(c, dg(100), dg(101), 64));
    }
    assert!(ranks_together >= 100, "too few cases with ranks 3 and 4 together: {ranks_together}");
    assert!(step4 >= 100, "too few cases of step 4: {step4}");
}

// ---------------------------------------------------------------------------
// §6: verdicts

fn three_findings() -> Comparison {
    let pre = [decl("/a.h", &[u(1, 1), u(2, 2), u(3, 3)])];
    let mut c = plain(&pre, &[]);
    c.only_pre = 4;
    c.only_post = 5;
    c.used = vec![key(7)];
    c
}

// §6: `mismatch`, `total` all findings, `findings` the first `limit`,
// below, at and above the number of findings.
#[test]
fn s6_verdict_limit() {
    let all = three_findings().findings;
    for (limit, shown) in [(0, 0), (2, 2), (3, 3), (64, 3)] {
        let v = verdict(three_findings(), dg(100), dg(101), limit);
        check_valid(&v);
        assert_eq!(v.kind, VerdictKind::Mismatch);
        assert_eq!(v.total, 3);
        assert_eq!(v.findings, all[..shown].to_vec(), "limit {limit}");
        assert_eq!((v.pre, v.rules), (dg(100), dg(101)));
        assert_eq!((v.only_pre, v.only_post), (4, 5));
        assert_eq!(v.used, vec![key(7)]);
        assert!(v.reason.is_empty());
    }
}

// §6: no finding is `verified`, keeping counts and `used`.
#[test]
fn s6_verdict_verified() {
    let c = Comparison { only_pre: 1, only_post: 2, used: vec![key(1)], ..none() };
    let v = verdict(c, dg(100), dg(101), 64);
    check_valid(&v);
    assert_eq!(v.kind, VerdictKind::Verified);
    assert_eq!((v.only_pre, v.only_post, v.total), (1, 2, 0));
    assert_eq!(v.used, vec![key(1)]);
}

// §4.1 step 1: `verified` replaces the verdict at the sums: no finding,
// no count, nothing used.
#[test]
fn s4_1_verified() {
    let v = verified(dg(100), dg(101));
    check_valid(&v);
    assert_eq!(v.kind, VerdictKind::Verified);
    assert_eq!((v.pre, v.rules), (dg(100), dg(101)));
    assert_eq!((v.only_pre, v.only_post, v.total), (0, 0, 0));
    assert!(v.used.is_empty() && v.findings.is_empty() && v.reason.is_empty());
    assert_eq!(v, verdict(none(), dg(100), dg(101), 64));
}

// §6 `unverifiable`: reason kept, cut to 4096 bytes at a character
// boundary; never empty (landed rule).
#[test]
fn s6_unverifiable() {
    let v = unverifiable("no pre shard", dg(0), dg(101));
    check_valid(&v);
    assert_eq!(v.kind, VerdictKind::Unverifiable);
    assert_eq!(v.reason, "no pre shard");
    assert_eq!((v.pre, v.rules), (dg(0), dg(101)));

    let exact = "x".repeat(REASON_MAX);
    assert_eq!(unverifiable(&exact, dg(0), dg(0)).reason, exact);
    let long = format!("{}é tail", "x".repeat(REASON_MAX - 1)); // 'é' straddles byte 4096
    let v = unverifiable(&long, dg(0), dg(0));
    check_valid(&v);
    assert_eq!(v.reason, "x".repeat(REASON_MAX - 1));
    assert_eq!(unverifiable("", dg(0), dg(0)).reason, NO_REASON);
}

// ---------------------------------------------------------------------------
// Preconditions (landed): rejected, never a wrong answer

// §2: each exemption list is sorted with no duplicate.
#[test]
fn s2_exemptions_must_be_strictly_ascending() {
    assert!(Exemptions::new(vec![key(1), key(2)], vec![key(1)], vec![]).is_ok());
    for bad in [vec![key(2), key(1)], vec![key(1), key(1)]] {
        assert!(Exemptions::new(bad.clone(), vec![], vec![]).is_err());
        assert!(Exemptions::new(vec![], bad.clone(), vec![]).is_err());
        assert!(Exemptions::new(vec![], vec![], bad).is_err());
    }
}

// §2, §2.2: the exemptions of declared changes are its three lists, and
// its rules are not among them.
#[test]
fn s2_exemptions_from_declared() {
    use slip_model::keys::{KeyKind, Name, Parent, Rule};
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"b".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"a".to_vec()),
    };
    let declared = slip_model::declared::Declared::new(
        vec![rule],
        vec![key(1), key(2)],
        vec![key(2)],
        vec![key(3)],
    )
    .unwrap();
    let e = Exemptions::from_declared(&declared);
    assert_eq!(e, Exemptions::new(vec![key(1), key(2)], vec![key(2)], vec![key(3)]).unwrap());
    let none = Exemptions::from_declared(&slip_model::declared::Declared::none());
    assert_eq!(none, Exemptions::none());
}

// §4.2: malformed groups are an error naming the group and the image.
#[test]
fn s4_2_malformed_groups_are_rejected() {
    let good = decl("/a.h", &[u(1, 1), u(2, 2)]);
    let file = b"/a.h".to_vec();
    let check = |g: Group, expect: fn(Vec<u8>, bool) -> CompareError| {
        let ok = decl("/z.h", &[u(9, 9)]);
        let e = Exemptions::none();
        assert_eq!(compare_groups(&[&g, &ok], &[&ok], &e), Err(expect(file.clone(), false)));
        assert_eq!(compare_groups(&[&ok], &[&ok, &g], &e), Err(expect(file.clone(), true)));
    };
    check(Group { units: None, ..good.clone() }, |file, post| CompareError::MissingUnits {
        class: Declared,
        file,
        post,
    });
    let unsorted = vec![u(2, 2), u(1, 1)];
    check(
        Group { digest: group_digest(&unsorted), units: Some(unsorted), ..good.clone() },
        |file, post| CompareError::UnitsNotAscending { class: Declared, file, post },
    );
    let dup = vec![u(1, 1), u(1, 1)];
    check(Group { digest: group_digest(&dup), units: Some(dup), ..good.clone() }, |file, post| {
        CompareError::UnitsNotAscending { class: Declared, file, post }
    });
    // digest.md §11: sorted by (key, digest); one key and digest is one unit.
    let flagged = vec![u(1, 1), ui(1, 1)];
    check(
        Group { digest: group_digest(&flagged), units: Some(flagged), ..good.clone() },
        |file, post| CompareError::UnitsNotAscending { class: Declared, file, post },
    );
    // WP-631: the flag space ends at bit 4, which only an indeterminate
    // unit of the `tu` group has.
    for flag in [32, Unit::INJECTED_FRIEND, Unit::INJECTED_FRIEND | Unit::INDETERMINATE] {
        let flags = vec![u(1, 1), Unit { flags: flag, ..u(2, 2) }];
        check(
            Group { digest: group_digest(&flags), units: Some(flags), ..good.clone() },
            |file, post| CompareError::BadFlags { class: Declared, file, post },
        );
    }
    check(Group { count: 3, ..good.clone() }, |file, post| CompareError::CountMismatch {
        class: Declared,
        file,
        post,
    });
    // §4.2: `indeterminate` is the number of flagged units; checked after
    // `count` and before `digest`.
    check(Group { indeterminate: 1, ..good.clone() }, |file, post| {
        CompareError::IndeterminateMismatch { class: Declared, file, post }
    });
    let flagged = decl("/a.h", &[u(1, 1), ui(2, 2)]);
    assert_eq!(flagged.indeterminate, 1);
    check(Group { indeterminate: 0, ..flagged.clone() }, |file, post| {
        CompareError::IndeterminateMismatch { class: Declared, file, post }
    });
    check(Group { indeterminate: 2, ..flagged.clone() }, |file, post| {
        CompareError::IndeterminateMismatch { class: Declared, file, post }
    });
    check(Group { count: 3, indeterminate: 0, ..flagged.clone() }, |file, post| {
        CompareError::CountMismatch { class: Declared, file, post }
    });
    check(Group { indeterminate: 0, digest: dg(0), ..flagged.clone() }, |file, post| {
        CompareError::IndeterminateMismatch { class: Declared, file, post }
    });
    check(Group { digest: dg(0), ..good.clone() }, |file, post| CompareError::DigestMismatch {
        class: Declared,
        file,
        post,
    });
    let nothing = Exemptions::none();
    let other = decl("/a.h", &[u(3, 3)]);
    assert_eq!(
        compare_groups(&[&good, &other], &[], &nothing),
        Err(CompareError::DuplicateGroup { class: Declared, file: file.clone(), post: false })
    );
    assert_eq!(
        compare_groups(&[], &[&good, &good], &nothing),
        Err(CompareError::DuplicateGroup { class: Declared, file, post: true })
    );
    // One file in two classes is two groups.
    let d = decl("/a.h", &[u(1, 1)]);
    let v = deriv("/a.h", &[u(1, 1)]);
    assert!(compare_groups(&[&d, &v], &[&d, &v], &nothing).is_ok());
    // Groups need not be given in order.
    let a = decl("/a.h", &[u(1, 1)]);
    let b = decl("/b.h", &[u(2, 1)]);
    assert_eq!(compare_groups(&[&b, &a], &[&a, &b], &nothing), Ok(none()));
}

// ---------------------------------------------------------------------------
// §3 "Shards" and §4.1: comparable, at_sums

fn digests(groups: Vec<Group>) -> Digests {
    Digests { scheme: SCHEME, tu: tu_digest(&groups), groups, alt: None }
}

// §3: both digests of the scheme this build implements.
#[test]
fn s3_comparable_schemes() {
    let a = digests(vec![decl("/a.h", &[u(1, 1)])]);
    assert_eq!(comparable(&a, &a), Ok(()));
    let other = Digests { scheme: SCHEME + 1, ..a.clone() };
    assert!(comparable(&a, &other).unwrap_err().contains("post-image"));
    assert!(comparable(&other, &a).unwrap_err().contains("pre-image"));
    // Equal but not implemented here.
    assert!(comparable(&other, &other).is_err());
}

// §3: `comparable` also checks what §4.1 step 1 trusts.
#[test]
fn s3_comparable_checks_group_order_and_tu() {
    let groups = vec![decl("/b.h", &[u(1, 1)]), decl("/a.h", &[u(2, 2)])];
    let unsorted = Digests { scheme: SCHEME, tu: tu_digest(&groups), groups, alt: None };
    let a = digests(vec![decl("/a.h", &[u(1, 1)])]);
    assert!(comparable(&a, &unsorted).is_err());
    let twice = digests(vec![decl("/a.h", &[u(1, 1)]), decl("/a.h", &[u(1, 1)])]);
    assert!(comparable(&twice, &a).is_err());
    let lying = Digests { tu: dg(0), ..a.clone() };
    assert!(comparable(&a, &lying).is_err());
    assert!(comparable(&lying, &a).is_err());
}

// §4.1: equal tu is `Equal`; otherwise the groups whose sum differs,
// including groups in one image only, sorted by (class, file).
#[test]
fn s4_1_at_sums() {
    let same = decl("/s.h", &[u(1, 1)]);
    let pre = digests(vec![
        decl("/a.h", &[u(2, 2)]),
        same.clone(),
        deriv("/a.h", &[u(3, 3)]),
        tu(&[u(4, 4)]),
    ]);
    assert_eq!(at_sums(&pre, &pre), AtSums::Equal);
    let post =
        digests(vec![decl("/b.h", &[u(2, 2)]), same, deriv("/a.h", &[u(3, 4)]), tu(&[u(4, 4)])]);
    assert_eq!(
        at_sums(&pre, &post),
        AtSums::Differing(vec![
            (Declared, b"/a.h".to_vec()),
            (Declared, b"/b.h".to_vec()),
            (Derived, b"/a.h".to_vec()),
        ])
    );
    // A group whose count differs but whose digest is the same still differs.
    let g = decl("/a.h", &[u(1, 1)]);
    let p = digests(vec![g.clone()]);
    let q = digests(vec![Group { count: 2, ..g.clone() }]);
    assert_eq!(at_sums(&p, &q), AtSums::Differing(vec![(Declared, b"/a.h".to_vec())]));
    // Likewise `indeterminate` (§4.1: the sum is count, indeterminate, digest).
    let q = digests(vec![Group { indeterminate: 1, ..g }]);
    assert_eq!(at_sums(&p, &q), AtSums::Differing(vec![(Declared, b"/a.h".to_vec())]));
}

// §4.1 step 1: equal `tu` digests with an indeterminate unit are not
// `Equal`: `Differing` names every group with an indeterminate unit, and
// only those.
#[test]
fn s4_1_at_sums_equal_tu_with_an_indeterminate_unit() {
    let pre = digests(vec![
        decl("/a.h", &[u(1, 1)]),
        decl("/b.h", &[u(2, 2), ui(3, 3)]),
        deriv("/a.h", &[ui(4, 4)]),
        tu(&[u(5, 5)]),
    ]);
    assert_eq!(
        at_sums(&pre, &pre),
        AtSums::Differing(vec![(Declared, b"/b.h".to_vec()), (Derived, b"/a.h".to_vec())])
    );
    // And the comparison over those groups reports both keys.
    let AtSums::Differing(g) = at_sums(&pre, &pre) else { unreachable!() };
    let sel: Vec<&Group> = pre
        .groups
        .iter()
        .filter(|x| g.iter().any(|(c, f)| (*c, f.as_slice()) == (x.class, x.file.as_slice())))
        .collect();
    let c = compare_groups(&sel, &sel, &Exemptions::none()).unwrap();
    assert_eq!(
        c.findings,
        vec![
            f(Indeterminate, 3, "/b.h", Some(3), Some(3)),
            f(DerivedIndeterminate, 4, "/a.h", Some(4), Some(4)),
        ]
    );
    // Different tu digests: the differing groups and the indeterminate ones,
    // on either side.
    let post = digests(vec![
        decl("/a.h", &[u(1, 9)]),
        decl("/b.h", &[u(2, 2), u(3, 3)]),
        deriv("/a.h", &[u(4, 4)]),
        deriv("/z.h", &[u(6, 6)]),
        tu(&[u(5, 5)]),
    ]);
    assert_eq!(
        at_sums(&pre, &post),
        AtSums::Differing(vec![
            (Declared, b"/a.h".to_vec()),
            (Declared, b"/b.h".to_vec()),
            (Derived, b"/a.h".to_vec()),
            (Derived, b"/z.h".to_vec()),
        ])
    );
    // An indeterminate unit in the post-image only, in a group otherwise
    // the same.
    let p = digests(vec![decl("/a.h", &[u(1, 1)]), decl("/b.h", &[u(2, 2)])]);
    let q = digests(vec![
        decl("/a.h", &[u(1, 1)]),
        decl("/b.h", &[u(2, 2)]),
        deriv("/c.h", &[ui(3, 3)]),
    ]);
    assert_eq!(at_sums(&p, &q), AtSums::Differing(vec![(Derived, b"/c.h".to_vec())]));
    let q = digests(vec![decl("/a.h", &[ui(1, 1)]), decl("/b.h", &[u(2, 2)])]);
    assert_eq!(at_sums(&p, &q), AtSums::Differing(vec![(Declared, b"/a.h".to_vec())]));
    // at_sums states no precondition: `Equal` needs every `indeterminate` of
    // *both* images to be 0, read from the groups, even when the `tu`
    // digests given are equal (here forged equal).
    let forged = Digests { tu: p.tu, ..q.clone() };
    assert_eq!(at_sums(&p, &forged), AtSums::Differing(vec![(Declared, b"/a.h".to_vec())]));
    assert_eq!(
        at_sums(&Digests { tu: q.tu, ..p.clone() }, &q),
        AtSums::Differing(vec![(Declared, b"/a.h".to_vec())])
    );
}

// §4.1: at_sums does not rely on sorted groups, and reports an id given
// twice in one image only.
#[test]
fn s4_1_at_sums_unsorted_and_duplicate_groups() {
    let a = decl("/a.h", &[u(1, 1)]);
    let b = decl("/b.h", &[u(2, 2)]);
    let b2 = decl("/b.h", &[u(2, 3)]);
    let pre = Digests { scheme: SCHEME, tu: dg(1), groups: vec![b.clone(), a.clone()], alt: None };
    let post = Digests { scheme: SCHEME, tu: dg(2), groups: vec![a.clone(), b2], alt: None };
    assert_eq!(at_sums(&pre, &post), AtSums::Differing(vec![(Declared, b"/b.h".to_vec())]));
    let twice = Digests {
        scheme: SCHEME,
        tu: dg(3),
        groups: vec![a.clone(), a.clone(), b.clone()],
        alt: None,
    };
    let once = Digests { scheme: SCHEME, tu: dg(4), groups: vec![a, b], alt: None };
    assert_eq!(at_sums(&twice, &once), AtSums::Differing(vec![(Declared, b"/a.h".to_vec())]));
}

// ---------------------------------------------------------------------------
// §4.4: the notes `names_changed` (WP-112)

/// A names section's units: `(key, names digest)`, ascending by key.
fn names(entries: &[(u8, u8)]) -> Vec<NamesEntry> {
    entries.iter().map(|&(k, n)| NamesEntry { key: key(k), names: dg(n) }).collect()
}

// §4.4: a key with a names digest in both images whose names digests differ
// is noted; one whose names digests are equal is not.
#[test]
fn notes_a_key_in_both_with_different_names() {
    let pre = names(&[(1, 1), (2, 2), (3, 3)]);
    let post = names(&[(1, 1), (2, 9), (3, 8)]);
    assert_eq!(names_changed(&pre, &post), [key(2), key(3)]);
    assert_eq!(names_changed(&pre, &pre), Vec::<Digest>::new());
}

// §4.4: a key with a names digest in one image only gives no note, on
// either side, whatever its neighbours.
#[test]
fn no_note_for_a_key_on_one_side() {
    let pre = names(&[(1, 1), (3, 3), (5, 5)]);
    let post = names(&[(2, 7), (3, 9), (4, 7), (6, 6)]);
    assert_eq!(names_changed(&pre, &post), [key(3)]);
    assert_eq!(names_changed(&pre, &[]), Vec::<Digest>::new());
    assert_eq!(names_changed(&[], &post), Vec::<Digest>::new());
}

// §4.4: a note beside a `changed` of the same key: the two are independent;
// the note is in `notes`, the finding in `findings`.
#[test]
fn a_note_beside_a_changed_of_the_same_key() {
    let mut c = plain(&[decl("/a", &[u(1, 1)])], &[decl("/a", &[u(1, 2)])]);
    assert_eq!(c.findings, [f(Changed, 1, "/a", Some(1), Some(2))]);
    c.notes = names_changed(&names(&[(1, 1)]), &names(&[(1, 2)]));
    assert_eq!(c.notes, [key(1)]);
    let v = verdict(c, dg(0x70), dg(0x71), 10);
    assert_eq!((v.kind, v.total), (VerdictKind::Mismatch, 1));
}

// §4.4: notes are not findings: they change no verdict, no count and no
// `used`, and take no exemption; `compare_groups` leaves them empty.
#[test]
fn notes_do_not_touch_the_verdict() {
    let c = run(&[decl("/a", &[u(1, 1)])], &[decl("/a", &[u(1, 2)])], &ex(&[1], &[], &[]));
    assert_eq!(c.notes, Vec::<Digest>::new());
    let without = verdict(c.clone(), dg(0x70), dg(0x71), 10);
    let noted = verdict(Comparison { notes: vec![key(1), key(2)], ..c }, dg(0x70), dg(0x71), 10);
    assert_eq!(noted, without);
    assert_eq!(
        (noted.kind, noted.total, noted.used.clone()),
        (VerdictKind::Verified, 0, vec![key(1)])
    );
    let none_noted = verdict(Comparison { notes: vec![key(3)], ..none() }, dg(0x70), dg(0x71), 10);
    assert_eq!(none_noted, verdict(none(), dg(0x70), dg(0x71), 10));
    check_valid(&noted);
}

// ---------------------------------------------------------------------------
// §4 step 1a & §4.1 alternates (WP-143)

fn alt(file: &str, wk: u8, wd: u8, ak: u8, ad: u8) -> Alternate {
    Alternate {
        class: Declared,
        file: file.as_bytes().to_vec(),
        written_key: key(wk),
        written_digest: dg(wd),
        alt_key: key(ak),
        alt_digest: dg(ad),
    }
}

fn digests_with_alts(groups: Vec<Group>, mut alternates: Vec<Alternate>) -> Digests {
    let tu = tu_digest(&groups);
    if alternates.is_empty() {
        return Digests { scheme: SCHEME, tu, groups, alt: None };
    }
    alternates.sort();
    alternates.dedup();
    let mut alt_groups = Vec::new();
    for g in &groups {
        if g.indeterminate > 0 {
            continue;
        }
        let ga: Vec<Alternate> =
            alternates.iter().filter(|a| a.class == g.class && a.file == g.file).cloned().collect();
        if ga.is_empty() {
            continue;
        }
        let units = g.units.as_deref().expect("built with units");
        let au = alt_group_units(units, &ga);
        alt_groups.push(AltGroupSum {
            class: g.class,
            file: g.file.clone(),
            count: au.len() as u64,
            digest: group_digest(&au),
        });
    }
    let tu_alt = tu_alt_digest(&groups, &alt_groups);
    Digests {
        scheme: SCHEME,
        tu,
        groups,
        alt: Some(AltDigests { tu: tu_alt, groups: alt_groups, alternates }),
    }
}

fn cmp_alt(pre: &Digests, post: &Digests, ex: &Exemptions) -> Comparison {
    comparable(pre, post).expect("comparable");
    let alts = post.alt.as_ref().map_or(&[][..], |a| a.alternates.as_slice());
    let pre_all: Vec<&Group> = pre.groups.iter().collect();
    let post_all: Vec<&Group> = post.groups.iter().collect();
    let full = compare_groups_with_alternates(&pre_all, &post_all, alts, ex).expect("full");
    match at_sums(pre, post) {
        AtSums::Equal => {
            assert!(full.findings.is_empty() && full.only_pre == 0 && full.only_post == 0);
        }
        AtSums::Differing(g) => {
            assert!(!g.is_empty(), "at_sums must never return empty Differing");
            let in_g = |gr: &&Group| {
                g.binary_search_by(|(c, f)| (*c, f.as_slice()).cmp(&(gr.class, &gr.file))).is_ok()
            };
            let pre_g: Vec<&Group> = pre.groups.iter().filter(in_g).collect();
            let post_g: Vec<&Group> = post.groups.iter().filter(in_g).collect();
            let restricted =
                compare_groups_with_alternates(&pre_g, &post_g, alts, ex).expect("restricted");
            assert_eq!(restricted, full, "§4.1 restriction to G must match full");
        }
    }
    full
}

// WP-143 §4.1: three shapes of exactness: equal sums, equal alternate sum
// (and `tu_alt` fast path), and mixed group (which needs unit lists).
#[test]
fn wp143_s4_1_equal_sums_alt_sum_and_mixed_group() {
    let no_ex = Exemptions::none();
    // 1. Equal sums (C6): both units on both sides, alternate present.
    let pre = digests(vec![decl("/a.h", &[u(1, 1), u(2, 2)])]);
    let post =
        digests_with_alts(vec![decl("/a.h", &[u(1, 1), u(2, 2)])], vec![alt("/a.h", 1, 1, 2, 2)]);
    assert_eq!(at_sums(&pre, &post), AtSums::Equal);
    assert!(taken_alternates(&pre, &post).is_empty());
    assert!(cmp_alt(&pre, &post, &no_ex).findings.is_empty());

    // 2. Equal alternate sum (C1: b already written in Qg, set union drops count by 1;
    //    D1: a replaced by b): `tu_alt == pre.tu` gives AtSums::Equal!
    let pre_c1 = digests(vec![decl("/a.h", &[u(2, 2)]), decl("/b.h", &[u(9, 9)])]);
    let post_c1 = digests_with_alts(
        vec![decl("/a.h", &[u(1, 1), u(2, 2)]), decl("/b.h", &[u(9, 9)])],
        vec![alt("/a.h", 1, 1, 2, 2)],
    );
    assert_ne!(pre_c1.tu, post_c1.tu);
    assert_eq!(pre_c1.tu, post_c1.alt.as_ref().unwrap().tu);
    assert_eq!(at_sums(&pre_c1, &post_c1), AtSums::Equal);
    assert_eq!(taken_alternates(&pre_c1, &post_c1).len(), 1);
    assert!(cmp_alt(&pre_c1, &post_c1, &no_ex).findings.is_empty());

    // 3. Mixed group (C7: pre has both a and b; post has a with alt b):
    //    neither written sum nor alternate sum equals pre's sum -> group is in G,
    //    and unit-list step 1a keeps a (in Pg) and adds b (in Pg) -> no finding!
    let pre_c7 = digests(vec![decl("/a.h", &[u(1, 1), u(2, 2)]), decl("/b.h", &[u(9, 9)])]);
    let post_c7 = digests_with_alts(
        vec![decl("/a.h", &[u(1, 1)]), decl("/b.h", &[u(9, 9)])],
        vec![alt("/a.h", 1, 1, 2, 2)],
    );
    assert_eq!(at_sums(&pre_c7, &post_c7), AtSums::Differing(vec![(Declared, b"/a.h".to_vec())]));
    assert_eq!(taken_alternates(&pre_c7, &post_c7).len(), 1);
    assert!(cmp_alt(&pre_c7, &post_c7, &no_ex).findings.is_empty());

    // Mixed group with one untouched unit with an alternate and one redirected unit.
    let pre_mix = digests(vec![decl("/a.h", &[u(1, 1), u(4, 4)])]);
    let post_mix = digests_with_alts(
        vec![decl("/a.h", &[u(1, 1), u(3, 3)])],
        vec![alt("/a.h", 1, 1, 2, 2), alt("/a.h", 3, 3, 4, 4)],
    );
    assert_eq!(at_sums(&pre_mix, &post_mix), AtSums::Differing(vec![(Declared, b"/a.h".to_vec())]));
    assert!(cmp_alt(&pre_mix, &post_mix, &no_ex).findings.is_empty());
}

// WP-143: step 1a does NOT depend on the order of alternates (tested over
// every permutation of overlapping and chained alternates).
#[test]
fn wp143_step1a_order_independent() {
    let pre_g = decl("/a.h", &[u(2, 2), u(3, 3), u(5, 5)]);
    let post_g = decl("/a.h", &[u(1, 1), u(2, 2), u(4, 4)]);
    let alts = [
        alt("/a.h", 1, 1, 2, 2),
        alt("/a.h", 1, 1, 3, 3),
        alt("/a.h", 2, 2, 5, 5),
        alt("/a.h", 4, 4, 5, 5),
    ];
    let ex = Exemptions::none();
    let base = compare_groups_with_alternates(&[&pre_g], &[&post_g], &alts, &ex).unwrap();
    // Reverse and every cyclic shift + swap must give the identical Comparison.
    let mut rev = alts.to_vec();
    rev.reverse();
    assert_eq!(compare_groups_with_alternates(&[&pre_g], &[&post_g], &rev, &ex).unwrap(), base);
    for rot in 1..alts.len() {
        let mut v = alts.to_vec();
        v.rotate_left(rot);
        assert_eq!(compare_groups_with_alternates(&[&pre_g], &[&post_g], &v, &ex).unwrap(), base);
    }
    // Verify the exact result: 1 not in Pg -> removed, 2 & 3 in Pg -> added;
    // 2 in Pg -> kept, 5 in Pg -> added; 4 not in Pg -> removed, 5 in Pg -> added.
    // Qg' = {2, 3, 5} == Pg -> no findings!
    assert!(base.findings.is_empty());
}

// WP-143: alternate sum is NEVER used when a group has an indeterminate unit,
// and an indeterminate unit's alternate is ignored by step 1a.
#[test]
fn wp143_indeterminate_group_never_uses_alt_sum() {
    let pre = digests(vec![decl("/a.h", &[u(2, 2), ui(9, 9)])]);
    let post =
        digests_with_alts(vec![decl("/a.h", &[u(1, 1), ui(9, 9)])], vec![alt("/a.h", 1, 1, 2, 2)]);
    // Group /a.h has indeterminate == 1, so it has NO AltGroupSum.
    assert!(post.alt.as_ref().unwrap().groups.is_empty());
    assert_eq!(at_sums(&pre, &post), AtSums::Differing(vec![(Declared, b"/a.h".to_vec())]));
    // Even if an adversary forges an AltGroupSum and matching tu_alt on an
    // indeterminate group, `comparable` rejects it and `at_sums` STILL returns Differing!
    let mut forged = post.clone();
    let au = alt_group_units(
        post.groups[0].units.as_deref().unwrap(),
        &post.alt.as_ref().unwrap().alternates,
    );
    let ag = AltGroupSum {
        class: Declared,
        file: b"/a.h".to_vec(),
        count: au.len() as u64,
        digest: group_digest(&au),
    };
    forged.alt.as_mut().unwrap().groups = vec![ag];
    forged.alt.as_mut().unwrap().tu = pre.tu;
    assert!(comparable(&pre, &forged).is_err());
    assert_eq!(at_sums(&pre, &forged), AtSums::Differing(vec![(Declared, b"/a.h".to_vec())]));

    // Indeterminate written unit `a` has no alternate in step 1a.
    let pre_det = decl("/a.h", &[u(2, 2)]);
    let post_ind = decl("/a.h", &[ui(1, 1)]);
    let c = compare_groups_with_alternates(
        &[&pre_det],
        &[&post_ind],
        &[alt("/a.h", 1, 1, 2, 2)],
        &Exemptions::none(),
    )
    .unwrap();
    assert_eq!(c.findings.len(), 2);
    assert!(c.findings.iter().any(|f| f.kind == Removed && f.key == Some(key(2))));
    assert!(c.findings.iter().any(|f| f.kind == Indeterminate && f.key == Some(key(1))));
}

// WP-143: `tu_alt` is NEVER accepted when a group without an alternate differs.
#[test]
fn wp143_tu_alt_rejected_when_non_alt_group_differs() {
    let pre = digests(vec![decl("/a.h", &[u(2, 2)]), decl("/b.h", &[u(9, 9)])]);
    let post = digests_with_alts(
        vec![decl("/a.h", &[u(1, 1)]), decl("/b.h", &[u(9, 10)])],
        vec![alt("/a.h", 1, 1, 2, 2)],
    );
    assert_ne!(pre.tu, post.alt.as_ref().unwrap().tu);
    // /a.h's alternate sum equals pre's /a.h (so /a.h is outside G),
    // while /b.h (no alternate) differs (so /b.h IS in G)!
    assert_eq!(at_sums(&pre, &post), AtSums::Differing(vec![(Declared, b"/b.h".to_vec())]));
    let c = cmp_alt(&pre, &post, &Exemptions::none());
    assert_eq!(c.findings, vec![f(Changed, 9, "/b.h", Some(9), Some(10))]);
}

// WP-141 §8.7 mutations 9, 10, 12 at the slip_verify boundary.
#[test]
fn wp143_mutations_9_10_12() {
    let ex = Exemptions::none();
    // M9a: alternate NOT taken when pre-image's group lacks b.
    let pre = digests(vec![decl("/a.h", &[u(3, 3)])]);
    let post = digests_with_alts(vec![decl("/a.h", &[u(1, 1)])], vec![alt("/a.h", 1, 1, 2, 2)]);
    let c = cmp_alt(&pre, &post, &ex);
    assert_eq!(c.findings.len(), 2);
    assert!(c.findings.iter().any(|x| x.kind == Removed && x.key == Some(key(3))));
    assert!(c.findings.iter().any(|x| x.kind == Added && x.key == Some(key(1))));

    // M9b (T6): alternate in /x.h MUST NOT absorb removal in /y.h!
    let pre_t6 = digests(vec![decl("/x.h", &[u(1, 1)]), decl("/y.h", &[u(2, 2)])]);
    let post_t6 = digests_with_alts(vec![decl("/x.h", &[u(1, 1)])], vec![alt("/x.h", 1, 1, 2, 2)]);
    let c = cmp_alt(&pre_t6, &post_t6, &ex);
    assert_eq!(c.findings, vec![f(Removed, 2, "/y.h", Some(2), None)]);

    // M12: alternate sum with an alternate left out does NOT equal pre's sum
    // when both alternates are needed, AND leaving out an alternate from
    // AltGroupSum is rejected by `Shard::validate`.
    let pre_m12 = digests(vec![decl("/a.h", &[u(2, 2), u(4, 4)])]);
    let post_m12 = digests_with_alts(
        vec![decl("/a.h", &[u(1, 1), u(3, 3)])],
        vec![alt("/a.h", 1, 1, 2, 2), alt("/a.h", 3, 3, 4, 4)],
    );
    assert_eq!(at_sums(&pre_m12, &post_m12), AtSums::Equal);
    // If an alternate is left out of alt_group_units, the sum differs from pre.
    let partial = alt_group_units(&[u(1, 1), u(3, 3)], &[alt("/a.h", 1, 1, 2, 2)]);
    assert_ne!(group_digest(&partial), pre_m12.groups[0].digest);
}

// WP-143 Fix Round 1 MF1: when one group matches by alternate sum (D1: /a.h)
// and another matches by written sum while offering a non-matching alternate
// (D2: /b.h), both `post.tu` and `post.alt.tu` differ from `pre.tu`, yet every
// group is excluded from `G` -> `at_sums` MUST return `AtSums::Equal` (not
// empty `Differing`).
#[test]
fn wp143_at_sums_empty_g_returns_equal() {
    let pre = digests(vec![decl("/a.h", &[u(2, 2)]), decl("/b.h", &[u(3, 3)])]);
    let post = digests_with_alts(
        vec![decl("/a.h", &[u(1, 1)]), decl("/b.h", &[u(3, 3)])],
        vec![alt("/a.h", 1, 1, 2, 2), alt("/b.h", 3, 3, 4, 4)],
    );
    assert_ne!(pre.tu, post.tu);
    assert_ne!(pre.tu, post.alt.as_ref().unwrap().tu);
    assert_eq!(at_sums(&pre, &post), AtSums::Equal);
    let c = cmp_alt(&pre, &post, &Exemptions::none());
    assert!(c.findings.is_empty());
    let taken = taken_alternates(&pre, &post);
    assert_eq!(taken, vec![&alt("/a.h", 1, 1, 2, 2)]);
}

fn make_u32_digest(tag: u8, n: u32) -> Digest {
    let mut b = [0u8; 32];
    b[0] = tag;
    b[1..5].copy_from_slice(&n.to_le_bytes());
    Digest(b)
}

fn make_units(base: u32, offset: u32, count: u32) -> Vec<Unit> {
    (0..count)
        .map(|j| Unit {
            key: make_u32_digest(0x50, base + offset + j),
            digest: make_u32_digest(0x60, base + offset + j),
            flags: 0,
        })
        .collect()
}

fn push_group_alts(alts: &mut Vec<Alternate>, file: &str, base: u32, w_off: u32, a_off: u32) {
    for j in 0..4 {
        alts.push(Alternate {
            class: Declared,
            file: file.as_bytes().to_vec(),
            written_key: make_u32_digest(0x50, base + w_off + j),
            written_digest: make_u32_digest(0x60, base + w_off + j),
            alt_key: make_u32_digest(0x50, base + a_off + j),
            alt_digest: make_u32_digest(0x60, base + a_off + j),
        });
    }
}

// WP-143 Fix Round 1 SF6: many groups and many alternates exercise the
// O((G + A) log (G + A)) slicing in `multisets` and binary search in
// `taken_alternates` (including an unsorted alternates slice).
#[test]
fn wp143_many_groups_and_alternates() {
    let (mut pre_groups, mut post_groups, mut alts) = (Vec::new(), Vec::new(), Vec::new());
    let (mut expected_taken, mut expected_findings, mut expected_g) = (0usize, 0usize, 0usize);

    for i in 0u32..400 {
        let file = format!("/h/f{i:04}.h");
        let base = i * 16;
        match i % 4 {
            // Equal by written sum, with 4 unused alternates (D2-like).
            0 => {
                let us = make_units(base, 0, 4);
                pre_groups.push(decl(&file, &us));
                post_groups.push(decl(&file, &us));
                push_group_alts(&mut alts, &file, base, 0, 8);
            }
            // Equal by alternate sum (D1-like): all 4 units redirected.
            1 => {
                pre_groups.push(decl(&file, &make_units(base, 0, 4)));
                post_groups.push(decl(&file, &make_units(base, 4, 4)));
                push_group_alts(&mut alts, &file, base, 4, 0);
                expected_taken += 4;
            }
            // Mixed C7-like group in G: pre has both written & alt; post has written + alt.
            2 => {
                let mut p_us = make_units(base, 0, 8);
                p_us.sort();
                pre_groups.push(decl(&file, &p_us));
                post_groups.push(decl(&file, &make_units(base, 4, 4)));
                push_group_alts(&mut alts, &file, base, 4, 0);
                expected_taken += 4;
                expected_g += 1;
            }
            // Genuine change beside 4 redirected units: in G, 1 Changed finding.
            _ => {
                let mut p_us = make_units(base, 0, 4);
                p_us.push(Unit {
                    key: make_u32_digest(0x50, base + 10),
                    digest: make_u32_digest(0x60, base + 10),
                    flags: 0,
                });
                let mut q_us = make_units(base, 4, 4);
                q_us.push(Unit {
                    key: make_u32_digest(0x50, base + 10),
                    digest: make_u32_digest(0x60, base + 11),
                    flags: 0,
                });
                pre_groups.push(decl(&file, &p_us));
                post_groups.push(decl(&file, &q_us));
                push_group_alts(&mut alts, &file, base, 4, 0);
                expected_taken += 4;
                expected_findings += 1;
                expected_g += 1;
            }
        }
    }

    let pre = digests(pre_groups);
    let post = digests_with_alts(post_groups, alts);
    comparable(&pre, &post).expect("comparable");
    let AtSums::Differing(g) = at_sums(&pre, &post) else {
        panic!("expected Differing");
    };
    assert_eq!(g.len(), expected_g);
    let c = cmp_alt(&pre, &post, &Exemptions::none());
    assert_eq!(c.findings.len(), expected_findings);
    assert!(c.findings.iter().all(|x| x.kind == Changed));
    assert_eq!(taken_alternates(&pre, &post).len(), expected_taken);

    // Also verify unsorted alternates slice gives the identical comparison.
    let mut rev_alts = post.alt.as_ref().unwrap().alternates.clone();
    rev_alts.reverse();
    let pre_all: Vec<&Group> = pre.groups.iter().collect();
    let post_all: Vec<&Group> = post.groups.iter().collect();
    let c_rev = compare_groups_with_alternates(&pre_all, &post_all, &rev_alts, &Exemptions::none())
        .expect("unsorted alts");
    assert_eq!(c_rev, c);
}

#[test]
fn wp470_an_edit_set_key_alone_is_never_an_entity_exemption() {
    let whole = slip_model::declared::Declared::new(vec![], vec![key(1)], vec![], vec![]).unwrap();
    let pre = [decl("/a.h", &[u(1, 1)])];
    let post = [decl("/a.h", &[u(1, 2)])];
    assert_eq!(run(&pre, &post, &Exemptions::from_declared(&whole)), used(&[1]));
    let scoped = whole.at_edit_sites();
    assert_eq!(run(&pre, &post, &Exemptions::from_declared(&scoped)), plain(&pre, &post));
}
