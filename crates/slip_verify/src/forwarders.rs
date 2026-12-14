//! Discharge forwarder obligations against this observer's strict pre-image.

use std::collections::BTreeMap;

use slip_model::Digest;
use slip_model::declared::{Forwarder, ForwarderEvidence, ForwarderRoute};
use slip_model::digests::{Digests, GroupClass};
use slip_model::formats::clip_message;
use slip_model::keys::Name;
use slip_model::verdict::{Finding, FindingKind};

/// One matched post-image using-declaration that Verify could not trust.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForwarderRefusal {
    pub forwarder: Forwarder,
    pub reason: &'static str,
}

/// A refusal keyed by the declared forwarder's identity on a Verify shard.
pub const REFUSED_COUNTER_PREFIX: &str = "verify.forwarders.refused.";
const OBSERVED: &str = "verify.forwarders.observed.";
const USE: &str = "verify.forwarders.use.";

/// One exact using-declaration in the accepted post parse.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ForwarderObservation {
    pub forwarder: Digest,
    /// Content hash of the subject path bytes.
    pub file: Digest,
    pub offset: u64,
    /// Sorted unique comparison keys of the declaration's actual shadow targets.
    pub targets: Vec<Digest>,
}

/// A route to a declared forwarder, in the same parse as its observation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ForwarderUse {
    pub forwarder: Digest,
    pub route: ForwarderRoute,
}

impl ForwarderObservation {
    pub fn counter_name(&self) -> String {
        use std::fmt::Write as _;
        let mut name = format!("{OBSERVED}{}.{}.{}", self.forwarder, self.file, self.offset);
        for target in &self.targets {
            write!(&mut name, ".{target}").expect("a String write cannot fail");
        }
        name
    }

    pub(crate) fn from_counter(name: &str) -> Option<Self> {
        let mut parts = name.strip_prefix(OBSERVED)?.split('.');
        let forwarder = Digest::from_hex(parts.next()?)?;
        let file = Digest::from_hex(parts.next()?)?;
        let offset = parts.next()?.parse().ok()?;
        let targets = parts.map(Digest::from_hex).collect::<Option<Vec<_>>>()?;
        (!targets.is_empty() && targets.windows(2).all(|pair| pair[0] < pair[1])).then_some(Self {
            forwarder,
            file,
            offset,
            targets,
        })
    }
}

impl ForwarderUse {
    pub fn counter_name(&self) -> String {
        use std::fmt::Write as _;
        let ForwarderRoute { file, lo, hi, specialization, holder, entity, chain } = &self.route;
        let spec = specialization.map_or_else(|| "written".to_owned(), |i| i.to_string());
        let holder = holder.map_or_else(|| "unknown".to_owned(), |key| key.to_string());
        let mut name = format!("{USE}{}.{file}.{lo}.{hi}.{spec}.{holder}.{entity}", self.forwarder);
        for link in chain {
            write!(&mut name, ".{link}").expect("a String write cannot fail");
        }
        name
    }

    pub(crate) fn from_counter(name: &str) -> Option<Self> {
        let mut parts = name.strip_prefix(USE)?.split('.');
        let forwarder = Digest::from_hex(parts.next()?)?;
        let file = Digest::from_hex(parts.next()?)?;
        let lo = parts.next()?.parse().ok()?;
        let hi = parts.next()?.parse().ok()?;
        let specialization = match parts.next()? {
            "written" => None,
            spec => Some(spec.parse().ok()?),
        };
        let holder = match parts.next()? {
            "unknown" => None,
            key => Some(Digest::from_hex(key)?),
        };
        let entity = Digest::from_hex(parts.next()?)?;
        let chain = parts.map(Digest::from_hex).collect::<Option<Vec<_>>>()?;
        (lo < hi && !chain.is_empty()).then_some(Self {
            forwarder,
            route: ForwarderRoute { file, lo, hi, specialization, holder, entity, chain },
        })
    }
}

/// A proposed projection is usable only if every using-declaration and
/// shadow unit is new, has a pre-image target, and brings no resident of
/// the migration destination.
pub fn check(pre: &Digests, evidence: &[ForwarderEvidence]) -> Vec<(ForwarderRefusal, Finding)> {
    let complete = pre.groups.iter().all(|group| group.units.is_some());
    let mut pre_keys = BTreeMap::new();
    for group in &pre.groups {
        for unit in group.units.iter().flatten() {
            pre_keys
                .entry(unit.key)
                .and_modify(|unique| *unique = false)
                .or_insert(group.class == GroupClass::Declared && !unit.is_indeterminate());
        }
    }
    evidence
        .iter()
        .filter_map(|row| {
            let checked = row.check.as_ref().err().copied().or_else(|| {
                let units = row.check.as_ref().ok()?;
                if !complete {
                    Some("pre-image unit coverage is incomplete")
                } else if row.offset.is_none() || row.file.is_empty() {
                    Some("using-declaration has no exact post-image location")
                } else if units
                    .added
                    .iter()
                    .chain(&units.unmapped)
                    .any(|key| pre_keys.contains_key(key))
                {
                    Some("using-declaration or shadow is present in the pre-image")
                } else if units.destination.iter().any(|key| pre_keys.contains_key(key)) {
                    Some("shadow targets a destination resident")
                } else if units.targets.iter().any(|key| pre_keys.get(key) != Some(&true)) {
                    Some("shadow target has no unique determinate pre-image unit")
                } else {
                    None
                }
            })?;
            let name = match &row.forwarder.name {
                Name::Identifier(bytes) | Name::LiteralOperator(bytes) => {
                    String::from_utf8_lossy(bytes).into_owned()
                }
                name => format!("{name:?}"),
            };
            let refusal = ForwarderRefusal { forwarder: row.forwarder.clone(), reason: checked };
            let finding = Finding {
                kind: row.unit.map_or(FindingKind::Indeterminate, |_| FindingKind::Added),
                key: row.unit,
                file: row.file.clone(),
                pre: None,
                post: None,
                name: clip_message(&format!("forwarder for {name}: {checked}")).to_owned(),
                location: None,
            };
            Some((refusal, finding))
        })
        .collect()
}
