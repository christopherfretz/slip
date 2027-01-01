//! What one comparison of a whole image says. The ladder loop and the
//! judged control both read it here, and no image of theirs is published
//! for which `Judged::publishes` says no.
use super::{
    BTreeMap, BTreeSet, Basis, Context, Digest, MigrationReport, Overlay, Projection, Site,
    SiteAnswer, blame, publication, whole, withdraw,
};
use crate::migrate_run::{UnitTrack, issues};
use crate::verify_diagnostics::Evidence;
use slip_verify::run::Report;
use slip_verify::run::migration::{CandidateReaders, CandidateSite};
use std::sync::Arc;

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

/// The readers of a site that is not confirmed.
#[derive(Clone, Debug)]
pub(super) struct Open {
    /// Those that were asked what the name finds.
    pub asked: Arc<[Digest]>,
    /// Those that read the name and that nothing was asked.
    pub others: Vec<Digest>,
    /// One of these parses: the site is open also if each reader that was asked confirms it.
    pub parsed: bool,
}

/// `open`, with the readers that were not asked.
fn with_others(mut open: BTreeMap<Site, Open>, image: &Compared<'_>) -> BTreeMap<Site, Open> {
    let places = image.slots.iter().zip(image.sites);
    let places = places.filter(|(at, _)| open.contains_key(at));
    let places: BTreeMap<_, _> = places.map(|(at, site)| (&site.location, at)).collect();
    if places.is_empty() {
        return open;
    }
    for reader in &image.checked.observers {
        let parsed = image.checked.parsed_readers.contains(&reader.observer);
        for place in &reader.sites {
            let site = places.get(&**place).and_then(|at| open.get_mut(at));
            let Some(site) = site else { continue };
            if site.asked.binary_search(&reader.observer).is_err() {
                site.others.push(reader.observer);
                site.parsed |= parsed;
            }
        }
    }
    open
}

#[derive(Default)]
pub(super) struct Judged {
    pub verdict: publication::Verdict,
    pub blame: blame::Round,
    pub refuted: withdraw::Refuted,
    pub base_readers: BTreeSet<Digest>,
    /// The readers which found another declaration at a refuted slot.
    pub bindings: BTreeMap<Site, BTreeSet<Digest>>,
    /// The sites that every reader with a verdict confirms, or that only readers without
    /// one were asked for: nothing refutes them, and nothing confirms them (WP-1072).
    pub unheard: BTreeSet<Site>,
    /// What is known of each other site that is not confirmed (WP-1133).
    pub open: BTreeMap<Site, Open>,
    /// Directive pairs that a rejected reader reads.
    pub undo: BTreeSet<Site>,
    /// The comparison was not complete enough to attribute anything.
    pub stop: Option<&'static str>,
    clean: bool,
    /// The readers but for which the image could be published. None if something
    /// holds it back that is not of one reader.
    but_for: Option<BTreeSet<Digest>>,
}

impl Judged {
    /// This image may be published: it is `clean`, and verify accepts every
    /// changed reader, strictly or by outcome.
    pub fn publishes(&self) -> bool {
        self.clean && self.verdict.unaccepted.is_empty()
    }

    /// NOT a leave to publish; ask `publishes` for that. Nothing refutes the
    /// image, so no choice has anything left to repair, but verify may be
    /// unable to decide a reader. The ladder loop ends on such an image.
    pub fn clean(&self) -> bool {
        self.clean
    }

    /// NOT a leave to publish: only a waiver reads it (WP-952).
    pub fn but_for(&self) -> Option<&BTreeSet<Digest>> {
        self.but_for.as_ref()
    }
}

impl Projection {
    pub(super) fn judge(
        &mut self,
        basis: &Basis<'_>,
        context: Context<'_>,
        movers: &BTreeSet<Digest>,
        image: &Compared<'_>,
        verdict: publication::Verdict,
    ) -> Judged {
        let &Compared { round, overlay, report, checked, evidence, slots, sites } = image;
        let mut blame = blame::Round::default();
        self.checked_slots.clear();
        self.base_readers.clear();
        let judged = basis.args.judged_control;
        if !verdict.missing.is_empty()
            && (!judged || verdict.missing.len() >= report.migration_selected())
        {
            // A lost reader cannot refute an edit or confirm a retired
            // reader's base image. The ladder loop records this attempt
            // without making any choice from the partial comparison. So
            // does the judged control if no reader has a verdict.
            self.last_round = round;
            blame.no_verdict.clone_from(&verdict.missing);
            let stop = Some("incomplete_verification");
            return Judged { verdict, blame, stop, ..Judged::default() };
        }
        // WP-1072: the judged control attributes what the other readers say. A lost reader
        // refutes nothing. It confirms nothing either (`unheard`), and `verdict.missing`
        // keeps the image from being clean.
        blame.no_verdict.clone_from(&verdict.missing);
        let lost = report.migration_unheard();
        let mut unheard = BTreeSet::new();
        let mut open = BTreeMap::new();
        let base_readers = report.migration_base_readers();
        if self.withdrawal.retired.values().any(|readers| !readers.is_subset(&base_readers)) {
            let stop = Some("pass_abandoned");
            return Judged { verdict, blame, stop, ..Judged::default() };
        }
        self.tag_diagnostics(context.table, &verdict, overlay, &evidence.diagnosed, &mut blame);
        self.directive_diagnostics(context, &verdict, overlay, &evidence.diagnosed, judged);
        let mut refuted = withdraw::Refuted::default();
        let mut bindings = BTreeMap::new();
        let found = report.migration_refuted_bindings();
        // Which namespace a directive names is compared by the records of each reader, and
        // where they refuse one its digest has to accept it. The key of a namespace of which
        // only a part moves, or that is there already, is no answer to that (WP-1045).
        let directive = |at: &Site| judged && super::control::directive(context.table, at);
        for ((at, candidate), answer) in slots.iter().zip(sites).zip(&checked.sites) {
            let mut answer = *answer;
            if unconfirmed(candidate, answer, &lost, basis.tracks) {
                unheard.insert(at.clone());
                answer = SiteAnswer::Unobserved;
            } else if let Some(asked) =
                candidate.readers.as_ref().filter(|_| answer != SiteAnswer::Confirmed)
            {
                let asked = asked.shared();
                open.insert(at.clone(), Open { asked, others: Vec::new(), parsed: false });
            }
            self.checked_slots.insert(at.clone(), answer);
            if let Some(readers) = checked.base_readers.get(&candidate.location) {
                self.base_readers.insert(at.clone(), readers.clone());
            }
            if answer == SiteAnswer::Refuted && !directive(at) {
                blame.binding(at.clone(), self.ladders.sites[at].number() != 0);
                let mut readers = BTreeSet::new();
                refuted.observe(at, candidate, &found, &base_readers, &self.ladders, &mut readers);
                blame.sites.entry(at.clone()).or_default().helped.extend(&readers);
                bindings.insert(at.clone(), readers);
            }
        }
        self.survey.alias_slots = self.trials.alias_slots();
        blame.attribute(
            &self.survey,
            overlay,
            &self.ladders,
            movers,
            &verdict,
            report,
            &evidence.diagnosed,
        );
        blame.around_failures(&self.survey, movers);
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
        let observers = basis.plan.observers.len();
        let directives = |n: usize| slots.get(n).is_some_and(directive);
        let whole = whole(checked, &verdict, slots.len(), observers, directives);
        let clean = blame.can_accept() && verdict.accepts() && whole;
        let but_for = blame.only_readers().filter(|_| whole).map(|mut readers| {
            readers.extend(verdict.rejected.keys().chain(&verdict.unaccepted));
            readers
        });
        self.last_round = round;
        Judged {
            verdict,
            blame,
            refuted,
            base_readers,
            bindings,
            unheard,
            open: with_others(open, image),
            undo,
            stop: None,
            clean,
            but_for,
        }
    }
}

/// Whether `answer`, which is that of the readers with a verdict, leaves the site open only
/// because a reader of `lost` is one of its readers or reads its file.
fn unconfirmed(
    site: &CandidateSite,
    answer: SiteAnswer,
    lost: &BTreeMap<Digest, Option<BTreeSet<Vec<u8>>>>,
    tracks: &[UnitTrack],
) -> bool {
    let mut asked = site.readers.iter().flat_map(CandidateReaders::keys).peekable();
    match answer {
        _ if lost.is_empty() => false,
        SiteAnswer::Confirmed => {
            asked.any(|id| lost.contains_key(id))
                || issues::unheard_reads(lost, tracks, &site.location.path)
        }
        SiteAnswer::Unobserved => asked.peek().is_some() && asked.all(|id| lost.contains_key(id)),
        SiteAnswer::Refuted | SiteAnswer::Blinded => false,
    }
}

#[cfg(test)]
mod tests;
