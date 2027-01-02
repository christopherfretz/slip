//! WP-465. Join each piece of judge evidence independently against the exact
//! image the worker read. No tokenization or lookup is done here.

pub(super) mod directives;
mod issues;
pub(super) use issues::{spelled_before, spelling_site};

use std::collections::{BTreeMap, BTreeSet};

use slip_apply::Blobs as _;
use slip_exec::store::Store;

use slip_model::json::Value;
use slip_model::migrate::{
    AliasMoves, AliasesFact, BASIS_EXT_ALIASES, DestDecl, FACT_KIND_ALIASES, FACT_KIND_MEMBERS,
    FACT_KIND_NAMES, FACT_KIND_ROOT_ENTITIES, FactBlob, MemberUnit, MembersFact, NamesFact,
    NamespaceOpening, RootEntitiesFact, RootEntityEntry,
};
use slip_model::overlay::{Content, Overlay};
use slip_model::verdict::{Finding, FindingKind, Site as Mark};
use slip_model::{Digest, Shard};
use slip_reduce::ladder::{Ladder, Ladders, Rung, Site};

use super::{json_obj, json_u64, map_to_json, publication, sweep::coordinates};
use crate::commands::{Failure, Result};
use crate::transform::store::StoreBlobs;
use crate::verify_diagnostics::{Diagnostic, Diagnostics as Evidence, Kind};

type DirectivePaths = BTreeMap<(Vec<u8>, u64), BTreeSet<Vec<Vec<u8>>>>;

/// Facts from the adopted survey, including unchanged files omitted from
/// the overlay. A declaration note can name a unit even when its name
/// needed no edit. Only Kiln's declaration records supply that relation.
#[derive(Default)]
pub(super) struct Survey {
    pub stringized: BTreeMap<(Vec<u8>, u64), BTreeSet<Site>>,
    pub directives: DirectivePaths,
    pub alias_slots: BTreeSet<Site>,
    /// The judged search alone also places a finding where its token was
    /// written, inside a macro's argument or body.
    pub place_spelled: bool,
    pub old_components: BTreeMap<slip_reduce::ladder::Range, BTreeSet<(u64, u64)>>,
    /// WP-898: the names that the plan of any reader refused at a place.
    pub refused_names: BTreeMap<Site, BTreeSet<Vec<u8>>>,
    pub directive_sites: BTreeMap<(Vec<u8>, u64), Site>,
    /// WP-1038: the callees of dependent calls, each with where its call ends.
    pub calls: BTreeMap<Site, u64>,
    pending_sites: BTreeMap<Digest, Option<super::pending::Survey>>,
    pub body_locations: BTreeMap<Site, BTreeSet<(Vec<u8>, u64, u64)>>,
    /// Invocation file, invocation offset and member key for each
    /// declaration delivered by a definition. All in base coordinates.
    pub deliveries: BTreeMap<Site, BTreeSet<(Vec<u8>, u64, Digest)>>,
    seen: BTreeSet<Digest>,
    pub(super) openings: BTreeSet<Site>,
    files: BTreeMap<Vec<u8>, Content>,
    members: BTreeMap<Vec<u8>, BTreeSet<MemberUnit>>,
    /// The units that a file declares outside an opening. The record has no
    /// place for them (`MembersFact::outside`).
    outside: BTreeMap<Vec<u8>, BTreeSet<Digest>>,
    /// The end of each namespace alias by its start.
    aliases: BTreeMap<Vec<u8>, BTreeMap<u64, u64>>,
    /// The aliases that name the movers' view in the image, each with the unit
    /// that holds it there. Such an alias moves with that unit and stays with it.
    turned: BTreeMap<Vec<u8>, BTreeSet<MemberUnit>>,
    units: BTreeMap<Digest, BTreeSet<Digest>>,
}

/// The names that one file declares, as one or more readers see it.
pub(super) struct Declared {
    pub file: Vec<u8>,
    pub destination: Vec<DestDecl>,
    /// The entities under the old root.
    pub roots: Vec<RootEntityEntry>,
    /// The path of each namespace that an owned file opens, also an empty one.
    pub namespaces: Vec<Vec<Vec<u8>>>,
    /// How many parts of `--to` name a namespace that the file declares.
    pub depth: u64,
}

impl Survey {
    pub(super) fn pending(&self, id: Digest) -> Option<super::pending::Survey> {
        self.pending_sites.get(&id).copied().flatten()
    }

    /// The rows of one reader, as its map worker wrote them.
    pub fn add_refused_names(
        &mut self,
        raw: &[u8],
    ) -> std::result::Result<(), slip_model::wire::Error> {
        let mut rows = slip_model::wire::Decoder::new(raw);
        for _ in 0..rows.count()? {
            let path = rows.bytes()?.to_vec();
            let at = slip_reduce::ladder::Range { path, lo: rows.uv()?, hi: rows.uv()? };
            let name = rows.bytes()?.to_vec();
            self.refused_names.entry(Site::Range(at)).or_default().insert(name);
        }
        rows.finish()
    }

    pub fn observe(&mut self, store: &Store, shard: &Shard) -> Result<()> {
        self.pending_sites.insert(shard.observer, super::pending::Survey::from_shard(shard));
        for f in shard.inputs.iter().flatten() {
            self.files.insert(f.path.clone(), Content { size: f.size, content: f.content });
        }
        for &id in shard.facts.iter().flat_map(|f| &f.blobs) {
            if !self.seen.insert(id) {
                continue;
            }
            let bytes = StoreBlobs(store).get(id).map_err(|e| Failure::Input(e.to_string()))?;
            let malformed = |e: slip_model::wire::Error| Failure::Input(e.to_string());
            let blob = FactBlob::from_bytes(&bytes).map_err(malformed)?;
            if let Some(row) = blob.row(slip_model::migrate::FACT_KIND_DIRECTIVES) {
                let fact =
                    slip_model::migrate::DirectivesFact::from_bytes(row).map_err(malformed)?;
                for d in fact.entries {
                    self.directives
                        .entry((blob.file.clone(), d.file_offset))
                        .or_default()
                        .insert(d.nominated);
                }
            }
            if let Some(row) = blob.row(FACT_KIND_MEMBERS) {
                let fact = MembersFact::from_bytes(row).map_err(malformed)?;
                if !fact.outside.is_empty() {
                    self.outside.entry(blob.file.clone()).or_default().extend(fact.outside);
                }
                let members = self.members.entry(blob.file.clone()).or_default();
                for opening in fact.openings {
                    if let Some((lo, hi)) = opening.name {
                        self.openings.insert(super::sweep::site(&blob.file, lo, hi));
                    }
                    members.extend(opening.members);
                }
            }
            if let Some(row) = blob.row(FACT_KIND_ALIASES) {
                let aliases = self.aliases.entry(blob.file.clone()).or_default();
                for alias in AliasesFact::from_bytes(row).map_err(malformed)?.aliases {
                    let hi = aliases.entry(alias.lo).or_default();
                    *hi = alias.hi.max(*hi);
                }
            }
            if let Some(row) = blob.row(FACT_KIND_ROOT_ENTITIES) {
                for e in RootEntitiesFact::from_bytes(row).map_err(malformed)?.entities {
                    self.units.entry(e.key).or_default().insert(e.unit);
                }
            }
        }
        Ok(())
    }

    /// Give `each` what the survey found of names, a file at a time. The facts are
    /// read again, since only the list of a run that publishes nothing asks for
    /// them.
    pub fn declared_names(&self, store: &Store, mut each: impl FnMut(Declared)) -> Result<()> {
        let malformed = |e: slip_model::wire::Error| Failure::Input(e.to_string());
        for &id in &self.seen {
            let bytes = StoreBlobs(store).get(id).map_err(|e| Failure::Input(e.to_string()))?;
            let blob = FactBlob::from_bytes(&bytes).map_err(malformed)?;
            let names = blob.row(FACT_KIND_NAMES).map(NamesFact::from_bytes);
            let names = names.transpose().map_err(malformed)?;
            let roots = blob.row(FACT_KIND_ROOT_ENTITIES).map(RootEntitiesFact::from_bytes);
            let roots = roots.transpose().map_err(malformed)?;
            let members = blob.row(FACT_KIND_MEMBERS).map(MembersFact::from_bytes);
            let members = members.transpose().map_err(malformed)?;
            let openings = members.into_iter().flat_map(|fact| fact.openings);
            each(Declared {
                destination: names.map_or_else(Vec::new, |fact| fact.dest_decls),
                roots: roots.map_or_else(Vec::new, |fact| fact.entities),
                namespaces: openings.map(|opening| opening.namespace_path).collect(),
                depth: super::renames::destination_depth(&blob).map_err(malformed)?,
                file: blob.file,
            });
        }
        Ok(())
    }

    /// Give `each` the openings that the survey found, a file at a time. The facts are
    /// read again: only the list of a run with a namespace in a collision asks (WP-997).
    pub fn each_opening(
        &self,
        store: &Store,
        mut each: impl FnMut(&[u8], NamespaceOpening),
    ) -> Result<()> {
        let malformed = |e: slip_model::wire::Error| Failure::Input(e.to_string());
        for &id in &self.seen {
            let bytes = StoreBlobs(store).get(id).map_err(|e| Failure::Input(e.to_string()))?;
            let blob = FactBlob::from_bytes(&bytes).map_err(malformed)?;
            let Some(row) = blob.row(FACT_KIND_MEMBERS) else { continue };
            for opening in MembersFact::from_bytes(row).map_err(malformed)?.openings {
                each(&blob.file, opening);
            }
        }
        Ok(())
    }

    /// The callee of the innermost dependent call whose arguments hold a place of the source.
    pub fn call_around(&self, path: &[u8], offset: u64) -> Option<&Site> {
        let around = self.calls.iter().filter(|&(site, &end)| {
            let (file, _, hi, _) = coordinates(site);
            file == path && (hi..end).contains(&offset)
        });
        around.map(|(site, _)| site).max_by_key(|site| coordinates(site).1)
    }

    /// Take the plan's aliases at the movers' view, and drop those of the plan
    /// before it.
    pub fn turn_aliases(&mut self, plan: &slip_reduce::fold::FoldOutput) -> Result<()> {
        self.turned.clear();
        for (path, part) in &plan.file_parts {
            let Some(row) = part.extension(BASIS_EXT_ALIASES) else { continue };
            let moves = AliasMoves::from_bytes(row).map_err(|e| Failure::Input(e.to_string()))?;
            let ends = self.aliases.get(path);
            let turned = self.turned.entry(path.clone()).or_default();
            for alias in moves.entries {
                let Some(&hi) = ends.and_then(|ends| ends.get(&alias.lo)) else { continue };
                let lo = alias.lo;
                turned.extend(alias.subjects.iter().map(|&(key, _)| MemberUnit { lo, hi, key }));
            }
        }
        Ok(())
    }

    /// The places of the turned aliases that `key` holds.
    pub fn turned_by(&self, key: Digest) -> Vec<Value> {
        let all = self.turned.iter().flat_map(|(path, held)| held.iter().map(move |a| (path, a)));
        let held = all.filter(|(_, alias)| alias.key == key);
        held.map(|(path, a)| location(&super::sweep::site(path, a.lo, a.hi))).collect()
    }

    /// What `path` declares: its member units and its turned aliases.
    pub fn declared(&self, path: &[u8]) -> impl Iterator<Item = &MemberUnit> {
        [&self.members, &self.turned].into_iter().filter_map(|all| all.get(path)).flatten()
    }

    /// The smallest declarations of `path` around an offset before the edits,
    /// if they move.
    pub fn enclosing(
        &self,
        path: &[u8],
        offset: u64,
        movers: &BTreeSet<Digest>,
    ) -> BTreeSet<Digest> {
        let around = |m: &&MemberUnit| (m.lo..m.hi).contains(&offset);
        let members = || self.declared(path).filter(around);
        let least = members().map(|m| m.hi - m.lo).min();
        members()
            .filter(|m| Some(m.hi - m.lo) == least)
            .map(|m| m.key)
            .filter(|key| movers.contains(key))
            .collect()
    }

    /// The moving declarations of a file, but for [`Survey::outside`].
    pub fn moving<'a>(
        &'a self,
        path: &'a [u8],
        movers: &'a BTreeSet<Digest>,
    ) -> impl Iterator<Item = Digest> + 'a {
        self.declared(path).map(|m| m.key).filter(|key| movers.contains(key))
    }

    /// The moving units that a file declares outside an opening (WP-919).
    pub fn outside<'a>(
        &'a self,
        path: &'a [u8],
        movers: &'a BTreeSet<Digest>,
    ) -> impl Iterator<Item = Digest> + 'a {
        let outside = self.outside.get(path).into_iter().flatten();
        outside.filter(|key| movers.contains(key)).copied()
    }

    /// The units that a finding of a reader names or lies in. A finding that
    /// one image cannot decide names none: no choice of ours caused it.
    pub fn finding_units(
        &self,
        f: &Finding,
        image: &Overlay,
        movers: &BTreeSet<Digest>,
    ) -> BTreeSet<Digest> {
        if matches!(f.kind, FindingKind::Indeterminate | FindingKind::DerivedIndeterminate) {
            return BTreeSet::new();
        }
        if let Some(unit) = f.key.and_then(|k| self.unit(k)).filter(|k| movers.contains(k)) {
            return BTreeSet::from([unit]);
        }
        let Some(at) = &f.location else { return BTreeSet::new() };
        let marks = [(&at.post, true), (&at.pre, false)].into_iter();
        let marks = marks.filter_map(|(mark, post)| Some((&mark.file, mark.source?.offset, post)));
        let units = marks.map(|(path, offset, post)| {
            let offset = if post { before(image, path, offset) } else { offset };
            self.enclosing(path, offset, movers)
        });
        units.flatten().collect()
    }

    #[cfg(test)]
    pub(super) fn with_units(pairs: &[(Digest, Digest)]) -> Self {
        let mut survey = Self::default();
        for &(key, unit) in pairs {
            survey.units.entry(key).or_default().insert(unit);
        }
        survey
    }

    #[cfg(test)]
    pub(super) fn with_member(path: &[u8], key: Digest) -> Self {
        Self::with_members(&[(path, key)])
    }

    /// One unit in each file.
    #[cfg(test)]
    pub(super) fn with_members(files: &[(&[u8], Digest)]) -> Self {
        let member = |key| BTreeSet::from([MemberUnit { lo: 0, hi: 1, key }]);
        let members = files.iter().map(|(path, key)| (path.to_vec(), member(*key))).collect();
        Self { members, ..Self::default() }
    }

    /// With a unit of `path` that is outside an opening.
    #[cfg(test)]
    pub(super) fn and_outside(mut self, path: &[u8], key: Digest) -> Self {
        self.outside.entry(path.to_vec()).or_default().insert(key);
        self
    }

    /// All units that have an entity of this key. An unknown key is its own.
    pub fn units(&self, key: Digest) -> BTreeSet<Digest> {
        self.units.get(&key).cloned().unwrap_or_else(|| BTreeSet::from([key]))
    }

    pub fn unit(&self, key: Digest) -> Option<Digest> {
        let Some(units) = self.units.get(&key) else { return Some(key) };
        (units.len() == 1).then(|| *units.first().unwrap())
    }
}

/// The offset before the edits of one in the image. All of a written span is
/// at its start.
pub(crate) fn before(image: &Overlay, path: &[u8], offset: u64) -> u64 {
    let Some(i) = image.find(path) else { return offset };
    let spans = &image.files[i].spans;
    let i = spans.partition_point(|span| span.post_hi <= offset);
    match spans.get(i) {
        Some(span) if span.post_lo <= offset => span.pre_lo,
        _ if i > 0 => spans[i - 1].pre_hi + (offset - spans[i - 1].post_hi),
        _ => offset,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Target {
    Edited(Site),
    Unit(Digest),
    Unedited(Site),
    Unattributed,
}

impl Target {
    fn site(&self) -> Option<&Site> {
        match self {
            Self::Edited(at) | Self::Unedited(at) => Some(at),
            Self::Unit(_) | Self::Unattributed => None,
        }
    }

    fn unit(&self) -> Option<Digest> {
        if let Self::Unit(key) = self { Some(*key) } else { None }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Edited(_) => "edited",
            Self::Unit(_) => "unit",
            Self::Unedited(_) => "unedited",
            Self::Unattributed => "unattributed",
        }
    }
}

fn text(bytes: &[u8]) -> Value {
    Value::Str(String::from_utf8_lossy(bytes).into_owned())
}

fn digest(id: &Digest) -> Value {
    Value::Str(id.to_string())
}

pub(super) fn location(site: &Site) -> Value {
    let (path, lo, hi, slot) = coordinates(site);
    json_obj(vec![("path", text(path)), ("lo", json_u64(lo)), ("hi", json_u64(hi)), ("slot", slot)])
}

/// Prefer a precise written point over an enclosing range; a tie at the
/// best rank is evidence of ambiguity, never an order-dependent choice.
#[derive(Default)]
struct Matches {
    edited: BTreeMap<u8, BTreeSet<Site>>,
    units: BTreeSet<Digest>,
    unchanged: BTreeMap<u8, BTreeSet<Site>>,
}

impl Matches {
    fn resolve(self) -> Target {
        if let Some((_, edits)) = self.edited.into_iter().next() {
            return if edits.len() == 1 {
                Target::Edited(edits.into_iter().next().unwrap())
            } else {
                Target::Unattributed
            };
        }
        if self.units.len() == 1 {
            return Target::Unit(*self.units.first().unwrap());
        }
        if self.units.is_empty()
            && let Some((_, sites)) = self.unchanged.into_iter().next()
            && sites.len() == 1
        {
            return Target::Unedited(sites.into_iter().next().unwrap());
        }
        Target::Unattributed
    }
}

#[derive(Clone, Copy)]
struct Address<'a> {
    path: &'a [u8],
    lo: u64,
    hi: u64,
    post: bool,
}

impl Address<'_> {
    fn names(self, lo: u64, hi: u64) -> bool {
        lo < hi
            && ((lo <= self.lo && self.lo < hi && self.hi <= hi)
                || (self.lo <= lo && hi <= self.hi))
    }
}

/// Pre- and post-image intervals are indexed separately. Several slots
/// folded into a single apply span remain ambiguous.
struct Interval<'a> {
    lo: u64,
    hi: u64,
    site: &'a Site,
    edited: bool,
    delivery: bool,
}

type Intervals<'a> = BTreeMap<&'a [u8], Vec<Interval<'a>>>;

struct Index<'a> {
    deliveries: BTreeMap<(&'a [u8], u64, Digest), BTreeSet<&'a Site>>,
    pre: Intervals<'a>,
    post: Intervals<'a>,
    survey: &'a Survey,
    image: &'a Overlay,
    movers: &'a BTreeSet<Digest>,
    /// The callees that a path is written for and that go back to their name
    /// (`Ladder::goes_to_name`), by the unit whose declaration holds them.
    callees: BTreeMap<Digest, BTreeSet<&'a Site>>,
    /// The callees that keep their name and have a path for the next form
    /// (`Ladder::goes_from_name`).
    names: BTreeSet<&'a Site>,
    /// WP-1126: see [`kept_names`].
    kept: BTreeSet<&'a Site>,
    /// The callees that a path is written for, before their name or after it
    /// (`Ladder::goes_to_name`, `Ladder::came_from_name`).
    paths: BTreeSet<&'a Site>,
}

/// WP-1126: the kept names that have their text and a late spelling (`Ladder::late`). A ladder
/// with late rungs is one of a kept name. The judged search alone goes to them, so for the other
/// one there is none.
fn kept_names<'a>(survey: &Survey, ladders: &'a Ladders) -> BTreeSet<&'a Site> {
    let kept = |l: &Ladder| !l.late().is_empty() && l.chosen() == &Rung::Base;
    let sites = ladders.sites.iter().filter(|(_, l)| survey.place_spelled && kept(l));
    sites.map(|(site, _)| site).collect()
}

impl<'a> Index<'a> {
    fn new(
        survey: &'a Survey,
        image: &'a Overlay,
        ladders: &'a Ladders,
        movers: &'a BTreeSet<Digest>,
    ) -> Self {
        let path = |(_, l): &(_, &Ladder)| l.goes_to_name() || l.came_from_name();
        let mut this = Self {
            deliveries: BTreeMap::new(),
            pre: BTreeMap::new(),
            post: BTreeMap::new(),
            survey,
            image,
            movers,
            callees: BTreeMap::new(),
            names: BTreeSet::new(),
            kept: kept_names(survey, ladders),
            paths: ladders.sites.iter().filter(path).map(|(site, _)| site).collect(),
        };
        for (site, ladder) in &ladders.sites {
            if ladder.goes_from_name() {
                this.names.insert(site);
            }
            if ladder.goes_to_name() {
                for &unit in &*ladder.subjects {
                    this.callees.entry(unit).or_default().insert(site);
                }
            }
            let (path, lo, hi, _) = coordinates(site);
            let edited = ladder.number() != 0;
            let post = if let Some(i) = image.find(path) {
                let f = &image.files[i];
                if edited {
                    // Insertions sort before replacements at the same byte.
                    f.spans
                        .binary_search_by_key(&(lo, hi), |s| (s.pre_lo, s.pre_hi))
                        .ok()
                        .map(|i| &f.spans[i])
                        .map(|s| (s.post_lo, s.post_hi))
                } else {
                    f.kept_post_range(lo, hi)
                }
            } else {
                (!edited && survey.files.contains_key(path)).then_some((lo, hi))
            };
            // Never count a replaced or swallowed site as unchanged.
            let Some((post_lo, post_hi)) = post else { continue };
            if edited {
                for (file, offset, key) in survey.deliveries.get(site).into_iter().flatten() {
                    this.deliveries.entry((file, *offset, *key)).or_default().insert(site);
                }
                for (file, start, end) in survey.body_locations.get(site).into_iter().flatten() {
                    let (lo, hi) = (*start, *end);
                    this.pre.entry(file).or_default().push(Interval {
                        lo,
                        hi,
                        site,
                        edited,
                        delivery: true,
                    });
                    let mapped = image
                        .find(file)
                        .map_or(Some((lo, hi)), |i| image.files[i].kept_post_range(lo, hi));
                    if let Some((lo, hi)) = mapped {
                        this.post.entry(file).or_default().push(Interval {
                            lo,
                            hi,
                            site,
                            edited,
                            delivery: true,
                        });
                    }
                }
            }
            if !edited && let Site::Range(r) = site {
                for &(lo, hi) in survey.old_components.get(r).into_iter().flatten() {
                    let kept = image
                        .find(path)
                        .map_or(Some((lo, hi)), |i| image.files[i].kept_post_range(lo, hi));
                    if let Some((a, b)) = kept {
                        for (rows, lo, hi) in [(&mut this.pre, lo, hi), (&mut this.post, a, b)] {
                            rows.entry(path).or_default().push(Interval {
                                lo,
                                hi,
                                site,
                                edited,
                                delivery: false,
                            });
                        }
                    }
                }
            }
            this.pre.entry(path).or_default().push(Interval {
                lo,
                hi,
                site,
                edited,
                delivery: false,
            });
            this.post.entry(path).or_default().push(Interval {
                lo: post_lo,
                hi: post_hi,
                site,
                edited,
                delivery: false,
            });
        }
        this
    }

    fn content(&self, path: &[u8], post: bool) -> Option<Content> {
        if let Some(i) = self.image.find(path) {
            let f = &self.image.files[i];
            Some(if post { f.post } else { f.pre })
        } else {
            self.survey.files.get(path).copied()
        }
    }

    fn add(&self, found: &mut Matches, address: Address<'_>, rank: u8) {
        let rows = if address.post { &self.post } else { &self.pre };
        for row in rows.get(address.path).into_iter().flatten() {
            if address.names(row.lo, row.hi) {
                let hits = if row.edited { &mut found.edited } else { &mut found.unchanged };
                hits.entry(rank).or_default().insert(row.site.clone());
            }
        }
    }

    fn declaration(&self, found: &mut Matches, at: Address<'_>) {
        // Map an unchanged declaration point back through earlier edits.
        // A declaration inside a write has no unchanged point to map.
        let mut offset = at.lo;
        if let Some(i) = self.image.find(at.path) {
            let spans = &self.image.files[i].spans;
            let i = spans.partition_point(|span| span.post_hi <= offset);
            if spans.get(i).is_some_and(|span| span.post_lo <= offset) {
                return;
            }
            if i > 0 {
                let s = spans[i - 1];
                offset = s.pre_hi + (offset - s.post_hi);
            }
        }
        for member in self.survey.members.get(at.path).into_iter().flatten() {
            if (member.lo..member.hi).contains(&offset) && self.movers.contains(&member.key) {
                // A declaration note can point inside an argument,
                // away from both the invocation name and the changed
                // replacement list. Join that member to a live delivery
                // by file, invocation start and key, below a direct hit
                // or a frame but above a bare unit. Never extend a caret
                // match to the entire invocation.
                if let Some(sites) = self.deliveries.get(&(at.path, member.lo, member.key)) {
                    found.edited.entry(3).or_default().extend(sites.iter().copied().cloned());
                }
                found.units.insert(member.key);
            }
        }
    }

    #[cfg(test)]
    fn diagnostic(&self, d: &Diagnostic) -> Target {
        self.placed(d).0
    }

    /// What an error is put on, and what its notes say.
    fn placed(&self, d: &Diagnostic) -> (Target, Notes) {
        let mut found = Matches::default();
        for site in &d.sites {
            let path = &site.file.path;
            if self.content(path, true)
                != Some(Content { size: site.file.size, content: site.file.content })
            {
                continue;
            }
            let at = Address { path, lo: site.lo.into(), hi: site.hi.into(), post: true };
            if matches!(site.kind, Kind::Caret | Kind::Subject)
                && let Some(at) = self.survey.directive_sites.get(&(path.clone(), at.lo))
            {
                found.unchanged.entry(0).or_default().insert(at.clone());
                continue;
            }
            let rank = match site.kind {
                Kind::Subject | Kind::Caret => {
                    if let Some(callee) = self.callee_around(at) {
                        found.edited.entry(1).or_default().insert(callee.clone());
                    }
                    0
                }
                Kind::Frame => 2,
                Kind::Declaration => {
                    // A later conflict can point only to the import in
                    // a declaration note. The import is an actual edit
                    // with recorded origins, unlike a bare declaration.
                    for row in self.post.get(at.path).into_iter().flatten() {
                        if row.edited
                            && self.survey.alias_slots.contains(row.site)
                            && at.names(row.lo, row.hi)
                        {
                            found.edited.entry(3).or_default().insert(row.site.clone());
                        }
                    }
                    self.declaration(&mut found, at);
                    continue;
                }
                Kind::Range | Kind::Note | Kind::Expansion | Kind::StringizedToken => continue,
            };
            self.add(&mut found, at, rank);
        }
        let notes = Notes { movers: found.units.clone(), ..Notes::default() };
        // WP-1038: an error at a callee that kept its name and has another form is an error of
        // the name, unless a write is there too. The instantiation it comes from is no cause.
        if !found.edited.contains_key(&0)
            && let Some(at) = found.unchanged.get(&0)
            && let [name] = at.iter().filter(|at| self.names.contains(at)).collect::<Vec<_>>()[..]
        {
            return (Target::Unedited(name.clone()), notes);
        }
        // WP-1126: an error at a kept name with a late spelling is an error of the name. What the
        // notes of the error point to, a unit that moves or an import (rank 3), is no cause. A
        // write at the caret, the callee around it and the instantiation (ranks 0 to 2) go first.
        if found.edited.range(..=2).next().is_none()
            && let Some(at) = found.unchanged.get(&0)
            && let [name] = at.iter().filter(|at| self.kept.contains(at)).collect::<Vec<_>>()[..]
        {
            let target = Target::Unedited(name.clone());
            return (target, Notes { of_name: true, unit: found.resolve().unit(), ..notes });
        }
        (found.resolve(), notes)
    }

    /// WP-1038: the callee of the call around `at`, a place of the image, if it is written with
    /// a path. The path may have taken away the function that an instantiation needs. The front
    /// end says so at the argument that the function of the path cannot take, not at the name.
    fn callee_around(&self, at: Address<'_>) -> Option<&'a Site> {
        let callee = self.survey.call_around(at.path, before(self.image, at.path, at.lo))?;
        self.paths.get(callee).copied()
    }

    /// WP-898: the places without an edit that begin, in the image, exactly
    /// where the outermost invocation around an error begins. A name that an
    /// expansion makes and that no file has written is refused there.
    fn at_invocation(&self, d: &Diagnostic) -> BTreeSet<Site> {
        let mut found = BTreeSet::new();
        // The judged search alone holds what a refused name was found to name.
        if !self.survey.place_spelled {
            return found;
        }
        for mark in d.sites.iter().filter(|s| s.kind == Kind::Expansion) {
            let file = &mark.file;
            if self.content(&file.path, true)
                != Some(Content { size: file.size, content: file.content })
            {
                continue;
            }
            let at = u64::from(mark.lo);
            for row in self.post.get(file.path.as_slice()).into_iter().flatten() {
                // A component of an old name can begin elsewhere than its place.
                let start = coordinates(row.site).1;
                let own = start == before(self.image, &file.path, row.lo);
                if !row.edited && row.lo < row.hi && row.lo == at && own {
                    found.insert(row.site.clone());
                }
            }
        }
        found
    }

    /// The units around each error of a reader that has any, in the order in
    /// which the front end reported them. An error can cause those after it,
    /// in whatever file they are.
    fn around(&self, unit: &crate::verify_diagnostics::UnitEvidence) -> Vec<BTreeSet<Digest>> {
        let mut found = Vec::new();
        for d in &unit.diagnostics {
            let kinds = [&[Kind::Subject, Kind::Caret][..], &[Kind::Frame], &[Kind::Expansion]];
            let hit = kinds.into_iter().find_map(|kinds| {
                let mut sites = d.sites.iter().filter(|s| kinds.contains(&s.kind));
                sites.find_map(|s| {
                    let path = &s.file.path;
                    let known = Some(Content { size: s.file.size, content: s.file.content });
                    if self.content(path, true) != known {
                        return None;
                    }
                    let offset = before(self.image, path, s.lo.into());
                    let units = self.survey.enclosing(path, offset, self.movers);
                    (!units.is_empty()).then_some(units)
                })
            });
            found.extend(hit);
        }
        found
    }

    /// The sidecar's operands and invocation are post-image coordinates.
    /// A body delivery mapped to a call is not itself a write in the call.
    fn expansion(&self, d: &Diagnostic) -> Option<(&'static str, BTreeSet<Site>)> {
        let invocation = d.sites.iter().find(|s| s.kind == Kind::Expansion)?;
        let file = &invocation.file;
        if self.content(&file.path, true)
            != Some(Content { size: file.size, content: file.content })
        {
            return None;
        }
        let lo = u64::from(invocation.lo);
        let hi = u64::from(invocation.hi);
        let tokens: BTreeSet<_> = d
            .sites
            .iter()
            .filter(|s| s.kind == Kind::StringizedToken && s.file == *file && s.lo == s.hi)
            .map(|s| u64::from(s.lo))
            .filter(|at| (lo..hi).contains(at))
            .collect();
        let mut hits = BTreeSet::new();
        for span in self.post.get(file.path.as_slice())? {
            if span.edited
                && !span.delivery
                && span.lo < span.hi
                && lo <= span.lo
                && span.hi <= hi
                && (tokens.is_empty() || tokens.range(span.lo..span.hi).next().is_some())
            {
                hits.insert(span.site.clone());
            }
        }
        let via = if tokens.is_empty() { "expansion" } else { "stringized_tokens" };
        (!hits.is_empty()).then_some((via, hits))
    }

    /// WP-973: the callees that are written with a path, in any declaration of the
    /// unit of a finding that has no edit of its own, where the name alone is the
    /// next form. A call in the signature of a function template is a part of its
    /// key, so each image has a function that the other has not, and no place in it.
    /// The declarations of one entity must agree in such a call, so all of them go
    /// back together, in whatever file they are.
    fn path_callees(&self, f: &Finding) -> BTreeSet<Site> {
        if !matches!(f.kind, FindingKind::Changed | FindingKind::Added | FindingKind::Removed) {
            return BTreeSet::new();
        }
        let units = self.survey.finding_units(f, self.image, self.movers);
        let callees = units.iter().filter_map(|unit| self.callees.get(unit)).flatten();
        callees.copied().cloned().collect()
    }

    fn finding(&self, f: &Finding) -> Target {
        let Some(location) = &f.location else { return Target::Unattributed };
        let mut found = Matches::default();
        let mut located = false;
        for (mark, post) in [(&location.post, true), (&location.pre, false)] {
            let Some(point) = mark.source else { continue };
            let path = mark.file.as_slice();
            if self.content(path, post) != Some(point.buffer) || point.offset >= point.buffer.size {
                return Target::Unattributed;
            }
            // Kiln locates a changed string literal at the invocation.
            // A unique live stringized argument of that exact invocation
            // can be tried at its next rung. Ambiguity stays unattributed.
            if !post
                && mark.node == "StringLiteral"
                && let Some(args) = self.survey.stringized.get(&(path.to_vec(), point.offset))
                && let Some(intervals) = self.pre.get(path)
            {
                for span in intervals.iter().filter(|span| span.edited && args.contains(span.site))
                {
                    found.edited.entry(1).or_default().insert(span.site.clone());
                }
            }
            located = true;
            // The written token is the nearer place: a site that only holds
            // the start of the invocation is not charged beside it.
            let mut rank = 0;
            if self.survey.place_spelled
                && let Some(at) = point.spelled
            {
                self.add(&mut found, Address { path, lo: at, hi: at, post }, rank);
                rank = 1;
            }
            self.add(&mut found, Address { path, lo: point.offset, hi: point.offset, post }, rank);
        }
        if !located {
            return Target::Unattributed;
        }
        if let Some(unit) =
            f.key.and_then(|k| self.survey.unit(k)).filter(|k| self.movers.contains(k))
        {
            found.units.insert(unit);
        }
        found.resolve()
    }
}

fn mark(m: &Mark) -> Value {
    json_obj(vec![
        ("path", text(&m.file)),
        ("offset", m.source.map_or(Value::Null, |p| json_u64(p.offset))),
        ("content", m.source.map_or(Value::Null, |p| digest(&p.buffer.content))),
        ("line", json_u64(m.line)),
        ("column", json_u64(m.column)),
        ("node", Value::Str(m.node.clone())),
        ("what", Value::Str(m.what.clone())),
    ])
}

pub(super) fn finding_detail(f: &Finding) -> Value {
    json_obj(vec![
        ("kind", Value::Str(format!("{:?}", f.kind))),
        ("key", f.key.as_ref().map_or(Value::Null, digest)),
        ("file", text(&f.file)),
        ("pre", f.location.as_ref().map_or(Value::Null, |w| mark(&w.pre))),
        ("post", f.location.as_ref().map_or(Value::Null, |w| mark(&w.post))),
    ])
}

pub(super) fn diagnostic_detail(d: &Diagnostic) -> Value {
    let sites = d
        .sites
        .iter()
        .map(|s| {
            json_obj(vec![
                ("kind", Value::Str(format!("{:?}", s.kind))),
                ("path", text(&s.file.path)),
                ("lo", json_u64(s.lo.into())),
                ("hi", json_u64(s.hi.into())),
            ])
        })
        .collect();
    json_obj(vec![("message", Value::Str(d.message.clone())), ("sites", Value::Array(sites))])
}

fn has_run_issues(checked: &slip_verify::run::migration::MigrationReport) -> bool {
    use slip_verify::run::migration::MigrationReason;
    !checked.failed_spellings.is_empty()
        || checked.observers.iter().any(|o| o.reasons.contains(&MigrationReason::Ownership))
}

/// Preserve verify's run-wide evidence separately from site and unit
/// refutations. In particular, a C-linkage stayer can be unfit even when
/// its spelling held and every reader parsed the intended image.
fn run_wide(
    checked: &slip_verify::run::migration::MigrationReport,
    report: &slip_verify::run::Report,
) -> Value {
    if !checked.run_wide_failure && !has_run_issues(checked) {
        return Value::Null;
    }
    let reasons: BTreeSet<_> =
        checked.observers.iter().flat_map(|o| o.reasons.iter().map(|r| r.name())).collect();
    let kept = report
        .kept()
        .into_iter()
        .filter(|&(_, held, _, unfit)| held == 0 || unfit != 0)
        .map(|(key, held, via, unfit)| {
            json_obj(vec![
                ("key", digest(&key)),
                ("held", json_u64(held)),
                ("via", json_u64(via)),
                ("unfit", json_u64(unfit)),
            ])
        })
        .collect();
    json_obj(vec![
        ("reasons", Value::Array(reasons.into_iter().map(|s| Value::Str(s.into())).collect())),
        ("kept", Value::Array(kept)),
    ])
}

#[derive(Clone, Default)]
pub(super) struct Signals {
    pub readers: BTreeSet<Digest>,
    pub helped: BTreeSet<Digest>,
    pub first: Option<bool>,
    pub vote: bool,
}

impl Signals {
    fn diagnostic(&mut self, reader: Digest, first: bool) {
        self.first = Some(first || self.first == Some(true));
        if first {
            self.helped.insert(reader);
        }
    }

    pub fn quality(&self) -> super::sweep::ledger::Quality {
        use super::sweep::ledger::Quality;
        match (self.vote, self.first) {
            (true, _) => Quality::Vote,
            (_, Some(true)) => Quality::Root,
            (_, Some(false) | None) => Quality::Follow,
        }
    }
}

/// What the notes of an error say. WP-1126: an error that is put on a kept name is of that again
/// once no late spelling of the name is left. WP-1134: for any other error the list alone reads
/// it, and who the error is put on does not depend on it.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Notes {
    /// The units that move and hold a note.
    pub movers: BTreeSet<Digest>,
    /// The error is put on a kept name with a late spelling.
    pub of_name: bool,
    /// The unit that such an error would be put on without the name.
    pub unit: Option<Digest>,
}

#[derive(Default)]
pub(super) struct Round {
    pub sites: BTreeMap<Site, Signals>,
    pub declarations: BTreeMap<Digest, Signals>,
    pub first: BTreeMap<Digest, Target>,
    pub newly_rejected: Vec<Value>,
    pub elements: Vec<Value>,
    pub splits: BTreeMap<Site, BTreeSet<directives::Split>>,
    pub failures: BTreeMap<Site, &'static str>,
    pub units: BTreeMap<Digest, &'static str>,
    /// The moving declarations around what no row could attribute to a unit.
    /// Only the judged control reads them, and only if `units` names none.
    /// Of the errors of a reader it has the first.
    pub around: BTreeMap<Digest, &'static str>,
    /// The readers whose rows are around each of these.
    pub near: BTreeMap<Digest, BTreeSet<Digest>>,
    /// Those around every error of a reader, by reader.
    pub errors: BTreeMap<Digest, BTreeSet<Digest>>,
    pub tags: BTreeMap<(Digest, usize), BTreeSet<(Digest, Site)>>,
    unit_tags: BTreeMap<Digest, BTreeSet<Site>>,
    /// The sites of each reader's diagnostics and findings, by their
    /// index in the evidence.
    pub diagnostic_sites: BTreeMap<(Digest, usize), BTreeSet<Site>>,
    pub finding_sites: BTreeMap<(Digest, usize), BTreeSet<Site>>,
    /// The notes of the diagnostics that name a unit that moves, by the same index.
    pub notes: BTreeMap<(Digest, usize), Notes>,
    pub unattributed: BTreeSet<Digest>,
    pub(super) no_verdict: BTreeSet<Digest>,
    unplaced: BTreeSet<&'static str>,
    pub refutations: Vec<super::issues::Issue>,
    rows: Vec<Value>,
    counts: BTreeMap<String, u64>,
    /// The readers that have a row, with None for one of the image.
    whose: BTreeSet<Option<Digest>>,
}

impl Round {
    pub fn binding(&mut self, at: Site, written: bool) {
        self.add(
            None,
            "binding",
            if written { Target::Edited(at) } else { Target::Unedited(at) },
            Value::Null,
        );
    }

    fn add(&mut self, reader: Option<Digest>, reason: &'static str, target: Target, detail: Value) {
        let name = target.name();
        let signals = match &target {
            Target::Edited(at) | Target::Unedited(at) => {
                Some(self.sites.entry(at.clone()).or_default())
            }
            Target::Unit(k) => Some(self.declarations.entry(*k).or_default()),
            Target::Unattributed => None,
        };
        if let Some(signals) = signals {
            signals.readers.extend(reader);
            if matches!(reason, "finding" | "binding" | "spelling") {
                signals.vote = true;
                signals.helped.extend(reader);
            }
        }
        let value = match target {
            Target::Edited(site) | Target::Unedited(site) => {
                let value = location(&site);
                self.failures.insert(site, reason);
                value
            }
            Target::Unit(key) => {
                // The order of the readers has the directory in it. So any
                // other reason goes before an error.
                let why = self.units.entry(key).or_insert(reason);
                if reason != "diagnostic" {
                    *why = reason;
                }
                digest(&key)
            }
            Target::Unattributed => {
                self.unattributed.extend(reader);
                Value::Null
            }
        };
        *self.counts.entry(name.into()).or_default() += 1;
        self.whose.insert(reader);
        self.rows.push(json_obj(vec![
            ("reader", reader.as_ref().map_or(Value::Null, digest)),
            ("reason", Value::Str(reason.into())),
            ("blame", Value::Str(name.into())),
            ("target", value),
            ("evidence", detail),
        ]));
    }

    fn near(&mut self, key: Digest, reader: Digest) {
        self.near.entry(key).or_default().insert(reader);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn attribute(
        &mut self,
        survey: &Survey,
        image: &Overlay,
        ladders: &Ladders,
        movers: &BTreeSet<Digest>,
        rejected: &publication::Verdict,
        report: &slip_verify::run::Report,
        evidence: &Evidence,
    ) {
        self.coverage(evidence);
        if rejected.accepts() {
            return;
        }
        let index = Index::new(survey, image, ladders, movers);
        self.issues(&index, &rejected.issues, rejected.verify_round);
        for &id in rejected.rejected.keys() {
            let before = self.rows.len();
            if let Some(unit) = evidence.get(&id) {
                self.diagnostics(id, unit, &index, ladders);
            }
            let findings = report.ladder_findings(&id);
            let pairs = index.split_pairs(findings);
            for (i, f) in findings.iter().enumerate() {
                let target = if let Some((at, pair)) = pairs.get(&i) {
                    self.splits.entry(at.clone()).or_default().insert(pair.clone());
                    Target::Edited(at.clone())
                } else {
                    index.finding(f)
                };
                let callees = match target.site() {
                    Some(_) => BTreeSet::new(),
                    None => index.path_callees(f),
                };
                if !callees.is_empty() {
                    self.finding_sites.insert((id, i), callees.clone());
                    for at in callees {
                        self.add(Some(id), "finding", Target::Edited(at), finding_detail(f));
                    }
                    continue;
                }
                if let Some(at) = target.site() {
                    self.finding_sites.insert((id, i), BTreeSet::from([at.clone()]));
                }
                self.add(Some(id), "finding", target, finding_detail(f));
            }
            let near = evidence.get(&id).map(|unit| index.around(unit)).unwrap_or_default();
            if let Some(first) = near.first() {
                for &key in first {
                    // The order of the readers has the directory in it. So
                    // the finding of any reader goes before an error.
                    self.around.entry(key).or_insert("diagnostic");
                    self.near(key, id);
                }
                self.errors.insert(id, near.into_iter().flatten().collect());
            }
            for f in findings {
                let near = survey.finding_units(f, image, movers);
                for &key in &near {
                    self.near(key, id);
                }
                self.around.extend(near.into_iter().map(|key| (key, "finding")));
            }
            if self.rows.len() == before {
                self.add(Some(id), "rejected_reader", Target::Unattributed, Value::Null);
            }
        }
    }

    /// What is around each failure of a site. What a diagnostic holds back is
    /// decided by the first error of its reader (`Index::around`), not by every
    /// place that has one.
    pub fn around_failures(&mut self, survey: &Survey, movers: &BTreeSet<Digest>) {
        for (at, &why) in self.failures.iter().filter(|(_, why)| **why != "diagnostic") {
            let (path, lo, ..) = coordinates(at);
            let readers = self.sites.get(at).map(|signals| &signals.helped);
            for key in survey.enclosing(path, lo, movers) {
                self.near.entry(key).or_default().extend(readers.into_iter().flatten());
                self.around.insert(key, why);
            }
        }
    }

    fn diagnostics(
        &mut self,
        id: Digest,
        unit: &crate::verify_diagnostics::UnitEvidence,
        index: &Index<'_>,
        ladders: &Ladders,
    ) {
        // The engine may deliver independent errors in a different order.
        // Keep the frame chain inside each error intact and retain repeats.
        let mut diagnostics: Vec<_> = unit.diagnostics.iter().enumerate().collect();
        diagnostics.sort_by(|(_, a), (_, b)| {
            let site = |s: &crate::verify_diagnostics::Site| (s.lo, s.hi, s.kind as u8);
            a.message.cmp(&b.message).then_with(|| {
                a.sites
                    .iter()
                    .map(|s| (&s.file, site(s)))
                    .cmp(b.sites.iter().map(|s| (&s.file, site(s))))
            })
        });
        for (ordinal, d) in diagnostics {
            let (mut target, notes) = index.placed(d);
            if !notes.movers.is_empty() {
                self.notes.insert((id, ordinal), notes);
            }
            if let Target::Unit(key) = target
                && let Some(tags) = self.tags.remove(&(id, ordinal))
            {
                for (writer, at) in tags {
                    if writer == key && *ladders.sites[&at].subjects == BTreeSet::from([key]) {
                        self.unit_tags.entry(key).or_default().insert(at);
                    }
                }
            }
            let first = ordinal == 0;
            let mut detail = diagnostic_detail(d);
            if let Value::Object(fields) = &mut detail {
                fields.push(("first".into(), Value::Bool(first)));
            }
            if target == Target::Unattributed
                && let Some((via, hits)) = index.expansion(d)
            {
                if let Value::Object(fields) = &mut detail {
                    fields.push(("via".into(), Value::Str(via.into())));
                    fields.push(("hit_count".into(), json_u64(hits.len() as u64)));
                }
                if hits.len() > 1 {
                    self.diagnostic_sites.insert((id, ordinal), hits.clone());
                    // One diagnostic can refute several live writes. None
                    // of those sites alone owns the first diagnostic.
                    for at in hits {
                        self.sites.entry(at.clone()).or_default().diagnostic(id, first);
                        self.add(Some(id), "diagnostic", Target::Edited(at), detail.clone());
                    }
                    continue;
                }
                target = Target::Edited(hits.into_iter().next().unwrap());
            }
            if target == Target::Unattributed {
                // WP-898: one refused place, or none is named. The error does not
                // say which name of an invocation failed, so the place names
                // nothing either if more than one was refused there.
                let places = index.at_invocation(d).into_iter();
                let mut refused = places.filter(|at| !ladders.sites[at].reasons.is_empty());
                if let (Some(at), None) = (refused.next(), refused.next())
                    && let Some(names) = index.survey.refused_names.get(&at).map(BTreeSet::len)
                    && let Value::Object(fields) = &mut detail
                {
                    let one = names == 1;
                    let via = if one { "refused_place" } else { "refused_place_ambiguous" };
                    fields.push(("via".into(), Value::Str(via.into())));
                    if one {
                        target = Target::Unedited(at);
                    } else {
                        fields.push(("refused_names".into(), json_u64(names as u64)));
                    }
                }
            }
            if let Some(at) = target.site() {
                self.diagnostic_sites.insert((id, ordinal), BTreeSet::from([at.clone()]));
            }
            if first {
                self.first.insert(id, target.clone());
            }
            let signals = match &target {
                Target::Edited(at) | Target::Unedited(at) => {
                    Some(self.sites.entry(at.clone()).or_default())
                }
                Target::Unit(k) => Some(self.declarations.entry(*k).or_default()),
                Target::Unattributed => None,
            };
            if let Some(signals) = signals {
                signals.diagnostic(id, first);
            }
            self.add(Some(id), "diagnostic", target, detail);
        }
    }

    // Keep unit attribution in the report. For the repair only, a
    // diagnostic pointing at that unit's own unchanged declaring tag
    // permits the same guarded cut as a direct site refutation.
    pub fn place_tag_repairs(&mut self) {
        for (key, tags) in &self.unit_tags {
            if tags.len() == 1
                && let Some(reason) = self.units.remove(key)
            {
                self.failures.entry(tags.first().unwrap().clone()).or_insert(reason);
            }
        }
    }

    fn coverage(&mut self, evidence: &Evidence) {
        self.no_verdict.extend(evidence.iter().filter_map(|(&id, u)| u.cut_short.then_some(id)));
    }

    pub fn can_accept(&self) -> bool {
        self.no_verdict.is_empty() && self.counts.values().all(|&n| n == 0)
    }

    /// The readers that have a row; None if something else is wrong too.
    pub fn only_readers(&self) -> Option<BTreeSet<Digest>> {
        self.whose.iter().copied().collect::<Option<_>>().filter(|_| self.no_verdict.is_empty())
    }

    pub fn retry(&self, changed: bool) -> bool {
        changed || !self.no_verdict.is_empty()
    }

    pub fn json(
        &mut self,
        round: u64,
        overlay: &Digest,
        checked: &slip_verify::run::migration::MigrationReport,
        report: &slip_verify::run::Report,
    ) -> Value {
        self.json_with_evidence(round, overlay, run_wide(checked, report))
    }

    fn json_with_evidence(&mut self, round: u64, overlay: &Digest, evidence: Value) -> Value {
        for class in ["edited", "unit", "unedited", "unattributed"] {
            self.counts.entry(class.into()).or_default();
        }
        json_obj(vec![
            ("verify_round", json_u64(round)),
            ("overlay", digest(overlay)),
            ("run_wide", evidence),
            ("newly_rejected", Value::Array(std::mem::take(&mut self.newly_rejected))),
            ("trial_elements", Value::Array(std::mem::take(&mut self.elements))),
            ("counts", map_to_json(&self.counts)),
            ("sites_refuted", json_u64(self.failures.len() as u64)),
            ("units_refuted", json_u64(self.units.len() as u64)),
            ("no_verdict", Value::Array(self.no_verdict.iter().map(digest).collect())),
            ("refutations", Value::Array(std::mem::take(&mut self.rows))),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verify_diagnostics::{Site as Written, UnitEvidence};
    use slip_model::FileRef;
    use slip_model::edits::Side;
    use slip_model::hash::content_digest;
    use slip_model::overlay::{OverlayFile, OverlaySpan};
    use slip_model::verdict::SourcePoint;
    use slip_model::verdict::{FindingKind, Where};
    use slip_reduce::ladder::{Base, Insertion, Piece, Proposal, Proposals, Range};

    const PATH: &[u8] = b"/src/pattern.h";
    const KEY: Digest = Digest([2; 32]);
    const READER: Digest = Digest([3; 32]);
    const PRE: &[u8] = b"a b c d\r\ne";
    const POST: &[u8] = b"+aaa b cc d\r\ne";

    fn range(lo: u64) -> Site {
        Site::Range(Range { path: PATH.to_vec(), lo, hi: lo + 1 })
    }

    fn content(bytes: &[u8]) -> Content {
        Content { size: bytes.len() as u64, content: content_digest(bytes) }
    }

    /// Each offset of the image `+aaa b cc d` in the text `a b c d`.
    #[test]
    fn wp636_an_offset_in_the_image_has_its_offset_before_the_edits() {
        let (_, image, ..) = fixture();
        for (post, pre) in
            [(0, 0), (1, 0), (3, 0), (4, 1), (5, 2), (6, 3), (7, 4), (8, 4), (9, 5), (13, 9)]
        {
            assert_eq!(before(&image, PATH, post), pre, "{post}");
        }
        assert_eq!(before(&image, b"/src/other.h", 7), 7);
    }

    /// WP-952: something that is wrong with the image, or a reader without a verdict, is
    /// not a matter of the readers that have a row.
    #[test]
    fn wp952_only_readers_is_none_if_something_else_is_wrong() {
        assert_eq!(Round::default().only_readers(), Some(BTreeSet::new()));
        let mut lost = Round::default();
        lost.no_verdict.insert(READER);
        assert_eq!(lost.only_readers(), None);
        let mut bound = Round::default();
        bound.binding(range(0), true);
        assert_eq!(bound.only_readers(), None);
    }

    /// Only the aliases that the last plan turns hold a unit: one of the plan before it that
    /// keeps its target now is no reason to keep the unit back.
    #[test]
    fn an_alias_that_the_next_plan_keeps_holds_nothing() {
        use slip_model::migrate::{AliasMove, FactRow, FileBasisPart};
        let mut survey = Survey::default();
        survey.aliases.entry(PATH.to_vec()).or_default().insert(2, 5);
        let mut plan = crate::migrate_run::issues::tests::fold_with_movers(&[KEY]);
        let entries = vec![AliasMove { lo: 2, subjects: vec![(KEY, "legacy::f()".into())] }];
        let row = FactRow { kind: BASIS_EXT_ALIASES, payload: AliasMoves { entries }.to_bytes() };
        let part = FileBasisPart { file: PATH.to_vec(), blocks: vec![], extensions: vec![row] };
        plan.file_parts.insert(PATH.to_vec(), part);
        survey.turn_aliases(&plan).unwrap();
        assert_eq!(survey.turned_by(KEY).len(), 1);
        plan.file_parts.clear();
        survey.turn_aliases(&plan).unwrap();
        assert_eq!(survey.turned_by(KEY), []);
    }

    /// The record of a unit outside an opening has no place, so such a unit is a
    /// declaration of its file and is around no offset.
    #[test]
    fn survey_names_a_unit_declared_outside_an_opening() {
        use slip_model::migrate::{FactRow, Facts, MigrateRule};
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let scratch = crate::case_scratch::Scratch::in_test_root_or_temp("wp919-outside").unwrap();
        let access = slip_exec::store::Access::Exclusive;
        let store = Store::open(scratch.as_ref(), access).unwrap();
        let fact = MembersFact { openings: vec![], outside: vec![KEY, OUTER] };
        let row = FactRow { kind: FACT_KIND_MEMBERS, payload: fact.to_bytes() };
        let blob = FactBlob::new(PATH.to_vec(), vec![row]);
        let mut shard = crate::migrate_run::judge::tests::map_shard(slip_model::Status::Ok);
        shard.inputs = None;
        let blobs = vec![store.publish_blob(&blob.to_bytes()).unwrap()];
        shard.facts = Some(Facts { rule, pp_complete: true, blobs });
        let mut survey = Survey::default();
        survey.observe(&store, &shard).unwrap();
        let movers = BTreeSet::from([KEY]);
        assert_eq!(survey.outside(PATH, &movers).collect::<Vec<_>>(), [KEY]);
        assert_eq!(survey.outside(b"/src/other.h", &movers).count(), 0);
        assert_eq!(survey.moving(PATH, &movers).count(), 0);
        assert_eq!(survey.enclosing(PATH, 0, &movers), BTreeSet::new());
    }

    const OUTER: Digest = Digest([4; 32]);
    const INNER: Digest = Digest([5; 32]);

    /// `OUTER` is all of `a b c d`, and `INNER` is the `b` in it.
    fn nested(survey: &mut Survey) -> BTreeSet<Digest> {
        let members = [(0, 7, OUTER), (2, 3, INNER)];
        let members = members.map(|(lo, hi, key)| MemberUnit { lo, hi, key });
        survey.members.insert(PATH.to_vec(), BTreeSet::from(members));
        BTreeSet::from([OUTER, INNER])
    }

    /// Of the declarations around a place the smallest is named, and only if
    /// it moves.
    #[test]
    fn wp636_the_smallest_declaration_around_a_place_is_named() {
        let (mut survey, ..) = fixture();
        let movers = nested(&mut survey);
        let at = |offset, movers: &_| Vec::from_iter(survey.enclosing(PATH, offset, movers));
        assert_eq!([0, 1, 2, 3, 6].map(|i| at(i, &movers)[0]), [OUTER, OUTER, INNER, OUTER, OUTER]);
        assert!([0, 2, 6].iter().all(|&i| at(i, &movers).len() == 1));
        assert!(at(7, &movers).is_empty());
        assert!(at(2, &BTreeSet::from([OUTER])).is_empty());
    }

    /// A finding names its unit, or what is around its place before the edits
    /// and around its place after them.
    #[test]
    fn wp636_a_finding_names_what_is_around_both_its_places() {
        let (mut survey, image, ..) = fixture();
        let movers = nested(&mut survey);
        // The `b` is at 2 before the edits and at 5 after them.
        let near = |kind, key, places: [Option<u64>; 2]| {
            let [pre, post] = places.map(|offset| Mark {
                file: PATH.to_vec(),
                source: offset.map(|offset| SourcePoint {
                    buffer: content(PRE),
                    offset,
                    spelled: None,
                    directive: None,
                }),
                ..Mark::default()
            });
            let found = Finding {
                kind,
                key,
                file: vec![],
                pre: None,
                post: None,
                name: String::new(),
                location: Some(Where { pre, post }),
            };
            Vec::from_iter(survey.finding_units(&found, &image, &movers))
        };
        let changed = FindingKind::Changed;
        assert_eq!(near(changed, None, [Some(2), None]), [INNER]);
        assert_eq!(near(changed, None, [None, Some(5)]), [INNER]);
        assert_eq!(near(changed, None, [Some(0), Some(5)]), [OUTER, INNER]);
        assert_eq!(near(changed, None, [Some(2), Some(1)]), [OUTER, INNER]);
        assert_eq!(near(changed, Some(OUTER), [Some(2), Some(5)]), [OUTER]);
        assert!(near(changed, None, [None, None]).is_empty());
        assert!(near(FindingKind::Indeterminate, None, [Some(2), Some(5)]).is_empty());
    }

    /// WP-820. The readers that refute a site are near what is around it, and a
    /// diagnostic at a site is not.
    #[test]
    fn wp820_the_readers_of_a_refuted_site_are_near_what_is_around_it() {
        let mut survey = Survey::default();
        let movers = nested(&mut survey);
        for (why, named) in [("binding", true), ("diagnostic", false)] {
            let mut round = Round::default();
            round.failures.insert(range(2), why);
            round.sites.entry(range(2)).or_default().helped.insert(READER);
            round.around_failures(&survey, &movers);
            let around = named.then_some((INNER, why));
            assert_eq!(round.around, BTreeMap::from_iter(around));
            let near = named.then(|| (INNER, BTreeSet::from([READER])));
            assert_eq!(round.near, BTreeMap::from_iter(near));
        }
    }

    /// What is around the errors, in the order in which they were reported. A
    /// file that is not the one in the image names nothing: its offsets are
    /// those of another text.
    #[test]
    fn wp636_an_error_names_what_is_around_it_in_the_judged_text() {
        let (mut survey, image, ladders, _) = fixture();
        let movers = nested(&mut survey);
        let around = |diagnostics| {
            let index = Index::new(&survey, &image, &ladders, &movers);
            let found = index.around(&UnitEvidence { diagnostics, ..UnitEvidence::default() });
            found.into_iter().map(Vec::from_iter).collect::<Vec<_>>()
        };
        let [b, d] = [5, 10].map(|lo| diag(&[(Kind::Caret, lo)]));
        assert_eq!(around(vec![d.clone(), b.clone()]), [[OUTER], [INNER]]);
        assert_eq!(around(vec![b.clone(), d.clone()]), [[INNER], [OUTER]]);
        let mut stale = b;
        stale.sites[0].file.content = content_digest(PRE);
        assert_eq!(around(vec![stale, d]), [[OUTER]]);
    }

    fn fixture() -> (Survey, Overlay, Ladders, BTreeSet<Digest>) {
        let mut proposals = Proposals::default();
        for (site, bytes) in [
            (
                Site::Insert(Insertion { path: PATH.to_vec(), at: 0, side: Side::Before, rank: 1 }),
                b"+".as_slice(),
            ),
            (range(0), b"aaa"),
            (range(4), b"cc"),
        ] {
            proposals.add(Proposal {
                site,
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(bytes.to_vec())]))],
                subjects: vec![KEY],
                unit: vec![],
            });
        }
        proposals.observe(range(2), &[KEY], slip_model::edits::Reason::None);
        let ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
        let mut survey = Survey::default();
        survey.members.entry(PATH.to_vec()).or_default().insert(MemberUnit {
            lo: 6,
            hi: 7,
            key: KEY,
        });
        let image = Overlay {
            edits: READER,
            files: vec![OverlayFile {
                path: PATH.to_vec(),
                pre: content(PRE),
                post: content(POST),
                spans: [(0, 0, 0, 1), (0, 1, 1, 4), (4, 5, 7, 9)]
                    .map(|(pre_lo, pre_hi, post_lo, post_hi)| OverlaySpan {
                        pre_lo,
                        pre_hi,
                        post_lo,
                        post_hi,
                    })
                    .to_vec(),
            }],
            spellings: vec![],
            spelling_roles: vec![],
            heads: vec![],
            residue: vec![],
        };
        image.validate().unwrap();
        (survey, image, ladders, BTreeSet::from([KEY]))
    }

    fn diag(sites: &[(Kind, u32)]) -> Diagnostic {
        Diagnostic {
            id: String::new(),
            message: "bad reference".into(),
            sites: sites
                .iter()
                .map(|&(kind, lo)| Written {
                    file: FileRef {
                        path: PATH.to_vec(),
                        size: POST.len() as u64,
                        content: content_digest(POST),
                    },
                    lo,
                    hi: lo,
                    kind,
                })
                .collect(),
        }
    }

    #[test]
    fn wp468_member_names_follow_the_post_image_only_while_the_body_is_live() {
        let (mut survey, image, mut ladders, movers) = fixture();
        survey.body_locations.entry(range(0)).or_default().insert((PATH.to_vec(), 6, 7));
        let diagnostic = diag(&[(Kind::Caret, 10)]);
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.diagnostic(&diagnostic), Target::Edited(range(0)));
        // A shared call point for two different active names cannot
        // identify which name to undo.
        survey.body_locations.entry(range(4)).or_default().insert((PATH.to_vec(), 6, 7));
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.diagnostic(&diagnostic), Target::Unattributed);
        ladders.undo(&range(0));
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.diagnostic(&diagnostic), Target::Edited(range(4)));
    }

    #[test]
    fn wp502_only_a_matching_live_delivery_explains_a_declaration() {
        let (mut survey, image, mut ladders, movers) = fixture();
        // The declaration note is in the argument, one byte after the
        // invocation start. The member start joins the delivery.
        survey
            .members
            .insert(PATH.to_vec(), BTreeSet::from([MemberUnit { lo: 5, hi: 7, key: KEY }]));
        let note = diag(&[(Kind::Declaration, 10)]);
        let at = range(0);
        let delivery = (PATH.to_vec(), 5, KEY);
        let other = Digest([22; 32]);
        let misses =
            [(b"/other".to_vec(), 5, KEY), (PATH.to_vec(), 6, KEY), (PATH.to_vec(), 5, other)];
        // An observed but unwritten site cannot explain the note.
        survey.deliveries.entry(range(2)).or_default().insert(delivery.clone());
        survey.deliveries.entry(at.clone()).or_default().extend(misses);
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.diagnostic(&note), Target::Unit(KEY));
        survey.deliveries.get_mut(&at).unwrap().insert(delivery.clone());
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.diagnostic(&note), Target::Edited(at.clone()));
        assert_eq!(index.diagnostic(&diag(&[(Kind::Caret, 10)])), Target::Unattributed);
        for kind in [Kind::Caret, Kind::Frame] {
            assert_eq!(
                index.diagnostic(&diag(&[(Kind::Declaration, 10), (kind, 7)])),
                Target::Edited(range(4))
            );
        }
        survey.deliveries.entry(range(4)).or_default().insert(delivery);
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.diagnostic(&note), Target::Unattributed);
        ladders.undo(&range(4));
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.diagnostic(&note), Target::Edited(at.clone()));
        ladders.undo(&at);
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.diagnostic(&note), Target::Unit(KEY));
    }

    #[test]
    fn wp465_frame_names_the_edit_before_a_declaration_or_unchanged_caret() {
        let (survey, image, ladders, movers) = fixture();
        let index = Index::new(&survey, &image, &ladders, &movers);
        let d = |sites: &[(Kind, u32)]| index.diagnostic(&diag(sites));
        assert_eq!(
            d(&[(Kind::Caret, 5), (Kind::Frame, 2), (Kind::Declaration, 10)]),
            Target::Edited(range(0))
        );
        assert_eq!(d(&[(Kind::Caret, 5), (Kind::Declaration, 10)]), Target::Unit(KEY));
        assert_eq!(d(&[(Kind::Caret, 5)]), Target::Unedited(range(2)));
        assert_eq!(d(&[(Kind::Caret, 10)]), Target::Unattributed);
        assert_eq!(d(&[(Kind::Frame, 2), (Kind::Frame, 7)]), Target::Unattributed);
        let mut stale = diag(&[(Kind::Caret, 2)]);
        stale.sites[0].file.content = content_digest(PRE);
        assert_eq!(index.diagnostic(&stale), Target::Unattributed);
    }

    #[test]
    fn wp465_range_containing_an_edit_does_not_outrank_the_caret_site() {
        let (survey, image, ladders, movers) = fixture();
        let index = Index::new(&survey, &image, &ladders, &movers);
        for kind in [Kind::Range, Kind::Declaration] {
            let mut d = diag(&[(Kind::Caret, 5), (kind, 1)]);
            d.sites[1].hi = 6;
            assert_eq!(index.diagnostic(&d), Target::Unedited(range(2)));
            d.sites.remove(0);
            assert_eq!(index.diagnostic(&d), Target::Unattributed);
        }
    }

    #[test]
    fn wp465_declaration_in_a_write_cannot_name_a_unit() {
        let (mut survey, image, ladders, movers) = fixture();
        survey.members.get_mut(PATH).unwrap().insert(MemberUnit { lo: 1, hi: 2, key: KEY });
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.diagnostic(&diag(&[(Kind::Declaration, 2)])), Target::Unattributed);
    }

    #[test]
    fn wp465_ambiguous_key_cannot_choose_the_first_unit() {
        let (mut survey, image, ladders, movers) = fixture();
        survey.units.insert(KEY, BTreeSet::from([KEY, READER]));
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.finding(&finding(7, 11)), Target::Unattributed);
    }

    fn finding(pre: u64, post: u64) -> Finding {
        let mark = |column: u64, bytes| Mark {
            file: PATH.to_vec(),
            line: 99,
            column: 999,
            source: column.checked_sub(1).map(|offset| SourcePoint {
                offset,
                spelled: None,
                buffer: content(bytes),
                directive: None,
            }),
            ..Mark::default()
        };
        Finding {
            kind: FindingKind::Changed,
            key: Some(KEY),
            file: PATH.to_vec(),
            pre: Some(KEY),
            post: Some(READER),
            name: String::new(),
            location: Some(Where { pre: mark(pre, PRE), post: mark(post, POST) }),
        }
    }

    /// The fixture, in which the write at 4 is a path whose next form is its name. The
    /// place is in the declarations of two units, as in a file that is included in both.
    fn callee_of_two() -> (Survey, Overlay, Ladders, BTreeSet<Digest>) {
        let (survey, image, mut ladders, _) = fixture();
        let mut proposals = Proposals::default();
        let forms = [&b"::a::f"[..], b"f"].map(|t| Rung::replace(vec![Piece::Literal(t.to_vec())]));
        proposals.add(Proposal {
            site: range(4),
            rungs: (0..).zip(forms).collect(),
            subjects: vec![OUTER, INNER],
            unit: vec![],
        });
        let callee = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
        ladders.sites.extend(callee.sites);
        (survey, image, ladders, BTreeSet::from([KEY, OUTER, INNER]))
    }

    /// The ladder of a callee whose path is tried after its name, which is chosen.
    fn name_before_path(site: &Site) -> Ladder {
        let mut proposals = Proposals::default();
        let path = Rung::replace(vec![Piece::Literal(b"::a::f".to_vec())]);
        proposals.add(Proposal {
            site: site.clone(),
            rungs: vec![(3, path)],
            subjects: vec![],
            unit: vec![],
        });
        proposals.reduce(|_, _| Base { rank: 0, start: false }).sites.remove(site).unwrap()
    }

    /// WP-973 §4: a finding of either unit leads to the callee, and one of a unit
    /// without a callee does not.
    #[test]
    fn wp973_a_callee_is_charged_for_each_unit_that_holds_it() {
        let (survey, image, ladders, movers) = callee_of_two();
        let index = Index::new(&survey, &image, &ladders, &movers);
        let callees = |key| index.path_callees(&Finding { key: Some(key), ..finding(0, 0) });
        assert_eq!(callees(OUTER), BTreeSet::from([range(4)]));
        assert_eq!(callees(INNER), BTreeSet::from([range(4)]));
        assert_eq!(callees(KEY), BTreeSet::new());
    }

    /// WP-1038: an error at an argument leads to the callee that has a path, before the
    /// instantiation around it, whether its name is the next form or was refused before. One
    /// behind the call does not, nor one of a callee whose call no reader has an end for.
    #[test]
    fn wp1038_an_error_at_an_argument_is_put_on_the_callee() {
        let (mut survey, image, ladders, movers) = callee_of_two();
        let target = |survey: &Survey, caret: u32| {
            let index = Index::new(survey, &image, &ladders, &movers);
            index.diagnostic(&diag(&[(Kind::Caret, caret), (Kind::Frame, 2)]))
        };
        assert_eq!(target(&survey, 9), Target::Edited(range(0)));
        survey.calls.insert(range(4), 6);
        assert_eq!(target(&survey, 9), Target::Edited(range(4)));
        assert_eq!(target(&survey, 10), Target::Edited(range(0)));
        assert_eq!(target(&survey, 5), Target::Edited(range(0)));
        // The callee never had its name as a form.
        let (_, _, ladders, _) = fixture();
        let error = diag(&[(Kind::Caret, 9), (Kind::Frame, 2)]);
        let target =
            |ladders: &Ladders| Index::new(&survey, &image, ladders, &movers).diagnostic(&error);
        assert_eq!(target(&ladders), Target::Edited(range(0)));
        // The name is before the path.
        let (_, _, mut ladders, _) = fixture();
        ladders.sites.insert(range(4), name_before_path(&range(4)));
        assert_eq!(target(&ladders), Target::Edited(range(0)));
        assert!(ladders.advance(&range(4)));
        assert_eq!(target(&ladders), Target::Edited(range(4)));
    }

    /// WP-1038: an error at a callee that kept its name leads to the name if it has another form,
    /// before the instantiation around it.
    #[test]
    fn wp1038_an_error_at_a_name_with_a_path_is_put_on_the_name() {
        let (survey, image, mut ladders, movers) = fixture();
        let error = diag(&[(Kind::Subject, 5), (Kind::Frame, 2)]);
        let target = |ladders: &Ladders, error: &Diagnostic| {
            Index::new(&survey, &image, ladders, &movers).diagnostic(error)
        };
        assert_eq!(target(&ladders, &error), Target::Edited(range(0)));
        let name = |rank| {
            let mut proposals = Proposals::default();
            proposals.add(Proposal {
                site: range(2),
                rungs: vec![(3, Rung::replace(vec![Piece::Literal(b"::a::f".to_vec())]))],
                subjects: vec![],
                unit: vec![],
            });
            proposals.reduce(|_, _| Base { rank, start: true }).sites
        };
        ladders.sites.extend(name(0));
        assert_eq!(target(&ladders, &error), Target::Unedited(range(2)));
        let beside = diag(&[(Kind::Subject, 6), (Kind::Frame, 2)]);
        assert_eq!(target(&ladders, &beside), Target::Edited(range(0)));
        // The path was before the name, so nothing is left.
        ladders.sites.extend(name(u32::MAX));
        assert_eq!(target(&ladders, &error), Target::Edited(range(0)));
    }

    /// WP-1126: a kept name with a late spelling, which has its text.
    fn kept_name(site: &Site) -> Ladder {
        let mut proposals = Proposals::default();
        let path = Rung::replace(vec![Piece::Literal(b"::a::b".to_vec())]);
        proposals.add_late(site.clone(), [(0, path)]);
        proposals.reduce(|_, _| Base { rank: 0, start: false }).sites.remove(site).unwrap()
    }

    /// WP-1126: an error at a kept name with a late spelling is put on the name. The units that
    /// its notes are in do not take it, be it one or two. Without a late spelling, or after one
    /// was chosen, the answer is that of `Matches::resolve`.
    #[test]
    fn wp1126_the_notes_of_an_error_do_not_take_it_from_a_kept_name() {
        let (mut survey, image, mut ladders, mut movers) = fixture();
        survey.place_spelled = true;
        let one = diag(&[(Kind::Caret, 5), (Kind::Declaration, 10)]);
        let target = |survey: &Survey, ladders: &Ladders, movers: &BTreeSet<Digest>| {
            Index::new(survey, &image, ladders, movers).diagnostic(&one)
        };
        let without = ladders.clone();
        ladders.sites.insert(range(2), kept_name(&range(2)));
        assert_eq!(target(&survey, &without, &movers), Target::Unit(KEY));
        assert_eq!(target(&survey, &ladders, &movers), Target::Unedited(range(2)));
        // A search that does not go to late spellings keeps the unit.
        survey.place_spelled = false;
        assert_eq!(target(&survey, &ladders, &movers), Target::Unit(KEY));
        survey.place_spelled = true;
        let other = Digest([19; 32]);
        movers.insert(other);
        let second = MemberUnit { lo: 6, hi: 7, key: other };
        survey.members.entry(PATH.to_vec()).or_default().insert(second);
        assert_eq!(target(&survey, &without, &movers), Target::Unattributed);
        assert_eq!(target(&survey, &ladders, &movers), Target::Unedited(range(2)));
        // What the notes say is kept beside the name.
        let of = |keys: &[Digest], of_name, unit| {
            let movers = keys.iter().copied().collect();
            Notes { movers, of_name, unit }
        };
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.placed(&one).1, of(&[KEY, other], true, None));
        let only = BTreeSet::from([KEY]);
        let index = Index::new(&survey, &image, &ladders, &only);
        assert_eq!(index.placed(&one).1, of(&[KEY], true, Some(KEY)));
        // WP-1134: it is kept without a late spelling too, and then no unit comes with it.
        let index = Index::new(&survey, &image, &without, &movers);
        assert_eq!(index.placed(&one), (Target::Unattributed, of(&[KEY, other], false, None)));
        let index = Index::new(&survey, &image, &without, &only);
        assert_eq!(index.placed(&one), (Target::Unit(KEY), of(&[KEY], false, None)));
        // The same error beside the name is no error of it.
        let beside = diag(&[(Kind::Caret, 6), (Kind::Declaration, 10)]);
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.diagnostic(&beside), Target::Unattributed);
        // Two such names at the caret: neither is taken.
        let mut two = ladders.clone();
        let wider = Site::Range(Range { path: PATH.to_vec(), lo: 2, hi: 4 });
        two.sites.insert(wider.clone(), kept_name(&wider));
        assert_eq!(target(&survey, &two, &movers), Target::Unattributed);
        // A place whose late spelling is chosen is a write like any other.
        let late = Rung::replace(vec![Piece::Literal(b"::a::b".to_vec())]);
        assert!(ladders.choose_late(&range(2), &late));
        assert!(Index::new(&survey, &image, &ladders, &movers).kept.is_empty());
    }

    /// WP-1126: an edit that only a declaration note points to (rank 3) does not take the error
    /// from the kept name. An edited instantiation (2), the callee around the error (1) and a
    /// write at it (0) do.
    #[test]
    fn wp1126_only_a_write_that_the_error_lies_in_goes_before_a_kept_name() {
        let (mut survey, image, mut ladders, movers) = callee_of_two();
        survey.place_spelled = true;
        ladders.sites.insert(range(2), kept_name(&range(2)));
        survey.deliveries.entry(range(0)).or_default().insert((PATH.to_vec(), 6, KEY));
        let target = |survey: &Survey, ladders: &Ladders, sites: &[(Kind, u32)]| {
            Index::new(survey, &image, ladders, &movers).diagnostic(&diag(sites))
        };
        let note = (Kind::Declaration, 10);
        assert_eq!(target(&survey, &ladders, &[note]), Target::Edited(range(0)));
        let noted = [(Kind::Caret, 5), note];
        assert_eq!(target(&survey, &ladders, &noted), Target::Unedited(range(2)));
        let framed = [(Kind::Caret, 5), (Kind::Frame, 2), note];
        assert_eq!(target(&survey, &ladders, &framed), Target::Edited(range(0)));
        let at_a_write = [(Kind::Caret, 5), (Kind::Caret, 7), note];
        assert_eq!(target(&survey, &ladders, &at_a_write), Target::Edited(range(4)));
        // The name is the argument of a call whose callee is written with a path.
        let (at, name) = (range(4), Site::Range(Range { path: PATH.to_vec(), lo: 6, hi: 7 }));
        survey.calls.insert(at.clone(), 7);
        ladders.sites.insert(name, kept_name(&range(6)));
        let argument = [(Kind::Caret, 10), note];
        assert_eq!(target(&survey, &ladders, &argument), Target::Edited(at));
    }

    /// WP-973 §4: only a declaration that differs, or that one image alone has, leads to the
    /// callees of its unit.
    #[test]
    fn wp973_only_a_difference_of_a_declaration_charges_the_callees_of_its_unit() {
        let (survey, image, ladders, movers) = callee_of_two();
        let index = Index::new(&survey, &image, &ladders, &movers);
        let callees = |kind| {
            let f = Finding { kind, key: Some(OUTER), ..finding(0, 0) };
            index.path_callees(&f).len()
        };
        for kind in [FindingKind::Changed, FindingKind::Added, FindingKind::Removed] {
            assert_eq!(callees(kind), 1, "{kind:?}");
        }
        for kind in [
            FindingKind::DerivedChanged,
            FindingKind::DerivedOnlyPre,
            FindingKind::DerivedOnlyPost,
            FindingKind::SideEffectUnplaced,
        ] {
            assert_eq!(callees(kind), 0, "{kind:?}");
        }
    }

    #[test]
    fn wp500_a_whole_nomination_is_not_a_split_even_with_matching_marks() {
        let (mut survey, image, ladders, movers) = fixture();
        survey.directives.entry((PATH.to_vec(), 2)).or_default().insert(vec![b"legacy".to_vec()]);
        let index = Index::new(&survey, &image, &ladders, &movers);
        // Enclose only the write at 4..5, which becomes 7..9 in the image.
        let mut old = finding(3, 0);
        old.kind = FindingKind::Removed;
        old.location.as_mut().unwrap().pre.source.as_mut().unwrap().directive = Some((6, false));
        let mut new = finding(0, 6);
        new.kind = FindingKind::Added;
        new.location.as_mut().unwrap().post.source.as_mut().unwrap().directive = Some((10, false));
        let pair = |n: Finding| index.split_pairs(&[old.clone(), n]);
        assert!(pair(new.clone()).is_empty());
        new.location.as_mut().unwrap().post.source.as_mut().unwrap().directive = Some((10, true));
        let both = pair(new.clone());
        assert_eq!(both.len(), 2);
        assert_eq!(both[&0].0, range(4));
        assert_eq!(both[&0], both[&1]);
        new.location.as_mut().unwrap().post.source.as_mut().unwrap().buffer = content(PRE);
        assert!(pair(new).is_empty());
    }

    #[test]
    fn wp465_finding_uses_exact_pre_and_post_marks_before_the_unit_key() {
        let (survey, image, ladders, movers) = fixture();
        let index = Index::new(&survey, &image, &ladders, &movers);
        let lookup = |f| index.finding(&f);
        assert_eq!(lookup(finding(5, 8)), Target::Edited(range(4)));
        assert_eq!(lookup(finding(0, 2)), Target::Edited(range(0)));
        assert_eq!(lookup(finding(5, 0)), Target::Edited(range(4)));
        assert_eq!(lookup(finding(0, 0)), Target::Unattributed);
        assert_eq!(lookup(finding(3, 6)), Target::Unit(KEY));
        let mut stale = finding(5, 8);
        stale.location.as_mut().unwrap().post.source.as_mut().unwrap().buffer = content(PRE);
        assert_eq!(lookup(stale), Target::Unattributed);
        let mut absent = finding(5, 8);
        absent.location = None;
        assert_eq!(lookup(absent), Target::Unattributed);
    }

    /// The fixture for the judged search, in which `c` was refused for a reason.
    /// It is at 6 before the edits and at 10 after them.
    fn refused() -> (Survey, Overlay, Ladders, BTreeSet<Digest>) {
        let (mut survey, image, mut ladders, movers) = fixture();
        survey.place_spelled = true;
        let mut ladder = ladders.sites[&range(2)].clone();
        ladder.reasons.insert(slip_model::edits::Reason::Crossing);
        ladders.sites.insert(range(6), ladder);
        for (path, lo, hi) in
            [(PATH, 2, 3), (PATH, 6, 7), (PATH, 6, 9), (PATH, 5, 7), (b"/src/other.h", 6, 6)]
        {
            let at = Site::Range(Range { path: path.to_vec(), lo, hi });
            survey.refused_names.insert(at, BTreeSet::from([b"c".to_vec()]));
        }
        (survey, image, ladders, movers)
    }

    /// What one error is put on, and the `via` of its row.
    fn placed(
        (survey, image, ladders, movers): &(Survey, Overlay, Ladders, BTreeSet<Digest>),
        error: Diagnostic,
    ) -> (Target, Option<String>) {
        let index = Index::new(survey, image, ladders, movers);
        let mut round = Round::default();
        let unit = UnitEvidence { diagnostics: vec![error], ..UnitEvidence::default() };
        round.diagnostics(READER, &unit, &index, ladders);
        let [row] = round.rows.as_slice() else { panic!("{:?}", round.rows) };
        let via = row.get("evidence").unwrap().get("via").and_then(Value::as_str);
        (round.first[&READER].clone(), via.map(str::to_owned))
    }

    /// An error whose outermost invocation is `lo..hi` of the image.
    fn invocation(lo: u32, hi: u32) -> Diagnostic {
        let mut error = diag(&[(Kind::Expansion, lo)]);
        error.sites[0].hi = hi;
        error
    }

    /// `spec/landed/migrate/WP-884.md`, "An error inside an expansion".
    #[test]
    fn wp898_an_error_in_an_expansion_is_put_on_the_one_refused_place_at_its_start() {
        let at = refused();
        let hit = (Target::Unedited(range(6)), Some("refused_place".to_owned()));
        let none = (Target::Unattributed, None);
        assert_eq!(placed(&at, invocation(10, 13)), hit);
        // Neither a place inside the invocation nor one that is near it.
        assert_eq!(placed(&at, invocation(9, 13)), none);
        assert_eq!(placed(&at, invocation(11, 13)), none);
        // Only the mark of the invocation, and only in the image that was read.
        assert_eq!(placed(&at, diag(&[(Kind::Range, 10)])), none);
        let mut stale = invocation(10, 13);
        stale.sites[0].file.content = KEY;
        assert_eq!(placed(&at, stale), none);
        // The search by ladders is as it was.
        let mut ladders = at;
        ladders.0.place_spelled = false;
        assert_eq!(placed(&ladders, invocation(10, 13)), none);
    }

    #[test]
    fn wp898_two_refused_places_or_one_without_a_reason_name_nothing() {
        let none = (Target::Unattributed, None);
        let hit = (Target::Unedited(range(6)), Some("refused_place".to_owned()));
        let mut two = refused();
        let longer = Site::Range(Range { path: PATH.to_vec(), lo: 6, hi: 9 });
        let mut ladder = two.2.sites[&range(6)].clone();
        two.2.sites.insert(longer.clone(), ladder.clone());
        assert_eq!(placed(&two, invocation(10, 13)), none);
        // A place that nothing was refused for does not count beside another.
        ladder.reasons.clear();
        two.2.sites.insert(longer, ladder.clone());
        assert_eq!(placed(&two, invocation(10, 13)), hit);
        let mut one = refused();
        one.2.sites.insert(range(6), ladder);
        assert_eq!(placed(&one, invocation(10, 13)), none);
    }

    #[test]
    fn wp898_an_edited_place_inside_the_invocation_goes_first() {
        let mut at = refused();
        let refused = at.2.sites.remove(&range(6)).unwrap();
        at.2.sites.insert(range(2), refused);
        // `b cc` has the refused `b` at its start and the write `cc` in it.
        let edited = (Target::Edited(range(4)), Some("expansion".to_owned()));
        assert_eq!(placed(&at, invocation(5, 9)), edited);
        let unedited = (Target::Unedited(range(2)), Some("refused_place".to_owned()));
        assert_eq!(placed(&at, invocation(5, 6)), unedited);
        // An invocation that ends inside a write does not contain it. The write is
        // at its start and has a refusal, and it is no place without an edit.
        at.2.sites.get_mut(&range(4)).unwrap().reasons.insert(slip_model::edits::Reason::Crossing);
        assert_eq!(placed(&at, invocation(7, 8)), (Target::Unattributed, None));
    }

    #[test]
    fn wp898_a_component_away_from_the_start_of_its_place_is_not_the_place() {
        let mut at = refused();
        let refused = at.2.sites.remove(&range(6)).unwrap();
        let wide = Range { path: PATH.to_vec(), lo: 5, hi: 7 };
        at.2.sites.insert(Site::Range(wide.clone()), refused);
        at.0.old_components.insert(wide.clone(), BTreeSet::from([(6, 7)]));
        assert_eq!(placed(&at, invocation(10, 13)), (Target::Unattributed, None));
        assert_eq!(placed(&at, invocation(9, 13)).0, Target::Unedited(Site::Range(wide)));
    }

    #[test]
    fn wp898_a_mark_of_its_own_goes_first() {
        let mut at = refused();
        let mut ladder = at.2.sites[&range(6)].clone();
        at.2.sites.insert(range(2), ladder.clone());
        ladder.reasons.clear();
        at.2.sites.insert(range(6), ladder);
        let mut error = diag(&[(Kind::Caret, 10), (Kind::Expansion, 5)]);
        error.sites[1].hi = 7;
        assert_eq!(placed(&at, error), (Target::Unedited(range(6)), None));
    }

    #[test]
    fn wp898_an_empty_place_is_no_place() {
        let mut at = refused();
        let ladder = at.2.sites.remove(&range(6)).unwrap();
        let other = b"/src/other.h".to_vec();
        at.0.files.insert(other.clone(), content(POST));
        at.2.sites.insert(Site::Range(Range { path: other.clone(), lo: 6, hi: 6 }), ladder);
        let mut error = invocation(6, 9);
        error.sites[0].file.path = other;
        error.sites[0].file.size = content(POST).size;
        error.sites[0].file.content = content(POST).content;
        assert_eq!(placed(&at, error), (Target::Unattributed, None));
    }

    /// The rows are those of the map worker. A name that two readers refused, or one
    /// reader twice, is one name.
    #[test]
    fn wp898_a_place_that_stands_for_two_names_is_ambiguous() {
        let mut at = refused();
        let rows = |names: &[&[u8]]| {
            let mut rows = slip_model::wire::Encoder::new();
            rows.count(names.len());
            for name in names {
                rows.bytes(PATH).uv(6).uv(7).bytes(name);
            }
            rows.into_bytes()
        };
        at.0.add_refused_names(&rows(&[b"c", b"c"])).unwrap();
        let hit = (Target::Unedited(range(6)), Some("refused_place".to_owned()));
        assert_eq!(placed(&at, invocation(10, 13)), hit);
        at.0.add_refused_names(&rows(&[b"d"])).unwrap();
        let ambiguous = (Target::Unattributed, Some("refused_place_ambiguous".to_owned()));
        assert_eq!(placed(&at, invocation(10, 13)), ambiguous);
        // A place whose names are not known is not taken.
        at.0.refused_names.clear();
        assert_eq!(placed(&at, invocation(10, 13)), (Target::Unattributed, None));
        assert!(at.0.add_refused_names(&rows(&[b"d"])[..4]).is_err());
    }

    #[test]
    fn wp603_a_finding_is_placed_where_its_token_was_written_in_the_judged_search_only() {
        let (mut survey, image, ladders, movers) = fixture();
        let at = |offset: u64, spelled| {
            let mut f = finding(0, offset + 1);
            f.location.as_mut().unwrap().post.source.as_mut().unwrap().spelled = spelled;
            f
        };
        // The expansion starts in the first write, the token is in the second.
        let nearer = at(1, Some(7));
        // The expansion starts in no write.
        let outside = at(5, Some(7));
        // The token is in no write, so the start of the expansion places it.
        let unwritten = at(1, Some(6));
        let old = Index::new(&survey, &image, &ladders, &movers);
        let targets = [&nearer, &outside, &unwritten].map(|f| old.finding(f));
        assert_eq!(
            targets,
            [Target::Edited(range(0)), Target::Unit(KEY), Target::Edited(range(0))]
        );
        survey.place_spelled = true;
        let judged = Index::new(&survey, &image, &ladders, &movers);
        let targets = [&nearer, &outside, &unwritten].map(|f| judged.finding(f));
        assert_eq!(targets, [4, 4, 0].map(|site| Target::Edited(range(site))));
        // A place that names no byte of its buffer names no site.
        assert_eq!(judged.finding(&at(5, None)), Target::Unit(KEY));
    }

    #[test]
    fn wp465_conflicting_finding_sites_are_listed_unattributed_and_never_accepted() {
        let (survey, image, ladders, movers) = fixture();
        let index = Index::new(&survey, &image, &ladders, &movers);
        // A change at B first differs at A in the old trace. The new
        // trace points at B. Choosing either by order would guess.
        let f = finding(1, 8);
        let target = index.finding(&f);
        let mut round = Round::default();
        round.add(Some(READER), "finding", target, finding_detail(&f));
        assert!(!round.can_accept());
        assert!(round.failures.is_empty() && round.units.is_empty());
        assert_eq!(round.unattributed, BTreeSet::from([READER]));
        assert_eq!(round.counts["unattributed"], 1);
        assert_eq!(round.rows.len(), 1);
    }

    #[test]
    fn wp465_wrong_first_blame_is_rechecked_against_the_remaining_write() {
        // Plant B's bad edit and a first comparison that points only at A.
        // With A undone, verify can still point at A in the base but at B
        // in the image. A stale index would refute A twice or pin the unit.
        let (survey, mut image, mut ladders, movers) = fixture();
        let bad = range(4);
        let wrong = range(0);
        for (round_id, expected) in [(1, wrong), (2, bad)] {
            let index = Index::new(&survey, &image, &ladders, &movers);
            let mut f = if round_id == 1 { finding(1, 2) } else { finding(1, 6) };
            f.location.as_mut().unwrap().post.source.as_mut().unwrap().buffer = image.files[0].post;
            let target = index.finding(&f);
            let mut round = Round::default();
            round.add(Some(READER), "finding", target, finding_detail(&f));
            assert!(!round.can_accept());
            assert_eq!(round.failures, BTreeMap::from([(expected.clone(), "finding")]));
            assert!(round.units.is_empty());
            assert!(ladders.advance(&expected));
            assert_eq!(ladders.sites[&expected].number(), 0);
            if round_id == 1 {
                let file = &mut image.files[0];
                file.spans.remove(1);
                file.spans[1].post_lo -= 2;
                file.spans[1].post_hi -= 2;
                file.post = content(b"+a b cc d\r\ne");
                image.validate().unwrap();
            }
        }
    }

    #[test]
    fn wp465_rejected_reader_without_direct_findings_is_counted_once() {
        use slip_model::declared::Declared;
        use slip_verify::run::{Header, Report};
        let (survey, image, ladders, movers) = fixture();
        // Derived and indeterminate mismatches yield no direct findings
        // (covered at the report boundary in run/migration.rs).
        let mut report = Report::new(
            Header {
                plan: KEY,
                round: 1,
                declared: KEY,
                rules: KEY,
                image: vec![],
                limit: 8,
                locate: 8,
                plan_observers: 1,
                run: vec![],
            },
            &Declared::none(),
        );
        report.enable_ladder_findings();
        let mut rejected = publication::Verdict::default();
        rejected.rejected.insert(READER, publication::Rejection::default());
        let mut round = Round::default();
        round.attribute(&survey, &image, &ladders, &movers, &rejected, &report, &Evidence::new());
        assert!(!round.can_accept());
        assert_eq!(round.unattributed, BTreeSet::from([READER]));
        let row = round.json_with_evidence(1, &KEY, Value::Null);
        assert_eq!(row.get("counts").unwrap().get("unattributed"), Some(&json_u64(1)));
        let [one] = row.get("refutations").unwrap().as_array().unwrap() else { panic!("{row:?}") };
        assert_eq!(one.get("reader"), Some(&digest(&READER)));
        assert_eq!(one.get("reason").unwrap().as_str(), Some("rejected_reader"));
        assert_eq!(one.get("blame").unwrap().as_str(), Some("unattributed"));
    }

    #[test]
    fn wp465_ambiguous_declarations_and_unchanged_names_do_not_select_a_subject() {
        let (mut survey, image, mut ladders, mut movers) = fixture();
        let other = Digest([19; 32]);
        movers.insert(other);
        survey.members.entry(PATH.to_vec()).or_default().insert(MemberUnit {
            lo: 6,
            hi: 7,
            key: other,
        });
        let original = ladders.sites[&range(2)].clone();
        ladders.sites.insert(range(6), original);
        let index = Index::new(&survey, &image, &ladders, &movers);
        // The point at 10 names two survey declarations sharing a span.
        // The general caret there only supplies an unedited site.
        for chain in [
            [(Kind::Declaration, 10), (Kind::Caret, 5)],
            [(Kind::Caret, 5), (Kind::Declaration, 10)],
        ] {
            assert_eq!(index.diagnostic(&diag(&chain)), Target::Unattributed);
        }
        for chain in [[(Kind::Frame, 5), (Kind::Frame, 10)], [(Kind::Frame, 10), (Kind::Frame, 5)]]
        {
            assert_eq!(index.diagnostic(&diag(&chain)), Target::Unattributed);
        }
        // 4 is just beyond the first edited spelling, 6 just beyond the
        // unchanged one. The next byte must not inherit either subject.
        for offset in [4, 6, 9, 11] {
            assert_eq!(index.diagnostic(&diag(&[(Kind::Caret, offset)])), Target::Unattributed);
        }
    }

    #[test]
    fn wp509_expansion_roots_require_live_writes_in_the_exact_buffer() {
        use super::super::sweep::ledger::Quality;
        let (mut survey, image, ladders, movers) = fixture();
        survey.body_locations.entry(range(0)).or_default().insert((PATH.to_vec(), 6, 7));
        let index = Index::new(&survey, &image, &ladders, &movers);
        let judge = |d| {
            let mut round = Round::default();
            let unit = UnitEvidence { diagnostics: vec![d], ..UnitEvidence::default() };
            round.diagnostics(READER, &unit, &index, &ladders);
            round
        };
        let mut both = diag(&[(Kind::Expansion, 1)]);
        both.sites[0].hi = 9;
        let round = judge(both.clone());
        assert_eq!(round.failures.len(), 2);
        assert!(!round.first.contains_key(&READER));
        for at in [range(0), range(4)] {
            assert_eq!(round.sites[&at].quality(), Quality::Root);
            assert_eq!(round.sites[&at].first, Some(true));
            assert_eq!(round.sites[&at].helped, BTreeSet::from([READER]));
        }
        let mut exact = both.clone();
        exact.sites.extend(diag(&[(Kind::Caret, 7)]).sites);
        let round = judge(exact);
        assert_eq!(round.first[&READER], Target::Edited(range(4)));
        assert_eq!(round.sites.len(), 1);
        assert_eq!(round.sites[&range(4)].quality(), Quality::Root);
        // A stale image, a partial crossing, or an invocation containing
        // only a body delivery cannot nominate an argument.
        let mut stale = both.clone();
        stale.sites[0].file.content = KEY;
        assert!(judge(stale).unattributed.contains(&READER));
        for (lo, hi) in [(2, 8), (9, 12)] {
            both.sites[0].lo = lo;
            both.sites[0].hi = hi;
            assert!(judge(both.clone()).unattributed.contains(&READER));
        }
    }

    #[test]
    fn wp509_multi_hit_follow_never_claims_help_or_downgrades_a_root() {
        use super::super::sweep::ledger::Quality;
        let (survey, image, ladders, movers) = fixture();
        let index = Index::new(&survey, &image, &ladders, &movers);
        let mut first = diag(&[(Kind::Caret, 2)]);
        first.message = "a".into();
        let mut both = diag(&[(Kind::Expansion, 1)]);
        both.sites[0].hi = 9;
        both.message = "z".into();
        let mut unit =
            UnitEvidence { diagnostics: vec![first, both.clone()], ..Default::default() };
        let mut round = Round::default();
        round.diagnostics(READER, &unit, &index, &ladders);
        assert_eq!(round.first[&READER], Target::Edited(range(0)));
        assert_eq!(round.sites[&range(0)].quality(), Quality::Root);
        assert_eq!(round.sites[&range(0)].helped, BTreeSet::from([READER]));
        let later = &round.sites[&range(4)];
        assert_eq!(later.readers, BTreeSet::from([READER]));
        assert_eq!(later.first, Some(false));
        assert_eq!(later.quality(), Quality::Follow);
        assert!(later.helped.is_empty());

        let other = Digest([17; 32]);
        unit.diagnostics = vec![both];
        round.diagnostics(other, &unit, &index, &ladders);
        assert!(!round.first.contains_key(&other));
        assert_eq!(round.sites[&range(0)].helped, BTreeSet::from([READER, other]));
        assert_eq!(round.sites[&range(4)].helped, BTreeSet::from([other]));
        assert_eq!(round.sites[&range(4)].quality(), Quality::Root);
    }

    #[test]
    fn wp509_root_is_the_first_emitted_diagnostic_in_any_reader() {
        use super::super::sweep::ledger::Quality;
        let (survey, image, ladders, movers) = fixture();
        let index = Index::new(&survey, &image, &ladders, &movers);
        let mut first = diag(&[(Kind::Caret, 2)]);
        first.message = "z".into();
        let later = diag(&[(Kind::Frame, 7)]);
        let mut unit =
            UnitEvidence { diagnostics: vec![first, later.clone()], ..UnitEvidence::default() };
        let mut round = Round::default();
        round.diagnostics(READER, &unit, &index, &ladders);
        assert_eq!(round.first[&READER], Target::Edited(range(0)));
        assert_eq!(round.sites[&range(0)].quality(), Quality::Root);
        assert_eq!(round.sites[&range(4)].quality(), Quality::Follow);
        assert!(round.sites[&range(4)].helped.is_empty());
        unit.diagnostics = vec![later];
        let other = Digest([17; 32]);
        round.diagnostics(other, &unit, &index, &ladders);
        assert_eq!(round.sites[&range(4)].quality(), Quality::Root);
        assert_eq!(round.sites[&range(4)].helped, BTreeSet::from([other]));
    }

    #[test]
    fn wp465_order_and_multiplicity_do_not_change_blame_or_coverage() {
        let (survey, image, ladders, movers) = fixture();
        let index = Index::new(&survey, &image, &ladders, &movers);
        let mut errors = vec![
            diag(&[(Kind::Caret, 2)]),
            diag(&[]),
            diag(&[(Kind::Frame, 7)]),
            diag(&[(Kind::Caret, 2)]),
        ];
        let run = |errors: Vec<Diagnostic>| {
            let unit =
                UnitEvidence { cut_short: true, diagnostics: errors, ..UnitEvidence::default() };
            let mut round = Round::default();
            round.coverage(&Evidence::from([(READER, unit.clone())]));
            round.diagnostics(READER, &unit, &index, &ladders);
            assert_eq!(round.failures.keys().cloned().collect::<Vec<_>>(), [range(0), range(4)]);
            assert_eq!(round.counts["unattributed"], 1);
            assert_eq!(round.counts["edited"], 3);
            assert_eq!(round.rows.len(), 4);
            assert_eq!(round.no_verdict, BTreeSet::from([READER]));
            assert!(!round.can_accept());
            let report = round.json_with_evidence(1, &KEY, Value::Null);
            assert!(!round.can_accept());
            report
        };
        let forward = run(errors.clone());
        errors.reverse();
        assert_eq!(forward, run(errors));
    }

    #[test]
    fn wp465_cut_reader_retries_without_a_step_and_never_confirms_the_unseen_site() {
        let mut round = Round::default();
        round.coverage(&Evidence::from([(
            READER,
            UnitEvidence { cut_short: true, diagnostics: vec![], ..UnitEvidence::default() },
        )]));
        assert_eq!(round.no_verdict, BTreeSet::from([READER]));
        assert!(!round.can_accept());
        assert!(round.retry(false));
        let mut next = Round::default();
        next.coverage(&Evidence::new());
        assert!(next.can_accept());
        assert!(!next.retry(false));
    }

    #[test]
    fn wp471_made_key_does_not_prove_the_declarations_file() {
        use crate::migrate_run::issues::{Issue, Source};
        let (mut survey, image, ladders, movers) = fixture();
        let header = b"/src/unchanged.h";
        survey.files.insert(header.to_vec(), content(PRE));
        let member = Digest([5; 32]);
        survey.units.entry(member).or_default().insert(KEY);
        let index = Index::new(&survey, &image, &ladders, &movers);
        let made = |file: &[u8]| Source::Made { file: file.to_vec(), key: member };
        assert_eq!(index.issue(&made(PATH)), Target::Unit(KEY));
        assert_eq!(index.issue(&made(header)), Target::Unit(KEY));

        // Even an unambiguous moving key in a known unit cannot establish
        // that the made declaration came from a file read on either side.
        let issue = Issue::new("ownership_merge", made(b"/outside/unchanged.h"), vec![]);
        let mut blame = Round::default();
        blame.issues(&index, &[issue], 3);
        assert_eq!(blame.issue_stop(), Some("unattributed_ownership"));
        assert!(!blame.can_accept());
        assert!(blame.units.is_empty());
        assert_eq!(blame.refutations[0].entity, None);
        assert_eq!(blame.counts["unattributed"], 1);
    }

    #[test]
    fn wp553_pending_charges_only_the_changed_definition_not_its_same_key_neighbor() {
        use crate::migrate_run::issues::{Issue, Source};
        let (survey, image, ladders, movers) = fixture();
        let index = Index::new(&survey, &image, &ladders, &movers);
        // The edits at 0 and 4 share KEY. Each changed group names just
        // one post span. Neither the sibling nor the shared key is blamed.
        for (lo, hi, at) in [(7, 9, 4), (1, 4, 0)] {
            let mut blame = Round::default();
            let issue =
                Issue::new("ownership_pending", Source::Pending { file: 0, lo, hi }, vec![]);
            blame.issues(&index, &[issue], 3);
            assert_eq!(blame.failures, BTreeMap::from([(range(at), "ownership_pending")]));
            assert!(blame.units.is_empty());
            assert_eq!(blame.issue_stop(), None);
            assert!(!blame.can_accept());
        }
    }

    #[test]
    fn wp471_pending_uses_the_applied_span_without_a_key_fallback() {
        use crate::migrate_run::issues::{Issue, Source};
        let (survey, image, ladders, movers) = fixture();
        let index = Index::new(&survey, &image, &ladders, &movers);
        let pending = |lo, hi| Source::Pending { file: 0, lo, hi };
        assert_eq!(index.issue(&pending(7, 9)), Target::Edited(range(4)));
        // The declaration at pre-image offset 6 now starts at 10.
        // A nearby declaration does not identify the write to a directive.
        let mut blame = Round::default();
        let issue = Issue::new("ownership_pending", pending(10, 11), vec![]);
        blame.issues(&index, &[issue], 3);
        assert_eq!(blame.issue_stop(), Some("unattributed_ownership"));
        assert!(blame.units.is_empty() && blame.failures.is_empty());
    }

    #[test]
    fn wp471_spelling_uses_the_post_slot_before_its_expected_unit() {
        use crate::migrate_run::issues::Source;
        let (survey, image, ladders, movers) = fixture();
        let index = Index::new(&survey, &image, &ladders, &movers);
        let target = |lo, hi, key| index.issue(&Source::Spelling { file: 0, lo, hi, key });
        assert_eq!(target(7, 9, KEY), Target::Edited(range(4)));
        assert_eq!(target(5, 6, KEY), Target::Unedited(range(2)));
        assert_eq!(target(10, 11, KEY), Target::Unit(KEY));
        assert_eq!(target(10, 11, READER), Target::Unattributed);
    }

    #[test]
    fn wp465_only_the_units_unique_own_tag_can_request_a_cut() {
        use slip_model::declared::Declared;
        use slip_verify::run::{Header, Report};
        let (survey, image, mut ladders, movers) = fixture();
        let mut report = Report::new(
            Header {
                plan: KEY,
                round: 1,
                declared: KEY,
                rules: KEY,
                image: vec![],
                limit: 8,
                locate: 8,
                plan_observers: 1,
                run: vec![],
            },
            &Declared::none(),
        );
        report.enable_ladder_findings();
        let mut rejected = publication::Verdict::default();
        rejected.rejected.insert(READER, publication::Rejection::default());

        let evidence = Evidence::from([(
            READER,
            UnitEvidence {
                openings: BTreeMap::new(),
                declared: Vec::new(),
                cut_short: false,
                diagnostics: vec![diag(&[(Kind::Caret, 5), (Kind::Declaration, 10)])],
            },
        )]);
        for (reader, ordinal, writer, shared, multiple, permit) in [
            (READER, 0, KEY, false, false, true),
            (KEY, 0, KEY, false, false, false),
            (READER, 1, KEY, false, false, false),
            (READER, 0, READER, false, false, false),
            (READER, 0, KEY, true, false, false),
            (READER, 0, KEY, false, true, false),
        ] {
            let mut round = Round::default();
            let mut tags = BTreeSet::from([(writer, range(2))]);
            if multiple {
                tags.insert((writer, range(4)));
            }
            let subjects = &mut ladders.sites.get_mut(&range(2)).unwrap().subjects;
            *subjects = BTreeSet::from([KEY]).into();
            if shared {
                std::sync::Arc::make_mut(subjects).insert(READER);
            }
            round.tags.insert((reader, ordinal), tags);
            round.attribute(&survey, &image, &ladders, &movers, &rejected, &report, &evidence);
            assert!(round.units.contains_key(&KEY));
            round.place_tag_repairs();
            assert_eq!(round.units.contains_key(&KEY), !permit);
            assert_eq!(round.failures.contains_key(&range(2)), permit);
        }
    }

    #[test]
    fn wp465_tag_cut_requires_matching_diagnostic_ordinal() {
        use slip_model::declared::Declared;
        use slip_verify::run::{Header, Report};
        let (survey, image, mut ladders, movers) = fixture();
        let mut report = Report::new(
            Header {
                plan: KEY,
                round: 1,
                declared: KEY,
                rules: KEY,
                image: vec![],
                limit: 8,
                locate: 8,
                plan_observers: 1,
                run: vec![],
            },
            &Declared::none(),
        );
        report.enable_ladder_findings();
        let mut rejected = publication::Verdict::default();
        rejected.rejected.insert(READER, publication::Rejection::default());
        ladders.sites.get_mut(&range(2)).unwrap().subjects = BTreeSet::from([KEY]).into();

        // Diagnostic 0 does not target a unit; diagnostic 1 names KEY's unit.
        // A tag hit recorded on diagnostic 0 must not be credited to diagnostic 1.
        // Caret 5 sorts before caret 9. Ledger credit and tags both use the
        // original ordinal, even though the unit sorts first in the report.
        let evidence = Evidence::from([(
            READER,
            UnitEvidence {
                openings: BTreeMap::new(),
                declared: Vec::new(),
                cut_short: false,
                diagnostics: vec![
                    diag(&[(Kind::Caret, 9)]),
                    diag(&[(Kind::Caret, 5), (Kind::Declaration, 10)]),
                ],
            },
        )]);
        for (tag_ordinal, permit) in [(0, false), (1, true)] {
            let mut round = Round::default();
            round.tags.insert((READER, tag_ordinal), BTreeSet::from([(KEY, range(2))]));
            round.attribute(&survey, &image, &ladders, &movers, &rejected, &report, &evidence);
            assert!(round.units.contains_key(&KEY));
            assert_eq!(round.rows[0].get("blame"), Some(&Value::Str("unit".into())));
            assert_eq!(round.first[&READER], Target::Unattributed);
            assert!(!round.declarations[&KEY].helped.contains(&READER));
            round.place_tag_repairs();
            assert_eq!(round.units.contains_key(&KEY), !permit, "ordinal {tag_ordinal}");
            assert_eq!(round.failures.contains_key(&range(2)), permit, "ordinal {tag_ordinal}");
        }
    }
}
