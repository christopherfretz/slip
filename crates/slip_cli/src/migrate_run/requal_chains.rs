//! The refusal-chain census of one round (`requal-chains.<round>`,
//! `spec/harness.md` §6.6): each observer's chains, as its map worker wrote
//! them (`<observer>.chains` in the round's sites directory), counted over the
//! observers and joined with the round's edit set for the pins each site holds.
//! The census only observes: nothing here feeds the round's reduction, pins or
//! stop.

use std::collections::{BTreeMap, HashMap};
use std::io::Write;

use slip_model::edits::{PinSite, Place};
use slip_model::editset::{Cause, EditSet};
use slip_refactor::relocate::chains::{self, Chain};

/// The environment variable that turns the census on (`1`); any other value,
/// or none, leaves it off.
pub(crate) const ENV: &str = "SLIP_REQUAL_CENSUS";

/// Whether this run takes the census.
pub(crate) fn enabled() -> bool {
    std::env::var_os(ENV).is_some_and(|v| v == "1")
}

/// One round's chains, each with the number of observers that recorded it.
#[derive(Debug, Default)]
pub(crate) struct Census {
    chains: BTreeMap<Chain, u64>,
}

impl Census {
    /// One observer's `<observer>.chains` file.
    pub(crate) fn add(&mut self, raw: &[u8]) -> Result<(), String> {
        let mut seen = chains::decode(raw)?;
        seen.sort();
        seen.dedup();
        for chain in seen {
            *self.chains.entry(chain).or_default() += 1;
        }
        Ok(())
    }

    /// `requal-chains.<round>`: a line per chain, by site then links
    /// ([`chains::write_line`]), with the keys the edit set pins at the site
    /// and whether the set holds a blocking refusal there.
    pub(crate) fn write(&self, edit_set: &EditSet, out: &mut dyn Write) -> std::io::Result<()> {
        let files: HashMap<&[u8], u64> = edit_set
            .files
            .iter()
            .enumerate()
            .filter_map(|(i, f)| Some((f.path.as_slice(), u64::try_from(i).ok()?)))
            .collect();
        let blocking: std::collections::HashSet<Place> = edit_set
            .refusals
            .iter()
            .filter(|r| r.cause != Cause::NoEdit)
            .filter_map(|r| Some(Place { file: r.file?, lo: r.lo, hi: r.hi }))
            .collect();
        let mut line = Vec::new();
        for (chain, observers) in &self.chains {
            let place = files.get(chain.path.as_slice()).map(|&file| Place {
                file,
                lo: chain.lo,
                hi: chain.hi,
            });
            let pins: Vec<String> = place
                .and_then(|p| edit_set.pins_of(PinSite::Range(p)))
                .unwrap_or_default()
                .iter()
                .map(ToString::to_string)
                .collect();
            let held = place.is_some_and(|p| blocking.contains(&p));
            line.clear();
            chains::write_line(chain, *observers, &pins, held, &mut line);
            out.write_all(&line)?;
        }
        Ok(())
    }
}
