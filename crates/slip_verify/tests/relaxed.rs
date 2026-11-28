//! Tests for step 2r (`spec/verify.md` §4 step 2r) and the fold's checks for
//! section 42 (`relaxed`, `spec/verify.md` §9.3; `m4-trusted-base-gaps.md`
//! §1.2, §1.3, §5.1; work package WP-187).

use slip_model::agreement::{Binding, RuleUse, Use};
use slip_model::declared::Declared;
use slip_model::digests::{Digests, Group, GroupClass, SCHEME, Unit, group_digest, tu_digest};
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::names::Names;
use slip_model::relaxed::{
    Accepted, ChangedSite, RelaxedSite, RelaxedUnit, SetElem, SiteKind, frame_digest,
    pattern_digest, payload_digest, relaxed_digest,
};
use slip_model::verdict::{FindingKind, Verdict, VerdictKind};
use slip_model::{Counter, Digest, Outcome, Phase, Shard, Status};
use slip_verify::compare::{
    CompareError, Exemptions, RelaxedContext, RelaxedStats, compare_groups_relaxed, verdict,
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

fn set_site(
    payload_bytes: &[u8],
    keep: bool,
    rows: u64,
    hider: bool,
    elems: Vec<SetElem>,
) -> RelaxedSite {
    RelaxedSite {
        kind: SiteKind::Set,
        payload: payload_digest(payload_bytes),
        keep,
        rows,
        hider,
        elems,
        marks: Vec::new(),
    }
}

fn string_site(payload_bytes: &[u8], marks: Vec<u64>) -> RelaxedSite {
    RelaxedSite {
        kind: SiteKind::String,
        payload: payload_digest(payload_bytes),
        keep: false,
        rows: 0,
        hider: false,
        elems: Vec::new(),
        marks,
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
        key: d(key),
        digest: d(dig),
        relaxed: relaxed_digest(sp, b"", b"sel"),
        frame: frame_digest(sp, b""),
        sites,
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
    let e_post = SetElem { ref_bytes: b"new".to_vec(), key: Some(d(0x51)), scoped: 2 };

    let ru_pre = vec![
        relaxed_unit(
            GroupClass::Declared,
            1,
            0x10,
            b"sp-set",
            vec![set_site(b"pre-set", false, 3, false, vec![e_pre])],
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
            vec![set_site(b"post-set", false, 4, false, vec![e_post])],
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
        namespace_rule_used: true,
        claim_holds: &holds,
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
        RelaxedStats { accepted: 2, patterns: 1, strings: 1, refused: 0 }
    );
    assert_eq!(cmp.accepted[0].class, GroupClass::Declared);
    assert_eq!(cmp.accepted[0].key, d(1));
    assert_eq!(cmp.accepted[0].changed, vec![ChangedSite { index: 0, rows: 4 }]);
    assert_eq!(cmp.accepted[0].strings, 0);
    assert_eq!(cmp.accepted[1].class, GroupClass::Derived);
    assert_eq!(cmp.accepted[1].key, d(2));
    assert!(cmp.accepted[1].changed.is_empty());
    assert_eq!(cmp.accepted[1].strings, 1);

    // `verdict` ignores `accepted`, producing `Verified`.
    let v = verdict(cmp, d(0xaa), d(0xbb), 10);
    assert_eq!(v.kind, VerdictKind::Verified);
    assert_eq!(v.total, 0);
}

/// Kills mutation: "Multiplicity two accepted in step 2r."
#[test]
fn step_2r_rejects_multiplicity_two() {
    let e_pre = SetElem { ref_bytes: b"old".to_vec(), key: Some(d(0x50)), scoped: 2 };
    let e_post = SetElem { ref_bytes: b"new".to_vec(), key: Some(d(0x51)), scoped: 2 };
    let ru_pre = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(b"pre", false, 1, false, vec![e_pre])],
    )];
    let ru_post = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(b"post", false, 1, false, vec![e_post])],
    )];
    let holds = |_: u64| true;
    let cx = RelaxedContext {
        pre: &ru_pre,
        post: &ru_post,
        has_namespace_rule: true,
        namespace_rule_used: true,
        claim_holds: &holds,
    };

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
        vec![set_site(b"pre", false, 1, false, vec![])],
    )];
    let ru_post_v = vec![relaxed_unit(
        GroupClass::Derived,
        1,
        0x11,
        b"sp",
        vec![set_site(b"post", false, 1, false, vec![])],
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
        vec![set_site(b"same", false, 1, false, vec![])],
    )];
    let ru_post = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(b"same", false, 1, false, vec![])],
    )];
    let cx = RelaxedContext {
        pre: &ru_pre,
        post: &ru_post,
        has_namespace_rule: true,
        namespace_rule_used: true,
        claim_holds: &holds,
    };
    let err = compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx))
        .expect_err("no site payload diff must be CompareError");
    assert!(matches!(err, CompareError::RelaxedNoSiteDiff { .. }), "{err:?}");

    // 2) `keep` site with differing payload -> refused.
    let ru_pre_k = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(b"a", true, 1, false, vec![])],
    )];
    let ru_post_k = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(b"b", true, 1, false, vec![])],
    )];
    let cmp_k = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &Exemptions::none(),
        Some(&RelaxedContext { pre: &ru_pre_k, post: &ru_post_k, ..cx }),
    )
    .unwrap();
    assert!(cmp_k.accepted.is_empty());
    assert_eq!(cmp_k.relaxed_stats.refused, 1);
}

#[test]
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
        vec![set_site(b"a", false, 1, true, vec![elem])], // hider on HAVING side
    )];
    let ru_post_h = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(b"b", false, 1, false, vec![])], // NO hider on LACKING side
    )];
    let cx = RelaxedContext {
        pre: &ru_pre_h,
        post: &ru_post_h,
        has_namespace_rule: true,
        namespace_rule_used: true,
        claim_holds: &holds,
    };
    let cmp_h = compare_groups_relaxed(&[&pre], &[&post], &Exemptions::none(), Some(&cx)).unwrap();
    assert!(cmp_h.accepted.is_empty(), "hider on having side must not pass");
    assert_eq!(cmp_h.relaxed_stats.refused, 1);

    // Flip hider to lacking side (post) -> passes!
    let ru_post_h2 = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(b"b", false, 1, true, vec![])],
    )];
    let cmp_h2 = compare_groups_relaxed(
        &[&pre],
        &[&post],
        &Exemptions::none(),
        Some(&RelaxedContext { pre: &ru_pre_h, post: &ru_post_h2, ..cx }),
    )
    .unwrap();
    assert_eq!(cmp_h2.accepted.len(), 1);

    // 4) Differing element in `created` -> refused even with `scoped == 2`.
    let created_elem = SetElem { ref_bytes: b"c".to_vec(), key: Some(d(0x77)), scoped: 2 };
    let ru_pre_c = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x10,
        b"sp",
        vec![set_site(b"a", false, 1, false, vec![])],
    )];
    let ru_post_c = vec![relaxed_unit(
        GroupClass::Declared,
        1,
        0x11,
        b"sp",
        vec![set_site(b"b", false, 1, false, vec![created_elem])],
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
        rule_use: has_rules.then_some(RuleUse { rules: rules_id, uses, kept: Vec::new() }),
        spellings: None,
        names: Some(Names { units: Vec::new(), notes: Vec::new() }),
        negatives: None,
        found: None,
        rebuilt_use: None,
        existing_use: None,
        ownership: has_rules.then_some(Vec::new()),
        token_use: None,
        watched_rows: None,
        relaxed,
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
        file: b"/src/a.h".to_vec(),
        name: "f<T>".to_owned(),
    }
}

/// Kills mutation: "The fold's check of `strings` dropped."
#[test]
fn fold_refuses_strings_without_namespace_rule_or_overlay_spans() {
    // 1) No rules at all, shard has strings > 0 -> fold refuses shard (Failed, Incomplete).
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
    assert!(json.contains("strings > 0") && json.contains("no namespace rule"), "{json}");

    // 2) Class rule only (no namespace rule), shard has strings > 0 -> refused.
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
    let entry_set = accepted_entry(vec![ChangedSite { index: 0, rows: 2 }], 0);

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
