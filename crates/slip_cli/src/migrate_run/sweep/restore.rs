//! Retain one complete comparison with its measured isolation control.
//! No decisions or charged elements are memoized. The live projection
//! attributes the retained evidence just as it would fresh worker output.
use super::{BTreeSet, Basis, Digest, EditSet, MigrationReport, Projection, Trials};
use crate::migrate_run::{judge::Settings, repairs::Advertisement};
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

pub(super) struct Judgment {
    key: Identity,
    pub source: u64,
    pub report: Report,
    pub checked: MigrationReport,
    pub evidence: Evidence,
}

impl Projection {
    pub(super) fn restore(&mut self, input: &Input<'_>) -> Option<Box<Judgment>> {
        let saved = self.trace.isolation.as_mut()?.restore()?;
        (saved.key == input.identity(&self.trials)?).then_some(saved)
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
        let Some(slot) = self.trace.isolation.as_mut().and_then(|q| q.retaining(round)) else {
            return;
        };
        if !self.trace.ledger.complete
            || evidence.missing
            || evidence.incomplete
            || std::env::var_os("SLIP_TEST_NO_RESTORE_REUSE").as_deref() == Some("1".as_ref())
        {
            return;
        }
        if let Some(key) = input.identity(&self.trials) {
            *slot = Some(Box::new(Judgment { key, source, report, checked, evidence }));
        }
    }
}
