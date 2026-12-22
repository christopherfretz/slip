//! WP-465. Join each piece of judge evidence independently against the exact
//! image the worker read. No tokenization or lookup is done here.

pub(super) mod directives;
mod issues;
mod rejections;
mod routes;
pub(super) use rejections::Rows;

use std::collections::{BTreeMap, BTreeSet};

use slip_apply::Blobs as _;
use slip_exec::store::Store;

use slip_model::json::Value;
use slip_model::migrate::{
    FACT_KIND_MEMBERS, FACT_KIND_ROOT_ENTITIES, FactBlob, MemberUnit, MembersFact, RootEntitiesFact,
};
use slip_model::overlay::{Content, Overlay};
use slip_model::verdict::{Finding, Site as Mark};
use slip_model::{Digest, Shard};
use slip_reduce::ladder::{Ladders, Site};

use super::{json_obj, json_u64, map_to_json, publication, sweep::coordinates};
use crate::commands::{Failure, Result};
use crate::transform::store::StoreBlobs;
use crate::verify_diagnostics::{Diagnostic, Diagnostics as Evidence, Kind};

type DirectivePaths = BTreeMap<(Vec<u8>, u64), BTreeSet<Vec<Vec<u8>>>>;

#[derive(Default)]
pub(super) struct GeneratedUnits {
    pub declarations: BTreeSet<Digest>,
    pub referenced: BTreeSet<Digest>,
    pub openings: BTreeSet<Vec<Vec<u8>>>,
}

/// Facts from the adopted survey, including unchanged files omitted from
/// the overlay. A declaration note can name a unit even when its name
/// needed no edit. Only Kiln's declaration records supply that relation.
#[derive(Default)]
pub(super) struct Survey {
    pub generated: BTreeMap<Vec<u8>, GeneratedUnits>,
    pub stringized: BTreeMap<(Vec<u8>, u64), BTreeSet<Site>>,
    pub directives: DirectivePaths,
    pub directive_uses: BTreeMap<(Vec<u8>, u64), DirectiveUses>,
    pub alias_slots: BTreeSet<Site>,
    pub old_components: BTreeMap<slip_reduce::ladder::Range, BTreeSet<(u64, u64)>>,
    pub directive_sites: BTreeMap<(Vec<u8>, u64), Site>,
    pub pending_sites: BTreeMap<Digest, Option<super::pending::Survey>>,
    pub body_locations: BTreeMap<Site, BTreeSet<(Vec<u8>, u64, u64)>>,
    /// Invocation file, invocation offset and member key for each
    /// declaration delivered by a definition. All in base coordinates.
    pub deliveries: BTreeMap<Site, BTreeSet<(Vec<u8>, u64, Digest)>>,
    seen: BTreeSet<Digest>,
    pub(super) openings: BTreeSet<Site>,
    files: BTreeMap<Vec<u8>, Content>,
    members: BTreeMap<Vec<u8>, BTreeSet<MemberUnit>>,
    units: BTreeMap<Digest, BTreeSet<Digest>>,
}

/// Positive Kiln lookup evidence from every survey blob of this file.
/// Unknown witnesses add no positive answer. The judge checks the image.
#[derive(Default)]
pub(super) struct DirectiveUses {
    pub keys: BTreeSet<Digest>,
    pub unkeyed: bool,
}

impl Survey {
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
                    let at = (blob.file.clone(), d.file_offset);
                    self.directives.entry(at.clone()).or_default().insert(d.nominated);
                    let uses = self.directive_uses.entry(at).or_default();
                    uses.keys.extend(d.reached);
                    uses.unkeyed |= d.reached_unkeyed;
                    if let slip_model::migrate::DirectiveWitnessRecord::Exact {
                        keys,
                        unkeyed,
                        ..
                    } = d.witnesses
                    {
                        uses.keys.extend(keys);
                        uses.unkeyed |= unkeyed;
                    }
                }
            }
            let mut generated =
                if let Some(row) = blob.row(slip_model::migrate::FACT_KIND_GENERATED) {
                    let fact =
                        slip_model::migrate::GeneratedFact::from_bytes(row).map_err(malformed)?;
                    let recorded = self.generated.entry(blob.file.clone()).or_default();
                    recorded.referenced.extend(fact.referenced_keys);
                    Some(recorded)
                } else {
                    None
                };
            if let Some(row) = blob.row(FACT_KIND_MEMBERS) {
                let members = self.members.entry(blob.file.clone()).or_default();
                for opening in MembersFact::from_bytes(row).map_err(malformed)?.openings {
                    if let Some((lo, hi)) = opening.name {
                        self.openings.insert(super::sweep::site(&blob.file, lo, hi));
                    }
                    if let Some(recorded) = generated.as_mut() {
                        recorded.openings.insert(opening.namespace_path);
                    }
                    members.extend(opening.members);
                }
            }
            if let Some(row) = blob.row(FACT_KIND_ROOT_ENTITIES) {
                for e in RootEntitiesFact::from_bytes(row).map_err(malformed)?.entities {
                    if let Some(recorded) = generated.as_mut() {
                        recorded.declarations.insert(e.unit);
                    }
                    self.units.entry(e.key).or_default().insert(e.unit);
                }
            }
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn with_units(pairs: &[(Digest, Digest)]) -> Self {
        let mut survey = Self::default();
        for &(key, unit) in pairs {
            survey.units.entry(key).or_default().insert(unit);
        }
        survey
    }

    pub fn unit(&self, key: Digest) -> Option<Digest> {
        let Some(units) = self.units.get(&key) else { return Some(key) };
        (units.len() == 1).then(|| *units.first().unwrap())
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
}

impl<'a> Index<'a> {
    fn new(
        survey: &'a Survey,
        image: &'a Overlay,
        ladders: &'a Ladders,
        movers: &'a BTreeSet<Digest>,
    ) -> Self {
        let mut this = Self {
            deliveries: BTreeMap::new(),
            pre: BTreeMap::new(),
            post: BTreeMap::new(),
            survey,
            image,
            movers,
        };
        for (site, ladder) in &ladders.sites {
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
                        this.pre.entry(path).or_default().push(Interval {
                            lo,
                            hi,
                            site,
                            edited,
                            delivery: false,
                        });
                        this.post.entry(path).or_default().push(Interval {
                            lo: a,
                            hi: b,
                            site,
                            edited,
                            delivery: false,
                        });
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
                    found.edited.entry(2).or_default().extend(sites.iter().copied().cloned());
                }
                found.units.insert(member.key);
            }
        }
    }

    fn diagnostic(&self, d: &Diagnostic) -> Target {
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
                Kind::Subject | Kind::Caret => 0,
                Kind::Frame => 1,
                Kind::Declaration => {
                    // A later conflict can point only to the import in
                    // a declaration note. The import is an actual edit
                    // with recorded origins, unlike a bare declaration.
                    for row in self.post.get(at.path).into_iter().flatten() {
                        if row.edited
                            && self.survey.alias_slots.contains(row.site)
                            && at.names(row.lo, row.hi)
                        {
                            found.edited.entry(2).or_default().insert(row.site.clone());
                        }
                    }
                    self.declaration(&mut found, at);
                    continue;
                }
                Kind::Range | Kind::Note | Kind::Expansion | Kind::StringizedToken => continue,
            };
            self.add(&mut found, at, rank);
        }
        found.resolve()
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
            self.add(&mut found, Address { path, lo: point.offset, hi: point.offset, post }, 0);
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

fn finding_detail(f: &Finding) -> Value {
    json_obj(vec![
        ("kind", Value::Str(format!("{:?}", f.kind))),
        ("key", f.key.as_ref().map_or(Value::Null, digest)),
        ("file", text(&f.file)),
        ("pre", f.location.as_ref().map_or(Value::Null, |w| mark(&w.pre))),
        ("post", f.location.as_ref().map_or(Value::Null, |w| mark(&w.post))),
    ])
}

fn diagnostic_detail(d: &Diagnostic) -> Value {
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

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum Vote {
    Diagnostic,
    Finding(Digest),
    Binding,
}

#[derive(Clone, Default)]
pub(super) struct Signals {
    pub counts: BTreeMap<(Digest, Vote), usize>,
    pub readers: BTreeSet<Digest>,
    pub helped: BTreeSet<Digest>,
    pub first: Option<bool>,
    pub vote: bool,
}

impl Signals {
    pub fn quality(&self) -> super::sweep::ledger::Quality {
        use super::sweep::ledger::Quality;
        match (self.vote, self.first) {
            (true, _) => Quality::Vote,
            (_, Some(true)) => Quality::Root,
            (_, Some(false) | None) => Quality::Follow,
        }
    }
}

#[derive(Default)]
pub(super) struct Round {
    pub context_missing: Vec<Value>,
    pub absent_parents: BTreeSet<usize>,
    pub sites: BTreeMap<Site, Signals>,
    pub declarations: BTreeMap<Digest, Signals>,
    pub first: BTreeMap<Digest, Target>,
    pub written: BTreeSet<Site>,
    pub finding_keys: BTreeMap<Digest, BTreeSet<Digest>>,
    // Ordinary spelling slot -> observer -> actual binding, from this
    // comparison only. Diagnostics and findings cannot populate it.
    pub failed_bindings: BTreeMap<u64, BTreeMap<Digest, Digest>>,
    pub routes: BTreeMap<Site, BTreeMap<Digest, BTreeSet<Site>>>,
    pub newly_rejected: Vec<Value>,
    pub rejection_rows: Rows,
    // Stable diagnostic identities include normalized spans and preserve repeats.
    pub diagnostic_rows: BTreeMap<(Digest, Digest), usize>,
    /// Sites already identified by the judge for a stable diagnostic row.
    pub diagnostic_sites: BTreeMap<(Digest, Digest), BTreeSet<Site>>,
    pub unlocated: BTreeMap<(Digest, usize), Digest>,
    pub unedited_diagnostics: BTreeMap<(Digest, usize), (Digest, Site)>,
    pub new_unlocated: BTreeSet<Digest>,
    pub uncharged: BTreeSet<Digest>,
    pub isolation: Option<Value>,
    pub reused_from: Option<u64>,
    pub traced_sites: Vec<Value>,
    pub elements: Vec<Value>,
    pub splits: BTreeMap<Site, BTreeSet<directives::Split>>,
    pub failures: BTreeMap<Site, &'static str>,
    pub units: BTreeMap<Digest, &'static str>,
    pub unattributed: BTreeSet<Digest>,
    pub(super) no_verdict: BTreeSet<Digest>,
    unplaced: BTreeSet<&'static str>,
    pub refutations: Vec<super::issues::Issue>,
    rows: Vec<Value>,
    counts: BTreeMap<String, u64>,
    unplaced_rows: BTreeMap<&'static str, Vec<Value>>,
}

impl Round {
    pub fn report_unplaced(&mut self) {
        for (index, row) in self.rows.iter().enumerate() {
            if row.get("blame").and_then(Value::as_str) != Some("unattributed") {
                continue;
            }
            let cause = match row.get("reason").and_then(Value::as_str) {
                Some("diagnostic") => "no_unique_preimage_site",
                Some("finding") => "no_unique_finding_target",
                Some("rejected_reader") => "no_judge_record",
                _ => "no_ownership_or_spelling_target",
            };
            self.unplaced_rows.entry(cause).or_default().push(json_u64(index as u64));
        }
    }

    pub fn exclude_sites(&mut self, excluded: &BTreeSet<Site>) {
        if excluded.is_empty() {
            return;
        }
        for at in excluded {
            self.failures.remove(at);
            self.sites.remove(at);
        }
        let locations: Vec<_> = excluded.iter().map(location).collect();
        self.rows.retain(|row| {
            if row.get("target").is_some_and(|target| locations.contains(target)) {
                if let Some(Value::Str(class)) = row.get("blame")
                    && let Some(count) = self.counts.get_mut(class)
                {
                    *count -= 1;
                }
                return false;
            }
            true
        });
    }

    pub fn repair_vote(&mut self, at: &Site, readers: &BTreeSet<Digest>) {
        let row = self.sites.entry(at.clone()).or_default();
        row.vote = true;
        row.readers.extend(readers);
        // This projects an existing rejection to the responsible repair.
        // Its diagnostic or finding already counts at the observed site.
        row.helped.extend(readers);
        self.failures.entry(at.clone()).or_insert("repair");
    }

    pub fn missing_import(&mut self, slot: Site) {
        self.add(None, "created_import_missing", Target::Edited(slot), Value::Null);
    }

    pub fn binding(&mut self, at: Site, written: bool) {
        self.add(
            None,
            "binding",
            if written { Target::Edited(at) } else { Target::Unedited(at) },
            Value::Null,
        );
    }

    fn signals(&mut self, target: &Target) -> Option<&mut Signals> {
        match target {
            Target::Edited(at) | Target::Unedited(at) => {
                Some(self.sites.entry(at.clone()).or_default())
            }
            Target::Unit(k) => Some(self.declarations.entry(*k).or_default()),
            Target::Unattributed => None,
        }
    }

    fn add(&mut self, reader: Option<Digest>, reason: &'static str, target: Target, detail: Value) {
        let name = target.name();
        let signals = self.signals(&target);
        if let Some(signals) = signals {
            signals.readers.extend(reader);
            // A placed ownership issue is a direct judgment on the
            // declaration, never a secondary parser diagnostic.
            if matches!(reason, "finding" | "binding" | "spelling" | "created_import_missing")
                || reason.starts_with("ownership_")
            {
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
                self.units.insert(key, reason);
                digest(&key)
            }
            Target::Unattributed => {
                self.unattributed.extend(reader);
                Value::Null
            }
        };
        *self.counts.entry(name.into()).or_default() += 1;
        self.rows.push(json_obj(vec![
            ("reader", reader.as_ref().map_or(Value::Null, digest)),
            ("reason", Value::Str(reason.into())),
            ("blame", Value::Str(name.into())),
            ("target", value),
            ("evidence", detail),
        ]));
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
        evidence: &crate::verify_diagnostics::Evidence,
    ) {
        // Candidate slot comparisons supplied these exact observers
        // before any diagnostic, finding or repair votes were added.
        for s in self.sites.values_mut() {
            for &reader in &s.helped {
                s.counts.insert((reader, Vote::Binding), 1);
            }
        }
        self.coverage(&evidence.diagnosed);
        if rejected.accepts() {
            return;
        }
        let index = Index::new(survey, image, ladders, movers);
        self.issues(&index, &rejected.issues, rejected.verify_round);
        for &id in rejected.rejected.keys() {
            let before = self.rows.len();
            if let Some(unit) = evidence.diagnosed.get(&id) {
                self.diagnostics(id, unit, &index);
            }
            let findings = report.ladder_findings(&id);
            if let Some(routes) = evidence.routes.get(&id) {
                self.routes(&index, id, evidence.diagnosed.get(&id), findings, routes);
            }
            let pairs = index.split_pairs(findings);
            for (i, f) in findings.iter().enumerate() {
                use slip_model::verdict::FindingKind::{Added, Changed, Removed};
                if matches!(f.kind, Changed | Added | Removed)
                    && let Some(key) = f.key
                {
                    let keys = self.finding_keys.entry(id).or_default();
                    keys.insert(key);
                    keys.extend(survey.unit(key));
                }
                let target = if let Some((at, pair)) = pairs.get(&i) {
                    self.splits.entry(at.clone()).or_default().insert(pair.clone());
                    Target::Edited(at.clone())
                } else if let Some(at) = index.nomination(f, ladders) {
                    Target::Edited(at)
                } else {
                    index.finding(f)
                };
                let row = self.rejection_rows.finding(id, f, image);
                if let Some(signals) = self.signals(&target) {
                    *signals.counts.entry((id, Vote::Finding(row))).or_default() += 1;
                }
                self.add(Some(id), "finding", target, finding_detail(f));
            }
            if self.rows.len() == before {
                self.add(Some(id), "rejected_reader", Target::Unattributed, Value::Null);
            }
        }
    }

    fn diagnostics(
        &mut self,
        id: Digest,
        unit: &crate::verify_diagnostics::UnitEvidence,
        index: &Index<'_>,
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
            let row = self.rejection_rows.diagnostic(id, d, index.image);
            *self.diagnostic_rows.entry((id, row)).or_default() += 1;
            let mut target = index.diagnostic(d);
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
                }
                if hits.len() > 1 {
                    // One diagnostic can refute several live writes. None
                    // of those sites alone owns the first diagnostic.
                    self.diagnostic_sites
                        .entry((id, row))
                        .or_default()
                        .extend(hits.iter().cloned());
                    for at in hits {
                        let signals = self.sites.entry(at.clone()).or_default();
                        signals.vote = true;
                        signals.helped.insert(id);
                        self.add(Some(id), "diagnostic", Target::Edited(at), detail.clone());
                    }
                    continue;
                }
                target = Target::Edited(hits.into_iter().next().unwrap());
            }
            if first {
                if !unit.cut_short
                    && let Target::Edited(slot) = &target
                    && d.sites.iter().any(|p| {
                        matches!(p.kind, Kind::Caret | Kind::Subject)
                            && index.route_change(p).as_ref() == Some(slot)
                    })
                {
                    self.written.insert(slot.clone());
                }
                self.first.insert(id, target.clone());
            }
            if let Target::Edited(at) | Target::Unedited(at) = &target {
                self.diagnostic_sites.entry((id, row)).or_default().insert(at.clone());
            }
            if let Some(signals) = self.signals(&target) {
                *signals.counts.entry((id, Vote::Diagnostic)).or_default() += 1;
                signals.first = Some(first || signals.first == Some(true));
                if first {
                    signals.helped.insert(id);
                }
            }
            if !unit.cut_short {
                match &target {
                    Target::Unattributed => {
                        self.unlocated.insert((id, ordinal), row);
                    }
                    Target::Unedited(at) => {
                        self.unedited_diagnostics.insert((id, ordinal), (row, at.clone()));
                    }
                    _ => {}
                }
            }
            self.add(Some(id), "diagnostic", target, detail);
        }
    }

    fn coverage(&mut self, evidence: &Evidence) {
        self.no_verdict.extend(evidence.iter().filter_map(|(&id, u)| u.cut_short.then_some(id)));
    }

    pub fn can_accept(&self) -> bool {
        self.no_verdict.is_empty() && self.counts.values().all(|&n| n == 0)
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
        if let (Some(round), Some(Value::Object(row))) = (self.reused_from, self.isolation.as_mut())
        {
            row.push(("reused_from".into(), json_u64(round)));
        }
        for class in ["edited", "unit", "unedited", "unattributed"] {
            self.counts.entry(class.into()).or_default();
        }
        let mut fields = vec![
            ("verify_round", json_u64(round)),
            ("overlay", digest(overlay)),
            ("run_wide", evidence),
            ("newly_rejected", Value::Array(std::mem::take(&mut self.newly_rejected))),
            ("uncharged_newly_rejected", json_u64(self.uncharged.len() as u64)),
            ("isolation", self.isolation.take().unwrap_or(Value::Null)),
            ("traced_sites", Value::Array(std::mem::take(&mut self.traced_sites))),
            ("trial_elements", Value::Array(std::mem::take(&mut self.elements))),
            ("scheduled_without_context", Value::Bool(!self.context_missing.is_empty())),
            ("context_missing", Value::Array(std::mem::take(&mut self.context_missing))),
            ("counts", map_to_json(&self.counts)),
            ("sites_refuted", json_u64(self.failures.len() as u64)),
            ("units_refuted", json_u64(self.units.len() as u64)),
            ("no_verdict", Value::Array(self.no_verdict.iter().map(digest).collect())),
            ("refutations", Value::Array(std::mem::take(&mut self.rows))),
        ];
        if !self.unplaced_rows.is_empty() {
            // Preserve the judge rows verbatim, including on a terminal
            // replay. Row indices point to the exact original evidence.
            let causes = std::mem::take(&mut self.unplaced_rows)
                .into_iter()
                .map(|(cause, rows)| {
                    (
                        cause,
                        json_obj(vec![
                            ("count", json_u64(rows.len() as u64)),
                            ("rows", Value::Array(rows)),
                        ]),
                    )
                })
                .collect();
            fields.push(("unattributed_by_cause", json_obj(causes)));
            fields.push((
                "unattributed_only",
                Value::Bool(self.counts.iter().all(|(kind, n)| kind == "unattributed" || *n == 0)),
            ));
        }
        json_obj(fields)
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
    use slip_reduce::ladder::{Base, Insertion, Piece, Proposal, Proposals, Range, Rung};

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

    fn point(lo: u32, hi: u32) -> Written {
        Written {
            file: FileRef {
                path: PATH.to_vec(),
                content: content_digest(POST),
                size: POST.len() as u64,
            },
            lo,
            hi,
            kind: Kind::Range,
        }
    }

    #[test]
    fn wp517_only_the_first_diagnostic_can_reject_a_routed_lookup() {
        use crate::verify_diagnostics::Route;

        let (survey, image, ladders, movers) = fixture();
        let index = Index::new(&survey, &image, &ladders, &movers);
        let route = Route { lookup: point(5, 6), change: point(0, 1), directive: false };
        let slot = index.route_change(&route.change).unwrap();
        let votes = |diagnostics| {
            let evidence = UnitEvidence { diagnostics, ..Default::default() };
            let mut blame = Round::default();
            blame.routes(&index, READER, Some(&evidence), &[], std::slice::from_ref(&route));
            blame.routes
        };
        for kind in [Kind::Caret, Kind::Subject] {
            let at_lookup = diag(&[(kind, 5)]);
            assert_eq!(votes(vec![at_lookup.clone()])[&slot][&READER], BTreeSet::from([range(2)]));
            let elsewhere = diag(&[(Kind::Caret, 10)]);
            assert!(votes(vec![elsewhere, at_lookup]).is_empty());
        }
    }

    #[test]
    fn wp517_route_requires_the_same_reader_buffer_binding_and_changed_introduction() {
        use crate::verify_diagnostics::Route;
        use slip_model::overlay::Obligation;

        let (survey, mut image, ladders, movers) = fixture();
        image.spellings.push(Obligation { file: 0, lo: 5, hi: 6, key: KEY });
        image.validate().unwrap();
        let index = Index::new(&survey, &image, &ladders, &movers);
        let vote = |reader, lookup: Written, change, cut| {
            let mut blame = Round::default();
            blame.failed_bindings.insert(0, BTreeMap::from([(READER, Digest([5; 32]))]));
            let evidence = UnitEvidence { cut_short: cut, ..Default::default() };
            blame.routes(
                &index,
                reader,
                Some(&evidence),
                &[],
                &[Route { lookup, change, directive: false }],
            );
            blame.routes
        };
        let lookup = point(5, 6);
        let insertion = point(0, 1);
        let slot = index.route_change(&insertion).unwrap();
        let charged = vote(READER, lookup.clone(), insertion.clone(), false);
        assert_eq!(charged[&slot][&READER], BTreeSet::from([range(2)]));
        assert!(vote(KEY, lookup.clone(), insertion.clone(), false).is_empty());
        assert!(vote(READER, lookup.clone(), insertion.clone(), true).is_empty());
        // The lookup must be coextensive. Neither a neighbour nor an
        // enclosing expression can use a spelling slot's answer.
        for near in [point(4, 5), point(6, 7), point(5, 7), point(4, 6)] {
            assert!(vote(READER, near, insertion.clone(), false).is_empty());
        }
        let mut stale = lookup.clone();
        stale.file.content = content_digest(PRE);
        assert!(vote(READER, stale, insertion.clone(), false).is_empty());
        // A complete route through unchanged text names no insertion.
        assert!(vote(READER, lookup.clone(), point(10, 11), false).is_empty());
        let mut only_mark = Round::default();
        // The finding starts immediately after the name. Without a
        // failed binding this is not a vote, even in the same reader.
        only_mark.routes(
            &index,
            READER,
            None,
            &[finding(3, 7)],
            &[Route { lookup, change: insertion, directive: false }],
        );
        assert!(only_mark.routes.is_empty());
    }

    #[test]
    fn wp514_old_components_track_only_kept_tokens_of_an_unedited_claim() {
        let (mut survey, image, ladders, movers) = fixture();
        let Site::Range(original) = range(2) else { unreachable!() };
        let Site::Range(edited) = range(0) else { unreachable!() };
        // The same later component is also listed under a rewritten
        // claim. It can only explain the claim still at base.
        survey.old_components.insert(original, BTreeSet::from([(4, 5), (6, 7)]));
        survey.old_components.insert(edited, BTreeSet::from([(6, 7)]));
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.diagnostic(&diag(&[(Kind::Caret, 10)])), Target::Unedited(range(2)));
        for mut f in [finding(7, 0), finding(0, 11)] {
            f.key = None;
            assert_eq!(index.finding(&f), Target::Unedited(range(2)));
        }
        // The component at 4..5 was itself replaced, so it belongs only
        // to that edit. It cannot put the old claim in either index.
        for (rows, offset) in [(&index.pre, 4), (&index.post, 7)] {
            assert!(rows[PATH].iter().all(|r| r.site != &range(2) || r.lo != offset));
        }
        assert_eq!(index.diagnostic(&diag(&[(Kind::Caret, 7)])), Target::Edited(range(4)));
    }

    #[test]
    fn wp514_only_a_note_at_the_applied_alias_can_name_its_insertion() {
        let (mut survey, image, ladders, movers) = fixture();
        let slot =
            Site::Insert(Insertion { path: PATH.to_vec(), at: 0, side: Side::Before, rank: 1 });
        let note = diag(&[(Kind::Declaration, 0)]);
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.diagnostic(&note), Target::Unattributed);
        survey.alias_slots.insert(slot.clone());
        let index = Index::new(&survey, &image, &ladders, &movers);
        assert_eq!(index.diagnostic(&note), Target::Edited(slot));
        assert_eq!(index.diagnostic(&diag(&[(Kind::Declaration, 1)])), Target::Unattributed);
    }

    #[test]
    fn wp534_diagnostic_words_cannot_supply_a_missing_site() {
        let (survey, image, ladders, movers) = fixture();
        let index = Index::new(&survey, &image, &ladders, &movers);
        let mut error = diag(&[(Kind::Caret, 12)]);
        error.message = "/src/pattern.h:1:1: no member named 'a'".into();
        assert_eq!(index.diagnostic(&error), Target::Unattributed);
        error.sites.clear();
        assert_eq!(index.diagnostic(&error), Target::Unattributed);
        error.sites = diag(&[(Kind::Caret, 5)]).sites;
        assert_eq!(index.diagnostic(&error), Target::Unedited(range(2)));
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

    #[test]
    fn wp537_original_route_needs_the_readers_exact_first_subject() {
        let (survey, image, _, _) = fixture();
        let mut table = slip_reduce::fold::Physical::default();
        let Site::Range(r) = range(2) else { unreachable!() };
        let path = PATH.to_vec();
        let slot =
            Site::Insert(Insertion { path: path.clone(), at: 9, side: Side::After, rank: 2 });
        table
            .directives
            .entry(path.clone())
            .or_default()
            .entry((1, 9))
            .or_default()
            .insert((2, 3, KEY, false));
        table.directive_routes.entry(r).or_default().entry(READER).or_default().insert((path, 1));
        let observe = |id, diagnostics| {
            let unit = UnitEvidence { diagnostics, ..UnitEvidence::default() };
            let mut round = Round::default();
            round.unlocated.insert((id, 0), KEY);
            round.original_routes(
                &survey,
                &image,
                &table,
                &BTreeSet::from([slot.clone()]),
                &Evidence::from([(id, unit)]),
            );
            assert_eq!(round.unlocated.is_empty(), !round.routes.is_empty());
            round.routes
        };
        let mut exact = diag(&[(Kind::Subject, 5)]);
        exact.sites[0].hi = 6;
        assert_eq!(
            observe(READER, vec![exact.clone()])[&slot][&READER],
            BTreeSet::from([range(2)])
        );
        assert!(observe(KEY, vec![exact.clone()]).is_empty());
        assert!(observe(READER, vec![diag(&[(Kind::Caret, 10)]), exact.clone()]).is_empty());
        let mut wider = exact.clone();
        wider.sites[0].hi = 7;
        assert!(observe(READER, vec![wider]).is_empty());
        exact.sites[0].file.content = KEY;
        assert!(observe(READER, vec![exact]).is_empty());
    }

    #[test]
    fn wp523_compare_rows_at_the_same_kept_bytes_across_edits() {
        let (_, image, _, _) = fixture();
        let mut base = image.clone();
        base.files.clear();
        let mut before = Rows::default();
        let mut after = Rows::default();
        let mut old = diag(&[(Kind::Caret, 2)]);
        old.sites[0].file.size = PRE.len() as u64;
        old.sites[0].file.content = content_digest(PRE);
        before.diagnostic(READER, &old, &base);
        after.diagnostic(READER, &diag(&[(Kind::Caret, 5)]), &image);
        let mut original = finding(3, 3);
        original.location.as_mut().unwrap().post.source.as_mut().unwrap().buffer = content(PRE);
        before.finding(READER, &original, &base);
        after.finding(READER, &finding(3, 6), &image);
        assert!(!after.adds(&READER, &before));
        assert!(!before.adds(&READER, &after));
        let mut changed = Rows::default();
        changed.diagnostic(READER, &diag(&[(Kind::Caret, 6)]), &image);
        assert!(changed.adds(&READER, &before));
        let mut moved = Rows::default();
        moved.finding(READER, &finding(3, 7), &image);
        assert!(moved.adds(&READER, &before));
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
        round.attribute(
            &survey,
            &image,
            &ladders,
            &movers,
            &rejected,
            &report,
            &crate::verify_diagnostics::Evidence::new(),
        );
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
    fn wp509_expansion_votes_require_live_writes_in_the_exact_buffer() {
        use super::super::sweep::ledger::Quality;
        let (mut survey, image, ladders, movers) = fixture();
        survey.body_locations.entry(range(0)).or_default().insert((PATH.to_vec(), 6, 7));
        let index = Index::new(&survey, &image, &ladders, &movers);
        let judge = |d| {
            let mut round = Round::default();
            let unit = UnitEvidence { diagnostics: vec![d], ..UnitEvidence::default() };
            round.diagnostics(READER, &unit, &index);
            round
        };
        let mut both = diag(&[(Kind::Expansion, 1)]);
        both.sites[0].hi = 9;
        let round = judge(both.clone());
        assert_eq!(round.failures.len(), 2);
        assert!(!round.first.contains_key(&READER));
        for at in [range(0), range(4)] {
            assert_eq!(round.sites[&at].quality(), Quality::Vote);
            assert_eq!(round.sites[&at].first, None);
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
        round.diagnostics(READER, &unit, &index);
        assert_eq!(round.first[&READER], Target::Edited(range(0)));
        assert_eq!(round.sites[&range(0)].quality(), Quality::Root);
        assert_eq!(round.sites[&range(4)].quality(), Quality::Follow);
        assert!(round.sites[&range(4)].helped.is_empty());
        unit.diagnostics = vec![later];
        let other = Digest([17; 32]);
        round.diagnostics(other, &unit, &index);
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
            round.diagnostics(READER, &unit, &index);
            assert_eq!(round.failures.keys().cloned().collect::<Vec<_>>(), [range(0), range(4)]);
            assert_eq!(round.counts["unattributed"], 1);
            assert_eq!(round.counts["edited"], 3);
            assert_eq!(round.rows.len(), 4);
            assert_eq!(round.no_verdict, BTreeSet::from([READER]));
            assert!(!round.can_accept());
            let report = round.json_with_evidence(1, &KEY, Value::Null);
            assert!(!round.can_accept());
            assert!(round.retry(false));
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
}
