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

#[cfg(test)]
mod tests {
    use slip_model::edits::Reason;
    use slip_model::editset::{Refusal, SCHEME, SetInsertions, SetState};
    use slip_model::{Digest, FileRef};
    use slip_refactor::relocate::chains::{Link, Step};

    use super::*;

    const FILE: &[u8] = b"/case.cpp";

    fn refusal(cause: Cause, lo: u64) -> Refusal {
        Refusal {
            cause,
            file: Some(0),
            lo,
            hi: lo + 1,
            reason: if cause == Cause::SiteRefused { Reason::Pasted } else { Reason::None },
            subject: None,
            display: None,
            macro_site: None,
            other: None,
            observers: 1,
            first: vec![],
        }
    }

    fn set(refusals: Vec<Refusal>) -> EditSet {
        EditSet {
            scheme: SCHEME,
            plan: Digest([2; 32]),
            round: 1,
            transform: Digest([2; 32]),
            basis: Digest([2; 32]),
            state: SetState::Refused,
            files: vec![FileRef { path: FILE.to_vec(), size: 20, content: Digest([1; 32]) }],
            subjects: vec![],
            rules: vec![],
            edits: vec![],
            groups: vec![],
            changed: vec![],
            kept: vec![],
            unresolved: vec![],
            refusals,
            reports: vec![],
            failures: vec![],
            unparsed: vec![],
            counters: vec![],
            instances: vec![],
            unresolved_reasons: vec![],
            insertions: SetInsertions::default(),
            pins: vec![],
            residue: vec![],
            flat: None,
        }
    }

    fn chain(lo: u64) -> Chain {
        Chain {
            path: FILE.to_vec(),
            lo,
            hi: lo + 1,
            name: "legacy::f()".to_owned(),
            links: vec![Link::refused(Step::Located, "macro_body")],
        }
    }

    /// `requal-chains` lines as (lo, obs, blocking).
    fn written(census: &Census, set: &EditSet) -> Vec<(String, String, String)> {
        let mut out = Vec::new();
        census.write(set, &mut out).unwrap();
        String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| {
                let c: Vec<&str> = l.split('\t').collect();
                (c[2].to_owned(), c[5].to_owned(), c[7].to_owned())
            })
            .collect()
    }

    /// A chain one observer wrote twice counts that observer once; each other
    /// observer that wrote it counts too.
    #[test]
    fn requal_census_counts_each_observer_once() {
        let mut census = Census::default();
        census.add(&chains::encode(&[chain(1), chain(1), chain(3)])).unwrap();
        census.add(&chains::encode(&[chain(1)])).unwrap();
        assert_eq!(
            written(&census, &set(vec![])),
            [
                ("1".to_owned(), "obs=2".to_owned(), "blocking=false".to_owned()),
                ("3".to_owned(), "obs=1".to_owned(), "blocking=false".to_owned()),
            ]
        );
    }

    /// `blocking` is a refusal of the edit set at the chain's site, and a
    /// `no_edit` refusal is never one. A reduced set's `no_edit` refusal names
    /// no file (it is not of a site, `spec/edits.md` §6.1 row 17), so this
    /// set, which the format would reject, is the only way to put one at a
    /// chain's site.
    #[test]
    fn requal_census_blocking_ignores_no_edit() {
        let mut census = Census::default();
        census.add(&chains::encode(&[chain(1), chain(3), chain(5)])).unwrap();
        let set = set(vec![refusal(Cause::SiteRefused, 1), refusal(Cause::NoEdit, 3)]);
        assert_eq!(
            written(&census, &set),
            [
                ("1".to_owned(), "obs=1".to_owned(), "blocking=true".to_owned()),
                ("3".to_owned(), "obs=1".to_owned(), "blocking=false".to_owned()),
                ("5".to_owned(), "obs=1".to_owned(), "blocking=false".to_owned()),
            ]
        );
    }
}
