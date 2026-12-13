//! Map Kiln's ambiguity candidates back to guarded pair insertions.

use std::collections::BTreeSet;

use slip_model::Digest;
use slip_model::editset::EditSet;
use slip_model::overlay::Overlay;
use slip_refactor::relocate::harness::guarded_directive_pair_origins;

#[derive(Default)]
pub(super) struct Repairs {
    pub fallback: BTreeSet<(Vec<u8>, u64)>,
    pub pins: BTreeSet<Digest>,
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
        let edits = &set.insertions.edits;
        let start = edits.partition_point(|edit| (edit.file, edit.at) < (file_idx, span.pre_lo));
        let end = edits.partition_point(|edit| (edit.file, edit.at) <= (file_idx, span.pre_hi));
        let insertions = &edits[start..end];
        if let [edit] = insertions
            && span.pre_lo == span.pre_hi
            && let [directive] = guarded_directive_pair_origins(edit).collect::<Vec<_>>().as_slice()
        {
            out.fallback.insert((file.path.clone(), *directive));
        } else {
            // Apply joined several edits into this span, or several writers
            // gave the insertion different origins. Take their ordinary
            // subject pins without attributing the error to any one pair.
            for edit in insertions
                .iter()
                .filter(|edit| guarded_directive_pair_origins(edit).next().is_some())
            {
                out.pins.extend(edit.subjects.iter().copied());
            }
        }
    }
    out
}
