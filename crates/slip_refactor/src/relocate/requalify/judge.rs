//! Per-reader spelling candidates for D-1 (spec/migrate.md §11.4).

use slip_digest::spelling::Requirement;
use slip_model::FileRef;
use slip_model::edits::Stance;

pub use super::spell::{ExpectedBinding, JudgeRung, PostReason};
use super::spell::{JudgeSpelling, Spelled, SpellingCheck};

/// The candidate's exact physical action at [`JudgeSite`]'s range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JudgeAction {
    Keep,
    Replace(Vec<u8>),
}

/// The proof available for an exact candidate in one reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JudgeCertificate {
    Plan,
    Post(PostReason),
}

/// One candidate and the binding this reader requires at its resulting range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JudgeCandidate {
    pub rung: JudgeRung,
    pub action: JudgeAction,
    pub expected: ExpectedBinding,
    pub check: JudgeCertificate,
}

/// One reader's view of a pre-image site. The enclosing map shard supplies
/// the observer. The ordinary output carries the claim and its pins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JudgeSite {
    pub file: FileRef,
    pub lo: u32,
    pub hi: u32,
    /// Stance carried by the ordinary claim at the same range.
    pub original: Stance,
    /// P0's first physical rung, even if that rung has no usable candidate.
    pub start: JudgeRung,
    pub candidates: Vec<JudgeCandidate>,
    /// What else this reader binds here, where it reads the place more than once and its
    /// readings name different entities (WP-1132): strictly ascending by key, without the key
    /// of the candidates, and never a set of candidates.
    pub also: Vec<ExpectedBinding>,
}

/// The rooted spelling of a site whose claim renames the written qualifier, or
/// the bare name of a dependent call whose claim is a path (WP-973).
/// The judged search tries it once the image refutes the claim there. No
/// binding is promised, so there is none to check: the image alone decides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextRung {
    pub file: FileRef,
    pub lo: u32,
    pub hi: u32,
    pub text: Vec<u8>,
    /// Whether the name is not edited by a claim and `text` is its path (WP-1038): the
    /// judged search tries it once the image refutes the name.
    pub late: bool,
    /// Where the closing parenthesis of the dependent call stands that the range is
    /// the callee of, in the same file. `None` for any other name.
    pub call_end: Option<u32>,
}

pub(super) struct Offer {
    pub(super) start: JudgeRung,
    pub(super) candidates: Vec<JudgeCandidate>,
    /// [`JudgeSite::also`].
    pub(super) also: Vec<ExpectedBinding>,
    /// The claim is refused for a lookup without an answer
    /// ([`super::spell::lookup_unanswered`]).
    pub(super) unanswered: bool,
}

impl Offer {
    /// The one offer of a reader for a place that it reads more than once (WP-1132), of the
    /// offers that its readings have. `None` if a reading has none: nothing is known of it
    /// then, and no other reading answers for it.
    pub(super) fn of_readings(offers: Vec<Option<Self>>) -> Option<Self> {
        let mut offers = offers.into_iter().collect::<Option<Vec<_>>>()?.into_iter();
        let mut joined = offers.next()?;
        for offer in offers {
            joined.join(offer)?;
        }
        Some(joined)
    }

    /// Adds another reading of the same place. Readings of one entity supply each other's
    /// forms. A path names one entity, so readings of different ones keep only the texts
    /// that each of them offers.
    fn join(&mut self, mut more: Self) -> Option<()> {
        self.unanswered |= more.unanswered;
        let (first, other) = (self.candidates[0].expected, more.candidates[0].expected);
        // What a set of candidates becomes is read again for each movement, and a place has
        // one answer then.
        let set = |e: ExpectedBinding| e.requirement == Requirement::DefinitionCandidates;
        if first != other && (set(first) || set(other)) {
            return None;
        }
        if first.key == other.key && self.also.is_empty() {
            for candidate in &mut more.candidates {
                candidate.expected = first;
            }
            self.supplement(more);
            return Some(());
        }
        if first.key != other.key
            && let Err(at) = self.also.binary_search_by_key(&other.key, |binding| binding.key)
        {
            self.also.insert(at, other);
        }
        self.candidates.retain(|c| more.candidates.iter().any(|m| m.action == c.action));
        self.start = self.candidates.first()?.rung;
        Some(())
    }

    /// Preserve any earlier forms (including a relative spelling) when
    /// supplementing a refused plan, for the same binding.
    pub(super) fn supplement(&mut self, more: Self) {
        let expected = self.candidates[0].expected;
        for candidate in more.candidates {
            if candidate.expected == expected
                && !self
                    .candidates
                    .iter()
                    .any(|c| c.action == candidate.action && c.rung <= candidate.rung)
            {
                self.start = self.start.min(candidate.rung);
                self.candidates.push(candidate);
            }
        }
        self.candidates.sort_by_key(|c| c.rung);
    }

    pub(super) fn unnamed_reroot(
        expected: ExpectedBinding,
        replacement: &super::spell::Replacement,
        rooted: Option<super::spell::Replacement>,
    ) -> Option<Self> {
        let candidate = |rung, text| JudgeCandidate {
            rung,
            action: JudgeAction::Replace(text),
            expected,
            check: JudgeCertificate::Post(PostReason::DefinitionCandidates),
        };
        let start = JudgeRung::Reroot;
        let mut candidates = vec![candidate(start, replacement.bytes()?)];
        if let Some(text) = rooted.and_then(|replacement| replacement.bytes()) {
            candidates.push(candidate(JudgeRung::Rooted, text));
        }
        Some(Self { start, candidates, also: Vec::new(), unanswered: false })
    }

    pub(super) fn from_edit(
        spellings: Vec<(JudgeRung, Result<JudgeSpelling, super::rejected::Why>)>,
        expected: ExpectedBinding,
    ) -> Option<Self> {
        let start = spellings.first()?.0;
        let candidates: Vec<_> = spellings
            .into_iter()
            .filter_map(|(rung, candidate)| {
                let JudgeSpelling { spelling, check } = candidate.ok()?;
                let (expected, check) = match check {
                    SpellingCheck::Plan => (expected, JudgeCertificate::Plan),
                    SpellingCheck::Post { expected, reason } => {
                        (expected, JudgeCertificate::Post(reason))
                    }
                };
                let action = match spelling {
                    Spelled::Replace(replacement) => JudgeAction::Replace(replacement.bytes()?),
                    Spelled::KeepCertified(key) if key == expected.key => JudgeAction::Keep,
                    Spelled::KeepCertified(_) => return None,
                };
                Some(JudgeCandidate { rung, action, expected, check })
            })
            .collect();
        (!candidates.is_empty()).then_some(Self {
            start,
            candidates,
            also: Vec::new(),
            unanswered: false,
        })
    }

    pub(super) fn keep(
        expected: ExpectedBinding,
        certified: bool,
        alternatives: Option<Self>,
    ) -> Self {
        let check = if expected.requirement == Requirement::DefinitionCandidates {
            JudgeCertificate::Post(PostReason::DefinitionCandidates)
        } else if certified {
            JudgeCertificate::Plan
        } else {
            JudgeCertificate::Post(PostReason::UncertifiedKeep)
        };
        let keep =
            JudgeCandidate { rung: JudgeRung::Keep, action: JudgeAction::Keep, expected, check };
        let candidates = std::iter::once(keep)
            .chain(alternatives.into_iter().flat_map(|offer| offer.candidates).filter_map(
                |mut candidate| {
                    if candidate.rung == JudgeRung::Keep {
                        return None;
                    }
                    if candidate.check == JudgeCertificate::Plan {
                        candidate.check = JudgeCertificate::Post(PostReason::KeepAlternative);
                    }
                    Some(candidate)
                },
            ))
            .collect();
        Self { start: JudgeRung::Keep, candidates, also: Vec::new(), unanswered: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_digest::spelling::Role;
    use slip_model::Digest;

    #[test]
    fn wp471_supplement_preserves_the_readers_key_and_requirement() {
        let expected =
            ExpectedBinding { key: Digest([1; 32]), requirement: Requirement::Role(Role::Expr) };
        let other_key = ExpectedBinding { key: Digest([2; 32]), ..expected };
        let other_role =
            ExpectedBinding { requirement: Requirement::DefinitionCandidates, ..expected };
        let write = |rung, text: &[u8], expected| JudgeCandidate {
            rung,
            action: JudgeAction::Replace(text.to_vec()),
            expected,
            check: JudgeCertificate::Post(PostReason::UnrootedFull),
        };
        let rooted = write(JudgeRung::Rooted, b"::acme::f", expected);
        let full = write(JudgeRung::Full, b"acme::f", expected);
        let mut offer = Offer {
            start: rooted.rung,
            candidates: vec![rooted.clone()],
            also: vec![],
            unanswered: false,
        };
        offer.supplement(Offer {
            start: JudgeRung::Reroot,
            candidates: vec![
                write(JudgeRung::Reroot, b"acme::g", other_key),
                write(JudgeRung::Relative, b"f", other_role),
                full.clone(),
            ],
            also: vec![],
            unanswered: false,
        });
        assert_eq!(offer.start, JudgeRung::Full);
        assert_eq!(offer.candidates, [full, rooted]);
    }

    /// WP-1132 (`spec/landed/migrate/WP-1132.md`).
    #[test]
    fn wp1132_the_readings_of_a_place_have_one_offer() {
        let role = |key, role| ExpectedBinding {
            key: Digest([key; 32]),
            requirement: Requirement::Role(role),
        };
        let set = |key| ExpectedBinding {
            key: Digest([key; 32]),
            requirement: Requirement::DefinitionCandidates,
        };
        let offer = |expected, rungs: &[(JudgeRung, &str)]| {
            let candidate = |&(rung, text): &(JudgeRung, &str)| JudgeCandidate {
                rung,
                action: if rung == JudgeRung::Keep {
                    JudgeAction::Keep
                } else {
                    JudgeAction::Replace(text.as_bytes().to_vec())
                },
                expected,
                check: JudgeCertificate::Post(PostReason::UnrootedFull),
            };
            let candidates = rungs.iter().map(candidate).collect();
            Some(Offer { start: rungs[0].0, candidates, also: vec![], unanswered: false })
        };
        let of = |offers| {
            let joined: Offer = Offer::of_readings(offers)?;
            let first = joined.candidates[0].expected;
            assert!(joined.candidates.iter().all(|c| c.expected == first));
            let rungs: Vec<_> = joined.candidates.iter().map(|c| c.rung).collect();
            assert!(rungs.is_sorted() && joined.start == rungs[0]);
            Some((rungs, first, joined.also))
        };
        use JudgeRung::{Full, Keep, Rooted};
        let [a, b, c] = [1, 2, 3].map(|key| role(key, Role::Type));
        let (keep, rooted) = ((Keep, ""), (Rooted, "::to::x"));

        // One entity: each reading supplies the other's forms.
        let one = of(vec![offer(a, &[keep]), offer(a, &[(Full, "to::x"), rooted])]);
        assert_eq!(one, Some((vec![Keep, Full, Rooted], a, vec![])));
        let other_role = role(1, Role::Nns);
        let one = of(vec![offer(a, &[keep]), offer(other_role, &[rooted])]);
        assert_eq!(one, Some((vec![Keep, Rooted], a, vec![])));
        // Different entities: only the text that each of them has, whatever their order.
        for (x, y, z) in [(a, c, b), (c, b, a), (b, a, c)] {
            let readings = [x, y, z, y].map(|e| offer(e, &[keep, rooted])).into();
            let mut also = vec![y, z];
            also.sort_by_key(|e| e.key);
            assert_eq!(of(readings), Some((vec![Keep, Rooted], x, also)));
        }
        let different = of(vec![offer(a, &[keep, rooted]), offer(b, &[keep, (Rooted, "::to::y")])]);
        assert_eq!(different, Some((vec![Keep], a, vec![b])));
        assert_eq!(of(vec![offer(a, &[rooted]), offer(b, &[(Rooted, "::to::y")])]), None);
        // A reading without an offer is unknown, whatever the others have.
        assert_eq!(of(vec![offer(a, &[keep]), None]), None);
        assert_eq!(of(vec![None, offer(a, &[keep])]), None);
        // One set of candidates, and no other binding beside it.
        assert!(of(vec![offer(set(1), &[keep]), offer(set(1), &[keep])]).is_some());
        for other in [set(2), a, b] {
            assert_eq!(of(vec![offer(set(1), &[keep]), offer(other, &[keep])]), None);
            assert_eq!(of(vec![offer(other, &[keep]), offer(set(1), &[keep])]), None);
        }
    }
}
