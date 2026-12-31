//! WP-345: a failed substitution attempt that one image has and the other
//! has not (or has with another digest) is compared through the selection
//! it fed (`spec/verify.md` §4 step 3): accepted only when the walk of the
//! image that has it proves its places (`AttemptFeed::holders`) and every
//! unit of their holders is the same in both images, or a pair step 2r
//! accepted.

use slip_model::Digest;
use slip_model::digests::{Group, GroupClass, Unit, group_digest};
use slip_model::relaxed::{
    AttemptFeed, RelaxedSite, RelaxedUnit, SCOPED_EXISTING, SetElem, SiteKind, set_payload_digest,
};
use slip_model::verdict::FindingKind;
use slip_verify::compare::{
    ATTEMPT_NO_CONTEXT, ATTEMPT_NO_FEED, ATTEMPT_NO_HOLDER, ATTEMPT_NOT_ATTEMPT, Comparison,
    Exemptions, HOLDER_DIFFERS, HOLDER_INDETERMINATE, OUTER_UNPROVEN, RelaxedContext,
    UNPROVEN_REASONS, compare_groups_relaxed,
};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn group(class: GroupClass, file: &[u8], mut units: Vec<Unit>) -> Group {
    units.sort_by_key(|u| (u.key, u.digest));
    let count = units.len() as u64;
    let indeterminate = units.iter().filter(|u| u.is_indeterminate()).count() as u64;
    let digest = group_digest(&units);
    Group { class, file: file.to_vec(), count, indeterminate, digest, units: Some(units) }
}

fn unit(key: u8, dig: u8) -> Unit {
    Unit { key: d(key), digest: d(dig), flags: 0 }
}

/// A failed attempt's unit: derived, flag bit 3.
fn attempt(key: u8, dig: u8) -> Unit {
    Unit { key: d(key), digest: d(dig), flags: Unit::SUBSTITUTION_ATTEMPT }
}

fn feed(key: u8, dig: u8, holders: Result<Vec<u8>, &'static str>) -> AttemptFeed {
    AttemptFeed {
        key: d(key),
        digest: d(dig),
        holders: holders.map(|h| h.into_iter().map(d).collect()),
        outers: Vec::new(),
    }
}

const ATTEMPT: u8 = 0xa0;
const CALLER: u8 = 0x10;
const CALLER_OPERANDS: u8 = 0x11;

/// The images: the caller's declared unit (`pre_caller`, `post_caller`
/// digests), its operand unit (derived, equal), and the attempt on the
/// pre-image only.
fn run(
    pre_caller: u8,
    post_caller: u8,
    pre_attempts: &[AttemptFeed],
    post_attempts: &[AttemptFeed],
    relaxed: bool,
) -> Comparison {
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, pre_caller)]);
    let post_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, post_caller)]);
    let pre_v =
        group(GroupClass::Derived, b"a.cpp", vec![unit(CALLER_OPERANDS, 1), attempt(ATTEMPT, 2)]);
    let post_v = group(GroupClass::Derived, b"a.cpp", vec![unit(CALLER_OPERANDS, 1)]);
    let holds = |_: u64| false;
    let cx = RelaxedContext {
        pre: &[],
        post: &[],
        pre_alternates: &[],
        has_namespace_rule: true,
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts,
        post_attempts,
    };
    compare_groups_relaxed(
        &[&pre_d, &pre_v],
        &[&post_d, &post_v],
        &Exemptions::none(),
        relaxed.then_some(&cx),
    )
    .expect("comparison")
}

/// Whether the attempt is a finding. It is none of which something that was found
/// may differ (WP-908): a substitution that was dropped found nothing.
fn attempt_finding(c: &Comparison) -> bool {
    assert!(c.found_differs.binary_search(&d(ATTEMPT)).is_err(), "{:?}", c.found_differs);
    derived_finding(c)
}

fn derived_finding(c: &Comparison) -> bool {
    c.findings.iter().any(|f| f.kind == FindingKind::DerivedChanged && f.key == Some(d(ATTEMPT)))
}

#[test]
fn one_sided_attempt_with_its_holders_equal_is_accepted() {
    let feeds = [feed(ATTEMPT, 2, Ok(vec![CALLER, CALLER_OPERANDS]))];
    let c = run(5, 5, &feeds, &[], true);
    assert!(c.findings.is_empty(), "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_accepted, 1);
    assert_eq!(c.relaxed_stats.attempts_unproven, 0);
}

/// A string site of the holder `CALLER`: payload `payload`, claim 0.
fn string_site(payload: u8) -> RelaxedSite {
    RelaxedSite {
        kind: SiteKind::String,
        payload: d(payload),
        keep: false,
        rows: 0,
        hider: false,
        clear: false,
        hider_refs: vec![],
        elems: vec![],
        main: true,
        marks: vec![0],
        spaces: Vec::new(),
        text: Some(d(payload)),
        gap: None,
        call: None,
    }
}

/// The caller's relaxed unit: strict digest `strict`, relaxed digest
/// `relaxed` (what the unit writes outside its sites), and `sites`.
fn caller_relaxed(strict: u8, relaxed: u8, sites: Vec<RelaxedSite>) -> RelaxedUnit {
    RelaxedUnit {
        class: GroupClass::Declared,
        entity: None,
        key: d(CALLER),
        digest: d(strict),
        relaxed: d(relaxed),
        open: d(relaxed),
        frame: d(8),
        sites,
        name: "caller()".into(),
    }
}

/// WP-289: the caller's declared unit differs (5 to 6) only in a string
/// site (payload 3 to 4, claim 0 holds); the failed attempt is on the
/// pre-image only (digest 2) or on both sides (`post` digest), its unit
/// `post_unit` on the post-image when given, its feeds naming the caller.
/// `pre_relaxed` and `post_relaxed` are the caller's relaxed digests.
fn wp289_string_holder(
    (pre_relaxed, post_relaxed): (u8, u8),
    post_unit: Option<Unit>,
    has_namespace_rule: bool,
) -> Comparison {
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 5)]);
    let post_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 6)]);
    let pre_v = group(GroupClass::Derived, b"a.cpp", vec![attempt(ATTEMPT, 2)]);
    let post_v = group(GroupClass::Derived, b"a.cpp", post_unit.into_iter().collect());
    let pre = [caller_relaxed(5, pre_relaxed, vec![string_site(3)])];
    let post = [caller_relaxed(6, post_relaxed, vec![string_site(4)])];
    let pre_feeds = [feed(ATTEMPT, 2, Ok(vec![CALLER]))];
    let post_feeds: Vec<AttemptFeed> =
        post_unit.map(|u| feed(ATTEMPT, u.digest.0[0], Ok(vec![CALLER]))).into_iter().collect();
    let cx = RelaxedContext {
        pre: &pre,
        post: &post,
        pre_alternates: &[],
        has_namespace_rule,
        namespace_rule_used: has_namespace_rule,
        closed_world: None,
        claim_holds: &|claim| claim == 0,
        pre_attempts: &pre_feeds,
        post_attempts: &post_feeds,
    };
    compare_groups_relaxed(&[&pre_d, &pre_v], &[&post_d, &post_v], &Exemptions::none(), Some(&cx))
        .expect("comparison")
}

/// WP-289 (`spec/verify.md` §4 step 3): a holder that step 2r accepted
/// through a changed string site is settled like any accepted pair, so the
/// failed attempt it holds is discharged. The site passes only as the
/// operand of an array-to-pointer decay in a frame otherwise equal: what
/// reads the bound leaves no string site.
#[test]
fn wp289_a_string_accepted_holder_discharges_the_attempt() {
    for has_namespace_rule in [true, false] {
        let c = wp289_string_holder((7, 7), None, has_namespace_rule);
        assert_eq!(c.accepted.len(), 1, "{has_namespace_rule}");
        assert_eq!(c.accepted[0].strings, 1);
        assert!(c.findings.is_empty(), "{has_namespace_rule}: {:?}", c.findings);
        assert!(c.unproven.is_empty(), "{:?}", c.unproven);
        assert_eq!(c.relaxed_stats.attempts_accepted, 1);
        assert_eq!(c.relaxed_stats.attempts_unproven, 0);
        // Two-sided: the attempt in both images with another digest (the
        // bound is in its key or bindings), the same holder.
        let c = wp289_string_holder((7, 7), Some(attempt(ATTEMPT, 3)), has_namespace_rule);
        assert!(c.findings.is_empty(), "{has_namespace_rule}: {:?}", c.findings);
        assert_eq!(c.relaxed_stats.attempts_accepted, 1);
    }
}

/// WP-289: the holder's string site changed, and the holder differs
/// outside it too (its relaxed digest, what it writes outside its sites:
/// a callee, a conversion, a type or a value). Step 2r refuses the pair,
/// the holder is not the same, and the attempt stays a finding.
#[test]
fn wp289_a_holder_changed_outside_its_string_site_does_not_discharge() {
    for has_namespace_rule in [true, false] {
        let c = wp289_string_holder((7, 9), None, has_namespace_rule);
        assert!(c.accepted.is_empty(), "{:?}", c.accepted);
        assert!(attempt_finding(&c), "{has_namespace_rule}: {:?}", c.findings);
        assert_eq!(why(&c, ATTEMPT), Some(HOLDER_DIFFERS), "{:?}", c.unproven);
        assert_eq!(c.relaxed_stats.attempts_accepted, 0);
        reasons_well_formed(&c);
    }
}

/// WP-289: a deduction that fails in one image and succeeds in the other
/// (one key, an attempt unit on one side and a unit that is no attempt on
/// the other) is not a failed-attempt unit on both sides, and a holder
/// accepted through a string site does not discharge it.
#[test]
fn wp289_a_unit_that_is_not_an_attempt_is_not_discharged() {
    for has_namespace_rule in [true, false] {
        let c = wp289_string_holder((7, 7), Some(unit(ATTEMPT, 3)), has_namespace_rule);
        assert_eq!(c.accepted.len(), 1);
        assert!(derived_finding(&c), "{has_namespace_rule}: {:?}", c.findings);
        assert_eq!(why(&c, ATTEMPT), Some(ATTEMPT_NOT_ATTEMPT), "{:?}", c.unproven);
        reasons_well_formed(&c);
    }
}

/// WP-289 review attack 3: without a namespace rule the set-site arm of
/// step 2r stays closed (`spec/verify.md` §4 step 2r). The holder differs
/// only in a set site that gained a mover, which a used namespace rule
/// accepts and so discharges the attempt; without a rule, or with one not
/// used, the pair is refused and the attempt stays a finding.
#[test]
fn wp289_without_a_used_namespace_rule_a_set_site_holder_does_not_discharge() {
    let e_pre = SetElem { ref_bytes: b"old".to_vec(), key: Some(d(0x50)), scoped: 2 };
    let e_post =
        SetElem { ref_bytes: b"new".to_vec(), key: Some(d(0x51)), scoped: SCOPED_EXISTING };
    let set = |elems: Vec<SetElem>| RelaxedSite {
        kind: SiteKind::Set,
        payload: set_payload_digest(&elems),
        keep: false,
        rows: 1,
        hider: false,
        clear: true,
        hider_refs: vec![],
        elems,
        main: false,
        marks: vec![],
        spaces: Vec::new(),
        text: None,
        gap: None,
        call: None,
    };
    let pre = [caller_relaxed(5, 7, vec![set(vec![e_pre.clone()])])];
    let post = [caller_relaxed(6, 7, vec![set(vec![e_pre, e_post])])];
    let compare = |has_namespace_rule: bool, namespace_rule_used: bool| {
        let pre_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 5)]);
        let post_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 6)]);
        let pre_v = group(GroupClass::Derived, b"a.cpp", vec![attempt(ATTEMPT, 2)]);
        let post_v = group(GroupClass::Derived, b"a.cpp", vec![]);
        let feeds = [feed(ATTEMPT, 2, Ok(vec![CALLER]))];
        let cx = RelaxedContext {
            pre: &pre,
            post: &post,
            pre_alternates: &[],
            has_namespace_rule,
            namespace_rule_used,
            closed_world: None,
            claim_holds: &|_| true,
            pre_attempts: &feeds,
            post_attempts: &[],
        };
        compare_groups_relaxed(
            &[&pre_d, &pre_v],
            &[&post_d, &post_v],
            &Exemptions::none(),
            Some(&cx),
        )
        .expect("comparison")
    };
    let used = compare(true, true);
    assert_eq!(used.accepted.len(), 1, "control: {:?}", used.findings);
    assert!(used.findings.is_empty(), "control: {:?}", used.findings);
    for (has, used) in [(false, false), (false, true), (true, false)] {
        let c = compare(has, used);
        assert!(c.accepted.is_empty(), "{has} {used}: {:?}", c.accepted);
        assert!(attempt_finding(&c), "{has} {used}: {:?}", c.findings);
        assert_eq!(why(&c, ATTEMPT), Some(HOLDER_DIFFERS), "{:?}", c.unproven);
    }
}

/// A holder whose group no image's comparison is given (§4.1) is the
/// same in both images.
#[test]
fn a_holder_outside_the_groups_compared_is_the_same() {
    let feeds = [feed(ATTEMPT, 2, Ok(vec![CALLER, 0x77]))];
    let c = run(5, 5, &feeds, &[], true);
    assert!(c.findings.is_empty(), "{:?}", c.findings);
}

/// The selection the attempt fed changed (a vanished candidate that would
/// have won, or any other change of the holder): the attempt stays a
/// difference, with the holder's own.
#[test]
fn one_sided_attempt_with_a_holder_that_differs_is_a_finding() {
    let feeds = [feed(ATTEMPT, 2, Ok(vec![CALLER, CALLER_OPERANDS]))];
    let c = run(5, 6, &feeds, &[], true);
    assert!(attempt_finding(&c), "{:?}", c.findings);
    assert!(c.findings.iter().any(|f| f.kind == FindingKind::Changed && f.key == Some(d(CALLER))));
    assert_eq!(c.relaxed_stats.attempts_unproven, 1);
}

/// Places that prove nothing (an `unswept:*` key, a row that records no
/// selected function, …) keep the difference, whatever the holders.
#[test]
fn one_sided_attempt_whose_places_prove_nothing_is_a_finding() {
    for why in ["place/unswept", "place/incomplete", "place/no-selection", "place/none"] {
        let feeds = [feed(ATTEMPT, 2, Err(why))];
        let c = run(5, 5, &feeds, &[], true);
        assert!(attempt_finding(&c), "{why}: {:?}", c.findings);
        assert_eq!(c.relaxed_stats.attempts_unproven, 1, "{why}");
    }
}

/// No holder at all is no proof.
#[test]
fn one_sided_attempt_with_no_holder_is_a_finding() {
    let feeds = [feed(ATTEMPT, 2, Ok(Vec::new()))];
    let c = run(5, 5, &feeds, &[], true);
    assert!(attempt_finding(&c), "{:?}", c.findings);
}

/// The feed must come from the image that has the attempt, for the same
/// unit digest.
#[test]
fn a_feed_of_the_other_image_or_another_digest_is_no_proof() {
    let other_image = [feed(ATTEMPT, 2, Ok(vec![CALLER]))];
    let c = run(5, 5, &[], &other_image, true);
    assert!(attempt_finding(&c), "{:?}", c.findings);
    let other_digest = [feed(ATTEMPT, 3, Ok(vec![CALLER]))];
    let c = run(5, 5, &other_digest, &[], true);
    assert!(attempt_finding(&c), "{:?}", c.findings);
}

/// Two feeds of one unit: every one must prove.
#[test]
fn every_feed_of_the_unit_must_prove() {
    let feeds = [feed(ATTEMPT, 2, Ok(vec![CALLER])), feed(ATTEMPT, 2, Err("place/unswept"))];
    let c = run(5, 5, &feeds, &[], true);
    assert!(attempt_finding(&c), "{:?}", c.findings);
}

/// Without step 2r's context (no namespace rule) nothing changes: the
/// attempt is a finding, as before WP-345.
#[test]
fn without_the_relaxed_context_the_attempt_is_a_finding() {
    let feeds = [feed(ATTEMPT, 2, Ok(vec![CALLER]))];
    let c = run(5, 5, &feeds, &[], false);
    assert!(attempt_finding(&c), "{:?}", c.findings);
}

/// The same with an attempt on both sides: it was dropped in both, so nothing that
/// was found differs (WP-908).
#[test]
fn wp908_an_attempt_in_both_images_is_nothing_that_was_found() {
    let side = |digest| group(GroupClass::Derived, b"a.cpp", vec![attempt(ATTEMPT, digest)]);
    let (pre, post) = (side(2), side(3));
    let c = compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), None).unwrap();
    assert!(attempt_finding(&c), "{:?}", c.findings);
    assert_eq!(c.found_differs, []);

    // It is dropped as well if the account of why it failed has a gap; a unit that is
    // no attempt, with or without a gap, found something.
    let open = |unit: Unit| Unit { flags: unit.flags | Unit::INDETERMINATE, ..unit };
    let side = |unit| group(GroupClass::Derived, b"a.cpp", vec![unit]);
    let pre = side(open(attempt(ATTEMPT, 2)));
    for (post, found) in [
        (open(attempt(ATTEMPT, 3)), vec![]),
        (attempt(ATTEMPT, 3), vec![]),
        (unit(ATTEMPT, 3), vec![d(ATTEMPT)]),
        (open(unit(ATTEMPT, 3)), vec![d(ATTEMPT)]),
    ] {
        let post = side(post);
        for (p, q) in [(&pre, &post), (&post, &pre)] {
            let c = compare_groups_relaxed(&[p], &[q], &Exemptions::none(), None).unwrap();
            assert_eq!(c.findings.len(), 1, "{:?}", c.findings);
            assert_eq!(c.findings[0].kind, FindingKind::DerivedIndeterminate);
            assert_eq!(c.found_differs, found);
        }
    }
}

/// An attempt on both sides with other digests: each side's unmatched
/// unit needs its own image's proof.
#[test]
fn an_attempt_that_differs_needs_both_images_proof() {
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 5)]);
    let pre_v = group(GroupClass::Derived, b"a.cpp", vec![attempt(ATTEMPT, 2)]);
    let post_v = group(GroupClass::Derived, b"a.cpp", vec![attempt(ATTEMPT, 3)]);
    let holds = |_: u64| false;
    let both = [feed(ATTEMPT, 2, Ok(vec![CALLER]))];
    let post_ok = [feed(ATTEMPT, 3, Ok(vec![CALLER]))];
    let compare = |pre_attempts: &[AttemptFeed], post_attempts: &[AttemptFeed]| {
        let cx = RelaxedContext {
            pre: &[],
            post: &[],
            pre_alternates: &[],
            has_namespace_rule: true,
            namespace_rule_used: true,
            closed_world: None,
            claim_holds: &holds,
            pre_attempts,
            post_attempts,
        };
        compare_groups_relaxed(
            &[&pre_d, &pre_v],
            &[&pre_d, &post_v],
            &Exemptions::none(),
            Some(&cx),
        )
        .expect("comparison")
    };
    let c = compare(&both, &post_ok);
    assert!(c.findings.is_empty(), "{:?}", c.findings);
    let c = compare(&both, &[]);
    assert!(attempt_finding(&c), "{:?}", c.findings);
    let c = compare(&[], &post_ok);
    assert!(attempt_finding(&c), "{:?}", c.findings);
}

/// A key whose unmatched unit on one side is not an attempt (a successful
/// match against a failed one) is not this rule's: a finding.
#[test]
fn an_unmatched_unit_that_is_not_an_attempt_is_a_finding() {
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 5)]);
    let pre_v = group(GroupClass::Derived, b"a.cpp", vec![attempt(ATTEMPT, 2)]);
    let post_v = group(GroupClass::Derived, b"a.cpp", vec![unit(ATTEMPT, 3)]);
    let holds = |_: u64| false;
    let feeds = [feed(ATTEMPT, 2, Ok(vec![CALLER]))];
    // Even a feed for the success (the walk gives none) is no proof.
    let post_feeds = [feed(ATTEMPT, 3, Ok(vec![CALLER]))];
    let cx = RelaxedContext {
        pre: &[],
        post: &[],
        pre_alternates: &[],
        has_namespace_rule: true,
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &feeds,
        post_attempts: &post_feeds,
    };
    let c = compare_groups_relaxed(
        &[&pre_d, &pre_v],
        &[&pre_d, &post_v],
        &Exemptions::none(),
        Some(&cx),
    )
    .expect("comparison");
    assert!(derived_finding(&c), "{:?}", c.findings);
    // The success found something (WP-908).
    assert_eq!(c.found_differs, [d(ATTEMPT)]);
    let c = compare_groups_relaxed(&[&pre_v], &[&post_v], &Exemptions::none(), None).unwrap();
    assert!(derived_finding(&c), "{:?}", c.findings);
    assert_eq!(c.found_differs, [d(ATTEMPT)]);
}

/// A holder that is indeterminate in either image proves nothing, even
/// with equal digests.
#[test]
fn an_indeterminate_holder_is_no_proof() {
    let caller = Unit { key: d(CALLER), digest: d(5), flags: Unit::INDETERMINATE };
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![caller]);
    let pre_v = group(GroupClass::Derived, b"a.cpp", vec![attempt(ATTEMPT, 2)]);
    let post_v = group(GroupClass::Derived, b"a.cpp", vec![]);
    let holds = |_: u64| false;
    let feeds = [feed(ATTEMPT, 2, Ok(vec![CALLER]))];
    let cx = RelaxedContext {
        pre: &[],
        post: &[],
        pre_alternates: &[],
        has_namespace_rule: true,
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &feeds,
        post_attempts: &[],
    };
    let c = compare_groups_relaxed(
        &[&pre_d, &pre_v],
        &[&pre_d, &post_v],
        &Exemptions::none(),
        Some(&cx),
    )
    .expect("comparison");
    assert!(attempt_finding(&c), "{:?}", c.findings);
}

/// A holder that differs only in a derived unit (a function template
/// specialisation's `::<definition>` unit, where Kiln records a dependent
/// call's selection) keeps the attempt a finding: both the declared and the
/// derived units of every holder must be equal.
#[test]
fn one_sided_attempt_with_a_holder_that_differs_only_in_a_derived_unit_is_a_finding() {
    const SPEC_DEFINITION: u8 = 0x12;
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 5)]);
    let pre_v =
        group(GroupClass::Derived, b"a.cpp", vec![unit(SPEC_DEFINITION, 3), attempt(ATTEMPT, 2)]);
    let post_v = group(GroupClass::Derived, b"a.cpp", vec![unit(SPEC_DEFINITION, 4)]);
    let holds = |_: u64| false;
    let compare = |holders: Vec<u8>| {
        let feeds = [feed(ATTEMPT, 2, Ok(holders))];
        let cx = RelaxedContext {
            pre: &[],
            post: &[],
            pre_alternates: &[],
            has_namespace_rule: true,
            namespace_rule_used: true,
            closed_world: None,
            claim_holds: &holds,
            pre_attempts: &feeds,
            post_attempts: &[],
        };
        compare_groups_relaxed(
            &[&pre_d, &pre_v],
            &[&pre_d, &post_v],
            &Exemptions::none(),
            Some(&cx),
        )
        .expect("comparison")
    };
    for holders in [vec![SPEC_DEFINITION], vec![CALLER, SPEC_DEFINITION]] {
        let c = compare(holders.clone());
        assert!(attempt_finding(&c), "{holders:?}: {:?}", c.findings);
        assert_eq!(c.relaxed_stats.attempts_unproven, 1, "{holders:?}");
        assert_eq!(c.relaxed_stats.attempts_accepted, 0, "{holders:?}");
    }
    // The control: a holder whose declared unit is all it has is accepted.
    let c = compare(vec![CALLER]);
    assert!(!attempt_finding(&c), "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_accepted, 1);
}

// WP-391: an attempt made inside another substitution. Kiln links it to the
// outer key (`subst:<outer key>`), and the walk gives that key's unit
// (`AttemptFeed::outers`). The attempt is proven when every outer key is:
// the same in both images, or itself a proven attempt, up the chain.

const OUTER: u8 = 0xb0;
const NESTED: u8 = 0xb1;
const INNER: u8 = 0xb2;

/// A feed whose places are all `Subst` ones: no holder, these outer keys.
fn nested(key: u8, dig: u8, outers: &[u8]) -> AttemptFeed {
    AttemptFeed {
        key: d(key),
        digest: d(dig),
        holders: Ok(Vec::new()),
        outers: outers.iter().copied().map(d).collect(),
    }
}

/// The caller's declared unit (`pre_caller`, `post_caller` digests) and
/// the derived units `pre_v`, `post_v`, compared with the feeds.
fn run_nested(
    (pre_caller, post_caller): (u8, u8),
    pre_v: Vec<Unit>,
    post_v: Vec<Unit>,
    pre_attempts: &[AttemptFeed],
    post_attempts: &[AttemptFeed],
) -> Comparison {
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, pre_caller)]);
    let post_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, post_caller)]);
    let pre_v = group(GroupClass::Derived, b"a.cpp", pre_v);
    let post_v = group(GroupClass::Derived, b"a.cpp", post_v);
    let holds = |_: u64| false;
    let cx = RelaxedContext {
        pre: &[],
        post: &[],
        pre_alternates: &[],
        has_namespace_rule: true,
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts,
        post_attempts,
    };
    compare_groups_relaxed(&[&pre_d, &pre_v], &[&post_d, &post_v], &Exemptions::none(), Some(&cx))
        .expect("comparison")
}

/// The keys of the `derived_changed` findings, ascending.
fn changed(c: &Comparison) -> Vec<Digest> {
    let mut v: Vec<Digest> = c
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::DerivedChanged)
        .filter_map(|f| f.key)
        .collect();
    v.sort_unstable();
    v
}

/// The lost outer attempt (placed at the call in the caller, the same in
/// both images) and the attempts made in it, on the pre-image only.
fn lost_chain() -> Vec<Unit> {
    vec![attempt(OUTER, 1), attempt(NESTED, 2), attempt(INNER, 3)]
}

/// The probe's shape: the outer deduction is accepted at its call, and the
/// alias bindings and partial match made in it follow it up the chain.
#[test]
fn wp391_nested_attempt_follows_its_accepted_outer_up_the_chain() {
    let feeds = [
        feed(OUTER, 1, Ok(vec![CALLER])),
        nested(NESTED, 2, &[OUTER]),
        nested(INNER, 3, &[NESTED]),
    ];
    let c = run_nested((5, 5), lost_chain(), vec![], &feeds, &[]);
    assert!(c.findings.is_empty(), "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_accepted, 3);
    assert_eq!(c.relaxed_stats.attempts_unproven, 0);
}

/// An outer that is not proven (its places prove nothing, its holder
/// changed, or it has no feed) leaves every attempt below it a finding.
#[test]
fn wp391_an_outer_that_is_not_proven_proves_nothing() {
    let below = [nested(NESTED, 2, &[OUTER]), nested(INNER, 3, &[NESTED])];
    let all = vec![d(OUTER), d(NESTED), d(INNER)];
    for (label, outer, caller) in [
        ("unswept", Some(feed(OUTER, 1, Err("place/unswept"))), (5, 5)),
        ("holder changed", Some(feed(OUTER, 1, Ok(vec![CALLER]))), (5, 6)),
        ("no feed", None, (5, 5)),
    ] {
        let mut feeds: Vec<AttemptFeed> = outer.into_iter().chain(below.clone()).collect();
        feeds.sort_by_key(|f| (f.key, f.digest));
        let c = run_nested(caller, lost_chain(), vec![], &feeds, &[]);
        assert_eq!(changed(&c), all, "{label}: {:?}", c.findings);
        assert_eq!(c.relaxed_stats.attempts_unproven, 3, "{label}");
        assert_eq!(c.relaxed_stats.attempts_accepted, 0, "{label}");
    }
}

/// An outer that differs between the images, as a unit that is no
/// attempt (a successful substitution whose bindings changed): the attempt
/// made in it is not proven.
#[test]
fn wp391_an_outer_that_differs_between_images_proves_nothing() {
    let feeds = [nested(NESTED, 2, &[OUTER])];
    let c = run_nested(
        (5, 5),
        vec![unit(OUTER, 1), attempt(NESTED, 2)],
        vec![unit(OUTER, 9)],
        &feeds,
        &[],
    );
    assert_eq!(changed(&c), [d(OUTER), d(NESTED)], "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_unproven, 1);
}

/// An outer the same in both images proves the attempt made in it, on
/// either side and with another digest on the other side.
#[test]
fn wp391_an_outer_the_same_in_both_images_proves() {
    let c = run_nested(
        (5, 5),
        vec![unit(OUTER, 1), attempt(NESTED, 2)],
        vec![unit(OUTER, 1), attempt(NESTED, 3)],
        &[nested(NESTED, 2, &[OUTER])],
        &[nested(NESTED, 3, &[OUTER])],
    );
    assert!(c.findings.is_empty(), "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_accepted, 1);
    // Each side's unmatched unit needs its own image's link.
    let c = run_nested(
        (5, 5),
        vec![unit(OUTER, 1), attempt(NESTED, 2)],
        vec![unit(OUTER, 1), attempt(NESTED, 3)],
        &[nested(NESTED, 2, &[OUTER])],
        &[],
    );
    assert_eq!(changed(&c), [d(NESTED)], "{:?}", c.findings);
}

/// A chain that never reaches a construct place (a cycle, or a key
/// linked to itself) proves nothing: the least fixed point.
#[test]
fn wp391_a_cycle_proves_nothing() {
    let units = vec![attempt(NESTED, 2), attempt(INNER, 3)];
    let cycle = [nested(NESTED, 2, &[INNER]), nested(INNER, 3, &[NESTED])];
    let c = run_nested((5, 5), units.clone(), vec![], &cycle, &[]);
    assert_eq!(changed(&c), [d(NESTED), d(INNER)], "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_unproven, 2);
    let to_itself = [nested(NESTED, 2, &[NESTED])];
    let c = run_nested((5, 5), vec![attempt(NESTED, 2)], vec![], &to_itself, &[]);
    assert_eq!(changed(&c), [d(NESTED)], "{:?}", c.findings);
    // A cycle hanging off a proven outer is still a cycle.
    let feeds = [
        feed(OUTER, 1, Ok(vec![CALLER])),
        nested(NESTED, 2, &[OUTER, INNER]),
        nested(INNER, 3, &[NESTED]),
    ];
    let c = run_nested((5, 5), lost_chain(), vec![], &feeds, &[]);
    assert_eq!(changed(&c), [d(NESTED), d(INNER)], "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_accepted, 1);
}

/// A broken chain (the walk found no unit for the outer key) is a feed
/// that proves nothing.
#[test]
fn wp391_a_broken_chain_proves_nothing() {
    let feeds = [feed(OUTER, 1, Ok(vec![CALLER])), feed(NESTED, 2, Err("place/no-outer-unit"))];
    let c = run_nested((5, 5), vec![attempt(OUTER, 1), attempt(NESTED, 2)], vec![], &feeds, &[]);
    assert_eq!(changed(&c), [d(NESTED)], "{:?}", c.findings);
}

/// Every outer of a key must be proven, and so must every holder of a key
/// with construct places beside its `Subst` ones.
#[test]
fn wp391_every_outer_and_holder_must_prove() {
    // Two outers, one not proven.
    let feeds = [
        feed(OUTER, 1, Ok(vec![CALLER])),
        nested(NESTED, 2, &[OUTER, INNER]),
        feed(INNER, 3, Err("place/unswept")),
    ];
    let c = run_nested((5, 5), lost_chain(), vec![], &feeds, &[]);
    assert_eq!(changed(&c), [d(NESTED), d(INNER)], "{:?}", c.findings);
    assert_eq!(c.unproven[0].1.outer, Some(d(INNER)));
    // A holder beside the outer: it must be the same too.
    let mixed = |holders: Vec<u8>| AttemptFeed {
        key: d(NESTED),
        digest: d(2),
        holders: Ok(holders.into_iter().map(d).collect()),
        outers: vec![d(OUTER)],
    };
    let units = || vec![unit(CALLER_OPERANDS, 1), attempt(OUTER, 1), attempt(NESTED, 2)];
    let post = || vec![unit(CALLER_OPERANDS, 7)];
    let feeds = [feed(OUTER, 1, Ok(vec![CALLER])), mixed(vec![CALLER_OPERANDS])];
    let c = run_nested((5, 5), units(), post(), &feeds, &[]);
    assert!(changed(&c).contains(&d(NESTED)), "{:?}", c.findings);
    assert!(!changed(&c).contains(&d(OUTER)), "{:?}", c.findings);
    let feeds = [feed(OUTER, 1, Ok(vec![CALLER])), mixed(vec![CALLER])];
    let c = run_nested((5, 5), units(), post(), &feeds, &[]);
    assert!(!changed(&c).contains(&d(NESTED)), "{:?}", c.findings);
}

/// No step 2r context: every unmatched attempt is a finding, nested or not.
#[test]
fn wp391_without_the_relaxed_context_a_nested_attempt_is_a_finding() {
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 5)]);
    let pre_v = group(GroupClass::Derived, b"a.cpp", lost_chain());
    let post_v = group(GroupClass::Derived, b"a.cpp", vec![]);
    let c =
        compare_groups_relaxed(&[&pre_d, &pre_v], &[&pre_d, &post_v], &Exemptions::none(), None)
            .expect("comparison");
    assert_eq!(changed(&c), [d(OUTER), d(NESTED), d(INNER)], "{:?}", c.findings);
}

/// The probe's chain passes a substitution that succeeded (the alias
/// `is_detected<HasF, int>`, made in the lost deduction, in which the
/// partial match was made): lost on one side, it is no finding of its own,
/// and it proves what was made in it when its own places do.
#[test]
fn wp391_a_lost_substitution_that_succeeded_carries_the_chain() {
    const MID: u8 = 0xb3;
    let units = || vec![attempt(OUTER, 1), attempt(NESTED, 2), unit(MID, 4)];
    let below = nested(NESTED, 2, &[MID]);
    let mut feeds = vec![feed(OUTER, 1, Ok(vec![CALLER])), below.clone(), nested(MID, 4, &[OUTER])];
    feeds.sort_by_key(|f| (f.key, f.digest));
    let c = run_nested((5, 5), units(), vec![], &feeds, &[]);
    assert!(c.findings.is_empty(), "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_accepted, 2);
    // No feed of the succeeded substitution, or one that proves nothing.
    for mid in [None, Some(feed(MID, 4, Err("place/not-selection")))] {
        let mut feeds: Vec<AttemptFeed> =
            [feed(OUTER, 1, Ok(vec![CALLER])), below.clone()].into_iter().chain(mid).collect();
        feeds.sort_by_key(|f| (f.key, f.digest));
        let c = run_nested((5, 5), units(), vec![], &feeds, &[]);
        assert_eq!(changed(&c), [d(NESTED)], "{:?}", c.findings);
    }
    // On both sides with other digests, it changed: no proof, whatever its
    // feeds say.
    let both = [nested(MID, 5, &[OUTER])];
    let c = run_nested((5, 5), units(), vec![unit(MID, 5)], &feeds, &both);
    assert!(changed(&c).contains(&d(NESTED)), "{:?}", c.findings);
}

/// An outer that is itself a differing attempt, on both sides with other
/// digests, each proven at its call: it is decided as an attempt (each
/// side by its own image's feed), not as a substitution lost on one side,
/// and the attempt made in it follows.
#[test]
fn wp391_an_outer_attempt_on_both_sides_is_decided_as_an_attempt() {
    let c = run_nested(
        (5, 5),
        vec![attempt(OUTER, 1), attempt(NESTED, 2)],
        vec![attempt(OUTER, 6)],
        &[feed(OUTER, 1, Ok(vec![CALLER])), nested(NESTED, 2, &[OUTER])],
        &[feed(OUTER, 6, Ok(vec![CALLER]))],
    );
    assert!(c.findings.is_empty(), "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_accepted, 2);
}

// WP-287: why each attempt the rule leaves is a finding
// (`spec/verify.md` §4 step 3 "Why an attempt is unproven"). Report only:
// `Comparison::unproven` names the first check of the rule that fails.

/// The reason `c` gives the key `k`, if any.
fn why(c: &Comparison, k: u8) -> Option<&'static str> {
    c.unproven.iter().find(|&&(key, _)| key == d(k)).map(|&(_, r)| r.reason)
}

fn reasons(c: &Comparison) -> Vec<(Digest, &'static str)> {
    c.unproven.iter().map(|&(k, r)| (k, r.reason)).collect()
}

/// Every key of `unproven` is a `derived_changed` finding, every reason is
/// one of `UNPROVEN_REASONS`, and the keys are strictly ascending.
fn reasons_well_formed(c: &Comparison) {
    let keys: Vec<Digest> = c.unproven.iter().map(|&(k, _)| k).collect();
    assert!(keys.windows(2).all(|w| w[0] < w[1]), "{:?}", c.unproven);
    for &(k, details) in &c.unproven {
        let r = details.reason;
        assert_eq!(details.holder.is_some(), matches!(r, HOLDER_DIFFERS | HOLDER_INDETERMINATE));
        assert_eq!(details.outer.is_some(), r == OUTER_UNPROVEN);
        assert!(changed(c).contains(&k), "{r}: {:?}", c.findings);
        assert!(UNPROVEN_REASONS.contains(&r), "{r}");
    }
}

/// One case of [`wp287_each_unproven_attempt_names_why`]: its name, the
/// pre- and post-image feeds, the holder byte, whether the comparison has
/// a step 2r context, and the reason expected.
type WhyCase = (&'static str, Vec<AttemptFeed>, Vec<AttemptFeed>, u8, bool, &'static str);

/// §4 step 3: a place that proves nothing gives the walk's own word; no
/// feed, no holder, no step 2r context and a holder that differs give the
/// comparison's. One unproven attempt, one reason.
#[test]
fn wp287_each_unproven_attempt_names_why() {
    let cases: [WhyCase; 9] = [
        ("unswept", vec![feed(ATTEMPT, 2, Err("place/unswept"))], vec![], 5, true, "place/unswept"),
        ("none", vec![feed(ATTEMPT, 2, Err("place/none"))], vec![], 5, true, "place/none"),
        (
            "incomplete",
            vec![feed(ATTEMPT, 2, Err("place/incomplete"))],
            vec![],
            5,
            true,
            "place/incomplete",
        ),
        ("no holder", vec![feed(ATTEMPT, 2, Ok(vec![]))], vec![], 5, true, ATTEMPT_NO_HOLDER),
        ("other image", vec![], vec![feed(ATTEMPT, 2, Ok(vec![CALLER]))], 5, true, ATTEMPT_NO_FEED),
        (
            "other digest",
            vec![feed(ATTEMPT, 3, Ok(vec![CALLER]))],
            vec![],
            5,
            true,
            ATTEMPT_NO_FEED,
        ),
        (
            "holder changed",
            vec![feed(ATTEMPT, 2, Ok(vec![CALLER]))],
            vec![],
            6,
            true,
            HOLDER_DIFFERS,
        ),
        (
            "second feed",
            vec![feed(ATTEMPT, 2, Ok(vec![CALLER])), feed(ATTEMPT, 2, Err("place/unswept"))],
            vec![],
            5,
            true,
            "place/unswept",
        ),
        (
            "no context",
            vec![feed(ATTEMPT, 2, Ok(vec![CALLER]))],
            vec![],
            5,
            false,
            ATTEMPT_NO_CONTEXT,
        ),
    ];
    for (label, pre, post, caller, relaxed, reason) in cases {
        let c = run(5, caller, &pre, &post, relaxed);
        assert!(attempt_finding(&c), "{label}: {:?}", c.findings);
        assert_eq!(reasons(&c), [(d(ATTEMPT), reason)], "{label}");
        reasons_well_formed(&c);
    }
    // An accepted attempt has no reason.
    let c = run(5, 5, &[feed(ATTEMPT, 2, Ok(vec![CALLER]))], &[], true);
    assert!(c.findings.is_empty() && c.unproven.is_empty(), "{:?}", c.unproven);
}

/// The context of a holder test: the caller's declared unit `caller` on
/// both sides, the attempt on the pre-image only, its feed naming the
/// caller, and the relaxed units `pre`, `post`.
fn run_holder(
    pre_caller: Unit,
    post_caller: Unit,
    pre: &[RelaxedUnit],
    post: &[RelaxedUnit],
) -> Comparison {
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![pre_caller]);
    let post_d = group(GroupClass::Declared, b"a.cpp", vec![post_caller]);
    let pre_v = group(GroupClass::Derived, b"a.cpp", vec![attempt(ATTEMPT, 2)]);
    let post_v = group(GroupClass::Derived, b"a.cpp", vec![]);
    let feeds = [feed(ATTEMPT, 2, Ok(vec![CALLER]))];
    let cx = RelaxedContext {
        pre,
        post,
        pre_alternates: &[],
        has_namespace_rule: true,
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &|claim| claim == 0,
        pre_attempts: &feeds,
        post_attempts: &[],
    };
    compare_groups_relaxed(&[&pre_d, &pre_v], &[&post_d, &post_v], &Exemptions::none(), Some(&cx))
        .expect("comparison")
}

/// §4 step 3: a holder is not the same because it is indeterminate, or
/// because it differs: two reasons, in that order. A holder step 2r
/// accepted with a changed string site is the same (WP-289): no reason.
#[test]
fn wp287_a_holder_names_why_it_is_not_the_same() {
    let indeterminate = Unit { key: d(CALLER), digest: d(5), flags: Unit::INDETERMINATE };
    let c = run_holder(indeterminate, indeterminate, &[], &[]);
    assert_eq!(why(&c, ATTEMPT), Some(HOLDER_INDETERMINATE), "{:?}", c.findings);
    assert_eq!(c.unproven[0].1.holder, Some(d(CALLER)));
    reasons_well_formed(&c);
    let c = run_holder(
        unit(CALLER, 5),
        unit(CALLER, 6),
        &[caller_relaxed(5, 7, vec![string_site(3)])],
        &[caller_relaxed(6, 7, vec![string_site(4)])],
    );
    assert_eq!(c.accepted.len(), 1);
    assert!(c.findings.is_empty() && c.unproven.is_empty(), "{:?}", c.unproven);
    let c = run_holder(unit(CALLER, 5), unit(CALLER, 6), &[], &[]);
    assert_eq!(why(&c, ATTEMPT), Some(HOLDER_DIFFERS), "{:?}", c.findings);
}

/// §4 step 3: an unmatched unit that is no attempt, on the side checked
/// second, is named after the first side proves.
#[test]
fn wp287_an_unmatched_unit_that_is_not_an_attempt_is_named() {
    let c = run_nested(
        (5, 5),
        vec![attempt(ATTEMPT, 2)],
        vec![unit(ATTEMPT, 3)],
        &[feed(ATTEMPT, 2, Ok(vec![CALLER]))],
        &[],
    );
    assert_eq!(reasons(&c), [(d(ATTEMPT), ATTEMPT_NOT_ATTEMPT)], "{:?}", c.findings);
    reasons_well_formed(&c);
}

/// WP-391: the key whose own places fail names them; each key whose own
/// evidence holds but whose chain does not prove is `outer/unproven`, a
/// cycle too.
#[test]
fn wp287_an_attempt_below_an_unproven_outer_is_named() {
    let mut feeds = vec![
        feed(OUTER, 1, Err("place/unswept")),
        nested(NESTED, 2, &[OUTER]),
        nested(INNER, 3, &[NESTED]),
    ];
    feeds.sort_by_key(|f| (f.key, f.digest));
    let c = run_nested((5, 5), lost_chain(), vec![], &feeds, &[]);
    assert_eq!(
        reasons(&c),
        [(d(OUTER), "place/unswept"), (d(NESTED), OUTER_UNPROVEN), (d(INNER), OUTER_UNPROVEN)],
    );
    assert_eq!(c.unproven[1].1.outer, Some(d(OUTER)));
    assert_eq!(c.unproven[2].1.outer, Some(d(NESTED)));
    assert_eq!(c.unproven.len() as u64, c.relaxed_stats.attempts_unproven);
    reasons_well_formed(&c);
    let cycle = [nested(NESTED, 2, &[INNER]), nested(INNER, 3, &[NESTED])];
    let c = run_nested((5, 5), vec![attempt(NESTED, 2), attempt(INNER, 3)], vec![], &cycle, &[]);
    assert_eq!(reasons(&c), [(d(NESTED), OUTER_UNPROVEN), (d(INNER), OUTER_UNPROVEN)]);
    // Without the context every attempt is named so, and none is counted.
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 5)]);
    let pre_v = group(GroupClass::Derived, b"a.cpp", lost_chain());
    let post_v = group(GroupClass::Derived, b"a.cpp", vec![]);
    let c =
        compare_groups_relaxed(&[&pre_d, &pre_v], &[&pre_d, &post_v], &Exemptions::none(), None)
            .expect("comparison");
    assert!(c.unproven.iter().all(|&(_, r)| r.reason == ATTEMPT_NO_CONTEXT), "{:?}", c.unproven);
    assert_eq!(c.unproven.len(), 3);
    assert_eq!(c.relaxed_stats.attempts_unproven, 0);
}

/// The closed list has no duplicate, and holds every word the walk gives
/// for places that prove nothing (WP-345, WP-391).
#[test]
fn wp287_the_reasons_are_a_closed_list() {
    let mut all = UNPROVEN_REASONS.to_vec();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), UNPROVEN_REASONS.len());
    for w in [
        "place/incomplete",
        "place/unswept",
        "place/none",
        "place/no-construct",
        "place/no-selection",
        "place/no-holder-unit",
        "place/no-outer-unit",
        "place/not-selection",
    ] {
        assert!(UNPROVEN_REASONS.contains(&w), "{w}");
    }
}

/// A comparison of the declared and derived units of `declared` and
/// `derived` (pre, post) under a step 2r context with these feeds.
fn run_units(
    declared: (Vec<Unit>, Vec<Unit>),
    derived: (Vec<Unit>, Vec<Unit>),
    pre_attempts: &[AttemptFeed],
    post_attempts: &[AttemptFeed],
) -> Comparison {
    let pre_d = group(GroupClass::Declared, b"a.cpp", declared.0);
    let post_d = group(GroupClass::Declared, b"a.cpp", declared.1);
    let pre_v = group(GroupClass::Derived, b"a.cpp", derived.0);
    let post_v = group(GroupClass::Derived, b"a.cpp", derived.1);
    let cx = RelaxedContext {
        pre: &[],
        post: &[],
        pre_alternates: &[],
        has_namespace_rule: true,
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &|_| false,
        pre_attempts,
        post_attempts,
    };
    compare_groups_relaxed(&[&pre_d, &pre_v], &[&post_d, &post_v], &Exemptions::none(), Some(&cx))
        .expect("comparison")
}

/// §4 step 3 "Why an attempt is unproven" (review round 1): both images
/// have an unmatched attempt unit of the key, each with a place that
/// proves nothing for another reason. The reason is the first that
/// applies over the key's unmatched digests, pre-image first:
/// `place/unswept`, not the post-image's `place/none`.
#[test]
fn wp287_the_pre_image_reason_comes_first() {
    let c = run_units(
        (vec![unit(CALLER, 5)], vec![unit(CALLER, 5)]),
        (vec![attempt(ATTEMPT, 2)], vec![attempt(ATTEMPT, 3)]),
        &[feed(ATTEMPT, 2, Err("place/unswept"))],
        &[feed(ATTEMPT, 3, Err("place/none"))],
    );
    assert_eq!(reasons(&c), [(d(ATTEMPT), "place/unswept")], "{:?}", c.findings);
    reasons_well_formed(&c);
}

/// §4 step 3 "Why an attempt is unproven" (review round 1): the feed
/// names two holders, the first differing (5 to 6), the second
/// indeterminate on both sides. The reason is the first holder's in the
/// feed's order, `holder/differs`, not `holder/indeterminate`.
#[test]
fn wp287_the_first_holder_that_is_not_the_same_names_the_reason() {
    const OTHER: u8 = 0x12;
    let ind = |k, g| Unit { key: d(k), digest: d(g), flags: Unit::INDETERMINATE };
    let c = run_units(
        (vec![unit(CALLER, 5), ind(OTHER, 7)], vec![unit(CALLER, 6), ind(OTHER, 7)]),
        (vec![attempt(ATTEMPT, 2)], vec![]),
        &[feed(ATTEMPT, 2, Ok(vec![CALLER, OTHER]))],
        &[],
    );
    assert_eq!(reasons(&c), [(d(ATTEMPT), HOLDER_DIFFERS)], "{:?}", c.findings);
    assert_eq!(c.unproven[0].1.holder, Some(d(CALLER)));
    reasons_well_formed(&c);
}

/// WP-285 C1's tree: a caller whose string literal changed (accepted by
/// G-str: claim 0 holds), a holder unit (9 in the pre-image, `holder` in
/// the post-image), and a failed attempt `ATTEMPT` held by it: in the
/// pre-image with digest 2, and in the post-image with digest `post` if
/// any. Compared with or without a namespace rule.
fn wp285_string_and_attempt(post: Option<u8>, holder: u8, has_namespace_rule: bool) -> Comparison {
    const HOLDER: u8 = 0x20;
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 5), unit(HOLDER, 9)]);
    let post_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 6), unit(HOLDER, holder)]);
    let pre_v = group(GroupClass::Derived, b"a.cpp", vec![attempt(ATTEMPT, 2)]);
    let post_v = group(
        GroupClass::Derived,
        b"a.cpp",
        post.map(|g| attempt(ATTEMPT, g)).into_iter().collect(),
    );
    let pre_feeds = [feed(ATTEMPT, 2, Ok(vec![HOLDER]))];
    let post_feeds: Vec<AttemptFeed> =
        post.map(|g| feed(ATTEMPT, g, Ok(vec![HOLDER]))).into_iter().collect();
    let pre = [caller_relaxed(5, 7, vec![string_site(3)])];
    let post = [caller_relaxed(6, 7, vec![string_site(4)])];
    let cx = RelaxedContext {
        pre: &pre,
        post: &post,
        pre_alternates: &[],
        has_namespace_rule,
        namespace_rule_used: has_namespace_rule,
        closed_world: None,
        claim_holds: &|claim| claim == 0,
        pre_attempts: &pre_feeds,
        post_attempts: &post_feeds,
    };
    compare_groups_relaxed(&[&pre_d, &pre_v], &[&post_d, &post_v], &Exemptions::none(), Some(&cx))
        .expect("comparison")
}

/// The string site is accepted by G-str (with or without a rule), and the
/// attempt is kept: its holder differs (WP-287's blame says so).
fn assert_attempt_kept(c: &Comparison) {
    assert_eq!(c.accepted.len(), 1, "{:?}", c.findings);
    assert_eq!(c.accepted[0].strings, 1);
    assert!(attempt_finding(c), "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_accepted, 0);
    assert_eq!(why(c, ATTEMPT), Some(HOLDER_DIFFERS), "{:?}", c.unproven);
}

/// WP-289 (was WP-285 C1, which kept every attempt without a namespace
/// rule): the attempt rule runs with or without one. A rename whose
/// observer has a changed string literal (accepted by G-str) and a
/// one-sided failed attempt whose holder is the same in both images: the
/// attempt is discharged through the holder whatever the rules. Its
/// refused twin: the holder differs (9 to 10), and the attempt stays a
/// `derived_changed` finding whatever the rules (`spec/verify.md` §4 step 3).
#[test]
fn wp289_without_a_namespace_rule_an_attempt_is_decided_by_its_holder() {
    for has_namespace_rule in [true, false] {
        let c = wp285_string_and_attempt(None, 9, has_namespace_rule);
        assert!(c.findings.is_empty(), "{has_namespace_rule}: {:?}", c.findings);
        assert_eq!(c.relaxed_stats.attempts_accepted, 1);
        assert_attempt_kept(&wp285_string_and_attempt(None, 10, has_namespace_rule));
    }
}

/// WP-289 (was WP-285 C1), the two-sided arm: the failed attempt is in
/// both images with differing digests (both units differ, the `(false,
/// false)` arm of the derived comparison). Its holder the same: discharged
/// with or without a namespace rule; its holder changed: a finding.
#[test]
fn wp289_without_a_namespace_rule_a_two_sided_attempt_is_decided_by_its_holder() {
    for has_namespace_rule in [true, false] {
        let c = wp285_string_and_attempt(Some(3), 9, has_namespace_rule);
        assert!(c.findings.is_empty(), "{has_namespace_rule}: {:?}", c.findings);
        assert_eq!(c.relaxed_stats.attempts_accepted, 1);
        assert_attempt_kept(&wp285_string_and_attempt(Some(3), 10, has_namespace_rule));
    }
}

/// WP-299: a failed attempt's unit that Kiln's account leaves
/// indeterminate (flag bits 0 and 3), as the walk gives it.
fn indeterminate_attempt(key: u8, dig: u8) -> Unit {
    Unit { key: d(key), digest: d(dig), flags: Unit::INDETERMINATE | Unit::SUBSTITUTION_ATTEMPT }
}

/// WP-299: the key's one finding, `derived_indeterminate`: the decision
/// never removes it.
fn assert_indeterminate_kept(c: &Comparison) {
    assert_eq!(c.findings.len(), 1, "{:?}", c.findings);
    assert_eq!(c.findings[0].kind, FindingKind::DerivedIndeterminate, "{:?}", c.findings);
    assert_eq!(c.findings[0].key, Some(d(ATTEMPT)));
}

/// WP-299, the right image: an indeterminate failed attempt in one image
/// only (each side in turn), whose place's holder is the same in both
/// images, is decided as a determinate one is and listed for step 5's R4.
/// It stays a `derived_indeterminate` finding and is no accepted attempt:
/// the strict count does not move.
#[test]
fn wp299_a_one_sided_indeterminate_attempt_whose_places_prove_is_listed() {
    let feeds = [feed(ATTEMPT, 2, Ok(vec![CALLER]))];
    let declared = (vec![unit(CALLER, 5)], vec![unit(CALLER, 5)]);
    for pre_side in [true, false] {
        let lost = vec![indeterminate_attempt(ATTEMPT, 2)];
        let c = if pre_side {
            run_units(declared.clone(), (lost, vec![]), &feeds, &[])
        } else {
            run_units(declared.clone(), (vec![], lost), &[], &feeds)
        };
        assert_indeterminate_kept(&c);
        assert_eq!(c.indeterminate_attempts, [d(ATTEMPT)], "pre side {pre_side}");
        assert_eq!(c.relaxed_stats.attempts_accepted, 0, "pre side {pre_side}");
        assert_eq!(c.relaxed_stats.attempts_unproven, 0, "pre side {pre_side}");
        assert!(c.unproven.is_empty(), "{:?}", c.unproven);
        let v = slip_verify::compare::verdict(c, d(0), d(0), 64);
        assert_eq!(v.kind, slip_model::verdict::VerdictKind::Mismatch);
    }
}

/// WP-299, the wrong image: the holder's callee changed, so the holder
/// differs (5 to 6), and a feed whose places prove nothing: neither is
/// listed.
#[test]
fn wp299_an_indeterminate_attempt_whose_holder_differs_is_not_listed() {
    let lost = || (vec![indeterminate_attempt(ATTEMPT, 2)], vec![]);
    let c = run_units(
        (vec![unit(CALLER, 5)], vec![unit(CALLER, 6)]),
        lost(),
        &[feed(ATTEMPT, 2, Ok(vec![CALLER]))],
        &[],
    );
    assert!(c.indeterminate_attempts.is_empty(), "{:?}", c.indeterminate_attempts);
    assert!(c.findings.iter().any(|f| f.kind == FindingKind::DerivedIndeterminate));
    let c = run_units(
        (vec![unit(CALLER, 5)], vec![unit(CALLER, 5)]),
        lost(),
        &[feed(ATTEMPT, 2, Err("place/none"))],
        &[],
    );
    assert_indeterminate_kept(&c);
    assert!(c.indeterminate_attempts.is_empty(), "{:?}", c.indeterminate_attempts);
}

/// WP-299: a one-sided indeterminate unit that is no failed attempt (no
/// flag bit 3), alone or beside one that is, is not listed, even with a
/// feed whose holder is the same (the walk gives none for it).
#[test]
fn wp299_a_one_sided_indeterminate_unit_that_is_no_attempt_is_not_listed() {
    let plain = Unit { key: d(ATTEMPT), digest: d(3), flags: Unit::INDETERMINATE };
    let feeds = [feed(ATTEMPT, 2, Ok(vec![CALLER])), feed(ATTEMPT, 3, Ok(vec![CALLER]))];
    for units in [vec![plain], vec![indeterminate_attempt(ATTEMPT, 2), plain]] {
        let c =
            run_units((vec![unit(CALLER, 5)], vec![unit(CALLER, 5)]), (units, vec![]), &feeds, &[]);
        assert_indeterminate_kept(&c);
        assert!(c.indeterminate_attempts.is_empty(), "{:?}", c.indeterminate_attempts);
    }
}

/// WP-299: an indeterminate failed attempt in both images, with differing
/// digests, is not on one side only: not listed, though each image's feed
/// proves.
#[test]
fn wp299_an_indeterminate_attempt_in_both_images_is_not_listed() {
    let c = run_units(
        (vec![unit(CALLER, 5)], vec![unit(CALLER, 5)]),
        (vec![indeterminate_attempt(ATTEMPT, 2)], vec![indeterminate_attempt(ATTEMPT, 3)]),
        &[feed(ATTEMPT, 2, Ok(vec![CALLER]))],
        &[feed(ATTEMPT, 3, Ok(vec![CALLER]))],
    );
    assert_indeterminate_kept(&c);
    assert!(c.indeterminate_attempts.is_empty(), "{:?}", c.indeterminate_attempts);
}

/// WP-299: with no step 2r context no attempt is decided, so none is
/// listed.
#[test]
fn wp299_without_the_relaxed_context_nothing_is_listed() {
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 5)]);
    let pre_v = group(GroupClass::Derived, b"a.cpp", vec![indeterminate_attempt(ATTEMPT, 2)]);
    let post_v = group(GroupClass::Derived, b"a.cpp", vec![]);
    let c =
        compare_groups_relaxed(&[&pre_d, &pre_v], &[&pre_d, &post_v], &Exemptions::none(), None)
            .expect("comparison");
    assert_indeterminate_kept(&c);
    assert!(c.indeterminate_attempts.is_empty(), "{:?}", c.indeterminate_attempts);
}

/// WP-299: step 2r can have a context even without a namespace rule.
/// The equal holder and complete feed alone must not qualify the key for R4.
#[test]
fn wp299_no_namespace_rule_not_listed() {
    let declared = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 5)]);
    let pre = group(GroupClass::Derived, b"a.cpp", vec![indeterminate_attempt(ATTEMPT, 2)]);
    let post = group(GroupClass::Derived, b"a.cpp", vec![]);
    let cx = RelaxedContext {
        pre: &[],
        post: &[],
        pre_alternates: &[],
        has_namespace_rule: false,
        namespace_rule_used: false,
        closed_world: None,
        claim_holds: &|_| false,
        pre_attempts: &[feed(ATTEMPT, 2, Ok(vec![CALLER]))],
        post_attempts: &[],
    };
    let c = compare_groups_relaxed(
        &[&declared, &pre],
        &[&declared, &post],
        &Exemptions::none(),
        Some(&cx),
    )
    .expect("comparison");
    assert_indeterminate_kept(&c);
    assert!(c.indeterminate_attempts.is_empty(), "{:?}", c.indeterminate_attempts);
}

/// WP-908 (`spec/landed/migrate/WP-908.md` §1): the mirror of
/// `an_unmatched_unit_that_is_not_an_attempt_is_a_finding`. The success is in the
/// first image and the failed attempt in the second.
#[test]
fn wp908_a_success_in_the_first_image_alone_is_found() {
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 5)]);
    let pre_v = group(GroupClass::Derived, b"a.cpp", vec![unit(ATTEMPT, 3)]);
    let post_v = group(GroupClass::Derived, b"a.cpp", vec![attempt(ATTEMPT, 2)]);
    let c =
        compare_groups_relaxed(&[&pre_d, &pre_v], &[&pre_d, &post_v], &Exemptions::none(), None)
            .unwrap();
    assert!(derived_finding(&c), "{:?}", c.findings);
    assert_eq!(c.found_differs, [d(ATTEMPT)]);
}
