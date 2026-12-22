//! The ladder pass records two different graphs. Only shared text and the
//! language's required same-side links propagate a stay. A lookup is an
//! alternative for the judge at its recorded site, never an edge of that graph.

use super::{BlockAcc, EntityInfo, choose_row_repair, row_is_alive};
use crate::ladder::Range;
use slip_model::Digest;
use slip_model::designator::Designator;
use slip_model::edits::TokenRange;
use slip_model::migrate::{BarrierKind, HoldClass, HoldRow, ReadingFact};
use std::collections::{BTreeMap, BTreeSet};

mod family;

type ByExtent<T> = BTreeMap<Vec<u8>, BTreeMap<(u64, u64), T>>;
type DirectiveRoutes = BTreeMap<Digest, BTreeSet<(Vec<u8>, u64)>>;
type Links = BTreeMap<Digest, BTreeSet<Digest>>;

/// Kiln's exact lexical openings at a particular using-directive in one reader.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Nominee {
    pub token_end: u64,
    pub skip: String,
    pub inline: Vec<bool>,
    pub expansion: Option<(Vec<u8>, u64)>,
    pub members: Option<BTreeSet<Digest>>,
    /// File-written outermost lexical opening, or the using token at file scope.
    pub file_anchor: Option<(u64, u64)>,
}

/// Intersect evidence while each observation still belongs to one exact
/// use. A later reader cannot make a hidden declaration visible to an
/// earlier reader, even if both instantiate the same physical source.
#[derive(Clone, Debug, Default)]
pub struct AliasVisibility {
    pub local: Option<Range>,
    pub closes: BTreeSet<Range>,
}

impl AliasVisibility {
    fn intersect(&mut self, other: &Self) {
        if self.local != other.local {
            self.local = None;
        }
        self.closes.retain(|close| other.closes.contains(close));
    }
}

#[derive(Clone, Debug, Default)]
pub struct Physical {
    pub bodies: super::Bodies,
    /// File-written root openings, distinct from ordinary references to
    /// the same subjects. Used to join a primary to a body specialisation.
    pub root_names: BTreeSet<Range>,
    links: Links,
    edge_kinds: BTreeMap<(Digest, Digest), &'static str>,
    /// Owned declarations grouped by the physical root whose name (or
    /// leading cut) moves them. A refused opening remains in this inventory.
    pub roots: BTreeMap<Vec<u8>, Vec<DeclarationRoot>>,
    /// Units with a file-scope qualified declaration outside any root.
    pub outside: BTreeMap<Vec<u8>, BTreeSet<Digest>>,
    reaches: Vec<(Vec<u8>, HoldRow)>,
    labels: BTreeMap<Digest, String>,
    written: ByExtent<BTreeSet<Digest>>,
    /// Name tokens of owned, file-written tags. Only a judge diagnostic
    /// on the token can turn one into a new comparison site.
    pub tags: ByExtent<BTreeSet<Digest>>,
    /// Each using-directive extent maps to its nomination and content key.
    pub directives: ByExtent<BTreeSet<(u64, u64, Digest, bool)>>,
    /// Pre-image lookup paths by physical use and observing reader.
    pub directive_routes: BTreeMap<Range, DirectiveRoutes>,
    pub anchors: ByExtent<Option<(u64, u64)>>,
    pub declarations: BTreeMap<Vec<u8>, Vec<Written>>,
    /// Namespace lookups by exact pre-image claim extent. The name
    /// can differ from its moving unit, e.g. an unscoped enumerator.
    pub old_components: BTreeMap<Range, BTreeSet<(u64, u64)>>,
    pub enumerators: BTreeMap<Digest, Designator>,
    pub old_names: ByExtent<BTreeSet<(Digest, Digest)>>,
    /// Readers with a selected old-namespace route at this exact extent.
    /// Keep this separate from the cross-reader agreement on the target.
    pub old_readers: ByExtent<BTreeSet<Digest>>,
    pub alias_visibility: BTreeMap<Range, AliasVisibility>,
    pub require_visible_alias: bool,
    pub alias_skips: ByExtent<BTreeSet<String>>,
    pub aliases_disabled: bool,
    pub anchors_disabled: bool,
    pub nominees: ByExtent<BTreeMap<Digest, BTreeSet<Nominee>>>,
    /// Root closing tokens usable even for declarations in nested namespaces.
    pub root_closes: BTreeMap<Vec<u8>, BTreeMap<u64, (u64, u64)>>,
    pub names: BTreeMap<Digest, (Vec<Vec<u8>>, Designator)>,
    pub lookups: BTreeMap<Vec<u8>, BTreeMap<u64, Vec<HoldRow>>>,
}

/// One member extent, regardless of observer count or template expansion
/// multiplicity. The closing brace is an insertion anchor only for a simple,
/// file-written root opening.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Written {
    pub lo: u64,
    pub hi: u64,
    pub keys: BTreeSet<Digest>,
    pub root_name: Option<(u64, u64)>,
    pub root_close: Option<(u64, u64)>,
}

#[derive(Clone, Debug)]
pub struct DeclarationRoot {
    pub open: u64,
    pub end: u64,
    /// Kiln's name ranges, or the empty interval of a leading macro cut.
    pub sites: BTreeSet<(u64, u64)>,
    pub units: BTreeSet<Digest>,
}

impl Physical {
    /// Name in the survey inventory, including a mover held by the judge.
    pub fn label(&self, key: &Digest) -> Option<&str> {
        self.labels.get(key).map(String::as_str)
    }

    pub(super) fn record_links(
        &mut self,
        entities: &BTreeMap<Digest, EntityInfo>,
        links: &Links,
        shared: &BTreeSet<(Digest, Digest)>,
        friends: &std::collections::HashSet<(Digest, Digest)>,
    ) {
        for (&a, bs) in links {
            for &b in bs {
                use slip_model::designator::DesignatorHow;
                use slip_model::keys::KeyKind;
                self.tie(a, b);
                let pair = super::unordered_link(a, b);
                let how =
                    |key| entities.get(key).and_then(|e| e.designator.as_ref()).map(|d| d.how);
                let kind_of = |key| entities.get(key).map(|e| e.kind);
                let kind = if friends.contains(&pair) {
                    "friend_first"
                } else if shared.contains(&pair) {
                    "shared_text"
                } else if kind_of(&b) == Some(KeyKind::DeductionGuide) {
                    "guide"
                } else if [how(&a), how(&b)].contains(&Some(DesignatorHow::BlockFirst)) {
                    "block_scope"
                } else if [how(&a), how(&b)].contains(&Some(DesignatorHow::FriendFirst)) {
                    "friend_first"
                } else if kind_of(&b) == Some(KeyKind::ExplicitInstantiation)
                    || (kind_of(&a) == Some(KeyKind::PartialSpecialisation)
                        && matches!(
                            kind_of(&b),
                            Some(KeyKind::ClassTemplate | KeyKind::VariableTemplate)
                        ))
                {
                    // An explicit instantiation is its primary's unit. When
                    // Kiln also records the partial it came from, that link
                    // runs from the partial back to the primary.
                    "explicit_instantiation"
                } else if matches!(
                    kind_of(&b),
                    Some(KeyKind::Specialisation | KeyKind::PartialSpecialisation)
                ) {
                    "primary_specialization"
                } else {
                    "other"
                };
                // The forward specialization and reverse instantiation
                // share a pair. Preserve the more specific cause in either
                // digest order.
                if self.edge_kinds.get(&pair) != Some(&"explicit_instantiation") {
                    self.edge_kinds.insert(pair, kind);
                }
            }
        }
    }

    pub(super) fn record(
        &mut self,
        options: &super::FoldOptions,
        writable: &super::macro_openings::Decisions,
        blocks: &BTreeMap<Vec<u8>, BTreeMap<u64, BlockAcc>>,
        readings: &BTreeMap<Vec<u8>, Vec<(ReadingFact, u32)>>,
        entities: &BTreeMap<Digest, EntityInfo>,
        holds: &[(Vec<u8>, HoldRow)],
    ) -> BTreeMap<Digest, (Vec<u8>, u64)> {
        let rule = &options.rule;
        for (&key, info) in entities {
            self.labels.insert(key, info.name.clone());
            if let Some(d) = &info.designator {
                self.names.insert(key, (info.namespace_path.clone(), d.clone()));
            }
        }
        for (file, row) in holds {
            if row.class == HoldClass::HReach {
                self.reaches.push((file.clone(), row.clone()));
            } else {
                self.lookups
                    .entry(file.clone())
                    .or_default()
                    .entry(row.site)
                    .or_default()
                    .push(row.clone());
            }
        }
        let mut unwritable = BTreeMap::new();
        for (file, openings) in blocks {
            let mut spans = BTreeMap::new();
            let mut macros = BTreeSet::new();
            let mut names = BTreeMap::new();
            for (rf, _) in readings.get(file).into_iter().flatten() {
                for role in rf.instances.iter().flat_map(|i| &i.roles) {
                    if role.spelled && rf.path_of(role) == rule.from {
                        names.insert(role.open, role.name);
                    }
                    if !role.spelled && rf.path_of(role) == rule.from {
                        macros.insert(role.open);
                    }
                }
            }
            for &(lo, hi) in names.values().flatten() {
                self.root_names.insert(Range { path: file.clone(), lo, hi });
            }
            for (&open, b) in openings {
                if !b.views.iter().any(|(path, _)| path.starts_with(&rule.from)) {
                    continue;
                }
                // The root name (including a macro spelling of the first
                // component of namespace a::b) cannot be rewritten. This
                // concerns this opening and its descendants only. Reopenings
                // elsewhere share no text and can still move.
                let root = b.views.iter().any(|(path, inc)| path == &rule.from && !inc);
                let can_cut = options.wraps == super::Wraps::Wired
                    && rule.from.len() == 1
                    && rule.to.len() == 1
                    && writable.cause(file, open) == "rename_projection"
                    && openings.range(open..b.close_offset).any(|(_, inner)| {
                        inner.members.iter().any(|m| open < m.lo && m.lo < b.body_hi)
                    });
                if !can_cut
                    && !self.bodies.writes(file, open)
                    && (macros.contains(&open)
                        || (root && (open == b.body_lo || b.body_hi == b.close_offset)))
                {
                    for (_, inner) in openings.range(open..b.close_offset) {
                        for m in &inner.members {
                            unwritable.entry(m.key).or_insert_with(|| (file.clone(), open));
                        }
                    }
                }
                let anchor = (root
                    && options.ownership.is_owned(file)
                    && b.views.len() == 1
                    && !b.bounds_conflict
                    && b.body_hi < b.close_offset
                    && !macros.contains(&open))
                .then_some((b.body_hi, b.close_offset));
                if let Some(pair) = anchor {
                    self.root_closes.entry(file.clone()).or_default().insert(open, pair);
                }
                for m in &b.members {
                    if b.barriers
                        .iter()
                        .any(|v| v.kind == BarrierKind::Include && v.lo == m.lo && v.hi == m.hi)
                    {
                        continue;
                    }
                    let row = spans.entry((m.lo, m.hi)).or_insert_with(|| Written {
                        lo: m.lo,
                        hi: m.hi,
                        keys: BTreeSet::new(),
                        root_close: anchor,
                        root_name: anchor.and_then(|_| names.get(&open).copied().flatten()),
                    });
                    if row.root_close != anchor {
                        row.root_close = None;
                        row.root_name = None;
                    }
                    row.keys.insert(m.key);
                }
            }
            self.declarations.insert(file.clone(), spans.into_values().collect());
        }
        unwritable
    }

    /// Potential calls outside the compilation database supply no repair.
    pub fn reach_lost(&self, stays: &dyn Fn(&Digest) -> bool) -> Vec<super::AdlReachLost> {
        super::collect_reach(
            &self.reaches,
            stays,
            &|k| self.labels.get(k).cloned().unwrap_or_default(),
            true,
        )
    }

    /// Record the same-side constraint of a primary and its dependent.
    pub fn tie(&mut self, primary: Digest, dependent: Digest) {
        self.links.entry(primary).or_default().insert(dependent);
        self.links.entry(dependent).or_default().insert(primary);
    }

    /// One shortest path to every indirect key. The graph and its
    /// traversal are independent of the proposed repair order.
    pub fn closure_edges(
        &self,
        roots: &BTreeSet<Digest>,
    ) -> BTreeMap<Digest, (Digest, &'static str)> {
        let mut edges = BTreeMap::new();
        let mut todo: std::collections::VecDeque<_> = roots.iter().copied().collect();
        let mut seen = roots.clone();
        while let Some(from) = todo.pop_front() {
            for &to in self.links.get(&from).into_iter().flatten() {
                if seen.insert(to) {
                    let kind = self
                        .edge_kinds
                        .get(&super::unordered_link(from, to))
                        .copied()
                        .unwrap_or("other");
                    edges.insert(to, (from, kind));
                    todo.push_back(to);
                }
            }
        }
        edges
    }

    /// Close a single judge repair without consulting any other site's ties.
    pub fn close(&self, roots: impl IntoIterator<Item = Digest>) -> BTreeSet<Digest> {
        let mut todo: Vec<_> = roots.into_iter().collect();
        let mut seen = BTreeSet::new();
        while let Some(key) = todo.pop() {
            if seen.insert(key) {
                todo.extend(self.links.get(&key).into_iter().flatten().copied());
            }
        }
        seen
    }

    /// No guess by name or by file. Only the lookup rows inside this
    /// refuted range may supply a route, and a live row needs no repair.
    pub fn broken<'a>(
        &'a self,
        path: &[u8],
        lo: u64,
        hi: u64,
        stays: &'a dyn Fn(&Digest) -> bool,
    ) -> impl Iterator<Item = &'a HoldRow> {
        self.lookups
            .get(path)
            .into_iter()
            .flat_map(move |rows| rows.range(lo..hi))
            .flat_map(|(_, rows)| rows)
            .filter(move |row| !row_is_alive(row, stays))
    }

    pub fn co_location(
        &self,
        path: &[u8],
        lo: u64,
        hi: u64,
        stays: &dyn Fn(&Digest) -> bool,
    ) -> Option<Vec<Digest>> {
        self.broken(path, lo, hi, stays)
            .filter_map(|row| choose_row_repair(row, stays))
            .min_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)))
    }

    /// The smallest recorded broken route or split overload family
    /// involving a subject of this site. Never compare printed names.
    pub fn smallest_tie(
        &self,
        path: &[u8],
        lo: u64,
        hi: u64,
        subjects: &BTreeSet<Digest>,
        stays: &dyn Fn(&Digest) -> bool,
    ) -> Option<Vec<Digest>> {
        let families = subjects.iter().filter_map(|key| {
            let (ns, name) = self.names.get(key)?;
            if name.scope.iter().any(|s| s.unnamed) {
                return None;
            }
            let mut split = false;
            let mut moving = Vec::new();
            for (other, (other_ns, d)) in &self.names {
                if ns == other_ns && d.scope == name.scope && d.name == name.name {
                    if stays(other) {
                        split = true;
                    } else {
                        moving.push(*other);
                    }
                }
            }
            (split && !moving.is_empty()).then_some(moving)
        });
        self.co_location(path, lo, hi, stays)
            .into_iter()
            .chain(families)
            .min_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)))
    }

    /// Merge identical extents across observers. Conflicting anchors
    /// make the declaration unavailable as an insertion target.
    pub fn add_written(&mut self, bytes: &[u8]) -> Result<(), slip_model::wire::Error> {
        self.add_reader_written(bytes, Digest([0; 32]))
    }

    pub fn add_reader_written(
        &mut self,
        bytes: &[u8],
        reader: Digest,
    ) -> Result<(), slip_model::wire::Error> {
        let mut d = slip_model::wire::Decoder::new(bytes);
        for _ in 0..d.count()? {
            let path = d.bytes()?;
            let span = (d.uv()?, d.uv()?);
            let pair = (d.uv()?, d.uv()?);
            let anchors = (pair != (0, 0)).then_some(pair);
            if d.bool()? {
                let key = d.digest()?;
                let tag = (d.uv()?, d.uv()?);
                if tag != (0, 0) {
                    self.tags.entry(path.to_vec()).or_default().entry(tag).or_default().insert(key);
                }
                self.written.entry(path.to_vec()).or_default().entry(span).or_default().insert(key);
            }
            self.anchors
                .entry(path.to_vec())
                .or_default()
                .entry(span)
                .and_modify(|old| {
                    if *old != anchors {
                        *old = None;
                    }
                })
                .or_insert(anchors);
        }
        if d.remaining() != 0 {
            for _ in 0..d.count()? {
                let path = d.bytes()?.to_vec();
                let extent = (d.uv()?, d.uv()?);
                self.directives.entry(path).or_default().entry(extent).or_default().insert((
                    d.uv()?,
                    d.uv()?,
                    d.digest()?,
                    d.bool()?,
                ));
            }
        }
        if d.remaining() != 0 {
            for _ in 0..d.count()? {
                let path = d.bytes()?.to_vec();
                let extent = (d.uv()?, d.uv()?);
                let token_end = d.uv()?;
                let skip = d.str()?.to_owned();
                let inline = (0..d.count()?).map(|_| d.bool()).collect::<Result<_, _>>()?;
                let expansion = if d.bool()? { Some((d.bytes()?.to_vec(), d.uv()?)) } else { None };
                let file_anchor = if d.bool()? { Some((d.uv()?, d.uv()?)) } else { None };
                let members = if d.bool()? {
                    Some((0..d.count()?).map(|_| d.digest()).collect::<Result<_, _>>()?)
                } else {
                    None
                };
                self.nominees
                    .entry(path)
                    .or_default()
                    .entry(extent)
                    .or_default()
                    .entry(reader)
                    .or_default()
                    .insert(Nominee { token_end, skip, inline, expansion, members, file_anchor });
            }
        }
        if d.remaining() != 0 {
            for _ in 0..d.count()? {
                let path = d.bytes()?.to_vec();
                let extent = (d.uv()?, d.uv()?);
                if !d.bool()? {
                    self.alias_skips
                        .entry(path)
                        .or_default()
                        .entry(extent)
                        .or_default()
                        .insert(d.str()?.to_owned());
                    continue;
                }
                let (entity, unit) = (d.digest()?, d.digest()?);
                for _ in 0..d.count()? {
                    let range = Range { path: path.clone(), lo: extent.0, hi: extent.1 };
                    self.old_components.entry(range).or_default().insert((d.uv()?, d.uv()?));
                }
                if d.bool()? {
                    self.enumerators.insert(entity, Designator::decode(&mut d)?);
                }
                let local = d.bool()?;
                let count = d.count()?;
                let mut token = || -> Result<Range, slip_model::wire::Error> {
                    Ok(Range { path: d.bytes()?.to_vec(), lo: d.uv()?, hi: d.uv()? })
                };
                let cuts = AliasVisibility {
                    local: local.then(&mut token).transpose()?,
                    closes: (0..count).map(|_| token()).collect::<Result<_, _>>()?,
                };
                let at = Range { path: path.clone(), lo: extent.0, hi: extent.1 };
                self.alias_visibility
                    .entry(at)
                    .and_modify(|old| old.intersect(&cuts))
                    .or_insert(cuts);
                self.old_readers
                    .entry(path.clone())
                    .or_default()
                    .entry(extent)
                    .or_default()
                    .insert(reader);
                self.old_names
                    .entry(path)
                    .or_default()
                    .entry(extent)
                    .or_default()
                    .insert((entity, unit));
            }
        }
        self.read_directive_routes(&mut d, reader)?;
        d.finish()
    }

    fn read_directive_routes(
        &mut self,
        d: &mut slip_model::wire::Decoder<'_>,
        reader: Digest,
    ) -> Result<(), slip_model::wire::Error> {
        if d.remaining() != 0 {
            for _ in 0..d.count()? {
                let at = Range { path: d.bytes()?.to_vec(), lo: d.uv()?, hi: d.uv()? };
                self.directive_routes
                    .entry(at)
                    .or_default()
                    .entry(reader)
                    .or_default()
                    .insert((d.bytes()?.to_vec(), d.uv()?));
            }
        }
        Ok(())
    }

    /// The two inventories can see different writers. Walk their union in
    /// source order, outermost first for equal starts. Only an intervening
    /// writer outside the physical closure separates consecutive cuts.
    pub fn wrap_runs(
        &self,
        path: &[u8],
        row: &Written,
        closed: &BTreeSet<Digest>,
    ) -> Option<Vec<[TokenRange; 2]>> {
        let (_, start) = row.root_name?;
        let (end, _) = row.root_close?;
        let members = self.declarations.get(path)?.iter().map(|m| ((m.lo, m.hi), &m.keys));
        let writers =
            self.written.get(path).into_iter().flatten().map(|(&span, keys)| (span, keys));
        let mut spans: Vec<_> =
            members.chain(writers).filter(|&((lo, hi), _)| lo < end && start < hi).collect();
        spans.sort_unstable_by_key(|&((lo, hi), _)| (lo, std::cmp::Reverse(hi)));
        let anchors = self.anchors.get(path)?;
        let mut runs = Vec::new();
        let mut current: Option<[TokenRange; 2]> = None;
        let mut other_end = start;
        for ((lo, hi), keys) in spans {
            if keys.is_disjoint(closed) {
                if let Some(run) = current.take() {
                    if lo < run[1].hi {
                        return None;
                    }
                    runs.push(run);
                }
                other_end = other_end.max(hi);
                continue;
            }
            if !keys.is_subset(closed) || lo < other_end || hi > end {
                return None;
            }
            // A contained member needs no insertion of its own.
            if current.as_ref().is_some_and(|run| hi <= run[1].hi) {
                continue;
            }
            let (after, before) = (*anchors.get(&(lo, hi))?)?;
            let last = TokenRange { lo: before, hi };
            if let Some(run) = &mut current {
                run[1] = last;
            } else {
                current = Some([TokenRange { lo, hi: after }, last]);
            }
        }
        runs.extend(current);
        (!runs.is_empty()).then_some(runs)
    }

    /// One vote per physical declaration, even when several entities share
    /// its text. A declaration moves only if all its owned unit keys move.
    pub fn census(&self, movers: &[Digest], stayers: &[Digest]) -> (u64, u64) {
        let mut counts = (0, 0);
        for keys in self.written.values().flat_map(BTreeMap::values) {
            if keys.iter().any(|k| stayers.binary_search(k).is_ok()) {
                counts.1 += 1;
            } else if keys.iter().any(|k| movers.binary_search(k).is_ok()) {
                counts.0 += 1;
            }
        }
        counts
    }
}

#[cfg(test)]
mod visibility_tests {
    use super::{AliasVisibility, Range};

    #[test]
    fn wp556_only_a_close_seen_before_both_uses_survives_in_either_order() {
        let cut = |path: &[u8], lo| Range { path: path.to_vec(), lo, hi: lo + 1 };
        let common = cut(b"shared.h", 20);
        let left = AliasVisibility {
            local: Some(cut(b"a.cpp", 4)),
            closes: [common.clone(), cut(b"later.h", 20)].into(),
        };
        let right = AliasVisibility {
            local: Some(cut(b"b.cpp", 4)),
            closes: [common.clone(), cut(b"shared.h", 10)].into(),
        };
        for (first, second) in [(&left, &right), (&right, &left)] {
            let mut seen = first.clone();
            seen.intersect(second);
            assert_eq!(seen.local, None);
            assert_eq!(seen.closes, [common.clone()].into());
            seen.intersect(&AliasVisibility::default());
            seen.intersect(first);
            assert!(seen.local.is_none() && seen.closes.is_empty());
        }
    }
}
