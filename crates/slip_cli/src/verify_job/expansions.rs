//! WP-549. Keep the post reader's expansion answers with its original
//! section-26 slots. A missing expansion can only be detected by comparing
//! both directions. Neither side alone is a stringisation proof.
use super::{Observer, Params, Pre, Side, first_difference, spellings_section};
use slip_digest::map::with_input;
use slip_digest::spelling::{
    ExpansionClaims, Requirement, Role, Spelling, WalkInputs, body_edits, compare_expansion_claims,
    post_expansion_selections, pre_expansion_claims,
};
use slip_digest::{Input, MarkableEdit};
use slip_kiln::{ParseOptions, Unit};
use slip_model::{Counter, Phase, Status, overlay::Overlay, spellings::Spellings};
use std::collections::{BTreeMap, HashSet};

pub(super) type Answers = BTreeMap<u64, Spelling>;

#[derive(Default)]
pub(super) struct BodyChecks {
    edits: Vec<MarkableEdit>,
    after: ExpansionClaims,
    original: Vec<Spelling>,
    indices: Vec<u64>,
}

impl BodyChecks {
    pub(super) fn capture(
        unit: &Unit<'_>,
        input: &Input<'_>,
        walk: &WalkInputs<'_>,
        edits: &[MarkableEdit],
        indices: &[u64],
        requirements: &[Option<Requirement>],
    ) -> Self {
        let edits = expressions(edits, indices, requirements);
        let edits = body_edits(unit, input, edits);
        let after = post_expansion_selections(unit, input, walk, &edits);
        Self { edits, after, ..Self::default() }
    }

    pub(super) fn remember(&mut self, original: Vec<Spelling>, indices: Vec<u64>) {
        if !self.edits.is_empty() {
            self.original = original;
            self.indices = indices;
        }
    }

    // Step 4 already parses the precise base, including a banked overlay.
    // Use it even for a site seen only on that earlier side.
    pub(super) fn compare(&self, unit: &Unit<'_>, input: &Input<'_>, overlay: &Overlay) -> Answers {
        if self.edits.is_empty() {
            return Answers::new();
        }
        let before = pre_expansion_claims(unit, input, overlay, &self.edits);
        compare_expansion_claims(&before, &self.after)
    }

    pub(super) fn apply(
        &mut self,
        answers: Answers,
        overlay: &Overlay,
        section: &mut Option<(Spellings, Vec<Counter>)>,
    ) -> Result<(), String> {
        if answers.is_empty() {
            return Ok(());
        }
        for (id, answer) in answers {
            let i = self
                .indices
                .binary_search(&id)
                .map_err(|_| format!("missing macro spelling slot {id}"))?;
            self.original[i] = with_post_binding(answer, &self.original[i]);
        }
        *section =
            Some(spellings_section(&self.original, &self.indices, overlay.spellings.len() as u64)?);
        Ok(())
    }

    /// Whether a macro body has an edit, so that the original needs both
    /// records too.
    pub(super) fn any(&self) -> bool {
        !self.edits.is_empty()
    }

    pub(super) fn needs_pre(&self) -> bool {
        self.after.has_expansions()
    }

    // Equal sums skip the detailed walk. Only an actual expansion can
    // require a new parse on this path. Check the exact inputs as at G2.
    pub(super) fn equal_sums(
        &self,
        observer: &Observer,
        params: &Params,
        pre: &Pre,
        overlay: &Overlay,
        ladder: bool,
    ) -> Result<Option<Answers>, String> {
        let entries: Vec<_> = pre
            .buffers
            .iter()
            .map(|(path, bytes)| (path.as_slice(), std::sync::Arc::clone(bytes)))
            .collect();
        let mut options = ParseOptions::default();
        options.overlay = &entries;
        options.written = true;
        options.pp_record = true;
        super::directive_recording(&mut options, ladder, Side::Pre)?;
        let (shard, answers) = params.image.parse_unit(
            observer,
            Side::Pre,
            Phase::Map,
            params.pre,
            options,
            None,
            |unit, subject| {
                // Saves the walk. With an error the status below is not `Ok`.
                (unit.errors() == 0)
                    .then(|| with_input(unit, subject, |input| self.compare(unit, input, overlay)))
            },
        )?;
        if shard.outcome.status != Status::Ok
            || first_difference(
                shard.inputs.as_deref().unwrap_or_default(),
                pre.shard.inputs.as_deref().unwrap_or_default(),
            )
            .is_some()
        {
            return Ok(None);
        }
        answers.flatten().transpose()
    }
}

/// The edits of which this observer requires no role, or an expression. A
/// call says nothing about a name that has to be anything else.
fn expressions(
    edits: &[MarkableEdit],
    indices: &[u64],
    requirements: &[Option<Requirement>],
) -> Vec<MarkableEdit> {
    edits
        .iter()
        .filter(|m| {
            let Ok(i) = indices.binary_search(&m.claim_id) else { return false };
            matches!(
                requirements.get(i).copied().flatten(),
                None | Some(Requirement::Role(Role::Expr))
            )
        })
        .cloned()
        .collect()
}

pub(super) fn holds(answers: &Answers, pre: &HashSet<u64>, post: &HashSet<u64>, id: u64) -> bool {
    match answers.get(&id) {
        Some(answer) => matches!(answer, Spelling::Holds),
        None => pre.contains(&id) && post.contains(&id),
    }
}

// The expansion comparison decides the obligation. A failure without a
// key must not erase a contrary binding already observed for this very
// slot in the post-image. Replay uses that binding to locate the edit.
fn with_post_binding(answer: Spelling, post: &Spelling) -> Spelling {
    match (answer, post) {
        (
            Spelling::Fails { found: None, found_name: reason },
            Spelling::Fails { found: Some(key), found_name: name },
        ) => Spelling::Fails { found: Some(*key), found_name: format!("{reason} ({name})") },
        (answer, _) => answer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::Digest;

    #[test]
    fn wp549_expansion_failure_keeps_only_a_concrete_post_refutation() {
        let keyed = |n| Spelling::Fails {
            found: Some(Digest([n; 32])),
            found_name: format!("selected{n}"),
        };
        let missing = Spelling::Fails { found: None, found_name: "unaligned invocation".into() };
        assert_eq!(
            with_post_binding(missing.clone(), &keyed(1)),
            Spelling::Fails {
                found: Some(Digest([1; 32])),
                found_name: "unaligned invocation (selected1)".into(),
            }
        );
        for other in [Spelling::Holds, Spelling::NotSeen, missing.clone()] {
            assert_eq!(with_post_binding(missing.clone(), &other), missing);
        }
        assert_eq!(with_post_binding(keyed(2), &keyed(1)), keyed(2));
        assert_eq!(with_post_binding(Spelling::Holds, &keyed(1)), Spelling::Holds);
    }

    // The string rule reads this for every claim in a literal's range. A
    // claim that is held on both sides does not outvote the expansions.
    #[test]
    fn wp610_a_failed_expansion_answer_does_not_hold_the_literal() {
        let held = HashSet::from([7]);
        let fails = Spelling::Fails { found: None, found_name: "x".into() };
        for (answer, want) in [(Some(Spelling::Holds), true), (Some(fails), false), (None, true)] {
            let answers: Answers = answer.into_iter().map(|a| (7, a)).collect();
            assert_eq!(holds(&answers, &held, &held, 7), want);
        }
    }

    /// A reader that has to have a using-declaration of the name can have a
    /// call from the macro too. That call says nothing of the declaration.
    #[test]
    fn wp610_only_an_expression_can_be_answered_by_expansions() {
        let edits = [4, 5, 6, 7, 8].map(|claim_id| MarkableEdit {
            file: b"t.h".to_vec(),
            key: Digest([1; 32]),
            claim_id,
            pre_lo: 4,
            pre_hi: 8,
            post_lo: 4,
            post_hi: 8,
        });
        let requirements = [
            None,
            Some(Requirement::Role(Role::Expr)),
            Some(Requirement::Role(Role::UsingDecl)),
            Some(Requirement::DefinitionCandidates),
        ];
        let compared = expressions(&edits, &[4, 5, 6, 7], &requirements);
        assert_eq!(compared.iter().map(|m| m.claim_id).collect::<Vec<_>>(), [4, 5]);
    }
}
