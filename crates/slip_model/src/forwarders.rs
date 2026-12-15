//! Definition-time ordinary lookups and the forwarders they plan at W1 cuts.

use std::collections::{BTreeMap, BTreeSet};

use crate::Digest;
use crate::designator::{Designator, DesignatorHow};
use crate::migrate::{
    FACT_KIND_FORWARDER_INTRODUCTIONS, FACT_KIND_LOOKUP_FORWARDERS, FACT_KIND_ORDINARY_LOOKUP,
    FactRow, HoldRow, LookupHoldsFact, RouteKind, UnitRef,
};
use crate::transform::is_file_path;
use crate::wire::{Decoder, Encoder, Error, ErrorKind};

/// Root extension carrying the run's forwarder mode and reinstated pairs.
pub const BASIS_EXT_FORWARDER_STATE: u64 = 34;
/// File extension carrying the forwarders planned at W1 cuts.
pub const BASIS_FILE_EXT_FORWARDERS: u64 = 43;

fn malformed(d: &Decoder<'_>, detail: &'static str) -> Error {
    Error::new(ErrorKind::Malformed, d.offset(), detail)
}

/// A function or import and the unit whose side needs to see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BridgePair {
    pub holder: Digest,
    pub candidate: Digest,
}

impl BridgePair {
    fn encode(self, e: &mut Encoder) {
        e.digest(&self.holder).digest(&self.candidate);
    }

    fn decode(d: &mut Decoder<'_>) -> Result<Self, Error> {
        let pair = Self { holder: d.digest()?, candidate: d.digest()? };
        if pair.holder == pair.candidate {
            return Err(malformed(d, "forwarder endpoints are equal"));
        }
        Ok(pair)
    }
}

/// The static or runtime reason a pair remains a tie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum BridgeLimit {
    LegacyFact = 1,
    UnnamedNamespace = 2,
    UsingDeclaration = 3,
    NotNamespaceFunction = 4,
    UsingDirective = 5,
    NoAnchor = 6,
    NotDeclaredBefore = 7,
    PostImage = 8,
    NoIntroduction = 9,
    NoSeam = 10,
    InlineNamespace = 11,
    DestinationResident = 12,
    NotFunction = 13,
    NamesNothing = 14,
    Conflict = 15,
    OutsideMirror = 16,
    Hidden = 17,
    MissingReceipt = 18,
}

impl BridgeLimit {
    pub const fn name(self) -> &'static str {
        match self {
            Self::LegacyFact => "legacy_fact",
            Self::UnnamedNamespace => "unnamed_namespace",
            Self::UsingDeclaration => "using_declaration",
            Self::NotNamespaceFunction => "not_namespace_function",
            Self::UsingDirective => "using_directive",
            Self::NoAnchor => "no_anchor",
            Self::NotDeclaredBefore => "not_declared_before",
            Self::PostImage => "post_image",
            Self::NoIntroduction => "no_introduction",
            Self::NoSeam => "no_seam",
            Self::InlineNamespace => "inline_namespace",
            Self::DestinationResident => "destination_resident",
            Self::NotFunction => "not_function",
            Self::NamesNothing => "names_nothing",
            Self::Conflict => "conflict",
            Self::OutsideMirror => "outside_mirror",
            Self::Hidden => "hidden",
            Self::MissingReceipt => "missing_receipt",
        }
    }

    fn decode(d: &Decoder<'_>, code: u8) -> Result<Self, Error> {
        match code {
            1 => Ok(Self::LegacyFact),
            2 => Ok(Self::UnnamedNamespace),
            3 => Ok(Self::UsingDeclaration),
            4 => Ok(Self::NotNamespaceFunction),
            5 => Ok(Self::UsingDirective),
            6 => Ok(Self::NoAnchor),
            7 => Ok(Self::NotDeclaredBefore),
            8 => Ok(Self::PostImage),
            9 => Ok(Self::NoIntroduction),
            10 => Ok(Self::NoSeam),
            11 => Ok(Self::InlineNamespace),
            12 => Ok(Self::DestinationResident),
            13 => Ok(Self::NotFunction),
            14 => Ok(Self::NamesNothing),
            15 => Ok(Self::Conflict),
            16 => Ok(Self::OutsideMirror),
            17 => Ok(Self::Hidden),
            18 => Ok(Self::MissingReceipt),
            _ => Err(malformed(d, "unknown ordinary bridge limit")),
        }
    }
}

fn named(target: &Designator) -> bool {
    target.how == DesignatorHow::Declared
        && !target.scope.is_empty()
        && target.scope.iter().all(|scope| !scope.unnamed)
}

/// One written incidence. A forwarder must serve every recorded site of its pair.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OrdinaryBridge {
    pub pair: BridgePair,
    pub site: u64,
    pub target: Result<Designator, BridgeLimit>,
}

/// Returns candidate pairs for namespace routes. A pair only admits a bridge
/// when the writer also certifies the corresponding lookup incidence.
pub fn hold_bridge_pairs(row: &HoldRow) -> impl Iterator<Item = BridgePair> + '_ {
    row.routes.iter().flat_map(|route| {
        let holders = match &route.kind {
            RouteKind::AdlNs { bringers } => bringers.as_slice(),
            RouteKind::OrdNs => row.holder.as_slice(),
            RouteKind::OrdUdir { .. } => &[],
        };
        holders.iter().filter_map(|holder| match (*holder, route.found) {
            (UnitRef::Keyed(holder), UnitRef::Keyed(candidate)) if holder != candidate => {
                Some(BridgePair { holder, candidate })
            }
            _ => None,
        })
    })
}

/// One promotable namespace route in the same observer as its kind-7 hold.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LookupBridge {
    pub pair: BridgePair,
    pub site: u64,
    pub target: Designator,
    /// Physical file and offset of a recorded point of instantiation.
    pub poi: Option<(Vec<u8>, u64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookupForwardersFact(pub Vec<LookupBridge>);

impl LookupForwardersFact {
    pub fn into_row(&self) -> FactRow {
        let mut e = Encoder::new();
        e.count(self.0.len());
        for bridge in &self.0 {
            bridge.pair.encode(&mut e);
            e.uv(bridge.site);
            bridge.target.encode(&mut e);
            e.u8(u8::from(bridge.poi.is_some()));
            if let Some((file, offset)) = &bridge.poi {
                e.bytes(file).uv(*offset);
            }
        }
        FactRow { kind: FACT_KIND_LOOKUP_FORWARDERS, payload: e.into_bytes() }
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let mut d = Decoder::new(bytes);
        let count = d.count()?;
        if count == 0 {
            return Err(malformed(&d, "empty lookup bridge ledger"));
        }
        let mut bridges = Vec::with_capacity(count.min(256));
        for _ in 0..count {
            let pair = BridgePair::decode(&mut d)?;
            let site = d.uv()?;
            let target = Designator::decode(&mut d)?;
            if !named(&target) {
                return Err(malformed(&d, "lookup bridge target is not named"));
            }
            let poi = match d.u8()? {
                0 => None,
                1 => {
                    let file = d.bytes()?;
                    if !is_file_path(file) {
                        return Err(malformed(&d, "invalid instantiation point file"));
                    }
                    Some((file.to_vec(), d.uv()?))
                }
                _ => return Err(malformed(&d, "invalid instantiation point")),
            };
            let bridge = LookupBridge { pair, site, target, poi };
            if bridges.last().is_some_and(|last| last >= &bridge) {
                return Err(malformed(&d, "lookup bridge ledger is not canonical"));
            }
            bridges.push(bridge);
        }
        d.finish()?;
        Ok(Self(bridges))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrdinaryLookupFact {
    pub holds: LookupHoldsFact,
    pub bridges: Vec<OrdinaryBridge>,
}

impl OrdinaryLookupFact {
    pub fn into_row(&self) -> FactRow {
        if self.bridges.is_empty() {
            return self.holds.into_ordinary_lookup_row();
        }
        let mut e = Encoder::new();
        // A legacy hold list starts with a positive count.
        e.u8(0).bytes(&self.holds.to_bytes()).count(self.bridges.len());
        for bridge in &self.bridges {
            bridge.pair.encode(&mut e);
            e.uv(bridge.site);
            match &bridge.target {
                Ok(target) => {
                    e.u8(0);
                    target.encode(&mut e);
                }
                Err(limit) => {
                    e.u8(*limit as u8);
                }
            }
        }
        FactRow { kind: FACT_KIND_ORDINARY_LOOKUP, payload: e.into_bytes() }
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.first() != Some(&0) {
            return LookupHoldsFact::from_ordinary_hold_bytes(bytes)
                .map(|holds| Self { holds, bridges: Vec::new() });
        }
        let mut d = Decoder::new(bytes);
        d.u8()?;
        let holds = LookupHoldsFact::from_ordinary_hold_bytes(d.bytes()?)?;
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(&d, "empty ordinary bridge ledger"));
        }
        let pairs: BTreeSet<_> = holds
            .rows
            .iter()
            .filter_map(|row| match (row.holder, row.routes[0].found) {
                (Some(UnitRef::Keyed(holder)), UnitRef::Keyed(candidate))
                    if holder != candidate =>
                {
                    Some(BridgePair { holder, candidate })
                }
                _ => None,
            })
            .collect();
        let mut bridges = Vec::with_capacity(n.min(256));
        let mut recorded = BTreeSet::new();
        for _ in 0..n {
            let pair = BridgePair::decode(&mut d)?;
            let site = d.uv()?;
            let code = d.u8()?;
            let target = if code == 0 {
                let target = Designator::decode(&mut d)?;
                if !named(&target) {
                    return Err(malformed(&d, "ordinary bridge target is not named"));
                }
                Ok(target)
            } else {
                let limit = BridgeLimit::decode(&d, code)?;
                if limit >= BridgeLimit::NoAnchor && limit != BridgeLimit::InlineNamespace {
                    return Err(malformed(&d, "runtime limit in ordinary lookup facts"));
                }
                Err(limit)
            };
            let bridge = OrdinaryBridge { pair, site, target };
            if !pairs.contains(&pair) || bridges.last().is_some_and(|last| last >= &bridge) {
                return Err(malformed(&d, "ordinary bridge does not match the canonical holds"));
            }
            recorded.insert(pair);
            bridges.push(bridge);
        }
        if recorded != pairs {
            return Err(malformed(&d, "ordinary bridge ledger omits a keyed pair"));
        }
        d.finish()?;
        Ok(Self { holds, bridges })
    }
}

/// A Kiln-proven, directly written member introduction in the fact's file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Introduction {
    pub key: Digest,
    pub opening: u64,
    pub lo: u64,
    pub hi: u64,
}

/// Static name-wide limits observed in the original namespace.
/// The scope of a destination limit is mapped back to the original path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NameLimit {
    NotFunction,
    DestinationResident,
}

/// First member introductions and name-wide restrictions from a survey.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IntroductionsFact {
    pub members: Vec<Introduction>,
    pub limits: Vec<(Designator, NameLimit)>,
}

impl IntroductionsFact {
    pub fn into_row(&self) -> FactRow {
        let mut e = Encoder::new();
        e.count(self.members.len());
        for member in &self.members {
            e.digest(&member.key).uv(member.opening).uv(member.lo).uv(member.hi);
        }
        e.count(self.limits.len());
        for (name, limit) in &self.limits {
            name.encode(&mut e);
            e.u8(match limit {
                NameLimit::NotFunction => 0,
                NameLimit::DestinationResident => 1,
            });
        }
        FactRow { kind: FACT_KIND_FORWARDER_INTRODUCTIONS, payload: e.into_bytes() }
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let mut d = Decoder::new(bytes);
        let count = d.count()?;
        let mut members = Vec::with_capacity(count.min(256));
        for _ in 0..count {
            let row = Introduction { key: d.digest()?, opening: d.uv()?, lo: d.uv()?, hi: d.uv()? };
            if row.opening >= row.lo
                || row.lo >= row.hi
                || members.last().is_some_and(|last| *last >= row)
            {
                return Err(malformed(&d, "invalid or unsorted forwarder introduction"));
            }
            members.push(row);
        }
        let count = d.count()?;
        let mut limits = Vec::with_capacity(count.min(256));
        for _ in 0..count {
            let name = Designator::decode(&mut d)?;
            let limit = match d.u8()? {
                0 => NameLimit::NotFunction,
                1 => NameLimit::DestinationResident,
                _ => return Err(malformed(&d, "invalid forwarder name limit")),
            };
            let row = (name, limit);
            if !named(&row.0) || limits.last().is_some_and(|last| *last >= row) {
                return Err(malformed(&d, "invalid or unsorted forwarder name limit"));
            }
            limits.push(row);
        }
        d.finish()?;
        Ok(Self { members, limits })
    }
}

/// Presence selects D-2a. Pairs are sorted by their endpoints and keep the
/// first reason they were reinstated.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForwarderState {
    pub reinstated: Vec<(BridgePair, BridgeLimit)>,
}

impl ForwarderState {
    /// Return how many new pairs were reinstated, retaining the first reason.
    pub fn reinstate(
        &mut self,
        refused: impl IntoIterator<Item = (BridgePair, BridgeLimit)>,
    ) -> usize {
        let mut old: BTreeMap<_, _> = self.reinstated.iter().copied().collect();
        let before = old.len();
        for (pair, reason) in refused {
            old.entry(pair).or_insert(reason);
        }
        let growth = old.len() - before;
        self.reinstated = old.into_iter().collect();
        growth
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut e = Encoder::new();
        e.count(self.reinstated.len());
        for (pair, limit) in &self.reinstated {
            pair.encode(&mut e);
            e.u8(*limit as u8);
        }
        e.into_bytes()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let mut d = Decoder::new(bytes);
        let n = d.count()?;
        let mut reinstated = Vec::with_capacity(n.min(256));
        for _ in 0..n {
            let pair = BridgePair::decode(&mut d)?;
            let code = d.u8()?;
            let limit = BridgeLimit::decode(&d, code)?;
            if limit < BridgeLimit::NoAnchor
                || reinstated.last().is_some_and(|&(previous, _)| previous >= pair)
            {
                return Err(malformed(&d, "invalid reinstated forwarder pair"));
            }
            reinstated.push((pair, limit));
        }
        d.finish()?;
        Ok(Self { reinstated })
    }
}

/// Which W1 half gets the declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ForwarderHalf {
    Lead,
    Trail,
    EndOld,
    EndNew,
    NextOld,
    NextNew,
}

impl ForwarderHalf {
    pub const fn name(self) -> &'static str {
        match self {
            Self::EndOld | Self::EndNew => "A-next-end",
            Self::Lead | Self::Trail | Self::NextOld | Self::NextNew => "A-next",
        }
    }

    pub const fn into_old(self) -> bool {
        matches!(self, Self::Lead | Self::EndOld | Self::NextOld)
    }

    pub const fn at_end(self) -> bool {
        matches!(self, Self::EndOld | Self::EndNew)
    }

    pub const fn is_trailing(self) -> bool {
        matches!(self, Self::Trail | Self::NextNew)
    }

    const fn code(self) -> u8 {
        match self {
            Self::Lead => 0,
            Self::Trail => 1,
            Self::EndOld => 2,
            Self::EndNew => 3,
            Self::NextOld => 4,
            Self::NextNew => 5,
        }
    }
}

/// A pre-image site served by a forwarder.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BridgeUse {
    pub file: Vec<u8>,
    pub site: u64,
    pub pair: BridgePair,
}

/// A forwarder in a file basis part. The designator names the original namespace.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Forwarder {
    pub opening: u64,
    pub at: u64,
    pub half: ForwarderHalf,
    pub target: Designator,
    pub uses: Vec<BridgeUse>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileForwarders {
    pub entries: Vec<Forwarder>,
}

impl FileForwarders {
    pub fn into_row(&self) -> FactRow {
        let mut e = Encoder::new();
        e.count(self.entries.len());
        for entry in &self.entries {
            e.uv(entry.opening).uv(entry.at).u8(entry.half.code());
            entry.target.encode(&mut e);
            e.count(entry.uses.len());
            for usage in &entry.uses {
                e.bytes(&usage.file).uv(usage.site);
                usage.pair.encode(&mut e);
            }
        }
        FactRow { kind: BASIS_FILE_EXT_FORWARDERS, payload: e.into_bytes() }
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let mut d = Decoder::new(bytes);
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(&d, "empty file forwarder section"));
        }
        let mut entries = Vec::with_capacity(n.min(256));
        for _ in 0..n {
            let opening = d.uv()?;
            let at = d.uv()?;
            let half = match d.u8()? {
                0 => ForwarderHalf::Lead,
                1 => ForwarderHalf::Trail,
                2 => ForwarderHalf::EndOld,
                3 => ForwarderHalf::EndNew,
                4 => ForwarderHalf::NextOld,
                5 => ForwarderHalf::NextNew,
                _ => return Err(malformed(&d, "unknown W1 forwarder half")),
            };
            let target = Designator::decode(&mut d)?;
            if !named(&target) || at <= opening {
                return Err(malformed(&d, "invalid W1 forwarder target or range"));
            }
            let uses_count = d.count()?;
            if uses_count == 0 {
                return Err(malformed(&d, "forwarder has no served sites"));
            }
            let mut uses = Vec::with_capacity(uses_count.min(256));
            for _ in 0..uses_count {
                let file = d.bytes()?.to_vec();
                let site = d.uv()?;
                let pair = BridgePair::decode(&mut d)?;
                let usage = BridgeUse { file, site, pair };
                if !is_file_path(&usage.file) || uses.last().is_some_and(|last| last >= &usage) {
                    return Err(malformed(&d, "invalid or unsorted forwarder use"));
                }
                uses.push(usage);
            }
            let key = (opening, at, half, &target);
            if entries.last().is_some_and(|last: &Forwarder| {
                (last.opening, last.at, last.half, &last.target) >= key
            }) {
                return Err(malformed(&d, "forwarders are not in canonical order"));
            }
            entries.push(Forwarder { opening, at, half, target, uses });
        }
        d.finish()?;
        Ok(Self { entries })
    }
}

/// The exact post-image paths of the two counterpart namespaces.
#[derive(Debug)]
pub struct ForwarderPaths<'a> {
    pub scope: Vec<&'a [u8]>,
    pub qualifier: Vec<&'a [u8]>,
}

impl<'a> ForwarderPaths<'a> {
    /// Both namespaces exist in the emitted block and use exact, unmapped keys.
    pub fn keys(&self) -> Option<(Digest, Digest)> {
        use crate::keys::Parent;
        use crate::migrate::namespace_parent;
        let key =
            |path: &[&[u8]]| namespace_parent(&path.iter().map(|p| p.to_vec()).collect::<Vec<_>>());
        match (key(&self.scope), key(&self.qualifier)) {
            (Parent::Unit(scope), Parent::Unit(qualifier)) => Some((scope, qualifier)),
            _ => None,
        }
    }

    pub fn new(
        original: &[&'a [u8]],
        rule: &'a crate::migrate::MigrateRule,
        half: ForwarderHalf,
    ) -> Result<Self, String> {
        if original.len() < rule.from.len()
            || !original.iter().zip(&rule.from).all(|(component, root)| *component == root)
        {
            return Err("forwarder target is outside the original namespace".to_owned());
        }
        let moved: Vec<_> = rule
            .to
            .iter()
            .map(Vec::as_slice)
            .chain(original[rule.from.len()..].iter().copied())
            .collect();
        let old = original.to_vec();
        let (scope, qualifier) = if half.into_old() { (old, moved) } else { (moved, old) };
        Ok(Self { scope, qualifier })
    }
}

#[cfg(test)]
mod tests {
    use crate::migrate::{HoldClass, HoldRoute, HoldRow, RouteKind};

    use super::*;

    const PAIR: BridgePair = BridgePair { holder: Digest([1; 32]), candidate: Digest([2; 32]) };

    #[test]
    fn kind_35_codec_preserves_legacy_requirements_and_all_sites() {
        let holds = LookupHoldsFact::from_rows(vec![HoldRow {
            site: 10,
            class: HoldClass::HDep,
            holder: Some(UnitRef::Keyed(PAIR.holder)),
            routes: vec![HoldRoute {
                found: UnitRef::Keyed(PAIR.candidate),
                kind: RouteKind::OrdNs,
            }],
        }])
        .unwrap();
        let legacy = holds.into_ordinary_lookup_row();
        let from_legacy = OrdinaryLookupFact::from_bytes(&legacy.payload).unwrap();
        assert_eq!(from_legacy.holds, holds);
        assert!(from_legacy.bridges.is_empty());

        let decorated = OrdinaryLookupFact {
            holds: holds.clone(),
            bridges: [10, 32]
                .into_iter()
                .map(|site| OrdinaryBridge {
                    pair: PAIR,
                    site,
                    target: Err(BridgeLimit::UsingDeclaration),
                })
                .collect(),
        };
        let encoded = decorated.into_row();
        assert_eq!(OrdinaryLookupFact::from_bytes(&encoded.payload).unwrap(), decorated);
        assert_eq!(LookupHoldsFact::from_ordinary_lookup_bytes(&encoded.payload).unwrap(), holds);
    }

    #[test]
    fn reinstated_pairs_round_trip_and_keep_the_first_failure() {
        let mut state = ForwarderState::default();
        assert_eq!(state.reinstate([(PAIR, BridgeLimit::NoAnchor)]), 1);
        assert_eq!(state.reinstate([(PAIR, BridgeLimit::PostImage)]), 0);
        assert_eq!(state.reinstated, [(PAIR, BridgeLimit::NoAnchor)]);
        assert_eq!(ForwarderState::from_bytes(&state.to_bytes()).unwrap(), state);
    }
}
