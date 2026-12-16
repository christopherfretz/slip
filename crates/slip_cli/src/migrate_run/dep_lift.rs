//! Unit 2 coordinator support: parses plan-time dependent-site feedback
//! (`dep_tie:`, `dep_reinstate:`, `dep_released:`), verifies released sites
//! through the judge channel (`strict_patterns: false`), and preserves the
//! accepted floor snapshot for the floor-then-lift loop.

use std::collections::{BTreeSet, HashSet};
use std::ffi::OsString;
use std::io::Write;
use std::sync::Arc;

use slip_apply::{Blobs, LineCounts};
use slip_exec::store::{Object, Store};
use slip_model::declared::Declared;
use slip_model::edits::Place;
use slip_model::editset::EditSet;
use slip_model::migrate::DependentSiteLift;
use slip_model::overlay::Overlay;
use slip_model::{Digest, Observer, Plan};
use slip_reduce::fold::FoldOutput;
use slip_refactor::relocate::requalify::dependent_sites::{
    DEP_REINSTATE_PREFIX, DEP_RELEASED_PREFIX, DEP_TIE_PREFIX,
};
use slip_verify::run::migration::{JudgeInput, MigrationTier};

use super::judge::{self, Driver};
use super::{HeadObligations, RetainedSpellings, UnitTrack, head_obligations, kept_spellings};
use crate::args::{DEFAULT_FINDINGS, DEFAULT_LOCATE, ImageArgs, MigrateRunArgs, VerifyArgs};
use crate::commands::{Failure, Result};
use crate::image::Image;
use crate::transform::store::{DiskFiles, StoreBlobs};

/// One released dependent site recorded by plan workers for reporting and
/// judge-channel reinstatement.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ReleasedSite {
    pub file: Vec<u8>,
    pub lo: u64,
    pub status: String,
    pub lost_names: Vec<String>,
}

/// Plan-time feedback extracted from one round's reduced [`EditSet`].
#[derive(Clone, Debug, Default)]
pub(super) struct Feedback {
    pub ties: Vec<(Digest, Digest)>,
    pub reinstates: Vec<(Vec<u8>, u64)>,
    pub deferred_places: BTreeSet<Place>,
    pub released: Vec<ReleasedSite>,
}

/// Parse `dep_tie:`, `dep_reinstate:`, and `dep_released:` notes from `edit_set.reports`.
pub(super) fn parse_feedback(edit_set: &EditSet) -> Feedback {
    let mut out = Feedback::default();
    for row in &edit_set.reports {
        let Some(place) = row.report.place else { continue };
        let Some(file) = edit_set.files.get(place.file as usize) else { continue };
        let Ok(msg) = std::str::from_utf8(&row.report.message) else { continue };
        if let Some(rest) = msg.strip_prefix(DEP_TIE_PREFIX) {
            if let Some((a_hex, b_hex)) = rest.split_once(':')
                && let (Some(a), Some(b)) = (Digest::from_hex(a_hex), Digest::from_hex(b_hex))
            {
                let pair = if a < b { (a, b) } else { (b, a) };
                out.ties.push(pair);
                out.deferred_places.insert(place);
            }
        } else if msg.starts_with(DEP_REINSTATE_PREFIX) {
            out.reinstates.push((file.path.clone(), place.lo));
            out.deferred_places.insert(place);
        } else if let Some(rest) = msg.strip_prefix(DEP_RELEASED_PREFIX)
            && let Some((status, names)) = rest.split_once(':')
        {
            let lost_names = if names.is_empty() {
                Vec::new()
            } else {
                names.split(',').map(ToOwned::to_owned).collect()
            };
            out.released.push(ReleasedSite {
                file: file.path.clone(),
                lo: place.lo,
                status: status.to_owned(),
                lost_names,
            });
        }
    }
    out.ties.sort_unstable();
    out.ties.dedup();
    out.reinstates.sort_unstable();
    out.reinstates.dedup();
    out.released.sort();
    out.released.dedup();
    out
}

/// Saved floor-phase outcome so the lift phase can never return fewer movers.
pub(super) struct FloorSnapshot {
    pub movers: u64,
    pub edit_set: Option<(Digest, EditSet)>,
    pub fold: FoldOutput,
    pub retained: RetainedSpellings,
    pub heads: HeadObligations,
    pub stop_reason: String,
    pub final_judged: Option<(Digest, Arc<Overlay>, LineCounts)>,
    pub tracks: Vec<UnitTrack>,
    pub pins_adopted: BTreeSet<Digest>,
}

/// Active state of the floor-then-lift selected-route pass.
pub(super) struct LiftState {
    pub active: bool,
    pub lift: DependentSiteLift,
    pub floor: Option<FloorSnapshot>,
    pub judge_passes: u64,
    pub max_judge_passes: u64,
    pub released: Vec<ReleasedSite>,
}

impl LiftState {
    pub fn new(max_judge_passes: u64) -> Self {
        Self {
            active: false,
            lift: DependentSiteLift::default(),
            floor: None,
            judge_passes: 0,
            max_judge_passes,
            released: Vec::new(),
        }
    }

    /// Merge newly discovered ties and reinstatements; returns true if anything grew.
    pub fn absorb_feedback(&mut self, fb: &Feedback) -> bool {
        let mut grew = false;
        let existing_ties: HashSet<(Digest, Digest)> = self.lift.ties.iter().copied().collect();
        for &pair in &fb.ties {
            if !existing_ties.contains(&pair) {
                self.lift.ties.push(pair);
                grew = true;
            }
        }
        if grew {
            self.lift.ties.sort_unstable();
            self.lift.ties.dedup();
        }
        let existing_reinstated: HashSet<(Vec<u8>, u64)> =
            self.lift.reinstated.iter().cloned().collect();
        let mut r_grew = false;
        for site in &fb.reinstates {
            if !existing_reinstated.contains(site) {
                self.lift.reinstated.push(site.clone());
                r_grew = true;
            }
        }
        if r_grew {
            self.lift.reinstated.sort_unstable();
            self.lift.reinstated.dedup();
            grew = true;
        }
        grew
    }
}

/// Verify observers reading any released site under `strict_patterns: false`
/// (step 2r). Returns released `(file, lo)` sites belonging to any observer
/// that failed verification or post-parse, so they can be reinstated.
#[allow(clippy::too_many_arguments, reason = "judge verification pass over released sites")]
pub(super) fn verify_released(
    store: &Store,
    plan: &Plan,
    plan_id: Digest,
    selected: &[Observer],
    tracks: &[UnitTrack],
    args: &MigrateRunArgs,
    (edit_set_id, edit_set): (Digest, &EditSet),
    retained: &RetainedSpellings,
    heads: &HeadObligations,
    released: &[ReleasedSite],
    declared: &Declared,
    driver: &mut Driver,
    err: &mut dyn Write,
) -> Result<Vec<(Vec<u8>, u64)>> {
    if released.is_empty() {
        return Ok(Vec::new());
    }
    let released_files: HashSet<&[u8]> = released.iter().map(|r| r.file.as_slice()).collect();
    let has_affected = tracks
        .iter()
        .any(|track| track.inputs.iter().any(|p| released_files.contains(p.as_slice())));
    if !has_affected {
        return Ok(Vec::new());
    }
    let blobs = StoreBlobs(store);
    let kept = kept_spellings(edit_set, retained.clone())?;
    let head_list = head_obligations(edit_set, heads)?;
    let (overlay, _) = slip_apply::build_counted(
        edit_set,
        edit_set_id,
        &DiskFiles,
        &kept,
        &head_list,
        &mut |_, bytes| blobs.put(bytes).map(|_| ()),
    )
    .map_err(|e| Failure::Input(format!("lift verify overlay: {e:?}")))?;
    let overlay_id = store
        .publish_object(Object::Overlay, &overlay.to_bytes())
        .map_err(|e| crate::commands::store_failure(store.root(), &e))?;
    let image = Image::overlay(overlay_id, Arc::new(overlay));
    // Verify the full `selected` set rather than a subset: closed-world pattern
    // outcome verification and migration_verdicts coverage checks require the
    // complete plan selection.
    let pre_ok = judge::ready_pre_image_for(store, plan_id, selected, args, driver, err)?;
    if !pre_ok {
        return Ok(released.iter().map(|r| (r.file.clone(), r.lo)).collect());
    }
    let decl_id = store
        .publish_declared(&declared.to_bytes())
        .map_err(|e| crate::commands::store_failure(store.root(), &e))?;
    let verify_round = driver.next_verify_round()?;
    let vargs = VerifyArgs {
        plan: OsString::from(plan_id.to_string()),
        round: verify_round,
        declared: None,
        image: ImageArgs::default(),
        overlay: Some(overlay_id),
        findings: DEFAULT_FINDINGS,
        locate: DEFAULT_LOCATE,
        report: None,
        strict_names: false,
        strict_strings: false,
        strict_patterns: false,
        harness_selection: None,
        run: args.run.clone(),
    };
    let (_, report) = crate::verify_cmd::verify_pass(
        &vargs,
        store,
        (plan, plan_id),
        (declared, decl_id),
        &image,
        selected,
        judge::FIRST_JUDGE_ROUND_PUB,
        true,
        err,
    )?;
    let checked = report
        .migration_verdicts(JudgeInput {
            plan: plan_id,
            declared: decl_id,
            round: verify_round,
            overlay: overlay_id,
            sites: &[],
        })
        .ok_or_else(|| Failure::Input("lift verify missing migration verdicts".into()))?;
    let failed_obs: HashSet<Digest> = checked
        .observers
        .iter()
        .filter(|o| o.tier == MigrationTier::Unverified)
        .map(|o| o.observer)
        .collect();
    if failed_obs.is_empty() {
        return Ok(Vec::new());
    }
    let mut bad_files: HashSet<&[u8]> = HashSet::new();
    for track in tracks {
        if failed_obs.contains(&track.observer) {
            for p in &track.inputs {
                if released_files.contains(p.as_slice()) {
                    bad_files.insert(p.as_slice());
                }
            }
        }
    }
    let mut to_reinstate: Vec<(Vec<u8>, u64)> = released
        .iter()
        .filter(|r| bad_files.contains(r.file.as_slice()))
        .map(|r| (r.file.clone(), r.lo))
        .collect();
    to_reinstate.sort_unstable();
    to_reinstate.dedup();
    Ok(to_reinstate)
}

#[cfg(test)]
mod tests {
    use slip_model::FileRef;
    use slip_model::edits::{Report, Severity};
    use slip_model::editset::{EditSet, Reported, SCHEME, SetInsertions, SetState};

    use super::*;

    fn empty_edit_set(file: &[u8], reports: Vec<(u64, &str)>) -> EditSet {
        let mut set = EditSet {
            scheme: SCHEME,
            plan: Digest([0; 32]),
            round: 1,
            transform: Digest([0; 32]),
            basis: Digest([0; 32]),
            state: SetState::Accepted,
            files: vec![FileRef { path: file.to_vec(), content: Digest([0; 32]), size: 0 }],
            subjects: Vec::new(),
            rules: Vec::new(),
            edits: Vec::new(),
            groups: Vec::new(),
            changed: Vec::new(),
            kept: Vec::new(),
            unresolved: Vec::new(),
            refusals: Vec::new(),
            reports: Vec::new(),
            failures: Vec::new(),
            unparsed: Vec::new(),
            counters: Vec::new(),
            instances: Vec::new(),
            unresolved_reasons: Vec::new(),
            insertions: SetInsertions::default(),
            pins: Vec::new(),
            residue: Vec::new(),
        };
        for (lo, msg) in reports {
            set.reports.push(Reported {
                report: Report {
                    place: Some(Place { file: 0, lo, hi: lo + 1 }),
                    severity: Severity::Note,
                    message: msg.as_bytes().to_vec(),
                    attached: false,
                },
                observers: 1,
                first: Vec::new(),
            });
        }
        set
    }

    #[test]
    fn parse_feedback_extracts_ties_reinstates_and_released_canonically() {
        let a = Digest([1; 32]);
        let b = Digest([2; 32]);
        let set = empty_edit_set(
            b"a.h",
            vec![
                (10, &format!("{DEP_TIE_PREFIX}{b}:{a}")),
                (10, &format!("{DEP_TIE_PREFIX}{a}:{b}")),
                (20, &format!("{DEP_REINSTATE_PREFIX}source_order")),
                (30, &format!("{DEP_RELEASED_PREFIX}witnessed:legacy::op,legacy::other")),
                (40, &format!("{DEP_RELEASED_PREFIX}unwitnessed_op:")),
            ],
        );
        let fb = parse_feedback(&set);
        assert_eq!(fb.ties, vec![(a, b)]);
        assert_eq!(fb.reinstates, vec![(b"a.h".to_vec(), 20)]);
        assert!(fb.deferred_places.contains(&Place { file: 0, lo: 10, hi: 11 }));
        assert!(fb.deferred_places.contains(&Place { file: 0, lo: 20, hi: 21 }));
        assert!(!fb.deferred_places.contains(&Place { file: 0, lo: 30, hi: 31 }));
        assert_eq!(fb.released.len(), 2);
        assert_eq!(fb.released[0].status, "witnessed");
        assert_eq!(fb.released[0].lost_names, vec!["legacy::op", "legacy::other"]);
        assert_eq!(fb.released[1].status, "unwitnessed_op");
        assert!(fb.released[1].lost_names.is_empty());
    }

    #[test]
    fn lift_state_absorbs_monotonically_and_deduplicates() {
        let a = Digest([3; 32]);
        let b = Digest([4; 32]);
        let mut st = LiftState::new(3);
        let fb = Feedback {
            ties: vec![(a, b)],
            reinstates: vec![(b"x.h".to_vec(), 42)],
            deferred_places: BTreeSet::new(),
            released: Vec::new(),
        };
        assert!(st.absorb_feedback(&fb));
        // Re-absorbing identical feedback must NOT grow (loop terminates).
        assert!(!st.absorb_feedback(&fb));
        assert_eq!(st.lift.ties, vec![(a, b)]);
        assert_eq!(st.lift.reinstated, vec![(b"x.h".to_vec(), 42)]);
    }
}
