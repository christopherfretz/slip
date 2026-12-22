//! One acceptance result for every consumer (`spec/verify.md` §7.4,
//! WP-284): per observer a tier (strict, by outcome, not accepted) with
//! its reasons from a closed list, and one run tier with the run-wide
//! reasons.
//!
//! Computed from the fields the [`Report`] already holds, in the trusted
//! base: the tier is a projection of the comparison. An observer's state
//! and the run's strict verdict ([`Report::verdict`]) do not change.
//! `rename`, `check` and the migration read this one result; none
//! decides a tier of its own.

use std::collections::BTreeMap;

use slip_model::Digest;
use slip_model::json::Value;
use slip_model::result::RunReason;
use slip_model::verdict::FindingKind;

use super::{BY_KIND, Report, RunVerdict, State, bytes, digest, kind_name, obj, uv};
use crate::spelling::Outcome;

/// An observer's or the run's tier (§7.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    /// The comparison found no difference: `verified` or `unchanged`,
    /// with no unwitnessed pattern site.
    Strict,
    /// Accepted by outcome: a `mismatch` in the tier of §4 step 5, or an
    /// observer whose only unwitnessed pattern sites the closed world
    /// waives (§9.3).
    ByOutcome,
    NotAccepted,
}

impl Tier {
    /// In code order.
    pub const ALL: [Tier; 3] = [Tier::Strict, Tier::ByOutcome, Tier::NotAccepted];

    /// Its name in the output (`strict`, `by_outcome`, `not_accepted`).
    pub fn name(self) -> &'static str {
        match self {
            Tier::Strict => "strict",
            Tier::ByOutcome => "by_outcome",
            Tier::NotAccepted => "not_accepted",
        }
    }
}

/// Why an observer is not accepted, why it is accepted by outcome and not
/// strictly, or what of it bars the run (§7.4): the closed list. An
/// accepted observer lists only the reasons that bar the run (`Stale`,
/// `Spelling`, `OwnershipPending`) and `StringsChanged`; its tier is the
/// comparison's claim, which the others do not change. An observer lists
/// its own reasons first, in this order, then its changed strings, its
/// unwaived pattern sites, its stale rules, failed obligations and
/// pending ownership.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    /// `n` findings of `kind` (§6) of a `mismatch` not in the tier: its
    /// `derived_changed` findings less its consequences.
    Finding { kind: FindingKind, n: u64 },
    /// `n` `derived_changed` findings of a `mismatch` not in the tier that
    /// are expected consequences of declared changes: the derived unit is
    /// reached through Kiln's instantiation links from an entity whose own
    /// unit is declared changed and in force (counter
    /// `verify.findings.consequence`). `only`: no reason but this and
    /// `tier_rule` applies to the observer, and the tier would waive every
    /// other finding (`verify.outcome.consequence_only`). A label: it never
    /// accepts, and the observer stays `not_accepted`; the build and the
    /// tests judge the candidate (`--candidate-patch`).
    Consequence { n: u64, only: bool },
    /// Rule S (§4.5) accepted `n` direct or derived changes after
    /// comparing everything outside the sites (`verify.sites.accepted`).
    /// The build and tests judge the new expressions at those sites.
    DeclaredSite { n: u64 },
    /// The observer used `n` whole-entity changed exemptions (§2.2).
    DeclaredEntity { n: u64 },
    /// `n` strict findings from notes (`--strict-names`, `--strict-strings`).
    Notes { n: u64 },
    /// The tier refused the observer: its rule (`r1` to `r5`, or `inputs`,
    /// counter `verify.outcome.refused.<rule>`, §7.2).
    TierRule { rule: String },
    /// The observer is `not_parsed`, `unverifiable`, `never_parsed` or
    /// `failed`.
    Coverage { state: State },
    /// The observer read a residue file (§10.2): its grade is
    /// `unverifiable`, whatever its comparison said.
    Residue,
    /// A stale pair of the rule (§9.2).
    Stale { rule: u64 },
    /// The observer is the first in plan order that failed the obligation
    /// (§10.3, `denotes_other`).
    Spelling { obligation: u64 },
    /// Its ownership is pending (§9.3, section 44).
    OwnershipPending,
    /// `sites` unwitnessed pattern sites (§9.3) the closed world does not
    /// waive.
    PatternResidue { sites: u64 },
    /// Without a namespace rule, step 2r accepted `n` changed string
    /// literals in the observer, each the stringization of an edited name
    /// (§4.4, WP-285). A program can read such a string at run time, which
    /// no comparison sees: the observer is by outcome at best, never
    /// strict.
    StringsChanged { n: u64 },
    /// Without a namespace rule, `sites` string sites of a not accepted
    /// observer kept strict because a mark is the name of a reference
    /// written qualified (`::f`, `n::f`; counter
    /// `verify.strings.qualified_name`, §7.2; WP-285): G-str's pre claim
    /// needs the reference's whole written range, and an edit of the name
    /// alone is not it. Counted apart from the findings it causes.
    StringQualifiedName { sites: u64 },
}

impl Reason {
    /// Its name in the output.
    pub fn name(&self) -> &'static str {
        match self {
            Reason::Finding { .. } => "finding",
            Reason::Consequence { .. } => "consequence",
            Reason::DeclaredSite { .. } => "declared_site",
            Reason::DeclaredEntity { .. } => "declared_entity",
            Reason::Notes { .. } => "notes",
            Reason::TierRule { .. } => "tier_rule",
            Reason::Coverage { .. } => "coverage",
            Reason::Residue => "residue",
            Reason::Stale { .. } => "stale",
            Reason::Spelling { .. } => "spelling",
            Reason::OwnershipPending => "ownership_pending",
            Reason::PatternResidue { .. } => "pattern_residue",
            Reason::StringsChanged { .. } => "strings_changed",
            Reason::StringQualifiedName { .. } => "string_qualified_name",
        }
    }

    fn to_json(&self) -> Value {
        let mut m = vec![("reason", Value::Str(self.name().to_owned()))];
        match self {
            Reason::Finding { kind, n } => {
                m.push(("kind", Value::Str(kind_name(*kind).to_owned())));
                m.push(("n", uv(*n)));
            }
            Reason::Consequence { n, only } => {
                m.push(("n", uv(*n)));
                m.push(("only", Value::Bool(*only)));
            }
            Reason::Notes { n }
            | Reason::StringsChanged { n }
            | Reason::DeclaredSite { n }
            | Reason::DeclaredEntity { n } => {
                m.push(("n", uv(*n)));
            }
            Reason::TierRule { rule } => m.push(("rule", Value::Str(rule.clone()))),
            Reason::Coverage { state } => m.push(("state", Value::Str(state.name().to_owned()))),
            Reason::Stale { rule } => m.push(("rule", uv(*rule))),
            Reason::Spelling { obligation } => m.push(("obligation", uv(*obligation))),
            Reason::PatternResidue { sites } | Reason::StringQualifiedName { sites } => {
                m.push(("sites", uv(*sites)));
            }
            Reason::Residue | Reason::OwnershipPending => {}
        }
        obj(m)
    }
}

/// The name of the limit [`Limit::OpenConfiguration`] in the output.
pub const OPEN_CONFIGURATION: &str = "open_configuration";

/// What the run reports and does not check (§7.4, §9.3): never a tier,
/// never a reason. Stored in the result (`spec/edits.md` §8.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Limit {
    /// An observer's shard has section 44 and the declaration has no
    /// namespace rule ([`super::ownership_pending_blocks`], WP-290): a
    /// read-only file skipped a group that holds an inclusion, and another
    /// configuration (the dependency's own build) may enter it. Located by
    /// its opener.
    OpenConfiguration {
        /// The observer's plan position.
        position: u64,
        observer: Digest,
        main: Vec<u8>,
        pending: slip_model::ownership::Pending,
    },
}

impl Limit {
    /// Its name in the output.
    pub fn name(&self) -> &'static str {
        match self {
            Limit::OpenConfiguration { .. } => OPEN_CONFIGURATION,
        }
    }

    pub(super) fn to_json(&self) -> Value {
        match self {
            Limit::OpenConfiguration { position, observer, main, pending } => obj(vec![
                ("limit", Value::Str(self.name().to_owned())),
                ("position", uv(*position)),
                ("observer", digest(observer)),
                ("main", bytes(main)),
                (
                    "causes",
                    Value::Array(pending.causes.iter().map(|c| Value::Str(c.clone())).collect()),
                ),
                ("file", bytes(&pending.file)),
                ("line", uv(pending.line)),
                ("column", uv(pending.column)),
            ]),
        }
    }
}

/// One observer's acceptance (§7.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObserverAcceptance {
    /// Its plan position.
    pub position: u64,
    pub observer: Digest,
    pub main: Vec<u8>,
    /// Its state of §7 (after the residue grade).
    pub state: State,
    pub tier: Tier,
    /// In the order of [`Reason`]'s documentation, each once.
    pub reasons: Vec<Reason>,
}

/// The acceptance of a run (§7.4): what every consumer reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Acceptance {
    pub coverage: super::coverage::Coverage,
    pub run: Tier,
    /// In plan order: every observer added.
    pub observers: Vec<ObserverAcceptance>,
    /// The run-wide reasons the run is not accepted by outcome, ascending.
    /// A `strict` run may have one (`partial`): the strict verdict is
    /// [`Report::verdict`]'s.
    pub reasons: Vec<RunReason>,
    /// What the run reports and does not check (§9.3, WP-290), in plan
    /// order: no tier and no reason reads them.
    pub limits: Vec<Limit>,
}

impl Acceptance {
    /// The observers in each tier, in the order of [`Tier::ALL`].
    pub fn counts(&self) -> [u64; 3] {
        let mut n = [0, 0, self.coverage.denied()];
        for o in &self.observers {
            n[o.tier as usize] += 1;
        }
        n
    }

    /// The `mismatch` observers accepted by outcome: the result's
    /// `tally.by_outcome` (`spec/edits.md` §8.5).
    pub fn mismatch_by_outcome(&self) -> u64 {
        self.observers
            .iter()
            .filter(|o| o.tier == Tier::ByOutcome && o.state == State::Mismatch)
            .count() as u64
    }

    /// The one line every consumer prints (§7.4): the run's tier, the
    /// observers in each tier, and the run-wide reasons if any. Strict
    /// and by outcome are labels: a by-outcome run is accepted.
    pub fn tier_line(&self) -> String {
        let [strict, by_outcome, not_accepted] = self.counts();
        let mut line = format!(
            "tier {}: strict {strict}, by_outcome {by_outcome}, not_accepted {not_accepted}",
            self.run.name()
        );
        if !self.reasons.is_empty() {
            let names: Vec<_> = self.reasons.iter().map(|r| r.name()).collect();
            line.push_str("; run reasons ");
            line.push_str(&names.join(" "));
        }
        let open = self.open_configurations();
        if open > 0 {
            line.push_str("; limits ");
            line.push_str(OPEN_CONFIGURATION);
            line.push(' ');
            line.push_str(&open.to_string());
        }
        self.coverage.summary(&mut line);
        line
    }

    /// The number of [`Limit::OpenConfiguration`] limits.
    pub fn open_configurations(&self) -> usize {
        self.limits.iter().filter(|l| matches!(l, Limit::OpenConfiguration { .. })).count()
    }

    /// The lines a consumer prints after [`Acceptance::tier_line`] when an
    /// observer has a [`Reason::Consequence`] (§7.4), `None` otherwise:
    /// the `not_accepted` observers apart, those whose only differences
    /// are in entities holding a declared change (`only`), which the
    /// build and the tests judge, and the others. A label: it accepts
    /// nothing.
    pub fn consequence_line(&self) -> Option<String> {
        let consequence = |o: &&ObserverAcceptance| {
            o.reasons.iter().find_map(|r| match r {
                Reason::Consequence { only, .. } => Some(*only),
                _ => None,
            })
        };
        if !self.observers.iter().any(|o| consequence(&o).is_some()) {
            return None;
        }
        let not_accepted: Vec<_> =
            self.observers.iter().filter(|o| o.tier == Tier::NotAccepted).collect();
        // `only` is settled over every reason of the observer
        // ([`settle_only`]): its tier rule is the consequence's own (R1
        // refuses a determinate finding), any other reason another
        // difference.
        let only = not_accepted.iter().filter(|o| consequence(o) == Some(true)).count();
        Some(format!(
            "not accepted: {} observer(s)\n  {only} with differences only in entities holding \
             a declared change (build and tests judge)\n  {} with other differences",
            not_accepted.len(),
            not_accepted.len() - only
        ))
    }

    /// The JSON form (§7.4).
    pub fn to_json(&self) -> Value {
        let [strict, by_outcome, not_accepted] = self.counts();
        let mut limits = self.limits.iter().map(Limit::to_json).collect::<Vec<_>>();
        let mut observers = self
            .observers
            .iter()
            .map(|o| {
                (
                    o.position,
                    obj(vec![
                        ("position", uv(o.position)),
                        ("observer", digest(&o.observer)),
                        ("main", bytes(&o.main)),
                        ("state", Value::Str(o.state.name().to_owned())),
                        ("tier", Value::Str(o.tier.name().to_owned())),
                        ("reasons", Value::Array(o.reasons.iter().map(Reason::to_json).collect())),
                    ]),
                )
            })
            .collect::<BTreeMap<_, _>>();
        self.coverage.add_json(&mut observers, &mut limits);
        let observers = observers.into_values().collect();
        let mut json = obj(vec![
            ("run", Value::Str(self.run.name().to_owned())),
            (
                "counts",
                obj(vec![
                    ("strict", uv(strict)),
                    ("by_outcome", uv(by_outcome)),
                    ("not_accepted", uv(not_accepted)),
                ]),
            ),
            (
                "reasons",
                Value::Array(
                    self.reasons.iter().map(|r| Value::Str(r.name().to_owned())).collect(),
                ),
            ),
            ("observers", Value::Array(observers)),
        ]);
        // Only when a limit applies, so every other acceptance keeps its
        // bytes (WP-290).
        if !limits.is_empty()
            && let Value::Object(members) = &mut json
        {
            members.push(("limits".to_owned(), Value::Array(limits)));
        }
        if let Value::Object(members) = &mut json {
            let allowed: Vec<_> = self
                .coverage
                .rows
                .values()
                .filter(|row| row.allowed())
                .map(|row| bytes(&row.main))
                .collect();
            if !allowed.is_empty() {
                members.push(("unparsed_allowed".into(), Value::Array(allowed)));
            }
            for (name, paths) in [
                ("allowance_unused", &self.coverage.unused),
                ("unverified_by_unparsed", &self.coverage.unverified),
            ] {
                if !paths.is_empty() {
                    members.push((
                        name.into(),
                        Value::Array(paths.iter().map(|p| bytes(p)).collect()),
                    ));
                }
            }
        }
        json
    }
}

impl Report {
    /// The acceptance of the run (`spec/verify.md` §7.4, WP-284), from
    /// the fields the report holds:
    ///
    /// - An observer is `by_outcome` when it is in the tier of §4 step 5
    ///   or its unwitnessed pattern sites are all waived (§9.3), or when
    ///   it is `verified` and, without a namespace rule, step 2r accepted
    ///   a changed string literal in it (`strings_changed`, WP-285), or it
    ///   used a whole-entity change (`declared_entity`, WP-470);
    ///   `strict` when it is `verified` or `unchanged` with neither an
    ///   unwitnessed pattern site nor such a literal; else `not_accepted`.
    /// - The run is `strict` when [`Report::verdict`] is `verified`;
    ///   `by_outcome` when no observer is `not_accepted` and no run-wide
    ///   reason applies (`no_observer` says no observer is accepted);
    ///   else `not_accepted`.
    /// - The closed world is needed only beside a changed set site with
    ///   `CHANGED_OWNED`, or when the comparison requested it
    ///   (`pattern_premise_incomplete`, §1.1); a transform does not.
    /// - An unwitnessed pattern site is never strict (C1): per observer
    ///   when the comparison requested the closed world (it attributes
    ///   them), else run-wide (`pattern_residue`).
    pub fn acceptance(&self) -> Acceptance {
        let outcome = self.outcome_observers();
        let residue = self.pattern_residue();
        let mut extra = self.observer_reasons();
        let limits = self.limits();
        let positions = self.accepted.keys().chain(self.not_verified.keys());
        let mut positions: Vec<u64> = positions.copied().collect();
        positions.sort_unstable();
        let observers = positions
            .into_iter()
            .map(|pos| {
                let in_outcome = outcome.contains_key(&pos);
                let pattern = residue.get(&pos);
                let mut reasons = Vec::new();
                let (observer, main, state) = if let Some((o, m, s)) = self.accepted.get(&pos) {
                    (*o, m.clone(), *s)
                } else {
                    let nv = &self.not_verified[&pos];
                    if !in_outcome {
                        reasons.extend(not_accepted_reasons(nv));
                    }
                    (nv.observer, nv.main.clone(), nv.state)
                };
                let strict = matches!(state, State::Verified | State::Unchanged);
                let strings = self.strings_by_outcome.get(&pos).copied();
                let entities = self.entities_by_outcome.get(&pos).copied();
                let tier = if in_outcome {
                    Tier::ByOutcome
                } else if strict && pattern.is_none() {
                    if strings.is_some() || entities.is_some() {
                        Tier::ByOutcome
                    } else {
                        Tier::Strict
                    }
                } else {
                    Tier::NotAccepted
                };
                reasons.extend(strings.map(|n| Reason::StringsChanged { n }));
                let sites = self.sites_by_outcome.get(&pos).filter(|_| in_outcome);
                reasons.extend(sites.map(|&n| Reason::DeclaredSite { n }));
                reasons.extend(entities.map(|n| Reason::DeclaredEntity { n }));
                if tier == Tier::NotAccepted
                    && let Some(&sites) = self.string_qualified.get(&pos)
                {
                    reasons.push(Reason::StringQualifiedName { sites });
                }
                if let Some(p) = pattern.filter(|_| !in_outcome) {
                    reasons.push(Reason::PatternResidue { sites: p.sites });
                }
                reasons.extend(extra.remove(&pos).unwrap_or_default());
                settle_only(&mut reasons);
                ObserverAcceptance { position: pos, observer, main, state, tier, reasons }
            })
            .collect::<Vec<_>>();
        let mut reasons = Vec::new();
        if !observers.iter().any(|o| o.tier != Tier::NotAccepted) {
            reasons.push(RunReason::NoObserver);
        }
        if self.selected != self.header.plan_observers {
            reasons.push(RunReason::Partial);
        }
        if self.stale_count != 0 {
            reasons.push(RunReason::Stale);
        }
        if self.spellings().iter().any(|o| !o.passed()) {
            reasons.push(RunReason::Spelling);
        }
        if self.kept_rejected().next().is_some() {
            reasons.push(RunReason::KeptRejected);
        }
        if self.ownership.as_ref().is_some_and(|o| o.issue_count() > 0) {
            reasons.push(RunReason::OwnershipConflict);
        }
        if self.ownership_pending().next().is_some() {
            reasons.push(RunReason::OwnershipPending);
        }
        if !self.closed_world_complete()
            && (self.pattern_premise.requested || self.patterns.any_owned)
        {
            reasons.push(RunReason::PatternPremiseIncomplete);
        }
        // A comparison that did not request the closed world does not
        // attribute its unwitnessed pattern sites to observers (§9.3), and
        // nothing waives them: any one bars the run (§7.4, C1).
        let unattributed =
            !self.pattern_premise.requested && self.patterns.by_site.values().any(|s| !s.witnessed);
        if unattributed || residue.keys().any(|pos| !outcome.contains_key(pos)) {
            reasons.push(RunReason::PatternResidue);
        }
        let coverage = self.coverage();
        if coverage.denied() > 0 {
            reasons.push(RunReason::Unparsed);
        }
        let run = self.run_tier(&observers, &reasons);
        Acceptance { coverage, run, observers, reasons, limits }
    }

    fn run_tier(&self, observers: &[ObserverAcceptance], reasons: &[RunReason]) -> Tier {
        if self.verdict() == RunVerdict::Verified {
            Tier::Strict
        } else if reasons.is_empty() && observers.iter().all(|o| o.tier != Tier::NotAccepted) {
            Tier::ByOutcome
        } else {
            Tier::NotAccepted
        }
    }
}

impl Report {
    /// Reasons attributed by the run-wide agreement, spelling and
    /// ownership checks, in report order.
    fn observer_reasons(&self) -> BTreeMap<u64, Vec<Reason>> {
        let mut extra: BTreeMap<u64, Vec<Reason>> = BTreeMap::new();
        for &(rule, pos) in self.stale.keys() {
            extra.entry(pos).or_default().push(Reason::Stale { rule });
        }
        for (i, o) in (0u64..).zip(self.spellings()) {
            if let Outcome::DenotesOther { first, .. } = o {
                extra.entry(*first as u64).or_default().push(Reason::Spelling { obligation: i });
            }
        }
        // §9.3 (WP-290): a reason only under a namespace rule; else a limit.
        for &pos in self.ownership_pending.keys().filter(|_| self.pending_blocks) {
            extra.entry(pos).or_default().push(Reason::OwnershipPending);
        }
        extra
    }

    /// The limits of the run (§9.3, WP-290), in plan order: one
    /// `open_configuration` per observer whose section 44 does not bar
    /// the run ([`Report::open_configurations`]).
    pub fn limits(&self) -> Vec<Limit> {
        self.open_configurations()
            .map(|(pos, p)| Limit::OpenConfiguration {
                position: pos,
                observer: p.observer,
                main: p.main.clone(),
                pending: p.pending.clone(),
            })
            .collect()
    }
}

/// The reasons of an observer not in the outcome set, from its entry.
fn not_accepted_reasons(nv: &super::NotVerified) -> Vec<Reason> {
    let mut reasons = Vec::new();
    if nv.independent.is_some() {
        reasons.push(Reason::Residue);
        return reasons;
    }
    match nv.state {
        State::Mismatch => {
            for (i, &n) in nv.kinds.iter().enumerate() {
                let kind = BY_KIND[i].0;
                let n = if kind == FindingKind::DerivedChanged { n - nv.consequence } else { n };
                if n > 0 {
                    reasons.push(Reason::Finding { kind, n });
                }
            }
            if nv.consequence > 0 {
                // The shard's word; [`settle_only`] clears it once every
                // reason of the observer is known.
                let only = nv.consequence_only;
                reasons.push(Reason::Consequence { n: nv.consequence, only });
            }
            if nv.notes > 0 {
                reasons.push(Reason::Notes { n: nv.notes });
            }
            if let Some(rule) = &nv.tier_refused {
                reasons.push(Reason::TierRule { rule: rule.clone() });
            }
        }
        State::NotParsed | State::Unverifiable | State::NeverParsed | State::Failed => {
            reasons.push(Reason::Coverage { state: nv.state });
        }
        State::Verified | State::Unchanged => {}
    }
    reasons
}

/// §7.4 `consequence`'s `only`, once every reason of the observer is
/// known (its findings and notes, `strings_changed`,
/// `string_qualified_name`, `stale`, `spelling`, `ownership_pending`,
/// `pattern_residue`): true only when no reason but
/// the consequence and `tier_rule` applies. Any other reason, an
/// `indeterminate` finding included, is another difference.
fn settle_only(reasons: &mut [Reason]) {
    let other =
        reasons.iter().any(|r| !matches!(r, Reason::Consequence { .. } | Reason::TierRule { .. }));
    if other {
        for r in reasons.iter_mut() {
            if let Reason::Consequence { only, .. } = r {
                *only = false;
            }
        }
    }
}
