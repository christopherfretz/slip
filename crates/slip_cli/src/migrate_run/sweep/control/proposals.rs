//! Enumerate from the measured control. Replaying a recipe must produce
//! exactly its named content, even in a smaller half of a trial.
use super::*;
use blame::directives::Split;
use slip_model::hash::tagged_digest;
use slip_model::wire::Encoder;
type Requests = BTreeMap<protocol::Digest, BTreeSet<protocol::Digest>>;

#[derive(Clone)]
pub(super) enum Change {
    Step(Site, Rung, Rung),
    NewOnly(Box<new_only::Write>),
    Pair(Site, Split),
    Anchor(Site, BTreeSet<Digest>),
    FileAnchor(Site),
    Soft { at: Site, kind: &'static str, cuts: Rc<AliasCuts>, predicted: bool },
}

fn step(l: &Ladders, at: &Site, r: &Rung) -> Delta {
    let mut e = Encoder::new();
    ledger::SiteId::new(l, at, r).encode(&mut e);
    Delta::Step {
        site: tagged_digest("slip.control.site.v1", e.as_bytes()).0,
        write: r.content_id().0,
    }
}

fn insert(l: &Ladders, slots: &BTreeSet<Site>, kind: &'static str) -> Option<Delta> {
    let mut anchors = Encoder::new();
    let mut text = Encoder::new();
    for slot in slots {
        let Site::Insert(i) = slot else { return None };
        anchors.bytes(&i.path).uv(i.at).u8(i.side as u8);
        let Rung::Write { pieces, .. } = l.sites.get(slot)?.chosen() else { return None };
        text.digest(&Rung::replace(pieces.clone()).content_id());
    }
    (!slots.is_empty()).then(|| Delta::Insert {
        kind,
        anchor: tagged_digest("slip.control.anchor.v1", anchors.as_bytes()).0,
        text: tagged_digest("slip.control.insert.v1", text.as_bytes()).0,
    })
}

impl Engine<'_, '_> {
    fn install(&mut self, change: &Change, round: u64) -> Option<Delta> {
        self.install_with_slot(change, round).map(|(delta, _)| delta)
    }
    fn install_with_slot(&mut self, change: &Change, round: u64) -> Option<(Delta, Option<Site>)> {
        let p = &mut *self.p;
        let (slots, kind) = match change {
            Change::FileAnchor(at) => {
                let (slot, anchor) = p.file_anchor(at, self.context).ok()?;
                p.trials.anchors.insert(slot.clone(), anchor);
                (BTreeSet::from([slot]), "namespace_anchor")
            }
            Change::Anchor(at, readers) => {
                let mut request = anchors::Request::default();
                request.readers.clone_from(readers);
                request.round = round;
                let (slot, anchor) = p.anchor(at, self.context, &mut request).ok()?;
                p.trials.anchors.insert(slot.clone(), anchor);
                (BTreeSet::from([slot]), "namespace_anchor")
            }
            Change::Pair(at, pair) => {
                let slot = pair.try_pair(at, &mut p.ladders, self.context.rule)?;
                p.paired.insert(slot.clone());
                (BTreeSet::from([slot]), "directive_pair")
            }
            Change::Soft { at, kind, cuts, predicted } => {
                let subjects = p.repair_subjects(at, &self.movers);
                let chosen = if *predicted {
                    p.trials
                        .predict_alias(
                            self.context,
                            &mut p.ladders,
                            at,
                            &self.movers,
                            &p.pins,
                            round,
                        )
                        .ok()?
                } else {
                    let Selection::Ready(choice) = p.trials.choose(
                        self.context,
                        &mut p.ladders,
                        at,
                        cuts,
                        true,
                        subjects,
                        &self.movers,
                        &p.pins,
                        round,
                        false,
                        Some(kind),
                    ) else {
                        return None;
                    };
                    choice
                };
                if !chosen.trial || chosen.kind != *kind {
                    return None;
                }
                let slots = if let Some(s) = chosen.introduction {
                    BTreeSet::from([s])
                } else {
                    p.trials.wrap_slots(at)
                };
                (slots, *kind)
            }
            Change::NewOnly(write) => {
                let l = p.ladders.sites.get_mut(&write.at)?;
                if l != &write.before {
                    return None;
                }
                l.clone_from(&write.after);
                return Some((step(&p.ladders, &write.at, write.after.chosen()), None));
            }
            Change::Step(at, rung, _) => {
                return p.ladders.retry(at, rung).then(|| (step(&p.ladders, at, rung), None));
            }
        };
        Some((insert(&p.ladders, &slots, kind)?, slots.into_iter().next()))
    }

    fn remove(&mut self, c: &Control, target: &Delta) -> bool {
        let Some(group) = c.accepted.iter().find(|u| u.contains(target)) else { return false };
        let p = &mut *self.p;
        let mut slots = BTreeSet::new();
        for d in group {
            match self.changes.get(d) {
                Some(Change::NewOnly(write)) => {
                    p.ladders.sites.insert(write.at.clone(), write.before.clone());
                }
                Some(Change::Step(at, _, before)) => {
                    if !p.ladders.retry(at, before) {
                        return false;
                    }
                }
                Some(Change::Soft { at, kind: "wrap", .. }) => {
                    slots.extend(p.trials.wrap_slots(at));
                }
                Some(Change::Anchor(at, _) | Change::FileAnchor(at)) => {
                    let Some((slot, _)) = p.trials.anchors.iter().find(|(_, a)| &a.origin == at)
                    else {
                        return false;
                    };
                    let slot = slot.clone();
                    p.trials.anchors.remove(&slot);
                    slots.insert(slot);
                }
                Some(Change::Soft { .. } | Change::Pair(..)) => {
                    let Delta::Insert { kind, .. } = d else { return false };
                    let Some(slot) = p.ladders.sites.keys().find(|s| {
                        matches!(s, Site::Insert(_))
                            && insert(&p.ladders, &BTreeSet::from([(*s).clone()]), kind).as_ref()
                                == Some(d)
                    }) else {
                        return false;
                    };
                    slots.insert(slot.clone());
                }
                None => return false,
            }
        }
        p.trials.park(&slots, &mut p.pins);
        for slot in slots {
            p.ladders.undo(&slot);
            p.paired.remove(&slot);
        }
        true
    }

    pub(super) fn apply_units(&mut self, c: &Control, units: &[Unit]) -> bool {
        let round = c.judgment.evidence.verdict.verify_round;
        let all: BTreeSet<_> = units.iter().flat_map(|u| &u.deltas).collect();
        for d in all {
            if let Delta::Withdraw { target } = d {
                if !self.remove(c, target) {
                    return false;
                }
            } else {
                let Some(change) = self.changes.get(d).cloned() else { return false };
                if self.install(&change, round).as_ref() != Some(d) {
                    return false;
                }
            }
        }
        true
    }

    fn routed(&self, at: &Site, req: &Requests) -> Option<(Site, Split)> {
        let Site::Range(r) = at else { return None };
        let table = self.context.table;
        let routes = table.directive_routes.get(r)?;
        for reader in req.keys() {
            for (path, start) in routes.get(&Digest(*reader)).into_iter().flatten() {
                let Some(rows) = table.directives.get(path) else { continue };
                let Some((&(lo, end), owners)) = rows.range((*start, 0)..).next() else { continue };
                if lo != *start || owners.len() != 1 {
                    continue;
                }
                let &(a, b, key, _) = owners.first()?;
                let names = self.p.survey.directives.get(&(path.clone(), lo))?;
                let directive = site(path, a, b);
                if names.len() == 1
                    && !self
                        .p
                        .ladders
                        .sites
                        .get(&directive)
                        .is_some_and(|l| l.number() != 0 || l.unit.is_some())
                {
                    return Some((directive, Split { end, key, path: names.first()?.clone() }));
                }
            }
        }
        None
    }

    fn remember_step(&mut self, at: &Site, rung: Rung) -> Delta {
        let l = &self.p.ladders;
        let d = step(l, at, &rung);
        self.changes
            .insert(d.clone(), Change::Step(at.clone(), rung, l.sites[at].chosen().clone()));
        d
    }

    pub(super) fn next_units(&mut self, c: &Control, ledger: &protocol::Ledger) -> Vec<Unit> {
        self.directive_forms.observe(c);
        let m = &c.judgment.evidence;
        m.frame.restore(self.p);
        // Keep the inverse recipes of accepted units only. In particular
        // a G5 retry must use the current request and its new cuts.
        self.changes.retain(|d, _| c.accepted.iter().any(|u| u.contains(d)));
        let mut units = Vec::new();
        let mut repairs = BTreeSet::new();
        for at in m.failures.keys() {
            let Some(l) = self.p.ladders.sites.get(at) else { continue };
            if l.unit.is_some() || self.p.ladders.dropped.contains_key(at) {
                continue;
            }
            if m.missing_roots.contains(at)
                && let Some(form) = self.directive_form(at)
            {
                match form {
                    new_only::Form::Blocked(reason) => {
                        self.directive_forms.blocked.insert(at.clone(), reason);
                    }
                    new_only::Form::NewOnly(write, retire) => {
                        let d = step(&self.p.ladders, at, write.after.chosen());
                        if ledger.available(&d) {
                            self.directive_forms.tried.insert(d.clone(), at.clone());
                            self.changes.insert(d.clone(), Change::NewOnly(write));
                            let mut unit = Unit::one(d);
                            if let Some(slot) = retire {
                                unit.deltas.insert(self.remember_step(&slot, Rung::Base));
                            }
                            unit.requesters = m.requests.get(at).cloned().unwrap_or_default();
                            units.push(unit);
                            continue;
                        }
                    }
                }
            }
            // A moving subject must keep its write until a repair replaces
            // it in the same unit. Other sites can try the original spelling
            // at its ordinary position in the ladder.
            let next =
                l.rungs().iter().skip_while(|(_, r)| r != l.chosen()).skip(1).find(|(_, r)| {
                    (r != &Rung::Base || self.p.repair_subjects(at, &self.movers).is_empty())
                        && ledger.available(&step(&self.p.ladders, at, r))
                });
            if let Some((_, rung)) = next {
                let mut unit = Unit::one(self.remember_step(at, rung.clone()));
                unit.requesters = m.requests.get(at).cloned().unwrap_or_default();
                units.push(unit);
            } else if matches!(at, Site::Range(_)) {
                repairs.insert(at.clone());
            }
        }
        if !self.context.table.anchors_disabled {
            for at in self.directive_forms.rejected(ledger) {
                if !repairs.contains(&at) {
                    continue;
                }
                let candidate = self.anchored_pair(&at, m, ledger);
                m.frame.restore(self.p);
                if let Some(unit) = candidate {
                    repairs.remove(&at);
                    units.push(unit);
                }
            }
        }
        self.soft_units(m, ledger, &repairs, &mut units);
        units
    }

    // Both prior spellings were judged. Restore the written old name
    // and pair it with a new directive and an empty opening, atomically.
    fn anchored_pair(
        &mut self,
        at: &Site,
        m: &Measured,
        ledger: &protocol::Ledger,
    ) -> Option<Unit> {
        use slip_model::edits::Side;
        use slip_model::migrate::MigrateRule;
        use slip_reduce::ladder::Insertion;
        let Site::Range(r) = at else { return None };
        if !self.p.ladders.nominations.contains_key(r) {
            return None;
        }
        let (&(_, end), owners) =
            self.context.table.directives.get(&r.path)?.range(..=(r.lo, u64::MAX)).next_back()?;
        let &(lo, hi, key, _) = owners.first()?;
        if owners.len() != 1 || (lo, hi) != (r.lo, r.hi) {
            return None;
        }
        let round = m.verdict.verify_round;
        let change = Change::FileAnchor(at.clone());
        let (opening, slot) = self.install_with_slot(&change, round)?;
        let slot = slot?;
        let mut unit = Unit::one(opening.clone());
        unit.requesters = m.requests.get(at)?.clone();
        unit.deltas.insert(self.remember_step(at, Rung::Base));
        let after =
            Site::Insert(Insertion { path: r.path.clone(), at: end, side: Side::After, rank: 2 });
        if let Some(other) = self.p.ladders.sites.get(&after) {
            if other.unit.is_some() {
                return None;
            }
            let name = MigrateRule::format_path(&self.context.rule.to);
            if other.number() == 0 {
                let (_, rung) =
                    other.rungs().iter().find(|(_, r)| new_only::duplicate(r, end, &name))?;
                unit.deltas.insert(self.remember_step(&after, rung.clone()));
            } else if !new_only::duplicate(other.chosen(), end, &name) {
                return None;
            }
        } else {
            let pair =
                Change::Pair(at.clone(), Split { end, key, path: self.context.rule.from.clone() });
            let d = self.install(&pair, round)?;
            self.changes.entry(d.clone()).or_insert(pair);
            unit.deltas.insert(d);
        }
        if !unit.deltas.iter().all(|d| ledger.available(d)) {
            return None;
        }
        self.changes.entry(opening).or_insert(change);
        self.directive_forms.anchored.insert(at.clone(), slot);
        Some(unit)
    }

    fn soft_units(
        &mut self,
        m: &Measured,
        ledger: &protocol::Ledger,
        repairs: &BTreeSet<Site>,
        units: &mut Vec<Unit>,
    ) {
        let round = m.verdict.verify_round;
        let cuts =
            Rc::new(self.p.alias_cuts(repairs, &m.failures, &self.movers, Some(self.context)));
        let mut pairs = BTreeMap::new();
        let mut widen = BTreeMap::<Vec<u8>, Requests>::new();
        for at in repairs {
            let requests = m.requests.get(at).cloned().unwrap_or_default();
            let base = self.p.ladders.sites[at].number() == 0;
            let pair = self
                .p
                .splits
                .get(at)
                .filter(|v| v.len() == 1)
                .map(|s| (at.clone(), s.first().unwrap().clone()))
                .or_else(|| if base { self.routed(at, &requests) } else { None });
            if let Some((directive, split)) = pair {
                let change = Change::Pair(directive.clone(), split);
                let key = pairs.get(&directive).cloned().or_else(|| self.install(&change, round));
                if let Some(d) = key.filter(|d| ledger.available(d)) {
                    pairs.insert(directive.clone(), d.clone());
                    self.changes.insert(d.clone(), change);
                    let mut unit = Unit::one(d);
                    if !base && directive == *at {
                        unit.deltas.insert(self.remember_step(at, Rung::Base));
                    }
                    unit.requesters = requests;
                    units.push(unit);
                    continue;
                }
            }
            // A missing view on a shared directive can survive a rejected
            // retarget. Only that directive's measured readers may request
            // the empty reopening. It never adopts the opening's members.
            if matches!(at,Site::Range(r) if self.p.ladders.nominations.contains_key(r))
                && !requests.is_empty()
            {
                let change =
                    Change::Anchor(at.clone(), requests.keys().copied().map(Digest).collect());
                if let Some(d) = self.install(&change, round).filter(|d| ledger.available(d)) {
                    self.changes.insert(d.clone(), change);
                    let mut unit = Unit::one(d);
                    if !base {
                        unit.deltas.insert(self.remember_step(at, Rung::Base));
                    }
                    unit.requesters = requests;
                    units.push(unit);
                    continue;
                }
            }
            for kind in ["wrap", "forwarder", "old_spelling_alias"] {
                let change =
                    Change::Soft { at: at.clone(), kind, cuts: cuts.clone(), predicted: false };
                let Some(d) = self.install(&change, round).filter(|d| ledger.available(d)) else {
                    continue;
                };
                self.changes.entry(d.clone()).or_insert(change);
                let mut unit = Unit::one(d);
                if kind == "old_spelling_alias" {
                    if !base {
                        unit.deltas.insert(self.remember_step(at, Rung::Base));
                    }
                    if let Site::Range(r) = at
                        && let Some(known) = self
                            .context
                            .table
                            .old_readers
                            .get(&r.path)
                            .and_then(|f| f.get(&(r.lo, r.hi)))
                    {
                        for (&id, rows) in &requests {
                            if known.contains(&Digest(id)) {
                                widen
                                    .entry(r.path.clone())
                                    .or_default()
                                    .entry(id)
                                    .or_default()
                                    .extend(rows);
                            }
                        }
                    }
                }
                unit.requesters = requests;
                units.push(unit);
                break;
            }
        }
        self.predictions(m, ledger, widen, units, &cuts);
    }
    fn predictions(
        &mut self,
        m: &Measured,
        ledger: &protocol::Ledger,
        widen: BTreeMap<Vec<u8>, Requests>,
        units: &mut Vec<Unit>,
        cuts: &Rc<AliasCuts>,
    ) {
        let round = m.verdict.verify_round;
        for (path, requests) in widen {
            for (&(lo, hi), readers) in &self.context.table.old_readers[&path] {
                let at = site(&path, lo, hi);
                if m.failures.contains_key(&at) || !self.p.ladders.sites.contains_key(&at) {
                    continue;
                }
                let req: Requests = requests
                    .iter()
                    .filter(|(id, _)| readers.contains(&Digest(**id)))
                    .map(|(&k, v)| (k, v.clone()))
                    .collect();
                if req.is_empty() {
                    continue;
                }
                let change = Change::Soft {
                    at,
                    kind: "old_spelling_alias",
                    cuts: cuts.clone(),
                    predicted: true,
                };
                if let Some(d) = self.install(&change, round).filter(|d| ledger.available(d)) {
                    self.changes.entry(d.clone()).or_insert(change);
                    let mut unit = Unit::one(d);
                    unit.requesters = req;
                    units.push(unit);
                }
            }
        }
    }
}

// Only measured rows may request a retreat. For unedited text the range is
// the recorded lookup selected by blame, never a name parsed from prose.
impl Engine<'_, '_> {
    pub(super) fn site_offers(&mut self, c: &Control) -> Vec<Unit> {
        let m = &c.judgment.evidence;
        m.frame.restore(self.p);
        let rejected = c.rejected();
        let targets: BTreeSet<_> = m
            .requests
            .iter()
            .filter(|&(at, rows)| {
                matches!(at, Site::Range(_))
                    && rows.keys().any(|r| rejected.contains(r))
                    && self.p.ladders.sites.get(at).is_some_and(|l| l.unit.is_none())
                    && !self.p.ladders.dropped.contains_key(at)
            })
            .map(|(at, _)| at.clone())
            .collect();
        let cuts =
            Rc::new(self.p.alias_cuts(&targets, &m.failures, &self.movers, Some(self.context)));
        let mut units = vec![];
        for at in targets {
            let Site::Range(r) = &at else { continue };
            let mut requests = m.requests[&at].clone();
            requests.retain(|id, _| rejected.contains(id));
            let change = if self.p.ladders.nominations.contains_key(r) {
                Change::Anchor(at.clone(), requests.keys().copied().map(Digest).collect())
            } else {
                Change::Soft {
                    at: at.clone(),
                    kind: "old_spelling_alias",
                    cuts: cuts.clone(),
                    predicted: false,
                }
            };
            let base = self.p.ladders.sites[&at].number() == 0;
            let Some((d, Some(slot))) = self.install_with_slot(&change, m.verdict.verify_round)
            else {
                continue;
            };
            let Rung::Write { pieces, .. } = self.p.ladders.sites[&slot].chosen() else { continue };
            let [slip_reduce::ladder::Piece::Literal(bytes)] = pieces.as_slice() else { continue };
            let text = String::from_utf8_lossy(bytes);
            self.retreat_report.offer(&d, &at, &slot, &text, &requests);
            self.changes.entry(d.clone()).or_insert(change);
            let mut unit = Unit::one(d);
            if !base {
                unit.deltas.insert(self.remember_step(&at, Rung::Base));
            }
            unit.requesters = requests;
            units.push(unit);
        }
        units
    }
}
