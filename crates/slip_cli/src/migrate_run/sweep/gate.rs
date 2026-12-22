//! What one comparison of a whole image says. The ladder loop and the
//! judged control both read it here, and publish by `Judged::publishes` alone.
use super::*;
use crate::verify_diagnostics::Evidence;
use slip_verify::run::Report;
use slip_verify::run::migration::CandidateSite;

pub(super) struct Compared<'a> {
    pub round: u64,
    pub overlay: &'a Overlay,
    pub report: &'a Report,
    pub checked: &'a MigrationReport,
    pub evidence: &'a Evidence,
    /// The physical site of each candidate, in the same order.
    pub slots: &'a [Site],
    pub sites: &'a [CandidateSite],
}

#[derive(Default)]
pub(super) struct Judged {
    pub verdict: publication::Verdict,
    pub blame: blame::Round,
    pub refuted: withdraw::Refuted,
    pub base_readers: BTreeSet<Digest>,
    /// The readers which found another declaration at a refuted slot.
    pub bindings: BTreeMap<Site, BTreeSet<Digest>>,
    /// Directive pairs that a rejected reader reads.
    pub undo: BTreeSet<Site>,
    /// The comparison was not complete enough to attribute anything.
    pub stop: Option<&'static str>,
    publishes: bool,
}

impl Judged {
    /// This image may be published.
    pub fn publishes(&self) -> bool {
        self.publishes
    }
}

impl Projection {
    pub(super) fn judge(
        &mut self,
        basis: &Basis<'_>,
        context: Context<'_>,
        movers: &BTreeSet<Digest>,
        image: &Compared<'_>,
    ) -> Result<Judged> {
        let &Compared { round, overlay, report, checked, evidence, slots, sites } = image;
        let mut verdict = basis.verdict_of(report, checked, overlay, round, BTreeSet::new());
        let mut blame = blame::Round::default();
        self.checked_slots.clear();
        if !verdict.missing.is_empty() {
            // A lost reader cannot refute an edit or confirm a retired
            // reader's base image. Record this attempt without making
            // any choice from the partial comparison.
            self.last_round = round;
            blame.no_verdict.clone_from(&verdict.missing);
            let stop = Some("incomplete_verification");
            return Ok(Judged { verdict, blame, stop, ..Judged::default() });
        }
        crate::migrate_run::pending::classify_with(
            basis.store,
            |id| self.survey.pending_sites.get(&id).copied().flatten(),
            report,
            overlay,
            &mut verdict,
        )?;
        let mut base_readers = report.migration_base_readers();
        withdraw::retain_original_base_readers(&mut base_readers, basis.tracks, overlay);
        if self.withdrawal.retired.values().any(|readers| !readers.is_subset(&base_readers)) {
            let stop = Some("pass_abandoned");
            return Ok(Judged { verdict, blame, stop, ..Judged::default() });
        }
        self.tag_diagnostics(context.table, &verdict, overlay, &evidence.diagnosed, &mut blame);
        self.directive_diagnostics(context, &verdict, overlay, &evidence.diagnosed);
        let mut refuted = withdraw::Refuted::default();
        let mut bindings = BTreeMap::new();
        let found = report.migration_refuted_bindings();
        for ((at, candidate), answer) in slots.iter().zip(sites).zip(&checked.sites) {
            self.checked_slots.insert(at.clone(), *answer);
            if *answer == SiteAnswer::Refuted {
                blame.binding(at.clone(), self.ladders.sites[at].number() != 0);
                let mut readers = BTreeSet::new();
                refuted.observe(at, candidate, &found, &base_readers, &self.ladders, &mut readers);
                blame.sites.entry(at.clone()).or_default().helped.extend(&readers);
                bindings.insert(at.clone(), readers);
            }
        }
        blame.attribute(
            &self.survey,
            overlay,
            &self.ladders,
            movers,
            &verdict,
            report,
            &evidence.diagnosed,
        );
        self.splits = std::mem::take(&mut blame.splits);
        let undo = blame.rejected_pairs(
            std::mem::take(&mut self.paired),
            basis.tracks,
            &verdict,
            &self.ladders,
        );
        self.attribute(&verdict, overlay, &evidence.diagnosed, &mut blame.failures);
        // A rejected spelling steps first. On exhaustion, keep the
        // split entity together in the fresh plan. Missing readings
        // and unkeyed stale counts never constitute a diagnosis.
        for key in self.declarations.split_diagnostics(
            context.table,
            overlay,
            &self.ladders,
            &blame.failures,
        ) {
            blame.units.entry(key).or_insert("diagnostic");
        }
        // Ownership and unconditional spellings have independent
        // evidence even when every candidate reader agrees. An unfit
        // C-linkage keep still does not identify a broken choice.
        let publishes = blame.can_accept()
            && publishable(checked, &verdict, slots.len(), basis.plan.observers.len());
        self.last_round = round;
        Ok(Judged { verdict, blame, refuted, base_readers, bindings, undo, stop: None, publishes })
    }
}
