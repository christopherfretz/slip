//! Carry only comparisons of the same proposal in the same context.
//! The harness file contains identities, never edits or authorization.
//! The reducer and the judge still run on every projected image.
use super::ledger::{Choice, Identities, Quality, WriteId};
use super::*;
use slip_model::hash::tagged_digest;
use slip_model::wire::Encoder;
use std::path::Path;

#[derive(Default)]
pub(super) struct Memory {
    imported: BTreeMap<Digest, Quality>,
    // Use the *judged* context, before a tentative wrap changes which
    // subjects move. Never transfer insertion ranks or source offsets.
    pub(super) bases: BTreeMap<Site, Digest>,
    writes: BTreeMap<Digest, &'static str>,
    // A split nomination has a generated successor, absent from the
    // planner's static rungs. Keep the evidence, never the old insertion.
    pairs: BTreeMap<Choice, (u64, blame::directives::Split)>,
    spent: BTreeMap<Digest, BTreeSet<&'static str>>,
    retried: BTreeSet<Choice>,
    // A pin in the same batch can replan before this retry is judged.
    // Keep its exact identity eligible across that map boundary.
    pub(super) pending_retries: BTreeSet<Choice>,
    retried_units: BTreeSet<Digest>,
    pub(super) provisional: BTreeSet<Site>,
    pub(super) skipped: BTreeSet<Site>,
}

impl Memory {
    // Reconstructing a plan discards local insertion ranks and trial
    // cursors. Preserve only the kind consumed for the same base choice.
    pub(super) fn spend(&mut self, at: &Site, kind: &'static str) {
        if let Some(&base) = self.bases.get(at) {
            self.spent.entry(base).or_default().insert(kind);
        }
    }

    pub(super) fn alias_spent(&self, base: &Choice) -> bool {
        self.spent
            .get(&base.fingerprint())
            .is_some_and(|kinds| kinds.contains("old_spelling_alias"))
    }

    pub(super) fn apply_spent(&self, at: &Site, trials: &mut Trials) {
        if let Some(spent) = self.bases.get(at).and_then(|id| self.spent.get(id)) {
            for &kind in spent {
                trials.skip(at, kind);
            }
        }
    }
}

impl Choice {
    pub(super) fn fingerprint(&self) -> Digest {
        let mut e = Encoder::new();
        self.site.encode(&mut e);
        match self.write {
            WriteId::Base => {
                e.u8(0);
            }
            WriteId::Write(d) => {
                e.u8(1).digest(&d);
            }
        }
        e.digest(&self.ctx.0);
        if let Some(unit) = self.unit {
            e.digest(&unit);
        }
        tagged_digest("slip.ladder.refutation.v1", e.as_bytes())
    }
}

const VERSION: &str = "slip-ladder-ledger-v1";

impl Trace {
    pub(super) fn isolated_write(&self, at: &Site) -> Option<&'static str> {
        if !self.replay_only() {
            return None;
        }
        self.cursor.writes.get(self.cursor.bases.get(at)?).copied()
    }

    fn was_chosen(&self, choice: &Choice) -> bool {
        self.ledger
            .previous
            .as_ref()
            .is_some_and(|b| b.chosen.get(&choice.site) == Some(&choice.write))
    }

    pub(super) fn quality(&self, choice: &Choice) -> Option<Quality> {
        self.ledger.refuted.get(choice).map(|r| r.quality).or_else(|| {
            if self.cursor.imported.is_empty() {
                None
            } else {
                self.cursor.imported.get(&choice.fingerprint()).copied()
            }
        })
    }

    fn import(&mut self, input: &Path) -> Result<()> {
        let contents = std::fs::read_to_string(input)
            .map_err(|e| Failure::Input(format!("ladder ledger {}: {e}", input.display())))?;
        let mut rows = contents.lines();
        let invalid = || Failure::Input(format!("invalid ladder ledger {}", input.display()));
        if rows.next() != Some(VERSION) {
            return Err(invalid());
        }
        for line in rows {
            let (key, q) = line.split_once(' ').ok_or_else(invalid)?;
            let id = Digest::from_hex(key).ok_or_else(invalid)?;
            let (q, write) = q.split_once(' ').unwrap_or((q, ""));
            match write {
                "" => {}
                "wrap" => {
                    self.cursor.writes.insert(id, "wrap");
                }
                "old_spelling_alias" => {
                    self.cursor.writes.insert(id, "old_spelling_alias");
                }
                "forwarder" => {
                    self.cursor.writes.insert(id, "forwarder");
                }
                _ => return Err(invalid()),
            }
            let quality = match q {
                "vote" => Quality::Vote,
                "root" => Quality::Root,
                "follow" => Quality::Follow,
                _ => return Err(invalid()),
            };
            if self.cursor.imported.insert(id, quality).is_some() {
                return Err(invalid());
            }
        }
        Ok(())
    }

    fn export(&self, dir: &Path, map: u64) -> Result<()> {
        let mut rows = self.cursor.imported.clone();
        rows.extend(self.ledger.refuted.iter().map(|(c, r)| (c.fingerprint(), r.quality)));
        let mut text = format!("{VERSION}\n");
        for (key, quality) in rows {
            write!(text, "{key} {}", quality.name()).unwrap();
            if let Some(kind) = self.cursor.writes.get(&key) {
                write!(text, " {kind}").unwrap();
            }
            text.push('\n');
        }
        super::super::write_file_atomic(
            &dir.join(format!("ladder-ledger-{map}.txt")),
            text.as_bytes(),
        )
    }
}

impl Projection {
    // A pin decision replaces the map, not the other votes in its
    // judgment. Advance spelling choices and request write repairs now.
    // A new pin (including co-location) needs evidence on the rebuilt map.
    pub(super) fn step_before_replan(
        &mut self,
        blame: &mut blame::Round,
        round: u64,
        cx: Context<'_>,
        live: &BTreeSet<Digest>,
    ) {
        self.trials.rejected_trials(&mut self.ladders, &mut blame.failures, &mut self.pins);
        self.trace.cursor.provisional = blame.failures.keys().cloned().collect();
        self.step(&blame.failures, round, false, live, Some(cx));
        self.trace.cursor.provisional.clear();
    }

    pub(super) fn remember_pairs(&mut self, cx: Context<'_>, live: &BTreeSet<Digest>, round: u64) {
        if self.splits.is_empty() {
            return;
        }
        let ids = Identities::new(&self.ladders, cx.table, live).with_context(&self.trace.context);
        for (at, pairs) in &self.splits {
            let l = &self.ladders.sites[at];
            if l.unit.is_none()
                && l.number() != 0
                && pairs.len() == 1
                && !matches!(at, Site::Range(r) if self.ladders.nominations.contains_key(r))
            {
                let choice = ids.choice(&self.ladders, at, l.chosen());
                if self.trace.quality(&choice).is_some() {
                    self.trace.cursor.pairs.insert(choice, (round, pairs.first().unwrap().clone()));
                }
            }
        }
    }

    fn replay_pairs(&mut self, cx: Context<'_>, live: &BTreeSet<Digest>) {
        if self.trace.cursor.pairs.is_empty() {
            return;
        }
        let ids = Identities::new(&self.ladders, cx.table, live).with_context(&self.trace.context);
        for at in &self.trace.cursor.skipped {
            let l = &self.ladders.sites[at];
            if l.unit.is_some() || l.number() != 0 {
                continue;
            }
            let Some((round, pair)) = l
                .rungs()
                .iter()
                .find_map(|(_, r)| self.trace.cursor.pairs.get(&ids.choice(&self.ladders, at, r)))
            else {
                continue;
            };
            if self.trace.ledger.audit.retained_pair(at, &self.ladders) {
                continue;
            }
            if let Some(slot) = pair.try_pair(at, &mut self.ladders, cx.rule) {
                // A fresh pin can rebuild this map before the queued
                // pair's turn. Do not create a second trial for it.
                if self.awaiting_step(&slot) {
                    self.ladders.undo(&slot);
                    continue;
                }
                let write = ids.choice(&self.ladders, &slot, self.ladders.sites[&slot].chosen());
                if self.trace.replay_only() {
                    // Replay an existing insertion only. A new pair
                    // would make this a joint trial.
                    if self.trace.was_chosen(&write) {
                        self.trace.ledger.audit.carry_pair(at, &slot, &self.ladders);
                        self.paired.insert(slot);
                    } else {
                        self.ladders.undo(&slot);
                    }
                    continue;
                }
                if self.trace.quality(&write).is_some() {
                    self.ladders.undo(&slot);
                    continue;
                }
                if !self.trace.ledger.audit.nomination(
                    *round,
                    at,
                    &slot,
                    "directive_pair",
                    cx.table,
                    &self.ladders,
                ) {
                    self.ladders.undo(&slot);
                    continue;
                }
                self.paired.insert(slot);
            }
        }
    }

    pub(super) fn remember_writes(&mut self) {
        let memory = &mut self.trace.cursor;
        memory.writes = self
            .trials
            .active_writes()
            .filter_map(|(at, kind)| Some((*memory.bases.get(at)?, kind)))
            .collect();
        memory.bases.clear();
    }

    pub(super) fn remember_base(memory: &mut Memory, at: &Site, choice: &Choice) {
        if choice.write == WriteId::Base {
            memory.bases.insert(at.clone(), choice.fingerprint());
        }
    }

    // A carried repair is a request to try the same kind of write on
    // this map. It cannot authorize a pin or supply bytes to publication.
    pub fn replay_writes(&mut self, cx: Context<'_>, live: &BTreeSet<Digest>) {
        if self.trace.terminal.is_some() {
            return;
        }
        self.replay_pairs(cx, live);
        if self.trace.cursor.writes.is_empty() {
            return;
        }
        let ids = Identities::new(&self.ladders, cx.table, live).with_context(&self.trace.context);
        // A tag token enters the first map only at a diagnostic. Find
        // that exact base observation in the new survey before asking
        // for another cut. Unobserved tags never become ladder sites.
        let mut tags = Proposals::default();
        for (path, rows) in &cx.table.tags {
            for (&(lo, hi), keys) in rows {
                if keys.len() == 1 {
                    let at = site(path, lo, hi);
                    if !self.ladders.sites.contains_key(&at) {
                        tags.observe(at, &[*keys.first().unwrap()], Reason::None);
                    }
                }
            }
        }
        let mut tags = tags.reduce(|_, _| Base { rank: u32::MAX, start: true });
        let retained: Vec<_> = tags
            .sites
            .keys()
            .filter(|at| {
                let key = ids.choice(&tags, at, &Rung::Base).fingerprint();
                self.trace.cursor.writes.contains_key(&key)
            })
            .cloned()
            .collect();
        for at in retained {
            let tag = tags.sites.remove(&at).unwrap();
            self.ladders.sites.insert(at, tag);
        }
        let mut failures = BTreeMap::new();
        for (at, l) in &self.ladders.sites {
            if l.number() != 0 || l.unit.is_some() || self.ladders.dropped.contains_key(at) {
                continue;
            }
            let choice = ids.choice(&self.ladders, at, l.chosen());
            let key = choice.fingerprint();
            let Some(&kind) = self.trace.cursor.writes.get(&key) else { continue };
            if self.trace.quality(&choice).is_none() {
                continue;
            }
            if matches!(kind, "forwarder" | "old_spelling_alias") {
                self.trials.advance_past(at, "wrap");
            }
            self.trace.cursor.bases.insert(at.clone(), key);
            failures.insert(at.clone(), if kind == "old_spelling_alias" { kind } else { "repair" });
        }
        if !failures.is_empty() {
            self.trace.cursor.provisional = failures.keys().cloned().collect();
            let round = self.trace.ledger.previous.as_ref().map_or(0, |b| b.verify_round);
            let previous = std::mem::take(&mut self.history);
            self.step(&failures, round, false, live, Some(cx));
            self.history = previous;
            self.trace.cursor.provisional.clear();
            self.impacts.clear();
        }
    }

    pub fn read_ledger(
        &mut self,
        table: &Physical,
        live: &BTreeSet<Digest>,
        input: Option<&Path>,
        dir: Option<&Path>,
        map: u64,
    ) -> Result<()> {
        if let Some(input) = input {
            self.trace.import(input)?;
        }
        if let Some(dir) = dir {
            self.trace.export(dir, map)?;
        }
        if self.trace.terminal.is_some() {
            self.restore_best();
            return Ok(());
        }
        evidence::Audit::restore_decisions(
            &self.trace.decisions,
            &self.ladders,
            &mut self.trials,
            &mut self.exhausted_units,
        );
        self.trace.cursor.skipped.clear();
        if self.trace.ledger.refuted.is_empty() && self.trace.cursor.imported.is_empty() {
            return Ok(());
        }

        let sites = self.ladders.sites.keys().cloned().collect::<Vec<_>>();
        self.skip_known(table, live, sites.iter());
        Ok(())
    }

    // A new offer may precede a previously rejected write. Only advance
    // the failed sites, never the explicit provisional retry.
    pub(super) fn skip_known<'a>(
        &mut self,
        table: &Physical,
        live: &BTreeSet<Digest>,
        sites: impl Iterator<Item = &'a Site>,
    ) {
        let ids = Identities::new(&self.ladders, table, live).with_context(&self.trace.context);
        let mut skip = Vec::new();
        for at in sites {
            let l = &self.ladders.sites[at];
            if l.number() == 0 || self.ladders.dropped.contains_key(at) {
                continue;
            }
            let count = l
                .rungs()
                .iter()
                .skip_while(|(_, r)| r != l.chosen())
                .take_while(|(_, r)| {
                    if *r == Rung::Base {
                        return false;
                    }
                    let choice = ids.choice(&self.ladders, at, r);
                    // During an isolated trial keep an unchanged site's
                    // last judged spelling, even if it just failed. Its
                    // successor belongs to a fresh turn.
                    if self.trace.decisions.isolated() && self.trace.was_chosen(&choice) {
                        return false;
                    }
                    !self.trace.cursor.pending_retries.contains(&choice)
                        && self.trace.quality(&choice).is_some()
                })
                .count();
            if count > 0 {
                skip.push((at.clone(), count));
            }
        }
        for (at, count) in skip {
            if self.ladders.sites[&at].unit.is_some() {
                self.ladders.undo(&at);
            } else {
                for _ in 0..count {
                    self.ladders.advance(&at);
                }
            }
            self.trace.cursor.skipped.insert(at);
        }
    }

    pub(super) fn skipped_sites(&self) -> Value {
        Value::Array(
            self.trace
                .cursor
                .skipped
                .iter()
                .map(blame::location)
                .chain(self.body_skips.iter().cloned())
                .collect(),
        )
    }
}

impl Projection {
    /// A follow can retire a spelling but cannot justify a pin. Give all
    /// such sites their second comparison together. No retry is created
    /// merely because another site's context changed.
    pub(super) fn prepare_retries(
        &mut self,
        blame: &mut blame::Round,
        table: &Physical,
        live: &BTreeSet<Digest>,
    ) -> bool {
        let ids = Identities::new(&self.ladders, table, live).with_context(&self.trace.context);
        let mut retry = Vec::new();
        let mut blocked = BTreeSet::new();
        for at in blame.failures.keys() {
            let l = &self.ladders.sites[at];
            if l.number() != 0 && l.unit.is_none() {
                continue;
            }
            let current = ids.choice(&self.ladders, at, l.chosen());
            // An atomic group has only two possible selections. Its
            // original write is considered before an all-base projection.
            let mut offers = l
                .rungs()
                .iter()
                .filter(|(_, r)| *r != Rung::Base)
                .map(|(_, r)| (ids.choice(&self.ladders, at, r), r))
                .collect::<Vec<_>>();
            if l.unit.is_some() || offers.is_empty() {
                offers = vec![(current, l.chosen())];
            }
            for (choice, rung) in offers {
                match self.trace.quality(&choice) {
                    Some(Quality::Vote | Quality::Root) => continue,
                    Some(Quality::Follow) => {
                        if self.trace.cursor.retried.insert(choice.clone()) {
                            self.trace.cursor.pending_retries.insert(choice);
                            retry.push((at.clone(), rung.clone()));
                        }
                    }
                    None => {
                        if l.unit.is_none() && l.chosen() != rung {
                            retry.push((at.clone(), rung.clone()));
                        }
                    }
                }
                blocked.insert(at.clone());
                break;
            }
        }
        self.trace.cursor.provisional = blocked;
        for (at, rung) in &retry {
            // A base retry leaves the site available for a write repair
            // (including a cut that covers a second diagnostic).
            if rung != &Rung::Base {
                blame.failures.remove(at);
            }
        }
        let mut extra = false;
        blame.units.retain(|key, _| {
            if blame.declarations.get(key).is_some_and(|s| s.quality() == Quality::Follow) {
                extra |= self.trace.cursor.retried_units.insert(*key);
                return false;
            }
            true
        });
        for (at, rung) in &retry {
            if !self.ladders.retry(at, rung) {
                continue;
            }
            self.trace.ledger.audit.retrying_spelling = true;
            if rung != &Rung::Base
                && matches!(at,Site::Range(r) if self.ladders.nominations.contains_key(r))
                && !self.trace.ledger.audit.nomination(
                    self.last_round,
                    at,
                    at,
                    "directive_retarget",
                    table,
                    &self.ladders,
                )
            {
                self.ladders.undo(at);
            }
        }
        extra || !retry.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::super::ledger::Refutation;
    use super::*;
    use slip_reduce::ladder::{Piece, Proposal};

    fn proposal(count: u8, key: Digest) -> Projection {
        let mut sweep = Sweep::default();
        sweep.proposals.add(Proposal {
            site: site(b"/a", 0, 1),
            rungs: (0..count)
                .map(|i| (u32::from(i), Rung::replace(vec![Piece::Literal(vec![b'a' + i])])))
                .collect(),
            subjects: vec![key],
            unit: vec![],
        });
        sweep.finish(&Offers::default(), &ContestTally::default())
    }

    #[test]
    fn wp517_split_stops_at_an_untried_stringized_spelling() {
        let key = Digest([4; 32]);
        let table = Physical::default();
        let live = BTreeSet::from([key]);
        let at = site(b"/a", 0, 1);
        let mut map = proposal(3, key);
        map.stringized.insert(at.clone());
        let ids = Identities::new(&map.ladders, &table, &live);
        let rungs = map.ladders.sites[&at].rungs();
        let middle = rungs[1].1.clone();
        for i in [0, 2] {
            let vote = ids.choice(&map.ladders, &at, &rungs[i].1);
            map.trace
                .ledger
                .refuted
                .insert(vote, Refutation { verify_round: 1, quality: Quality::Vote });
        }
        map.read_ledger(&table, &live, None, None, 2).unwrap();
        assert_eq!(map.ladders.sites[&at].chosen(), &middle);
        assert!(map.pins.is_empty());
    }

    #[test]
    fn wp510_only_equal_context_retires_the_first_write() {
        let key = Digest([7; 32]);
        let table = Physical::default();
        let at = site(b"/a", 0, 1);
        let live = BTreeSet::from([key]);
        let mut map = proposal(2, key);
        let top = map.ladders.sites[&at].chosen().clone();
        let vote = Identities::new(&map.ladders, &table, &live).choice(&map.ladders, &at, &top);
        map.trace
            .ledger
            .refuted
            .insert(vote, Refutation { verify_round: 1, quality: Quality::Vote });
        map.read_ledger(&table, &live, None, None, 2).unwrap();
        assert_eq!(map.ladders.sites[&at].number(), 2);
        assert_eq!(map.skipped_sites(), Value::Array(vec![blame::location(&at)]));
        let mut stayed = proposal(2, key);
        stayed.resume(map.trace);
        stayed.read_ledger(&table, &BTreeSet::new(), None, None, 3).unwrap();
        assert_eq!(stayed.ladders.sites[&at].chosen(), &top);
        assert_eq!(stayed.skipped_sites(), Value::Array(vec![]));
    }

    #[test]
    fn wp510_new_first_offer_does_not_hide_a_refuted_second_offer() {
        let key = Digest([17; 32]);
        let table = Physical::default();
        let at = site(b"/a", 0, 1);
        let live = BTreeSet::from([key]);
        let mut map = proposal(3, key);
        let second = &map.ladders.sites[&at].rungs()[1].1;
        let vote = Identities::new(&map.ladders, &table, &live).choice(&map.ladders, &at, second);
        map.trace
            .ledger
            .refuted
            .insert(vote, Refutation { verify_round: 1, quality: Quality::Vote });
        map.read_ledger(&table, &live, None, None, 2).unwrap();
        assert_eq!(map.ladders.sites[&at].number(), 1);
        assert!(map.ladders.advance(&at));
        map.skip_known(&table, &live, std::iter::once(&at));
        assert_eq!(map.ladders.sites[&at].number(), 3);
    }

    #[test]
    fn wp510_retry_at_the_same_rung_can_supply_the_first_direct_vote() {
        let key = Digest([18; 32]);
        let at = site(b"/a", 0, 1);
        let map = proposal(1, key);
        let mut progress = Progress::default();
        let mut blame = blame::Round::default();
        let verdict = publication::Verdict::default();
        blame.failures.insert(at.clone(), "diagnostic");
        assert!(progress.observe(&map.ladders, &blame, &verdict));
        assert!(!progress.observe(&map.ladders, &blame, &verdict));
        blame.binding(at, true);
        assert!(progress.observe(&map.ladders, &blame, &verdict));
        assert!(!progress.observe(&map.ladders, &blame, &verdict));
    }

    #[test]
    fn wp510_follow_is_retried_once_and_cannot_earn_a_pin() {
        let key = Digest([8; 32]);
        let live = BTreeSet::from([key]);
        let table = Physical::default();
        let at = site(b"/a", 0, 1);
        let mut p = proposal(1, key);
        let top = p.ladders.sites[&at].chosen().clone();
        let c = Identities::new(&p.ladders, &table, &live).choice(&p.ladders, &at, &top);
        for (round, q, retry, can_pin) in [
            (1, Quality::Follow, true, false),
            (2, Quality::Follow, false, false),
            (3, Quality::Root, false, true),
        ] {
            p.ladders.undo(&at);
            p.trace
                .ledger
                .refuted
                .insert(c.clone(), Refutation { verify_round: round, quality: q });
            let mut blame = blame::Round::default();
            blame.failures.insert(at.clone(), "diagnostic");
            assert_eq!(p.prepare_retries(&mut blame, &table, &live), retry);
            assert_eq!(!p.trace.cursor.provisional.contains(&at), can_pin);
            assert_eq!(p.ladders.sites[&at].chosen() == &top, retry);
        }
    }

    #[test]
    fn wp510_random_tables_consume_each_choice_once_per_context() {
        let mut seed = 0xcab0_05e5u32;
        let mut draw = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed >> 16
        };
        let at = site(b"/a", 0, 1);
        let table = Physical::default();
        let key = Digest([11; 32]);
        for _ in 0..256 {
            let n = 1 + (draw() % 7) as u8;
            let batches = draw() % 6;
            let mut trace = Trace::default();
            let mut compared = BTreeSet::new();
            let mut retried = BTreeSet::new();
            for batch in 0..=batches {
                let live = if batch % 2 == 0 { BTreeSet::from([key]) } else { BTreeSet::new() };
                let mut p = proposal(n, key);
                p.resume(trace);
                p.read_ledger(&table, &live, None, None, u64::from(batch)).unwrap();
                let ids = Identities::new(&p.ladders, &table, &live);
                while p.ladders.sites[&at].number() != 0 {
                    let c = ids.choice(&p.ladders, &at, p.ladders.sites[&at].chosen());
                    if p.trace.cursor.pending_retries.contains(&c) {
                        assert!(compared.contains(&c));
                        assert_eq!(p.trace.quality(&c), Some(Quality::Follow));
                        assert!(retried.insert(c.clone()), "retried a follow twice");
                    } else {
                        assert!(compared.insert(c.clone()), "retried a definitive refutation");
                    }
                    let provisional = draw() % 3 == 0;
                    let mut observation = blame::Round::default();
                    observation.failures.insert(at.clone(), "diagnostic");
                    observation.sites.entry(at.clone()).or_default().first = Some(!provisional);
                    p.observe_judgment(
                        u64::from(batch),
                        &table,
                        &[],
                        &live,
                        &publication_tests::checked(),
                        &publication::Verdict {
                            verify_round: (compared.len() + retried.len()) as u64,
                            checked: true,
                            ..Default::default()
                        },
                        &BTreeSet::new(),
                        &mut observation,
                        key,
                    );
                    assert!(!p.trace.cursor.pending_retries.contains(&c));
                    assert!(p.ladders.advance(&at));
                    p.skip_known(&table, &live, std::iter::once(&at));
                }
                let mut blame = blame::Round::default();
                blame.failures.insert(at.clone(), "diagnostic");
                p.prepare_retries(&mut blame, &table, &live);
                trace = p.trace;
            }
        }
    }
}
