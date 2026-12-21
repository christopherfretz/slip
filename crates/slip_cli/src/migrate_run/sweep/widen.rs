//! WP-521. Recovery can hide later lookups in the same expression.
//! Predict only imports. No new failures or votes enter the judgment.
use super::*;

#[derive(Default)]
pub(super) struct Widening {
    // A regenerated import keeps its original reader evidence across a
    // pin replan. The imported ledger alone supplies no reader identity.
    origins: BTreeMap<Site, u64>,
    counts: BTreeMap<u64, Counts>,
}

#[derive(Default)]
struct Counts {
    diagnosed: u64,
    widened: u64,
    no_anchor: u64,
}

impl Widening {
    pub(super) fn report(&self, mut passes: Vec<Value>) -> Value {
        for pass in &mut passes {
            let Some(round) = pass.get("verify_round").and_then(Value::as_u64) else { continue };
            let Value::Object(fields) = pass else { continue };
            let zero = Counts::default();
            let tally = self.counts.get(&round).unwrap_or(&zero);
            fields.extend([
                ("aliases_diagnosed".into(), json_u64(tally.diagnosed)),
                ("aliases_widened".into(), json_u64(tally.widened)),
                ("aliases_no_anchor".into(), json_u64(tally.no_anchor)),
            ]);
        }
        Value::Array(passes)
    }
}

impl Projection {
    pub(super) fn widen_aliases(
        &mut self,
        cx: Context<'_>,
        movers: &BTreeSet<Digest>,
        round: u64,
        failures: &BTreeMap<Site, &'static str>,
        diagnosed: BTreeSet<&Site>,
    ) {
        let replay_only = self.trace.replay_only();
        let audit = &mut self.trace.ledger.audit;
        let widening = &mut self.trace.widening;
        // Rebuilding the map can regenerate the same request before
        // its next judgment. Keep the original checkpoint counts intact.
        let replaying = diagnosed.iter().all(|at| failures.get(*at) == Some(&"old_spelling_alias"));
        let mut regenerated = Counts::default();
        let tally =
            if replaying { &mut regenerated } else { widening.counts.entry(round).or_default() };
        let mut sources = BTreeMap::<&[u8], BTreeMap<Digest, (&Site, u64)>>::new();
        // One deterministic trigger per file and reader. Do not scan the
        // file once per diagnostic or revisit an extra as a new trigger.
        for at in diagnosed {
            let Site::Range(r) = at else { continue };
            let evidence = if failures.get(at) == Some(&"old_spelling_alias") {
                let Some(&previous) = widening.origins.get(at) else { continue };
                previous
            } else {
                tally.diagnosed += 1;
                let evidence = audit.replay.unwrap_or(round);
                widening.origins.insert(at.clone(), evidence);
                evidence
            };
            let Some(readers) = audit.rejecting_readers(at, evidence) else { continue };
            let Some(known) = cx.table.old_readers.get(&r.path).and_then(|f| f.get(&(r.lo, r.hi)))
            else {
                continue;
            };
            for &reader in known.intersection(readers) {
                sources.entry(&r.path).or_default().entry(reader).or_insert((at, evidence));
            }
        }
        if sources.is_empty() {
            return;
        }
        let ids = ledger::Identities::new(&self.ladders, cx.table, movers);
        for (path, triggers) in sources {
            for (&(lo, hi), readers) in &cx.table.old_readers[path] {
                let at = site(path, lo, hi);
                if failures.contains_key(&at) || !self.ladders.sites.contains_key(&at) {
                    continue;
                }
                let requests: BTreeMap<_, _> =
                    readers.iter().filter_map(|id| Some((*id, *triggers.get(id)?))).collect();
                let Some(&(_, evidence)) = requests.values().next() else { continue };
                let base = ids.choice(&self.ladders, &at, &Rung::Base);
                let retry = audit.reopen(&at, &mut self.trials);
                if !retry && self.trace.cursor.alias_spent(&base) {
                    continue;
                }
                let choice = match self.trials.predict_alias(
                    cx,
                    &mut self.ladders,
                    &at,
                    (movers, &self.pins),
                    round,
                    |slot, text| {
                        !replay_only
                            || matches!(&at, Site::Range(r) if audit.accepted_alias(r, slot, text))
                    },
                ) {
                    Ok(choice) => choice,
                    Err("no_free_anchor") => {
                        tally.no_anchor += 1;
                        continue;
                    }
                    Err(_) => continue,
                };
                Self::remember_base(&mut self.trace.cursor, &at, &base);
                tally.widened += 1;
                let record = self.trials.records.last_mut().unwrap();
                let Value::Object(fields) = record else { unreachable!() };
                fields.push(("widened_from".into(), widened_from(&requests)));
                if replay_only {
                    continue;
                }
                let replay = audit.replay.replace(evidence);
                let id = audit.propose_write(
                    round,
                    &Source::Site(at),
                    choice.kind,
                    &choice.direct,
                    &choice.keys,
                    record,
                    cx.table,
                    &self.ladders,
                    choice.introduction.as_ref(),
                    Some(requests.into_keys().collect()),
                    BTreeSet::new(),
                );
                audit.replay = replay;
                if !audit.adoptable(id)
                    && let Some(slot) = choice.introduction
                {
                    self.ladders.undo(&slot);
                    self.trials.park(&BTreeSet::from([slot]), &mut self.pins);
                    tally.widened -= 1;
                }
            }
        }
    }
}

fn widened_from(requests: &BTreeMap<Digest, (&Site, u64)>) -> Value {
    Value::Array(
        requests
            .iter()
            .map(|(reader, (source, prior))| {
                json_obj(vec![
                    ("reader", Value::Str(reader.to_string())),
                    ("origin", blame::location(source)),
                    ("verify_round", json_u64(*prior)),
                ])
            })
            .collect(),
    )
}
