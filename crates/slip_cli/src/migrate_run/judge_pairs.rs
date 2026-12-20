//! Map Kiln's ambiguity candidates back to guarded pair insertions.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::editset::EditSet;
use slip_model::overlay::Overlay;
use slip_refactor::relocate::harness::{
    guarded_directive_pair_flat_origins, guarded_directive_pair_origins,
};

pub(super) type Origin = (Vec<u8>, u64);
pub(super) type Pairs = BTreeMap<Origin, BTreeSet<Digest>>;

#[derive(Default)]
pub(super) struct Repairs {
    pub fallback: Pairs,
    pub pins: BTreeSet<Digest>,
    pub pin_none: bool,
}

impl Repairs {
    pub fn pin(&mut self, subjects: BTreeSet<Digest>) {
        self.pin_none |= subjects.is_empty();
        self.pins.extend(subjects);
    }

    /// A repeated fallback or one that cannot fit a fresh pass goes directly
    /// to the ordinary subject-pin path.
    pub fn limit_fallback(
        &mut self,
        can_recheck: bool,
        committed: &BTreeSet<Origin>,
        pending: &Pairs,
    ) {
        for (origin, subjects) in std::mem::take(&mut self.fallback) {
            if can_recheck && !committed.contains(&origin) && !pending.contains_key(&origin) {
                self.fallback.insert(origin, subjects);
            } else {
                self.pin(subjects);
            }
        }
    }
}

pub(super) fn repairs(
    set: &EditSet,
    overlay: &Overlay,
    candidates: &BTreeSet<(usize, u64)>,
) -> Repairs {
    let mut out = Repairs::default();
    for &(file, offset) in candidates {
        let Some(file) = overlay.files.get(file) else { continue };
        let at = file.spans.partition_point(|span| span.post_hi <= offset);
        let Some(span) = file.spans.get(at).filter(|span| span.post_lo <= offset) else {
            continue;
        };
        let Some(file_idx) = set.file_index(&file.path) else { continue };
        if let Some(flat) = &set.flat {
            // Flat sets settle insertions into `set.edits` and preserve their
            // insertion metadata, notes, and subjects in `flat.provenance`
            // (`spec/edits.md` §8, M4; WP-464).
            let mut matched: Vec<usize> = Vec::new();
            for (idx, edit) in set.edits.iter().enumerate() {
                if edit.file != file_idx {
                    continue;
                }
                if edit.hi < span.pre_lo || edit.lo > span.pre_hi {
                    continue;
                }
                if flat.provenance[idx].origins.iter().any(|o| o.insertion.is_some()) {
                    matched.push(idx);
                }
            }
            if let [idx] = matched.as_slice()
                && span.pre_lo == span.pre_hi
                && flat.provenance[*idx].origins.len() == 1
                && let [directive] = guarded_directive_pair_flat_origins(&flat.provenance[*idx])
                    .collect::<Vec<_>>()
                    .as_slice()
            {
                out.fallback
                    .entry((file.path.clone(), *directive))
                    .or_default()
                    .extend(flat.provenance[*idx].subjects.iter().copied());
            } else {
                for idx in matched {
                    let prov = &flat.provenance[idx];
                    if guarded_directive_pair_flat_origins(prov).next().is_some() {
                        out.pin(prov.subjects.iter().copied().collect());
                    }
                }
            }
            continue;
        }
        let edits = &set.insertions.edits;
        let start = edits.partition_point(|edit| (edit.file, edit.at) < (file_idx, span.pre_lo));
        let end = edits.partition_point(|edit| (edit.file, edit.at) <= (file_idx, span.pre_hi));
        let insertions = &edits[start..end];
        if let [edit] = insertions
            && span.pre_lo == span.pre_hi
            && let [directive] = guarded_directive_pair_origins(edit).collect::<Vec<_>>().as_slice()
        {
            out.fallback
                .entry((file.path.clone(), *directive))
                .or_default()
                .extend(edit.subjects.iter().copied());
        } else {
            // Apply joined several edits into this span, or several writers
            // gave the insertion different origins. Take their ordinary
            // subject pins without attributing the error to any one pair.
            for edit in insertions
                .iter()
                .filter(|edit| guarded_directive_pair_origins(edit).next().is_some())
            {
                out.pin(edit.subjects.iter().copied().collect());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use slip_model::FileRef;
    use slip_model::edits::{Piece, Side, TokenRange, tiers};
    use slip_model::editset::{InsertEdit, SCHEME, SetInsertions, SetState};
    use slip_model::overlay::{Content, OverlayFile, OverlaySpan};

    use super::*;

    const KEY: Digest = Digest([1; 32]);
    const OTHER: Digest = Digest([2; 32]);
    const FILE: &[u8] = b"/case.cpp";

    fn insertion(rank: u32, notes: &[u64], key: Digest) -> InsertEdit {
        InsertEdit {
            file: 0,
            at: 10,
            side: Side::After,
            rank,
            token: TokenRange { lo: 9, hi: 10 },
            pieces: vec![Piece::Literal(b"pair".to_vec())],
            subjects: vec![key],
            tiers: tiers::T0,
            macro_site: None,
            notes: notes
                .iter()
                .map(|offset| format!("guarded_directive_pair: {offset}").into_bytes())
                .collect(),
            observers: 1,
            votes: 1,
            first: vec![OTHER],
        }
    }

    fn map_candidates(edits: Vec<InsertEdit>, pre_lo: u64) -> Repairs {
        let set = EditSet {
            scheme: SCHEME,
            plan: OTHER,
            round: 1,
            transform: OTHER,
            basis: OTHER,
            state: SetState::Accepted,
            files: vec![FileRef { path: FILE.to_vec(), size: 20, content: KEY }],
            subjects: vec![],
            rules: vec![],
            edits: vec![],
            groups: vec![],
            changed: vec![],
            kept: vec![],
            unresolved: vec![],
            refusals: vec![],
            reports: vec![],
            failures: vec![],
            unparsed: vec![],
            counters: vec![],
            instances: vec![],
            unresolved_reasons: vec![],
            insertions: SetInsertions { edits, ..SetInsertions::default() },
            pins: vec![],
            residue: vec![],
            flat: None,
        };
        let overlay = Overlay {
            edits: OTHER,
            files: vec![OverlayFile {
                path: FILE.to_vec(),
                pre: Content { size: 20, content: KEY },
                post: Content { size: 20 - (10 - pre_lo) + 8, content: OTHER },
                spans: vec![OverlaySpan {
                    pre_lo,
                    pre_hi: 10,
                    post_lo: pre_lo,
                    post_hi: pre_lo + 8,
                }],
            }],
            spellings: vec![],
            spelling_roles: vec![],
            heads: vec![],
            residue: vec![],
        };
        repairs(&set, &overlay, &BTreeSet::from([(0, 11)]))
    }

    #[test]
    fn wp438_pair_attribution_requires_a_standalone_insertion_and_one_origin() {
        let origin = (FILE.to_vec(), 3);
        let unique = map_candidates(vec![insertion(0, &[3], KEY)], 10);
        assert_eq!(unique.fallback, BTreeMap::from([(origin, BTreeSet::from([KEY]))]));
        assert!(unique.pins.is_empty());

        let coalesced = map_candidates(vec![insertion(0, &[3], KEY)], 8);
        assert!(coalesced.fallback.is_empty());
        assert_eq!(coalesced.pins, BTreeSet::from([KEY]));

        let joined = map_candidates(vec![insertion(0, &[3], KEY), insertion(1, &[4], OTHER)], 10);
        assert!(joined.fallback.is_empty());
        assert_eq!(joined.pins, BTreeSet::from([KEY, OTHER]));

        let competing = map_candidates(vec![insertion(0, &[3, 4], KEY)], 10);
        assert!(competing.fallback.is_empty());
        assert_eq!(competing.pins, BTreeSet::from([KEY]));
    }

    #[test]
    fn wp438_a_repeated_pair_uses_subject_pins() {
        let origin = (FILE.to_vec(), 3);
        let committed = BTreeSet::from([origin.clone()]);
        let pending = BTreeMap::from([(origin, BTreeSet::from([KEY]))]);

        for (committed, pending) in [(committed, BTreeMap::new()), (BTreeSet::new(), pending)] {
            let mut duplicate = map_candidates(vec![insertion(0, &[3], KEY)], 10);
            duplicate.limit_fallback(true, &committed, &pending);
            assert!(duplicate.fallback.is_empty());
            assert_eq!(duplicate.pins, BTreeSet::from([KEY]));
        }
    }

    #[test]
    fn wp438_unrepairable_pair_without_subjects_reports_pin_none() {
        let mut edit = insertion(0, &[3], KEY);
        edit.subjects.clear();
        let mut pair = map_candidates(vec![edit], 10);
        assert_eq!(pair.fallback.len(), 1);
        pair.limit_fallback(false, &BTreeSet::new(), &BTreeMap::new());
        assert!(pair.fallback.is_empty());
        assert!(pair.pins.is_empty());
        assert!(pair.pin_none);
    }

    #[test]
    fn wp438_pair_origin_must_precede_the_bound_token() {
        let bad_offset = map_candidates(vec![insertion(0, &[9], KEY)], 10);
        assert!(bad_offset.fallback.is_empty());
        assert!(bad_offset.pins.is_empty());

        let mut edit = insertion(0, &[3], KEY);
        edit.token.hi = 11;
        let bad_token = map_candidates(vec![edit], 10);
        assert!(bad_token.fallback.is_empty());
        assert!(bad_token.pins.is_empty());
    }

    #[test]
    fn m4_cond4_flat_set_pair_attribution_reads_provenance() {
        use slip_model::editset::{Edit, EditProvenance, FlatSet};

        let ins = insertion(0, &[3], KEY);
        let prov_single = EditProvenance::from_insert_edit(1, 0, &ins, true);
        let settled_edit = Edit {
            file: 0,
            lo: 10,
            hi: 10,
            pieces: ins.pieces.clone(),
            subjects: prov_single.subjects.clone(),
            tiers: prov_single.tiers,
            macro_site: None,
            notes: prov_single.notes.clone(),
            observers: 1,
            votes: 1,
            first: vec![OTHER],
        };
        let flat_set = EditSet {
            scheme: SCHEME,
            plan: OTHER,
            round: 1,
            transform: OTHER,
            basis: OTHER,
            state: SetState::Accepted,
            files: vec![FileRef { path: FILE.to_vec(), size: 20, content: KEY }],
            subjects: vec![],
            rules: vec![],
            edits: vec![settled_edit],
            groups: vec![],
            changed: vec![],
            kept: vec![],
            unresolved: vec![],
            refusals: vec![],
            reports: vec![],
            failures: vec![],
            unparsed: vec![],
            counters: vec![],
            instances: vec![],
            unresolved_reasons: vec![],
            insertions: SetInsertions::default(),
            pins: vec![],
            residue: vec![],
            flat: Some(FlatSet { cancelled: Vec::new(), provenance: vec![prov_single] }),
        };
        let overlay = Overlay {
            edits: OTHER,
            files: vec![OverlayFile {
                path: FILE.to_vec(),
                pre: Content { size: 20, content: KEY },
                post: Content { size: 28, content: OTHER },
                spans: vec![OverlaySpan { pre_lo: 10, pre_hi: 10, post_lo: 10, post_hi: 18 }],
            }],
            spellings: vec![],
            spelling_roles: vec![],
            heads: vec![],
            residue: vec![],
        };
        let got = repairs(&flat_set, &overlay, &BTreeSet::from([(0, 11)]));
        assert_eq!(got.fallback, BTreeMap::from([((FILE.to_vec(), 3), BTreeSet::from([KEY]))]));
        assert!(got.pins.is_empty());

        // When two origins were merged into the same flat edit, falls back to subject pins.
        let mut merged_set = flat_set;
        let other_ins = insertion(1, &[4], OTHER);
        merged_set.flat.as_mut().unwrap().provenance[0]
            .merge(&EditProvenance::from_insert_edit(2, 0, &other_ins, true));
        let merged = repairs(&merged_set, &overlay, &BTreeSet::from([(0, 11)]));
        assert!(merged.fallback.is_empty());
        assert_eq!(merged.pins, BTreeSet::from([KEY, OTHER]));
    }
}
