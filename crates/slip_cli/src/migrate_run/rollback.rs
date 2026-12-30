//! WP-474. A run can finish at its verified pre-image after withdrawing
//! the last write. Keep the reducer's refusal and the actual image distinct.
use super::*;
use slip_apply::Files as _;
use slip_model::overlay::{Content, Overlay, OverlayFile};

#[cfg(test)]
mod mixed;
mod readers;

#[derive(Default)]
pub(super) struct Rollback {
    pub readers: BTreeSet<Digest>,
    /// Any bounded repair may make the identity candidate available.
    pub repaired: bool,
    /// A fixed-point withdrawal requires a fully verified remainder.
    pub strict: bool,
    pub trials: publication::Trials,
}

#[derive(Default)]
pub(super) struct Bounds {
    pub guards: (bool, bool),
    pub deferred: BTreeSet<Place>,
    readers: readers::Readers,
}

impl Bounds {
    fn guarded_files(&self, set: &EditSet, sites: &mut BTreeMap<u64, &'static str>) {
        use slip_refactor::relocate::harness::guarded_directive_pair_origins;
        if self.guards.0 {
            for e in &set.insertions.edits {
                if guarded_directive_pair_origins(e).next().is_some() {
                    sites.insert(e.file, "directive_visibility_unknown");
                }
            }
        }
        if self.guards.1 {
            for e in judge::stringized_splits(set) {
                sites.insert(e.file, "stringized_argument_unverified");
            }
        }
    }

    pub fn new(guards: (bool, bool), deferred: BTreeSet<Place>) -> Self {
        Self { guards, deferred, ..Self::default() }
    }

    pub fn collect(
        &mut self,
        set: &EditSet,
        selected: &[Observer],
        maps: &dyn slip_reduce::Shards,
    ) -> Result<()> {
        self.readers.collect(set, selected, maps)
    }
}

#[derive(Default)]
pub(super) struct Retry {
    pub pins: BTreeMap<Digest, &'static str>,
    pub readers: BTreeMap<Digest, &'static str>,
    pub shared: bool,
}

impl Rollback {
    pub fn record(&mut self, repairs: &publication::Repairs, adopted: &BTreeSet<Digest>) {
        if !repairs.frozen.values().any(|f| f.cause == publication::NO_PRE_IMAGE_CAUSE) {
            self.trials.clone_from(&repairs.trials);
            for keys in self.trials.values_mut() {
                keys.retain(|key| !adopted.contains(key));
            }
            self.trials.retain(|_, keys| !keys.is_empty());
        }
        self.repaired |= !repairs.pins.is_empty() || !repairs.withdrawn.is_empty();
        self.readers.extend(&repairs.withdrawn);
    }

    // The untouched base is a candidate only after a bounded repair, once
    // every mover has stayed. If there were no contributing maps, require
    // proof that the run itself withdrew every selected reader.
    pub fn identity(
        &self,
        set: &EditSet,
        movers: &[Digest],
        withheld: &BTreeSet<Digest>,
        tracks: &[UnitTrack],
    ) -> bool {
        self.repaired
            && set.state == SetState::Refused
            && movers.is_empty()
            && set.edits.is_empty()
            && set.insertions.edits.is_empty()
            && set.insertions.refusals.is_empty()
            && set.refusals.iter().any(|r| r.cause == Cause::NoEdit)
            && set.refusals.iter().all(|r| {
                r.cause == Cause::NoEdit
                    || (r.cause == Cause::NoObserver
                        && !tracks.is_empty()
                        && tracks.iter().all(|t| withheld.contains(&t.observer)))
            })
    }

    /// Unverified side evidence may be reported on an ordinary image. A
    /// rollback must actually validate the result before release.
    pub fn holds(&self, verdict: &publication::Verdict, identity: bool) -> bool {
        !(self.strict || identity)
            || (verdict.checked
                && verdict.rejected.is_empty()
                && verdict.no_pre_image.is_empty()
                && verdict.unverified.is_empty())
    }

    fn observes(&self, path: &[u8], tracks: &[UnitTrack]) -> bool {
        !self.readers.is_empty()
            && tracks.iter().any(|t| self.readers.contains(&t.observer) && t.inputs.contains(path))
    }

    pub fn observed_write(&self, set: &EditSet, tracks: &[UnitTrack]) -> bool {
        Self::writes(set).any(|(file, _)| self.observes(&set.files[file as usize].path, tracks))
    }

    pub fn writes(set: &EditSet) -> impl Iterator<Item = (u64, &[Digest])> {
        set.edits
            .iter()
            .map(|e| (e.file, e.subjects.as_slice()))
            .chain(set.insertions.edits.iter().map(|e| (e.file, e.subjects.as_slice())))
    }

    // Called only at a fixed point. A named live subject wins over reader
    // withdrawal. Never infer a reader from a sample of the first eight or
    // from another input in a translation unit.
    pub fn retry(
        &self,
        set: &EditSet,
        tracks: &[UnitTrack],
        movers: &[Digest],
        step: &Step,
        bounds: &Bounds,
        adopted: &BTreeSet<Digest>,
    ) -> Option<Retry> {
        let mut retry = Retry::default();
        let mut sites = BTreeMap::new();
        let mut global = None;
        let live = |key: &Digest| movers.binary_search(key).is_ok() && !adopted.contains(key);
        match step {
            Step::Stop("pin_none" | "stuck") => {
                for (cause, reason, file, subject, count, first) in set
                    .refusals
                    .iter()
                    // The judge has deferred these choices until after
                    // the other refusal is repaired. Keep them available.
                    .filter(|r| {
                        !r.file.is_some_and(|file| {
                            bounds.deferred.contains(&Place { file, lo: r.lo, hi: r.hi })
                        })
                    })
                    .map(|r| (r.cause, r.reason, r.file, r.subject, r.observers, &r.first))
                    .chain(set.insertions.refusals.iter().map(|r| {
                        (r.cause, r.reason, Some(r.file), r.subject, r.observers, &r.first)
                    }))
                {
                    if cause == Cause::NoEdit {
                        continue;
                    }
                    let why =
                        if cause == Cause::SiteRefused { reason.name() } else { cause.name() };
                    if let Some(key) = subject.filter(live) {
                        retry.pins.insert(key, why);
                    } else if let Some(readers) = bounds.readers.get((cause, subject)) {
                        if cause != Cause::HeaderUnits && readers.len() as u64 != count {
                            global = Some(why);
                        } else {
                            for observer in readers.difference(&self.readers) {
                                retry.readers.insert(*observer, why);
                            }
                        }
                    } else if count > 0 && count == first.len() as u64 {
                        // The whole reader set is recorded. A sample alone
                        // cannot justify excluding unlisted readers.
                        for observer in first {
                            if !tracks.iter().any(|t| &t.observer == observer) {
                                global = Some(why);
                            } else if !self.readers.contains(observer) {
                                retry.readers.insert(*observer, why);
                            }
                        }
                    } else if let Some(file) = file {
                        sites.insert(file, why);
                    } else {
                        global = Some(why);
                    }
                }
                bounds.guarded_files(set, &mut sites);
            }
            Step::Stop("refusal_free" | "rq_unemitted") if !self.readers.is_empty() => {
                for (file, subjects) in Self::writes(set) {
                    if self.observes(&set.files[file as usize].path, tracks) {
                        retry.shared = true;
                        sites.insert(file, "shared_with_held_reader");
                        for &key in subjects {
                            if live(&key) {
                                retry.pins.insert(key, "shared_with_held_reader");
                            }
                        }
                    }
                }
            }
            _ => return None,
        }
        if !retry.pins.is_empty() {
            retry.readers.clear();
            return Some(retry);
        }
        for (file, cause) in sites {
            let path = &set.files.get(file as usize)?.path;
            let mut found = false;
            for track in tracks.iter().filter(|t| t.inputs.contains(path)) {
                found = true;
                if !self.readers.contains(&track.observer) {
                    retry.readers.insert(track.observer, cause);
                }
            }
            if !found {
                global = Some(cause);
            }
        }
        // A global refusal with no narrower bound covers the selection.
        // Recheck the identity candidate under the same strict gate.
        if let Some(cause) = global {
            for track in tracks {
                if !self.readers.contains(&track.observer) {
                    retry.readers.entry(track.observer).or_insert(cause);
                }
            }
        }
        (!retry.readers.is_empty()).then_some(retry)
    }
}

// The last reader may have been withheld. In that case the reduction
// contains no file table. The plan's main files still bind the base.
pub(super) fn original(
    id: Digest,
    selected: &[Observer],
    blobs: &StoreBlobs<'_>,
) -> Result<Overlay> {
    let mut files = BTreeMap::new();
    for main in selected.iter().map(|o| &o.main) {
        if files.contains_key(&main.path) {
            continue;
        }
        let bytes = DiskFiles.read(&main.path).map_err(|e| Failure::Input(e.to_string()))?;
        if bytes.len() as u64 != main.size || content_digest(&bytes) != main.content {
            return Err(Failure::Input("migration base changed during rollback".into()));
        }
        blobs.put(&bytes).map_err(|e| Failure::Input(e.to_string()))?;
        let pre = Content { size: main.size, content: main.content };
        files.insert(
            main.path.clone(),
            OverlayFile { path: main.path.clone(), pre, post: pre, spans: vec![] },
        );
    }
    let image = Overlay {
        edits: id,
        files: files.into_values().collect(),
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    image.validate().map_err(Failure::Input)?;
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::super::tests::track;
    use super::*;
    use slip_model::edits::Reason;
    use slip_model::editset::Refusal;

    fn refused(cause: Cause) -> EditSet {
        let json =
            json::parse(include_bytes!("../../../slip_model/tests/golden/editset.json")).unwrap();
        let mut set = EditSet::from_json(&json).unwrap();
        set.state = SetState::Refused;
        set.refusals = vec![Refusal {
            cause,
            file: None,
            subject: None,
            display: None,
            reason: Reason::None,
            macro_site: None,
            other: None,
            observers: 0,
            first: vec![],
            lo: 0,
            hi: 0,
        }];
        set
    }

    #[test]
    fn wp474_only_a_bounded_empty_reduction_can_verify_base() {
        let mut set = refused(Cause::NoEdit);
        let tracks = [track()];
        let held = BTreeSet::from([tracks[0].observer]);
        let mut rollback = Rollback::default();
        let write = set.edits[0].clone();
        set.edits.clear();
        assert!(!rollback.identity(&set, &[], &held, &tracks));
        rollback.repaired = true;
        assert!(rollback.identity(&set, &[], &held, &tracks));
        assert!(!rollback.identity(&set, &[Digest([1; 32])], &held, &tracks));
        set.refusals.push(Refusal { cause: Cause::NoObserver, ..set.refusals[0].clone() });
        assert!(!rollback.identity(&set, &[], &BTreeSet::new(), &tracks));
        assert!(!rollback.identity(&set, &[], &held, &[]));
        assert!(rollback.identity(&set, &[], &held, &tracks));
        set.refusals[1].cause = Cause::FileDiffers;
        assert!(!rollback.identity(&set, &[], &held, &tracks));
        set.refusals.pop();
        set.edits.push(write);
        assert!(!rollback.identity(&set, &[], &held, &tracks));
        set.edits.clear();
        set.refusals.clear();
        assert!(!rollback.identity(&set, &[], &held, &tracks));
    }

    #[test]
    fn wp474_final_check_must_hold_after_rollback() {
        let mut rollback = Rollback { repaired: true, ..Rollback::default() };
        let mut verdict = publication::Verdict::default();
        assert!(rollback.holds(&verdict, false));
        assert!(!rollback.holds(&verdict, true));
        rollback.strict = true;
        assert!(!rollback.holds(&verdict, false));
        verdict.checked = true;
        assert!(rollback.holds(&verdict, false));
        verdict.unverified.insert(track().observer);
        assert!(!rollback.holds(&verdict, false));
        verdict.unverified.clear();
        verdict.no_pre_image.insert(track().observer);
        assert!(!rollback.holds(&verdict, false));
        verdict.no_pre_image.clear();
        verdict.rejected.insert(track().observer, publication::Rejection::default());
        assert!(!rollback.holds(&verdict, false));
    }

    /// WP-794: a reader that verify cannot decide holds back a strict rollback
    /// until the comparison of what is emitted accepts it, and only that one.
    #[test]
    fn wp794_a_strict_rollback_holds_with_a_covered_reader() {
        let rollback = Rollback { strict: true, repaired: true, ..Rollback::default() };
        let readers = [track().observer, Digest([77; 32])];
        let mut verdict = publication::Verdict { checked: true, ..Default::default() };
        verdict.unverified.extend(readers);
        verdict.unaccepted.extend(readers);
        verdict.nomination_only.extend(readers);
        for (left, reader) in [(1, readers[0]), (0, readers[1])] {
            assert!(!rollback.holds(&verdict, false));
            verdict.accept(&second::tests::covered(reader));
            assert!(!verdict.unaccepted.contains(&reader));
            let lists = [&verdict.unaccepted, &verdict.unverified, &verdict.nomination_only];
            assert_eq!(lists.map(BTreeSet::len), [left; 3]);
        }
        assert!(rollback.holds(&verdict, false));
    }

    #[test]
    fn wp474_subject_then_reader_then_selection() {
        let mut set = refused(Cause::NameTaken);
        let mut first = track();
        let other = Digest([28; 32]);
        first.inputs.insert(set.files[0].path.clone());
        let mut second = track();
        second.observer = other;
        let tracks = [first, second];
        let key = Digest([30; 32]);
        let rollback = Rollback::default();
        let run = |set: &EditSet, step| {
            rollback.retry(
                set,
                &tracks,
                &[key],
                &Step::Stop(step),
                &Bounds::default(),
                &BTreeSet::new(),
            )
        };
        assert_eq!(run(&set, "pin_none").unwrap().readers.len(), tracks.len());
        set.refusals[0].file = Some(0);
        set.refusals[0].subject = Some(key);
        for step in ["pin_none", "stuck"] {
            let retry = run(&set, step).unwrap();
            assert_eq!(retry.pins, BTreeMap::from([(key, "name_taken")]));
            assert!(retry.readers.is_empty());
        }
        assert!(run(&set, "max_rounds").is_none());
        set.refusals[0].subject = None;
        assert_eq!(
            run(&set, "stuck").unwrap().readers,
            BTreeMap::from([(tracks[0].observer, "name_taken")])
        );
        set.refusals[0].file = None;
        set.refusals[0].first = vec![other];
        set.refusals[0].observers = 2;
        assert_eq!(run(&set, "pin_none").unwrap().readers.len(), tracks.len());
        set.refusals[0].observers = 1;
        assert_eq!(run(&set, "pin_none").unwrap().readers, BTreeMap::from([(other, "name_taken")]));
    }

    #[test]
    fn wp474_global_or_unread_refusal_withdraws_the_selection_for_verification() {
        let tracks = [track(), UnitTrack { observer: Digest([41; 32]), ..track() }];
        for cause in [Cause::NoSubject, Cause::RuleConflict, Cause::NoObserver, Cause::FileDiffers]
        {
            let mut set = refused(cause);
            if cause == Cause::FileDiffers {
                set.refusals[0].file = Some(0);
                assert!(tracks.iter().all(|t| !t.inputs.contains(&set.files[0].path)));
            }
            let retry = Rollback::default()
                .retry(
                    &set,
                    &tracks,
                    &[],
                    &Step::Stop("pin_none"),
                    &Bounds::default(),
                    &BTreeSet::new(),
                )
                .unwrap();
            assert_eq!(retry.readers, tracks.iter().map(|t| (t.observer, cause.name())).collect());
        }
    }

    #[test]
    fn wp474_guarded_pair_and_stringized_floors_retain_their_reader() {
        use slip_model::edits::{Piece, Side, TokenRange, tiers};
        use slip_refactor::relocate::harness::STRINGIZED_SPLIT_NOTE;
        let mut set = refused(Cause::NoEdit);
        set.state = SetState::Accepted;
        set.refusals.clear();
        let edit = &set.edits[0];
        let mut reader = track();
        reader.inputs.insert(set.files[edit.file as usize].path.clone());
        let id = reader.observer;
        set.reports[0].report.place = Some(Place { file: edit.file, lo: edit.lo, hi: edit.hi });
        set.reports[0].report.message = STRINGIZED_SPLIT_NOTE.to_vec();
        set.insertions.edits.push(slip_model::editset::InsertEdit {
            file: edit.file,
            at: 10,
            rank: 0,
            side: Side::After,
            token: TokenRange { lo: 9, hi: 10 },
            pieces: vec![Piece::Literal(vec![b'x'])],
            subjects: vec![],
            observers: 1,
            votes: 1,
            first: vec![id],
            tiers: tiers::T0,
            macro_site: None,
            notes: vec![b"guarded_directive_pair: 3".to_vec()],
        });
        let tracks = [reader];
        let run = |guards| {
            Rollback::default().retry(
                &set,
                &tracks,
                &[],
                &Step::Stop("stuck"),
                &Bounds { guards, ..Bounds::default() },
                &BTreeSet::new(),
            )
        };
        assert!(run((false, false)).is_none());
        assert_eq!(
            run((true, false)).unwrap().readers,
            BTreeMap::from([(id, "directive_visibility_unknown")])
        );
        assert_eq!(
            run((false, true)).unwrap().readers,
            BTreeMap::from([(id, "stringized_argument_unverified")])
        );
    }

    #[test]
    fn wp474_strict_hold_withdraws_only_new_unverified_readers() {
        let [held, plain, nomination, gap, clean] = [1, 2, 3, 4, 5].map(|n| Digest([n; 32]));
        let mut tracks =
            [held, plain, nomination, gap, clean].map(|observer| UnitTrack { observer, ..track() });
        let verdict = publication::Verdict {
            checked: true,
            no_pre_image: BTreeSet::from([gap]),
            unverified: BTreeSet::from([held, plain, nomination]),
            nomination_only: BTreeSet::from([nomination]),
            ..publication::Verdict::default()
        };
        let mut rollback = Rollback { strict: true, repaired: true, ..Rollback::default() };
        rollback.readers.insert(held);
        let shared = Retry { shared: true, ..Retry::default() };
        let repairs =
            publication::strict_repair(&verdict, &rollback.readers, &mut tracks, 3, Some(&shared))
                .unwrap();
        assert_eq!(repairs.withdrawn, BTreeSet::from([plain, nomination]));
        assert_eq!(repairs.frozen.len(), 2);
        assert_eq!(repairs.frozen[&plain].cause, "unverified");
        assert_eq!(repairs.frozen[&nomination].cause, "nomination_only");
        assert_eq!(repairs.frozen[&plain].round, 3);
        assert!(tracks[1].refusal_reasons.contains("unverified"));
        assert!(tracks[2].refusal_reasons.contains("nomination_only"));
        rollback.record(&repairs, &BTreeSet::new());
        assert_eq!(rollback.readers, verdict.unverified);
        // All three are held now. Repeating the same verdict cannot
        // grow the round limit or turn an unverified image into a pass.
        assert!(!rollback.holds(&verdict, false));
        for retry in [None, Some(&Retry::default())] {
            let again =
                publication::strict_repair(&verdict, &rollback.readers, &mut tracks, 4, retry)
                    .unwrap();
            assert!(again.is_empty());
        }
    }

    #[test]
    fn wp474_a_shared_write_cannot_reenter_a_held_reader() {
        let mut set = refused(Cause::NoEdit);
        set.edits.truncate(1);
        let edit = &set.edits[0];
        let key = edit.subjects[0];
        let mut first = track();
        first.inputs.insert(set.files[edit.file as usize].path.clone());
        let mut second = track();
        second.observer = Digest([22; 32]);
        second.inputs = first.inputs.clone();
        let tracks = [first, second];
        let mut rollback = Rollback::default();
        assert!(!rollback.observed_write(&set, &tracks));
        rollback.readers.insert(tracks[0].observer);
        assert!(rollback.observed_write(&set, &tracks));
        let run = |movers: &[Digest]| {
            rollback
                .retry(
                    &set,
                    &tracks,
                    movers,
                    &Step::Stop("refusal_free"),
                    &Bounds::default(),
                    &BTreeSet::new(),
                )
                .unwrap()
        };
        let pin = run(&[key]);
        assert!(pin.shared && pin.readers.is_empty());
        // The publication gate has no new reader to withdraw, but the
        // remaining writer can still be pinned by the shared retry.
        let verdict = publication::Verdict {
            checked: true,
            unverified: rollback.readers.clone(),
            ..publication::Verdict::default()
        };
        assert!(
            publication::strict_repair(
                &verdict,
                &rollback.readers,
                &mut tracks.clone(),
                2,
                Some(&pin),
            )
            .is_none()
        );
        assert_eq!(pin.pins, BTreeMap::from([(key, "shared_with_held_reader")]));
        assert_eq!(
            run(&[]).readers,
            BTreeMap::from([(tracks[1].observer, "shared_with_held_reader")])
        );
    }
}
