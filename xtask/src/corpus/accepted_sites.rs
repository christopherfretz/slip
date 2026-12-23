//! The findings Rule S accepted at declared sites (`spec/verify.md` §4.5),
//! read from the verify shards of the judged run (WP-562). The report lists
//! the waiver under the cause `declared_site` but not
//! `verify.sites.accepted`, so the waiver is checked against the shard that
//! the run record names.

use std::collections::BTreeMap;
use std::path::Path;

use slip_exec::store::{Access, Store};
use slip_model::json::Value;
use slip_model::{Digest, Phase, RunRecord, Shard};
use slip_verify::run::SITES_ACCEPTED_COUNTER;

/// The cause of the waivers Rule S writes in section 49.
pub const DECLARED_SITE: &str = "declared_site";

/// What one observer's verify shard says of Rule S.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AcceptedSites {
    /// `verify.sites.accepted`: each accepted finding once.
    pub findings: u64,
    /// The accepted findings by declared site. A finding that holds several
    /// sites counts under each, so the sum can exceed `findings`.
    pub places: BTreeMap<String, u64>,
}

impl AcceptedSites {
    fn of(shard: &Shard) -> Result<Self, String> {
        let section = shard.by_outcome.as_ref().ok_or("its verify shard waives nothing")?;
        let counter = shard.counters.iter().find(|c| c.name == SITES_ACCEPTED_COUNTER);
        Ok(Self {
            // Rule S leaves the counter out when it accepted nothing.
            findings: counter
                .ok_or_else(|| format!("its verify shard has no {SITES_ACCEPTED_COUNTER}"))?
                .value,
            places: section
                .waived
                .iter()
                .filter(|w| w.cause == DECLARED_SITE)
                .map(|w| (w.kind.clone(), w.keys))
                .collect(),
        })
    }
}

/// The verify shards one run record names. The store is opened only when a
/// row asks for one.
#[derive(Debug)]
pub struct VerifyShards<'a> {
    pub store: &'a Path,
    pub plan: Digest,
    pub round: u64,
    /// The shard of each observer's last attempt.
    pub last: BTreeMap<Digest, Option<Digest>>,
}

impl VerifyShards<'_> {
    /// # Errors
    ///
    /// The run record names no shard for the observer, the stored one is not
    /// that shard, or it has no outcome section.
    pub fn accepted_sites(&self, observer: &str) -> Result<AcceptedSites, String> {
        let id = Digest::from_hex(observer).ok_or("its observer is not an id")?;
        let named = self.last.get(&id).copied().flatten();
        let named = named.ok_or("the verify run record names no shard for it")?;
        let store = Store::open(self.store, Access::Shared)
            .map_err(|e| format!("cannot open the store of its verify shard: {e}"))?;
        let bytes = store
            .read_shard(&self.plan, Phase::Verify, self.round, &id)
            .map_err(|e| format!("cannot read its verify shard: {e}"))?
            .ok_or("its verify shard is not in the store")?;
        let (shard, content) = Shard::from_bytes_with_id(&bytes)
            .map_err(|e| format!("its verify shard is invalid: {e}"))?;
        if content != named {
            return Err("its verify shard is not the one the run record names".to_owned());
        }
        AcceptedSites::of(&shard)
    }
}

/// The shard of each observer's last attempt.
pub fn last_shards(run: &RunRecord) -> BTreeMap<Digest, Option<Digest>> {
    run.jobs.iter().map(|job| (job.observer, job.shard)).collect()
}

/// Checks that the `waived` entries of a row account for its `keys`. A finding
/// counts in one entry, or in one per declared site it holds, so the entries
/// can add up to more. [`waived_findings`] has read the row.
///
/// # Errors
///
/// The entries add up to fewer findings than the row waives.
pub fn check_covered(entry: &Value) -> Result<(), String> {
    let keys = |v: &Value| v.get("keys").and_then(Value::as_u64);
    let waives = keys(entry).ok_or("no count `keys`")?;
    let rows = entry.get("waived").and_then(Value::as_array).ok_or("no array `waived`")?;
    let covered = rows.iter().filter_map(keys).fold(0u64, u64::saturating_add);
    if covered < waives {
        return Err(format!("its `waived` entries cover {covered} of {waives} finding(s)"));
    }
    Ok(())
}

/// The findings of one `verified_by_outcome` row that Rule S accepted, 0
/// without a `declared_site` waiver. `accepted` reads the observer's shard
/// and is only called for a row with such a waiver.
///
/// # Errors
///
/// `waived` is absent or not the shape `spec/verify.md` §7.1 gives, or its
/// declared sites are not the ones the shard has.
pub fn waived_findings(
    entry: &Value,
    accepted: impl FnOnce() -> Result<AcceptedSites, String>,
) -> Result<u64, String> {
    let rows = match entry.get("waived") {
        None => return Err("no `waived`".to_owned()),
        Some(Value::Array(rows)) => rows,
        Some(_) => return Err("`waived` is not an array".to_owned()),
    };
    let mut listed = BTreeMap::new();
    for row in rows {
        let text = |k: &str| {
            row.get(k)
                .and_then(Value::as_str)
                .ok_or_else(|| format!("a `waived` entry has no text `{k}`"))
        };
        let (cause, kind) = (text("cause")?, text("kind")?);
        let keys = row
            .get("keys")
            .and_then(Value::as_u64)
            .ok_or("a `waived` entry has no count `keys`")?;
        if cause == DECLARED_SITE && listed.insert(kind, keys).is_some() {
            return Err(format!("the declared site {kind} is waived twice"));
        }
    }
    if listed.is_empty() {
        return Ok(0);
    }
    let accepted = accepted()?;
    for (&site, &keys) in &listed {
        match accepted.places.get(site) {
            None => return Err(format!("verify accepted nothing at the declared site {site}")),
            Some(&n) if n != keys => {
                return Err(format!(
                    "the declared site {site} waives {keys} finding(s) and verify accepted {n}"
                ));
            }
            Some(_) => {}
        }
    }
    if let Some(site) = accepted.places.keys().find(|site| !listed.contains_key(site.as_str())) {
        return Err(format!("the accepted declared site {site} is not in `waived`"));
    }
    // Every accepted finding holds a site and counts once at each it holds.
    let total = listed.values().fold(0u64, |n, &keys| n.saturating_add(keys));
    if total < accepted.findings || listed.values().any(|&n| n == 0 || n > accepted.findings) {
        return Err(format!(
            "the declared sites waive {total} finding(s) and {SITES_ACCEPTED_COUNTER} is {}",
            accepted.findings
        ));
    }
    Ok(accepted.findings)
}
