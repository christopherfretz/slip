//! The ladder pass records two different graphs. Only shared text and the
//! language's required same-side links propagate a stay. A lookup is an
//! alternative for the judge at its recorded site, never an edge of that graph.

use super::{BlockAcc, EntityInfo, choose_row_repair, row_is_alive};
use crate::ladder::Range;
use slip_model::Digest;
use slip_model::designator::Designator;
use slip_model::edits::TokenRange;
use slip_model::keys::KeyKind;
use slip_model::migrate::{BarrierKind, HoldClass, HoldRow, ReadingFact};
use std::collections::{BTreeMap, BTreeSet};

mod stay_roots;
pub use stay_roots::{StayRoot, StayRoots};

type ByExtent<T> = BTreeMap<Vec<u8>, BTreeMap<(u64, u64), T>>;
type Links = BTreeMap<Digest, BTreeSet<Digest>>;

#[derive(Clone, Debug, Default)]
pub struct Physical {
    pub bodies: super::Bodies,
    /// File-written root openings, distinct from ordinary references to
    /// the same subjects. Used to join a primary to a body specialisation.
    pub root_names: BTreeSet<Range>,
    links: Links,
    /// The ties with one direction (WP-1123): what stays for each unit, and by which tie.
    follows: BTreeMap<Digest, BTreeMap<Digest, &'static str>>,
    edge_kinds: BTreeMap<(Digest, Digest), &'static str>,
    /// Owned declarations grouped by the physical root whose name (or
    /// leading cut) moves them. A refused opening remains in this inventory.
    pub roots: BTreeMap<Vec<u8>, Vec<DeclarationRoot>>,
    /// Classes whose text declares the friend, for the write audit only.
    pub friend_writers: BTreeMap<Digest, BTreeSet<Digest>>,
    /// File-scope qualified declarations and the units tied to their text.
    pub outside: BTreeMap<Vec<u8>, BTreeSet<Digest>>,
    reaches: Vec<(Vec<u8>, HoldRow)>,
    labels: BTreeMap<Digest, String>,
    kinds: BTreeMap<Digest, KeyKind>,
    /// The owned entities that the destination has already.
    residents: BTreeMap<Digest, (KeyKind, String)>,
    /// The key and the file of each unit that is local to one, by its own key.
    locals: BTreeMap<Digest, (Digest, Vec<u8>)>,
    written: ByExtent<BTreeSet<Digest>>,
    /// Name tokens of owned, file-written tags. Only a judge diagnostic
    /// on the token can turn one into a new comparison site.
    pub tags: ByExtent<BTreeSet<Digest>>,
    /// Each using-directive extent maps to its nomination and content key.
    pub directives: ByExtent<BTreeSet<(u64, u64, Digest, bool)>>,
    /// The nominations of those: true if the directive is in a block for every reader
    /// (WP-1076). There it is no unit. One file can be read in a block and outside of one.
    pub in_block: BTreeMap<Range, bool>,
    pub anchors: ByExtent<Option<(u64, u64)>>,
    pub declarations: BTreeMap<Vec<u8>, Vec<Written>>,
    /// Qualified references by exact pre-image claim extent. The name
    /// can differ from its moving unit, e.g. an unscoped enumerator.
    pub old_components: BTreeMap<Range, BTreeSet<(u64, u64)>>,
    pub enumerators: BTreeMap<Digest, Designator>,
    pub old_names: ByExtent<BTreeSet<(Digest, Digest)>>,
    /// Root closing tokens usable even for declarations in nested namespaces.
    pub root_closes: BTreeMap<Vec<u8>, BTreeMap<u64, (u64, u64)>>,
    pub names: BTreeMap<Digest, (Vec<Vec<u8>>, Designator)>,
    pub lookups: BTreeMap<Vec<u8>, BTreeMap<u64, Vec<HoldRow>>>,
    /// What keeps the old name of a root opening, by file and opening (WP-1054).
    pub holders: BTreeMap<Vec<u8>, BTreeMap<u64, BTreeSet<Holder>>>,
}

/// A declaration that stays in an opening which holds movers. Where the fold refuses
/// the opening for some of them alone, it is one of these.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Holder {
    /// Where the text of the opening has it: itself, or the `#include` or the macro
    /// that writes it.
    pub lo: u64,
    /// None for a unit that has no key.
    pub key: Option<Digest>,
    /// The name and the cause of a unit without a key, else empty.
    pub unkeyed: (String, String),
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

    #[allow(
        clippy::too_many_arguments,
        reason = "borrow existing fold tables without rebuilding them"
    )]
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
            self.kinds.insert(key, info.kind);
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
                    && (macros.contains(&open)
                        || (root && (open == b.body_lo || b.body_hi == b.close_offset)))
                {
                    for (_, inner) in openings.range(open..b.close_offset) {
                        for m in &inner.members {
                            if self.bodies.writes_member(file, open, &m.key) {
                                continue;
                            }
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

    /// The names of the units that are local to one file, for the reports.
    pub(super) fn name_locals<'a>(
        &mut self,
        names: impl Iterator<Item = (Digest, (Digest, &'a [u8]), KeyKind, String)>,
    ) {
        for (key, (raw, file), kind, name) in names {
            self.labels.insert(key, name);
            self.kinds.insert(key, kind);
            self.locals.insert(key, (raw, file.to_vec()));
        }
    }

    /// The key without its file, and the file, of a unit that is local to one.
    pub fn local(&self, key: &Digest) -> Option<(&Digest, &[u8])> {
        self.locals.get(key).map(|(raw, file)| (raw, file.as_slice()))
    }

    /// The one entity that the reports call `name`: of those that are local to a file, one
    /// of `file`. None if the plan has none, or several.
    pub fn named(&self, name: &str, file: &[u8]) -> Option<Digest> {
        let here = |key: &Digest| self.local(key).is_none_or(|(_, of)| of == file);
        let residents = self.residents.iter().map(|(key, (_, of))| (key, of));
        let all = self.labels.iter().chain(residents).filter(|(key, of)| *of == name && here(key));
        let mut all: BTreeSet<_> = all.map(|(key, _)| *key).collect();
        all.pop_first().filter(|_| all.is_empty())
    }

    /// The units that are local to a file and have the key `raw` without it.
    pub fn locals(&self, raw: &Digest) -> impl Iterator<Item = Digest> {
        self.locals.iter().filter(move |(_, (of, _))| of == raw).map(|(key, _)| *key)
    }

    pub(super) fn name_residents(
        &mut self,
        residents: impl Iterator<Item = (Digest, KeyKind, String)>,
    ) {
        self.residents.extend(residents.map(|(key, kind, name)| (key, (kind, name))));
    }

    /// The first written declaration of a unit, by its file and its first byte.
    pub fn declared(&self, key: &Digest) -> Option<(&[u8], u64)> {
        self.declarations.iter().find_map(|(file, rows)| {
            let row = rows.iter().find(|row| row.keys.contains(key))?;
            Some((file.as_slice(), row.lo))
        })
    }

    pub fn kind(&self, key: &Digest) -> Option<KeyKind> {
        self.kinds.get(key).copied()
    }

    pub fn resident(&self, key: &Digest) -> Option<(KeyKind, &str)> {
        self.residents.get(key).map(|(kind, name)| (*kind, name.as_str()))
    }

    /// Diagnostic name for a stay and the pin that caused it.
    pub fn label(&self, key: &Digest) -> Option<&str> {
        self.labels.get(key).map(String::as_str)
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

    /// Record that `key` stays because `by` does, which says nothing of `by`.
    pub(super) fn follow(&mut self, by: Digest, key: Digest, tie: &'static str) {
        self.follows.entry(by).or_default().insert(key, tie);
    }

    /// Whether a same-side constraint joins the two directly.
    pub fn tied(&self, a: &Digest, b: &Digest) -> bool {
        self.links.get(a).is_some_and(|to| to.contains(b))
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

    /// The tie of every indirect key to a key one step nearer to `roots`, with
    /// its kind, for a report. The key of an entity of one file has the
    /// directory in it, so the name and then the first place choose between
    /// more ties than one. The links tie the entities of a shared text to that
    /// with the lowest key. Here all of them are tied to each other.
    pub fn nearest_ties(
        &self,
        roots: &BTreeSet<Digest>,
    ) -> BTreeMap<Digest, (Digest, &'static str)> {
        let all = self.close(roots.iter().copied());
        let mut texts = BTreeMap::<_, Vec<_>>::new();
        for body in self.bodies.sites.values().filter(|body| body.reason.is_none()) {
            for key in body.subjects.intersection(&all) {
                texts.entry(*key).or_default().push(&body.subjects);
            }
        }
        let mut places = BTreeMap::new();
        for (path, rows) in &self.declarations {
            for row in rows {
                for &key in row.keys.intersection(&all) {
                    let place = (path, row.lo);
                    let first = places.entry(key).or_insert(place);
                    *first = place.min(*first);
                }
            }
        }
        let mut ties = BTreeMap::new();
        let mut last: Vec<_> = roots.iter().copied().collect();
        while !last.is_empty() {
            last.sort_by_key(|key| (self.label(key), places.get(key), *key));
            let mut next = BTreeMap::new();
            for from in last {
                let text = texts.get(&from).into_iter().flatten().copied().flatten();
                let links = self.links.get(&from).into_iter().flatten();
                let links = links.map(|to| {
                    let kind = self.edge_kinds.get(&super::unordered_link(from, *to));
                    (to, kind.copied().unwrap_or("other"))
                });
                for (&to, kind) in text.map(|to| (to, "shared_text")).chain(links) {
                    if !roots.contains(&to) && !ties.contains_key(&to) {
                        next.entry(to).or_insert((from, kind));
                    }
                }
            }
            last = next.keys().copied().collect();
            ties.extend(next);
        }
        ties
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
                let (lo, hi, key, guard) = (d.uv()?, d.uv()?, d.digest()?, d.bool()?);
                let name = Range { path: path.clone(), lo, hi };
                *self.in_block.entry(name).or_insert(true) &= d.bool()?;
                let rows = self.directives.entry(path).or_default().entry(extent).or_default();
                rows.insert((lo, hi, key, guard));
            }
        }
        if d.remaining() != 0 {
            for _ in 0..d.count()? {
                let (friend, class) = (d.digest()?, d.digest()?);
                self.friend_writers.entry(friend).or_default().insert(class);
            }
        }
        // An empty inventory is omitted, so its count is never zero.
        if d.remaining() != 0 {
            let at = d.offset();
            let rows = d.count()?;
            if rows == 0 {
                let what = "empty old-spelling inventory";
                return Err(slip_model::wire::Error::new(
                    slip_model::wire::ErrorKind::Malformed,
                    at,
                    what,
                ));
            }
            for _ in 0..rows {
                let path = d.bytes()?.to_vec();
                let extent = (d.uv()?, d.uv()?);
                let (entity, unit) = (d.digest()?, d.digest()?);
                for _ in 0..d.count()? {
                    let range = Range { path: path.clone(), lo: extent.0, hi: extent.1 };
                    self.old_components.entry(range).or_default().insert((d.uv()?, d.uv()?));
                }
                if d.bool()? {
                    self.enumerators.insert(entity, Designator::decode(&mut d)?);
                }
                self.old_names
                    .entry(path)
                    .or_default()
                    .entry(extent)
                    .or_default()
                    .insert((entity, unit));
            }
        }
        d.finish()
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

/// WP-820. The tie of a key is to the step before it, and there to the first
/// name, then to the place of the first declaration. No order of the keys
/// changes it.
#[test]
fn wp820_the_name_and_then_the_place_choose_a_tie() {
    let [a, b, both, far] = [1, 2, 3, 4].map(|n| Digest([n; 32]));
    let mut table = Physical::default();
    for (x, y) in [(a, both), (b, both), (both, far)] {
        table.tie(x, y);
    }
    table.edge_kinds.insert(super::unordered_link(b, both), "friend_first");
    let of = |table: &Physical| table.nearest_ties(&BTreeSet::from([a, b]));
    let ties = |of| BTreeMap::from([(both, of), (far, (both, "other"))]);
    let row = |lo, key| Written {
        lo,
        hi: lo + 1,
        keys: BTreeSet::from([key]),
        root_name: None,
        root_close: None,
    };
    for (first, second, tie) in [(a, b, (a, "other")), (b, a, (b, "friend_first"))] {
        table.labels.clear();
        table.declarations = [(b"/a.h".to_vec(), vec![row(5, first), row(9, second)])].into();
        assert_eq!(of(&table), ties(tie));
        // A later declaration of the first one does not change its place.
        let again = vec![row(5, first), row(9, second), row(12, first)];
        table.declarations = [(b"/a.h".to_vec(), again)].into();
        assert_eq!(of(&table), ties(tie));
        let named = [(first, "f"), (second, "g")]
            .map(|(key, name)| (key, (key, &b"/a.h"[..]), KeyKind::Function, name.to_owned()));
        table.name_locals(named.into_iter());
        table.declarations = [(b"/a.h".to_vec(), vec![row(9, first), row(5, second)])].into();
        assert_eq!(of(&table), ties(tie));
    }
}

/// `spec/landed/migrate/WP-1047.md` §2: a name leads to a key only if one entity has it.
/// Two overloads can have one name, and then nothing says which of them is meant. Two
/// entities that are local to their files are told apart by the file.
#[test]
fn wp1057_a_name_leads_to_the_one_entity_that_has_it() {
    let [a, b, one, two] = [1, 2, 3, 4].map(|n| Digest([n; 32]));
    let mut table = Physical::default();
    table.labels.insert(a, "old::f".to_owned());
    assert_eq!(table.named("old::f", b"/a.cpp"), Some(a));
    table.labels.insert(b, "old::f".to_owned());
    assert_eq!(table.named("old::f", b"/a.cpp"), None);

    let local = [(one, &b"/a.cpp"[..]), (two, b"/b.cpp")]
        .map(|(key, file)| (key, (key, file), KeyKind::Function, "old::g".to_owned()));
    table.name_locals(local.into_iter());
    let of = |file: &[u8]| table.named("old::g", file);
    assert_eq!([of(b"/a.cpp"), of(b"/b.cpp"), of(b"/c.cpp")], [Some(one), Some(two), None]);
}

/// WP-820. The links of a shared text all go to its lowest key, `hub`. The
/// report has a tie to the entity that was asked for.
#[test]
fn wp820_the_entities_of_one_text_are_tied_to_each_other() {
    let [hub, asked, other] = [1, 2, 3].map(|n| Digest([n; 32]));
    let mut table = Physical::default();
    table.tie(hub, asked);
    table.tie(hub, other);
    let roots = BTreeSet::from([asked]);
    let apart = [(hub, (asked, "other")), (other, (hub, "other"))];
    assert_eq!(table.nearest_ties(&roots), BTreeMap::from(apart));
    let mut body = super::Body::default();
    body.subjects.extend([hub, asked, other]);
    let site = Range { path: b"/a.h".to_vec(), lo: 1, hi: 2 };
    table.bodies.sites.insert(site.clone(), body);
    let one = [hub, other].map(|key| (key, (asked, "shared_text")));
    assert_eq!(table.nearest_ties(&roots), BTreeMap::from(one));
    // A body that is not written ties nothing.
    table.bodies.sites.get_mut(&site).unwrap().reason = Some("test".into());
    assert_eq!(table.nearest_ties(&roots), BTreeMap::from(apart));
}

#[test]
fn wp501_friend_declarations_in_the_write_audit_do_not_propagate_pins() {
    let friend = Digest([1; 32]);
    let a = Digest([2; 32]);
    let b = Digest([3; 32]);
    let mut table = Physical::default();
    for class in [a, b, a] {
        let mut survey = slip_model::wire::Encoder::new();
        survey.count(0).count(0).count(1).digest(&friend).digest(&class);
        table.add_written(survey.as_bytes()).unwrap();
    }
    assert_eq!(table.friend_writers[&friend], BTreeSet::from([a, b]));
    assert_eq!(table.close([friend]), BTreeSet::from([friend]));
    assert_eq!(table.close([a]), BTreeSet::from([a]));
    assert_eq!(table.census(&[friend, a, b], &[]), (0, 0));
}

#[test]
fn wp500_written_empty_directives_and_no_friends_roundtrip() {
    let mut survey = slip_model::wire::Encoder::new();
    survey.count(0).count(0);
    let mut table = Physical::default();
    table.add_written(survey.as_bytes()).unwrap();
    assert!(table.directives.is_empty());
    assert!(table.friend_writers.is_empty());
}

/// WP-1076: the row of a directive in a block is one like any other, and says that it is. For
/// one that another reader has at namespace scope the answer is no, whoever comes first.
#[test]
fn wp1076_a_written_directive_says_whether_it_is_in_a_block() {
    let mut survey = slip_model::wire::Encoder::new();
    survey.count(0).count(6);
    let rows = [(0, false), (30, true), (60, true), (60, false), (90, false), (90, true)];
    for (lo, block) in rows {
        survey.bytes(b"file").uv(lo).uv(lo + 23).uv(lo + 16).uv(lo + 22);
        survey.digest(&Digest([1; 32])).bool(false).bool(block);
    }
    let mut table = Physical::default();
    table.add_written(survey.as_bytes()).unwrap();
    let extents: Vec<_> = table.directives[&b"file"[..]].keys().copied().collect();
    assert_eq!(extents, [(0, 23), (30, 53), (60, 83), (90, 113)]);
    let in_block: Vec<_> = table.in_block.iter().map(|(name, block)| (name.lo, *block)).collect();
    assert_eq!(in_block, [(16, false), (46, true), (76, false), (106, false)]);
}

#[test]
fn wp500_written_rejects_partial_directive_and_friend_tails() {
    let mut survey = slip_model::wire::Encoder::new();
    survey.count(0).count(1).bytes(b"file").uv(0).uv(23).uv(16).uv(22).digest(&Digest([1; 32]));
    assert!(Physical::default().add_written(survey.as_bytes()).is_err());
    survey.bool(true).bool(false).count(1).digest(&Digest([2; 32])).digest(&Digest([3; 32]));
    let mut bytes = survey.into_bytes();
    Physical::default().add_written(&bytes).unwrap();
    bytes.pop();
    assert!(Physical::default().add_written(&bytes).is_err());
}

#[test]
fn wp511_written_old_spellings_follow_the_friend_inventory() {
    let [friend, class, entity, unit] = [1, 2, 3, 4].map(|n| Digest([n; 32]));
    for friends in [0, 1] {
        let mut survey = slip_model::wire::Encoder::new();
        survey.count(0).count(0).count(friends);
        if friends == 1 {
            survey.digest(&friend).digest(&class);
        }
        let n = survey.as_bytes().len();
        let mut empty = survey.as_bytes().to_vec();
        survey.count(1).bytes(b"file").uv(6).uv(12).digest(&entity).digest(&unit);
        survey.count(1).uv(14).uv(18).bool(false);
        let mut table = Physical::default();
        table.add_written(survey.as_bytes()).unwrap();
        assert_eq!(table.friend_writers.len(), friends);
        assert_eq!(table.old_names[&b"file"[..]][&(6, 12)], BTreeSet::from([(entity, unit)]));
        let range = Range { path: b"file".to_vec(), lo: 6, hi: 12 };
        assert_eq!(table.old_components[&range], BTreeSet::from([(14, 18)]));
        // The map omits an empty inventory. An explicit one is malformed.
        empty.push(0);
        let error = Physical::default().add_written(&empty).unwrap_err();
        assert_eq!(error.kind, slip_model::wire::ErrorKind::Malformed);
        assert_eq!(error.offset, n);
    }
}

#[test]
fn wp511_written_rejects_a_cut_another_list_and_the_order_without_friends() {
    let [friend, class, entity, unit] = [1, 2, 3, 4].map(|n| Digest([n; 32]));
    let old = |e: &mut slip_model::wire::Encoder| {
        e.count(1).bytes(b"file").uv(6).uv(12).digest(&entity).digest(&unit);
        e.count(1).uv(14).uv(18).bool(false);
    };
    let mut survey = slip_model::wire::Encoder::new();
    survey.count(1).bytes(b"file").uv(1).uv(9).uv(0).uv(0).bool(false);
    let declarations = survey.as_bytes().len();
    survey.count(1).bytes(b"file").uv(1).uv(9).uv(2).uv(3).digest(&entity).bool(true).bool(false);
    let directives = survey.as_bytes().len();
    // Old spellings in the place of the friends.
    let mut third = survey.as_bytes().to_vec();
    let mut names = slip_model::wire::Encoder::new();
    old(&mut names);
    third.extend(names.into_bytes());
    assert!(Physical::default().add_written(&third).is_err());
    survey.count(1).digest(&friend).digest(&class);
    let friends = survey.as_bytes().len();
    old(&mut survey);
    let whole = survey.as_bytes();
    Physical::default().add_written(whole).unwrap();
    for n in 0..whole.len() {
        // Only the end of a list is an end of the record.
        let ends = [declarations, directives, friends].contains(&n);
        assert_eq!(Physical::default().add_written(&whole[..n]).is_ok(), ends, "cut at {n}");
    }
    for list in [0, 1] {
        let extra = [whole, &[list][..]].concat();
        let error = Physical::default().add_written(&extra).unwrap_err();
        assert_eq!(
            (error.kind, error.offset),
            (slip_model::wire::ErrorKind::Malformed, whole.len())
        );
    }
}

#[test]
fn wp500_written_rejects_trailing_bytes_after_friends() {
    let mut survey = slip_model::wire::Encoder::new();
    survey.count(0).count(0).count(1).digest(&Digest([2; 32])).digest(&Digest([3; 32]));
    let n = survey.as_bytes().len();
    survey.u8(0);
    let error = Physical::default().add_written(survey.as_bytes()).unwrap_err();
    assert_eq!(error.kind, slip_model::wire::ErrorKind::Malformed);
    assert_eq!(error.offset, n);
}
