//! Retain one complete comparison with its measured isolation control.
//! No decisions or charged elements are memoized. The live projection
//! attributes the retained evidence just as it would fresh worker output.
use super::{BTreeSet, Basis, Digest, EditSet, MigrationReport, Projection, Trials};
use crate::migrate_run::{judge::Settings, repairs::Advertisement, restore_inputs::Snapshot};
use crate::verify_diagnostics::Evidence;
use slip_verify::run::{Report, migration::CandidateSite};

pub(super) struct Input<'a> {
    pub basis: &'a Basis<'a>,
    pub overlay_id: Digest,
    pub declared_id: Digest,
    pub sites: &'a [CandidateSite],
    pub created: &'a BTreeSet<Digest>,
    pub set: &'a EditSet,
}

#[derive(PartialEq, Eq)]
struct Identity {
    settings: Settings,
    tool: Digest,
    observers: Vec<Digest>,
    declared: Digest,
    created: BTreeSet<Digest>,
    imports: Vec<Advertisement>,
    sites: Vec<CandidateSite>,
}

impl Input<'_> {
    fn identity(&self, trials: &Trials) -> Option<Identity> {
        Some(Identity {
            settings: self.basis.settings(self.overlay_id, true),
            tool: crate::survey_key::running_image()?,
            observers: self.basis.selected.iter().map(|o| o.id).collect(),
            declared: self.declared_id,
            created: self.created.clone(),
            imports: trials.imports(self.set),
            sites: self.sites.to_vec(),
        })
    }
}

struct ControlInputs {
    key: Identity,
    pre: Snapshot,
}

impl ControlInputs {
    fn capture(
        input: &Input<'_>,
        trials: &Trials,
        complete: bool,
        evidence: &Evidence,
    ) -> Option<Self> {
        if !complete || evidence.missing || evidence.incomplete {
            return None;
        }
        let key = input.identity(trials)?;
        let basis = input.basis;
        let pre = Snapshot::capture(basis.plan_id, key.settings.pre, basis.selected, evidence)?;
        Some(Self { key, pre })
    }

    fn matches(&self, input: &Input<'_>, trials: &Trials) -> bool {
        input.identity(trials).is_some_and(|key| self.key == key)
            && self.pre.matches(input.basis.store)
    }
}

pub(super) struct Judgment {
    inputs: ControlInputs,
    pub source: u64,
    pub report: Report,
    pub checked: MigrationReport,
    pub evidence: Evidence,
}

impl Projection {
    pub(super) fn restore(&mut self, input: &Input<'_>) -> Option<Box<Judgment>> {
        let saved = self.trace.isolation.as_mut()?.restore()?;
        saved.inputs.matches(input, &self.trials).then_some(saved)
    }

    pub(super) fn retain_control(
        &mut self,
        input: &Input<'_>,
        round: u64,
        source: u64,
        report: Report,
        checked: MigrationReport,
        evidence: Evidence,
    ) {
        let Some(isolation) = self.trace.isolation.as_mut() else { return };
        if std::env::var_os("SLIP_TEST_NO_RESTORE_REUSE").as_deref() == Some("1".as_ref()) {
            return;
        }
        isolation.retain_control(round, |trials| {
            let inputs =
                ControlInputs::capture(input, trials, self.trace.ledger.complete, &evidence)?;
            Some(Box::new(Judgment { inputs, source, report, checked, evidence }))
        });
    }
}

#[cfg(test)]
pub(super) mod tests;
