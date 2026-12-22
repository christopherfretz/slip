//! Lookup is a run-wide property of a created import. Its declaration can
//! appear in many readers of a header even when only one uses the name.
use super::{BTreeMap, BTreeSet, Digest, How, Report, RuleUse, Shard, VerdictKind};

#[derive(Clone, Debug, Default)]
pub(super) struct Imports {
    /// Plan positions still carrying the direct pair. Once a reader
    /// selects the import, later sightings can discharge it immediately.
    readers: BTreeMap<(u64, Digest, Digest), Option<Vec<u64>>>,
}

impl Report {
    /// A record must account for two distinct members of the reader's
    /// direct count, both in this run's declared set. Names are sampled,
    /// so an unlisted key also consumes an unlisted direct count.
    pub(super) fn check_imports(&self, u: &RuleUse) -> Result<(), String> {
        if u.created.is_empty() {
            return Ok(());
        }
        let mut seen = BTreeSet::new();
        let mut counts: BTreeMap<_, _> = u.uses.iter().map(|x| (x.rule, x.direct)).collect();
        // named_agrees has already validated these raw counts.
        for n in &u.named {
            if n.how == How::Direct {
                *counts.get_mut(&n.rule).ok_or("direct name has no rule")? -= 1;
            }
        }
        for row in &u.created {
            if !usize::try_from(row.rule)
                .ok()
                .and_then(|i| self.relaxed_fold.namespace_rules.get(i).copied())
                .unwrap_or(false)
            {
                return Err("created import without a namespace rule".into());
            }
            for key in [row.declaration, row.shadow] {
                if self.created.binary_search(&key).is_err() || !seen.insert((row.rule, key)) {
                    return Err("undeclared or repeated created import key".into());
                }
                let Some(count) = counts.get_mut(&row.rule) else {
                    return Err("created import with no rule use".into());
                };
                if !u
                    .named
                    .iter()
                    .any(|n| n.how == How::Direct && n.rule == row.rule && n.keyed && n.key == key)
                {
                    *count =
                        count.checked_sub(1).ok_or("created import absent from direct names")?;
                }
            }
        }
        Ok(())
    }

    /// A comparison must have actually consumed both additions. An
    /// unwaived mismatch cannot establish that the lookup was preserved.
    pub(super) fn fold_imports(&mut self, index: u64, u: &RuleUse, shard: &Shard) {
        let Some(verdict) = &shard.verdict else { return };
        let verified = verdict.kind == VerdictKind::Verified || shard.by_outcome.is_some();
        for row in &u.created {
            let keys = [row.declaration, row.shadow];
            if !keys.iter().all(|key| verdict.used.binary_search(key).is_ok()) {
                continue;
            }
            let readers = self
                .imports
                .readers
                .entry((row.rule, row.declaration, row.shadow))
                .or_insert_with(|| Some(Vec::new()));
            if let Some(pending) = readers.as_mut() {
                pending.push(index);
                if !row.resolved || !verified {
                    continue;
                }
            }
            let positions = readers.take().unwrap_or_else(|| vec![index]);
            for pos in positions {
                let at = (row.rule, pos);
                let Some(pair) = self.stale.get_mut(&at) else { continue };
                pair.stale.direct -= 2;
                for key in keys {
                    if let Some(i) = pair
                        .entities
                        .iter()
                        .position(|n| n.how == How::Direct && n.keyed && n.key == key)
                    {
                        pair.entities.remove(i);
                    } else if key == row.shadow {
                        // A shadow has no ownership row.
                        pair.rowless_more = pair.rowless_more.saturating_sub(1);
                    }
                }
                pair.entities_more =
                    pair.stale.direct + pair.stale.kept_via - pair.entities.len() as u64;
                if pair.stale.direct == 0 && pair.stale.kept_via == 0 {
                    self.stale.remove(&at);
                    self.stale_count -= 1;
                }
            }
        }
    }
}
