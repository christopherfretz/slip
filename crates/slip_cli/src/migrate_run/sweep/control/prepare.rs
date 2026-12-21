//! Materialize the actual image before searching the judgment cache.
use super::*;
impl Engine<'_, '_> {
    pub(super) fn prepare(&mut self, initial: Option<Digest>) -> Result<Option<Prepared>> {
        let basis = self.basis;
        let movers = &self.movers;
        let context = self.context;
        let previous_stays = BTreeSet::new();
        self.p.trials.share_anchors(&mut self.p.ladders);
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
                basis.args.run.jobs.unwrap_or(1).max(1),
                &self.p.ladders,
            )?;
            (id, set)
        };
        let unchanged = set.state == SetState::Refused
            && set.refusals.len() == 1
            && set.refusals[0].cause == Cause::NoEdit
            && set.insertions.refusals.is_empty()
            && (!set.files.is_empty() || basis.pass.is_some_and(|p| p.bank.is_some()));
        if !unchanged
            && (set.state != SetState::Accepted
                || !set.refusals.is_empty()
                || !set.insertions.refusals.is_empty())
        {
            return Ok(None);
        }
        if unchanged && basis.pass.is_some_and(|p| p.bank.is_some()) {
            return Ok(None);
        }
        let stays = self
            .p
            .pins
            .union(&self.p.withdrawal.entities)
            .chain(&self.p.shared_writes)
            .copied()
            .collect();
        let applied = if unchanged { movers } else { &stays };
        if applied != &previous_stays {
            let delta: BTreeSet<_> =
                applied.symmetric_difference(&previous_stays).copied().collect();
            let affected = basis
                .tracks
                .iter()
                .filter(|t| {
                    t.inputs.iter().any(|path| {
                        context.table.declarations.get(path).is_some_and(|keys| {
                            keys.iter().any(|row| !row.keys.is_disjoint(&delta))
                        })
                    })
                })
                .map(|t| t.observer)
                .collect();
            let live = movers.difference(applied).copied().collect();
            if let Some(failure) =
                self.offers.recheck_definitions(basis, context.rule, &live, &affected)?
            {
                let _ = failure;
                return Ok(None);
            }
        }
        let actions = self.offers.sweep_actions(&self.p.ladders);
        let mut choices = self.offers.sweep_choices(&actions);
        choices.retain(|site, choice| {
            let Some(retired) = self.p.withdrawal.retired.get(&site.physical()) else {
                return true;
            };
            let before = choice.joined.readings.len();
            choice.joined.readings.retain(|id, _| !retired.contains(id));
            before == 0 || !choice.joined.readings.is_empty()
        });
        let mut kept = kept_spellings(&set, basis.retained.clone())?;
        kept.retain(|(place, _)| set.kept.binary_search(place).is_ok());
        let mut all_kept = kept.clone();
        judge_sites::kept_spellings(&set, &choices, &mut all_kept);
        let heads = head_obligations(&set, basis.heads)?;
        let blobs = StoreBlobs(basis.store);
        let (mut overlay, lines) = if unchanged {
            (original(&set, id, &all_kept, &blobs)?, LineCounts::default())
        } else {
            slip_apply::build_counted(
                &set,
                id,
                basis.pass.map_or(&DiskFiles as &dyn slip_apply::Files, |p| p),
                &all_kept,
                &heads,
                &mut |_, bytes| blobs.put(bytes).map(|_| ()),
            )
            .map_err(|e| Failure::Input(format!("site ladder apply: {e:?}")))?
        };
        if let Some(bank) = basis.pass.and_then(|p| p.bank) {
            crate::migrate_run::passes::include_base(&mut overlay, &bank.overlay);
        }
        let mut sites = judge_sites::bind(&set, &mut overlay, &choices, &kept);
        // Keep a retired reader in scope when a shared slot still has
        // other trials. The judge must check its input identity afresh.
        for (at, candidate) in choices.keys().zip(&mut sites) {
            if let Some(retired) = self.p.withdrawal.retired.get(&at.physical())
                && let Some(readers) = &mut candidate.readers
            {
                for &id in retired {
                    readers.insert(id, slip_verify::run::migration::CandidateReading::BaseInputs);
                }
            }
        }
        overlay.validate().map_err(Failure::Input)?;
        let problem = |e| commands::store_failure(basis.store.root(), &e);
        let overlay_id =
            basis.store.publish_object(Object::Overlay, &overlay.to_bytes()).map_err(problem)?;
        let overlay = Arc::new(overlay);

        let created = self
            .discovered
            .get(&overlay_id)
            .cloned()
            .unwrap_or_else(|| self.p.trials.created(&set));
        let declared = (self.declare)(applied, &created)?;
        let declared_id = basis.store.publish_declared(&declared.to_bytes()).map_err(problem)?;
        let files = overlay
            .files
            .iter()
            .filter(|f| f.pre != f.post)
            .map(|f| (f.path.clone(), f.post.content.0))
            .collect();
        Ok(Some(Prepared {
            id: protocol::ImageId {
                plan: basis.plan_id.0,
                overlay: overlay_id.0,
                declared: declared_id.0,
            },
            files,
            overlay,
            set_id: id,
            applied: applied.clone(),
            set,
            sites,
            lines,
            unchanged,
            choices: choices.keys().map(judge_sites::Site::physical).collect(),
            ordinary_sites: choices.into_keys().collect(),
            frame: Frame::capture(self.p),
        }))
    }
}
