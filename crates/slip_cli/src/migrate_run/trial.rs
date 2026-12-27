//! WP-818, TRIAL. The parts of the judged control that are tried and not
//! decided. `SLIP_TRIAL_ENGINE` names them, a comma list, and only a harness
//! run reads it. Without it the engine works as it did before.
use super::judge::Driver;
use super::{Digest, Failure, Result, RunPins, UnitTrack};
use slip_reduce::fold::FrozenMapFailure;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;

const ENGINE: &str = "SLIP_TRIAL_ENGINE";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "each is a part of its own")]
pub(super) struct Trial {
    /// Keep the best accepted image, and publish it at any other stop.
    pub best: bool,
    /// Hold all that a rejected reader reads in one step, if nothing is named.
    pub wide: bool,
    /// Say what each plan holds.
    pub print: bool,
    /// For tests: one more plan with the same holds after the first accepted
    /// image, which would end the run.
    pub probe: bool,
    /// For tests: this plan gives no first image.
    pub abandon: Option<u64>,
    /// For tests: no judgment is left at this plan.
    pub budget: Option<u64>,
}

impl Trial {
    pub(super) fn from_env() -> Result<Self> {
        let harness = std::env::var_os("SLIP_HARNESS");
        if harness.as_deref() != Some(OsStr::new("1")) {
            return Ok(Self::default());
        }
        let Some(parts) = std::env::var_os(ENGINE) else { return Ok(Self::default()) };
        let parts = parts.to_string_lossy();
        Self::parse(&parts).map_err(|part| Failure::Usage(format!("{ENGINE}: no part {part:?}")))
    }

    fn parse(parts: &str) -> std::result::Result<Self, String> {
        let mut trial = Self::default();
        for part in parts.split(',').filter(|part| !part.is_empty()) {
            let plan = |n: &str| n.parse().map(Some).map_err(|_| part.to_owned());
            match part.split_once('@') {
                None if part == "best" => trial.best = true,
                None if part == "wide" => trial.wide = true,
                None if part == "print" => trial.print = true,
                None if part == "probe" => trial.probe = true,
                Some(("abandon", n)) => trial.abandon = plan(n)?,
                Some(("budget", n)) => trial.budget = plan(n)?,
                _ => return Err(part.to_owned()),
            }
        }
        Ok(trial)
    }
}

/// All that the run gave to the fold of one plan. The same inputs give the same
/// fold, and in the same round the same shards and edits.
pub(super) struct FoldInputs {
    pub round: u64,
    pub judged: bool,
    pub pins: BTreeSet<Digest>,
    pub frozen: BTreeMap<Digest, FrozenMapFailure>,
    /// The directive fallback set, with the origins of the pairs.
    pub fallback: BTreeSet<(Vec<u8>, u64)>,
    pub bringer_holders: BTreeSet<Digest>,
    /// Not of the fold: what the run knew of the pins, and the readers as the
    /// plan found them.
    pub pinned_by: BTreeMap<Digest, BTreeSet<String>>,
    pub follows: BTreeMap<Digest, Option<Digest>>,
    pub tracks: Vec<UnitTrack>,
}

impl FoldInputs {
    pub(super) fn of(
        (round, judged): (u64, bool),
        pins: &BTreeSet<Digest>,
        frozen: &BTreeMap<Digest, FrozenMapFailure>,
        fallback: &BTreeSet<(Vec<u8>, u64)>,
        bringer_holders: &BTreeSet<Digest>,
        driver: &Driver,
    ) -> Self {
        Self {
            round,
            judged,
            pins: pins.clone(),
            frozen: frozen.clone(),
            fallback: fallback.iter().chain(driver.pair_origins()).cloned().collect(),
            bringer_holders: bringer_holders.clone(),
            pinned_by: BTreeMap::new(),
            follows: BTreeMap::new(),
            tracks: Vec::new(),
        }
    }

    /// Exactly this plan again: what later plans added is dropped.
    pub(super) fn replace(
        &self,
        pins: &mut RunPins,
        pinned_by: &mut BTreeMap<Digest, BTreeSet<String>>,
        follows: &mut BTreeMap<Digest, Option<Digest>>,
        tracks: &mut Vec<UnitTrack>,
    ) {
        pins.adopted.clone_from(&self.pins);
        pinned_by.clone_from(&self.pinned_by);
        follows.clone_from(&self.follows);
        tracks.clone_from(&self.tracks);
    }
}

#[cfg(test)]
mod tests {
    use super::Trial;

    #[test]
    fn wp818_a_part_that_does_not_exist_is_an_error() {
        let trial = Trial::parse("best,wide,,abandon@3").unwrap();
        assert_eq!(trial, Trial { best: true, wide: true, abandon: Some(3), ..Trial::default() });
        for wrong in ["bests", "abandon", "abandon@", "budget@x", "probe@1"] {
            assert_eq!(Trial::parse(wrong), Err(wrong.to_owned()));
        }
    }
}
