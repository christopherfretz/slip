//! Carry only comparisons of the same proposal in the same context.
//! The harness file contains identities, never edits or authorization.
//! The reducer and the judge still run on every projected image.
use super::ledger::{Choice, Identities, Quality, WriteId};
use super::*;
use slip_model::hash::tagged_digest;
use slip_model::wire::Encoder;
use std::path::Path;

#[derive(Default)]
pub(super) struct Memory {
    imported: BTreeMap<Digest, Quality>,
    retried: BTreeSet<Choice>,
    retried_units: BTreeSet<Digest>,
    pub(super) skipped: BTreeSet<Site>,
}

impl Choice {
    fn fingerprint(&self) -> Digest {
        let mut e = Encoder::new();
        self.site.encode(&mut e);
        match self.write {
            WriteId::Base => {
                e.u8(0);
            }
            WriteId::Write(d) => {
                e.u8(1).digest(&d);
            }
        }
        e.digest(&self.ctx.0);
        if let Some(unit) = self.unit {
            e.digest(&unit);
        }
        tagged_digest("slip.ladder.refutation.v1", e.as_bytes())
    }
}

const VERSION: &str = "slip-ladder-ledger-v1";

impl Trace {
    fn quality(&self, choice: &Choice) -> Option<Quality> {
        self.ledger.refuted.get(choice).map(|r| r.quality).or_else(|| {
            if self.cursor.imported.is_empty() {
                None
            } else {
                self.cursor.imported.get(&choice.fingerprint()).copied()
            }
        })
    }

    fn import(&mut self, input: &Path) -> Result<()> {
        let contents = std::fs::read_to_string(input)
            .map_err(|e| Failure::Input(format!("ladder ledger {}: {e}", input.display())))?;
        let mut rows = contents.lines();
        let invalid = || Failure::Input(format!("invalid ladder ledger {}", input.display()));
        if rows.next() != Some(VERSION) {
            return Err(invalid());
        }
        for line in rows {
            let (key, q) = line.split_once(' ').ok_or_else(invalid)?;
            let id = Digest::from_hex(key).ok_or_else(invalid)?;
            let quality = match q {
                "vote" => Quality::Vote,
                "root" => Quality::Root,
                "follow" => Quality::Follow,
                _ => return Err(invalid()),
            };
            if self.cursor.imported.insert(id, quality).is_some() {
                return Err(invalid());
            }
        }
        Ok(())
    }

    fn export(&self, dir: &Path, map: u64) -> Result<()> {
        let mut rows = self.cursor.imported.clone();
        rows.extend(self.ledger.refuted.iter().map(|(c, r)| (c.fingerprint(), r.quality)));
        let mut text = format!("{VERSION}\n");
        for (key, quality) in rows {
            writeln!(text, "{key} {}", quality.name()).unwrap();
        }
        super::super::write_file_atomic(
            &dir.join(format!("ladder-ledger-{map}.txt")),
            text.as_bytes(),
        )
    }
}

impl Projection {
    pub fn read_ledger(
        &mut self,
        table: &Physical,
        live: &BTreeSet<Digest>,
        input: Option<&Path>,
        dir: Option<&Path>,
        map: u64,
    ) -> Result<()> {
        if let Some(input) = input {
            self.trace.import(input)?;
        }
        if let Some(dir) = dir {
            self.trace.export(dir, map)?;
        }
        if self.trace.terminal.is_some() {
            self.restore_best();
            return Ok(());
        }
        self.trace.ledger.audit.restore_decisions(
            &self.trace.decisions,
            &self.ladders,
            &mut self.trials,
            &mut self.exhausted_units,
        );
        self.trace.cursor.skipped.clear();
        if self.trace.ledger.refuted.is_empty() && self.trace.cursor.imported.is_empty() {
            return Ok(());
        }

        let ids = Identities::new(&self.ladders, table, live);
        let mut skip = Vec::new();
        for (at, l) in &self.ladders.sites {
            if l.number() == 0 || self.ladders.dropped.contains_key(at) {
                continue;
            }
            let count = l
                .rungs()
                .iter()
                .skip_while(|(_, r)| r != l.chosen())
                .take_while(|(_, r)| {
                    *r != Rung::Base
                        && self.trace.quality(&ids.choice(&self.ladders, at, r)).is_some()
                })
                .count();
            if count > 0 {
                skip.push((at.clone(), count));
            }
        }
        for (at, count) in skip {
            if self.ladders.sites[&at].unit.is_some() {
                self.ladders.undo(&at);
            } else {
                for _ in 0..count {
                    self.ladders.advance(&at);
                }
            }
            self.trace.cursor.skipped.insert(at);
        }
        Ok(())
    }

    pub(super) fn skipped_sites(&self) -> Value {
        Value::Array(self.trace.cursor.skipped.iter().map(blame::location).collect())
    }
}

impl Projection {
    /// A follow can retire a spelling but cannot justify a pin. Give all
    /// such sites their second comparison together. No retry is created
    /// merely because another site's context changed.
    pub(super) fn prepare_retries(
        &mut self,
        blame: &mut blame::Round,
        table: &Physical,
        live: &BTreeSet<Digest>,
    ) -> bool {
        let ids = Identities::new(&self.ladders, table, live);
        let mut retry = Vec::new();
        let mut blocked = BTreeSet::new();
        for at in blame.failures.keys() {
            let l = &self.ladders.sites[at];
            if l.number() != 0 && l.unit.is_none() {
                continue;
            }
            let current = ids.choice(&self.ladders, at, l.chosen());
            // An atomic group has only two possible selections. Its
            // original write is considered before an all-base projection.
            let mut offers = l
                .rungs()
                .iter()
                .filter(|(_, r)| *r != Rung::Base)
                .map(|(_, r)| (ids.choice(&self.ladders, at, r), r))
                .collect::<Vec<_>>();
            if l.unit.is_some() || offers.is_empty() {
                offers = vec![(current, l.chosen())];
            }
            for (choice, rung) in offers {
                match self.trace.quality(&choice) {
                    Some(Quality::Vote | Quality::Root) => continue,
                    Some(Quality::Follow) => {
                        if self.trace.cursor.retried.insert(choice) {
                            retry.push((at.clone(), rung.clone()));
                        }
                    }
                    None => {
                        if l.unit.is_none() && l.chosen() != rung {
                            retry.push((at.clone(), rung.clone()));
                        }
                    }
                }
                blocked.insert(at.clone());
                break;
            }
        }
        for at in blocked {
            blame.failures.remove(&at);
        }
        let mut extra = false;
        blame.units.retain(|key, _| {
            if blame.declarations.get(key).is_some_and(|s| s.quality() == Quality::Follow) {
                extra |= self.trace.cursor.retried_units.insert(*key);
                return false;
            }
            true
        });
        for (at, rung) in &retry {
            self.ladders.retry(at, rung);
        }
        extra || !retry.is_empty()
    }
}
