//! WP-463. One map, any number of applications of those same proposals.
//! No ordinary refusal, retry or publication pin feeds back into planning.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write;
use std::sync::Arc;

use slip_apply::Blobs as _;
use slip_exec::store::{Object, Store};
use slip_model::declared::Declared;
use slip_model::edits::Reason;
use slip_model::editset::SetState;
use slip_model::json::Value;
use slip_model::overlay::Overlay;
use slip_model::transform::Transform;
use slip_model::{Digest, Plan, Shard, Status};
use slip_reduce::ladder::{Base, Ladders, Proposals, Range, Site};
use slip_refactor::relocate::harness::STRINGIZED_SPLIT_NOTE;
use slip_refactor::relocate::requalify::SiteProposal;
use slip_verify::run::migration::{MigrationReport, MigrationTier, SiteAnswer};

use super::judge::{Basis, Counts, Driver, Pass, Winner};
use super::judge_sites::{self, Offers};
use super::{
    commands, head_obligations, json_obj, json_u64, kept_spellings, map_to_json, publication,
};
use crate::commands::{Failure, Result};
use crate::image::Image;
use crate::transform::reduce::{JudgeClaims, Reduced, reduce_round_with_claims};
use crate::transform::store::{DiskFiles, StoreBlobs};

#[derive(Default)]
pub(super) struct Sweep {
    proposals: Proposals,
    stringized: BTreeSet<Site>,
}

fn site(path: &[u8], lo: u64, hi: u64) -> Site {
    Site::Range(Range { path: path.to_vec(), lo, hi })
}

impl Sweep {
    pub fn observe(&mut self, shard: &Shard, sites: &[SiteProposal]) -> Result<()> {
        self.proposals.add_shard(shard, 0).map_err(Failure::Input)?;
        if let Some(edits) = &shard.edits {
            for c in &edits.claims {
                if c.notes.iter().any(|n| n.starts_with(b"stringized ")) {
                    self.stringized.insert(site(&edits.files[c.file as usize].path, c.lo, c.hi));
                }
            }
            for row in &edits.reports {
                if row.message == STRINGIZED_SPLIT_NOTE
                    && let Some(p) = row.place
                {
                    self.stringized.insert(site(&edits.files[p.file as usize].path, p.lo, p.hi));
                }
            }
        }
        // Unedited names are compared by the same whole-reader judge.
        // Keep comparison coordinates even when the planner emitted no
        // spelling at all. Never interpret a proposal string as C++.
        for s in sites {
            self.proposals.observe(site(&s.path, s.lo.into(), s.hi.into()), &[], Reason::None);
        }
        Ok(())
    }

    pub fn finish(mut self, offers: &Offers) -> Projection {
        offers.propose(&mut self.proposals);
        let ladders = self.proposals.reduce(|at, reasons| Base {
            rank: u32::MAX,
            start: self.stringized.contains(at)
                || reasons.iter().any(|r| {
                    matches!(
                        r,
                        Reason::SpellRejected | Reason::StayNotHonoured | Reason::ShadowDeclined
                    )
                }),
        });
        Projection { ladders, stringized: self.stringized, ..Projection::default() }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn project(
    store: &Store,
    plan_id: Digest,
    plan: &Plan,
    round: u64,
    selection: &[usize],
    request: (Digest, &Transform),
    threads: usize,
    ladders: &Ladders,
) -> Result<Reduced> {
    reduce_round_with_claims(
        store,
        plan_id,
        plan,
        round,
        selection,
        request,
        threads,
        None,
        Some(&JudgeClaims {
            alternatives: &BTreeMap::new(),
            preview: false,
            ladders: Some(ladders),
        }),
        None,
    )
    .map_err(crate::transform::failure)
}

pub(super) struct ResultOfPass {
    pub winner: Option<Winner>,
    pub stop: String,
    pub pins: BTreeSet<Digest>,
    pub counts: Counts,
    pub report: Value,
    pub explain: String,
    pub gate: Option<publication::Verdict>,
}

#[derive(Default)]
pub(super) struct Projection {
    pub ladders: Ladders,
    stringized: BTreeSet<Site>,
    checked_slots: BTreeMap<Site, SiteAnswer>,
    history: BTreeMap<Site, Vec<(u64, usize, &'static str)>>,
    pins: BTreeSet<Digest>,
    steps: u64,
    explain: String,
}

impl Projection {
    // Collect first, then change all cursors together. An independent
    // step-back does not touch the stay set. Only a refutation (never
    // missing coverage) can trigger a hard repair.
    fn step(
        &mut self,
        failures: &BTreeMap<Site, &'static str>,
        round: u64,
        limit: bool,
        movers: &BTreeSet<Digest>,
    ) -> bool {
        let mut changed = false;
        let mut repairs = BTreeSet::new();
        for (at, &why) in failures {
            let l = &self.ladders.sites[at];
            let number = l.number();
            self.history.entry(at.clone()).or_default().push((round, number, why));
            if l.unit.is_some() || number == 0 {
                repairs.insert(at.clone());
            } else if limit {
                self.ladders.undo(at);
                changed = true;
            } else {
                changed |= self.ladders.advance(at);
            }
        }
        for at in repairs {
            let l = &self.ladders.sites[&at];
            let members = l
                .unit
                .map_or_else(|| std::slice::from_ref(&at), |id| self.ladders.units[&id].as_slice());
            for member in members {
                let ladder = &self.ladders.sites[member];
                changed |= ladder.number() != 0;
                for key in ladder.subjects.intersection(movers) {
                    if self.pins.insert(*key) {
                        let _ = writeln!(
                            self.explain,
                            "adopted\t{key}\tjudge\t{round}\t{}\t{at:?}",
                            failures[&at]
                        );
                        changed = true;
                    }
                }
            }
            self.ladders.undo(&at);
        }
        if !self.pins.is_empty() {
            let affected: Vec<_> = self
                .ladders
                .sites
                .iter()
                .filter(|(_, l)| l.number() != 0 && !l.subjects.is_disjoint(&self.pins))
                .map(|(s, _)| s.clone())
                .collect();
            for s in affected {
                self.ladders.undo(&s);
            }
        }
        self.steps += u64::from(changed);
        changed
    }

    fn report(&self) -> Value {
        let mut counts = BTreeMap::new();
        let rows = self
            .ladders
            .sites
            .iter()
            .map(|(at, l)| {
                let (path, lo, hi, slot) = match at {
                    Site::Range(r) => (&r.path, r.lo, r.hi, Value::Null),
                    Site::Insert(i) => {
                        (&i.path, i.at, i.at, Value::Str(format!("{:?}/{}", i.side, i.rank)))
                    }
                };
                let answer = self.checked_slots.get(at).map_or("reader", |a| match a {
                    SiteAnswer::Confirmed => "confirmed",
                    SiteAnswer::Blinded => "blinded",
                    SiteAnswer::Refuted => "refuted",
                    SiteAnswer::Unobserved => "unobserved",
                });
                let mut classes: Vec<_> = l.reasons.iter().copied().map(Reason::name).collect();
                if self.stringized.contains(at) {
                    classes.push("stringized");
                }
                if self.ladders.dropped.contains_key(at) {
                    classes.push("crossing");
                }
                if classes.is_empty() {
                    classes.push(if l.rungs().len() == 1 { "unedited" } else { "proposed" });
                }
                for c in &classes {
                    *counts.entry((*c).to_owned()).or_default() += 1;
                }
                let records = self
                    .history
                    .get(at)
                    .into_iter()
                    .flatten()
                    .map(|(round, rung, why)| {
                        json_obj(vec![
                            ("verify_round", json_u64(*round)),
                            ("rung", json_u64(*rung as u64)),
                            ("reason", Value::Str((*why).into())),
                        ])
                    })
                    .collect();
                json_obj(vec![
                    ("path", Value::Str(String::from_utf8_lossy(path).into_owned())),
                    ("lo", json_u64(lo)),
                    ("hi", json_u64(hi)),
                    ("slot", slot),
                    (
                        "classes",
                        Value::Array(classes.into_iter().map(|c| Value::Str(c.into())).collect()),
                    ),
                    ("rung", json_u64(l.number() as u64)),
                    ("comparison", Value::Str(answer.to_owned())),
                    ("refutations", Value::Array(records)),
                ])
            })
            .collect();
        json_obj(vec![
            ("step_back_rounds", json_u64(self.steps)),
            ("counts", map_to_json(&counts)),
            ("sites", Value::Array(rows)),
        ])
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn run(
        mut self,
        basis: &Basis<'_>,
        first_id: Digest,
        offers: &Offers,
        movers: &[Digest],
        declare: impl Fn(&BTreeSet<Digest>) -> Result<Declared>,
        driver: &mut Driver,
        err: &mut dyn Write,
    ) -> Result<ResultOfPass> {
        let movers = movers.iter().copied().collect();
        let mut counts = Counts { joined: self.ladders.sites.len() as u64, ..Counts::default() };
        let mut winner = None;
        let mut gate = None;
        let mut stop = "verify_rejected";
        let complete = basis.selected.len() == basis.plan.observers.len()
            && basis
                .tracks
                .iter()
                .all(|t| t.round0_status == Status::Ok && t.final_map_failure().is_none())
            && basis.pre_image_gaps(driver, err)?.is_empty();
        let budget = basis.args.judge_rounds;
        // The terminal reset gets a confirmation, never another choice.
        for pass in 0..=budget {
            if !complete {
                break;
            }
            let (id, set) = if pass == 0 {
                (first_id, basis.ordinary.clone())
            } else {
                let (id, set, _) = project(
                    basis.store,
                    basis.plan_id,
                    basis.plan,
                    basis.round,
                    basis.selection,
                    basis.request,
                    basis.args.run.jobs.unwrap_or(1).max(1),
                    &self.ladders,
                )?;
                (id, set)
            };
            if set.state != SetState::Accepted
                || !set.refusals.is_empty()
                || !set.insertions.refusals.is_empty()
            {
                stop = "pass_abandoned";
                break;
            }
            let actions = offers.sweep_actions(&self.ladders);
            let choices = offers.sweep_choices(&actions);
            let mut kept = kept_spellings(&set, basis.retained.clone())?;
            kept.retain(|(place, _)| set.kept.binary_search(place).is_ok());
            let mut all_kept = kept.clone();
            judge_sites::kept_spellings(&set, &choices, &mut all_kept);
            let heads = head_obligations(&set, basis.heads)?;
            let blobs = StoreBlobs(basis.store);
            let (mut overlay, lines) = slip_apply::build_counted(
                &set,
                id,
                &DiskFiles,
                &all_kept,
                &heads,
                &mut |_, bytes| blobs.put(bytes).map(|_| ()),
            )
            .map_err(|e| Failure::Input(format!("site ladder apply: {e:?}")))?;
            let sites = judge_sites::bind(&set, &mut overlay, &choices, &kept);
            overlay.validate().map_err(Failure::Input)?;
            let problem = |e| commands::store_failure(basis.store.root(), &e);
            let overlay_id = basis
                .store
                .publish_object(Object::Overlay, &overlay.to_bytes())
                .map_err(problem)?;
            let overlay = Arc::new(overlay);
            let image = Image::overlay(overlay_id, Arc::clone(&overlay));
            let declared = declare(&self.pins)?;
            let declared_id =
                basis.store.publish_declared(&declared.to_bytes()).map_err(problem)?;
            let round = driver.take_round()?;
            let (report, checked, cpu) = basis.compare(
                round,
                (overlay_id, &image),
                (&declared, declared_id),
                &sites,
                err,
            )?;
            let verdict = publication::verdict_of(&report, &checked, round, BTreeSet::new());
            let mut failures = BTreeMap::new();
            self.checked_slots.clear();
            for (at, answer) in choices.keys().zip(&checked.sites) {
                self.checked_slots.insert(at.physical(), *answer);
                if *answer == SiteAnswer::Refuted {
                    failures.insert(at.physical(), "binding");
                }
            }
            self.attribute(&verdict, &overlay, &mut failures);
            let clean = !checked.run_wide_failure
                && verdict.rejected.is_empty()
                && checked.observers.len() == basis.plan.observers.len()
                && checked.observers.iter().all(|o| o.tier != MigrationTier::Unverified);
            gate = Some(verdict);
            record(&mut counts, &checked, round, cpu, overlay_id, &failures);
            if clean {
                basis.publish(&set, id)?;
                winner = Some(Winner {
                    set_id: id,
                    set,
                    final_image: Some((overlay_id, overlay, lines)),
                    sites: choices.into_keys().collect(),
                    rejected: None,
                });
                stop = "refusal_free";
                break;
            }
            if pass == budget || !self.step(&failures, round, pass + 1 == budget, &movers) {
                break;
            }
        }
        let report = self.report();
        Ok(ResultOfPass {
            winner,
            stop: stop.into(),
            counts,
            report,
            pins: self.pins,
            explain: self.explain,
            gate,
        })
    }

    /// Use the judge's direct finding keys and post-image coordinates.
    /// Neither file membership alone nor an unparsed observer pins a key.
    fn attribute(
        &self,
        verdict: &publication::Verdict,
        overlay: &Overlay,
        failures: &mut BTreeMap<Site, &'static str>,
    ) {
        for row in verdict.rejected.values() {
            for &(index, off) in &row.points {
                let Some(file) = overlay.files.get(index) else { continue };
                for span in &file.spans {
                    if span.post_lo <= off && off < span.post_hi {
                        let at = site(&file.path, span.pre_lo, span.pre_hi);
                        if self.ladders.sites.contains_key(&at) {
                            failures.insert(at, "diagnostic");
                        }
                    }
                }
            }
            for (at, l) in &self.ladders.sites {
                if !l.subjects.is_disjoint(&row.units) {
                    failures.entry(at.clone()).or_insert("finding");
                }
            }
        }
    }
}

fn record(
    counts: &mut Counts,
    checked: &MigrationReport,
    round: u64,
    cpu: u64,
    id: Digest,
    failures: &BTreeMap<Site, &'static str>,
) {
    let n = |a| checked.sites.iter().filter(|s| **s == a).count() as u64;
    let mut classes = BTreeMap::new();
    for &why in failures.values() {
        *classes.entry(why.to_owned()).or_default() += 1;
    }
    let pass = Pass {
        verify_round: round,
        verify_cpu_ns: cpu,
        overlay: id,
        preview: false,
        classes,
        plan: 0,
        post: n(SiteAnswer::Confirmed),
        refuted: failures.len() as u64,
        unobserved: n(SiteAnswer::Unobserved),
        blinded: n(SiteAnswer::Blinded),
        unattributed: checked.unattributed.clone(),
    };
    counts.post = pass.post;
    counts.refuted += pass.refuted;
    counts.blinded += pass.blinded;
    counts.unobserved += pass.unobserved;
    counts.unattributed.clone_from(&pass.unattributed);
    counts.passes.push(pass);
}
