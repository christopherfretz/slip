//! From the chosen rungs to the image that a comparison reads.
use super::*;
use slip_verify::run::migration::{CandidateReading, CandidateSite, ReaderLists};

pub(super) type Declare<'a> = dyn Fn(&BTreeSet<Digest>, &BTreeSet<Digest>) -> Result<Declared> + 'a;

pub(super) struct Built {
    pub overlay_id: Digest,
    pub overlay: Arc<Overlay>,
    pub lines: LineCounts,
    pub sites: Vec<CandidateSite>,
    /// The judge site of each candidate, in the same order.
    pub choices: Vec<judge_sites::Site>,
    pub declared: Declared,
    pub declared_id: Digest,
}

/// Why a selection has no usable set of edits.
pub(super) struct Refused {
    pub stop: &'static str,
    /// The reducer's first refusals, by cause and place.
    pub why: String,
}

impl From<&'static str> for Refused {
    fn from(stop: &'static str) -> Self {
        Self { stop, why: stop.into() }
    }
}

impl Refused {
    fn of(set: &EditSet) -> Self {
        let path = |file: u64| String::from_utf8_lossy(&set.files[file as usize].path);
        let ranges = set.refusals.iter().map(|r| match r.file {
            Some(file) => format!("{} at {}+{}..{}", r.cause.name(), path(file), r.lo, r.hi),
            None => r.cause.name().to_owned(),
        });
        let inserts = set.insertions.refusals.iter();
        let inserts = inserts.map(|r| format!("{} at {}+{}", r.cause.name(), path(r.file), r.at));
        let why: Vec<_> = ranges.chain(inserts).take(8).collect();
        Self { stop: "pass_abandoned", why: why.join("; ") }
    }
}

impl Projection {
    /// The edits of the chosen rungs, and whether they leave every file as
    /// it was.
    pub(super) fn edits(
        &self,
        basis: &Basis<'_>,
        initial: Option<Digest>,
    ) -> Result<std::result::Result<(Digest, EditSet, bool), Refused>> {
        let (id, set) = if let Some(first_id) = initial {
            (first_id, basis.ordinary.clone())
        } else {
            let (id, set, _) = project(
                basis.store,
                basis.plan_id,
                basis.plan,
                basis.round,
                basis.selection,
                basis.request,
                &basis.args.run,
                &self.ladders,
                basis.refused_surveys,
            )?;
            (id, set)
        };
        let banked = basis.pass.is_some_and(|p| p.bank.is_some());
        let unchanged = set.state == SetState::Refused
            && set.refusals.len() == 1
            && set.refusals[0].cause == Cause::NoEdit
            && set.insertions.refusals.is_empty()
            && (!set.files.is_empty() || banked);
        if !unchanged
            && (set.state != SetState::Accepted
                || !set.refusals.is_empty()
                || !set.insertions.refusals.is_empty())
        {
            return Ok(Err(Refused::of(&set)));
        }
        Ok(if unchanged && banked { Err("no_advance".into()) } else { Ok((id, set, unchanged)) })
    }

    pub(super) fn build(
        &self,
        basis: &Basis<'_>,
        offers: &Offers,
        (id, set, unchanged): (Digest, &EditSet, bool),
        applied: &BTreeSet<Digest>,
        declare: &Declare<'_>,
    ) -> Result<std::result::Result<Built, Refused>> {
        slip_exec::progress::next("image");
        slip_exec::progress::begin("image #", set.edits.len(), "edits");
        slip_exec::progress::note(|| format!("{} units stay in it", applied.len()));
        let actions = offers.sweep_actions(&self.ladders);
        let mut choices = offers.sweep_choices(&actions);
        choices.retain(|site, choice| {
            let Some(retired) = self.withdrawal.retired.get(&site.physical()) else {
                return true;
            };
            let before = choice.joined.readings.len();
            choice.joined.readings.retain(|id, _| !retired.contains(id));
            before == 0 || !choice.joined.readings.is_empty()
        });
        let mut kept = kept_spellings(set, basis.retained.clone())?;
        kept.retain(|(place, _)| set.kept.binary_search(place).is_ok());
        let mut all_kept = kept.clone();
        judge_sites::kept_spellings(set, &choices, &mut all_kept);
        let heads = head_obligations(set, basis.heads)?;
        let blobs = StoreBlobs(basis.store);
        let (mut overlay, lines) = if unchanged {
            (original(set, id, &all_kept, &blobs)?, LineCounts::default())
        } else {
            let built = slip_apply::build_counted(
                set,
                id,
                basis.pass.map_or(&DiskFiles as &dyn slip_apply::Files, |p| p),
                &all_kept,
                &heads,
                &mut |_, bytes| blobs.put(bytes).map(|_| ()),
            );
            match built.map_err(|e| (format!("site ladder apply: {e:?}"), e)) {
                Ok(built) => built,
                // These edits have no image, as when the reducer refuses them.
                Err((why, slip_apply::ApplyError::Invalid(_))) => {
                    return Ok(Err(Refused { stop: "pass_abandoned", why }));
                }
                Err((why, _)) => return Err(Failure::Input(why)),
            }
        };
        if let Some(bank) = basis.pass.and_then(|p| p.bank) {
            crate::migrate_run::passes::include_base(&mut overlay, &bank.overlay);
        }
        let mut sites = judge_sites::bind(set, &mut overlay, &choices, &kept);
        // Keep a retired reader in scope when a shared slot still has
        // other trials. The judge must check its input identity afresh.
        let mut lists = ReaderLists::default();
        for (at, candidate) in choices.keys().zip(&mut sites) {
            if let Some(retired) = self.withdrawal.retired.get(&at.physical())
                && let Some(readers) = &mut candidate.readers
            {
                readers.extend_with(retired.iter().copied(), CandidateReading::BaseInputs);
                readers.share(&mut lists);
            }
        }
        // The readings of the places are not needed for the bytes of the image.
        let choices = choices.into_keys().collect();
        drop(actions);
        overlay.validate().map_err(Failure::Input)?;
        let problem = |e| commands::store_failure(basis.store.root(), &e);
        let overlay_id =
            basis.store.publish_object(Object::Overlay, &overlay.to_bytes()).map_err(problem)?;
        // EDTS NoEdit is an identity image. The judge and the emitted
        // declaration must agree that *all* keys stayed, including any
        // sharing the opening undone for a different, pinned subject.
        let declared = declare(applied, &self.trials.created(set))?;
        let declared_id = basis.store.publish_declared(&declared.to_bytes()).map_err(problem)?;
        let overlay = Arc::new(overlay);
        Ok(Ok(Built { overlay_id, overlay, lines, sites, choices, declared, declared_id }))
    }
}
