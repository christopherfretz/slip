//! WP-889 (`spec/landed/migrate/WP-863.md` §6). What a kept name named stays
//! instead of the unit around it, as a trial. The first judgment after it
//! decides, and a trial that did not cure is given back: the names move again and
//! the unit stays, as if the trial had not been.
use super::compare::Rows;
use super::holds::{Place, StayHold};
use super::*;
use crate::migrate_run::census::Follows;

/// The reason of a name that stays instead of a unit.
pub(super) const REASON: &str = "finding_name";

/// `units` with each unit of `trials` in the place of its names. None if there is no
/// name among them.
pub(super) fn without(
    units: &BTreeMap<Digest, &'static str>,
    trials: &BTreeMap<Digest, BTreeSet<Digest>>,
) -> Option<BTreeMap<Digest, &'static str>> {
    let mut left = units.clone();
    left.retain(|_, why| *why != REASON);
    if left.len() == units.len() {
        return None;
    }
    let asked = trials.iter().filter(|(_, names)| names.iter().any(|n| units.contains_key(n)));
    for (&unit, _) in asked {
        left.entry(unit).or_insert("finding");
    }
    Some(left)
}

impl Engine<'_, '_> {
    /// The units that a rejection asks for, and those that have names among them in
    /// their place: what a kept name named stays instead of the unit around it.
    pub(super) fn asked_units(
        &self,
        blame: &blame::Round,
        rows: &mut Rows,
    ) -> (BTreeMap<Digest, &'static str>, BTreeMap<Digest, BTreeSet<Digest>>) {
        let (mut units, mut trials) = (BTreeMap::new(), BTreeMap::new());
        for (key, why) in &blame.units {
            let names = blame.instead(key).filter(|_| *why == "finding");
            if let Some(names) = names.filter(|n| self.p.trace.run.may_try(key, n.keys())) {
                trials.insert(*key, names.keys().copied().collect());
                for (name, readers) in names {
                    units.entry(*name).or_insert(REASON);
                    rows.named.entry(*name).or_default().extend(readers);
                }
                continue;
            }
            units.insert(*key, *why);
            let signals = blame.declarations.get(key);
            let readers = signals.into_iter().flat_map(|signals| &signals.readers);
            rows.named.entry(*key).or_default().extend(readers);
        }
        (units, trials)
    }
}

impl Projection {
    /// The units of the trials that this judgment ends. Each of them has a row
    /// that the judgment before did not have: in a name that it holds, or in a
    /// mover that found one there. A row that no trial explains ends all of them,
    /// unless another hold is as new and can be the cause.
    pub(super) fn trials_back(&mut self, movers: &BTreeSet<Digest>) -> BTreeSet<Digest> {
        let (open, alone) = self.trace.run.judge_trials();
        if open.is_empty() {
            return BTreeSet::new();
        }
        let theirs = open.iter().flat_map(|trial| trial.names.iter().chain(&trial.users));
        let scope: BTreeSet<_> = movers.iter().chain(theirs).copied().collect();
        let (mut back, mut loose) = (BTreeSet::new(), false);
        for row in self.trace.run.new_rows() {
            let around = match &row.place {
                Some(Place::At(path, lo)) => self.survey.enclosing(path, *lo, &scope),
                Some(Place::Key(key)) => BTreeSet::from([*key]),
                None => BTreeSet::new(),
            };
            // One in the unit of a trial is the unit's own.
            if open.iter().any(|trial| around.contains(&trial.unit)) {
                continue;
            }
            let met = open.iter().filter(|trial| {
                !(trial.names.is_disjoint(&around) && trial.users.is_disjoint(&around))
            });
            let met: Vec<_> = met.map(|trial| trial.unit).collect();
            loose |= met.is_empty();
            back.extend(met);
        }
        if loose && alone {
            back.extend(open.iter().map(|trial| trial.unit));
        }
        for trial in open.iter().filter(|trial| back.contains(&trial.unit)) {
            self.trace.run.spoil(&trial.names);
        }
        back
    }

    /// The holds of one step: one for each unit that has names in `units` in its
    /// place, and one for the rest of `units`.
    pub(super) fn step_holds(
        &self,
        plan: u64,
        units: &BTreeMap<Digest, &'static str>,
        trials: &BTreeMap<Digest, BTreeSet<Digest>>,
        movers: &BTreeSet<Digest>,
        follows: &Follows,
        table: &Physical,
    ) -> Vec<StayHold> {
        let named = |key: &Digest| units.get(key) == Some(&REASON);
        let trials = trials.iter().map(|(&unit, names)| {
            (Some(unit), names.iter().copied().filter(named).collect::<BTreeSet<_>>())
        });
        let rest = units.keys().copied().filter(|key| !named(key)).collect();
        let steps: Vec<_> =
            trials.chain([(None, rest)]).filter(|(_, keys)| !keys.is_empty()).collect();
        let mut users = self.users(&steps, movers, table);
        // What stays with a step stays for the hold that it is tied to. If it is
        // tied to none, then each of them has it.
        let ties = |keys| if steps.len() > 1 { table.nearest_ties(keys) } else { BTreeMap::new() };
        let ties: Vec<_> = steps.iter().map(|(_, keys)| ties(keys)).collect();
        let holds = steps.iter().zip(&ties).map(|((unit, keys), near)| {
            let own = follows.iter().filter(|(key, _)| {
                near.contains_key(key) || ties.iter().all(|near| !near.contains_key(key))
            });
            let own = own.map(|(key, row)| (*key, row.clone())).collect();
            let keys = keys.iter().map(|key| (key, units[key].to_owned()));
            let hold = StayHold::new(plan, keys, &own, table);
            match unit {
                Some(unit) => hold.trial(*unit, users.remove(unit).unwrap_or_default()),
                None => hold,
            }
        });
        holds.collect()
    }

    /// The movers around the places where the source found one of the names of
    /// each trial, by its unit.
    fn users(
        &self,
        steps: &[(Option<Digest>, BTreeSet<Digest>)],
        movers: &BTreeSet<Digest>,
        table: &Physical,
    ) -> BTreeMap<Digest, BTreeSet<Digest>> {
        let trials = steps.iter().filter_map(|(unit, names)| Some(((*unit)?, names)));
        let trials: Vec<_> = trials.collect();
        let mut users = BTreeMap::<_, BTreeSet<_>>::new();
        if trials.is_empty() {
            return users;
        }
        for at in self.ladders.sites.keys() {
            let found = transition::participants(&self.ladders, table, at);
            for (unit, _) in trials.iter().filter(|(_, names)| !names.is_disjoint(&found)) {
                let (path, lo, ..) = coordinates(at);
                users.entry(*unit).or_default().extend(self.survey.enclosing(path, lo, movers));
            }
        }
        users
    }
}
