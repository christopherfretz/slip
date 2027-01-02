//! What one comparison of a whole image says. The ladder loop and the
//! judged control both read it here, and no image of theirs is published
//! for which `Judged::publishes` says no.
use super::{
    BTreeMap, BTreeSet, Basis, Context, Digest, MigrationReport, Overlay, Projection, Site,
    SiteAnswer, blame, publication, whole, withdraw,
};
use crate::migrate_run::second::{self, Over};
use crate::migrate_run::{UnitTrack, issues};
use crate::verify_diagnostics::Evidence;
use slip_verify::run::Report;
use slip_verify::run::migration::{CandidateReaders, CandidateReading, CandidateSite};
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
    /// The refuted slots that the digest settles, each with the readers that refute it (WP-1128).
    pub settled: BTreeMap<Site, BTreeSet<Digest>>,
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
    #[allow(clippy::too_many_lines, reason = "one comparison: its sites, its blame, its verdict")]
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
        let (mut bindings, mut settled) = (BTreeMap::new(), BTreeMap::new());
        let found = report.migration_refuted_bindings();
        // Which namespace a directive names is compared by the records of each reader, and
        // where they refuse one its digest has to accept it. The key of a namespace of which
        // only a part moves, or that is there already, is no answer to that (WP-1045).
        let directive = |at: &Site| judged && super::control::directive(context.table, at);
        let digest = judged && second::digest_judges(basis.args.outcome_digest);
        let unfound = report.migration_refuted_without_binding();
        let by_digest = |site: &_| digest.then(|| by_digest(site, (&found, &unfound), &verdict));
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
                let mut readers = BTreeSet::new();
                refuted.observe(at, candidate, &found, &base_readers, &self.ladders, &mut readers);
                if let Some(refuting) = by_digest(candidate).flatten() {
                    settled.insert(at.clone(), refuting);
                } else {
                    blame.binding(at.clone(), self.ladders.sites[at].number() != 0);
                    blame.sites.entry(at.clone()).or_default().helped.extend(&readers);
                }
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
        let settles = |at: &Site| directive(at) || settled.contains_key(at);
        let left_open = |n: usize| slots.get(n).is_some_and(settles);
        let whole = whole(checked, &verdict, slots.len(), observers, left_open);
        let clean = blame.can_accept() && verdict.accepts() && whole && settled.is_empty();
        let but_for = blame.only_readers().filter(|_| whole);
        let but_for = but_for.map(|readers| all_refused(readers, &verdict, &settled));
        self.last_round = round;
        Judged {
            verdict,
            blame,
            refuted,
            base_readers,
            bindings,
            settled,
            unheard,
            open: with_others(open, image),
            undo,
            stop: None,
            clean,
            but_for,
        }
    }
}

/// The readers for which alone an image is refused: `readers`, those that `verdict` refuses, and
/// those that refute a place of `settled`.
fn all_refused(
    mut readers: BTreeSet<Digest>,
    verdict: &publication::Verdict,
    settled: &BTreeMap<Site, BTreeSet<Digest>>,
) -> BTreeSet<Digest> {
    readers.extend(verdict.rejected.keys().chain(&verdict.unaccepted));
    readers.extend(settled.values().flatten());
    readers
}

/// WP-1128: the readers that find another entity at `site`, if the outcome digest speaks for
/// each of them: where the digest judges, it also answers what a name finds. The place is
/// refuted for these alone then, and the end of the search accepts each over the name and
/// tells it (`conflicts/overrule.rs`). `None` also where a reader refutes
/// it and no record says what it finds: `found` has what each finds at a slot, and `unfound`
/// the slots at which one finds nothing.
fn by_digest(
    site: &CandidateSite,
    (found, unfound): (&BTreeMap<u64, BTreeMap<Digest, Digest>>, &BTreeSet<u64>),
    verdict: &publication::Verdict,
) -> Option<BTreeSet<Digest>> {
    let mut readings = site.readers.iter().flat_map(CandidateReaders::values);
    let slots: Vec<_> =
        site.ordinary.iter().flat_map(|s| s.indices.keys()).map(|&n| n as u64).collect();
    let refuting = slots.iter().filter_map(|n| found.get(n)).flat_map(BTreeMap::keys);
    let refuting: BTreeSet<Digest> = refuting.copied().collect();
    let speaks = |id| matches!(verdict.over.get(id).and_then(Over::speaks), Some(Ok(_)));
    let unknown = slots.iter().any(|n| unfound.contains(n))
        || readings.any(|says| *says == CandidateReading::Answer(SiteAnswer::Refuted));
    (!unknown && !refuting.is_empty() && refuting.iter().all(speaks)).then_some(refuting)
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
