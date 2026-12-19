//! Forced proposals (WP-277): a measurement switch, off by default.
//!
//! With `SLIP_FORCE_PROPOSE=1` the planner stops deciding by advance proof
//! where it already holds a candidate: a refused written name whose spelling
//! was computed is written with it, a cut or wrap whose closing rule failed
//! is written as proposed, and neither pins. Only what the post-image judge,
//! verify, the compiler or the tests refute is pinned. A site with no
//! candidate refuses as without the switch: that is the floor forcing
//! cannot move.
//!
//! `SLIP_FORCE_REFUTED` names a file of refuted sites, one per line:
//! `<absolute path>\t<lo>\t<hi>` (a pre-image byte range; `lo == hi` for an
//! insertion). A listed site is planned as without the switch, with its
//! refusal and its pins. `SLIP_FORCE_REPIN_ROUNDS=N` bounds the re-plans
//! after the first round (the judge's and verify's pins, the publication
//! gate's repairs; as without the switch when unset): once spent, the round's
//! image publishes as judged. `0` gives the forced image of one round.
//!
//! Every forced site carries a report `forced <class>` at its range, so the
//! accepted edit set says which sites it holds by force.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// The switch.
pub const ENV: &str = "SLIP_FORCE_PROPOSE";
/// The refuted sites' file.
pub const REFUTED_ENV: &str = "SLIP_FORCE_REFUTED";
/// The bound on the re-plans after the first round.
pub const REPIN_ROUNDS_ENV: &str = "SLIP_FORCE_REPIN_ROUNDS";
/// The prefix of a forced site's report.
pub const NOTE: &[u8] = b"forced ";
/// The prefix of the report, at a using-declaration's site, of a name RQ-24
/// declined through it (`shadow_declined`): the name's `<path>\t<lo>\t<hi>`
/// follows. Written only under the switch, for the run's count of the names
/// whose using-declaration's refusal was forced.
pub const SHADOW_USING: &[u8] = b"shadow_using ";

/// Whether forced proposals are on (`SLIP_FORCE_PROPOSE` set and not `0`).
pub fn propose() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os(ENV).is_some_and(|v| !v.is_empty() && v != "0"))
}

/// The report of a site forced past a refusal of `class`.
pub fn note(class: &str) -> Vec<u8> {
    let mut out = NOTE.to_vec();
    out.extend_from_slice(class.as_bytes());
    out
}

/// The class of a forced site's report, if `message` is one.
pub fn class_of(message: &[u8]) -> Option<&str> {
    std::str::from_utf8(message.strip_prefix(NOTE)?).ok()
}

/// The re-plans after the first round a forced run may take.
pub fn repin_rounds() -> Option<u64> {
    if !propose() {
        return None;
    }
    std::env::var(REPIN_ROUNDS_ENV).ok().and_then(|v| v.trim().parse().ok())
}

type Sites = BTreeMap<Vec<u8>, BTreeSet<(u64, u64)>>;

fn refuted_sites() -> &'static Sites {
    static SITES: OnceLock<Sites> = OnceLock::new();
    SITES.get_or_init(|| {
        let mut out = Sites::new();
        let Some(path) = std::env::var_os(REFUTED_ENV) else { return out };
        // A measurement switch: an unreadable or malformed file is a setup
        // error the operator must see, not a silent empty list.
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{REFUTED_ENV} {}: {e}", path.to_string_lossy()));
        for (i, line) in text.lines().enumerate() {
            let line = line.trim_end_matches('\r');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut fields = line.split('\t');
            let parsed = match (fields.next(), fields.next(), fields.next(), fields.next()) {
                (Some(file), Some(lo), Some(hi), None) => {
                    lo.parse::<u64>().ok().zip(hi.parse::<u64>().ok()).map(|r| (file, r))
                }
                _ => None,
            };
            let Some((file, (lo, hi))) = parsed.filter(|(_, (lo, hi))| lo <= hi) else {
                panic!(
                    "{REFUTED_ENV} {}: line {}: not <path>\\t<lo>\\t<hi>",
                    path.to_string_lossy(),
                    i + 1
                );
            };
            out.entry(file.as_bytes().to_vec()).or_default().insert((lo, hi));
        }
        out
    })
}

/// Whether forcing applies at `[lo, hi)` of the file at `path`: the switch
/// is on and the site is not one the judges refuted.
pub fn forces(path: &[u8], lo: u64, hi: u64) -> bool {
    propose() && !refuted_sites().get(path).is_some_and(|s| s.contains(&(lo, hi)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A forced site's report names its class, and nothing else is one.
    #[test]
    fn notes_round_trip() {
        assert_eq!(
            class_of(&note("spell_rejected:admit_names_other")),
            Some("spell_rejected:admit_names_other")
        );
        assert_eq!(class_of(b"stringized x"), None);
    }
}
