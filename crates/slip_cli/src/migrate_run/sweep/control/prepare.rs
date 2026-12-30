//! Build the actual image before the search looks into its judgments.
use super::*;
use slip_exec::progress;

pub(super) struct Prepared {
    pub id: protocol::ImageId,
    pub files: protocol::Files,
    pub overlay: Arc<Overlay>,
    pub lines: LineCounts,
    pub set_id: Digest,
    pub set: EditSet,
    pub sites: Vec<slip_verify::run::migration::CandidateSite>,
    pub choices: Vec<judge_sites::Site>,
    pub declared: Declared,
    /// The units that the image moves.
    pub movers: BTreeSet<Digest>,
    pub frame: Frame,
    pub holds: BTreeMap<Digest, Hold>,
    pub unchanged: bool,
    /// The readers that could not read their definition sets again.
    pub unkeyed: judge_sites::Unkeyed,
}

impl Engine<'_, '_> {
    // A recheck changes the expected keys of the offers. Confine it to a
    // copy, so that a projection which fails leaves the control intact.
    fn rechecked(&mut self, applied: &BTreeSet<Digest>) -> Result<Offers> {
        let affected =
            self.basis
                .tracks
                .iter()
                .filter(|t| {
                    t.inputs.iter().any(|path| {
                        self.context.table.declarations.get(path).is_some_and(|keys| {
                            keys.iter().any(|row| !row.keys.is_disjoint(applied))
                        })
                    })
                })
                .map(|t| t.observer)
                .collect();
        let live = self.movers.difference(applied).copied().collect();
        let mut offers = self.offers.clone();
        // A reader that cannot say what it would find is not asked. The image
        // shows whether that matters: a real collision is an error there.
        let rechecked = offers.recheck_definitions(
            self.basis,
            self.context.rule,
            &live,
            &affected,
            self.err,
        )?;
        offers.adopt(rechecked);
        Ok(offers)
    }

    /// The image of the projection's rungs, or why no image can hold them.
    pub(super) fn prepare(
        &mut self,
        initial: Option<Digest>,
    ) -> Result<std::result::Result<Prepared, Refused>> {
        self.prepare_like(initial, None)
    }

    /// The same, with a frame that shares what is equal with `other`.
    pub(super) fn prepare_like(
        &mut self,
        initial: Option<Digest>,
        other: Option<&Frame>,
    ) -> Result<std::result::Result<Prepared, Refused>> {
        let basis = self.basis;
        if initial.is_none() {
            progress::next("reduce");
            progress::begin("reduce #", basis.selected.len(), "readers");
        }
        let (set_id, set, unchanged) = match self.p.edits(basis, initial)? {
            Ok(edits) => edits,
            Err(why) => return Ok(Err(why)),
        };
        let unmoved = Projection::unchanged_declarations(self.context.table, &set);
        let holds = self.p.base_only(&self.movers, &unmoved, self.context.table);
        let applied: BTreeSet<_> = if unchanged {
            self.movers.clone()
        } else {
            let kept = self.p.pins.union(&self.p.withdrawal.entities);
            kept.chain(holds.keys()).copied().collect()
        };
        let rechecked = if applied.is_empty() { None } else { Some(self.rechecked(&applied)?) };
        let offers = rechecked.as_ref().unwrap_or(self.offers);
        let edits = (set_id, &set, unchanged);
        let built = match self.p.build(basis, offers, edits, &applied, self.declare)? {
            Ok(built) => built,
            Err(why) => return Ok(Err(why)),
        };
        let Built { overlay_id, overlay, lines, sites, choices, declared, declared_id } = built;
        let files: protocol::Files = overlay
            .files
            .iter()
            .filter(|f| f.pre != f.post)
            .map(|f| (f.path.clone(), f.post.content.0))
            .collect();
        self.written.extend(files.keys().cloned());
        let id = protocol::ImageId {
            plan: basis.plan_id.0,
            overlay: overlay_id.0,
            declared: declared_id.0,
        };
        let frame = other.map_or_else(|| Frame::capture(self.p), |o| Frame::like(self.p, o));
        Ok(Ok(Prepared {
            id,
            files,
            overlay,
            lines,
            set_id,
            set,
            sites,
            choices,
            declared,
            movers: self.movers.difference(&applied).copied().collect(),
            frame,
            holds,
            unchanged,
            unkeyed: offers.unkeyed.clone(),
        }))
    }
}
