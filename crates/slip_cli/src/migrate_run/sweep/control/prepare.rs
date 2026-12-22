//! Build the actual image before the search looks into its judgments.
use super::*;
use image::Refused;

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
    pub frame: Frame,
    pub holds: BTreeMap<Digest, Hold>,
    pub unchanged: bool,
}

/// The edits of a selection, before any image is built.
struct Selected {
    set_id: Digest,
    set: EditSet,
    unchanged: bool,
    holds: BTreeMap<Digest, Hold>,
    applied: BTreeSet<Digest>,
    /// Absent when the offers of the plan stand.
    offers: Option<Offers>,
}

impl Engine<'_, '_> {
    // A recheck changes the expected keys of the offers. Confine it to a
    // copy, so that a projection which fails leaves the control intact.
    fn rechecked(&self, applied: &BTreeSet<Digest>) -> Result<Option<Offers>> {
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
        let failure =
            offers.recheck_definitions(self.basis, self.context.rule, &live, &affected)?;
        Ok(failure.is_none().then_some(offers))
    }

    fn select(
        &mut self,
        initial: Option<Digest>,
    ) -> Result<std::result::Result<Selected, Refused>> {
        let basis = self.basis;
        let (set_id, set, unchanged) = match self.p.edits(basis, initial)? {
            Ok(edits) => edits,
            Err(why) => return Ok(Err(why)),
        };
        let unmoved = Projection::unchanged_declarations(self.context.table, &set);
        let holds = self.p.base_only(&self.movers, &unmoved, self.context.table);
        let applied = if unchanged {
            self.movers.clone()
        } else {
            let kept = self.p.pins.union(&self.p.withdrawal.entities);
            kept.chain(holds.keys()).copied().collect()
        };
        let rechecked = if applied.is_empty() {
            None
        } else {
            let Some(offers) = self.rechecked(&applied)? else {
                let why = "a definition is not the one that was planned".into();
                return Ok(Err(Refused { stop: "pass_abandoned", why }));
            };
            Some(offers)
        };
        Ok(Ok(Selected { set_id, set, unchanged, holds, applied, offers: rechecked }))
    }

    /// Why the projection's rungs have no image, if they have none.
    pub(super) fn refused(&mut self) -> Result<Option<String>> {
        Ok(self.select(None)?.err().map(|refused| refused.why))
    }

    /// The image of the projection's rungs.
    pub(super) fn prepare(
        &mut self,
        initial: Option<Digest>,
    ) -> Result<std::result::Result<Prepared, Refused>> {
        let basis = self.basis;
        let selected = match self.select(initial)? {
            Ok(selected) => selected,
            Err(why) => return Ok(Err(why)),
        };
        let Selected { set_id, set, unchanged, holds, applied, offers } = selected;
        let offers = offers.as_ref().unwrap_or(self.offers);
        let built =
            self.p.build(basis, offers, (set_id, &set, unchanged), &applied, self.declare)?;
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
        let frame = Frame::capture(self.p);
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
            frame,
            holds,
            unchanged,
        }))
    }
}
