//! After the last choice, propose file resets to the judgment ledger.
//! No new candidate enters this phase. A harmful reset can be retried
//! only with a strictly larger set of edited files.
use super::*;
use crate::migrate_run::UnitTrack;
use slip_reduce::fold::{FrozenFile, FrozenMapFailure, FrozenObserver, Physical};

#[derive(Clone, Default)]
pub(super) struct Withdrawal {
    pub(super) readers: BTreeMap<Digest, FrozenObserver>,
    pub(super) entities: BTreeSet<Digest>,
    pub(super) rechecks: Vec<u64>,
    pub(super) events: Vec<Value>,
    pub(super) file_event: Option<u64>,
    pub(super) last_files: BTreeMap<Vec<u8>, BTreeSet<Digest>>,
    /// Only the judged-control report requests the inputs of a reset.
    pub(super) cost_files: Option<BTreeMap<Vec<u8>, BTreeSet<Digest>>>,
    pub(super) start: Option<u64>,
    initial_readers: BTreeSet<Digest>,
    pub(super) retired: BTreeMap<Site, BTreeSet<Digest>>,
}

// Dependency withdrawals belong to the full trial history. A new map
// replaces the current file resets but keeps these earlier decisions.
#[derive(Default)]
pub(super) struct Dependencies {
    pub(super) events: Vec<Value>,
    pub(super) readers: BTreeSet<Digest>,
}

fn path(at: &Site) -> &[u8] {
    match at {
        Site::Range(r) => &r.path,
        Site::Insert(i) => &i.path,
    }
}

fn ids(keys: impl Iterator<Item = Digest>) -> Value {
    Value::Array(keys.map(|k| Value::Str(k.to_string())).collect())
}

impl Withdrawal {
    pub(super) fn frozen(self) -> Vec<FrozenObserver> {
        let mut users = BTreeMap::<Digest, usize>::new();
        let mut rows: Vec<_> = self.readers.into_values().collect();
        for reader in &rows {
            for &key in reader.units.keys() {
                *users.entry(key).or_default() += 1;
            }
        }
        for reader in &mut rows {
            reader.files.sort_by(|a, b| a.path.cmp(&b.path));
            reader.marginal_units = reader.units.keys().filter(|k| users[k] == 1).count();
        }
        rows.sort_by(|a, b| {
            b.marginal_units
                .cmp(&a.marginal_units)
                .then_with(|| a.failure.main_file.cmp(&b.failure.main_file))
                .then_with(|| a.observer.cmp(&b.observer))
        });
        rows
    }

    pub(super) fn active(&self) -> bool {
        !self.events.is_empty()
    }

    pub(super) fn json(&self, dependencies: &Dependencies) -> Value {
        json_obj(vec![
            (
                "readers",
                ids(self
                    .readers
                    .keys()
                    .copied()
                    .chain(dependencies.readers.iter().copied())
                    .collect::<BTreeSet<_>>()
                    .into_iter()),
            ),
            ("entities", ids(self.entities.iter().copied())),
            ("recheck_rounds", Value::Array(self.rechecks.iter().copied().map(json_u64).collect())),
            ("multiple_rechecks", Value::Bool(self.rechecks.len() > 1)),
            (
                "events",
                Value::Array(dependencies.events.iter().chain(&self.events).cloned().collect()),
            ),
        ])
    }
}

/// A reader of base bytes in the post-image must also be at base for
/// every original input, including one it no longer reads.
pub(super) fn retain_original_base_readers(
    base_readers: &mut BTreeSet<Digest>,
    tracks: &[UnitTrack],
    overlay: &Overlay,
) {
    for track in tracks {
        if track.inputs.iter().any(|path| {
            overlay.find(path).is_some_and(|i| {
                let file = &overlay.files[i];
                file.pre != file.post
            })
        }) {
            base_readers.remove(&track.observer);
        }
    }
}

/// Refuted slots are attributed even when their candidate-only obligation
/// does not make any one observer a publication rejection.
#[derive(Clone, Default)]
pub(super) struct Refuted {
    pub(super) keys: BTreeSet<Digest>,
    pub(super) readers: BTreeSet<Digest>,
    pub(super) base: BTreeMap<Site, BTreeSet<Digest>>,
}

impl Refuted {
    /// Only a failed answer to this reader's exact slot names its target.
    /// A different reading at the same location is independent evidence.
    pub(super) fn observe(
        &mut self,
        at: &Site,
        candidate: &slip_verify::run::migration::CandidateSite,
        bindings: &BTreeMap<u64, BTreeMap<Digest, Digest>>,
        base_readers: &BTreeSet<Digest>,
        ladders: &Ladders,
        helped: &mut BTreeSet<Digest>,
    ) {
        use slip_verify::run::migration::{CandidateReading, SlotUse};
        let at_zero = ladders.sites[at].number() == 0;
        let (Some(slots), Some(readings)) = (&candidate.ordinary, &candidate.readers) else {
            return;
        };
        for (&id, reading) in readings {
            let CandidateReading::Slot(index) = *reading else { continue };
            let Some(&key) = bindings.get(&(index as u64)).and_then(|found| found.get(&id)) else {
                continue;
            };
            self.readers.insert(id);
            helped.insert(id);
            self.keys.insert(key);
            if at_zero
                && base_readers.contains(&id)
                && slots.indices.get(&index) == Some(&SlotUse::CandidateOnly)
            {
                self.base.entry(at.clone()).or_default().insert(id);
            }
        }
    }
}

impl Projection {
    /// Withdraw a refuted binding's live targets before freezing its readers.
    /// A definite rejection or an unrepairable slot first withdraws a reader's
    /// unvouched files. A reader that still fails may have been broken by
    /// a shared file. In that case include shared writes and check again.
    pub(super) fn withdraw(
        &mut self,
        tracks: &[UnitTrack],
        verdict: &publication::Verdict,
        table: &Physical,
        movers: &BTreeSet<Digest>,
        plan_round: u64,
        mut slots: Refuted,
    ) -> bool {
        // Rechecks only remove writes or retire readings. Compare against
        // the image that started this sequence, including refuted slots
        // deferred by a definite rejection or a live target withdrawal.
        let retry = self.trace.ledger.retry.take();
        if self.withdrawal.start.is_none() {
            self.withdrawal.start = Some(retry.as_ref().map_or(verdict.verify_round, |r| r.start));
            self.withdrawal.initial_readers.extend(verdict.rejected.keys());
            self.withdrawal.initial_readers.extend(&slots.readers);
        }
        // Prefer the existing reader withdrawal when there is a definite
        // rejection. Recheck any other slot against the resulting image.
        if !verdict.rejected.is_empty() {
            slots = Refuted::default();
        }
        slots.keys.retain(|key| {
            movers.contains(key)
                && !self.pins.contains(key)
                && !self.withdrawal.entities.contains(key)
                && !self.shared_writes.contains(key)
        });
        if !slots.keys.is_empty()
            && self.remove_writes(&BTreeMap::new(), table, movers, verdict, slots.keys)
        {
            return true;
        }
        let mut rejected = slots.readers;
        rejected.extend(verdict.rejected.keys());
        if rejected.is_empty() {
            return false;
        }
        let mut repeated = BTreeSet::new();
        for track in tracks.iter().filter(|t| rejected.contains(&t.observer)) {
            if self.withdrawal.readers.contains_key(&track.observer) {
                repeated.insert(track.observer);
            }
            self.withdrawal.readers.entry(track.observer).or_insert_with(|| FrozenObserver {
                observer: track.observer,
                failure: FrozenMapFailure {
                    main_file: track.main_path.clone(),
                    round: plan_round,
                    cause: if self.withdrawal.initial_readers.contains(&track.observer) {
                        publication::FROZEN_CAUSE
                    } else {
                        publication::WITHDRAWAL_CASCADE
                    }
                    .into(),
                },
                files: vec![],
                units: BTreeMap::new(),
                marginal_units: 0,
            });
        }
        if let Some(retry) = retry {
            let files = retry.files.iter().map(|(f, ids)| (f.as_slice(), ids.clone())).collect();
            let changed = self.remove_writes(&files, table, movers, verdict, BTreeSet::new());
            // Keep the entire attempted set, even when a physical tie
            // already reset a file as a consequence of another reset.
            self.withdrawal.last_files = retry.files;
            return changed;
        }
        let vouched: BTreeSet<_> = tracks
            .iter()
            .filter(|t| !self.withdrawal.readers.contains_key(&t.observer))
            .flat_map(|t| &t.inputs)
            .collect();
        let mut files = BTreeMap::<&[u8], BTreeSet<Digest>>::new();
        for shared in [false, true] {
            for t in tracks.iter().filter(|t| rejected.contains(&t.observer)) {
                for f in &t.inputs {
                    if shared || repeated.contains(&t.observer) || !vouched.contains(f) {
                        files.entry(f).or_default().insert(t.observer);
                    }
                }
            }
            if self.remove_writes(&files, table, movers, verdict, BTreeSet::new()) {
                return true;
            }
        }
        // A frozen reader with the exact original inputs has no candidate
        // left to try. Retire only its failed candidate-only reading, once.
        // Rebuild the overlay and judge all unconditional claims again.
        let mut retired = BTreeSet::new();
        for (at, readers) in slots.base {
            for reader in readers {
                if self.withdrawal.readers.contains_key(&reader)
                    && self.withdrawal.retired.entry(at.clone()).or_default().insert(reader)
                {
                    retired.insert(reader);
                }
            }
        }
        if retired.is_empty() {
            return false;
        }
        self.withdrawal.events.push(json_obj(vec![
            ("verify_round", json_u64(verdict.verify_round)),
            ("rejected_readers", ids(verdict.rejected.keys().copied())),
            ("readers", ids(retired.into_iter())),
            ("entities", Value::Array(Vec::new())),
            ("writes", json_u64(0)),
            ("files", Value::Array(Vec::new())),
            ("base_only", Value::Bool(true)),
        ]));
        true
    }

    // Close resets on the current map. A withdrawal also starts from all
    // declarations and writes in the affected files. Sharing a write is
    // not itself a declaration-identity constraint for the next map.
    pub(super) fn close_writes<'a>(
        &mut self,
        files: &BTreeMap<&'a [u8], BTreeSet<Digest>>,
        table: &Physical,
        movers: &BTreeSet<Digest>,
        mut roots: BTreeSet<Digest>,
    ) -> (BTreeSet<Digest>, usize, BTreeSet<&'a [u8]>) {
        let mut removed = BTreeSet::new();
        let mut affected = BTreeSet::new();
        for &file in files.keys() {
            if let Some(decls) = table.declarations.get(file) {
                for decl in decls {
                    for key in decl.keys.intersection(movers) {
                        if !self.pins.contains(key) && !self.withdrawal.entities.contains(key) {
                            roots.insert(*key);
                            affected.insert(file);
                        }
                    }
                }
            }
        }
        // An independent reference does not hold its target. Only
        // declarations, their physical ties and atomic writes propagate.
        loop {
            roots = table.close(roots);
            let before = roots.len();
            for (at, l) in &self.ladders.sites {
                if l.number() == 0 || removed.contains(at) {
                    continue;
                }
                let file = path(at);
                let local = files.get_key_value(file);
                if local.is_none()
                    && l.subjects.is_disjoint(&roots)
                    && !self.trials.source_in(at, files)
                {
                    continue;
                }
                if let Some((&f, _)) = local {
                    affected.insert(f);
                }
                removed.insert(at.clone());
                if let Some(id) = l.unit {
                    for member in &self.ladders.units[&id] {
                        removed.insert(member.clone());
                        roots.extend(&self.ladders.sites[member].subjects);
                    }
                } else if self.survey.openings.contains(at) {
                    // One namespace-name replacement moves all the units
                    // of that opening even without an explicit edit group.
                    roots.extend(&l.subjects);
                }
            }
            if before == roots.len() {
                break;
            }
        }
        let keys: BTreeSet<_> = roots
            .intersection(movers)
            .copied()
            .filter(|k| {
                !self.pins.contains(k)
                    && !self.withdrawal.entities.contains(k)
                    && !self.shared_writes.contains(k)
            })
            .collect();
        for at in &removed {
            self.ladders.undo(at);
        }
        (keys, removed.len(), affected)
    }

    fn remove_writes(
        &mut self,
        files: &BTreeMap<&[u8], BTreeSet<Digest>>,
        table: &Physical,
        movers: &BTreeSet<Digest>,
        verdict: &publication::Verdict,
        roots: BTreeSet<Digest>,
    ) -> bool {
        let (keys, removed, affected) = self.close_writes(files, table, movers, roots);
        if removed == 0 && keys.is_empty() {
            return false;
        }
        if let Some(cost) = &mut self.withdrawal.cost_files {
            // An insertion may be outside its requesting file. Capture that
            // input too, before settling an opening can retire the request.
            let sources = self.trials.active_writes().map(|(at, _)| path(at));
            for file in affected.iter().copied().chain(sources) {
                if let Some(readers) = files.get(file) {
                    cost.insert(file.to_vec(), readers.clone());
                }
            }
        }
        // Withdrawing a different key can return a shared opening to base.
        // Settle its trial before the next projection and count both halves.
        let settled = self.settle_reset(verdict.verify_round, "withdrawal", "opening");
        for f in &affected {
            for id in &files[f] {
                let reader = self.withdrawal.readers.get_mut(id).unwrap();
                if !reader.files.iter().any(|p| p.path == *f) {
                    reader
                        .files
                        .push(FrozenFile { path: f.to_vec(), incomplete_blobs: BTreeSet::new() });
                }
                for row in table.declarations.get(*f).into_iter().flatten() {
                    for k in row.keys.intersection(&keys) {
                        let name = table.names.get(k).map_or_else(String::new, |(_, d)| {
                            String::from_utf8_lossy(&d.spelling).into_owned()
                        });
                        reader.units.insert(*k, name);
                    }
                }
            }
        }
        if !affected.is_empty() {
            self.withdrawal.file_event = Some(verdict.verify_round);
            self.withdrawal.last_files =
                affected.iter().map(|&path| (path.to_vec(), files[path].clone())).collect();
        }
        self.withdrawal.events.push(json_obj(vec![
            ("verify_round", json_u64(verdict.verify_round)),
            ("rejected_readers", ids(verdict.rejected.keys().copied())),
            (
                "readers",
                ids(files.values().flatten().copied().collect::<BTreeSet<_>>().into_iter()),
            ),
            ("entities", ids(keys.iter().copied())),
            ("writes", json_u64((removed + settled) as u64)),
            (
                "files",
                Value::Array(
                    affected
                        .into_iter()
                        .map(|f| Value::Str(String::from_utf8_lossy(f).into_owned()))
                        .collect(),
                ),
            ),
        ]));
        self.withdrawal.entities.extend(keys);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_reduce::ladder::{Piece, Proposal, Rung};

    fn track(reader: Digest, file: Vec<u8>) -> UnitTrack {
        UnitTrack {
            observer: reader,
            pending_sites: None,
            main_path: file.clone(),
            round0_status: Status::Ok,
            inputs: BTreeSet::from([file]),
            refusal_reasons: BTreeSet::new(),
            proposed_edits_last_round: false,
            survey_indeterminate: BTreeMap::new(),
            paired_routes: 0,
            udir_witness: BTreeMap::new(),
            rounds: vec![],
        }
    }

    // The post-image may have stopped including an original input. In a
    // normal run withdrawal undoes all writes to the reader's files before
    // retirement, so test the inconsistent evidence at the filter itself.
    #[test]
    fn wp463_original_input_missing_from_post_still_counts() {
        let [reader, other, absent] = [1, 2, 3].map(|n| Digest([n; 32]));
        let mut original = track(reader, b"/m.cpp".to_vec());
        original.inputs.insert(b"/a.h".to_vec());
        let tracks =
            [original, track(other, b"/b.cpp".to_vec()), track(absent, b"/c.cpp".to_vec())];
        let mut overlay = Overlay {
            edits: reader,
            files: vec![OverlayFile {
                path: b"/a.h".to_vec(),
                pre: Content { size: 4, content: reader },
                post: Content { size: 4, content: other },
                spans: vec![],
            }],
            spellings: vec![],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        };
        let post = BTreeSet::from([reader, other]);
        let mut eligible = post.clone();
        retain_original_base_readers(&mut eligible, &tracks, &overlay);
        assert_eq!(eligible, BTreeSet::from([other]));
        overlay.files[0].post = overlay.files[0].pre;
        let mut eligible = post.clone();
        retain_original_base_readers(&mut eligible, &tracks, &overlay);
        assert_eq!(eligible, post);
    }

    #[test]
    fn wp463_retirement_requires_the_exact_failed_candidate_only_reading_at_base() {
        use slip_verify::run::migration::{
            CandidateReading, CandidateSite, OrdinarySlots, PhysicalSite, SlotUse,
        };
        let [reader, other, target, foreign] = [1, 2, 3, 4].map(|n| Digest([n; 32]));
        let at = site(b"/x", 1, 2);
        let bindings = BTreeMap::from([(0, BTreeMap::from([(reader, target), (other, foreign)]))]);
        for (zero, base, usage, retired) in [
            (true, true, SlotUse::CandidateOnly, true),
            (true, true, SlotUse::AlsoUnconditional, false),
            (true, false, SlotUse::CandidateOnly, false),
            (false, true, SlotUse::CandidateOnly, false),
        ] {
            let mut refuted = Refuted::default();
            let trial = CandidateSite {
                location: PhysicalSite { path: b"/x".to_vec(), lo: 1, hi: 2, pre_content: target },
                ordinary: Some(OrdinarySlots {
                    lo: 1,
                    hi: 2,
                    indices: BTreeMap::from([(0, usage), (1, usage)]),
                }),
                readers: Some(BTreeMap::from([
                    (reader, CandidateReading::Slot(0)),
                    (other, CandidateReading::Slot(1)),
                ])),
            };
            let unchanged = if base { BTreeSet::from([reader, other]) } else { BTreeSet::new() };
            // A nonzero write on an original input normally disqualifies
            // the reader and is withdrawn before retirement. Supply the
            // contradictory base answer here to isolate the cursor guard.
            let mut sweep = Sweep::default();
            sweep.proposals.add(Proposal {
                site: at.clone(),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"x".to_vec())]))],
                subjects: vec![target],
                unit: vec![],
            });
            let mut ladders = sweep.finish(&Offers::default(), &ContestTally::default()).ladders;
            if zero {
                ladders.undo(&at);
            }
            assert_eq!(ladders.sites[&at].number(), usize::from(!zero));
            refuted.observe(&at, &trial, &bindings, &unchanged, &ladders, &mut BTreeSet::new());
            assert_eq!(refuted.keys, BTreeSet::from([target]));
            assert_eq!(refuted.readers, BTreeSet::from([reader]));
            assert_eq!(refuted.base.contains_key(&at), retired);
            if retired {
                assert_eq!(refuted.base[&at], BTreeSet::from([reader]));
            }
        }
    }

    #[test]
    fn wp463_reader_rejection_precedes_live_slot_target() {
        let [reader, rejected_key, slot_key] = [1, 2, 3].map(|n| Digest([n; 32]));
        let file = b"/rejected.cpp".to_vec();
        let private = site(&file, 1, 2);
        let independent = site(b"/other.cpp", 3, 4);
        let mut pass = Sweep::default();
        for (site, key) in [(&private, rejected_key), (&independent, slot_key)] {
            pass.proposals.add(Proposal {
                site: site.clone(),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"x".to_vec())]))],
                subjects: vec![key],
                unit: vec![],
            });
        }
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        let mut table = Physical::default();
        table.declarations.insert(
            file.clone(),
            vec![slip_reduce::fold::Written {
                lo: 1,
                hi: 2,
                keys: BTreeSet::from([rejected_key]),
                root_name: None,
                root_close: None,
            }],
        );
        let tracks = [track(reader, file)];
        let verdict = publication::Verdict {
            rejected: BTreeMap::from([(reader, publication::Rejection::default())]),
            ..Default::default()
        };
        let slots = Refuted {
            keys: BTreeSet::from([slot_key]),
            readers: BTreeSet::from([reader]),
            ..Default::default()
        };
        let movers = BTreeSet::from([slot_key, rejected_key]);
        assert!(p.withdraw(&tracks, &verdict, &table, &movers, 1, slots));
        assert!(p.withdrawal.readers.contains_key(&reader));
        assert_eq!(p.withdrawal.entities, BTreeSet::from([rejected_key]));
        assert_eq!(p.ladders.sites[&private].number(), 0);
        assert_eq!(p.ladders.sites[&independent].number(), 1);
    }

    #[test]
    fn wp500_deferred_slot_is_not_a_new_failure_on_the_recheck() {
        let [writer, deferred, late] = [1, 2, 3].map(|n| Digest([n; 32]));
        let tracks = [
            track(writer, b"/a".to_vec()),
            track(deferred, b"/b".to_vec()),
            track(late, b"/c".to_vec()),
        ];
        let mut pass = Sweep::default();
        for t in &tracks {
            pass.proposals.add(Proposal {
                site: site(&t.main_path, 1, 2),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"x".to_vec())]))],
                subjects: vec![t.observer],
                unit: vec![],
            });
        }
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        let verdict = |verify_round, reader| publication::Verdict {
            verify_round,
            rejected: BTreeMap::from([(reader, publication::Rejection::default())]),
            ..Default::default()
        };
        let table = Physical::default();
        let movers = BTreeSet::from([writer, deferred, late]);
        let slot = || Refuted { readers: BTreeSet::from([deferred]), ..Default::default() };
        assert!(p.withdraw(&tracks, &verdict(17, writer), &table, &movers, 1, slot()));
        assert!(p.withdraw(
            &tracks,
            &publication::Verdict { verify_round: 18, ..Default::default() },
            &table,
            &movers,
            1,
            slot()
        ));
        assert!(p.withdraw(&tracks, &verdict(19, late), &table, &movers, 1, Refuted::default()));
        assert_eq!(p.withdrawal.start, Some(17));
        for id in [writer, deferred] {
            assert_eq!(p.withdrawal.readers[&id].failure.cause, publication::FROZEN_CAUSE);
        }
        let cause = &p.withdrawal.readers[&late].failure.cause;
        assert_eq!(cause, publication::WITHDRAWAL_CASCADE);
        assert!(publication::withholds(cause));
    }

    // A well-formed run has a track for every reader. Drop the track at
    // this boundary, leaving a real refutation but no possible freeze.
    #[test]
    fn wp463_untracked_reader_cannot_retire_even_with_base_evidence() {
        let reader = Digest([7; 32]);
        let slots = Refuted {
            readers: BTreeSet::from([reader]),
            base: BTreeMap::from([(site(b"/x", 1, 2), BTreeSet::from([reader]))]),
            ..Default::default()
        };
        let mut p = Projection::default();
        assert!(!p.withdraw(
            &[],
            &publication::Verdict::default(),
            &Physical::default(),
            &BTreeSet::new(),
            1,
            slots
        ));
        assert!(p.withdrawal.retired.is_empty());
        assert!(!p.withdrawal.active());
    }

    #[test]
    fn wp463_refuted_unedited_slot_with_no_rejected_reader_withdraws_then_freezes() {
        let [target, other, survivor, reader] = [1, 2, 3, 4].map(|n| Digest([n; 32]));
        let at = site(b"/a", 1, 2);
        let local = site(b"/a", 3, 4);
        let unrelated = site(b"/b", 1, 2);
        let slot = site(b"/a", 5, 6);
        let mut pass = Sweep::default();
        pass.proposals.observe(slot.clone(), &[], Reason::None);
        for (site, key) in [(&at, target), (&local, other), (&unrelated, survivor)] {
            pass.proposals.add(Proposal {
                site: site.clone(),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"x".to_vec())]))],
                subjects: vec![key],
                unit: vec![],
            });
        }
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        assert_eq!(p.ladders.sites[&slot].number(), 0);
        let mut table = Physical::default();
        let path = b"/a".to_vec();
        table.declarations.insert(
            path.clone(),
            vec![slip_reduce::fold::Written {
                lo: 1,
                hi: 4,
                keys: BTreeSet::from([target, other]),
                root_name: None,
                root_close: None,
            }],
        );
        let tracks = [track(reader, path)];
        let movers = BTreeSet::from([target, other, survivor]);
        let verdict = publication::Verdict::default();
        let refuted = || Refuted {
            keys: BTreeSet::from([target]),
            readers: BTreeSet::from([reader]),
            ..Refuted::default()
        };
        assert!(p.withdraw(&tracks, &verdict, &table, &movers, 1, refuted()));
        assert!(p.withdrawal.readers.is_empty());
        assert_eq!(p.withdrawal.entities, BTreeSet::from([target]));
        assert_eq!(p.ladders.sites[&at].number(), 0);
        assert_eq!(p.ladders.sites[&local].number(), 1);
        // A further refutation of the already staying binding has no live key.
        assert!(p.withdraw(&tracks, &verdict, &table, &movers, 1, refuted()));
        assert_eq!(p.withdrawal.readers[&reader].failure.cause, publication::FROZEN_CAUSE);
        assert_eq!(p.withdrawal.entities, BTreeSet::from([target, other]));
        assert_eq!(p.ladders.sites[&local].number(), 0);
        assert_eq!(p.ladders.sites[&unrelated].number(), 1);
        assert!(!p.withdraw(&tracks, &verdict, &table, &movers, 1, refuted()));
        let base = || Refuted {
            base: BTreeMap::from([(slot.clone(), BTreeSet::from([reader]))]),
            ..refuted()
        };
        assert!(p.withdraw(&tracks, &verdict, &table, &movers, 1, base()));
        assert!(p.withdrawal.retired[&slot].contains(&reader));
        assert!(!p.withdraw(&tracks, &verdict, &table, &movers, 1, base()));
        assert_eq!(p.ladders.sites[&unrelated].number(), 1);
    }

    #[test]
    fn wp463_withdrawing_a_dependent_undoes_its_primary_in_another_file() {
        let mut pass = Sweep::default();
        let [primary, dependent, other] = [1, 2, 3].map(|n| Digest([n; 32]));
        let a = site(b"/primary.h", 1, 2);
        let b = site(b"/private.cpp", 1, 2);
        let c = site(b"/primary.h", 4, 5);
        for (at, key) in [(&a, primary), (&b, dependent), (&c, other)] {
            pass.proposals.add(Proposal {
                site: at.clone(),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"x".to_vec())]))],
                subjects: vec![key],
                unit: vec![],
            });
        }
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        let mut table = Physical::default();
        table.tie(primary, dependent);
        table.declarations.insert(
            b"/private.cpp".to_vec(),
            vec![slip_reduce::fold::Written {
                lo: 0,
                hi: 16,
                keys: BTreeSet::from([dependent]),
                root_name: None,
                root_close: None,
            }],
        );
        let movers = BTreeSet::from([primary, dependent, other]);
        let files = BTreeMap::from([(b"/private.cpp".as_slice(), BTreeSet::new())]);
        let verdict = publication::Verdict::default();
        assert!(p.remove_writes(&files, &table, &movers, &verdict, BTreeSet::new()));
        assert_eq!(p.withdrawal.entities, BTreeSet::from([primary, dependent]));
        assert_eq!(p.ladders.sites[&a].number(), 0);
        assert_eq!(p.ladders.sites[&b].number(), 0);
        assert_eq!(p.ladders.sites[&c].number(), 1);
    }

    #[test]
    fn wp463_withdrawal_closes_units_but_not_independent_reference_targets() {
        let mut pass = Sweep::default();
        let [a, b, c] = [1, 2, 3].map(|n| Digest([n; 32]));
        let left = site(b"/x", 1, 2);
        let right = site(b"/y", 1, 2);
        let dependent = site(b"/a", 1, 2);
        let reference = site(b"/x", 4, 5);
        let survivor = site(b"/y", 4, 5);
        pass.proposals.tie([&left, &right]);
        for (at, key) in [(&left, a), (&right, b), (&dependent, b), (&reference, c), (&survivor, c)]
        {
            pass.proposals.add(Proposal {
                site: at.clone(),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"x".to_vec())]))],
                subjects: vec![key],
                unit: vec![],
            });
        }
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        let table = Physical::default();
        let movers = BTreeSet::from([a, b, c]);
        let files = BTreeMap::from([(b"/x".as_slice(), BTreeSet::new())]);
        let verdict = publication::Verdict::default();
        assert!(p.remove_writes(&files, &table, &movers, &verdict, BTreeSet::new()));
        assert_eq!(p.withdrawal.entities, BTreeSet::from([a, b]));
        assert!(p.pins.is_empty());
        for at in [left, right, dependent, reference] {
            assert_eq!(p.ladders.sites[&at].number(), 0);
        }
        assert_eq!(p.ladders.sites[&survivor].number(), 1);
        assert!(!p.remove_writes(&files, &table, &movers, &verdict, BTreeSet::new()));
        assert_eq!(p.withdrawal.events.len(), 1);
    }

    #[test]
    fn wp466_withdrawing_the_origin_removes_a_forwarder_in_another_file() {
        use slip_model::designator::{Designator, DesignatorHow};
        use slip_model::edits::{Piece, TokenRange, tiers};
        use slip_model::editset::InsertEdit;
        use slip_model::keys::Name;
        use slip_model::migrate::{HoldClass, HoldRoute, HoldRow, MigrateRule, RouteKind, UnitRef};
        use slip_reduce::fold::Written;

        let holder = Digest([1; 32]);
        let found = Digest([2; 32]);
        let mut table = Physical::default();
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        for (key, name) in [(holder, b"h"), (found, b"f")] {
            let d = Designator {
                scope: vec![],
                name: Name::Identifier(name.to_vec()),
                spelling: name.to_vec(),
                how: DesignatorHow::Declared,
            };
            table.names.insert(key, (rule.from.clone(), d));
        }
        let row = HoldRow {
            class: HoldClass::HDep,
            site: 42,
            holder: Some(UnitRef::Keyed(holder)),
            routes: vec![HoldRoute { found: UnitRef::Keyed(found), kind: RouteKind::OrdNs }],
        };
        table.lookups.insert(b"/x".to_vec(), BTreeMap::from([(42, vec![row])]));
        table.declarations.insert(
            b"/y".to_vec(),
            vec![Written {
                lo: 25,
                hi: 51,
                keys: BTreeSet::from([found]),
                root_name: Some((10, 16)),
                root_close: Some((90, 91)),
            }],
        );
        let mut pass = Sweep::default();
        let source = site(b"/x", 42, 43);
        pass.proposals.observe(source.clone(), &[holder], Reason::None);
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        let movers = BTreeSet::from([holder]);
        assert!(p.step(
            &BTreeMap::from([(source, "diagnostic")]),
            1,
            false,
            &movers,
            Some(Context { table: &table, rule: &rule })
        ));
        let at = p.ladders.sites.keys().find(|s| matches!(s, Site::Insert(_))).unwrap().clone();
        let Site::Insert(slot) = &at else { unreachable!() };
        assert_eq!(slot.path, b"/y");
        assert_eq!(p.ladders.sites[&at].number(), 1);

        // Only an applied insertion contributes created declaration and shadow keys.
        let json = slip_model::json::parse(include_bytes!(
            "../../../../slip_model/tests/golden/editset.json"
        ))
        .unwrap();
        let mut set = EditSet::from_json(&json).unwrap();
        set.files[0].path = slot.path.clone();
        set.insertions.edits.push(InsertEdit {
            file: 0,
            at: slot.at,
            side: slot.side,
            rank: slot.rank,
            token: TokenRange { lo: 90, hi: 91 },
            pieces: vec![Piece::Literal(b" namespace acme { using ::legacy::f; } ".to_vec())],
            subjects: vec![holder],
            tiers: tiers::T0,
            macro_site: None,
            notes: vec![],
            observers: 1,
            votes: 1,
            first: vec![found],
        });
        assert_eq!(p.trials.created(&set).len(), 2);
        let files = BTreeMap::from([(b"/x".as_slice(), BTreeSet::new())]);
        assert!(p.remove_writes(
            &files,
            &table,
            &movers,
            &publication::Verdict::default(),
            BTreeSet::new()
        ));
        assert_eq!(p.ladders.sites[&at].number(), 0);
        set.insertions.edits.clear();
        assert!(p.trials.created(&set).is_empty());
    }
}
