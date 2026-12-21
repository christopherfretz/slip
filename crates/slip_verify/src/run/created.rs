//! Lookup is a run-wide property of a created import. Its declaration can
//! appear in many readers of a header even when only one uses the name.
use super::{BTreeMap, BTreeSet, Digest, How, Report, RuleUse, Shard, VerdictKind};

type Sightings = Vec<(u64, Vec<Digest>)>;

#[derive(Clone, Debug, Default)]
pub(super) struct Imports {
    /// Pending readers and the keys each of them actually consumed.
    /// None means a verified reader has already selected this declaration.
    readers: BTreeMap<(u64, Digest), Option<Sightings>>,
}

impl Report {
    /// Count the declaration once, and each shadow separately. All keys
    /// must belong to this run's declared set. Names are sampled,
    /// so an unlisted key also consumes an unlisted direct count.
    pub(super) fn check_imports(&self, u: &RuleUse) -> Result<(), String> {
        if u.created.is_empty() {
            return Ok(());
        }
        let mut seen = BTreeSet::new();
        let mut previous = None;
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
            let current = (row.rule, row.declaration);
            let first = previous.replace(current) != Some(current);
            for key in first.then_some(row.declaration).into_iter().chain([row.shadow]) {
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
        for group in u.created.chunk_by(|a, b| a.rule == b.rule && a.declaration == b.declaration) {
            let row = &group[0];
            let used = |key| verdict.used.binary_search(&key).is_ok();
            if !used(row.declaration) {
                continue;
            }
            let mut keys = vec![row.declaration];
            let mut resolved = false;
            for member in group.iter().filter(|r| used(r.shadow)) {
                resolved |= member.resolved;
                keys.push(member.shadow);
            }
            if keys.len() == 1 {
                continue;
            }
            let readers = self
                .imports
                .readers
                .entry((row.rule, row.declaration))
                .or_insert_with(|| Some(Vec::new()));
            let positions = if let Some(pending) = readers.as_mut() {
                pending.push((index, keys));
                if !resolved || !verified {
                    continue;
                }
                readers.take().unwrap()
            } else {
                vec![(index, keys)]
            };
            for (pos, keys) in positions {
                let at = (row.rule, pos);
                let Some(pair) = self.stale.get_mut(&at) else { continue };
                pair.stale.direct -= keys.len() as u64;
                for key in keys {
                    if let Some(i) = pair
                        .entities
                        .iter()
                        .position(|n| n.how == How::Direct && n.keyed && n.key == key)
                    {
                        pair.entities.remove(i);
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
