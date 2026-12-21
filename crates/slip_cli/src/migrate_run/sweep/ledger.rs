//! Run-long observations. A map's cursor, insertion rank and unit number
//! never cross the boundary as identities. Only completed comparisons
//! write this ledger.
use super::*;
use slip_model::edits::Side;
use slip_model::hash::tagged_digest;
use slip_model::wire::Encoder;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) enum SiteId {
    Range(Range),
    Insert { path: Vec<u8>, at: u64, side: Side, text: Digest },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) enum WriteId {
    Base,
    Write(Digest),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) struct Ctx(pub Digest);

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) struct Choice {
    pub site: SiteId,
    pub write: WriteId,
    pub ctx: Ctx,
    pub unit: Option<Digest>,
}

impl SiteId {
    pub fn new(ladders: &Ladders, at: &Site, rung: &Rung) -> Self {
        match at {
            Site::Range(r) => Self::Range(r.clone()),
            Site::Insert(i) => {
                // A reset insertion still denotes the original proposal.
                // Canonicalize alternate proposals independently of rank.
                let text = |r: &Rung| match r {
                    Rung::Base => None,
                    Rung::Write { pieces, .. } => Some(Rung::replace(pieces.clone()).content_id()),
                };
                let text = text(rung)
                    .or_else(|| ladders.sites[at].rungs().iter().filter_map(|(_, r)| text(r)).min())
                    .unwrap_or_else(|| Rung::Base.content_id());
                Self::Insert { path: i.path.clone(), at: i.at, side: i.side, text }
            }
        }
    }

    pub(super) fn encode(&self, e: &mut Encoder) {
        match self {
            Self::Range(r) => {
                e.u8(0).bytes(&r.path).uv(r.lo).uv(r.hi);
            }
            Self::Insert { path, at, side, text } => {
                e.u8(1).bytes(path).uv(*at).u8(*side as u8).digest(text);
            }
        }
    }
}

impl From<&Rung> for WriteId {
    fn from(rung: &Rung) -> Self {
        match rung {
            Rung::Base => Self::Base,
            Rung::Write { .. } => Self::Write(rung.content_id()),
        }
    }
}

fn unit_id(ladders: &Ladders, members: &[Site], at: &Site, proposed: &Rung) -> Digest {
    let pairs: BTreeSet<_> = members
        .iter()
        .map(|s| {
            let rung = if s == at { proposed } else { ladders.sites[s].chosen() };
            (SiteId::new(ladders, s, rung), WriteId::from(rung))
        })
        .collect();
    let mut e = Encoder::new();
    for (place, write) in pairs {
        place.encode(&mut e);
        match write {
            WriteId::Base => {
                e.u8(0);
            }
            WriteId::Write(d) => {
                e.u8(1).digest(&d);
            }
        }
    }
    tagged_digest("slip.ladder.unit.v1", e.as_bytes())
}

pub(crate) struct Identities<'a> {
    context: Option<&'a BTreeMap<Site, evidence::birth::Parents>>,
    table: &'a Physical,
    live: &'a BTreeSet<Digest>,
    openings: BTreeMap<&'a [u8], Vec<(u64, u64, u8)>>,
    units: BTreeMap<Digest, Digest>,
}

impl<'a> Identities<'a> {
    pub fn new(ladders: &Ladders, table: &'a Physical, live: &'a BTreeSet<Digest>) -> Self {
        let mut selected = BTreeMap::<&[u8], BTreeSet<(u64, u64)>>::new();
        for (at, l) in &ladders.sites {
            if l.number() != 0 {
                let (path, lo, hi, _) = coordinates(at);
                selected.entry(path).or_default().insert((lo, hi));
            }
        }
        let mut delivered = BTreeSet::new();
        for (token, body) in &table.bodies.sites {
            if !selected
                .get(token.path.as_slice())
                .is_some_and(|w| w.contains(&(token.lo, token.hi)))
            {
                continue;
            }
            for row in &body.observations {
                if matches!(&row.delivery, slip_model::migrate::body::Delivery::Opening(_)) {
                    delivered.insert((row.invocation.as_slice(), row.offset));
                }
            }
        }
        let mut openings = BTreeMap::new();
        for (path, roots) in &table.roots {
            let mut spans = Vec::new();
            for root in roots {
                let mut state = u8::from(delivered.contains(&(path.as_slice(), root.open)));
                if let Some(writes) = selected.get(path.as_slice()) {
                    for (lo, hi) in root.sites.intersection(writes) {
                        state = state.max(if lo == hi { 2 } else { 1 });
                    }
                }
                spans.push((root.open, root.end, state));
            }
            spans.sort_unstable();
            openings.insert(path.as_slice(), spans);
        }
        let units = ladders
            .units
            .iter()
            .filter_map(|(&id, members)| {
                let at = members.first()?;
                Some((id, unit_id(ladders, members, at, ladders.sites[at].chosen())))
            })
            .collect();
        Self { context: None, table, live, openings, units }
    }

    pub(super) fn with_context(
        mut self,
        context: &'a BTreeMap<Site, evidence::birth::Parents>,
    ) -> Self {
        self.context = Some(context);
        self
    }

    pub fn choice(&self, ladders: &Ladders, at: &Site, rung: &Rung) -> Choice {
        let l = &ladders.sites[at];
        let unit = l.unit.map(|id| {
            if rung == l.chosen() {
                self.units[&id]
            } else {
                unit_id(ladders, &ladders.units[&id], at, rung)
            }
        });
        let (path, lo, hi, _) = coordinates(at);
        let opening = self.openings.get(path).and_then(|spans| {
            let end = spans.partition_point(|&(open, ..)| open <= lo);
            spans[..end].iter().rev().find(|&&(_, end, _)| hi <= end)
        });
        let mut e = Encoder::new();
        e.u8(opening.map_or(3, |&(_, _, state)| state));
        for key in transition::participants(ladders, self.table, at) {
            e.digest(&key).bool(self.live.contains(&key));
        }
        // Preserve context identities of choices with no judge prerequisites.
        if let Some(parents) = self.context.and_then(|c| c.get(at)).filter(|ids| !ids.is_empty()) {
            e.bytes(b"birth").uv(parents.len() as u64);
            for &id in parents {
                e.uv(id as u64);
            }
        }
        Choice {
            site: SiteId::new(ladders, at, rung),
            write: WriteId::from(rung),
            ctx: Ctx(tagged_digest("slip.ladder.context.v1", e.as_bytes())),
            unit,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) enum Quality {
    Follow,
    Root,
    Vote,
}

impl Quality {
    pub fn name(self) -> &'static str {
        match self {
            Self::Follow => "follow",
            Self::Root => "root",
            Self::Vote => "vote",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Refutation {
    pub verify_round: u64,
    pub quality: Quality,
}

#[derive(Clone)]
pub(crate) struct Baseline {
    pub pins: BTreeSet<Digest>,
    pub chosen: BTreeMap<SiteId, WriteId>,
    pub rejected: BTreeSet<Digest>,
    pub accepted: BTreeSet<Digest>,
    pub base_readers: BTreeSet<Digest>,
    pub refuted: BTreeSet<SiteId>,
    pub confirmed: BTreeSet<SiteId>,
    pub overlay: Digest,
    pub verify_round: u64,
    pub score: (usize, usize, usize, u64),
}

#[derive(Default)]
pub(crate) struct Ledger {
    pub(super) audit: evidence::Audit,
    diagnostics: BTreeMap<(Digest, Digest), usize>,
    withdrawal: Option<Box<WithdrawalTrial>>,
    pub(super) retry: Option<WiderWithdrawal>,
    pub(super) restored_withdrawal: bool,
    pub refuted: BTreeMap<Choice, Refutation>,
    pub confirmed: BTreeMap<Choice, u64>,
    pub previous: Option<Baseline>,
    pub best: Option<Baseline>,
    pub complete: bool,
    pub would_skip: BTreeMap<u64, u64>,
}

/// The physical choices of one ledger element live until its
/// immediate recheck. The prior reader diagnosis remains in blame.
struct WithdrawalTrial {
    element: usize,
    overlay: Digest,
    readers: BTreeSet<Digest>,
    ladders: Ladders,
    trials: Trials,
    withdrawal: withdraw::Withdrawal,
    evidence: usize,
    explain: usize,
}

/// The next trial keeps the prior file reset and its original requesters.
/// Files added for harmed readers are not new requests to freeze them.
pub(super) struct WiderWithdrawal {
    element: usize,
    overlay: Digest,
    harmed: BTreeSet<Digest>,
    readers: BTreeSet<Digest>,
    pub(super) start: u64,
    pub(super) files: BTreeMap<Vec<u8>, BTreeSet<Digest>>,
}

impl Projection {
    pub(super) fn propose_withdrawal(
        &mut self,
        tracks: &[crate::migrate_run::UnitTrack],
        verdict: &publication::Verdict,
        table: &Physical,
        movers: &BTreeSet<Digest>,
        plan_round: u64,
        slots: withdraw::Refuted,
    ) -> bool {
        let mut readers: BTreeSet<_> = verdict.rejected.keys().copied().collect();
        if readers.is_empty() {
            readers.clone_from(&slots.readers);
        }
        let prior = self.trace.ledger.retry.as_ref();
        if prior.is_some_and(|retry| retry.readers != readers) {
            return false;
        }
        let prior = prior.map(|retry| retry.element);
        let before = self.withdrawal.clone();
        let ladders = self.ladders.clone();
        let trials = self.trials.clone();
        let evidence = self.evidence.len();
        let explain = self.explain.len();
        if !self.withdraw(tracks, verdict, table, movers, plan_round, slots) {
            return false;
        }
        let event = self.withdrawal.events.last_mut().expect("withdrawal event");
        if readers.is_empty() || self.withdrawal.file_event != Some(verdict.verify_round) {
            self.retire_reset(&ladders);
            return true;
        }
        let removed = self.withdrawal.entities.difference(&before.entities).copied().collect();
        let element = self.trace.ledger.audit.withdrawal(verdict.verify_round, &readers, removed);
        if let Value::Object(fields) = event {
            fields.push(("element".into(), json_u64(element as u64)));
            if let Some(prior) = prior {
                fields.push(("widened_from".into(), json_u64(prior as u64)));
            }
        }
        self.trace.ledger.withdrawal = Some(Box::new(WithdrawalTrial {
            element,
            overlay: self.trace.ledger.previous.as_ref().unwrap().overlay,
            readers,
            ladders,
            trials,
            withdrawal: before,
            evidence,
            explain,
        }));
        true
    }

    /// A recheck has exactly one trial, so the ledger can charge
    /// every newly rejected reader to that file reset. Restore that
    /// exact projection before trying a larger reset against it.
    pub(super) fn decide_withdrawal(&mut self) -> bool {
        let Some(trial) = self.trace.ledger.withdrawal.take() else { return false };
        let Some(harmed) = self.trace.ledger.audit.decide_withdrawal(trial.element) else {
            self.retire_reset(&trial.ladders);
            return false;
        };
        self.trace.ledger.retry = Some(WiderWithdrawal {
            element: trial.element,
            overlay: trial.overlay,
            readers: trial.readers,
            harmed,
            start: self.withdrawal.start.unwrap(),
            files: std::mem::take(&mut self.withdrawal.last_files),
        });
        self.restored = true;
        self.ladders = trial.ladders;
        self.trials = trial.trials;
        self.evidence.truncate(trial.evidence);
        self.explain.truncate(trial.explain);
        let events = std::mem::take(&mut self.withdrawal.events);
        let rechecks = std::mem::take(&mut self.withdrawal.rechecks);
        self.withdrawal = trial.withdrawal;
        self.withdrawal.events = events;
        self.withdrawal.rechecks = rechecks;
        let event = self.withdrawal.events.last_mut().unwrap();
        self.trace.ledger.restored_withdrawal = true;
        if let Value::Object(fields) = event {
            fields.push(("state".into(), Value::Str("reverted".into())));
            fields.push(("reverted_at".into(), json_u64(self.last_round)));
        }
        true
    }

    /// Read file membership on the restored image, where the harmed
    /// readers accepted. The failed parse can have lost some of its inputs.
    pub(super) fn can_widen(
        &mut self,
        id: Digest,
        overlay: &Overlay,
        report: &slip_verify::run::Report,
    ) -> bool {
        let Some(retry) = &mut self.trace.ledger.retry else { return true };
        if id != retry.overlay {
            return false;
        }
        let before = retry.files.len();
        let mut independent = false;
        for file in overlay.files.iter().filter(|f| f.pre != f.post) {
            if report.migration_file_readers(&file.path).any(|id| retry.harmed.contains(&id)) {
                retry.files.entry(file.path.clone()).or_default();
            } else if !retry.files.contains_key(&file.path) {
                independent = true;
            }
        }
        independent && retry.files.len() > before
    }
}

impl Ledger {
    fn record(&mut self, choice: Choice, round: u64, quality: Quality) {
        let row = self.refuted.entry(choice).or_insert(Refutation { verify_round: round, quality });
        if quality >= row.quality {
            *row = Refutation { verify_round: round, quality };
        }
    }

    fn baseline(b: &Baseline) -> Value {
        json_obj(vec![
            ("verify_round", json_u64(b.verify_round)),
            ("overlay", Value::Str(b.overlay.to_string())),
            ("pins", json_u64(b.pins.len() as u64)),
            ("chosen", json_u64(b.chosen.len() as u64)),
            ("refuted", json_u64(b.refuted.len() as u64)),
            ("rejected", json_u64(b.rejected.len() as u64)),
            ("accepted", json_u64(b.accepted.len() as u64)),
            ("base_readers", json_u64(b.base_readers.len() as u64)),
        ])
    }

    pub fn report(&self) -> Value {
        json_obj(vec![
            (
                "ledger_would_skip",
                Value::Array(
                    self.would_skip
                        .iter()
                        .map(|(&map, &n)| {
                            json_obj(vec![("map_round", json_u64(map)), ("count", json_u64(n))])
                        })
                        .collect(),
                ),
            ),
            ("confirmed", json_u64(self.confirmed.len() as u64)),
            (
                "refuted",
                Value::Array(
                    self.refuted
                        .iter()
                        .map(|(c, r)| {
                            let place = match &c.site {
                                SiteId::Range(s) => blame::location(&Site::Range(s.clone())),
                                SiteId::Insert { path, at, side, text } => json_obj(vec![
                                    (
                                        "path",
                                        Value::Str(String::from_utf8_lossy(path).into_owned()),
                                    ),
                                    ("at", json_u64(*at)),
                                    ("side", Value::Str(format!("{side:?}"))),
                                    ("text", Value::Str(text.to_string())),
                                ]),
                            };
                            json_obj(vec![
                                ("site", place),
                                (
                                    "write",
                                    Value::Str(match c.write {
                                        WriteId::Base => "base".into(),
                                        WriteId::Write(d) => d.to_string(),
                                    }),
                                ),
                                ("unit", c.unit.map_or(Value::Null, |d| Value::Str(d.to_string()))),
                                ("ctx", Value::Str(c.ctx.0.to_string())),
                                ("verify_round", json_u64(r.verify_round)),
                                ("quality", Value::Str(r.quality.name().into())),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("previous", self.previous.as_ref().map_or(Value::Null, Self::baseline)),
            ("best", self.best.as_ref().map_or(Value::Null, Self::baseline)),
        ])
    }
}

impl Projection {
    fn unlinked_uses(&self, blame: &mut blame::Round, live: &BTreeSet<Digest>, table: &Physical) {
        // A located use is still unlinked when it has neither a
        // moving subject of its own nor a route through a trial write.
        // A newly ambiguous resident, for instance, has no winner.
        for (key, (row, at)) in std::mem::take(&mut blame.unedited_diagnostics) {
            // A pin can leave the target stationary but split its recorded
            // lookup, or diagnose the very site which requested that pin.
            // These are linked votes, even without a live moving subject.
            if let Site::Range(r) = &at
                && (table.broken(&r.path, r.lo, r.hi, &|k| !live.contains(k)).next().is_some()
                    || self.trace.ledger.audit.pending_pin_at(r))
            {
                continue;
            }
            if self.ladders.sites.get(&at).is_none_or(|l| l.number() == 0)
                && (!self.ladders.sites.contains_key(&at)
                    || self.repair_subjects(&at, live).is_empty())
                && !blame
                    .routes
                    .values()
                    .any(|uses| uses.get(&key.0).is_some_and(|sites| sites.contains(&at)))
            {
                blame.unlocated.insert(key, row);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn observe_judgment(
        &mut self,
        map: u64,
        table: &Physical,
        pins: &[Digest],
        live: &BTreeSet<Digest>,
        checked: &MigrationReport,
        verdict: &publication::Verdict,
        base_readers: &BTreeSet<Digest>,
        blame: &mut blame::Round,
        overlay: Digest,
    ) {
        self.unlinked_uses(blame, live, table);
        let ledger = &mut self.trace.ledger;
        let round = verdict.verify_round;
        let ids = Identities::new(&self.ladders, table, live).with_context(&self.trace.context);
        ledger.confirmed.clear();
        let mut chosen = BTreeMap::new();
        let mut refuted = BTreeSet::new();
        let mut repeats = 0;
        let mut learned = Vec::new();
        for (at, l) in &self.ladders.sites {
            let choice = ids.choice(&self.ladders, at, l.chosen());
            self.trace.cursor.pending_retries.remove(&choice);
            chosen.insert(choice.site.clone(), choice.write);
            if ledger.refuted.contains_key(&choice) {
                repeats += 1;
            }
            if blame.failures.contains_key(at) {
                refuted.insert(choice.site.clone());
                let quality = if self.checked_slots.get(at) == Some(&SiteAnswer::Refuted) {
                    Quality::Vote
                } else if let Some(row) = blame.sites.get(at) {
                    row.quality()
                } else {
                    Quality::Follow
                };
                Self::remember_base(&mut self.trace.cursor, at, &choice);
                learned.push((choice, quality));
            } else if self.checked_slots.get(at) == Some(&SiteAnswer::Confirmed) {
                ledger.confirmed.insert(choice, round);
            }
        }
        for (choice, quality) in learned {
            ledger.record(choice, round, quality);
        }
        *ledger.would_skip.entry(map).or_default() += repeats;
        // Missing comparisons and cut-short diagnostics both leave the
        // reader without a verdict. Use the same set for the checkpoint.
        blame.no_verdict.extend(&verdict.missing);
        let rejected: BTreeSet<_> = verdict.rejected.keys().copied().collect();
        let accepted = checked
            .observers
            .iter()
            .map(|o| o.observer)
            .filter(|id| {
                !rejected.contains(id)
                    && !blame.no_verdict.contains(id)
                    && !verdict.no_pre_image.contains(id)
            })
            .collect();
        let pins: BTreeSet<_> = pins.iter().chain(&self.pins).copied().collect();
        let score = (
            rejected.union(&blame.no_verdict).count(),
            refuted.len() + blame.units.len(),
            pins.len(),
            round,
        );
        let current = Baseline {
            pins,
            chosen,
            rejected,
            accepted,
            base_readers: base_readers.clone(),
            refuted,
            confirmed: ledger.confirmed.keys().map(|c| c.site.clone()).collect(),
            overlay,
            verify_round: round,
            score,
        };
        let comparison =
            self.trace.isolation.as_ref().and_then(|q| q.control()).or(ledger.previous.as_ref());
        if self.trace.isolation.is_none()
            && let Some(last) = comparison
        {
            for (&(reader, _), &row) in &blame.unlocated {
                let key = (reader, row);
                if last.rejected.contains(&reader)
                    && blame.diagnostic_rows.get(&key) > ledger.diagnostics.get(&key)
                {
                    blame.new_unlocated.insert(reader);
                }
            }
        }
        ledger.diagnostics = std::mem::take(&mut blame.diagnostic_rows);
        if let Some(q) = &self.trace.isolation {
            q.withdrawn_sites(&self.ladders, blame);
        }
        ledger.audit.measure(comparison, &current, blame, &self.ladders, table);
        let failed = self.trials.rejected_origins(&self.ladders, &blame.failures);
        for (at, kind) in self.trials.active_writes() {
            if failed.contains(at) {
                self.trace.cursor.spend(at, kind);
            }
        }
        ledger.audit.refuted_trials(failed, &self.ladders, round);
        ledger.audit.spent_in(blame, round);
        ledger.complete = blame.no_verdict.is_empty() && blame.context_missing.is_empty();
        ledger.previous = Some(current);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_reduce::ladder::{Insertion, Piece, Proposal};

    fn write(text: &[u8]) -> Rung {
        Rung::replace(vec![Piece::Literal(text.to_vec())])
    }

    #[test]
    fn wp509_reordered_rungs_match_by_content_and_context_across_maps() {
        let table = Physical::default();
        let key = Digest([1; 32]);
        let live = BTreeSet::from([key]);
        let place = site(b"/a", 1, 3);
        let mut trace = Trace::default();
        for (round, texts, expected) in
            [(1, [b"a", b"b"], 0), (2, [b"b", b"a"], 0), (3, [b"a", b"b"], 1)]
        {
            let mut sweep = Sweep::default();
            sweep.proposals.add(Proposal {
                site: place.clone(),
                rungs: vec![(0, write(texts[0])), (1, write(texts[1]))],
                subjects: vec![key],
                unit: vec![],
            });
            let mut projection = sweep.finish(&Offers::default(), &ContestTally::default());
            projection.resume(trace);
            assert_eq!(projection.ladders.sites[&place].number(), 1);
            let mut blame = blame::Round::default();
            blame.binding(place.clone(), true);
            projection.observe_judgment(
                round,
                &table,
                &[],
                &live,
                &publication_tests::checked(),
                &publication::Verdict {
                    verify_round: round,
                    checked: true,
                    ..publication::Verdict::default()
                },
                &BTreeSet::new(),
                &mut blame,
                key,
            );
            trace = projection.trace;
            assert_eq!(trace.ledger.would_skip[&round], expected);
            let changed = BTreeSet::new();
            let ids = Identities::new(&projection.ladders, &table, &changed);
            assert!(!trace.ledger.refuted.contains_key(&ids.choice(
                &projection.ladders,
                &place,
                &write(texts[0])
            )));
        }
        assert_eq!(trace.ledger.refuted.len(), 2);
    }

    #[test]
    fn wp509_context_tracks_the_opening_and_ignores_unrelated_movers() {
        let mut table = Physical::default();
        table.roots.insert(
            b"/a".to_vec(),
            vec![slip_reduce::fold::DeclarationRoot {
                open: 1,
                end: 50,
                sites: BTreeSet::from([(2, 5)]),
                units: BTreeSet::new(),
            }],
        );
        let mut proposals = Proposals::default();
        let opening = site(b"/a", 2, 5);
        let nested = site(b"/a", 7, 9);
        for at in [&opening, &nested] {
            proposals.add(Proposal {
                site: at.clone(),
                rungs: vec![(0, write(b"new"))],
                subjects: vec![],
                unit: vec![],
            });
        }
        let mut ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
        let context = |ladders: &Ladders, live: &BTreeSet<Digest>| {
            Identities::new(ladders, &table, live).choice(ladders, &nested, &write(b"new")).ctx
        };
        let live = BTreeSet::new();
        let renamed = context(&ladders, &live);
        assert_eq!(renamed, context(&ladders, &BTreeSet::from([Digest([3; 32])])));
        ladders.undo(&opening);
        assert_ne!(renamed, context(&ladders, &live));
    }

    #[test]
    fn wp509_insertion_rank_and_unit_allocation_are_local_but_text_and_token_are_not() {
        let table = Physical::default();
        let live = BTreeSet::new();
        let map = |rank, text: &[u8], lo| {
            let mut proposals = Proposals::default();
            let at =
                Site::Insert(Insertion { path: b"/a".to_vec(), at: 10, side: Side::Before, rank });
            let rung = Rung::Write {
                pieces: vec![Piece::Literal(text.to_vec())],
                token: Some(slip_model::edits::TokenRange { lo, hi: 24 }),
            };
            proposals.add(Proposal {
                site: at.clone(),
                rungs: vec![(0, rung.clone())],
                subjects: vec![],
                unit: vec![at.clone()],
            });
            let ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
            Identities::new(&ladders, &table, &live).choice(&ladders, &at, &rung)
        };
        let original = map(1, b"xyz", 20);
        assert_eq!(original, map(7, b"xyz", 20));
        assert_ne!(original.site, map(1, b"zyx", 20).site);
        assert_ne!(original.write, map(1, b"xyz", 21).write);
        assert_ne!(original.unit, map(1, b"xyz", 21).unit);
    }
}
