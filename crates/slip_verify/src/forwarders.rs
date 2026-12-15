//! Discharge forwarder obligations against this observer's strict pre-image.

use std::collections::BTreeMap;

use slip_model::Digest;
use slip_model::declared::{
    Forwarder, ForwarderChain, ForwarderEvidence, ForwarderPoint, ForwarderReason, ForwarderRoute,
    ForwarderSite,
};
use slip_model::digests::{Digests, GroupClass};
use slip_model::formats::clip_message;
use slip_model::hash::content_digest;
use slip_model::keys::Name;
use slip_model::verdict::{Finding, FindingKind};

/// One matched post-image using-declaration that Verify could not trust.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForwarderRefusal {
    pub index: usize,
    pub forwarder: Forwarder,
    pub physical: Option<ForwarderRefutation>,
}

/// A refusal keyed by the declared forwarder's identity on a Verify shard.
pub const REFUSED_COUNTER_PREFIX: &str = "verify.forwarders.refused.";
const OBSERVED: &str = "verify.forwarders.observed.";
const USE: &str = "verify.forwarders.use.";
const REFUTATION: &str = "verify.forwarders.refutation.";
const CHAIN: &str = "verify.forwarders.chain.";
const SITE: &str = "verify.forwarders.site.";

/// An exact using-declaration that the reader observed and refuted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ForwarderRefutation {
    pub point: ForwarderPoint,
    pub reason: ForwarderReason,
}

/// Whether Kiln listed every route through one forwarder at an observed site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ForwarderSiteReceipt {
    pub point: ForwarderPoint,
    pub site: ForwarderSite,
    pub listed: bool,
}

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
    pub fn point(&self) -> ForwarderPoint {
        ForwarderPoint { forwarder: self.forwarder, file: self.file, offset: self.offset }
    }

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

fn write_point(point: ForwarderPoint) -> String {
    format!("{}.{}.{}", point.forwarder, point.file, point.offset)
}

fn read_point<'a>(parts: &mut impl Iterator<Item = &'a str>) -> Option<ForwarderPoint> {
    Some(ForwarderPoint {
        forwarder: Digest::from_hex(parts.next()?)?,
        file: Digest::from_hex(parts.next()?)?,
        offset: parts.next()?.parse().ok()?,
    })
}

impl ForwarderRefutation {
    pub fn counter_name(self) -> String {
        format!("{REFUTATION}{}.{}", write_point(self.point), self.reason.tag())
    }

    pub(crate) fn from_counter(name: &str) -> Option<Self> {
        let mut parts = name.strip_prefix(REFUTATION)?.split('.');
        let point = read_point(&mut parts)?;
        let reason = ForwarderReason::from_tag(parts.next()?)?;
        parts.next().is_none().then_some(Self { point, reason })
    }
}

impl ForwarderSiteReceipt {
    pub fn counter_name(self) -> String {
        let listed = if self.listed { "listed" } else { "unlisted" };
        let ForwarderSite { written, specialization } = self.site;
        let spec = specialization.map_or_else(|| "written".to_owned(), |i| i.to_string());
        format!("{SITE}{}.{written}.{spec}.{listed}", write_point(self.point))
    }

    pub(crate) fn from_counter(name: &str) -> Option<Self> {
        let mut parts = name.strip_prefix(SITE)?.split('.');
        let point = read_point(&mut parts)?;
        let written = parts.next()?.parse().ok()?;
        let specialization = match parts.next()? {
            "written" => None,
            spec => Some(spec.parse().ok()?),
        };
        let listed = match parts.next()? {
            "listed" => true,
            "unlisted" => false,
            _ => return None,
        };
        let site = ForwarderSite { written, specialization };
        parts.next().is_none().then_some(Self { point, site, listed })
    }
}

pub fn chain_counter(chain: &ForwarderChain) -> String {
    use std::fmt::Write as _;
    let mut name = format!("{CHAIN}{}", chain.entity);
    for &point in &chain.steps {
        write!(&mut name, ".{}", write_point(point)).expect("a String write cannot fail");
    }
    name
}

pub(crate) fn chain_from_counter(name: &str) -> Option<ForwarderChain> {
    let mut parts = name.strip_prefix(CHAIN)?.split('.').peekable();
    let entity = Digest::from_hex(parts.next()?)?;
    let mut steps = Vec::new();
    while parts.peek().is_some() {
        steps.push(read_point(&mut parts)?);
    }
    (!steps.is_empty()).then_some(ForwarderChain { entity, steps })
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
            pre_keys.entry(unit.key).and_modify(|unique| *unique = None).or_insert(
                (group.class == GroupClass::Declared && !unit.is_indeterminate())
                    .then_some(unit.digest),
            );
        }
    }
    evidence
        .iter()
        .enumerate()
        .filter_map(|(index, row)| {
            let checked = row.check.as_ref().err().copied().or_else(|| {
                let units = row.check.as_ref().ok()?;
                let reason = if !complete {
                    "pre-image unit coverage is incomplete"
                } else if row.offset.is_none() || row.file.is_empty() {
                    "using-declaration has no exact post-image location"
                } else if units
                    .statement_keys
                    .iter()
                    .chain(&units.required_new)
                    .any(|key| pre_keys.contains_key(key))
                    || units.shadow_keys.iter().flatten().any(|key| {
                        // A generated shadow may share its key with a
                        // retained V2 shadow. Check that unit below.
                        pre_keys.contains_key(key)
                            && !units.required_existing.iter().any(|(known, _)| known == key)
                    })
                {
                    "using-declaration or shadow is present in the pre-image"
                } else if units.destination.iter().any(|key| pre_keys.contains_key(key)) {
                    "shadow targets a destination resident"
                } else if units
                    .targets
                    .iter()
                    .any(|key| !matches!(pre_keys.get(key), Some(Some(_))))
                {
                    "shadow target has no unique determinate pre-image unit"
                } else if units
                    .required_existing
                    .iter()
                    .any(|(key, digest)| pre_keys.get(key) != Some(&Some(*digest)))
                {
                    "existing using-declaration or shadow has no identical pre-image unit"
                } else {
                    return None;
                };
                Some((ForwarderReason::OutsideMirror, reason))
            })?;
            let name = match &row.forwarder.name {
                Name::Identifier(bytes) | Name::LiteralOperator(bytes) => {
                    String::from_utf8_lossy(bytes).into_owned()
                }
                name => format!("{name:?}"),
            };
            let (reason, description) = checked;
            let physical = row.offset.map(|offset| ForwarderRefutation {
                point: ForwarderPoint {
                    forwarder: row.forwarder.id(),
                    file: content_digest(&row.file),
                    offset,
                },
                reason,
            });
            let refusal = ForwarderRefusal { index, forwarder: row.forwarder.clone(), physical };
            let finding = Finding {
                kind: row.unit.map_or(FindingKind::Indeterminate, |_| FindingKind::Added),
                key: row.unit,
                file: row.file.clone(),
                pre: None,
                post: None,
                name: clip_message(&format!("forwarder for {name}: {description}")).to_owned(),
                location: None,
            };
            Some((refusal, finding))
        })
        .collect()
}
