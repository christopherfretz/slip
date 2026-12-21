//! WP-520. Join delivered members at the physical definition before
//! scheduling a rooted proposal that lacked a nominal lookup answer.
use super::{BTreeMap, BTreeSet, Digest, Proposals, Reason, Site, Value, blame, json_obj};
use slip_model::edits::{Claim, tiers};
use slip_reduce::ladder::Proposal;

#[derive(Default)]
pub(super) struct Trials(BTreeMap<Site, Body>);

#[derive(Default)]
struct Body {
    trial: bool,
    incomplete: bool,
    members: BTreeSet<(Digest, Digest, bool)>,
    writes: Vec<(bool, Proposal)>,
}

fn recovered(c: &Claim) -> bool {
    c.notes.iter().any(|n| n == b"admit_body_trial")
}

impl Trials {
    pub(super) fn stage(&mut self, c: &Claim, write: Proposal) -> Option<Proposal> {
        if c.tiers & tiers::T2 == 0 {
            return Some(write);
        }
        self.0.entry(write.site.clone()).or_default().writes.push((recovered(c), write));
        None
    }

    pub(super) fn observe(&mut self, at: &Site, reader: Digest, c: &Claim) {
        let body = self.0.entry(at.clone()).or_default();
        body.trial |= recovered(c);
        let mut known = false;
        for note in &c.notes {
            let Some(member) = note.strip_prefix(b"body_member ") else { continue };
            let (moving, hex) = match member {
                [b'm', b' ', hex @ ..] => (true, hex),
                [b's', b' ', hex @ ..] => (false, hex),
                _ => {
                    body.incomplete = true;
                    continue;
                }
            };
            if let Some(key) = std::str::from_utf8(hex).ok().and_then(Digest::from_hex) {
                body.members.insert((reader, key, moving));
                known = true;
            } else {
                body.incomplete = true;
            }
        }
        body.incomplete |= !known;
    }

    pub(super) fn finish(self, proposals: &mut Proposals) -> Vec<Value> {
        let mut skips = Vec::new();
        for (at, body) in self.0 {
            let split = body.trial
                && !body.incomplete
                && body.members.iter().any(|m| m.2)
                && body.members.iter().any(|m| !m.2);
            if split {
                let Value::Object(mut row) = blame::location(&at) else { unreachable!() };
                row.push(("cause".into(), Value::Str("uses_disagree".into())));
                row.push((
                    "deliveries".into(),
                    Value::Array(
                        body.members
                            .iter()
                            .map(|(reader, key, moving)| {
                                json_obj(vec![
                                    ("reader", Value::Str(reader.to_string())),
                                    ("member", Value::Str(key.to_string())),
                                    ("moving", Value::Bool(*moving)),
                                ])
                            })
                            .collect(),
                    ),
                ));
                skips.push(Value::Object(row));
            }
            for (trial, write) in body.writes {
                if split || (trial && body.incomplete) {
                    proposals.observe(at.clone(), &write.subjects, Reason::None);
                } else {
                    proposals.add(write);
                }
            }
        }
        skips
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::edits::Stance;
    use slip_reduce::ladder::{Base, Piece, Rung};

    #[test]
    fn wp520_incomplete_or_missing_reader_preserves_the_existing_proposal() {
        for gaps in [vec![], vec![b"body_member unknown".to_vec()]] {
            let at = super::super::site(b"shared.h", 17, 26);
            let mut trials = Trials::default();
            let mut c = Claim {
                file: 0,
                lo: 17,
                hi: 26,
                stance: Stance::Replace,
                pieces: vec![],
                subjects: vec![],
                reason: Reason::None,
                tiers: tiers::T2,
                macro_site: None,
                votes: 1,
                notes: vec![],
            };
            let write = |text: &[u8]| Proposal {
                site: at.clone(),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(text.to_vec())]))],
                subjects: vec![],
                unit: vec![],
            };
            let original = write(b"::legacy::sub::");
            c.notes = vec![format!("body_member s {}", Digest([1; 32])).into_bytes()];
            trials.observe(&at, Digest([4; 32]), &c);
            trials.stage(&c, write(b"::legacy::sub::"));
            c.notes = vec![
                b"admit_body_trial".to_vec(),
                format!("body_member m {}", Digest([2; 32])).into_bytes(),
            ];
            trials.observe(&at, Digest([5; 32]), &c);
            trials.stage(&c, write(b"::acme::sub::"));
            c.notes = gaps;
            trials.observe(&at, Digest([6; 32]), &c);
            let mut proposals = Proposals::default();
            assert!(trials.finish(&mut proposals).is_empty());
            let ladders = proposals.reduce(|_, _| Base { rank: 10, start: false });
            assert_eq!(ladders.sites[&at].chosen(), &original.rungs[0].1);
            assert_eq!(ladders.sites[&at].rungs().len(), 2);
        }
    }

    #[test]
    fn wp520_both_sided_macro_body_without_admit_trial_keeps_ordinary_candidates() {
        let at = super::super::site(b"shared.h", 17, 26);
        let mut trials = Trials::default();
        let make_claim = |notes: Vec<Vec<u8>>| Claim {
            file: 0,
            lo: 17,
            hi: 26,
            stance: Stance::Replace,
            pieces: vec![],
            subjects: vec![],
            reason: Reason::None,
            tiers: tiers::T2,
            macro_site: None,
            votes: 1,
            notes,
        };
        let write = |text: &[u8]| Proposal {
            site: at.clone(),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(text.to_vec())]))],
            subjects: vec![],
            unit: vec![],
        };
        let stay_write = write(b"::legacy::sub::");
        let c_stay = make_claim(vec![format!("body_member s {}", Digest([1; 32])).into_bytes()]);
        trials.observe(&at, Digest([4; 32]), &c_stay);
        assert!(trials.stage(&c_stay, write(b"::legacy::sub::")).is_none());

        let move_write = write(b"::acme::sub::");
        let c_move = make_claim(vec![format!("body_member m {}", Digest([2; 32])).into_bytes()]);
        trials.observe(&at, Digest([5; 32]), &c_move);
        assert!(trials.stage(&c_move, write(b"::acme::sub::")).is_none());

        let mut proposals = Proposals::default();
        assert!(
            trials.finish(&mut proposals).is_empty(),
            "complete both-sided T2 site with no admit_body_trial must emit no uses_disagree skip"
        );
        let ladders = proposals.reduce(|_, _| Base { rank: 10, start: false });
        assert_eq!(ladders.sites[&at].rungs().len(), 3);
        assert!(ladders.sites[&at].rungs().iter().any(|(_, r)| r == &stay_write.rungs[0].1));
        assert!(ladders.sites[&at].rungs().iter().any(|(_, r)| r == &move_write.rungs[0].1));
    }
}
