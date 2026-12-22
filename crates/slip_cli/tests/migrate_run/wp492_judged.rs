//! WP-492 R1 in the ownership-merge trial. Check the counted reader in
//! that very comparison, before the ownership pin changes the image.
use super::*;
use slip_model::verdict::{FindingKind, VerdictKind};
use slip_model::{Shard, Status};

fn read(root: &Path, summary: &Value) -> (Store, Digest, Shard) {
    let plan = Digest::from_hex(get_str(summary, "plan").unwrap()).unwrap();
    let reader = Digest::from_hex(get_str(unit(summary, "/a.cpp"), "observer").unwrap()).unwrap();
    let gate = rounds_of(summary)[3].get("publication").unwrap();
    let round = get_u64(gate, "verify_round").unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let bytes = store.read_shard(&plan, Phase::Verify, round, &reader).unwrap().unwrap();
    (store, plan, Shard::from_bytes(&bytes).unwrap())
}

pub(super) fn exact_pair(root: &Path, summary: &Value) {
    let (_, _, shard) = read(root, summary);
    clear_pair(shard, &root.join("src/a.cpp"));
}

/// The reader has one cleared nomination, written at line 2 of `file`,
/// and no other finding.
pub(crate) fn clear_pair(shard: Shard, file: &Path) {
    let clear = shard.counters.iter().find(|c| c.name == "verify.findings.nominations_clear");
    assert_eq!(clear.unwrap().value, 2);
    let v = shard.verdict.unwrap();
    assert_eq!(v.kind, VerdictKind::Mismatch);
    assert_eq!(v.total, 2);
    let tier = shard.by_outcome.expect("SHRD 49 on the judged reader");
    assert_eq!(tier.keys, 2);
    assert_eq!(tier.waived.len(), 1);
    let waiver = &tier.waived[0];
    assert_eq!(waiver.kind, "using_directive");
    assert_eq!(waiver.cause, "nomination/clear");
    assert_eq!(waiver.keys, 2);
    assert_eq!(tier.nominations.len(), 1);
    let pair = &tier.nominations[0];
    assert_ne!(pair.removed, pair.added);
    assert_eq!(v.findings.len(), 2);
    for (f, (kind, key)) in v
        .findings
        .iter()
        .zip([(FindingKind::Removed, pair.removed), (FindingKind::Added, pair.added)])
    {
        assert_eq!((f.kind, f.key), (kind, Some(key)));
    }
    assert_eq!(pair.sites.len(), 1);
    let site = &pair.sites[0];
    assert_eq!(site.file, file.as_os_str().as_bytes());
    assert_eq!((site.line, site.column), (2, 1));
}

#[test]
fn wp492_one_wrong_added_key_keeps_the_judged_reader_nomination_only() {
    use slip_verify::outcome::{Image, Refused, by_outcome_with_nominations};
    use slip_verify::run::{Header, MapShard, Report};

    let root = test_root("wp492-merge-key");
    let summary = judged_merge(&root, CLEAR, 0);
    let (store, plan, mut shard) = read(&root, &summary);
    let binding = shard.binding.unwrap();
    let bytes = store.read_shard(&plan, Phase::Map, binding.pre, &shard.observer).unwrap().unwrap();
    let (pre, pre_id) = Shard::from_bytes_with_id(&bytes).unwrap();
    assert_eq!((pre.observer, pre.phase, pre.round), (shard.observer, Phase::Map, binding.pre));
    assert_eq!(pre.outcome.status, Status::Ok);
    let map = MapShard::Read { status: pre.outcome.status, id: pre_id };
    let decl =
        Declared::from_bytes(&store.read_declared(&binding.declared).unwrap().unwrap()).unwrap();
    let id = binding.overlay.unwrap();
    let overlay =
        Overlay::from_bytes(&store.read_object(Object::Overlay, &id).unwrap().unwrap()).unwrap();
    let verdict = shard.verdict.as_ref().unwrap();
    assert_eq!(verdict.pre, pre_id);
    let header = Header {
        plan,
        round: shard.round,
        declared: binding.declared,
        rules: verdict.rules,
        image: vec![],
        limit: 100,
        locate: 100,
        plan_observers: 1,
        run: vec![],
    };
    let gate = |s: &Shard| {
        let mut report = Report::new(header.clone(), &decl);
        report.pre_round(binding.pre);
        report.overlay(id, &overlay);
        report.add(&s.observer, b"a.cpp", Some(s), Some(map));
        // One mismatch either way. A failed replay cannot stand for an
        // empty gate, and only the exact pair enters the outcome tier.
        assert_eq!(report.states(), [0, 0, 1, 0, 0, 0, 0], "{}", report.to_text());
        assert_eq!(
            report.verified_by_outcome(),
            s.by_outcome.iter().map(|_| s.observer).collect::<Vec<_>>()
        );
        let gate = report.migration_definite_rejections();
        assert!(gate.rejected.is_empty());
        gate.nomination_only
    };

    // The only two findings are direct. R1 needs no indeterminate key
    // facts or derived groups. Reproduce the actual tier before changing
    // one proposed key, keeping both findings and the Kiln answer fixed.
    let before = Image { keys: &[], groups: &[], counters: &pre.counters };
    let after = Image { keys: &[], groups: &[], counters: &shard.counters };
    let check = |pairs: &[_]| {
        by_outcome_with_nominations(&verdict.findings, &before, &after, 0, &[], pairs)
    };
    let tier = shard.by_outcome.as_ref().unwrap();
    let mut pairs = tier.nominations.clone();
    assert_eq!(check(&pairs).as_ref(), Ok(tier));
    assert!(gate(&shard).is_empty());
    pairs[0].added.0[0] ^= 1;
    let wrong = check(&pairs);
    assert_eq!(wrong, Err(Refused::Finding(FindingKind::Added)));
    // Keep the section and its required companion counter in sync, as
    // verify_job::tier_counters does on refusal.
    shard.by_outcome = wrong.ok();
    let count = shard.counters.iter_mut().find(|c| c.name == "verify.outcome.waived").unwrap();
    count.name = "verify.outcome.refused.r1".into();
    count.value = 1;
    shard.validate().unwrap();
    assert_eq!(gate(&shard), [shard.observer].into());
}
