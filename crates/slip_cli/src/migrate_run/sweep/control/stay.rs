//! WP-636. A rejection with no step left to try: a unit that moves stays. That
//! needs a new plan, since the names in the unit and those of its users are
//! then written for a unit that did not move. Its image is judged like any
//! other, and nothing here says that it is right.
use super::holds::{Place, RowId, StayHold};
use super::proposals;
use super::written::{Reached, sites_json};
use super::{
    BTreeMap, BTreeSet, Digest, Measured, Physical, Pins, Projection, Reason, RecheckFailure,
    Result, Trace, Value, compare, json_obj, json_u64, protocol,
};
use crate::migrate_run::UnitTrack;
use crate::migrate_run::census::Follows;
use crate::migrate_run::issues;
use crate::migrate_run::judge::{Basis, Driver};
use crate::migrate_run::reach;
use crate::migrate_run::second::Refusal;
use crate::migrate_run::sweep::coordinates;
use slip_verify::run::migration::SiteAnswer;

pub(super) type Units = BTreeMap<Digest, &'static str>;

/// WP-884: why a unit stays that a refused name was found to name.
const REFUTED_NAME: &str = "refuted_name";
/// WP-884: why a unit stays in the files of a name that no reader answers for.
const GATE_FILES: &str = "gate_files";

/// A reader for which every mover of a file stays, or of all it reads.
pub(super) struct Whole {
    pub reader: Digest,
    pub units: BTreeSet<Digest>,
    pub main: Value,
    pub reason: &'static str,
    pub why: String,
    pub held: usize,
}

/// WP-863: the stays for what the refusals of one reader's emitted code name.
#[derive(Clone, Debug, Default)]
pub(in super::super) struct Narrow {
    steps: u32,
    /// The symbols that the reader was refused for at these steps.
    symbols: BTreeSet<String>,
    /// From here on whole files stay for the reader.
    over: bool,
}

/// Which movers a stay for whole files asks for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WholeFiles {
    /// Those of the openings, first of a reader's own file.
    Openings,
    /// Those of the openings in all that a reader reads: the last stay.
    Last,
    /// As the first, with the units declared outside an opening.
    Outside,
}

impl Narrow {
    /// Each costs a plan, and a chain of them may lead nowhere.
    const MOST: u32 = 3;

    /// Whether the units that `refusal` names stay, and nothing else yet. After
    /// the first time only for symbols without a name, all of them new: one that
    /// is there again was not cured by what stayed for it.
    fn takes(&mut self, refusal: &Refusal) -> bool {
        let new = !refusal.nameless.is_empty() && refusal.nameless.is_disjoint(&self.symbols);
        let more = self.steps == 0 || new && self.steps < Self::MOST;
        self.over |= !more || refusal.movers.is_empty();
        if self.over {
            return false;
        }
        self.steps += 1;
        self.symbols.extend(refusal.nameless.iter().cloned());
        true
    }
}

impl Measured {
    /// The rows of those of `readers` that are `rejected`, and one for each
    /// that has no key at a place that nothing decided.
    fn row_ids(&self, rejected: &protocol::Readers, readers: &protocol::Readers) -> Vec<RowId> {
        let rejected = readers.intersection(rejected).copied().collect();
        let unread = self.unread.iter().filter(|(id, _)| readers.contains(&id.0));
        let unread = unread.map(|(&reader, why)| {
            let place = match why {
                RecheckFailure::Unit(key) => Some(Place::Key(*key)),
                RecheckFailure::Unavailable => None,
            };
            RowId { place, ..RowId::bare(reader, "definition_recheck") }
        });
        self.rows.ids(&rejected).chain(unread).collect()
    }
}

impl Trace {
    /// WP-819: the units that a trial kept back before the first plan, or was
    /// to, had the fold not refused that plan. No image was judged for them.
    pub(in super::super::super) fn stay_at_plan(
        &mut self,
        units: Vec<Value>,
        folds: u64,
        refused: Option<String>,
    ) {
        let mut stay = vec![("units", Value::Array(units)), ("files", Value::Array(vec![]))];
        if let Some(why) = refused {
            stay.push(("why", Value::Str(why)));
            self.refused_stay = Some(json_obj(stay));
        } else {
            stay.push((reach::FOLDS, json_u64(folds)));
            self.stays.push(json_obj(stay));
        }
    }
}

impl Projection {
    /// [`stay`](Self::stay) with `--back-out`. Without it nothing stays because
    /// an image was rejected, and there is no next plan (WP-942).
    pub(super) fn back_out<I>(
        &mut self,
        result: &protocol::Outcome<I, Measured>,
        movers: &BTreeSet<Digest>,
        table: &Physical,
        basis: &Basis<'_>,
        driver: &mut Driver,
        judges: u64,
    ) -> Result<Option<u64>> {
        if !basis.args.back_out {
            return Ok(None);
        }
        self.stay(result, movers, table, basis, driver, judges)
    }

    /// Pin what is to stay after the search's last image was rejected, and
    /// give the round of that judgment. The next plan keeps back what the ledger
    /// has, with the hold of this step. None if the search ended for another
    /// reason, if nothing is left to stay, or if the fold refuses that plan.
    /// The searches so far took `judges` of the budget. If two more like the one
    /// before the latest stay do not fit in it, then all that the rejected
    /// readers read stays: a chain of stays does not take from the run what it
    /// does not touch.
    #[allow(clippy::too_many_lines, reason = "one judgment: evidence, fold and report")]
    pub(super) fn stay<I>(
        &mut self,
        result: &protocol::Outcome<I, Measured>,
        movers: &BTreeSet<Digest>,
        table: &Physical,
        basis: &Basis<'_>,
        driver: &mut Driver,
        judges: u64,
    ) -> Result<Option<u64>> {
        driver.ended.clear();
        let left = basis.args.judge_rounds.saturating_sub(judges);
        let before = self.trace.stays.last().and_then(|stay| stay.get("judgments"));
        let last = left > 0 && left < 2 * before.and_then(Value::as_u64).unwrap_or(1);
        let ended = result.forward_stop == "nothing_to_propose"
            && matches!(result.stop, protocol::Stop::Rejected | protocol::Stop::GateRejected);
        let Some(control) = result.control.as_ref().filter(|_| ended) else { return Ok(None) };
        let (m, rejected) = (&control.judgment.evidence, &control.rejected());
        // A trial that was refused leaves no pin for the next plan.
        m.frame.restore(self);
        // A reader without a key at a place that nothing decided is no better
        // than a rejected one: the image cannot be published with either.
        let open = rejected.iter().copied().chain(m.unread.keys().map(|id| id.0)).collect();
        // The units that are named come first, then those around the names,
        // then what a refuted name was found to name, then whole files.
        let (mut units, mut files) = (Units::new(), Vec::new());
        if last {
            (units, files) = self.whole_files(m, &open, movers, basis.tracks, WholeFiles::Last);
        }
        let mut answered: BTreeSet<_> = files.iter().map(|file| file.reader).collect();
        let mut doubts: Vec<(Digest, bool, BTreeSet<Digest>)> = Vec::new();
        if units.is_empty() {
            units.clone_from(&m.units);
            answered =
                units.keys().filter_map(|key| m.rows.named.get(key)).flatten().copied().collect();
            // A difference in what is emitted names units too. A stay for
            // them, and the reader is compared again.
            for (&reader, refusal) in &m.verdict.emitted {
                if self.trace.unconfirmed.entry(reader).or_default().takes(refusal) {
                    units.extend(refusal.movers.iter().map(|&unit| (unit, "emitted")));
                    answered.insert(reader);
                    doubts.push((reader, true, refusal.movers.clone()));
                }
            }
        }
        if units.is_empty() {
            units.clone_from(&m.around);
            answered =
                units.keys().filter_map(|key| m.rows.near.get(key)).flatten().copied().collect();
            // An error can cause others, so the first one is tried alone. If
            // its reader has errors after that, then they are all taken: each
            // stay costs a plan.
            let again = m.errors.iter().filter(|(reader, _)| self.trace.erred.contains(reader));
            let again: Vec<_> = again.filter(|(_, near)| !near.is_empty()).collect();
            answered.extend(again.iter().map(|(reader, _)| **reader));
            units.extend(again.iter().flat_map(|(_, near)| *near).map(|&key| (key, "diagnostic")));
            self.trace.erred.extend(m.errors.keys());
        }
        // WP-884: a place that was refuted and has no step left costs what its
        // name was found to name, and its namer if that moves, whatever the
        // reason of the refusal. Nothing that moves is around it, so its caller
        // stays. For a member of an unnamed namespace the report says so
        // (WP-858). A using-directive names a namespace, and its subjects are
        // all that is found through it: it holds nothing here.
        if units.is_empty() {
            let unnamed = Reason::UnnamedView;
            let names = m.failures.iter().filter(|at| !proposals::directive(table, at));
            let sites = names.filter_map(|at| self.ladders.sites.get_key_value(at));
            let refused: Vec<_> =
                sites.filter(|(_, ladder)| !ladder.subjects.is_disjoint(movers)).collect();
            // Those whose rows name such a place, and no other rejected one.
            let readers = refused.iter().filter_map(|(at, _)| m.requests.get(at));
            answered = readers.flat_map(BTreeMap::keys).map(|&reader| Digest(reader)).collect();
            for (_, ladder) in refused {
                let hidden = ladder.reasons.contains(&unnamed);
                for &key in ladder.subjects.intersection(movers) {
                    let why = units.entry(key).or_insert(REFUTED_NAME);
                    if hidden {
                        *why = unnamed.name();
                    }
                }
            }
        }
        // No error and no finding names a unit. A place that no reader could
        // answer for is as it was written, and what took the answer stays.
        if units.is_empty() {
            let live = m.unread.iter().filter_map(|(&reader, why)| match why {
                RecheckFailure::Unit(key) => Some((reader, *key)),
                RecheckFailure::Unavailable => None,
            });
            let live: Vec<_> =
                live.filter(|(_, key)| movers.contains(key) && !self.pins.contains(key)).collect();
            answered = live.iter().map(|&(reader, _)| reader).collect();
            units.extend(live.iter().map(|&(_, key)| (key, "definition_recheck")));
        }
        if units.is_empty() {
            (units, files) = self.whole_files(m, &open, movers, basis.tracks, WholeFiles::Openings);
            answered = files.iter().map(|file| file.reader).collect();
        }
        // Every reader accepts the image, and the gate refuses it all the same.
        if units.is_empty() && open.is_empty() && result.stop == protocol::Stop::GateRejected {
            (units, files) = self.gate_files(m, movers, basis.tracks, last);
        }
        // WP-919: a unit that is declared outside an opening is asked for only
        // where the run would end.
        if units.is_empty() {
            (units, files) = self.whole_files(m, &open, movers, basis.tracks, WholeFiles::Outside);
            answered = files.iter().map(|file| file.reader).collect();
        }
        // WP-919: nothing that they read declares a mover, and an edit still
        // reaches one that verify alone refuses. The rows of the others name
        // what is wrong, and the stays above have answered them.
        let mut taken = BTreeMap::new();
        if units.is_empty() {
            let reached = m.reached(&open, basis)?;
            let alone = reached.iter().filter(|of| m.refused.contains(&of.reader.0));
            let tier = self.written(m, &alone.collect::<Vec<_>>(), movers, table);
            (units, files, taken) = (tier.units, tier.files, tier.taken);
            if units.is_empty() && taken.is_empty() {
                driver.ended = reached.iter().map(Reached::line).collect();
                return Ok(None);
            }
            answered = files.iter().map(|file| file.reader).collect();
            answered.extend(taken.values().flatten());
        }
        doubts.extend(
            files
                .iter_mut()
                .filter(|f| m.verdict.emitted.contains_key(&f.reader))
                .map(|file| (file.reader, false, std::mem::take(&mut file.units))),
        );
        let rows = units.iter().map(|(key, why)| {
            let mut row = vec![
                ("key", Value::Str(key.to_string())),
                ("name", table.label(key).map_or(Value::Null, |name| Value::Str(name.into()))),
                ("reason", Value::Str((*why).into())),
            ];
            // They keep their target with it.
            let aliases = self.survey.turned_by(*key);
            if !aliases.is_empty() {
                row.push(("aliases", Value::Array(aliases)));
            }
            json_obj(row)
        });
        let mut rows: Vec<_> = rows.collect();
        let files = files.into_iter().map(|file| {
            json_obj(vec![
                ("main", file.main),
                ("reason", Value::Str(file.reason.into())),
                ("why", Value::Str(file.why)),
                ("held", json_u64(file.held as u64)),
            ])
        });
        let files = Value::Array(files.collect());
        // The search is over, so its answer stands if there is no such plan.
        let Some(refold) = basis.refold else { return Ok(None) };
        let mut pins = self.trace.run.pins_with(units.keys().copied());
        // WP-819, a trial. The fold closes the ties of what stays, and what is
        // found only through all that stays then joins it, until nothing does.
        let (mut reached, mut folds) = (BTreeMap::new(), 0);
        let follows = loop {
            let follows = match refold(&Pins::Exactly(pins.clone()), driver) {
                Ok(follows) => follows,
                Err(why) => break Err(why),
            };
            folds += 1;
            if !reach::enabled() {
                break Ok(follows);
            }
            let held = table.reach_group(&|key| {
                basis.fold.stay_set.contains(key) || pins.contains(key) || follows.contains_key(key)
            });
            if held.is_empty() {
                break Ok(follows);
            }
            pins.extend(held.keys());
            reached.extend(held);
        };
        rows.extend(reach::rows(&reached, table));
        let rows = Value::Array(rows);
        let follows = match follows {
            Ok(follows) => follows,
            Err(why) => {
                let why = Value::Str(why);
                let refused = json_obj(vec![("units", rows), ("files", files), ("why", why)]);
                self.trace.refused_stay = Some(refused);
                return Ok(None);
            }
        };
        for (reader, named, units) in doubts {
            driver.images.hold(reader, named, units);
        }
        units.extend(reached.into_keys().map(|key| (key, reach::REASON)));
        let round = m.verdict.verify_round;
        let why = m.unpublished(rejected, basis.tracks, self);
        let mut stay = vec![
            ("verify_round", json_u64(round)),
            ("judgments", json_u64(result.judgments)),
            ("units", rows),
            ("files", files),
            ("unpublished", why),
        ];
        if reach::enabled() {
            stay.push((reach::FOLDS, json_u64(folds)));
        }
        if !taken.is_empty() {
            stay.push(("sites", Value::Array(sites_json(&taken, basis))));
        }
        self.trace.stays.push(json_obj(stay));
        let answered: protocol::Readers = answered.iter().map(|reader| reader.0).collect();
        let mut answered: protocol::Readers = answered.intersection(&open).copied().collect();
        if answered.is_empty() {
            // An issue of the whole image names the units, and no reader does.
            answered.clone_from(&open);
        }
        let keys = units.iter().map(|(key, &why)| (key, why.to_owned()));
        // Where only writes are taken back, no mover stays that did not before.
        let follows = if units.is_empty() { Follows::new() } else { follows };
        let hold = StayHold::new(basis.round + 1, keys, &follows, table);
        let hold = hold.taken(taken.keys().cloned().collect());
        self.trace.run.push(hold.rows(m.row_ids(rejected, &answered)), basis.tracks)?;
        self.trace.kept_written.extend(taken.into_keys());
        self.pin_related(&units, round);
        Ok(Some(round))
    }

    /// What the image that a search ended on says of the holds before it. An image
    /// for which a reader is lost was not judged.
    pub(super) fn read_holds<I>(
        &mut self,
        plan: u64,
        result: &protocol::Outcome<I, Measured>,
        movers: &BTreeSet<Digest>,
    ) {
        let Some(control) = &result.control else { return };
        let (m, rejected) = (&control.judgment.evidence, control.rejected());
        let open = rejected.iter().copied().chain(m.unread.keys().map(|id| id.0)).collect();
        if m.verdict.missing.is_empty() {
            let published = result.stop == protocol::Stop::Published;
            self.trace.run.read(plan, m.row_ids(&rejected, &open), movers, published);
        }
    }

    /// The report of the units that stayed, and of those that could not.
    pub(super) fn stayed(&mut self) -> impl Iterator<Item = (String, Value)> + use<> {
        let stays = Value::Array(std::mem::take(&mut self.trace.stays));
        let refused = self.trace.refused_stay.take().map(|stay| ("refused_stay".into(), stay));
        let holds = std::mem::take(&mut self.trace.run).report();
        [("stays".into(), stays)].into_iter().chain(holds).chain(refused)
    }

    /// WP-884: no reader is rejected, and none answers for a name that was
    /// written, so the gate refuses the image. What stays for one name can
    /// leave another so. Every mover of all that the readers of its file read
    /// stays, and what shares nothing with them is still published.
    /// WP-897: verify can hold a name as an obligation of the image, the head
    /// before a paste in a macro body for one. That name has no slot, and the
    /// gate's row says which file it is in, but not where it is used. For such
    /// names less goes first, since the readers of the file can share the others
    /// with the rest of the program: what moves in the readers' own files, then
    /// what moves in the file of the name, then all that these readers read. A
    /// step is taken only if the one before keeps nothing more back, and the
    /// widest at once if this is the `last` stay.
    fn gate_files(
        &self,
        m: &Measured,
        movers: &BTreeSet<Digest>,
        tracks: &[UnitTrack],
        last: bool,
    ) -> (Units, Vec<Whole>) {
        let silent = self.checked_slots.iter().filter(|(_, a)| **a != SiteAnswer::Confirmed);
        let silent: BTreeSet<_> = silent.map(|(at, _)| coordinates(at).0).collect();
        let failed = m.verdict.issues.iter();
        let failed = failed.filter(|i| matches!(i.source, issues::Source::Spelling { .. }));
        let failed: BTreeSet<_> =
            failed.filter_map(|i| i.evidence.get("file").and_then(Value::as_str)).collect();
        let failed =
            |path: &[u8]| !failed.is_empty() && failed.contains(&*String::from_utf8_lossy(path));
        // What a step would keep back of each file, by the path and a reader of it.
        let narrow = |of: &mut dyn Iterator<Item = (&[u8], Digest)>| {
            let mut held = BTreeMap::<Vec<u8>, (Digest, BTreeSet<Digest>)>::new();
            for (path, reader) in of {
                let units = self.survey.moving(path, movers);
                let units: BTreeSet<_> = units.filter(|key| !self.pins.contains(key)).collect();
                if !units.is_empty() {
                    held.entry(path.to_vec()).or_insert((reader, units));
                }
            }
            held
        };
        let reading = || tracks.iter().filter(|t| !last && t.inputs.iter().any(|p| failed(p)));
        let mut why = "no reader answers for a name in a file that it reads";
        let mut own = narrow(&mut reading().map(|t| (t.main_path.as_slice(), t.observer)));
        if own.is_empty() {
            why = "no reader answers for a name that was written in it";
            own = narrow(&mut reading().flat_map(|t| {
                let paths = t.inputs.iter().filter(|path| failed(path));
                paths.map(|path| (path.as_slice(), t.observer))
            }));
        }
        let named = |path: &[u8]| silent.contains(path) || own.is_empty() && failed(path);
        let readers = tracks.iter().filter(|t| t.inputs.iter().any(|path| named(path)));
        let readers = readers.map(|track| track.observer.0).collect();
        let (mut units, mut files) =
            self.whole_files(m, &readers, movers, tracks, WholeFiles::Last);
        for file in &mut files {
            file.reason = GATE_FILES;
            file.why = "no reader answers for a name that was written".into();
        }
        for (path, (reader, keys)) in own {
            units.extend(keys.iter().map(|&key| (key, GATE_FILES)));
            files.push(Whole {
                reader,
                main: Value::Str(String::from_utf8_lossy(&path).into_owned()),
                reason: "file",
                why: why.into(),
                held: keys.len(),
                units: keys,
            });
        }
        for why in units.values_mut() {
            *why = GATE_FILES;
        }
        (units, files)
    }

    /// No unit is named, so every mover of the rejected reader's own file
    /// stays. If no edit can cure the reader, then every mover of each file
    /// that it reads stays at once. With a real difference beside that cause
    /// its own file goes first: less can cure the difference, and what
    /// accepts the reader then may not mind the cause. If all this keeps
    /// nothing back, then every mover of all that the rejected readers read
    /// stays, and at once if this is the last stay.
    fn whole_files(
        &self,
        m: &Measured,
        rejected: &protocol::Readers,
        movers: &BTreeSet<Digest>,
        tracks: &[UnitTrack],
        which: WholeFiles,
    ) -> (Units, Vec<Whole>) {
        let moving = |path: &[u8]| -> BTreeSet<Digest> {
            let outside = which == WholeFiles::Outside;
            let outside = outside.then(|| self.survey.outside(path, movers));
            self.survey.moving(path, movers).chain(outside.into_iter().flatten()).collect()
        };
        let read = |track: &UnitTrack| {
            // With the files that only its compiler reads, if it is refused
            // for them (WP-713).
            let refusal = m.verdict.emitted.get(&track.observer);
            let more = refusal.into_iter().flat_map(|refusal| &refusal.unlisted);
            let all = track.inputs.iter().chain(more);
            let all = all.flat_map(|path| moving(path));
            all.collect::<BTreeSet<_>>()
        };
        let rejected = || tracks.iter().filter(|t| rejected.contains(&t.observer.0));
        let first = rejected().map(|track| {
            let id = track.observer;
            let own = moving(&track.main_path);
            match m.unverifiable.get(&id).filter(|u| !u.differs || own.is_empty()) {
                Some(u) => (id, "unverifiable", u.why.clone(), read(track)),
                None => (id, "file", m.cause(id), own),
            }
        });
        let mut held: Vec<_> = if which == WholeFiles::Last { Vec::new() } else { first.collect() };
        if held.iter().all(|(.., units)| units.is_empty()) {
            let all = rejected().map(|track| {
                let id = track.observer;
                (id, "inputs", m.cause(id), read(track))
            });
            held = all.collect();
        }
        held.retain(|(.., units)| !units.is_empty());
        let (mut units, mut files) = (Units::new(), Vec::new());
        for (id, reason, why, keys) in held {
            let main = compare::main_of(tracks, id);
            units.extend(keys.iter().map(|&key| (key, reason)));
            files.push(Whole { reader: id, main, reason, why, held: keys.len(), units: keys });
        }
        (units, files)
    }
}
