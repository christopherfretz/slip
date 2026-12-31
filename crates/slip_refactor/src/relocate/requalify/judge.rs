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
    /// The claim is refused for a lookup without an answer
    /// ([`super::spell::lookup_unanswered`]).
    pub(super) unanswered: bool,
}

impl Offer {
    /// Preserve any earlier forms (including a relative spelling) when
    /// supplementing a refused plan. A reader has one binding per site.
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
        Some(Self { start, candidates, unanswered: false })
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
        (!candidates.is_empty()).then_some(Self { start, candidates, unanswered: false })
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
        Self { start: JudgeRung::Keep, candidates, unanswered: false }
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
        let mut offer =
            Offer { start: rooted.rung, candidates: vec![rooted.clone()], unanswered: false };
        offer.supplement(Offer {
            start: JudgeRung::Reroot,
            candidates: vec![
                write(JudgeRung::Reroot, b"acme::g", other_key),
                write(JudgeRung::Relative, b"f", other_role),
                full.clone(),
            ],
            unanswered: false,
        });
        assert_eq!(offer.start, JudgeRung::Full);
        assert_eq!(offer.candidates, [full, rooted]);
    }
}
