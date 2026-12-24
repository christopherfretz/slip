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

/// A spelling that the judged search tries once the image refutes the claim
/// at a site: the rooted one where the claim renames the written qualifier, or
/// the full name of what a kept name found. No binding is promised, so there is
/// none to check: the image alone decides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextRung {
    pub file: FileRef,
    pub lo: u32,
    pub hi: u32,
    pub rung: JudgeRung,
    /// The claim keeps the name as written.
    pub kept: bool,
    pub text: Vec<u8>,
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

    /// The spellings from the global namespace, without the one that is
    /// `written` already.
    pub(super) fn full_names(&self, written: &[u8]) -> Vec<(JudgeRung, Vec<u8>)> {
        let full = self.candidates.iter().filter(|c| c.rung >= JudgeRung::Full);
        full.filter_map(|c| match &c.action {
            JudgeAction::Replace(text) if text != written => Some((c.rung, text.clone())),
            _ => None,
        })
        .collect()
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
        let mut offer = Offer { start: rooted.rung, candidates: vec![rooted.clone()] };
        offer.supplement(Offer {
            start: JudgeRung::Reroot,
            candidates: vec![
                write(JudgeRung::Reroot, b"acme::g", other_key),
                write(JudgeRung::Relative, b"f", other_role),
                full.clone(),
            ],
        });
        assert_eq!(offer.start, JudgeRung::Full);
        assert_eq!(offer.candidates, [full, rooted]);
    }

    #[test]
    fn the_full_names_leave_out_what_is_written_and_what_is_relative() {
        let expected =
            ExpectedBinding { key: Digest([1; 32]), requirement: Requirement::Role(Role::Expr) };
        let candidate = |rung, action| JudgeCandidate {
            rung,
            action,
            expected,
            check: JudgeCertificate::Post(PostReason::UnrootedFull),
        };
        let write = |rung, text: &str| candidate(rung, JudgeAction::Replace(text.into()));
        let offer = Offer {
            start: JudgeRung::Keep,
            candidates: vec![
                candidate(JudgeRung::Keep, JudgeAction::Keep),
                write(JudgeRung::Relative, "f"),
                write(JudgeRung::Full, "a::f"),
                write(JudgeRung::Rooted, "::a::f"),
            ],
        };
        let [full, rooted] =
            [(JudgeRung::Full, "a::f"), (JudgeRung::Rooted, "::a::f")].map(|(r, t)| (r, t.into()));
        assert_eq!(offer.full_names(b"f"), [full, rooted.clone()]);
        assert_eq!(offer.full_names(b"a::f"), [rooted]);
    }
}
