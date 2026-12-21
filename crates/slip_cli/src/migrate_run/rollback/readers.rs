//! EDTS carries a bounded sample. Recover the complete population for a
//! file-less refusal from the same round's contributing maps, on demand.
use super::*;
use slip_model::edits::{InsertStance, Subject, subject_flags};
use slip_reduce::Shards;

type Key = (Cause, Option<Digest>);

#[derive(Default)]
pub(super) struct Readers(BTreeMap<Key, BTreeSet<Digest>>);

impl Readers {
    pub(super) fn get(&self, key: Key) -> Option<&BTreeSet<Digest>> {
        self.0.get(&key)
    }

    pub(super) fn collect(
        &mut self,
        set: &EditSet,
        selected: &[Observer],
        maps: &dyn Shards,
    ) -> Result<()> {
        for r in &set.refusals {
            if r.file.is_none()
                && (r.cause == Cause::HeaderUnits
                    || (r.subject.is_some() && r.observers > r.first.len() as u64))
            {
                self.0.entry((r.cause, r.subject)).or_default();
            }
        }
        if self.0.is_empty() {
            return Ok(());
        }
        for (i, obs) in selected.iter().enumerate() {
            let Some(bytes) = maps.open(i).map_err(Failure::Input)? else { continue };
            let shard = Shard::from_bytes(&bytes).map_err(|e| Failure::Input(e.to_string()))?;
            if shard.outcome.status != Status::Ok {
                continue;
            }
            let Some(edits) = shard.edits else { continue };
            // G1 applies to the entire plan even after a reader freezes.
            // Every contributing insertion must therefore be withdrawn as
            // well. Pure replacements by unrelated readers can survive.
            if let Some(readers) = self.0.get_mut(&(Cause::HeaderUnits, None))
                && (crate::transform::guard::observer(&obs.command.argv, &obs.main.path).is_some()
                    || edits.insertions.iter().any(|c| c.stance == InsertStance::Insert))
            {
                readers.insert(obs.id);
            }
            for s in &edits.subjects {
                self.subject(obs.id, s);
            }
        }
        Ok(())
    }

    fn subject(&mut self, observer: Digest, s: &Subject) {
        for (cause, flag) in [
            (Cause::MixedFollower, 0),
            (Cause::SubjectReadOnly, subject_flags::READ_ONLY),
            (Cause::SubjectUnsupported, subject_flags::UNSUPPORTED),
            (Cause::SubjectUnreachable, subject_flags::UNREACHABLE),
            (Cause::NameTaken, subject_flags::NAME_TAKEN),
        ] {
            if (flag == 0 || s.flags & flag != 0)
                && let Some(readers) = self.0.get_mut(&(cause, Some(s.id)))
            {
                readers.insert(observer);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::edits::Role;

    #[test]
    fn wp474_only_reporting_maps_count_for_each_subject_flag() {
        let id = Digest([19; 32]);
        let mut readers = Readers::default();
        let causes = [
            Cause::SubjectReadOnly,
            Cause::SubjectUnsupported,
            Cause::NameTaken,
            Cause::SubjectUnreachable,
        ];
        for cause in causes {
            readers.0.entry((cause, Some(id))).or_default();
        }
        for index in 0..5u8 {
            let s = Subject {
                id,
                rule: None,
                role: Role::Seed,
                of: Vec::new(),
                flags: (1 << index) & subject_flags::ALL,
                display: "f".into(),
            };
            readers.subject(Digest([index; 32]), &s);
        }
        for (index, cause) in (0u8..).zip(causes) {
            assert_eq!(readers.0[&(cause, Some(id))], BTreeSet::from([Digest([index; 32])]));
        }
    }
}
