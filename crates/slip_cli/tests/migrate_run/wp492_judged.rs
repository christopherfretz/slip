//! WP-492 R1: the reader that is accepted with one cleared nomination.
use super::*;
use slip_model::Shard;
use slip_model::verdict::{FindingKind, VerdictKind};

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
