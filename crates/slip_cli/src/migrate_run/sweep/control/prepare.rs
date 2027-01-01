//! Build the actual image before the search looks into its judgments.
use super::*;
use crate::migrate_run::reread::{self, Answered, Question};
use slip_exec::progress;

pub(super) struct Prepared {
    pub id: protocol::ImageId,
    pub files: protocol::Files,
    /// Without its roles if the image is settled.
    pub overlay: Arc<Overlay>,
    pub lines: LineCounts,
    pub set_id: Digest,
    pub set: EditSet,
    /// `None` if the image is settled.
    pub sites: Option<Vec<slip_verify::run::migration::CandidateSite>>,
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

impl Prepared {
    /// Lets go of what only a judgment of the image reads: who reads each place, and in
    /// which role each reader has a spelling (WP-1050). The store has the whole overlay.
    pub fn settle(&mut self) {
        self.sites = None;
        if let Some(overlay) = Arc::get_mut(&mut self.overlay) {
            overlay.spelling_roles = Vec::new();
        }
    }

    /// The places with their readers, for a judgment.
    pub fn judged_sites(&self) -> Result<&[slip_verify::run::migration::CandidateSite]> {
        let sites = self.sites.as_deref();
        sites.ok_or_else(|| Failure::Input("the image was judged before".into()))
    }

    /// The whole overlay of the image, as the judgment read it.
    pub fn stored_overlay(&self, store: &Store) -> Result<Arc<Overlay>> {
        let image = crate::image::read_overlay(store, &Digest(self.id.overlay));
        let image = image.map_err(Failure::Input)?;
        Ok(image.shared_overlay().expect("an image of the overlay form").1)
    }
}

/// The edits of a projection and what stays with them, without the image.
struct Edited<'a> {
    set_id: Digest,
    set: EditSet,
    unchanged: bool,
    holds: BTreeMap<Digest, Hold>,
    applied: BTreeSet<Digest>,
    /// `Projection::held` with these edits.
    held: BTreeMap<Digest, Hold>,
    /// What the readers are asked about what stays. None if nothing stays.
    question: Option<Question<'a>>,
}

/// A unit whose image is built after the readers answered (WP-1048).
enum Waiting<'a> {
    /// The control does not take the steps.
    NotApplied,
    /// No edits can hold them.
    Refused,
    Edited(Box<Edited<'a>>),
}

impl<'b> Engine<'_, 'b> {
    fn question(&self, applied: &BTreeSet<Digest>) -> Question<'b> {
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
        Question { live, wanted: self.offers.wanted(self.basis.selected, &affected) }
    }

    fn ask(&mut self, questions: &[Question<'_>]) -> Result<Vec<Answered>> {
        let held = &mut self.driver.rereads;
        reread::ask(self.basis, self.context.rule, held, questions, self.err)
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
        match self.edited(initial)? {
            Ok(edited) => self.imaged(edited, None, other),
            Err(why) => Ok(Err(why)),
        }
    }

    /// The images of `control` with each of `units` alone, one after the other in their
    /// order. All that the readers have to say about them is asked at once. A unit that
    /// waits for it keeps its edits, and is applied again for its image.
    pub(super) fn prepare_each(
        &mut self,
        control: &Frame,
        units: &[Unit],
        each: protocol::Each<'_, Self, Prepared>,
    ) -> Result<()> {
        let mut waiting = Vec::new();
        // It ends the run after the units before it.
        let mut ended = Ok(());
        for (n, unit) in units.iter().enumerate() {
            progress::note(|| format!("projection {} of {}", n + 1, units.len()));
            let next = if self.apply(control, unit.deltas.iter()) {
                match self.edited(None) {
                    Ok(Ok(edited)) => Waiting::Edited(Box::new(edited)),
                    Ok(Err(_)) => Waiting::Refused,
                    Err(why) => {
                        ended = Err(why);
                        break;
                    }
                }
            } else {
                Waiting::NotApplied
            };
            let open = match &next {
                Waiting::Edited(e) => {
                    e.question.as_ref().is_some_and(|q| !self.driver.rereads.has(self.basis, q))
                }
                _ => false,
            };
            if open || !waiting.is_empty() {
                waiting.push((n, next));
            } else {
                let image = self.alone(next, None, (control, unit))?;
                each(self, n, image);
            }
        }
        let mut questions = Vec::new();
        for (_, unit) in &mut waiting {
            if let Waiting::Edited(e) = unit {
                questions.extend(e.question.take());
            }
        }
        let answers = if questions.is_empty() { Vec::new() } else { self.ask(&questions)? };
        let mut answers = questions.into_iter().zip(answers);
        for (n, unit) in waiting {
            self.apply(control, units[n].deltas.iter());
            let mut answered = None;
            if let Waiting::Edited(e) = &unit {
                self.p.held.clone_from(&e.held);
                if !e.applied.is_empty() {
                    answered = answers.next();
                }
            }
            let image = self.alone(unit, answered, (control, &units[n]))?;
            #[cfg(test)]
            fault::waited(self.p, image.as_ref(), (n, units.len()), self.err);
            each(self, n, image);
        }
        ended
    }

    /// The image of a unit that was just applied to `control`.
    fn alone(
        &mut self,
        unit: Waiting<'_>,
        answered: Option<(Question<'_>, Answered)>,
        (control, steps): (&Frame, &Unit),
    ) -> Result<Option<Prepared>> {
        let image = match unit {
            Waiting::NotApplied => return Ok(None),
            Waiting::Refused => None,
            Waiting::Edited(edited) => self.imaged(*edited, answered, Some(control))?.ok(),
        };
        self.projected(image.as_ref(), std::slice::from_ref(steps));
        Ok(image)
    }

    fn edited(
        &mut self,
        initial: Option<Digest>,
    ) -> Result<std::result::Result<Edited<'b>, Refused>> {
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
        let question = (!applied.is_empty()).then(|| self.question(&applied));
        let held = self.p.held.clone();
        #[cfg(test)]
        let held = fault::marked(held, set_id);
        Ok(Ok(Edited { set_id, set, unchanged, holds, applied, held, question }))
    }

    /// `answered` is the question of `edited` with its answers, if it was asked before.
    fn imaged(
        &mut self,
        edited: Edited<'_>,
        answered: Option<(Question<'_>, Answered)>,
        other: Option<&Frame>,
    ) -> Result<std::result::Result<Prepared, Refused>> {
        let basis = self.basis;
        let Edited { set_id, set, unchanged, holds, applied, question, .. } = edited;
        let answered = match question {
            Some(question) => {
                let mut answers = self.ask(std::slice::from_ref(&question))?;
                answers.pop().map(|answers| (question, answers))
            }
            None => answered,
        };
        // A recheck changes the expected keys of the offers. Confine it to a
        // copy, so that a projection which fails leaves the control intact.
        let rechecked = match answered {
            Some((question, answers)) => {
                let read = |observer: &_, sites: &_| answers.of(observer, sites);
                let mut offers = self.offers.clone();
                // A reader that cannot say what it would find is not asked. The image
                // shows whether that matters: a real collision is an error there.
                offers.adopt(question.wanted.answers(read)?);
                Some(offers)
            }
            None => None,
        };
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
            sites: Some(sites),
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

/// For the `wp530_driver` test executable only, where every unit waits
/// ([`reread::loses_held`]).
#[cfg(test)]
mod fault {
    use super::*;

    /// What a unit's edits hold back, with an entry that no other edits have. Nothing
    /// reads it but [`waited`].
    pub(super) fn marked(mut held: BTreeMap<Digest, Hold>, set: Digest) -> BTreeMap<Digest, Hold> {
        if reread::loses_held() {
            held.insert(set, Hold::shared(&site(b"", 0, 0), set));
        }
        held
    }

    /// The image of a unit that waited was built with what its own edits hold back.
    pub(super) fn waited(
        p: &Projection,
        image: Option<&Prepared>,
        (n, of): (usize, usize),
        err: &mut dyn Write,
    ) {
        if reread::loses_held() {
            assert!(image.is_none_or(|image| p.held.contains_key(&image.set_id)), "unit {n}");
            let _ = writeln!(err, "slip: waited: unit {n} of {of}");
        }
    }
}
