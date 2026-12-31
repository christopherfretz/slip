//! Tests for step 2r (`spec/verify.md` §4 step 2r) and the fold's checks for
//! section 58 (`relaxed`, `spec/verify.md` §9.3; `m4-trusted-base-gaps.md`
//! §1.2, §1.3, §5.1; work package WP-187).

mod common;

use slip_model::agreement::{Binding, RuleUse, Use};
use slip_model::declared::Declared;
use slip_model::digests::{
    Alternate, Digests, Group, GroupClass, SCHEME, Unit, group_digest, tu_digest,
};
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::names::Names;
use slip_model::relaxed::{
    Accepted, CHANGED_EXPOSED, CHANGED_MAIN_FILE, CHANGED_OWNED, CHANGED_STRING, CallForm,
    CallPicks, ChangedSite, Gap, RelaxedSite, RelaxedUnit, SCOPED_ENCLOSING, SCOPED_EXISTING,
    SCOPED_NON_MOVING, SCOPED_RULE, SCOPED_STAYER, SCOPED_UNRELATED, SetElem, SiteKind,
    frame_digest, pattern_digest, payload_digest, relaxed_digest, set_payload_digest, text_digest,
};
use slip_model::verdict::{FindingKind, Verdict, VerdictKind};
use slip_model::{Counter, Digest, Outcome, Phase, Shard, Status};
use slip_verify::compare::{
    AssertionPair, CompareError, Comparison, Exemptions, REASON_MAX, RelaxedContext, RelaxedStats,
    compare_groups_full, compare_groups_relaxed, verdict,
};
use slip_verify::run::{Header, MapShard, Report, RunVerdict, State};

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

fn u(key: u8, dig: u8) -> Unit {
    Unit { key: d(key), digest: d(dig), flags: 0 }
}

fn set_site(keep: bool, rows: u64, hider: bool, elems: Vec<SetElem>) -> RelaxedSite {
    RelaxedSite {
        kind: SiteKind::Set,
        payload: set_payload_digest(&elems),
        keep,
        rows,
        hider,
        clear: !hider,
        // The hider's declarations (WP-189 FR6): one that no set holds.
        hider_refs: if hider { vec![b"hider-decl".to_vec()] } else { Vec::new() },
        elems,
        main: false,
        marks: Vec::new(),
        spaces: Vec::new(),
        text: None,
        gap: None,
        call: None,
    }
}

fn string_site(payload_bytes: &[u8], marks: Vec<u64>) -> RelaxedSite {
    RelaxedSite {
        kind: SiteKind::String,
        payload: payload_digest(payload_bytes),
        keep: false,
        rows: 0,
        hider: false,
        clear: false,
        hider_refs: Vec::new(),
        elems: Vec::new(),
        main: false,
        marks,
        spaces: Vec::new(),
        text: Some(text_digest(payload_bytes)),
        gap: None,
        call: None,
    }
}

fn relaxed_unit(
    class: GroupClass,
    key: u8,
    dig: u8,
    sp: &[u8],
    sites: Vec<RelaxedSite>,
) -> RelaxedUnit {
    RelaxedUnit {
        class,
        entity: None,
        key: d(key),
        digest: d(dig),
        relaxed: relaxed_digest(sp, b"", b"sel"),
        open: relaxed_digest(sp, b"", b"open"),
        frame: frame_digest(sp, b""),
        sites,
        name: format!("unit_{key}"),
    }
}

/// Step 2r accepts a declared pair and a derived pair when each side has
/// multiplicity 1, `relaxed` matches, and every site passes.
#[test]
fn step_2r_accepts_set_and_string_pairs_and_verdict_ignores_accepted() {
    let pre_d = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post_d = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let pre_v = group(GroupClass::Derived, b"/a.h", vec![u(2, 0x20)]);
    let post_v = group(GroupClass::Derived, b"/a.h", vec![u(2, 0x21)]);

    let e_pre = SetElem { ref_bytes: b"old".to_vec(), key: Some(d(0x50)), scoped: 2 };
    let e_post =
        SetElem { ref_bytes: b"new".to_vec(), key: Some(d(0x51)), scoped: SCOPED_EXISTING };
    // The post-image keeps `e_pre` and gains the mover `e_post`: a lost
    // class-2 element passes only in the main file (WP-189 FR3).

    let ru_pre = vec![
        relaxed_unit(
            GroupClass::Declared,
            1,
            0x10,
            b"sp-set",
            vec![set_site(false, 3, false, vec![e_pre.clone()])],
        ),
        relaxed_unit(
            GroupClass::Derived,
            2,
            0x20,
            b"sp-str",
            vec![string_site(b"pre-str", vec![7])],
        ),
    ];
    let ru_post = vec![
        relaxed_unit(
            GroupClass::Declared,
            1,
            0x11,
            b"sp-set",
            vec![set_site(false, 4, false, vec![e_pre, e_post])],
        ),
        relaxed_unit(
            GroupClass::Derived,
            2,
            0x21,
            b"sp-str",
            vec![string_site(b"post-str", vec![7])],
        ),
    ];

    let holds = |c: u64| c == 7;
    let cx = RelaxedContext {
        pre: &ru_pre,
        post: &ru_post,
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &[],
        post_attempts: &[],
    };
    let cmp = compare_groups_relaxed(
        &[&pre_d, &pre_v],
        &[&post_d, &post_v],
        &Exemptions::none(),
        Some(&cx),
    )
    .expect("compare");

    assert!(cmp.findings.is_empty(), "accepted pairs produce no findings: {:?}", cmp.findings);
    assert_eq!(cmp.accepted.len(), 2);
    assert_eq!(
        cmp.relaxed_stats,
        RelaxedStats {
            accepted: 2,
            patterns: 1,
            strings: 1,
            deferred_strings: 0,
            unwitnessed_strings: 0,
            refused: 0,
            attempts_accepted: 0,
            attempts_unproven: 0,
            ..RelaxedStats::default()
        }
    );
    assert_eq!(cmp.accepted[0].class, GroupClass::Declared);
    assert_eq!(cmp.accepted[0].key, d(1));
    assert_eq!(
        cmp.accepted[0].changed,
        vec![ChangedSite { index: 0, rows: 4, flags: CHANGED_EXPOSED }]
    );
    assert_eq!(cmp.accepted[0].strings, 0);
    assert_eq!(cmp.accepted[0].name, "unit_1");
    assert_eq!(cmp.accepted[1].class, GroupClass::Derived);
    assert_eq!(cmp.accepted[1].key, d(2));
    assert!(cmp.accepted[1].changed.is_empty());
    assert_eq!(cmp.accepted[1].strings, 1);
    assert_eq!(cmp.accepted[1].name, "unit_2");

    // `verdict` ignores `accepted`, producing `Verified`.
    let v = verdict(cmp, d(0xaa), d(0xbb), 10);
    assert_eq!(v.kind, VerdictKind::Verified);
    assert_eq!(v.total, 0);
}

/// Kills mutation: "Multiplicity two accepted in step 2r."
#[test]
fn step_2r_rejects_multiplicity_two() {
    let e_pre = SetElem { ref_bytes: b"old".to_vec(), key: Some(d(0x50)), scoped: 2 };
    let e_post =
        SetElem { ref_bytes: b"new".to_vec(), key: Some(d(0x51)), scoped: SCOPED_EXISTING };
    // The post-image keeps `e_pre` and gains the mover `e_post`: a lost
    // class-2 element passes only in the main file (WP-189 FR3).
    let ru_pre = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone()])],
    )];
    let ru_post = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone(), e_post.clone()])],
    )];
    let holds = |_: u64| true;
    let cx = RelaxedContext {
        pre: &ru_pre,
        post: &ru_post,
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &[],
        post_attempts: &[],
    };

    // Control: multiplicity 1 on both sides is accepted.
    let pre1 = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post1 = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let ok = compare_groups_relaxed(&[&pre1], &[&post1], &Exemptions::none(), Some(&cx))
        .expect("compare");
    assert_eq!(ok.accepted.len(), 1, "control: multiplicity 1 accepted: {:?}", ok.findings);

    // Case A: key 1 has 2 units on pre ([0x10, 0x99]) and 2 units on post ([0x11, 0x99]),
    // so R(1) = [0x10] (len 1) and A(1) = [0x11] (len 1), YET multiplicity is 2!
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10), u(1, 0x99)]);
    let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11), u(1, 0x99)]);
    let cmp =
        compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).expect("compare");
    assert!(cmp.accepted.is_empty(), "multiplicity 2 MUST NOT be accepted");
    assert_eq!(cmp.findings.len(), 1);
    assert_eq!(cmp.findings[0].kind, FindingKind::Changed);

    // Case B: key 1 has 2 differing units on pre ([0x10, 0x12]) and 1 on post ([0x11]).
    let pre2 = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10), u(1, 0x12)]);
    let post2 = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let cmp2 = compare_groups_relaxed(&[&pre2], &[&post2], &Exemptions::none(), Some(&cx))
        .expect("compare");
    assert!(cmp2.accepted.is_empty(), "multiplicity 2 on pre MUST NOT be accepted");
    assert_eq!(cmp2.findings.len(), 1);

    // Case C: same in V (derived).
    let pre_v = group(GroupClass::Derived, b"/a.h", vec![u(1, 0x10), u(1, 0x99)]);
    let post_v = group(GroupClass::Derived, b"/a.h", vec![u(1, 0x11), u(1, 0x99)]);
    let ru_pre_v = vec![relaxed_unit(
        GroupClass::Derived,
        1,
        0x10,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone()])],
    )];
    let ru_post_v = vec![relaxed_unit(
        GroupClass::Derived,
        1,
        0x11,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone(), e_post])],
    )];
    let cx_v = RelaxedContext { pre: &ru_pre_v, post: &ru_post_v, ..cx };
    let cmp_v = compare_groups_relaxed(&[&pre_v], &[&post_v], &Exemptions::none(), Some(&cx_v))
        .expect("compare");
    assert!(cmp_v.accepted.is_empty(), "derived multiplicity 2 MUST NOT be accepted");
    assert_eq!(cmp_v.findings.len(), 1);
    assert_eq!(cmp_v.findings[0].kind, FindingKind::DerivedChanged);
}

/// Step 2r refuses `keep`, unused namespace rule, `created`, `scoped == 0`,
/// `scoped == 1` without lacking-side `hider`, and returns `CompareError` if
/// no site payload differs while strict digests differ.
#[test]
fn step_2r_no_site_diff_and_keep_refusal() {
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let holds = |_: u64| true;

    // 1) Equal payloads on every site while strict digests differ -> CompareError!
    let ru_pre = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(false, 1, false, vec![])],
    )];
    let ru_post = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(false, 1, false, vec![])],
    )];
    let cx = RelaxedContext {
        pre: &ru_pre,
        post: &ru_post,
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &[],
        post_attempts: &[],
    };
    let err = compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx))
        .expect_err("no site payload diff must be CompareError");
    assert!(matches!(err, CompareError::RelaxedNoSiteDiff { .. }), "{err:?}");

    // 2) `keep` site with differing payload -> refused.
    let e_a = SetElem { ref_bytes: b"a".to_vec(), key: Some(d(0x51)), scoped: 2 };
    let e_b = SetElem { ref_bytes: b"b".to_vec(), key: Some(d(0x52)), scoped: SCOPED_EXISTING };
    let ru_pre_k = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(true, 1, false, vec![e_a.clone()])],
    )];
    let ru_post_k = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(true, 1, false, vec![e_a, e_b])],
    )];
    let cmp_k = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &Exemptions::none(),
        Some(&RelaxedContext { pre: &ru_pre_k, post: &ru_post_k, ..cx }),
    )
    .unwrap();
    assert!(cmp_k.accepted.is_empty());
    // Control: the same pair without `keep` is accepted.
    let unkeep = |units: &[RelaxedUnit]| -> Vec<RelaxedUnit> {
        let mut v = units.to_vec();
        for s in &mut v[0].sites {
            s.keep = false;
        }
        v
    };
    let (pre_nk, post_nk) = (unkeep(&ru_pre_k), unkeep(&ru_post_k));
    let ok = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &Exemptions::none(),
        Some(&RelaxedContext { pre: &pre_nk, post: &post_nk, ..cx }),
    )
    .unwrap();
    assert_eq!(ok.accepted.len(), 1, "control: without keep accepted: {:?}", ok.findings);
    assert_eq!(cmp_k.relaxed_stats.refused, 1);
}

/// WP-189 FR6 (re-check e WE1, N-E1): a differing `scoped` 1 element passes
/// only when none of the lacking image's hider's declarations (`hider_refs`)
/// is in the set of the image that has the element, lost or gained. A hider
/// with no declarations recorded never passes (fail closed). Control: the
/// hider's declaration only in the lacking image (gained there as `scoped`
/// 5, the §8 limit) passes.
#[test]
fn step_2r_fr6_hider_in_the_having_set_refuses() {
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let holds = |_: u64| true;
    let g1 = SetElem { ref_bytes: b"g".to_vec(), key: Some(d(0x60)), scoped: 1 };
    let h = SetElem { ref_bytes: b"h".to_vec(), key: Some(d(0x61)), scoped: SCOPED_EXISTING };
    let hider = |elems: Vec<SetElem>, refs: Vec<Vec<u8>>| {
        let mut s = set_site(false, 1, true, elems);
        s.hider_refs = refs;
        s
    };
    let unit = |dig: u8, site: RelaxedSite| {
        vec![relaxed_unit(GroupClass::Declared, 1, dig, b"sp", vec![site])]
    };
    let run = |pre_u: &[RelaxedUnit], post_u: &[RelaxedUnit]| {
        let cx = RelaxedContext {
            pre: pre_u,
            post: post_u,
            has_namespace_rule: true,
            pre_alternates: &[],
            namespace_rule_used: true,
            closed_world: None,
            claim_holds: &holds,
            pre_attempts: &[],
            post_attempts: &[],
        };
        compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).unwrap()
    };
    // Lost: the pre-image has `g` and the post-image's hider `h` (N-E1).
    let having = unit(0x10, set_site(false, 1, false, vec![g1.clone(), h.clone()]));
    let lacking = unit(0x11, hider(vec![h.clone()], vec![b"h".to_vec()]));
    assert!(run(&having, &lacking).accepted.is_empty(), "lost: the hider in the having set");
    // Gained: the post-image has `g` and the pre-image's hider `h` (WE1).
    let lacking = unit(0x10, hider(vec![h.clone()], vec![b"h".to_vec()]));
    let having = unit(0x11, set_site(false, 1, false, vec![g1.clone(), h.clone()]));
    assert!(run(&lacking, &having).accepted.is_empty(), "gained: the hider in the having set");
    // Any one of the hider's declarations in the having set refuses.
    let lacking = unit(0x10, hider(vec![h.clone()], vec![b"a".to_vec(), b"h".to_vec()]));
    assert!(run(&lacking, &having).accepted.is_empty(), "gained: one of two declarations");
    // A hider without declarations never passes.
    let having = unit(0x10, set_site(false, 1, false, vec![g1.clone()]));
    let lacking = unit(0x11, hider(vec![], vec![]));
    assert!(run(&having, &lacking).accepted.is_empty(), "a hider with no declarations");
    // Control: the hider only in the lacking image, gained there as `scoped` 5.
    let having = unit(0x10, set_site(false, 1, false, vec![g1]));
    let lacking = unit(0x11, hider(vec![h], vec![b"h".to_vec()]));
    let ok = run(&having, &lacking);
    assert_eq!(ok.accepted.len(), 1, "control: the hider gone from the having image");
}

#[test]
#[allow(clippy::too_many_lines, reason = "one loop per scoped class, lost and gained")]
fn step_2r_hider_and_created_refusal() {
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let holds = |_: u64| true;

    // 3) `scoped == 1` requires `hider == true` on the LACKING side, not the having side.
    let elem = SetElem { ref_bytes: b"g".to_vec(), key: Some(d(0x60)), scoped: 1 };
    let ru_pre_h = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(false, 1, true, vec![elem.clone()])], // hider on HAVING side
    )];
    let ru_post_h = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(false, 1, false, vec![])], // NO hider on LACKING side
    )];
    let cx = RelaxedContext {
        pre: &ru_pre_h,
        post: &ru_post_h,
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &[],
        post_attempts: &[],
    };
    let cmp_h = compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).unwrap();
    assert!(cmp_h.accepted.is_empty(), "hider on having side must not pass");
    assert_eq!(cmp_h.relaxed_stats.refused, 1);

    // Flip hider to lacking side (post), the having side clear -> passes!
    let ru_post_h2 = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(false, 1, true, vec![])],
    )];
    let ru_pre_c = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(false, 1, false, vec![elem.clone()])],
    )];
    let cmp_h2 = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &Exemptions::none(),
        Some(&RelaxedContext { pre: &ru_pre_c, post: &ru_post_h2, ..cx }),
    )
    .unwrap();
    assert_eq!(cmp_h2.accepted.len(), 1);

    // WP-189 FR5 (WA-fr5-u): the hider decides only when the image that has
    // the element is `clear`. A having side with a hider too, or with a
    // using on its chain (`hider` and `clear` both false), refuses, lost or
    // gained: the hider did not make the difference.
    for (label, hider, clear) in [("having hider", true, false), ("having using", false, false)] {
        let mut having = set_site(false, 1, hider, vec![elem.clone()]);
        having.clear = clear;
        let ru_has = vec![relaxed_unit(GroupClass::Declared, 1, 0x10, b"sp", vec![having.clone()])];
        let lost = compare_groups_relaxed(
            &[&pre],
            &[&post],
            &Exemptions::none(),
            Some(&RelaxedContext { pre: &ru_has, post: &ru_post_h2, ..cx }),
        )
        .unwrap();
        assert!(lost.accepted.is_empty(), "{label}: a lost scoped 1 is refused");
        let ru_has_post = vec![relaxed_unit(GroupClass::Declared, 1, 0x11, b"sp", vec![having])];
        let ru_lacks_pre = vec![relaxed_unit(
            GroupClass::Declared,
            1,
            0x10,
            b"sp",
            vec![set_site(false, 1, true, vec![])],
        )];
        let gained = compare_groups_relaxed(
            &[&pre],
            &[&post],
            &Exemptions::none(),
            Some(&RelaxedContext { pre: &ru_lacks_pre, post: &ru_has_post, ..cx }),
        )
        .unwrap();
        assert!(gained.accepted.is_empty(), "{label}: a gained scoped 1 is refused");
    }
    let ru_has_post = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(false, 1, false, vec![elem.clone()])],
    )];
    let ru_lacks_pre = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(false, 1, true, vec![])],
    )];
    let gained_ok = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &Exemptions::none(),
        Some(&RelaxedContext { pre: &ru_lacks_pre, post: &ru_has_post, ..cx }),
    )
    .unwrap();
    assert_eq!(gained_ok.accepted.len(), 1, "control: a gained scoped 1, pre hider, post clear");

    // 3b) WP-189 FR2 MF1/MF2: `scoped` 3 (a non-moving source member) and 4 (a
    // destination member at a stayer) never pass, even with `hider` true on the
    // lacking side, lost or gained.
    for scoped in [SCOPED_NON_MOVING, SCOPED_STAYER] {
        let elem = SetElem { ref_bytes: b"g".to_vec(), key: Some(d(0x60)), scoped };
        let having = vec![relaxed_unit(
            GroupClass::Declared,
            1,
            0x10,
            b"sp",
            vec![set_site(false, 1, true, vec![elem.clone()])],
        )];
        let lacking = vec![relaxed_unit(
            GroupClass::Declared,
            1,
            0x11,
            b"sp",
            vec![set_site(false, 1, true, vec![])],
        )];
        let lost = compare_groups_relaxed(
            &[&pre],
            &[&post],
            &Exemptions::none(),
            Some(&RelaxedContext { pre: &having, post: &lacking, ..cx }),
        )
        .unwrap();
        assert!(lost.accepted.is_empty(), "lost scoped {scoped} with a hider must be refused");
        assert_eq!(lost.relaxed_stats.refused, 1);
        let having_post = vec![relaxed_unit(
            GroupClass::Declared,
            1,
            0x11,
            b"sp",
            vec![set_site(false, 1, true, vec![elem])],
        )];
        let lacking_pre = vec![relaxed_unit(
            GroupClass::Declared,
            1,
            0x10,
            b"sp",
            vec![set_site(false, 1, true, vec![])],
        )];
        let gained = compare_groups_relaxed(
            &[&pre],
            &[&post],
            &Exemptions::none(),
            Some(&RelaxedContext { pre: &lacking_pre, post: &having_post, ..cx }),
        )
        .unwrap();
        assert!(gained.accepted.is_empty(), "gained scoped {scoped} with a hider must be refused");
        assert_eq!(gained.relaxed_stats.refused, 1);
    }

    // 4) Differing element in `created` -> refused even with `scoped == 5` (a
    // gained existing destination member, which passes otherwise).
    let created_elem =
        SetElem { ref_bytes: b"c".to_vec(), key: Some(d(0x77)), scoped: SCOPED_EXISTING };
    let ru_pre_c = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(false, 1, false, vec![])],
    )];
    let ru_post_c = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(false, 1, false, vec![created_elem])],
    )];
    let ex_created = Exemptions::new(vec![], vec![d(0x77)], vec![]).unwrap();
    let cmp_c = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &ex_created,
        Some(&RelaxedContext { pre: &ru_pre_c, post: &ru_post_c, ..cx }),
    )
    .unwrap();
    assert!(cmp_c.accepted.is_empty(), "created element must be refused");
    assert_eq!(cmp_c.relaxed_stats.refused, 1);
}

// ---------------------------------------------------------------------------
// WP-187 Fix Round 1: MF1, MF2, SF1, SF7 (M6, M7, M8, M14), N4

/// **MF1** (`spec/verify.md` §4 step 2r): step 2r refuses when either image
/// has an alternate for key `k` (whether `written_key == k` or `alt_key == k`).
#[test]
fn zz_step_2r_with_alternate_for_key() {
    let k = 0x22;
    let pre = group(GroupClass::Tu, b"", vec![u(k, 0x10)]);
    let post = group(GroupClass::Tu, b"", vec![u(k, 0x11)]);
    let e_pre = SetElem { ref_bytes: b"old".to_vec(), key: Some(d(0x50)), scoped: 2 };
    let e_post =
        SetElem { ref_bytes: b"new".to_vec(), key: Some(d(0x51)), scoped: SCOPED_EXISTING };
    // The post-image keeps `e_pre` and gains the mover `e_post`: a lost
    // class-2 element passes only in the main file (WP-189 FR3).
    let ru_pre = vec![relaxed_unit(
        GroupClass::Tu,
        k,
        0x10,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone()])],
    )];
    let ru_post = vec![relaxed_unit(
        GroupClass::Tu,
        k,
        0x11,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre, e_post])],
    )];
    let holds = |_: u64| true;
    let cx = RelaxedContext {
        pre: &ru_pre,
        post: &ru_post,
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &[],
        post_attempts: &[],
    };

    // Baseline without alternates: accepted!
    let ok = compare_groups_full(&[&pre], &[&post], &[], &Exemptions::none(), Some(&cx)).unwrap();
    assert_eq!(ok.accepted.len(), 1);
    assert!(ok.findings.is_empty());

    // Exact coordinator repro: alternate `(k, 0x11) -> (k, 0x99)` whose digest is not in Pg.
    let alt_written = Alternate {
        class: GroupClass::Tu,
        file: Vec::new(),
        written_key: d(k),
        written_digest: d(0x11),
        alt_key: d(k),
        alt_digest: d(0x99),
    };
    let cmp1 =
        compare_groups_full(&[&pre], &[&post], &[alt_written], &Exemptions::none(), Some(&cx))
            .unwrap();
    assert!(cmp1.accepted.is_empty(), "alternate with written_key == k must refuse step 2r");
    assert_eq!(cmp1.findings.len(), 1);
    assert_eq!(cmp1.findings[0].kind, FindingKind::Changed);

    // Also when only `alt_key == k` (`written_key != k`):
    let alt_target = Alternate {
        class: GroupClass::Tu,
        file: Vec::new(),
        written_key: d(0x77),
        written_digest: d(0x88),
        alt_key: d(k),
        alt_digest: d(0x99),
    };
    let cmp2 =
        compare_groups_full(&[&pre], &[&post], &[alt_target], &Exemptions::none(), Some(&cx))
            .unwrap();
    assert!(cmp2.accepted.is_empty(), "alternate with alt_key == k must refuse step 2r");
    assert_eq!(cmp2.findings.len(), 1);
    assert_eq!(cmp2.findings[0].kind, FindingKind::Changed);
}

/// **WP-187 Merge V case** (kills mutant B2: passing `&[]` for `alt_keys` at
/// step 2r's `V` call site in `compare_derived`): a derived unit whose key is
/// named by an alternate (`written_key == k` or `alt_key == k`) MUST be
/// refused by step 2r.
#[test]
fn step_2r_derived_key_named_by_alternate_refused() {
    let k = 0x33;
    let pre = group(GroupClass::Derived, b"/a.h", vec![u(k, 0x10)]);
    let post = group(GroupClass::Derived, b"/a.h", vec![u(k, 0x11)]);
    let e_pre = SetElem { ref_bytes: b"old".to_vec(), key: Some(d(0x50)), scoped: 2 };
    let e_post =
        SetElem { ref_bytes: b"new".to_vec(), key: Some(d(0x51)), scoped: SCOPED_EXISTING };
    // The post-image keeps `e_pre` and gains the mover `e_post`: a lost
    // class-2 element passes only in the main file (WP-189 FR3).
    let ru_pre = vec![relaxed_unit(
        GroupClass::Derived,
        k,
        0x10,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone()])],
    )];
    let ru_post = vec![relaxed_unit(
        GroupClass::Derived,
        k,
        0x11,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre, e_post])],
    )];
    let holds = |_: u64| true;
    let cx = RelaxedContext {
        pre: &ru_pre,
        post: &ru_post,
        pre_alternates: &[],
        has_namespace_rule: true,
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &[],
        post_attempts: &[],
    };

    // Baseline without alternates: accepted in V.
    let ok = compare_groups_full(&[&pre], &[&post], &[], &Exemptions::none(), Some(&cx)).unwrap();
    assert_eq!(ok.accepted.len(), 1);
    assert!(ok.findings.is_empty());

    // Alternate naming `written_key == k`: refused in V (kills B2).
    let alt_written = Alternate {
        class: GroupClass::Tu,
        file: Vec::new(),
        written_key: d(k),
        written_digest: d(0x11),
        alt_key: d(0x77),
        alt_digest: d(0x88),
    };
    let cmp1 =
        compare_groups_full(&[&pre], &[&post], &[alt_written], &Exemptions::none(), Some(&cx))
            .unwrap();
    assert!(cmp1.accepted.is_empty(), "alternate with written_key == k must refuse in V");
    assert_eq!(cmp1.findings.len(), 1);
    assert_eq!(cmp1.findings[0].kind, FindingKind::DerivedChanged);

    // Alternate naming `alt_key == k`: refused in V (kills B2).
    let alt_target = Alternate {
        class: GroupClass::Tu,
        file: Vec::new(),
        written_key: d(0x77),
        written_digest: d(0x88),
        alt_key: d(k),
        alt_digest: d(0x99),
    };
    let cmp2 =
        compare_groups_full(&[&pre], &[&post], &[alt_target], &Exemptions::none(), Some(&cx))
            .unwrap();
    assert!(cmp2.accepted.is_empty(), "alternate with alt_key == k must refuse in V");
    assert_eq!(cmp2.findings.len(), 1);
    assert_eq!(cmp2.findings[0].kind, FindingKind::DerivedChanged);
}

/// **WP-187 Merge N-b**: "neither image has an alternate for k" checks
/// `pre_alternates` as well as post alternates, in both `D` and `V`.
#[test]
fn step_2r_pre_image_alternate_refused() {
    let k = 0x44;
    let e_pre = SetElem { ref_bytes: b"old".to_vec(), key: Some(d(0x50)), scoped: 2 };
    let e_post =
        SetElem { ref_bytes: b"new".to_vec(), key: Some(d(0x51)), scoped: SCOPED_EXISTING };
    // The post-image keeps `e_pre` and gains the mover `e_post`: a lost
    // class-2 element passes only in the main file (WP-189 FR3).
    let holds = |_: u64| true;

    let alt_written = Alternate {
        class: GroupClass::Tu,
        file: Vec::new(),
        written_key: d(k),
        written_digest: d(0x10),
        alt_key: d(0x88),
        alt_digest: d(0x99),
    };
    let alt_target = Alternate {
        class: GroupClass::Tu,
        file: Vec::new(),
        written_key: d(0x88),
        written_digest: d(0x99),
        alt_key: d(k),
        alt_digest: d(0x10),
    };

    for (class, want_kind) in [
        (GroupClass::Declared, FindingKind::Changed),
        (GroupClass::Derived, FindingKind::DerivedChanged),
    ] {
        let pre = group(class, b"/a.h", vec![u(k, 0x10)]);
        let post = group(class, b"/a.h", vec![u(k, 0x11)]);
        let ru_pre = vec![relaxed_unit(
            class,
            k,
            0x10,
            b"sp",
            vec![set_site(false, 1, false, vec![e_pre.clone()])],
        )];
        let ru_post = vec![relaxed_unit(
            class,
            k,
            0x11,
            b"sp",
            vec![set_site(false, 1, false, vec![e_pre.clone(), e_post.clone()])],
        )];

        // Baseline without pre alternates: accepted.
        let cx_ok = RelaxedContext {
            pre: &ru_pre,
            post: &ru_post,
            pre_alternates: &[],
            has_namespace_rule: true,
            namespace_rule_used: true,
            closed_world: None,
            claim_holds: &holds,
            pre_attempts: &[],
            post_attempts: &[],
        };
        let ok =
            compare_groups_full(&[&pre], &[&post], &[], &Exemptions::none(), Some(&cx_ok)).unwrap();
        assert_eq!(ok.accepted.len(), 1);

        // Pre alternate naming `k` (either written_key or alt_key): refused.
        for pre_alt in [&alt_written, &alt_target] {
            let pre_alts = [pre_alt.clone()];
            let cx = RelaxedContext { pre_alternates: &pre_alts, ..cx_ok };
            let cmp = compare_groups_full(&[&pre], &[&post], &[], &Exemptions::none(), Some(&cx))
                .unwrap();
            assert!(cmp.accepted.is_empty(), "pre alternate must refuse step 2r in {class:?}");
            assert_eq!(cmp.findings.len(), 1);
            assert_eq!(cmp.findings[0].kind, want_kind);
        }
    }
}

/// **WP-189 FR3, FR4**: a class-2 element (`SCOPED_RULE`: a mover) that
/// differs, lost (in the pre-image only: the post-image's found set no longer
/// holds it, FR3) or gained (in the post-image only: the edit declared it
/// before the template, FR4), passes only when the site is written in the
/// observer's main file in both images (MF3), and never by the lacking
/// image's hider; a gained class-5 element (`SCOPED_EXISTING`: an existing
/// destination member, the §8 limit) passes anywhere, without the main-file
/// flag, and a lost one never (the pre-image has no class 5).
#[test]
fn step_2r_mover_passes_only_in_the_main_file() {
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let holds = |_: u64| true;
    // (class, lost, pre main, post main) -> accepted flags.
    let cases: [(u64, bool, bool, bool, Option<u64>); 12] = [
        (SCOPED_RULE, true, false, false, None),
        (SCOPED_RULE, true, true, false, None),
        (SCOPED_RULE, true, false, true, None),
        (SCOPED_RULE, true, true, true, Some(CHANGED_EXPOSED | CHANGED_MAIN_FILE)),
        (SCOPED_RULE, false, false, false, None),
        (SCOPED_RULE, false, true, false, None),
        (SCOPED_RULE, false, false, true, None),
        (SCOPED_RULE, false, true, true, Some(CHANGED_EXPOSED | CHANGED_MAIN_FILE)),
        (SCOPED_EXISTING, false, false, false, Some(CHANGED_EXPOSED)),
        (SCOPED_EXISTING, false, true, true, Some(CHANGED_EXPOSED)),
        (SCOPED_EXISTING, true, false, false, None),
        (SCOPED_EXISTING, true, true, true, None),
    ];
    for (scoped, lost, pre_main, post_main, want) in cases {
        let elem = SetElem { ref_bytes: b"mover".to_vec(), key: Some(d(0x50)), scoped };
        let (pe, qe) =
            if lost { (vec![elem.clone()], Vec::new()) } else { (Vec::new(), vec![elem.clone()]) };
        // The lacking image has a hider: it never helps a mover.
        let mut ps = set_site(false, 1, !lost, pe);
        ps.main = pre_main;
        let mut qs = set_site(false, 1, lost, qe);
        qs.main = post_main;
        let ru_pre = vec![relaxed_unit(GroupClass::Declared, 1, 0x10, b"sp", vec![ps])];
        let ru_post = vec![relaxed_unit(GroupClass::Declared, 1, 0x11, b"sp", vec![qs])];
        let cx = RelaxedContext {
            pre: &ru_pre,
            post: &ru_post,
            has_namespace_rule: true,
            pre_alternates: &[],
            namespace_rule_used: true,
            closed_world: None,
            claim_holds: &holds,
            pre_attempts: &[],
            post_attempts: &[],
        };
        let cmp =
            compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).unwrap();
        let label = format!("scoped {scoped}, lost {lost}, main {pre_main}/{post_main}");
        match want {
            None => {
                assert!(cmp.accepted.is_empty(), "{label}: refused: {:?}", cmp.accepted);
                assert_eq!(cmp.findings.len(), 1, "{label}");
                assert_eq!(cmp.findings[0].kind, FindingKind::Changed, "{label}");
            }
            Some(flags) => {
                assert!(cmp.findings.is_empty(), "{label}: {:?}", cmp.findings);
                assert_eq!(
                    cmp.accepted[0].changed,
                    vec![ChangedSite { index: 0, rows: 1, flags }],
                    "{label}"
                );
            }
        }
    }
}

/// Closed-world pairs preserve the exact direction and ownership guards.
#[test]
fn wp420_closed_world_scoped_elements() {
    let pre = group(GroupClass::Declared, b"/owned/in.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Declared, b"/owned/in.h", vec![u(1, 0x11)]);
    let foreign = group(GroupClass::Declared, b"/outside/in.h", vec![u(1, 0x11)]);
    let files =
        slip_model::transform::Ownership { owned: vec![b"/owned".to_vec()], readonly: vec![] };
    for (scoped, lost, allowed) in [
        (SCOPED_RULE, true, true),
        (SCOPED_RULE, false, true),
        (SCOPED_NON_MOVING, true, true),
        (SCOPED_NON_MOVING, false, false),
        (SCOPED_STAYER, true, true),
        (SCOPED_STAYER, false, false),
        (SCOPED_UNRELATED, true, false),
        (SCOPED_UNRELATED, false, false),
        (SCOPED_ENCLOSING, true, false),
        (SCOPED_ENCLOSING, false, false),
    ] {
        let elem = SetElem { ref_bytes: b"candidate".to_vec(), key: Some(d(0x50)), scoped };
        let (pe, qe) = if lost { (vec![elem], vec![]) } else { (vec![], vec![elem]) };
        let pre_r = [relaxed_unit(
            GroupClass::Declared,
            1,
            0x10,
            b"same",
            vec![set_site(false, 1, false, pe)],
        )];
        let post_r = [relaxed_unit(
            GroupClass::Declared,
            1,
            0x11,
            b"same",
            vec![set_site(false, 1, false, qe)],
        )];
        for (premise, post, want) in
            [(None, &post, false), (Some(&files), &foreign, false), (Some(&files), &post, allowed)]
        {
            let context = RelaxedContext {
                pre: &pre_r,
                post: &post_r,
                has_namespace_rule: true,
                pre_alternates: &[],
                namespace_rule_used: true,
                closed_world: premise,
                claim_holds: &|_| false,
                pre_attempts: &[],
                post_attempts: &[],
            };
            let cmp = compare_groups_relaxed(&[&pre], &[post], &Exemptions::none(), Some(&context))
                .unwrap();
            assert_eq!(cmp.findings.is_empty(), want, "class {scoped}, lost {lost}");
            if want {
                assert_eq!(cmp.accepted[0].changed[0].flags, CHANGED_EXPOSED | CHANGED_OWNED);
            }
        }
    }
}

/// **MF2** (`compare.rs:881`): a keyless (`key: None`) differing element MUST
/// refuse, never be treated as "not in created".
#[test]
fn step_2r_refuses_keyless_differing_element() {
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let keyless = SetElem { ref_bytes: b"local-ref".to_vec(), key: None, scoped: SCOPED_EXISTING };
    let ru_pre = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(false, 1, false, vec![])],
    )];
    let ru_post = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(false, 1, false, vec![keyless])],
    )];
    let holds = |_: u64| true;
    let cx = RelaxedContext {
        pre: &ru_pre,
        post: &ru_post,
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &[],
        post_attempts: &[],
    };
    let cmp = compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).unwrap();
    assert!(cmp.accepted.is_empty(), "differing element with key: None must refuse (MF2)");
    assert_eq!(cmp.relaxed_stats.refused, 1);
    assert_eq!(cmp.findings.len(), 1);
}

/// **SF1**: set site `elems` MUST match its `payload` digest
/// (`payload_digest(count ‖ sorted elems.ref_bytes)`), and duplicate `ref_bytes`
/// refuses.
#[test]
fn step_2r_refuses_set_site_payload_mismatch() {
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let e_pre = SetElem { ref_bytes: b"old".to_vec(), key: Some(d(0x50)), scoped: 2 };
    let e_post =
        SetElem { ref_bytes: b"new".to_vec(), key: Some(d(0x51)), scoped: SCOPED_EXISTING };
    // The post-image keeps `e_pre` and gains the mover `e_post`: a lost
    // class-2 element passes only in the main file (WP-189 FR3).
    let holds = |_: u64| true;

    // 1) Tampered pre payload (elems claims `[e_pre]`, payload hashes bogus bytes).
    let mut bad_pre_site = set_site(false, 1, false, vec![e_pre.clone()]);
    bad_pre_site.payload = payload_digest(b"tampered-pre");
    let ru_pre = vec![relaxed_unit(GroupClass::Declared, 1, 0x10, b"sp", vec![bad_pre_site])];
    let ru_post = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone(), e_post.clone()])],
    )];
    let cx = RelaxedContext {
        pre: &ru_pre,
        post: &ru_post,
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &[],
        post_attempts: &[],
    };
    let cmp1 = compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).unwrap();
    assert!(cmp1.accepted.is_empty(), "tampered pre set payload must refuse (SF1)");
    assert_eq!(cmp1.relaxed_stats.refused, 1);

    // Control: untampered payloads are accepted.
    let ok_pre = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone()])],
    )];
    let ok = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &Exemptions::none(),
        Some(&RelaxedContext { pre: &ok_pre, ..cx }),
    )
    .unwrap();
    assert_eq!(ok.accepted.len(), 1, "control: untampered accepted: {:?}", ok.findings);

    // 2) Tampered post payload.
    let ru_pre_ok = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone()])],
    )];
    let mut bad_post_site = set_site(false, 1, false, vec![e_pre.clone(), e_post.clone()]);
    bad_post_site.payload = payload_digest(b"tampered-post");
    let ru_post_bad = vec![relaxed_unit(GroupClass::Declared, 1, 0x11, b"sp", vec![bad_post_site])];
    let cmp2 = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &Exemptions::none(),
        Some(&RelaxedContext { pre: &ru_pre_ok, post: &ru_post_bad, ..cx }),
    )
    .unwrap();
    assert!(cmp2.accepted.is_empty(), "tampered post set payload must refuse (SF1)");
    assert_eq!(cmp2.relaxed_stats.refused, 1);

    // 3) Duplicate `ref_bytes` in post elems even if payload matches deduplicated hash.
    let dup_post_site = RelaxedSite {
        kind: SiteKind::Set,
        payload: set_payload_digest(std::slice::from_ref(&e_post)),
        keep: false,
        rows: 1,
        hider: false,
        clear: false,
        hider_refs: Vec::new(),
        elems: vec![e_post.clone(), e_post],
        main: false,
        marks: Vec::new(),
        spaces: Vec::new(),
        text: None,
        gap: None,
        call: None,
    };
    let ru_post_dup = vec![relaxed_unit(GroupClass::Declared, 1, 0x11, b"sp", vec![dup_post_site])];
    let cmp3 = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &Exemptions::none(),
        Some(&RelaxedContext { pre: &ru_pre_ok, post: &ru_post_dup, ..cx }),
    )
    .unwrap();
    assert!(cmp3.accepted.is_empty(), "duplicate ref_bytes in elems must refuse (SF1)");
    assert_eq!(cmp3.relaxed_stats.refused, 1);
}

/// **SF7 / M6**: class check in `try_step_2r` (`pk[0].class != qk[0].class`).
/// Both `Declared` and `Tu` land in `D`, so a unit whose class flips between
/// `Declared` and `Tu` MUST NOT be accepted even if a `RelaxedUnit` matches.
#[test]
fn step_2r_kills_m6_class_mismatch() {
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Tu, b"", vec![u(1, 0x11)]);
    let e_pre = SetElem { ref_bytes: b"old".to_vec(), key: Some(d(0x50)), scoped: 2 };
    let e_post =
        SetElem { ref_bytes: b"new".to_vec(), key: Some(d(0x51)), scoped: SCOPED_EXISTING };
    // The post-image keeps `e_pre` and gains the mover `e_post`: a lost
    // class-2 element passes only in the main file (WP-189 FR3).
    // Put `(Declared, 1, 0x11)` in `cx.post` so dropping `pk[0].class != qk[0].class`
    // would match `find_relaxed(cx.post, pk[0].class, ...)` and wrongly accept!
    let ru_pre = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone()])],
    )];
    let ru_post = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone(), e_post])],
    )];
    let holds = |_: u64| true;
    let cx = RelaxedContext {
        pre: &ru_pre,
        post: &ru_post,
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &[],
        post_attempts: &[],
    };
    // Control: the same class on both sides is accepted.
    let post_d = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let ok = compare_groups_relaxed(&[&pre], &[&post_d], &Exemptions::none(), Some(&cx)).unwrap();
    assert_eq!(ok.accepted.len(), 1, "control: same class accepted: {:?}", ok.findings);
    let cmp = compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).unwrap();
    assert!(cmp.accepted.is_empty(), "class mismatch Declared vs Tu must refuse (kills M6)");
    assert_eq!(cmp.findings.len(), 1);
    assert_eq!(cmp.findings[0].kind, FindingKind::Changed);
}

/// **SF7 / M7**: marks equality (`pre_s.marks == post_s.marks`) and non-empty
/// check on string sites.
#[test]
fn step_2r_kills_m7_marks_mismatch_and_empty() {
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let holds = |_: u64| true;

    // Differing non-empty marks `[7]` vs `[8]`, both holding -> MUST refuse!
    let ru_pre =
        vec![relaxed_unit(GroupClass::Declared, 1, 0x10, b"sp", vec![string_site(b"a", vec![7])])];
    let ru_post =
        vec![relaxed_unit(GroupClass::Declared, 1, 0x11, b"sp", vec![string_site(b"b", vec![8])])];
    let cx = RelaxedContext {
        pre: &ru_pre,
        post: &ru_post,
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &[],
        post_attempts: &[],
    };
    let cmp = compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).unwrap();
    assert!(cmp.accepted.is_empty(), "differing string marks must refuse (kills M7)");
    assert_eq!(cmp.relaxed_stats.refused, 1);

    // Empty marks on both sides -> MUST refuse!
    let ru_pre_e =
        vec![relaxed_unit(GroupClass::Declared, 1, 0x10, b"sp", vec![string_site(b"a", vec![])])];
    let ru_post_e =
        vec![relaxed_unit(GroupClass::Declared, 1, 0x11, b"sp", vec![string_site(b"b", vec![])])];
    let cmp_e = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &Exemptions::none(),
        Some(&RelaxedContext { pre: &ru_pre_e, post: &ru_post_e, ..cx }),
    )
    .unwrap();
    assert!(cmp_e.accepted.is_empty(), "empty string marks must refuse");
    assert_eq!(cmp_e.relaxed_stats.refused, 1);
}

/// WP-285 (design 4.7, rule mutant "marks compared as sets, not as
/// sequences"): without a namespace rule, two marked names whose claims
/// are swapped between the images (`[7, 8]` against `[8, 7]`), every claim
/// holding, are refused; the same marks in the same order are accepted.
/// An edit set cannot build the swap (an overlay's claim ids follow its
/// spans' order on both sides), so the rule is pinned here.
#[test]
fn wp285_string_marks_are_a_sequence_without_a_namespace_rule() {
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let holds = |_: u64| true;
    let unit = |dig: u8, payload: &[u8], marks: Vec<u64>| {
        vec![relaxed_unit(GroupClass::Declared, 1, dig, b"sp", vec![string_site(payload, marks)])]
    };
    let compare = |pre_marks: Vec<u64>, post_marks: Vec<u64>| {
        let ru_pre = unit(0x10, b"a", pre_marks);
        let ru_post = unit(0x11, b"b", post_marks);
        let cx = RelaxedContext {
            pre: &ru_pre,
            post: &ru_post,
            has_namespace_rule: false,
            pre_alternates: &[],
            namespace_rule_used: false,
            closed_world: None,
            claim_holds: &holds,
            pre_attempts: &[],
            post_attempts: &[],
        };
        compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).unwrap()
    };
    let same = compare(vec![7, 8], vec![7, 8]);
    assert_eq!(same.accepted.len(), 1, "control: {:?}", same.findings);
    assert_eq!(same.accepted[0].strings, 1);
    let swapped = compare(vec![7, 8], vec![8, 7]);
    assert!(swapped.accepted.is_empty(), "swapped marks must refuse");
    assert_eq!(swapped.relaxed_stats.refused, 1);
}

/// **SF7 / M8**: `namespace_rule_used` check on set sites.
#[test]
fn step_2r_kills_m8_namespace_rule_not_used() {
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let e_pre = SetElem { ref_bytes: b"old".to_vec(), key: Some(d(0x50)), scoped: 2 };
    let e_post =
        SetElem { ref_bytes: b"new".to_vec(), key: Some(d(0x51)), scoped: SCOPED_EXISTING };
    // The post-image keeps `e_pre` and gains the mover `e_post`: a lost
    // class-2 element passes only in the main file (WP-189 FR3).
    let ru_pre = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone()])],
    )];
    let ru_post = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone(), e_post])],
    )];
    let holds = |_: u64| true;

    // `has_namespace_rule: true`, `namespace_rule_used: false` -> MUST refuse!
    let cx = RelaxedContext {
        pre: &ru_pre,
        post: &ru_post,
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: false,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &[],
        post_attempts: &[],
    };
    // Control: a used namespace rule accepts.
    let ok = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &Exemptions::none(),
        Some(&RelaxedContext { namespace_rule_used: true, ..cx }),
    )
    .unwrap();
    assert_eq!(ok.accepted.len(), 1, "control: used rule accepted: {:?}", ok.findings);
    let cmp = compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).unwrap();
    assert!(cmp.accepted.is_empty(), "unused namespace rule must refuse set site (kills M8)");
    assert_eq!(cmp.relaxed_stats.refused, 1);

    // `has_namespace_rule: false`, `namespace_rule_used: true` -> MUST refuse!
    let cmp2 = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &Exemptions::none(),
        Some(&RelaxedContext { has_namespace_rule: false, namespace_rule_used: true, ..cx }),
    )
    .unwrap();
    assert!(cmp2.accepted.is_empty(), "absent namespace rule must refuse set site");
    assert_eq!(cmp2.relaxed_stats.refused, 1);
}

/// **SF7 / M14**: duplicate `RelaxedUnit` records matching `(class, key, digest)`
/// in `find_relaxed` MUST fail closed (refuse, never silently pick first).
#[test]
fn step_2r_kills_m14_duplicate_find_relaxed() {
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let e_pre = SetElem { ref_bytes: b"old".to_vec(), key: Some(d(0x50)), scoped: 2 };
    let e_post =
        SetElem { ref_bytes: b"new".to_vec(), key: Some(d(0x51)), scoped: SCOPED_EXISTING };
    // The post-image keeps `e_pre` and gains the mover `e_post`: a lost
    // class-2 element passes only in the main file (WP-189 FR3).
    let u_pre = relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone()])],
    );
    let u_post = relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone(), e_post])],
    );
    let holds = |_: u64| true;

    // Control: one unit on each side is accepted.
    let (pre_1, post_1) = (vec![u_pre.clone()], vec![u_post.clone()]);
    let ok = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &Exemptions::none(),
        Some(&RelaxedContext {
            pre: &pre_1,
            post: &post_1,
            has_namespace_rule: true,
            pre_alternates: &[],
            namespace_rule_used: true,
            closed_world: None,
            claim_holds: &holds,
            pre_attempts: &[],
            post_attempts: &[],
        }),
    )
    .unwrap();
    assert_eq!(ok.accepted.len(), 1, "control: one unit each accepted: {:?}", ok.findings);

    // Duplicate in `pre`:
    let dup_pre = vec![u_pre.clone(), u_pre.clone()];
    let one_post = vec![u_post.clone()];
    let cx1 = RelaxedContext {
        pre: &dup_pre,
        post: &one_post,
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &[],
        post_attempts: &[],
    };
    let cmp1 = compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx1)).unwrap();
    assert!(cmp1.accepted.is_empty(), "duplicate RelaxedUnit in pre must fail closed (kills M14)");
    assert_eq!(cmp1.findings.len(), 1);

    // Duplicate in `post`:
    let one_pre = vec![u_pre];
    let dup_post = vec![u_post.clone(), u_post];
    let cx2 = RelaxedContext { pre: &one_pre, post: &dup_post, ..cx1 };
    let cmp2 = compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx2)).unwrap();
    assert!(cmp2.accepted.is_empty(), "duplicate RelaxedUnit in post must fail closed (kills M14)");
    assert_eq!(cmp2.findings.len(), 1);
}

/// **N4**: `Accepted::name` is populated from `pre_u.name` (falling back to
/// `post_u.name`) and clipped to `REASON_MAX` (4096) bytes on a UTF-8 boundary.
#[test]
fn step_2r_populates_and_clips_accepted_name() {
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let e_pre = SetElem { ref_bytes: b"old".to_vec(), key: Some(d(0x50)), scoped: 2 };
    let e_post =
        SetElem { ref_bytes: b"new".to_vec(), key: Some(d(0x51)), scoped: SCOPED_EXISTING };
    // The post-image keeps `e_pre` and gains the mover `e_post`: a lost
    // class-2 element passes only in the main file (WP-189 FR3).
    let holds = |_: u64| true;

    // 1) Empty pre name falls back to post name.
    let mut u_pre = relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone()])],
    );
    u_pre.name.clear();
    let mut u_post = relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(false, 1, false, vec![e_pre.clone(), e_post.clone()])],
    );
    u_post.name = "ns::pat<T>(T)".to_owned();
    let pre_v = vec![u_pre.clone()];
    let post_v = vec![u_post.clone()];
    let cx = RelaxedContext {
        pre: &pre_v,
        post: &post_v,
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &[],
        post_attempts: &[],
    };
    let cmp1 = compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).unwrap();
    assert_eq!(cmp1.accepted[0].name, "ns::pat<T>(T)");

    // 2) Overlong multi-byte UTF-8 name is clipped to <= REASON_MAX on a char boundary.
    let mut long_pre = u_pre;
    long_pre.name = "é".repeat(REASON_MAX); // 2 bytes each -> 8192 bytes
    let long_pre_v = vec![long_pre];
    let cmp2 = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &Exemptions::none(),
        Some(&RelaxedContext { pre: &long_pre_v, post: &post_v, ..cx }),
    )
    .unwrap();
    assert!(cmp2.accepted[0].name.len() <= REASON_MAX);
    assert_eq!(cmp2.accepted[0].name.len(), REASON_MAX);
}

// ---------------------------------------------------------------------------
// Fold checks in `slip_verify::run::Report` (§1.3 & §5.1)

fn make_declared(rules: Vec<Rule>) -> Declared {
    let table = RuleTable::new(rules).expect("table");
    Declared::new(table.rules().to_vec(), vec![], vec![], vec![]).expect("declared")
}

fn state_count(rep: &Report, want: State) -> u64 {
    let idx = State::ALL.iter().position(|&s| s == want).expect("state in ALL");
    rep.states()[idx]
}

fn ns_rule() -> Rule {
    Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"legacy".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"acme".to_vec()),
    }
}

fn class_rule() -> Rule {
    Rule {
        parent: Parent::Root,
        kind: KeyKind::Class,
        name: Name::Identifier(b"Old".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"New".to_vec()),
    }
}

fn verify_shard_with_relaxed(
    declared: &Declared,
    uses: Vec<Use>,
    relaxed: Option<Vec<Accepted>>,
) -> (Header, Shard, Digest) {
    let declared_id = d(0x31);
    let rules_id = declared.rules_id();
    let pre_id = d(0x41);
    let obs = d(0x01);
    let has_rules = !declared.rules().is_empty();
    let header = Header {
        plan: d(0x10),
        round: 1,
        declared: declared_id,
        rules: rules_id,
        image: Vec::new(),
        limit: 100,
        locate: 0,
        plan_observers: 1,
        run: b"/run".to_vec(),
    };
    let mut counters = vec![
        Counter { name: "verify.findings".to_owned(), value: 0 },
        Counter { name: "verify.findings.added".to_owned(), value: 0 },
        Counter { name: "verify.findings.changed".to_owned(), value: 0 },
        Counter { name: "verify.findings.derived_changed".to_owned(), value: 0 },
        Counter { name: "verify.findings.derived_indeterminate".to_owned(), value: 0 },
        Counter { name: "verify.findings.derived_only_post".to_owned(), value: 0 },
        Counter { name: "verify.findings.derived_only_pre".to_owned(), value: 0 },
        Counter { name: "verify.findings.indeterminate".to_owned(), value: 0 },
        Counter { name: "verify.findings.removed".to_owned(), value: 0 },
        Counter { name: "verify.findings.side_effect_unplaced".to_owned(), value: 0 },
    ];
    counters.sort_by(|a, b| a.name.cmp(&b.name));
    let shard = Shard {
        observer: obs,
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(Vec::new()),
        counters,
        digests: Some(Digests {
            scheme: SCHEME,
            tu: tu_digest(&[]),
            groups: Vec::new(),
            alt: None,
        }),
        surplus: None,
        verdict: Some(Verdict {
            kind: VerdictKind::Verified,
            pre: pre_id,
            rules: rules_id,
            reason: String::new(),
            only_pre: 0,
            only_post: 0,
            used: Vec::new(),
            total: 0,
            findings: Vec::new(),
        }),
        edits: None,
        binding: Some(Binding { overlay: None, declared: declared_id, pre: 0 }),
        rule_use: has_rules.then_some(RuleUse {
            created: Vec::new(),
            rules: rules_id,
            uses,
            kept: Vec::new(),
            named: Vec::new(),
            named_more: [0; 3],
        }),
        spellings: None,
        names: Some(Names { units: Vec::new(), notes: Vec::new() }),
        negatives: None,
        found: None,
        existing_use: None,
        ownership: has_rules.then_some(Vec::new()),
        token_use: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed,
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
    shard.validate().expect("valid shard");
    (header, shard, pre_id)
}

fn accepted_entry(changed: Vec<ChangedSite>, strings: u64) -> Accepted {
    let frame = frame_digest(b"sp", b"");
    Accepted {
        class: GroupClass::Declared,
        key: d(0x90),
        relaxed: relaxed_digest(b"sp", b"", b"sel"),
        pattern: pattern_digest(GroupClass::Declared, &d(0x90), &frame, &[]),
        changed,
        strings,
        texts: Vec::new(),
        gaps: Vec::new(),
        entity: None,
        file: b"/src/a.h".to_vec(),
        name: "f<T>".to_owned(),
    }
}

/// Kills mutation: "The fold's check of `strings` dropped." Since WP-285
/// `strings > 0` needs no namespace rule; it still needs an overlay with
/// spans, whatever the rules.
#[test]
fn fold_refuses_strings_without_overlay_spans() {
    // 1) No rules at all, no overlay, shard has strings > 0 -> fold refuses shard (Failed, Incomplete).
    let decl_none = make_declared(vec![]);
    let entry_str = accepted_entry(vec![], 1);
    let (h, s, pre_id) =
        verify_shard_with_relaxed(&decl_none, vec![], Some(vec![entry_str.clone()]));
    let mut rep = Report::new(h, &decl_none);
    rep.add(
        &s.observer,
        b"/src/m.cpp",
        Some(&s),
        Some(MapShard::Read { status: Status::Ok, id: pre_id }),
    );
    assert_eq!(rep.verdict(), RunVerdict::Incomplete);
    assert_eq!(state_count(&rep, State::Failed), 1);
    let json = slip_model::json::write_pretty(&rep.to_json()).expect("json");
    assert!(json.contains("overlay with spans"), "{json}");
    assert!(!json.contains("no namespace rule"), "{json}");

    // 2) Class rule only (no namespace rule), no overlay, shard has strings > 0 -> refused.
    let decl_cls = make_declared(vec![class_rule()]);
    let (h2, s2, pre_id2) = verify_shard_with_relaxed(
        &decl_cls,
        vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }],
        Some(vec![entry_str.clone()]),
    );
    let mut rep2 = Report::new(h2, &decl_cls);
    rep2.add(
        &s2.observer,
        b"/src/m.cpp",
        Some(&s2),
        Some(MapShard::Read { status: Status::Ok, id: pre_id2 }),
    );
    assert_eq!(rep2.verdict(), RunVerdict::Incomplete);
    assert_eq!(state_count(&rep2, State::Failed), 1);
    let json2 = slip_model::json::write_pretty(&rep2.to_json()).expect("json");
    assert!(json2.contains("overlay with spans"), "{json2}");

    // 3) Namespace rule present AND used, but image is NOT an overlay with spans -> refused!
    let decl_ns = make_declared(vec![ns_rule()]);
    let (h3, s3, pre_id3) = verify_shard_with_relaxed(
        &decl_ns,
        vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }],
        Some(vec![entry_str]),
    );
    let mut rep3 = Report::new(h3, &decl_ns);
    rep3.add(
        &s3.observer,
        b"/src/m.cpp",
        Some(&s3),
        Some(MapShard::Read { status: Status::Ok, id: pre_id3 }),
    );
    assert_eq!(rep3.verdict(), RunVerdict::Incomplete);
    assert_eq!(state_count(&rep3, State::Failed), 1);
    let json3 = slip_model::json::write_pretty(&rep3.to_json()).expect("json");
    assert!(json3.contains("overlay with spans"), "{json3}");
}

/// Fold checks for `changed` set sites: refused without a namespace rule or
/// when no namespace rule has a count > 0 in `rule_use`; accepted when a
/// namespace rule is used.
#[test]
fn fold_checks_changed_set_sites_against_used_namespace_rule() {
    let entry_set =
        accepted_entry(vec![ChangedSite { index: 0, rows: 2, flags: CHANGED_EXPOSED }], 0);

    // 1) Class rule only (no namespace rule) -> refused.
    let decl_cls = make_declared(vec![class_rule()]);
    let (h1, s1, p1) = verify_shard_with_relaxed(
        &decl_cls,
        vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }],
        Some(vec![entry_set.clone()]),
    );
    let mut rep1 = Report::new(h1, &decl_cls);
    rep1.add(
        &s1.observer,
        b"/src/m.cpp",
        Some(&s1),
        Some(MapShard::Read { status: Status::Ok, id: p1 }),
    );
    assert_eq!(state_count(&rep1, State::Failed), 1);

    // 2) Namespace rule in Declared (rule 1), but ONLY class rule (rule 0) used -> refused!
    let decl_both = make_declared(vec![class_rule(), ns_rule()]);
    let ns_idx = decl_both
        .rules()
        .rules()
        .iter()
        .position(|r| r.kind == KeyKind::Namespace)
        .expect("ns rule") as u64;
    let cls_idx = 1 - ns_idx;
    let (h2, s2, p2) = verify_shard_with_relaxed(
        &decl_both,
        vec![Use { rule: cls_idx, via: 3, direct: 0, kept_via: 0 }],
        Some(vec![entry_set.clone()]),
    );
    let mut rep2 = Report::new(h2, &decl_both);
    rep2.add(
        &s2.observer,
        b"/src/m.cpp",
        Some(&s2),
        Some(MapShard::Read { status: Status::Ok, id: p2 }),
    );
    assert_eq!(state_count(&rep2, State::Failed), 1);
    let json2 = slip_model::json::write_pretty(&rep2.to_json()).expect("json");
    assert!(json2.contains("without a used namespace rule"), "{json2}");

    // 3) Namespace rule used (`via: 1`) -> accepted and Verified!
    let (h3, s3, p3) = verify_shard_with_relaxed(
        &decl_both,
        vec![Use { rule: ns_idx, via: 1, direct: 0, kept_via: 0 }],
        Some(vec![entry_set]),
    );
    let mut rep3 = Report::new(h3, &decl_both);
    rep3.add(
        &s3.observer,
        b"/src/m.cpp",
        Some(&s3),
        Some(MapShard::Read { status: Status::Ok, id: p3 }),
    );
    assert_eq!(rep3.verdict(), RunVerdict::Verified);
    assert_eq!(state_count(&rep3, State::Verified), 1);
}

/// WP-189: cross-observer witness fold is per changed site `(pattern, index)`
/// and over the run, independent of observer order. Kills mutations:
/// "witness per unit", "witness per observer", and "`pattern` holding `sel`".
#[test]
fn wp189_witness_fold_per_changed_site_over_run_and_order_independent() {
    let decl = make_declared(vec![ns_rule()]);
    let ns_use = vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }];
    let pat_digest = pattern_digest(
        GroupClass::Declared,
        &d(0x10),
        &d(0x20),
        &[(d(0x30), d(0x31)), (d(0x32), d(0x33))],
    );
    let make_acc = |rows0: u64, rows1: u64| Accepted {
        class: GroupClass::Declared,
        key: d(0x10),
        file: b"/src/hdr.h".to_vec(),
        name: "acme::pat".to_owned(),
        relaxed: d(0x21),
        pattern: pat_digest,
        changed: vec![
            ChangedSite { index: 0, rows: rows0, flags: CHANGED_EXPOSED },
            ChangedSite { index: 1, rows: rows1, flags: CHANGED_EXPOSED },
        ],
        strings: 0,
        texts: Vec::new(),
        gaps: Vec::new(),
        entity: None,
    };

    // Observer 0 witnesses site 0 only; observer 1 witnesses site 1 only.
    let (mut h, mut s0, p0) =
        verify_shard_with_relaxed(&decl, ns_use.clone(), Some(vec![make_acc(1, 0)]));
    let (_, mut s1, p1) = verify_shard_with_relaxed(&decl, ns_use, Some(vec![make_acc(0, 2)]));
    h.plan_observers = 2;
    s0.observer = d(0xA0);
    s1.observer = d(0xA1);

    for order in [[0u64, 1], [1, 0]] {
        let mut rep = Report::new(h.clone(), &decl);
        for pos in order {
            if pos == 0 {
                rep.add_at(
                    0,
                    &s0.observer,
                    b"/src/a.cpp",
                    Some(&s0),
                    Some(MapShard::Read { status: Status::Ok, id: p0 }),
                );
            } else {
                rep.add_at(
                    1,
                    &s1.observer,
                    b"/src/b.cpp",
                    Some(&s1),
                    Some(MapShard::Read { status: Status::Ok, id: p1 }),
                );
            }
        }
        assert_eq!(rep.verdict(), RunVerdict::Verified);
        let p = rep.patterns();
        assert_eq!(p.accepted, 1);
        assert_eq!(p.observers, 2);
        assert_eq!(p.pairs, 2);
        assert_eq!(p.sites, 4);
        assert!(p.unwitnessed.is_empty(), "both sites covered across the run: {p:?}");
        assert!(!rep.has_unwitnessed_patterns());
        // SF4: per-key `pattern_accepted` note emitted in structured report, JSON, and text.
        assert_eq!(p.notes.len(), 1, "expected 1 per-key pattern_accepted note: {p:?}");
        assert_eq!(p.notes[0].key, d(0x10));
        assert_eq!(p.notes[0].file, b"/src/hdr.h");
        assert_eq!(p.notes[0].name, "acme::pat");
        assert_eq!(p.notes[0].observers, 2);
        assert_eq!(p.notes[0].sites, 2);
        let json = slip_model::json::write_pretty(&rep.to_json()).expect("json");
        assert!(json.contains("\"notes\""), "{json}");
        assert!(json.contains("\"acme::pat\""), "{json}");
        assert!(!json.contains("adl_closed"), "G-pat note MUST NOT be labeled adl_closed: {json}");
        let txt = rep.to_text();
        assert!(
            txt.contains("pattern differences accepted 1 in 2 observers, sites 4, unwitnessed 0"),
            "{txt}"
        );
        assert!(
            txt.contains(
                "note: pattern_accepted: acme::pat @ /src/hdr.h (2 observer(s), 2 site(s))"
            ),
            "SF4 per-key note missing from text report:\n{txt}"
        );
        assert!(!txt.contains("adl_closed"), "G-pat text MUST NOT label note adl_closed:\n{txt}");
    }
}

/// WP-189: unwitnessed changed set site (e.g., site 1 of 3 with `rows == 0`
/// while sites 0 and 2 have `rows >= 1`) produces `pattern_unwitnessed` residue,
/// reports `"patterns"` JSON + text line, drives `conclude` to
/// `VerifiedWithResidue`, and requires `--allow-residue` in `permits`.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "verifies per-site unwitnessed residue, JSON/text report, conclude state, and --allow-residue gating"
)]
fn wp189_unwitnessed_site_produces_residue_and_requires_allow_residue() {
    use slip_model::formats::content_id;
    use slip_model::overlay::Overlay;
    use slip_model::result::{State as ResultState, TransformResult};
    use slip_verify::conclude::{Allow, Facts, Scan, conclude, permits};

    let decl = make_declared(vec![ns_rule()]);
    let ns_use = vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }];
    let acc = Accepted {
        class: GroupClass::Declared,
        key: d(0x42),
        file: b"/src/pat.h".to_vec(),
        name: "acme::three_sites".to_owned(),
        relaxed: d(0x98),
        pattern: d(0x99),
        changed: vec![
            ChangedSite { index: 0, rows: 2, flags: CHANGED_EXPOSED },
            ChangedSite { index: 1, rows: 0, flags: CHANGED_EXPOSED },
            ChangedSite { index: 2, rows: 3, flags: CHANGED_EXPOSED },
        ],
        strings: 0,
        texts: Vec::new(),
        gaps: Vec::new(),
        entity: None,
    };

    let mut set = common::set(common::SetFacts::default());
    let (mut h, mut s, pre_id) = verify_shard_with_relaxed(&decl, ns_use, Some(vec![acc]));
    set.plan = h.plan;
    set.round = h.round;
    let set_id = content_id(&set.to_bytes()).expect("set id");
    let overlay = Overlay {
        edits: set_id,
        files: vec![slip_model::overlay::OverlayFile {
            path: b"/src/pat.h".to_vec(),
            pre: slip_model::overlay::Content { size: 1, content: d(0x51) },
            post: slip_model::overlay::Content { size: 1, content: d(0x52) },
            spans: Vec::new(),
        }],
        spellings: Vec::new(),
        heads: Vec::new(),
        spelling_roles: Vec::new(),
        residue: Vec::new(),
    };
    let overlay_id = content_id(&overlay.to_bytes()).expect("overlay id");
    h.image.clear();
    s.binding = Some(Binding { declared: h.declared, pre: 0, overlay: Some(overlay_id) });
    let mut rep = Report::new(h, &decl);
    rep.overlay(overlay_id, &overlay);
    rep.add(
        &s.observer,
        b"/src/main.cpp",
        Some(&s),
        Some(MapShard::Read { status: Status::Ok, id: pre_id }),
    );
    assert_eq!(rep.verdict(), RunVerdict::Verified);
    assert!(rep.has_unwitnessed_patterns());
    let p = rep.patterns();
    assert_eq!(p.accepted, 1);
    assert_eq!(p.observers, 1);
    assert_eq!(p.pairs, 1);
    assert_eq!(p.sites, 3);
    assert_eq!(p.unwitnessed.len(), 1, "only middle site 1 is unwitnessed");
    assert_eq!(p.unwitnessed[0].index, 1);
    assert_eq!(p.unwitnessed[0].key, d(0x42));
    assert_eq!(p.unwitnessed[0].file, b"/src/pat.h");
    assert_eq!(p.unwitnessed[0].name, "acme::three_sites");

    // Verify JSON and text format (§3.3, SF4).
    assert_eq!(p.notes.len(), 1);
    assert_eq!(p.notes[0].key, d(0x42));
    assert_eq!(p.notes[0].observers, 1);
    assert_eq!(p.notes[0].sites, 3);
    let json = slip_model::json::write_pretty(&rep.to_json()).expect("json");
    assert!(json.contains("\"patterns\""), "{json}");
    assert!(json.contains("\"notes\""), "{json}");
    assert!(json.contains("\"unwitnessed\""), "{json}");
    assert!(json.contains("\"acme::three_sites\""), "{json}");
    let txt = rep.to_text();
    assert!(
        txt.contains("pattern differences accepted 1 in 1 observers, sites 3, unwitnessed 1"),
        "{txt}"
    );
    assert!(
        txt.contains(
            "note: pattern_accepted: acme::three_sites @ /src/pat.h (1 observer(s), 3 site(s))"
        ),
        "{txt}"
    );
    assert!(txt.contains("unwitnessed pattern: acme::three_sites #1 @ /src/pat.h"), "{txt}");

    // Conclude -> VerifiedWithResidue, gated by `--allow-residue`.
    let facts = Facts {
        set: &set,
        selected: 1,
        report: Some(&rep),
        allow_unparsed: false,
        scan: Scan::NotApplicable,
    };
    let c = conclude(&facts, Some(&overlay));
    assert_eq!(c.state, ResultState::VerifiedWithResidue);
    assert_eq!(c.unwitnessed_patterns, p.unwitnessed);

    let res = TransformResult {
        scheme: 1,
        plan: set.plan,
        round: set.round,
        transform: set.transform,
        edits: set_id,
        declared: Some(d(2)),
        overlay: Some(overlay_id),
        state: c.state,
        partial: false,
        allow_unparsed: false,
        verdict: c.verdict,
        tally: c.tally,
        agreement: c.agreement.clone(),
        unused: c.unused.clone(),
        spellings: c.spellings.clone(),
        residue: Vec::new(),
        exempt: Vec::new(),
        tokens: c.tokens.clone(),
        unwitnessed_patterns: c.unwitnessed_patterns.clone(),
        run_reasons: Vec::new(),
        limits: Vec::new(),
    };
    res.validate().expect("v4 result with unwitnessed_patterns validates");
    assert!(
        !permits(&res, &set, Allow::default()),
        "unwitnessed pattern must NOT permit without --allow-residue"
    );
    assert!(
        permits(&res, &set, Allow { residue: true, ..Allow::default() }),
        "unwitnessed pattern MUST permit with --allow-residue"
    );

    // Tampering `state = Verified` with non-empty `unwitnessed_patterns` fails both validate & permits.
    let mut tampered = res.clone();
    tampered.state = ResultState::Verified;
    assert!(tampered.validate().is_err());
    assert!(!permits(&tampered, &set, Allow { residue: true, ..Allow::default() }));
}

/// WP-189: an `Unverifiable` shard's relaxed section is checked, NOT folded
/// into the run's witness table (matches `rule_use` and `spellings`).
#[test]
fn wp189_unverifiable_shard_does_not_witness_pattern() {
    let decl = make_declared(vec![ns_rule()]);
    let ns_use = vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }];
    let acc0 = Accepted {
        class: GroupClass::Declared,
        key: d(0x10),
        file: b"/src/hdr.h".to_vec(),
        name: "acme::pat".to_owned(),
        relaxed: d(0x76),
        pattern: d(0x77),
        changed: vec![ChangedSite { index: 0, rows: 0, flags: CHANGED_EXPOSED }],
        strings: 0,
        texts: Vec::new(),
        gaps: Vec::new(),
        entity: None,
    };
    let acc1 = Accepted {
        changed: vec![ChangedSite { index: 0, rows: 5, flags: CHANGED_EXPOSED }],
        ..acc0.clone()
    };

    let (mut h, mut s0, p0) = verify_shard_with_relaxed(&decl, ns_use.clone(), Some(vec![acc0]));
    let (_, mut s1, p1) = verify_shard_with_relaxed(&decl, ns_use, Some(vec![acc1]));
    h.plan_observers = 2;
    s0.observer = d(0xB0);
    s1.observer = d(0xB1);
    s1.verdict.as_mut().unwrap().kind = VerdictKind::Unverifiable;
    s1.verdict.as_mut().unwrap().reason = "test unverifiable".to_owned();

    let mut rep = Report::new(h, &decl);
    rep.add_at(
        0,
        &s0.observer,
        b"/src/a.cpp",
        Some(&s0),
        Some(MapShard::Read { status: Status::Ok, id: p0 }),
    );
    rep.add_at(
        1,
        &s1.observer,
        b"/src/b.cpp",
        Some(&s1),
        Some(MapShard::Read { status: Status::Ok, id: p1 }),
    );
    assert!(rep.has_unwitnessed_patterns(), "Unverifiable shard must not witness site");
    assert_eq!(rep.patterns().unwitnessed.len(), 1);
}

/// WP-189 SF4: every accepted G-pat pattern key emits a per-key `pattern_accepted`
/// note — all keys appear in JSON `"patterns"."notes"`, while text prints at
/// most 100 `note: pattern_accepted:` lines followed by `... more (see the report)`.
#[test]
fn wp189_sf4_pattern_accepted_notes_cap_text_and_keep_all_json() {
    let decl = make_declared(vec![ns_rule()]);
    let ns_use = vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }];
    let mut accepted = Vec::new();
    for i in 0u8..105 {
        let mut key_bytes = [0u8; 32];
        key_bytes[0] = 0x50;
        key_bytes[31] = i;
        let mut pat_bytes = [0u8; 32];
        pat_bytes[0] = 0x60;
        pat_bytes[31] = i;
        accepted.push(Accepted {
            class: GroupClass::Declared,
            key: Digest(key_bytes),
            file: format!("/src/hdr_{i:03}.h").into_bytes(),
            name: format!("acme::pat_{i:03}"),
            relaxed: Digest(pat_bytes),
            pattern: Digest(pat_bytes),
            changed: vec![ChangedSite { index: 0, rows: 1, flags: CHANGED_EXPOSED }],
            strings: 0,
            texts: Vec::new(),
            gaps: Vec::new(),
            entity: None,
        });
    }
    let (h, s, pre_id) = verify_shard_with_relaxed(&decl, ns_use, Some(accepted));
    let mut rep = Report::new(h, &decl);
    rep.add(
        &s.observer,
        b"/src/a.cpp",
        Some(&s),
        Some(MapShard::Read { status: Status::Ok, id: pre_id }),
    );
    assert_eq!(rep.verdict(), RunVerdict::Verified);
    let p = rep.patterns();
    assert_eq!(p.accepted, 105);
    assert_eq!(p.notes.len(), 105);
    let json = slip_model::json::write_pretty(&rep.to_json()).expect("json");
    assert!(json.contains("\"acme::pat_000\""), "{json}");
    assert!(json.contains("\"acme::pat_104\""), "all 105 notes must be in JSON: {json}");
    let txt = rep.to_text();
    let note_lines = txt
        .lines()
        .filter(|l| {
            l.starts_with("note: pattern_accepted:") && !l.contains("more (see the report)")
        })
        .count();
    assert_eq!(note_lines, 100, "text must cap per-key pattern_accepted notes at 100:\n{txt}");
    assert!(
        txt.contains("note: pattern_accepted: 5 more (see the report)"),
        "overflow line missing:\n{txt}"
    );
}

/// PR #61 re-check c, SF-C1 (`spec/verify.md` §7.1, `spec/model.md` §8.11):
/// a reader honours an `Accepted` record whose changed sites all lack
/// `CHANGED_EXPOSED` (bit 0): it is folded and counted, but its key gets no
/// `pattern_accepted` note, in the structured report, the JSON or the text.
/// A key with one exposed site in the same run does get its note. No
/// producer writes such a record since WP-189's interims were retired at
/// Kiln pin `fba458ceb`; the rule is the reader's (mutant R4: `run.rs`
/// ignoring bit 0 gives the unexposed key a note).
#[test]
fn sf_c1_changed_sites_without_the_exposed_bit_get_no_pattern_accepted_note() {
    let decl = make_declared(vec![ns_rule()]);
    let ns_use = vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }];
    let record = |tag: u8, name: &str, flags: u64| {
        let mut key_bytes = [0u8; 32];
        key_bytes[0] = 0x52;
        key_bytes[31] = tag;
        let mut pat_bytes = [0u8; 32];
        pat_bytes[0] = 0x62;
        pat_bytes[31] = tag;
        Accepted {
            class: GroupClass::Declared,
            key: Digest(key_bytes),
            file: b"/src/hdr.h".to_vec(),
            name: name.to_owned(),
            relaxed: Digest(pat_bytes),
            pattern: Digest(pat_bytes),
            changed: vec![
                ChangedSite { index: 0, rows: 1, flags },
                ChangedSite { index: 1, rows: 1, flags },
            ],
            strings: 0,
            texts: Vec::new(),
            gaps: Vec::new(),
            entity: None,
        }
    };
    let accepted =
        vec![record(1, "acme::unexposed", 0), record(2, "acme::exposed", CHANGED_EXPOSED)];
    let (h, s, pre_id) = verify_shard_with_relaxed(&decl, ns_use, Some(accepted));
    let mut rep = Report::new(h, &decl);
    rep.add(
        &s.observer,
        b"/src/a.cpp",
        Some(&s),
        Some(MapShard::Read { status: Status::Ok, id: pre_id }),
    );
    assert_eq!(rep.verdict(), RunVerdict::Verified);
    let p = rep.patterns();
    assert_eq!(p.accepted, 2, "both records are folded: {p:?}");
    assert_eq!(p.sites, 4, "{p:?}");
    let notes: Vec<&str> = p.notes.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(notes, ["acme::exposed"], "no note for a key without bit 0: {p:?}");
    let json = slip_model::json::write_pretty(&rep.to_json()).expect("json");
    assert!(!json.contains("acme::unexposed"), "{json}");
    let txt = rep.to_text();
    assert!(
        txt.contains("note: pattern_accepted: acme::exposed @ /src/hdr.h"),
        "the exposed key's note:\n{txt}"
    );
    assert!(!txt.contains("acme::unexposed"), "no note for the unexposed key:\n{txt}");
}

#[test]
fn wp188_fold_strings_report_and_strict_strings() {
    use slip_model::formats::content_id;
    use slip_model::overlay::{Content, Overlay, OverlayFile, OverlaySpan};

    let decl_ns = make_declared(vec![ns_rule()]);
    let v1_overlay = Overlay {
        edits: d(0xaa),
        files: vec![OverlayFile {
            path: b"/src/a.h".to_vec(),
            pre: Content { size: 20, content: d(0x11) },
            post: Content { size: 20, content: d(0x22) },
            spans: Vec::new(),
        }],
        spellings: Vec::new(),
        heads: Vec::new(),
        spelling_roles: Vec::new(),
        residue: Vec::new(),
    };
    let v1_id = content_id(&v1_overlay.to_bytes()).unwrap();
    let mut v2_overlay = v1_overlay.clone();
    v2_overlay.files[0].spans =
        vec![OverlaySpan { pre_lo: 2, pre_hi: 10, post_lo: 2, post_hi: 10 }];
    let v2_id = content_id(&v2_overlay.to_bytes()).unwrap();

    let mut entry = accepted_entry(vec![], 2);
    entry.file = b"/src/a.h".to_vec();
    entry.name = "acme::check()".to_owned();

    // 1) OVLY v1 (no spans) with strings > 0 -> fold refuses the shard!
    let (h1, mut s1, p1) = verify_shard_with_relaxed(
        &decl_ns,
        vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }],
        Some(vec![entry.clone()]),
    );
    s1.binding.as_mut().unwrap().overlay = Some(v1_id);
    let mut rep_v1 = Report::new(h1, &decl_ns);
    rep_v1.overlay(v1_id, &v1_overlay);
    rep_v1.add(
        &s1.observer,
        b"/src/m.cpp",
        Some(&s1),
        Some(MapShard::Read { status: Status::Ok, id: p1 }),
    );
    assert_eq!(rep_v1.verdict(), RunVerdict::Incomplete);
    assert_eq!(state_count(&rep_v1, State::Failed), 1);

    // 2) OVLY v2 (with spans) + namespace rule -> Verified with strings note!
    let (h2, mut s2, p2) = verify_shard_with_relaxed(
        &decl_ns,
        vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }],
        Some(vec![entry.clone()]),
    );
    s2.binding.as_mut().unwrap().overlay = Some(v2_id);
    let mut rep_v2 = Report::new(h2.clone(), &decl_ns);
    rep_v2.overlay(v2_id, &v2_overlay);
    rep_v2.add(
        &s2.observer,
        b"/src/m.cpp",
        Some(&s2),
        Some(MapShard::Read { status: Status::Ok, id: p2 }),
    );
    assert_eq!(rep_v2.verdict(), RunVerdict::Verified);
    assert_eq!(rep_v2.strings_changed(), 1);
    assert_eq!(rep_v2.string_markers(), 2);
    let json = rep_v2.to_json();
    let strings_obj = json.get("strings").expect("strings JSON member");
    assert_eq!(strings_obj.get("changed").unwrap().as_u64(), Some(1));
    assert_eq!(strings_obj.get("markers").unwrap().as_u64(), Some(2));
    let listed = strings_obj.get("listed").unwrap().as_array().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].get("count").unwrap().as_u64(), Some(2));
    assert_eq!(listed[0].get("name").unwrap().as_str(), Some("acme::check()"));
    let text = rep_v2.to_text();
    assert!(
        text.contains("note: stringised argument changed /src/a.h acme::check() (2)\n"),
        "{text}"
    );

    // 3) Under `--strict-strings`: same shard becomes Mismatch / NotVerified
    //    with finding kind `strings_changed`.
    let mut rep_strict = Report::new(h2, &decl_ns);
    rep_strict.overlay(v2_id, &v2_overlay);
    rep_strict.strict_strings();
    rep_strict.add(
        &s2.observer,
        b"/src/m.cpp",
        Some(&s2),
        Some(MapShard::Read { status: Status::Ok, id: p2 }),
    );
    assert_eq!(rep_strict.verdict(), RunVerdict::NotVerified);
    assert_eq!(state_count(&rep_strict, State::Mismatch), 1);
    let sjson = rep_strict.to_json();
    let findings = sjson.get("findings").unwrap();
    assert_eq!(findings.get("total").unwrap().as_u64(), Some(1));
    let groups = findings.get("groups").unwrap().as_array().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].get("kind").unwrap().as_str(), Some("strings_changed"));
    let stext = rep_strict.to_text();
    assert!(stext.contains("finding strings_changed "), "{stext}");
    assert!(stext.contains("findings 1 total, 1 listed, 1 group(s)\n"), "{stext}");
}

/// WP-285 (C3): without a namespace rule, an `OVLY` v2 overlay with spans
/// and a shard whose step 2r accepted a changed string literal: the fold
/// keeps the observer `verified` and lists the string, the run's strict
/// verdict is `not_verified`, and the acceptance puts the observer and the
/// run `by_outcome` with the reason `strings_changed` (never strict). Under
/// a namespace rule the same shard stays strict (`wp188_fold_strings_report_and_strict_strings`).
#[test]
fn wp285_fold_strings_without_a_namespace_rule_are_by_outcome() {
    use slip_model::formats::content_id;
    use slip_model::overlay::{Content, Overlay, OverlayFile, OverlaySpan};
    use slip_verify::run::acceptance::{Reason, Tier};

    let overlay = Overlay {
        edits: d(0xaa),
        files: vec![OverlayFile {
            path: b"/src/a.h".to_vec(),
            pre: Content { size: 20, content: d(0x11) },
            post: Content { size: 20, content: d(0x22) },
            spans: vec![OverlaySpan { pre_lo: 2, pre_hi: 10, post_lo: 2, post_hi: 10 }],
        }],
        spellings: Vec::new(),
        heads: Vec::new(),
        spelling_roles: Vec::new(),
        residue: Vec::new(),
    };
    let ov_id = content_id(&overlay.to_bytes()).unwrap();
    let mut entry = accepted_entry(vec![], 2);
    entry.file = b"/src/a.h".to_vec();
    entry.name = "check()".to_owned();
    let fold = |decl: &Declared, uses: Vec<Use>| {
        let (h, mut s, p) = verify_shard_with_relaxed(decl, uses, Some(vec![entry.clone()]));
        s.binding.as_mut().unwrap().overlay = Some(ov_id);
        let mut rep = Report::new(h, decl);
        rep.overlay(ov_id, &overlay);
        rep.add(
            &s.observer,
            b"/src/m.cpp",
            Some(&s),
            Some(MapShard::Read { status: Status::Ok, id: p }),
        );
        rep
    };
    for decl in [make_declared(vec![]), make_declared(vec![class_rule()])] {
        let uses = if decl.rules().is_empty() {
            vec![]
        } else {
            vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }]
        };
        let rep = fold(&decl, uses);
        assert_eq!(state_count(&rep, State::Verified), 1);
        assert_eq!(rep.verdict(), RunVerdict::NotVerified);
        assert_eq!(rep.strings_changed(), 1);
        let a = rep.acceptance();
        assert_eq!(a.run, Tier::ByOutcome, "{}", a.tier_line());
        assert_eq!(a.counts(), [0, 1, 0]);
        assert_eq!(a.observers[0].tier, Tier::ByOutcome);
        assert_eq!(a.observers[0].reasons, vec![Reason::StringsChanged { n: 2 }]);
        assert!(a.reasons.is_empty(), "{:?}", a.reasons);
        assert_eq!(a.mismatch_by_outcome(), 0);
        let text = rep.strings_lines();
        assert!(
            text.contains("note: stringised argument changed /src/a.h check() (2)\n"),
            "{text}"
        );
        let json = slip_model::json::write_pretty(&a.to_json()).expect("json");
        assert!(json.contains("\"strings_changed\""), "{json}");
    }
    // Under a namespace rule the same shard is strict, as before.
    let decl_ns = make_declared(vec![ns_rule()]);
    let rep = fold(&decl_ns, vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }]);
    assert_eq!(rep.verdict(), RunVerdict::Verified);
    let a = rep.acceptance();
    assert_eq!(a.run, Tier::Strict);
    assert_eq!(a.observers[0].tier, Tier::Strict);
    assert!(a.observers[0].reasons.is_empty());
}

/// WP-285 (coordinator's decision on qualified names): a `mismatch`
/// observer whose shard counts a string site kept strict because a mark
/// is a qualified name (`verify.strings.qualified_name`) is not accepted
/// with exactly the reasons `finding` and `string_qualified_name`, the
/// latter counted apart (`sites`) in the text and the JSON. Under a
/// namespace rule the counter is not read: the reasons are the finding's
/// alone, as before.
#[test]
fn wp285_a_qualified_name_in_a_string_has_its_own_reason() {
    use slip_model::verdict::Finding;
    use slip_verify::run::STRING_QUALIFIED_COUNTER;
    use slip_verify::run::acceptance::{Reason, Tier};

    let fold = |decl: &Declared, uses: Vec<Use>| {
        let (h, mut s, p) = verify_shard_with_relaxed(decl, uses, None);
        for c in &mut s.counters {
            if c.name == "verify.findings" || c.name == "verify.findings.changed" {
                c.value = 1;
            }
        }
        s.counters.push(Counter { name: STRING_QUALIFIED_COUNTER.to_owned(), value: 1 });
        s.counters.sort_by(|a, b| a.name.cmp(&b.name));
        let v = s.verdict.as_mut().unwrap();
        v.kind = VerdictKind::Mismatch;
        v.total = 1;
        v.findings = vec![Finding {
            kind: FindingKind::Changed,
            key: Some(d(0x90)),
            file: b"/src/m.cpp".to_vec(),
            pre: Some(d(0x91)),
            post: Some(d(0x92)),
            name: "t()".to_owned(),
            location: None,
        }];
        s.validate().expect("valid shard");
        let mut rep = Report::new(h, decl);
        rep.add(
            &s.observer,
            b"/src/m.cpp",
            Some(&s),
            Some(MapShard::Read { status: Status::Ok, id: p }),
        );
        rep
    };
    let rep = fold(
        &make_declared(vec![class_rule()]),
        vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }],
    );
    assert_eq!(state_count(&rep, State::Mismatch), 1);
    let a = rep.acceptance();
    assert_eq!(a.run, Tier::NotAccepted, "{}", a.tier_line());
    assert_eq!(a.observers[0].tier, Tier::NotAccepted);
    assert_eq!(
        a.observers[0].reasons,
        vec![
            Reason::Finding { kind: FindingKind::Changed, n: 1 },
            Reason::StringQualifiedName { sites: 1 },
        ]
    );
    assert_eq!(a.observers[0].reasons[1].name(), "string_qualified_name");
    let text = rep.strings_lines();
    assert_eq!(text, "note: stringised qualified name refused: sites 1, observers 1\n");
    let json = slip_model::json::write_pretty(&rep.to_json()).expect("json");
    assert!(json.contains("\"string_qualified_name\": 1"), "{json}");
    let json = slip_model::json::write_pretty(&a.to_json()).expect("json");
    assert!(json.contains("\"string_qualified_name\""), "{json}");

    // Under a namespace rule: the finding alone.
    let rep = fold(
        &make_declared(vec![ns_rule()]),
        vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }],
    );
    let a = rep.acceptance();
    assert_eq!(a.observers[0].reasons, vec![Reason::Finding { kind: FindingKind::Changed, n: 1 }]);
    assert!(rep.strings_lines().is_empty());
}

#[test]
#[should_panic(expected = "Report::strict_strings after Report::add")]
fn wp188_strict_strings_after_add_panics() {
    let decl_ns = make_declared(vec![ns_rule()]);
    let (h, s, p) = verify_shard_with_relaxed(&decl_ns, vec![], None);
    let mut rep = Report::new(h, &decl_ns);
    rep.add(
        &s.observer,
        b"/src/m.cpp",
        Some(&s),
        Some(MapShard::Read { status: Status::Ok, id: p }),
    );
    rep.strict_strings();
}

/// WP-345: a failed attempt on the pre-image's side only can be accepted
/// when step 2r proved each holder's set changes (`spec/verify.md` §4
/// step 3). A holder that differs strictly keeps the attempt as a finding.
#[test]
fn step_2r_pairs_prove_a_one_sided_attempt_they_hold() {
    use slip_model::relaxed::AttemptFeed;
    let attempt = Unit { key: d(0xa0), digest: d(0xa1), flags: Unit::SUBSTITUTION_ATTEMPT };
    let pre_d = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10), u(3, 0x30)]);
    let post_d = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11), u(3, 0x31)]);
    let pre_v = group(GroupClass::Derived, b"/a.h", vec![u(2, 0x20), attempt]);
    let post_v = group(GroupClass::Derived, b"/a.h", vec![u(2, 0x21)]);
    let e_pre = SetElem { ref_bytes: b"old".to_vec(), key: Some(d(0x50)), scoped: 2 };
    let e_post =
        SetElem { ref_bytes: b"new".to_vec(), key: Some(d(0x51)), scoped: SCOPED_EXISTING };
    let ru_pre = vec![
        relaxed_unit(
            GroupClass::Declared,
            1,
            0x10,
            b"sp-set",
            vec![set_site(false, 3, false, vec![e_pre.clone()])],
        ),
        relaxed_unit(
            GroupClass::Derived,
            2,
            0x20,
            b"sp-derived-set",
            vec![set_site(false, 3, false, vec![e_pre.clone()])],
        ),
    ];
    let ru_post = vec![
        relaxed_unit(
            GroupClass::Declared,
            1,
            0x11,
            b"sp-set",
            vec![set_site(false, 4, false, vec![e_pre.clone(), e_post.clone()])],
        ),
        relaxed_unit(
            GroupClass::Derived,
            2,
            0x21,
            b"sp-derived-set",
            vec![set_site(false, 4, false, vec![e_pre, e_post])],
        ),
    ];
    let run = |holders: Vec<u8>| {
        let feeds = [AttemptFeed {
            key: d(0xa0),
            digest: d(0xa1),
            holders: Ok(holders.into_iter().map(d).collect()),
            outers: Vec::new(),
        }];
        let cx = RelaxedContext {
            pre: &ru_pre,
            post: &ru_post,
            has_namespace_rule: true,
            pre_alternates: &[],
            namespace_rule_used: true,
            closed_world: None,
            claim_holds: &|_| false,
            pre_attempts: &feeds,
            post_attempts: &[],
        };
        compare_groups_relaxed(
            &[&pre_d, &pre_v],
            &[&post_d, &post_v],
            &Exemptions::none(),
            Some(&cx),
        )
        .expect("compare")
    };
    let attempt_finding = |c: &Comparison| {
        c.findings.iter().any(|f| f.kind == FindingKind::DerivedChanged && f.key == Some(d(0xa0)))
    };
    // Key 3 differs and has no relaxed unit: its own `changed` finding.
    let c = run(vec![1, 2]);
    assert_eq!(c.accepted.len(), 2);
    assert!(!attempt_finding(&c), "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_accepted, 1);
    let c = run(vec![1, 3]);
    assert!(attempt_finding(&c), "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_unproven, 1);
}

#[test]
fn wp526_both_images_must_prove_the_same_use_and_all_claims() {
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let pair = |kind, key: u8, payload: &[u8]| {
        let mut first = string_site(payload, vec![7]);
        first.kind = kind;
        vec![relaxed_unit(
            GroupClass::Declared,
            1,
            key,
            b"sp",
            vec![first, string_site(payload, vec![8])],
        )]
    };
    let files =
        slip_model::transform::Ownership { owned: vec![b"/a.h".to_vec()], readonly: vec![] };
    let compare_in = |closed_world, a, b, held| {
        let ru_pre = pair(a, 0x10, b"before");
        let ru_post = pair(b, 0x11, b"after");
        let cx = RelaxedContext {
            pre: &ru_pre,
            post: &ru_post,
            has_namespace_rule: true,
            pre_alternates: &[],
            namespace_rule_used: true,
            closed_world,
            claim_holds: &|id| id != 8 || held,
            pre_attempts: &[],
            post_attempts: &[],
        };
        compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).unwrap()
    };
    let never = SiteKind::UnwitnessedString;
    let witnessed = SiteKind::DeferredString;
    let compare = |a, b, held| compare_in(None, a, b, held);
    // The deferred site is recorded for the run's witness fold (§9.3), the
    // site beside it, which its own stream decays, only counted.
    for (premise, owned) in [(None, 0), (Some(&files), CHANGED_OWNED)] {
        for (kind, rows) in [(never, 0), (witnessed, 1)] {
            let ok = compare_in(premise, kind, kind, true);
            assert_eq!(ok.accepted[0].strings, 2);
            assert_eq!(
                ok.accepted[0].changed,
                [ChangedSite { index: 0, rows, flags: CHANGED_STRING | owned }]
            );
            assert_eq!(ok.relaxed_stats.patterns, 0);
            assert_eq!(ok.relaxed_stats.deferred_strings, 1);
            assert_eq!(ok.relaxed_stats.unwitnessed_strings, 1 - rows);
        }
        let known = compare_in(premise, SiteKind::String, SiteKind::String, true);
        assert_eq!(known.accepted[0].strings, 2);
        assert!(known.accepted[0].changed.is_empty());
    }
    for cmp in [
        compare(never, witnessed, true),
        compare(witnessed, never, true),
        compare(never, SiteKind::String, true),
        compare(never, never, false),
    ] {
        assert_eq!(cmp.findings.len(), 1);
        assert!(cmp.accepted.is_empty());
        assert_eq!(cmp.relaxed_stats.deferred_strings, 0);
        assert_eq!(cmp.relaxed_stats.unwitnessed_strings, 0);
    }
}

#[test]
fn wp526_unwitnessed_counts_stay_with_their_command_and_match_the_sites() {
    use slip_model::formats::content_id;
    use slip_model::overlay::{Content, Overlay, OverlayFile, OverlaySpan};
    use slip_verify::run::{DEFERRED_STRINGS, UNWITNESSED_STRINGS};
    let decl = make_declared(vec![ns_rule()]);
    let overlay = Overlay {
        edits: d(0xaa),
        files: vec![OverlayFile {
            path: b"/src/a.h".to_vec(),
            pre: Content { size: 20, content: d(0x11) },
            post: Content { size: 20, content: d(0x22) },
            spans: vec![OverlaySpan { pre_lo: 2, pre_hi: 10, post_lo: 2, post_hi: 10 }],
        }],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    let id = content_id(&overlay.to_bytes()).unwrap();
    let (mut h, mut s, pre) = verify_shard_with_relaxed(
        &decl,
        vec![Use { rule: 0, via: 1, direct: 0, kept_via: 0 }],
        None,
    );
    h.plan_observers = 2;
    s.binding.as_mut().unwrap().overlay = Some(id);
    // Two patterns, `f` and `g`, with one deferred string each. The command
    // at 1 instantiates both, the one at 0 those of `rows`.
    let entries = |rows: [u64; 2]| {
        let mut out = Vec::new();
        for (key, rows) in [(0x90, rows[0]), (0x91, rows[1])] {
            let site = ChangedSite { index: 0, rows, flags: CHANGED_STRING };
            let mut e = accepted_entry(vec![site], 1);
            e.key = d(key);
            e.pattern =
                pattern_digest(GroupClass::Declared, &d(key), &frame_digest(b"sp", b""), &[]);
            e.name = if key == 0x90 { "f<T>" } else { "g<T>" }.to_owned();
            out.push(e);
        }
        out
    };
    let report_of = |others: [u64; 2], rows: [u64; 2], count, unwitnessed| {
        let mut rep = Report::new(h.clone(), &decl);
        rep.overlay(id, &overlay);
        let not_seen = others.iter().filter(|&&r| r == 0).count() as u64;
        for (index, who, rows, count, n) in
            [(1, 2, others, 2, not_seen), (0, 1, rows, count, unwitnessed)]
        {
            let mut shard = s.clone();
            shard.observer = d(who);
            shard.relaxed = Some(entries(rows));
            for (name, value) in [(DEFERRED_STRINGS, count), (UNWITNESSED_STRINGS, n)] {
                if value > 0 {
                    shard.counters.push(Counter { name: name.to_owned(), value });
                }
            }
            shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
            shard.validate().unwrap();
            rep.add_at(
                index,
                &shard.observer,
                b"/src/m.cpp",
                Some(&shard),
                Some(MapShard::Read { status: Status::Ok, id: pre }),
            );
        }
        rep
    };
    let ok = report_of([1, 1], [1, 0], 2, 1);
    assert_eq!(ok.verdict(), RunVerdict::Verified);
    // The witness is one of the run, as for a set site: the other command
    // instantiates `g`, so nothing is left.
    assert!(ok.patterns().unwitnessed.is_empty());
    // No command instantiates `g`: residue for it alone.
    let left = report_of([1, 0], [1, 0], 2, 1);
    let names: Vec<_> = left.unwitnessed_patterns().into_iter().map(|u| u.name).collect();
    assert_eq!(names, ["g<T>"]);
    assert_eq!(left.patterns().sites, 4);
    assert!(left.patterns().notes.is_empty(), "a string site is no lookup set");
    assert!(left.to_text().contains("  unwitnessed pattern: g<T> #0 @ /src/a.h"));
    let text = ok.to_text();
    assert_eq!(text.matches("observer deferred to instantiations").count(), 2, "{text}");
    assert_eq!(text.matches("accepted with no instantiation observed").count(), 1, "{text}");
    let json = ok.to_json();
    let rows = json.get("strings").unwrap().get("deferred").unwrap().as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for (row, index, n) in [(&rows[0], 0, 1), (&rows[1], 1, 0)] {
        assert_eq!(row.get("index").unwrap().as_u64(), Some(index));
        assert_eq!(row.get("count").unwrap().as_u64(), Some(2));
        assert_eq!(row.get("unwitnessed").unwrap().as_u64(), Some(n));
    }
    // A count that says something else than the sites is not believed.
    for (count, unwitnessed) in [(1, 1), (3, 1), (2, 0), (2, 2), (0, 0)] {
        let bad = report_of([1, 1], [1, 0], count, unwitnessed);
        assert_eq!(bad.verdict(), RunVerdict::Incomplete);
        assert!(
            bad.error_lines().contains("deferred string counts differ from the recorded sites"),
            "{}",
            bad.error_lines()
        );
    }
}

/// One declared row whose sites are given for each image, with the closed-world
/// premise off: what step 2r leaves, and its counters.
fn declared_row(
    sites: (&[RelaxedSite], &[RelaxedSite]),
    streams: (&[u8], &[u8]),
) -> (Vec<Digest>, RelaxedStats) {
    let cmp = compared_row(sites, streams);
    // Whatever step 2r says of the row, it stays a finding.
    assert!(cmp.accepted.is_empty());
    assert_eq!(cmp.findings.iter().map(|f| f.kind).collect::<Vec<_>>(), [FindingKind::Changed]);
    let kind = verdict(cmp.clone(), d(0x70), d(0x71), 10).kind;
    assert_eq!(kind, VerdictKind::Mismatch);
    (cmp.sets_only, cmp.relaxed_stats)
}

/// The comparison of [`declared_row`].
fn compared_row(
    (pre, post): (&[RelaxedSite], &[RelaxedSite]),
    streams: (&[u8], &[u8]),
) -> Comparison {
    let class = GroupClass::Declared;
    let relaxed_pre = [relaxed_unit(class, 1, 0x10, streams.0, pre.to_vec())];
    let relaxed_post = [relaxed_unit(class, 1, 0x11, streams.1, post.to_vec())];
    compared_units((&relaxed_pre, &relaxed_post))
}

/// The comparison of one declared unit, with these relaxed units.
fn compared_units((pre, post): (&[RelaxedUnit], &[RelaxedUnit])) -> Comparison {
    let class = GroupClass::Declared;
    let before = group(class, b"/a.h", vec![u(1, 0x10)]);
    let after = group(class, b"/a.h", vec![u(1, 0x11)]);
    let cx = RelaxedContext {
        pre,
        post,
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &|_| true,
        pre_attempts: &[],
        post_attempts: &[],
    };
    compare_groups_relaxed(&[&before], &[&after], &Exemptions::none(), Some(&cx)).unwrap()
}

/// An element whose class never passes: a declaration of the destination.
fn stayer(name: &[u8], key: Option<u8>) -> SetElem {
    SetElem { ref_bytes: name.to_vec(), key: key.map(d), scoped: SCOPED_STAYER }
}

fn set_of(elems: &[SetElem]) -> RelaxedSite {
    set_site(false, 0, false, elems.to_vec())
}

/// WP-875: a row that only the classes of the elements refuse is marked, and
/// stays `changed`.
#[test]
fn a_row_that_only_the_classes_refuse_is_marked() {
    let (a, b) = (stayer(b"a", Some(0x51)), stayer(b"b", Some(0x52)));
    let with = |elems: &[SetElem]| vec![set_of(elems)];
    let marked = RelaxedStats { refused: 1, sets_only: 1, ..RelaxedStats::default() };
    let (one, two) = (with(std::slice::from_ref(&a)), with(&[a.clone(), b.clone()]));
    let same = (&b"sp"[..], &b"sp"[..]);
    let gained = RelaxedStats { gained: 1, ..marked };
    assert_eq!(declared_row((&one, &two), same), (vec![d(1)], gained));
    let lost = RelaxedStats { lost: 1, ..marked };
    assert_eq!(declared_row((&two, &one), same), (vec![d(1)], lost));
    let both = RelaxedStats { gained: 1, lost: 1, ..marked };
    assert_eq!(declared_row((&one, &with(&[b])), same), (vec![d(1)], both));
    // Two sets that differ, one with each, in both orders.
    let (gains, loses) = ([one[0].clone(), two[0].clone()], [two[0].clone(), one[0].clone()]);
    assert_eq!(declared_row((&gains, &loses), same), (vec![d(1)], both));
    assert_eq!(declared_row((&loses, &gains), same), (vec![d(1)], both));
    // An element without a key can be told only by the comparison.
    let keyless = with(&[a, stayer(b"local", None)]);
    assert_eq!(declared_row((&one, &keyless), same), (vec![d(1)], gained));
}

/// WP-973: the callee of a call that found one set, bare in one image and with a path in the
/// other, is marked in both directions. The declaration of a set without a key, two sets, two
/// paths, a form in one image alone and a set that has to stay refuse.
#[test]
fn a_callee_is_marked_only_with_one_set_and_two_forms() {
    let (a, b) = (stayer(b"a", Some(0x51)), stayer(b"b", Some(0x52)));
    let picks = CallPicks { rows: d(3), sole: false };
    let form = |elems: &[SetElem], path: bool, spelling: u8| RelaxedSite {
        call: Some(CallForm { path, spelling: d(spelling), picks }),
        ..set_of(elems)
    };
    let one = std::slice::from_ref(&a);
    let (bare, path) = (form(one, false, 1), form(one, true, 2));
    let same = (&b"sp"[..], &b"sp"[..]);
    let row = |pre: &RelaxedSite, post: &RelaxedSite| {
        declared_row((std::slice::from_ref(pre), std::slice::from_ref(post)), same)
    };
    let marked = RelaxedStats { refused: 1, sets_only: 1, ..RelaxedStats::default() };
    let lost = RelaxedStats { lost: 1, ..marked };
    assert_eq!(row(&bare, &path), (vec![d(1)], lost));
    let gained = RelaxedStats { gained: 1, ..marked };
    assert_eq!(row(&path, &bare), (vec![d(1)], gained));

    let refused = (vec![], RelaxedStats { refused: 1, refused_site: 1, ..RelaxedStats::default() });
    let two = [a.clone(), b.clone()];
    let keyless = [stayer(b"a", None)];
    for (pre, post) in [
        (bare.clone(), form(&two, true, 2)),
        (form(&two, false, 1), path.clone()),
        (bare.clone(), form(std::slice::from_ref(&b), true, 2)),
        (form(&[], false, 1), form(&[], true, 2)),
        (form(&keyless, false, 1), form(&keyless, true, 2)),
        (path.clone(), form(one, true, 3)),
        (path.clone(), form(&two, true, 2)),
        (bare.clone(), form(one, false, 3)),
        (set_of(one), path.clone()),
        (bare.clone(), set_of(one)),
    ] {
        assert_eq!(row(&pre, &post), refused, "{pre:?} {post:?}");
        assert_eq!(row(&post, &pre), refused, "{post:?} {pre:?}");
    }
    let mut keep = path;
    keep.keep = true;
    let kept = RelaxedStats { refused: 1, refused_keep: 1, ..RelaxedStats::default() };
    assert_eq!(row(&bare, &keep), (vec![], kept));
}

/// WP-1038: what the instantiations selected is a part of the callee. It has to be the same in
/// both images, or every one of them selects the only function of the set in both.
#[test]
fn wp1038_a_callee_is_marked_only_with_one_choice() {
    let one = [stayer(b"a", Some(0x51))];
    let form = |path: bool, rows: u8, sole: bool| {
        let picks = CallPicks { rows: d(rows), sole };
        let call = CallForm { path, spelling: d(1 + u8::from(path)), picks };
        RelaxedSite { call: Some(call), ..set_of(&one) }
    };
    let row = |pre: &RelaxedSite, post: &RelaxedSite| {
        let same = (&b"sp"[..], &b"sp"[..]);
        declared_row((std::slice::from_ref(pre), std::slice::from_ref(post)), same).0
    };
    for (pre, post) in
        [(form(false, 3, false), form(true, 3, false)), (form(false, 3, true), form(true, 4, true))]
    {
        assert_eq!(row(&pre, &post), vec![d(1)], "{pre:?} {post:?}");
        assert_eq!(row(&post, &pre), vec![d(1)], "{post:?} {pre:?}");
    }
    for (pre, post) in [
        (form(false, 3, false), form(true, 4, false)),
        (form(false, 3, true), form(true, 4, false)),
        (form(false, 3, false), form(true, 4, true)),
        (form(false, 3, true), form(false, 4, true)),
        (form(true, 3, true), form(true, 4, true)),
    ] {
        assert_eq!(row(&pre, &post), Vec::<Digest>::new(), "{pre:?} {post:?}");
        assert_eq!(row(&post, &pre), Vec::<Digest>::new(), "{post:?} {pre:?}");
    }
}

/// WP-1038: the rows of the plain callees are in the digest that a pair compares, unless a callee
/// has a path in one image alone. So a bare name that selects another function there is refused by
/// the digest, and [`wp1038_a_callee_is_marked_only_with_one_choice`] compares the rows else.
#[test]
fn wp1038_the_rows_of_a_bare_callee_are_in_the_digest() {
    let one = [stayer(b"a", Some(0x51))];
    let form = |path: bool, rows: u8| {
        let picks = CallPicks { rows: d(rows), sole: true };
        let call = CallForm { path, spelling: d(1 + u8::from(path)), picks };
        RelaxedSite { call: Some(call), ..set_of(&one) }
    };
    let row = |post: RelaxedSite, open: u8| {
        let class = GroupClass::Declared;
        let unit = |dig, sites| {
            let unit = relaxed_unit(class, 1, dig, b"sp", vec![sites]);
            RelaxedUnit { relaxed: d(dig), open: d(open.min(dig)), ..unit }
        };
        let [pre, post] = [[unit(0x10, form(false, 3))], [unit(0x11, post)]];
        compared_units((&pre, &post)).relaxed_stats
    };
    // The bare name is open to the arguments, and the path is not.
    let marked = RelaxedStats { refused: 1, sets_only: 1, lost: 1, ..RelaxedStats::default() };
    let digest = RelaxedStats { refused: 1, refused_digest: 1, ..RelaxedStats::default() };
    assert_eq!(row(form(true, 4), 9), marked);
    assert_eq!(row(form(false, 4), 9), digest);
    // What is no row of a callee differs.
    assert_eq!(row(form(true, 4), 0x20), digest);
}

/// WP-875: beside a set that only its classes refuse, a set that has to stay
/// as it is and a string whose claims do not hold refuse the row, in any order.
#[test]
fn keep_site_still_refuses() {
    let sets = [set_of(&[]), set_of(&[stayer(b"a", Some(0x51))])];
    let mut keep = sets.clone();
    for site in &mut keep {
        site.keep = true;
    }
    let strings = [string_site(b"x", vec![1]), string_site(b"y", vec![2])];
    let kept = RelaxedStats { refused: 1, refused_keep: 1, ..RelaxedStats::default() };
    let other = RelaxedStats { refused: 1, refused_site: 1, ..RelaxedStats::default() };
    for (refuses, stats) in [(keep, kept), (strings, other)] {
        let first = [0, 1].map(|i| vec![refuses[i].clone(), sets[i].clone()]);
        let last = [0, 1].map(|i| vec![sets[i].clone(), refuses[i].clone()]);
        for [pre, post] in [first, last] {
            assert_eq!(declared_row((&pre, &post), (b"sp", b"sp")), (vec![], stats));
        }
    }
    // A payload that is not the one of its elements.
    let mut unbound = sets.clone();
    unbound[1].elems.clear();
    assert_eq!(
        declared_row((&unbound[..1], &unbound[1..]), (b"sp", b"sp")),
        (vec![], other),
        "elements that the payload does not bind"
    );
}

/// WP-875: whatever differs outside of the sets, a selection included, refuses,
/// and so do another number of sites and an image without a relaxed unit.
#[test]
fn unequal_relaxed_still_refuses() {
    let (none, one) = (vec![set_of(&[])], vec![set_of(&[stayer(b"a", Some(0x51))])]);
    let stats = RelaxedStats { refused: 1, refused_digest: 1, ..RelaxedStats::default() };
    assert_eq!(declared_row((&none, &one), (b"sp", b"other")), (vec![], stats));
    let two = [one.clone(), one].concat();
    assert_eq!(declared_row((&none, &two), (b"sp", b"sp")), (vec![], stats));

    let class = GroupClass::Declared;
    let before = group(class, b"/a.h", vec![u(1, 0x10)]);
    let after = group(class, b"/a.h", vec![u(1, 0x11)]);
    let relaxed = [relaxed_unit(class, 1, 0x10, b"sp", none)];
    let cx = RelaxedContext {
        pre: &relaxed,
        post: &[],
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &|_| true,
        pre_attempts: &[],
        post_attempts: &[],
    };
    let cmp =
        compare_groups_relaxed(&[&before], &[&after], &Exemptions::none(), Some(&cx)).unwrap();
    assert_eq!(cmp.sets_only, []);
    let stats = RelaxedStats { refused_no_unit: 1, ..RelaxedStats::default() };
    assert_eq!(cmp.relaxed_stats, stats);
    // The same with the unit in the other image only.
    let relaxed = [relaxed_unit(class, 1, 0x11, b"sp", vec![set_of(&[])])];
    let cx = RelaxedContext { pre: &[], post: &relaxed, ..cx };
    let cmp =
        compare_groups_relaxed(&[&before], &[&after], &Exemptions::none(), Some(&cx)).unwrap();
    assert_eq!(cmp.relaxed_stats, stats);
    // Nothing was asked for, so nothing is missing.
    let cx = RelaxedContext { post: &[], ..cx };
    let cmp =
        compare_groups_relaxed(&[&before], &[&after], &Exemptions::none(), Some(&cx)).unwrap();
    assert_eq!(cmp.relaxed_stats, RelaxedStats::default());
}

/// WP-875: without a used namespace rule no set is compared relaxed, so no row
/// is marked. A derived row is never marked: it is a row that differs already.
#[test]
fn a_row_without_a_used_rule_and_a_derived_one_are_not_marked() {
    let sites = [vec![set_of(&[])], vec![set_of(&[stayer(b"a", Some(0x51))])]];
    for (class, rule, used, kind) in [
        (GroupClass::Declared, false, false, FindingKind::Changed),
        (GroupClass::Declared, true, false, FindingKind::Changed),
        (GroupClass::Derived, true, true, FindingKind::DerivedChanged),
    ] {
        let before = group(class, b"/a.h", vec![u(1, 0x10)]);
        let after = group(class, b"/a.h", vec![u(1, 0x11)]);
        let relaxed_pre = [relaxed_unit(class, 1, 0x10, b"sp", sites[0].clone())];
        let relaxed_post = [relaxed_unit(class, 1, 0x11, b"sp", sites[1].clone())];
        let cx = RelaxedContext {
            pre: &relaxed_pre,
            post: &relaxed_post,
            has_namespace_rule: rule,
            pre_alternates: &[],
            namespace_rule_used: used,
            closed_world: None,
            claim_holds: &|_| true,
            pre_attempts: &[],
            post_attempts: &[],
        };
        let cmp =
            compare_groups_relaxed(&[&before], &[&after], &Exemptions::none(), Some(&cx)).unwrap();
        assert_eq!(cmp.findings.iter().map(|f| f.kind).collect::<Vec<_>>(), [kind]);
        assert_eq!(cmp.sets_only, [], "{class:?} {rule} {used}");
        let stats = RelaxedStats { refused: 1, refused_site: 1, ..RelaxedStats::default() };
        assert_eq!(cmp.relaxed_stats, stats, "{class:?} {rule} {used}");
    }
}

/// WP-908: a derived pair is told apart by its relaxed digests. With equal ones only
/// what could be found differs. With unequal ones, another number of sites, no
/// relaxed unit in an image, a set that has to stay, an alternate, two units or no
/// context at all, something that was found may differ, and the key is listed. The
/// row is `derived_changed` in each case.
#[test]
fn a_derived_pair_with_unequal_relaxed_digests_found_something_else() {
    let class = GroupClass::Derived;
    let sites = [vec![set_of(&[])], vec![set_of(&[stayer(b"a", Some(0x51))])]];
    let pre_unit = relaxed_unit(class, 1, 0x10, b"sp", sites[0].clone());
    let post_unit = |stream, sites| vec![relaxed_unit(class, 1, 0x11, stream, sites)];
    let kept = |sites: &[RelaxedSite]| {
        sites.iter().map(|s| RelaxedSite { keep: true, ..s.clone() }).collect::<Vec<_>>()
    };
    let alternate = [Alternate {
        class,
        file: b"/a.h".to_vec(),
        written_key: d(1),
        written_digest: d(0x10),
        alt_key: d(0x78),
        alt_digest: d(0x79),
    }];
    let run = |pre_unit: RelaxedUnit, post: Vec<RelaxedUnit>, units, alternates, context| {
        let before = group(class, b"/a.h", vec![u(1, 0x10)]);
        let after = group(class, b"/a.h", units);
        let cx = RelaxedContext {
            pre: &[pre_unit],
            post: &post,
            has_namespace_rule: true,
            pre_alternates: alternates,
            namespace_rule_used: true,
            closed_world: None,
            claim_holds: &|_| true,
            pre_attempts: &[],
            post_attempts: &[],
        };
        let cx = Some(&cx).filter(|_| context);
        let cmp = compare_groups_relaxed(&[&before], &[&after], &Exemptions::none(), cx).unwrap();
        let kinds: Vec<_> = cmp.findings.iter().map(|f| f.kind).collect();
        assert_eq!(kinds, [FindingKind::DerivedChanged]);
        assert_eq!(cmp.relaxed_stats.found_differs, cmp.found_differs.len() as u64);
        let kind = verdict(cmp.clone(), d(0x70), d(0x71), 10).kind;
        assert_eq!(kind, VerdictKind::Mismatch);
        cmp.found_differs
    };
    let one = || vec![u(1, 0x11)];
    let more = [sites[1].clone(), sites[1].clone()].concat();
    let equal = post_unit(b"sp", sites[1].clone());
    assert_eq!(run(pre_unit.clone(), equal.clone(), one(), &[], true), []);
    let listed = [
        ("digest", pre_unit.clone(), post_unit(b"other", sites[1].clone()), one(), &[][..], true),
        ("sites", pre_unit.clone(), post_unit(b"sp", more), one(), &[], true),
        ("no unit", pre_unit.clone(), vec![], one(), &[], true),
        (
            "keep",
            relaxed_unit(class, 1, 0x10, b"sp", kept(&sites[0])),
            post_unit(b"sp", kept(&sites[1])),
            one(),
            &[],
            true,
        ),
        ("alternate", pre_unit.clone(), equal.clone(), one(), &alternate, true),
        ("two units", pre_unit.clone(), equal.clone(), vec![u(1, 0x11), u(1, 0x12)], &[], true),
        ("no context", pre_unit, equal, one(), &[], false),
    ];
    for (what, pre, post, units, alternates, context) in listed {
        assert_eq!(run(pre, post, units, alternates, context), [d(1)], "{what}");
    }
}

/// WP-876: the operators that a range-for could find. The elements would let the
/// set of an expression differ, by their class alone and with the main file. They
/// do not let the list differ. An equal list is a site like any other.
#[test]
fn statement_site_never_passes_by_class() {
    let same = (&b"sp"[..], &b"sp"[..]);
    let marked = RelaxedStats { refused: 1, sets_only: 1, gained: 1, ..RelaxedStats::default() };
    for scoped in [SCOPED_EXISTING, SCOPED_RULE] {
        let elem = [SetElem { ref_bytes: b"n".to_vec(), key: Some(d(0x51)), scoped }];
        let set = |elems: &[SetElem]| RelaxedSite { main: true, ..set_of(elems) };
        let list = |elems: &[SetElem]| RelaxedSite { kind: SiteKind::Statement, ..set(elems) };
        let accepted = |pre: &[RelaxedSite], post: &[RelaxedSite]| {
            let cmp = compared_row((pre, post), same);
            assert!(cmp.findings.is_empty() && cmp.sets_only.is_empty(), "{cmp:?}");
            let [accepted] = &cmp.accepted[..] else { panic!("{cmp:?}") };
            accepted.clone()
        };
        accepted(&[set(&[])], &[set(&elem)]);
        assert_eq!(declared_row((&[list(&[])], &[list(&elem)]), same), (vec![d(1)], marked));

        // Beside a set that passes: an equal list, which the row's pattern has,
        // and one that differs.
        let with = accepted(&[list(&elem), set(&[])], &[list(&elem), set(&elem)]);
        assert_eq!(with.changed.iter().map(|c| c.index).collect::<Vec<_>>(), [1]);
        let without = accepted(&[list(&[]), set(&[])], &[list(&[]), set(&elem)]);
        assert_ne!(with.pattern, without.pattern);
        let differs = ([list(&[]), set(&[])], [list(&elem), set(&elem)]);
        assert_eq!(declared_row((&differs.0, &differs.1), same), (vec![d(1)], marked));

        // The set of an expression is not the list of a statement.
        let other = RelaxedStats { refused: 1, refused_site: 1, ..RelaxedStats::default() };
        assert_eq!(declared_row((&[set(&[])], &[list(&elem)]), same), (vec![], other));
    }
}

/// An assertion of a class: its key, its relaxed stream, and the digests of its
/// operand units.
type Assertion<'a> = (u8, &'a [u8], &'a [u8]);

/// A class (key 1) that lists the assertions of `lists` in each image, each
/// with its relaxed stream and the digests of its operand units; what step 2r
/// leaves of it.
fn listed_assertions(lists: [&[Assertion<'_>]; 2]) -> Comparison {
    let sets = [vec![set_of(&[])], vec![set_of(&[stayer(b"a", Some(0x51))])]];
    let images = [0, 1].map(|i| {
        let (mut units, mut operands) = (vec![u(1, 0x10 + i as u8)], Vec::new());
        let sites = lists[i].iter().map(|a| RelaxedSite::member(d(a.0))).collect();
        let class = GroupClass::Declared;
        let mut relaxed = vec![relaxed_unit(class, 1, 0x10 + i as u8, b"class", sites)];
        for &(key, stream, of) in lists[i] {
            units.push(u(key, key));
            let parent = Key::operands_of(d(key)).id();
            let operand = |&o| Unit { key: parent, digest: d(o), flags: Unit::OPERAND };
            operands.extend(of.iter().map(operand));
            relaxed.push(relaxed_unit(class, key, key, stream, sets[i].clone()));
        }
        let groups = [group(class, b"/a.h", units), group(GroupClass::Derived, b"/a.h", operands)];
        (groups, relaxed)
    });
    let [(before, relaxed_pre), (after, relaxed_post)] = &images;
    let cx = RelaxedContext {
        pre: relaxed_pre,
        post: relaxed_post,
        has_namespace_rule: true,
        pre_alternates: &[],
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &|_| true,
        pre_attempts: &[],
        post_attempts: &[],
    };
    let [before, after] = [before, after].map(|g| g.iter().collect::<Vec<_>>());
    let cmp = compare_groups_relaxed(&before, &after, &Exemptions::none(), Some(&cx)).unwrap();
    // Nothing is accepted, and the class and each assertion keep their findings.
    assert!(cmp.accepted.is_empty());
    let mut kinds: Vec<_> = cmp.findings.iter().map(|f| (f.kind, f.key.unwrap().0[0])).collect();
    kinds.sort_unstable();
    let gone = |i: usize| {
        let other = lists[1 - i];
        lists[i].iter().map(|a| a.0).filter(move |k| other.iter().all(|o| o.0 != *k))
    };
    let mut want = vec![(FindingKind::Changed, 1)];
    want.extend(gone(0).map(|k| (FindingKind::Removed, k)));
    want.extend(gone(1).map(|k| (FindingKind::Added, k)));
    want.sort_unstable();
    assert_eq!(kinds, want);
    assert_eq!(verdict(cmp.clone(), d(0x70), d(0x71), 10).kind, VerdictKind::Mismatch);
    cmp
}

fn pair(gone: u8, new: u8) -> AssertionPair {
    AssertionPair { gone: d(gone), new: d(new), class: d(1) }
}

/// WP-877: each differing member site is a pair, and the class is marked. The
/// pair is not accepted, whatever the classes of its elements say.
#[test]
fn differing_member_sites_are_pairs() {
    let one = listed_assertions([&[(2, b"x", &[7])], &[(3, b"x", &[7])]]);
    assert_eq!((one.sets_only, one.assertion_pairs), (vec![d(1)], vec![pair(2, 3)]));
    let stats = RelaxedStats { refused: 1, sets_only: 1, gained: 1, ..RelaxedStats::default() };
    assert_eq!(one.relaxed_stats, RelaxedStats { assertion_pairs: 1, ..stats });
    let pre: &[Assertion<'_>] = &[(2, b"x", &[]), (4, b"y", &[])];
    let post: &[Assertion<'_>] = &[(3, b"x", &[]), (5, b"y", &[])];
    let two = listed_assertions([pre, post]);
    assert_eq!(two.assertion_pairs, [pair(2, 3), pair(4, 5)]);
    assert_eq!(two.relaxed_stats, RelaxedStats { assertion_pairs: 2, ..stats });
}

/// WP-877: of two member sites with one relaxed digest nothing says which is
/// which. The walk writes none; a record that has them is refused.
#[test]
fn alike_member_sites_stay_strict() {
    let pre: &[Assertion<'_>] = &[(2, b"x", &[]), (4, b"x", &[])];
    let post: &[Assertion<'_>] = &[(3, b"x", &[]), (5, b"x", &[])];
    let cmp = listed_assertions([pre, post]);
    assert_eq!((cmp.sets_only, cmp.assertion_pairs), (vec![], vec![]));
    let stats = RelaxedStats { refused: 1, refused_site: 1, ..RelaxedStats::default() };
    assert_eq!(cmp.relaxed_stats, RelaxedStats { pairs_refused_alike: 1, ..stats });
}

/// WP-877: a key that stands in both images is no assertion that changed its key.
#[test]
fn pair_needs_two_keys_of_one_image_each() {
    let pre: &[Assertion<'_>] = &[(2, b"x", &[]), (4, b"y", &[])];
    let post: &[Assertion<'_>] = &[(4, b"x", &[]), (2, b"y", &[])];
    let cmp = listed_assertions([pre, post]);
    assert_eq!((cmp.sets_only, cmp.assertion_pairs), (vec![], vec![]));
    let stats = RelaxedStats { refused: 1, refused_site: 1, ..RelaxedStats::default() };
    assert_eq!(cmp.relaxed_stats, RelaxedStats { pairs_refused_units: 1, ..stats });
}

/// WP-877: a name that only a type of the condition holds is in the operand
/// unit; one that differs there is no difference of a set.
#[test]
fn pair_needs_equal_operand_units() {
    let stats = RelaxedStats { refused: 1, refused_site: 1, ..RelaxedStats::default() };
    let stats = RelaxedStats { pairs_refused_operands: 1, ..stats };
    for (pre, post) in [(&[7][..], &[8][..]), (&[7], &[]), (&[], &[7]), (&[7, 8], &[7])] {
        let cmp = listed_assertions([&[(2, b"x", pre)], &[(3, b"x", post)]]);
        assert_eq!((cmp.sets_only, cmp.assertion_pairs), (vec![], vec![]));
        assert_eq!(cmp.relaxed_stats, stats, "{pre:?} {post:?}");
    }
}

/// WP-877: two assertions whose own relaxed digests differ are no pair, though
/// the sites of the class match.
#[test]
fn unequal_assertions_are_no_pair() {
    let stats = RelaxedStats { refused: 1, refused_site: 1, ..RelaxedStats::default() };
    let cmp = listed_assertions([&[(2, b"x", &[])], &[(3, b"y", &[])]]);
    assert_eq!((cmp.sets_only, cmp.assertion_pairs), (vec![], vec![]));
    assert_eq!(cmp.relaxed_stats, RelaxedStats { pairs_refused_step: 1, ..stats });
}

/// `spec/verify.md` §4 step 2r, `spec/model.md` §8.11: an accepted pair keeps the gap
/// of each changed literal of both images, the source's first. A literal with a gap on
/// one side only, and one whose payload is the same, add none.
#[test]
fn wp891_an_accepted_pair_keeps_the_gaps_of_its_literals() {
    let gap = |path: &[u8], offset| Some(Gap { path: path.to_vec(), offset });
    let site = |payload: &[u8], gap: &Option<Gap>| RelaxedSite {
        gap: gap.clone(),
        ..string_site(payload, vec![7])
    };
    let (high, low) = (gap(b"/z.h", 9), gap(b"/a.h", 40));
    let (high_post, low_post) = (gap(b"/z.h", 7), gap(b"/a.h", 44));
    let only = gap(b"/only.h", 1);
    let sites = |side: &[u8], gaps: [&Option<Gap>; 5]| {
        let mut sites: Vec<_> = gaps[..4].iter().map(|g| site(side, g)).collect();
        sites.push(site(b"same", gaps[4]));
        sites
    };
    let unit = |digest, sites| vec![relaxed_unit(GroupClass::Declared, 1, digest, b"sp", sites)];
    let ru_pre = unit(0x10, sites(b"a", [&high, &low, &only, &None, &only]));
    let ru_post = unit(0x11, sites(b"b", [&high_post, &low_post, &None, &only, &only]));
    let holds = |_: u64| true;
    let cx = RelaxedContext {
        pre: &ru_pre,
        post: &ru_post,
        has_namespace_rule: false,
        pre_alternates: &[],
        namespace_rule_used: false,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts: &[],
        post_attempts: &[],
    };
    let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
    let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
    let cmp = compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).unwrap();
    let [accepted] = cmp.accepted.as_slice() else { panic!("{:?}", cmp.findings) };
    assert_eq!((accepted.strings, accepted.texts.len()), (4, 4));
    let pairs: Vec<_> = accepted.gaps.iter().cloned().map(|(b, a)| (Some(b), Some(a))).collect();
    assert_eq!(pairs, [(low, low_post), (high, high_post)]);
}

/// WP-929 (`spec/verify.md` §4 step 2r): a printed name that has its white space
/// elsewhere in the image is refused, and nothing of the pair is accepted. With the same
/// white space it is accepted.
#[test]
fn wp929_a_literal_whose_white_space_moved_inside_the_name_is_refused() {
    let site = |payload: &[u8], spaces: &[(u64, u64)]| RelaxedSite {
        spaces: spaces.to_vec(),
        ..string_site(payload, vec![7])
    };
    let compared = |before: &[(u64, u64)], after: &[(u64, u64)]| {
        let unit =
            |digest, site| vec![relaxed_unit(GroupClass::Declared, 1, digest, b"sp", vec![site])];
        let (ru_pre, ru_post) = (unit(0x10, site(b"a", before)), unit(0x11, site(b"b", after)));
        let holds = |_: u64| true;
        let cx = RelaxedContext {
            pre: &ru_pre,
            post: &ru_post,
            has_namespace_rule: true,
            pre_alternates: &[],
            namespace_rule_used: true,
            closed_world: None,
            claim_holds: &holds,
            pre_attempts: &[],
            post_attempts: &[],
        };
        let pre = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x10)]);
        let post = group(GroupClass::Declared, b"/a.h", vec![u(1, 0x11)]);
        compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).unwrap()
    };
    for same in [&[][..], &[(0, 1)], &[(0, 0), (1, 1)]] {
        let cmp = compared(same, same);
        assert_eq!((cmp.accepted.len(), cmp.findings.len()), (1, 0), "{same:?}");
    }
    for (before, after) in
        [(&[(0, 1)][..], &[(0, 0)][..]), (&[(0, 1)], &[]), (&[], &[(0, 1)]), (&[(0, 1)], &[(1, 1)])]
    {
        let cmp = compared(before, after);
        assert_eq!((cmp.accepted.len(), cmp.findings.len()), (0, 1), "{before:?} {after:?}");
        let stats = RelaxedStats { refused: 1, refused_site: 1, ..RelaxedStats::default() };
        assert_eq!(cmp.relaxed_stats, stats, "{before:?} {after:?}");
    }
}
