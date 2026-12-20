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

pub(super) struct Offer {
    pub(super) start: JudgeRung,
    pub(super) candidates: Vec<JudgeCandidate>,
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
        Some(Self { start, candidates })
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
        (!candidates.is_empty()).then_some(Self { start, candidates })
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
        Self { start: JudgeRung::Keep, candidates }
    }
}
