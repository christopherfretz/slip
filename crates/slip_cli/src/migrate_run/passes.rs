//! Banked migration passes. A worker always sees one image over the source tree.
mod creations;
#[cfg(test)]
pub(super) mod driver;
pub(super) use creations::Creations;
use slip_model::declared::Declared;
use slip_model::editset::ProvenanceSite;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::io;
use std::sync::Arc;

use slip_apply::Files;
use slip_model::Overlay;
use slip_model::edits::Piece;
use slip_reduce::fold::Physical;
use slip_reduce::ladder::{Insertion, Ladders, Range, Site};

use super::{
    BTreeMap, Digest, DiskFileSource, DiskFiles, EditSet, Failure, FoldOutput, KeyedShards,
    MigrateRule, Object, Phase, Result, Shard, Status, Store, Value, blame, commands, json_obj,
    json_u64, map_to_json, observations, sweep,
};

// A declaration that cannot be carried to T(0) loses just the new
// pass. Its predecessor is still the last eligible bank.
pub(super) fn reconcile<T>(pass: u64, attempt: Result<T>, cause: &mut String) -> Result<Option<T>> {
    match attempt {
        Ok(value) => Ok(Some(value)),
        Err(Failure::Input(reason)) => {
            *cause =
                format!("unreconciled_declaration in pass {pass} over bank {}: {reason}", pass - 1);
            Ok(None)
        }
        Err(other) => Err(other),
    }
}

pub(super) struct Base<'a> {
    // Replanning advances the map round within one logical pass.
    pub pass: u64,
    pub rule: &'a MigrateRule,
    pub bank: Option<&'a Bank>,
}

impl Files for Base<'_> {
    fn read(&self, path: &[u8]) -> io::Result<Vec<u8>> {
        match self.bank.and_then(|b| b.bytes.get(path)) {
            Some(bytes) => Ok(bytes.to_vec()),
            None => DiskFiles.read(path),
        }
    }

    fn identity(&self, path: &[u8]) -> io::Result<Option<(u64, u64)>> {
        DiskFiles.identity(path)
    }
}

impl slip_reduce::fold::FileSource for Base<'_> {
    fn read_file(&self, path: &[u8]) -> std::result::Result<Option<Vec<u8>>, String> {
        match self.bank.and_then(|b| b.bytes.get(path)) {
            Some(bytes) => Ok(Some(bytes.to_vec())),
            None => DiskFileSource.read_file(path),
        }
    }
}

pub(super) struct Bank {
    pub id: Digest,
    pub flat: EditSet,
    pub overlay: Arc<Overlay>,
    pub bytes: BTreeMap<Vec<u8>, Arc<[u8]>>,
    pub survey: u64,
    pub judged: Digest,
    declared: Declared,
    lines: slip_apply::LineCounts,
    keys: FirstKeys,
}

/// The key in T(0) of an entity, by its key in the banked image, where the
/// two differ. A pass writes the keys of its own input, and the final gate
/// reads those of T(0).
#[derive(Clone, Default)]
struct FirstKeys(BTreeMap<Digest, Digest>);

impl FirstKeys {
    /// After a pass over `base` whose judgment read `renamed`, pairs of a
    /// key in its image and the same entity's key in its input. Entities that
    /// stay at a key where another one can arrive are in it too. A key that
    /// two entities claim gets one that no entity has, so the final gate
    /// refuses it.
    fn after(base: Option<&Self>, renamed: &BTreeSet<(Digest, Digest)>) -> Self {
        let mut keys = BTreeMap::new();
        for &(key, before) in renamed {
            let first = base.map_or(before, |b| b.of(before));
            let claimed = keys.entry(key).or_insert(first);
            if *claimed != first {
                *claimed = slip_model::hash::tagged_digest("slip.first_key.none", &key.0);
            }
        }
        // This pass left the other keys of an earlier one alone.
        for (&key, &first) in base.iter().flat_map(|b| &b.0) {
            keys.entry(key).or_insert(first);
        }
        keys.retain(|key, first| key != first);
        Self(keys)
    }

    fn of(&self, key: Digest) -> Digest {
        self.0.get(&key).copied().unwrap_or(key)
    }

    fn rewrite(&self, set: &mut EditSet) {
        let edits = set.edits.iter_mut().flat_map(|e| &mut e.pieces);
        for piece in edits.chain(set.insertions.edits.iter_mut().flat_map(|e| &mut e.pieces)) {
            match piece {
                Piece::Spelled { key, .. } | Piece::Identifier { key: Some(key), .. } => {
                    *key = self.of(*key);
                }
                _ => {}
            }
        }
    }
}

impl Bank {
    /// The key in T(0) of the entity with `key` in this image.
    pub fn first_key(&self, key: Digest) -> Digest {
        self.keys.of(key)
    }

    pub fn entries(&self) -> Vec<(&[u8], Arc<[u8]>)> {
        self.bytes.iter().map(|(p, b)| (p.as_slice(), Arc::clone(b))).collect()
    }

    pub fn observations<'a>(
        &self,
        store: &'a Store,
        plan: &slip_model::Plan,
        selection: &[usize],
        survey: &mut blame::Survey,
    ) -> Result<KeyedShards<'a>> {
        let mut ids = Vec::new();
        let dir = observations(store, self.survey)?;
        for &i in selection {
            let observer = plan.observers[i].id;
            let read = |phase, round| -> Result<_> {
                let bytes = store
                    .read_shard(&self.flat.plan, phase, round, &observer)
                    .map_err(|e| commands::store_failure(store.root(), &e))?
                    .ok_or_else(|| {
                        Failure::Input(format!("missing pass observation for {observer}"))
                    })?;
                Shard::from_bytes_with_id(&bytes).map_err(|e| Failure::Input(e.to_string()))
            };
            let data = std::fs::read(dir.join(observer.to_string()))
                .map_err(|e| Failure::Input(e.to_string()))?;
            let (row, id) =
                Shard::from_bytes_with_id(&data).map_err(|e| Failure::Input(e.to_string()))?;
            let (judge, _) = read(Phase::Verify, self.survey)?;
            if row.outcome.status != Status::Ok
                || row.inputs != judge.inputs
                || row.facts.is_none()
                || row.round != 0
                || row.observer != observer
                || row.phase != Phase::Map
                || judge.binding.as_ref().and_then(|b| b.overlay) != Some(self.judged)
            {
                return Err(Failure::Input(format!(
                    "observation does not match bank for {observer}"
                )));
            }
            survey.observe(store, &row)?;
            ids.push(Some(id));
        }
        Ok(KeyedShards::new(store, self.flat.plan, plan, selection, ids).with_observations(dir))
    }
}

pub(super) fn compose(
    base: Option<&Bank>,
    next: &EditSet,
    pass: u64,
    ladders: &Ladders,
    check: bool,
) -> Result<EditSet> {
    let rung = |site: Site| ladders.sites.get(&site).map_or(0, |l| l.number() as u64);
    let path = |file: u64| next.files[file as usize].path.clone();
    let edits: Vec<_> = next
        .edits
        .iter()
        .map(|e| rung(Site::Range(Range { path: path(e.file), lo: e.lo, hi: e.hi })))
        .collect();
    let inserts: Vec<_> = next
        .insertions
        .edits
        .iter()
        .map(|e| {
            rung(Site::Insert(Insertion {
                path: path(e.file),
                at: e.at,
                side: e.side,
                rank: e.rank,
            }))
        })
        .collect();
    let empty = EditSet::original_image(next.plan, next.transform);
    let prior = base.map_or(&empty, |b| &b.flat);
    let mut next = Cow::Borrowed(next);
    if let Some(base) = base {
        base.keys.rewrite(next.to_mut());
    }
    let next = &*next;
    let flat =
        slip_apply::flatten::flatten_with_rungs(prior, next, pass, &edits, &inserts, &DiskFiles)
            .map_err(|e| Failure::Input(format!("pass {pass} flatten: {e:?}")))?;
    if check {
        slip_apply::flatten::assert_i4(prior, next, &flat, &DiskFiles)
            .map_err(|e| Failure::Input(format!("pass {pass} assert-flatten-i4: {e:?}")))?;
    }
    Ok(flat)
}

impl Bank {
    #[allow(clippy::too_many_arguments)]
    pub fn publish(
        store: &Store,
        pass: u64,
        base: Option<&Self>,
        flat: EditSet,
        overlay: Arc<Overlay>,
        declared: &Declared,
        survey: u64,
        judged: Digest,
        lines: slip_apply::LineCounts,
        renamed: &BTreeSet<(Digest, Digest)>,
    ) -> Result<Self> {
        let problem = |e| commands::store_failure(store.root(), &e);
        let flat_id = store.publish_object(Object::EditSet, &flat.to_bytes()).map_err(problem)?;
        // The public one-pass result keeps its original edit id. The bank
        // always points at a T(0) overlay bound to the flat set instead.
        let mut overlay = overlay;
        if overlay.edits != flat_id {
            Arc::make_mut(&mut overlay).edits = flat_id;
        }
        let overlay_id =
            store.publish_object(Object::Overlay, &overlay.to_bytes()).map_err(problem)?;
        let image = slip_model::ImageObject {
            plan: flat.plan,
            pass,
            flat: flat_id,
            overlay: overlay_id,
            base: base.map(|b| b.id),
            declared: store.publish_declared(&declared.to_bytes()).map_err(problem)?,
            residue: overlay.residue.clone(),
        };
        image.validate().map_err(Failure::Input)?;
        let id = store.publish_object(Object::Image, &image.to_bytes()).map_err(problem)?;
        let mut bytes = BTreeMap::new();
        for file in &overlay.files {
            let blob = store
                .read_blob(&file.post.content)
                .map_err(problem)?
                .ok_or_else(|| Failure::Input("missing bank blob".into()))?;
            bytes.insert(file.path.clone(), Arc::from(blob));
        }
        let keys = FirstKeys::after(base.map(|b| &b.keys), renamed);
        let declared = declared.clone();
        Ok(Self { id, flat, overlay, bytes, survey, judged, declared, lines, keys })
    }
}

pub(super) const REPLAYS: u64 = 2;

#[derive(Default)]
pub(super) struct Log {
    pub rows: Vec<Value>,
    pub sweeps: u64,
    withdrawal_bound: u64,
    pub replays: Vec<Value>,
}

fn list<'a>(v: &'a Value, name: &str) -> &'a [Value] {
    v.get(name).and_then(Value::as_array).unwrap_or_default()
}

impl Log {
    // Excludes the initial survey, as does self.sweeps.
    fn sweep_budget(&self, limit: u64, rounds: u64) -> u64 {
        limit
            .saturating_mul(rounds.saturating_add(1).saturating_add(self.withdrawal_bound))
            .saturating_add(REPLAYS)
    }

    pub fn record(
        &mut self,
        result: &sweep::ResultOfPass,
        gained: u64,
        wall: u64,
        state: &str,
        image: Option<Digest>,
    ) {
        let sites = list(&result.report, "sites");
        let mut accepted = BTreeMap::new();
        let mut refuted = BTreeMap::new();
        let mut unchanged = 0;
        for site in sites {
            let rung = site.get("rung").and_then(Value::as_u64).unwrap_or(0);
            if rung == 0 || state != "banked" {
                unchanged += 1;
            } else {
                *accepted.entry(rung.to_string()).or_default() += 1;
            }
            for entry in list(site, "refutations") {
                if let Some(cause) = entry.get("reason").and_then(Value::as_str) {
                    *refuted.entry(cause.to_owned()).or_default() += 1;
                }
            }
        }
        self.withdrawal_bound = self.withdrawal_bound.max(result.withdrawal_bound);
        let judges = result.judges;
        self.sweeps += 1 + judges;
        self.rows.push(json_obj(vec![
            ("pass", json_u64(self.rows.len() as u64 + 1)),
            ("state", Value::Str(state.into())),
            ("cause", Value::Str(result.stop.clone())),
            ("sweeps", json_u64(1 + judges)),
            ("proposed", json_u64(sites.len() as u64)),
            ("sites", if state == "banked" { Value::Null } else { Value::Array(sites.to_vec()) }),
            ("accepted_by_rung", map_to_json(&accepted)),
            ("refuted_by_cause", map_to_json(&refuted)),
            ("unchanged", json_u64(unchanged)),
            ("movers_gained", json_u64(gained)),
            ("wall_ns", json_u64(wall)),
            ("image", image.map_or(Value::Null, |id| Value::Str(id.to_string()))),
            ("judge_round", result.gate.as_ref().map_or(Value::Null, |g| json_u64(g.verify_round))),
        ]));
    }

    pub fn abandon_fold(&mut self, cause: &str, wall: u64, previous: Digest) {
        self.rows.push(json_obj(vec![
            ("pass", json_u64(self.rows.len() as u64 + 1)),
            ("state", Value::Str("abandoned".into())),
            ("cause", Value::Str(cause.into())),
            ("sweeps", json_u64(0)),
            ("proposed", json_u64(0)),
            ("sites", Value::Array(vec![])),
            ("accepted_by_rung", json_obj(vec![])),
            ("refuted_by_cause", json_obj(vec![])),
            ("unchanged", json_u64(0)),
            ("movers_gained", json_u64(0)),
            ("wall_ns", json_u64(wall)),
            ("image", Value::Str(previous.to_string())),
            ("judge_round", Value::Null),
        ]));
    }

    pub fn append(self, doc: &mut Value, limit: u64, rounds: u64) {
        let budget = self.sweep_budget(limit, rounds);
        debug_assert!(self.sweeps <= budget);
        if let Value::Object(fields) = doc {
            fields.push(("passes".into(), Value::Array(self.rows)));
            fields.push(("sweeps".into(), json_u64(self.sweeps + 1)));
            fields.push(("sweep_bound".into(), json_u64(budget.saturating_add(1))));
            fields.push(("replays".into(), Value::Array(self.replays)));
        }
    }
}

/// A file changed earlier but absent from ES(k) is still part of T(k).
pub fn include_base(overlay: &mut Overlay, prior: &Overlay) {
    let paths: Vec<_> = overlay.files.iter().map(|f| f.path.clone()).collect();
    for f in &prior.files {
        if paths.binary_search(&f.path).is_err() {
            overlay.files.push(slip_model::overlay::OverlayFile {
                path: f.path.clone(),
                pre: f.post,
                post: f.post,
                spans: Vec::new(),
            });
        }
    }
    overlay.files.sort_by(|a, b| a.path.cmp(&b.path));
    let remap = |i: u64| overlay.find(&paths[i as usize]).unwrap() as u64;
    let remap: Vec<_> = (0..paths.len() as u64).map(remap).collect();
    for s in &mut overlay.spellings {
        s.file = remap[s.file as usize];
    }
    for h in &mut overlay.heads {
        h.file = remap[h.file as usize];
    }
}

/// Preserve each surviving obligation and its exact reader set. Only the
/// flat overlay goes to the final judge and the patch writer.
pub fn combined(
    store: &Store,
    flat: &EditSet,
    bank: &Bank,
    next: &Overlay,
    creations: &Creations,
) -> Result<Option<Arc<Overlay>>> {
    let prior = bank.overlay.as_ref();
    let built = slip_apply::flatten::build_flat(flat, &DiskFiles)
        .map_err(|e| Failure::Input(format!("flat image: {e:?}")))?;
    let mut overlay = built.overlay;
    for (id, bytes) in built.blobs {
        let actual =
            store.publish_blob(&bytes).map_err(|e| commands::store_failure(store.root(), &e))?;
        if actual != id {
            return Err(Failure::Input("flat blob mismatch".into()));
        }
    }
    for f in &next.files {
        if let Some(i) = overlay.find(&f.path) {
            if overlay.files[i].post != f.post {
                return Err(Failure::Input("flat image differs from judged bytes".into()));
            }
        } else {
            let pre = prior.find(&f.path).map_or(f.pre, |i| prior.files[i].pre);
            if pre != f.post {
                return Err(Failure::Input("flat image omitted changed file".into()));
            }
        }
    }
    // The flat builder already emitted obligations. Adding a reader
    // before their file must renumber those slots as well.
    include_base(&mut overlay, next);
    // An ambiguous projection of two reader scopes cannot be compared
    // against T(0). Keep the last bank with its original obligations.
    if carry_obligations(bank, next, &mut overlay, creations).is_none()
        || overlay.validate().is_err()
        || slip_verify::run::migration::final_sites(&overlay).is_none()
    {
        return Ok(None);
    }
    Ok(Some(Arc::new(overlay)))
}

fn original_range(f: &slip_model::overlay::OverlayFile, lo: u64, hi: u64) -> Option<(u64, u64)> {
    let at = f.spans.partition_point(|s| s.post_hi <= lo);
    if let Some(span) = f.spans.get(at).filter(|s| s.post_lo < hi) {
        return (span.post_lo <= lo && span.post_hi >= hi).then_some((span.pre_lo, span.pre_hi));
    }
    let Some(prev) = at.checked_sub(1).map(|i| f.spans[i]) else { return Some((lo, hi)) };
    Some((prev.pre_hi.checked_add(lo - prev.post_hi)?, prev.pre_hi.checked_add(hi - prev.post_hi)?))
}

fn carry_obligations(
    bank: &Bank,
    next: &Overlay,
    overlay: &mut Overlay,
    creations: &Creations,
) -> Option<()> {
    let prior = bank.overlay.as_ref();
    // The next judge expects keys in T(k-1), the final judge in T(0).
    // Follow an existing reader through its exact Kiln range, retaining
    // the original key even when its namespace has since changed.
    // It has more than one where it reads the place more than once (WP-1132).
    let mut original = BTreeMap::<_, Vec<_>>::new();
    for role in &prior.spelling_roles {
        let slot = prior.spellings[role.spelling as usize];
        let at = (slot.file, slot.lo, slot.hi, role.observer);
        original.entry(at).or_default().push((slot.key, *role));
    }
    let mut roles = Vec::new();
    for source in [prior, next] {
        let earlier = std::ptr::eq(source, prior);
        let mut reader_roles = source.spelling_roles.iter().copied().peekable();
        for (index, mut s) in source.spellings.iter().copied().enumerate() {
            let source_file = &source.files[s.file as usize];
            let path = &source_file.path;
            while reader_roles.peek().is_some_and(|r| r.spelling < index as u64) {
                reader_roles.next();
            }
            if earlier {
                let file = next.files.get(next.find(path)?)?;
                let Some((lo, hi)) = file.kept_post_range(s.lo, s.hi) else { continue };
                s.lo = lo;
                s.hi = hi;
            } else {
                s.key = bank.first_key(s.key);
            }
            s.file = overlay.find(path)? as u64;
            let mut ordinary = true;
            while let Some(mut role) = reader_roles.next_if(|r| r.spelling == index as u64) {
                let mut slot = s;
                ordinary = false;
                if !earlier && let Some(i) = prior.find(path) {
                    let coord = (i as u64, role.pre_lo, role.pre_hi, role.observer);
                    if let Some(held) = original.get(&coord) {
                        let (key, old) = match held.as_slice() {
                            [one] => *one,
                            more => *more.iter().find(|(key, _)| *key == slot.key)?,
                        };
                        slot.key = key;
                        role.pre_lo = old.pre_lo;
                        role.pre_hi = old.pre_hi;
                        role.candidate_only &= old.candidate_only;
                    } else {
                        (role.pre_lo, role.pre_hi) =
                            original_range(&prior.files[i], role.pre_lo, role.pre_hi)?;
                        if role.pre_lo == role.pre_hi
                            && role.candidate_only
                            && creations.local_reading(
                                &bank.flat,
                                &prior.files[i],
                                source_file,
                                (coord.1, coord.2),
                                (slot.lo, slot.hi),
                            )
                        {
                            continue;
                        }
                    }
                }
                overlay.spellings.push(slot);
                roles.push((slot, role));
            }
            if ordinary {
                overlay.spellings.push(s);
            }
        }
        for mut h in source.heads.clone() {
            let path = &source.files[h.file as usize].path;
            if earlier {
                let Some((_, hi)) = next.files[next.find(path)?].kept_post_range(h.hi - 1, h.hi)
                else {
                    continue;
                };
                h.hi = hi;
            } else {
                for member in &mut h.members {
                    member.key = bank.first_key(member.key);
                }
                // The keys order the members of one spelling.
                h.members.sort_unstable();
                h.members.dedup();
            }
            h.file = overlay.find(path)? as u64;
            overlay.heads.push(h);
        }
    }
    overlay.heads.sort();
    overlay.heads.dedup();
    overlay.spellings.sort_unstable();
    overlay.spellings.dedup();
    for (s, mut role) in roles {
        role.spelling = overlay.spellings.binary_search(&s).unwrap() as u64;
        overlay.spelling_roles.push(role);
    }
    overlay.spelling_roles.sort_unstable();
    overlay.spelling_roles.dedup();
    Some(())
}

pub fn gate(
    basis: &super::judge::Basis<'_>,
    overlay: &Arc<Overlay>,
    movers: &BTreeSet<Digest>,
    declared: &Declared,
    driver: &mut super::judge::Driver,
    err: &mut dyn io::Write,
) -> Result<Gate> {
    let problem = |e| commands::store_failure(basis.store.root(), &e);
    let id = basis.store.publish_object(Object::Overlay, &overlay.to_bytes()).map_err(problem)?;
    let decl = basis.store.publish_declared(&declared.to_bytes()).map_err(problem)?;
    let round = driver.take_gate_round()?;
    let sites = slip_verify::run::migration::final_sites(overlay)
        .ok_or_else(|| Failure::Input("invalid final spelling scope".into()))?;
    let mut placement = crate::verify_diagnostics::Evidence::new();
    // This image is flat. Its pre-image is T(0), including on replay.
    let (report, checked, verdict, _) = basis.compare(
        (&mut *driver, round),
        (id, &crate::image::Image::overlay(id, Arc::clone(overlay)), movers),
        (declared, decl),
        (&sites, super::pending::survey(basis.tracks)),
        Some(&mut placement),
        err,
    )?;
    driver.record(id, verdict.unaccepted.is_empty(), &verdict.held_back_by);
    let clean = sweep::publishable(&checked, &verdict, sites.len(), basis.plan.observers.len());
    let mut points = Vec::new();
    for (&observer, rejection) in &verdict.rejected {
        points.extend(rejection.points.iter().map(|&(i, offset)| (i, offset, true)));
        for finding in report.ladder_findings(&observer) {
            if let Some(loc) = &finding.location {
                for (mark, post) in [(&loc.pre, false), (&loc.post, true)] {
                    if let (Some(i), Some(at)) = (overlay.find(&mark.file), mark.source) {
                        let f = &overlay.files[i];
                        if at.buffer == if post { f.post } else { f.pre } {
                            points.push((i, at.offset, post));
                        }
                    }
                }
            }
        }
    }
    for (site, answer) in sites.iter().zip(&checked.sites) {
        if *answer == slip_verify::run::migration::SiteAnswer::Refuted
            && let Some(i) = overlay.find(&site.location.path)
        {
            points.push((i, site.location.lo, false));
        }
    }
    for &n in report.migration_refuted_bindings().keys() {
        if let Some(s) = overlay.spellings.get(n as usize) {
            points.push((s.file as usize, s.lo, true));
        }
    }
    Ok(Gate { placement, id, clean, verdict, points })
}

pub(super) struct Gate {
    pub placement: crate::verify_diagnostics::Evidence,
    pub id: Digest,
    /// Nothing refutes the image. NOT a leave to publish: this gate gives the
    /// acceptance of every reader to `Driver::record`, and the run asks
    /// `Driver::withholds` before it publishes.
    pub clean: bool,
    pub verdict: super::publication::Verdict,
    points: Vec<(usize, u64, bool)>,
}

/// The inputs needed to project a different choice without rerunning a map.
/// In particular none of these offers or coordinates belongs to a later pass.
pub(super) struct Frame {
    pub map_round: u64,
    pub base: Option<Bank>,
    pub creations: Creations,
    pub ladders: Ladders,
    pub table: Physical,
    pub offers: super::judge_sites::Offers,
    pub retained: super::RetainedSpellings,
    pub heads: super::HeadObligations,
    pub declared: Declared,
    pub movers: BTreeSet<Digest>,
    pub stayed: BTreeSet<Digest>,
}

/// The movers of the earlier passes moved too. `prior` has the keys of
/// T(0), and `reported` those of the input of its pass, `last`. A forwarder
/// that the run declared is in that input and no unit of T(0). A stayer of
/// T(0) keeps its key, also if a declaration of the run got the same one.
pub(super) fn include_movers(
    reported: &mut FoldOutput,
    prior: &FoldOutput,
    last: &Frame,
    pinned_by: &mut BTreeMap<Digest, BTreeSet<String>>,
) {
    let stayed = |key: &Digest| prior.stayer_units.binary_search(key).is_ok();
    let made = last.creations.units();
    let first = |key: Digest| if stayed(&key) { key } else { last.first(key) };
    let made = |key: &Digest| made.contains(key) && !stayed(key);
    for side in [&mut reported.mover_units, &mut reported.stayer_units] {
        side.retain(|key| !made(key));
        for key in side.iter_mut() {
            let first = first(*key);
            if first != *key
                && let Some(classes) = pinned_by.get(key).cloned()
            {
                pinned_by.entry(first).or_default().extend(classes);
            }
            *key = first;
        }
        side.sort_unstable();
    }
    reported.stay_why.retain(|w| !made(&w.key));
    reported.stay_why.iter_mut().for_each(|w| w.key = first(w.key));
    reported.stay_why.sort_unstable_by_key(|w| w.key);
    reported.mover_units.extend(&prior.mover_units);
    reported.mover_units.sort_unstable();
    reported.mover_units.dedup();
    let local = std::mem::take(&mut reported.local_movers);
    reported.local_movers = local.into_iter().map(|(k, file)| (last.first(k), file)).collect();
    reported.local_movers.extend(prior.local_movers.iter().cloned());
}

/// `reported` with the movers of the passes that made the image. Its own
/// are the reported side, without the entities whose declarations the
/// ladder census holds, and the image can still move those.
pub(super) fn image_movers(reported: &FoldOutput, passes: &[Frame]) -> FoldOutput {
    let movers: BTreeSet<_> =
        passes.iter().flat_map(|f| f.movers.iter().map(|&k| f.first(k))).collect();
    FoldOutput { mover_units: movers.into_iter().collect(), ..reported.clone() }
}

pub(super) struct Repair {
    pub set: EditSet,
    pub image: Arc<Overlay>,
    pub lines: slip_apply::LineCounts,
    pub declared: Declared,
    pub movers: BTreeSet<Digest>,
}

fn physical(flat: &EditSet, origin: ProvenanceSite) -> Site {
    let path = flat.files[origin.file as usize].path.clone();
    match origin.insertion {
        Some(i) => Site::Insert(Insertion { path, at: i.at, side: i.side, rank: i.rank }),
        None => Site::Range(Range { path, lo: origin.lo, hi: origin.hi }),
    }
}

fn origins(
    set: &EditSet,
    overlay: &Overlay,
    checked: &Gate,
    frames: &[Frame],
) -> BTreeSet<ProvenanceSite> {
    let Some(flat) = &set.flat else { return BTreeSet::new() };
    let mut ranges = BTreeSet::new();
    for &(index, offset, post) in &checked.points {
        let Some(f) = overlay.files.get(index) else { continue };
        for span in &f.spans {
            let (lo, hi) =
                if post { (span.post_lo, span.post_hi) } else { (span.pre_lo, span.pre_hi) };
            if (lo..hi).contains(&offset) || lo == hi && offset == lo {
                ranges.insert((f.path.as_slice(), span.pre_lo, span.pre_hi));
            }
        }
    }
    let mut hits = BTreeSet::new();
    let mut units = BTreeSet::new();
    for (e, p) in set.edits.iter().zip(&flat.provenance) {
        if ranges.contains(&(set.files[e.file as usize].path.as_slice(), e.lo, e.hi)) {
            hits.extend(p.origins.iter().copied());
        }
        let named = |k: Digest| {
            checked.verdict.rejected.values().any(|r| r.units.contains(&k))
                || checked.verdict.issues.iter().any(|i| i.entity == Some(k))
        };
        // The gate names units of T(0).
        let first = |pass, k| frames.get(pass as usize - 1).map_or(k, |f| f.first(k));
        if p.origins.iter().any(|o| p.subjects.iter().any(|&k| named(first(o.pass, k)))) {
            units.extend(p.origins.iter().copied());
        }
    }
    if hits.is_empty() { units } else { hits }
}

/// Resolve file numbers before another projection can renumber them.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Origin {
    pass: u64,
    site: Site,
    rung: u64,
}

impl Origin {
    fn from_set(set: &EditSet, o: ProvenanceSite) -> Self {
        Self { pass: o.pass, site: physical(set, o), rung: o.rung }
    }
    fn json(&self) -> Value {
        json_obj(vec![
            ("pass", json_u64(self.pass)),
            ("site", blame::location(&self.site)),
            ("rung", json_u64(self.rung)),
        ])
    }
}

fn step(frame: &mut Frame, at: &Site, force: bool) -> BTreeSet<Digest> {
    if !force && frame.ladders.advance(at) {
        return BTreeSet::new();
    }
    // Atomic peers may themselves name multiple movers. Close over those
    // declarations before resetting any independent uses of their keys.
    let mut pending = BTreeSet::from([at.clone()]);
    let mut units = BTreeSet::new();
    let mut seen = BTreeSet::new();
    while let Some(site) = pending.pop_first() {
        if !seen.insert(site.clone()) {
            continue;
        }
        let Some(ladder) = frame.ladders.sites.get(&site) else { continue };
        if let Some(id) = ladder.unit {
            pending.extend(frame.ladders.units[&id].iter().cloned());
        }
        let mut added = false;
        for key in ladder
            .subjects
            .intersection(&frame.movers)
            .filter(|_| &site == at || ladder.unit.is_some())
        {
            added |= units.insert(*key);
        }
        if added {
            pending.extend(
                frame
                    .ladders
                    .sites
                    .iter()
                    .filter(|(s, l)| !seen.contains(*s) && !l.subjects.is_disjoint(&units))
                    .map(|(s, _)| s.clone()),
            );
        }
        frame.ladders.undo(&site);
    }
    frame.stayed.extend(&units);
    frame.movers.retain(|k| !units.contains(k));
    units
}

fn respond(
    frames: &mut Vec<Frame>,
    log: &mut Log,
    hits: &BTreeSet<Origin>,
    dropped: &BTreeSet<Origin>,
    bound: u64,
) -> Option<(u64, bool)> {
    let pass = hits.first()?.pass;
    let force = log.replays.len() as u64 >= REPLAYS || log.sweeps.saturating_add(1) >= bound;
    frames.truncate(pass as usize);
    let frame = frames.last_mut()?;
    let mut undone = BTreeSet::new();
    for o in hits.iter().take_while(|o| o.pass == pass) {
        undone.extend(step(frame, &o.site, force));
    }
    let dropped_state = if force { "undone" } else { "stepped_back" };
    for row in &mut log.rows {
        if let Value::Object(fields) = row
            && fields.iter().any(|(k, v)| k == "pass" && v.as_u64().is_some_and(|p| p > pass))
        {
            for (k, v) in fields.iter_mut() {
                if k == "state" && v.as_str() == Some("banked") {
                    *v = Value::Str(dropped_state.into());
                }
            }
        }
    }
    log.replays.push(json_obj(vec![
        ("action", Value::Str(if force { "undo" } else { "step_back" }.into())),
        ("refuted", Value::Array(hits.iter().map(Origin::json).collect())),
        ("dropped", Value::Array(dropped.iter().map(Origin::json).collect())),
        ("units_undone", Value::Array(undone.iter().map(|d| Value::Str(d.to_string())).collect())),
    ]));
    Some((pass, force))
}

impl Frame {
    /// The key in T(0) of an entity in the input of this pass.
    pub fn first(&self, key: Digest) -> Digest {
        self.base.as_ref().map_or(key, |b| b.first_key(key))
    }

    fn previous(&self) -> Option<Repair> {
        self.base.as_ref().map(|base| Repair {
            set: base.flat.clone(),
            image: Arc::clone(&base.overlay),
            lines: base.lines,
            declared: base.declared.clone(),
            movers: BTreeSet::new(),
        })
    }

    /// The movers that `set` leaves where they are. A step back can drop
    /// the last write of an opening although `step` undid no unit.
    fn unmoved(&self, set: &EditSet, identity: bool) -> BTreeSet<Digest> {
        if identity {
            return self.movers.clone();
        }
        let unchanged = sweep::Projection::unchanged_declarations(&self.table, set);
        self.movers.iter().filter(|k| unchanged.contains_key(k)).copied().collect()
    }

    // Recompute creations from surviving insertion slots only.
    fn replay_declared(
        &self,
        survey: &KeyedShards<'_>,
        created: Vec<Digest>,
        unmoved: &BTreeSet<Digest>,
    ) -> Result<Declared> {
        let creations = self.creations.units();
        let original = self.stayed.union(unmoved).filter(|k| !creations.contains(k));
        let original = original.map(|&k| self.first(k)).collect();
        // These are units, so none of them needs an owner.
        let rules = self.declared.rules();
        let kept = crate::declare::cover_records::kept(survey, &original, &BTreeMap::new(), rules)?;
        let d = &self.declared;
        Declared::new(
            d.rules().rules().to_vec(),
            d.changed().to_vec(),
            created,
            d.removed().to_vec(),
        )
        .map(|d2| d2.with_files(d.files().cloned()).with_tokens(d.tokens().to_vec()))
        .and_then(|d2| d2.with_existing(d.existing().to_vec(), d.existing_local().to_vec()))
        .and_then(|d2| d2.with_existing_openings(d.existing_openings().to_vec()))
        .and_then(|d2| {
            d2.with_kept(
                self.declared
                    .kept()
                    .iter()
                    .chain(&kept)
                    .copied()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
            )
        })
        .map_err(|e| Failure::Input(e.to_string()))
    }

    fn rebuild(
        &self,
        basis: &super::judge::Basis<'_>,
        pass: u64,
        rule: &MigrateRule,
        survey: &KeyedShards<'_>,
        reason: &mut String,
    ) -> Result<Option<Repair>> {
        use super::judge_sites;
        use slip_apply::Blobs as _;
        let store = basis.store;
        let (id, set, _) = sweep::project(
            store,
            basis.plan_id,
            basis.plan,
            self.map_round,
            basis.selection,
            basis.request,
            &basis.args.run,
            &self.ladders,
            basis.refused_surveys,
        )?;
        let identity = set.state == slip_model::editset::SetState::Refused
            && set.refusals.len() == 1
            && set.refusals[0].cause == slip_model::editset::Cause::NoEdit
            && set.insertions.refusals.is_empty();
        if identity && self.base.is_some() {
            return Ok(self.previous());
        }
        if !identity && set.state != slip_model::editset::SetState::Accepted {
            return Ok(None);
        }

        let unmoved = self.unmoved(&set, identity);
        let actions = self.offers.sweep_actions(&self.ladders);
        let choices = self.offers.sweep_choices(&actions);
        let mut kept = super::kept_spellings(&set, self.retained.clone())?;
        kept.retain(|(p, _)| set.kept.binary_search(p).is_ok());
        let mut all = kept.clone();
        judge_sites::kept_spellings(&set, &choices, &mut all);
        let heads = super::head_obligations(&set, &self.heads)?;
        let base = Base { rule, bank: self.base.as_ref(), pass };
        let blobs = super::StoreBlobs(store);
        let (mut image, mut lines) = if identity {
            (sweep::original(&set, id, &all, &blobs)?, slip_apply::LineCounts::default())
        } else {
            slip_apply::build_counted(&set, id, &base, &all, &heads, &mut |_, b| {
                blobs.put(b).map(drop)
            })
            .map_err(|e| Failure::Input(format!("replay apply: {e:?}")))?
        };
        if let Some(b) = &self.base {
            include_base(&mut image, &b.overlay);
            lines.directives += b.lines.directives;
            lines.shifted_edits += b.lines.shifted_edits;
        }
        let sites = judge_sites::bind(&set, &mut image, &choices, &kept);
        if sites.iter().any(|s| s.ordinary.is_none()) {
            return Ok(None);
        }
        let flat = if identity {
            set
        } else {
            compose(self.base.as_ref(), &set, pass, &self.ladders, basis.args.assert_flatten_i4)?
        };
        let mut live = self.creations.clone();
        live.retain_live(&flat);
        let image = if let Some(base) = &self.base {
            let Some(built) = combined(store, &flat, base, &image, &live)? else {
                if !self.creations.is_empty() {
                    *reason = self.creations.unprojectable(pass);
                    return Ok(self.previous());
                }
                return Ok(None);
            };
            built
        } else {
            image.edits = store
                .publish_object(Object::EditSet, &flat.to_bytes())
                .map_err(|e| commands::store_failure(store.root(), &e))?;
            Arc::new(image)
        };
        let created = live.keys().into_iter().collect();
        let attempt = self.replay_declared(survey, created, &unmoved);
        let Some(declared) = reconcile(pass, attempt, reason)? else {
            return Ok(self.previous());
        };
        // Keys of T(0), as the summary has them. These sides hold only until
        // the replay ends: it returns this image only from a clean gate, and
        // `census::recount` then takes both sides from the placement that
        // the gate observed. Without placement every unit is a stayer.
        let movers = self.movers.difference(&unmoved).map(|&k| self.first(k)).collect();
        Ok(Some(Repair { set: flat, image, lines, declared, movers }))
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn replay(
    basis: &super::judge::Basis<'_>,
    frames: &mut Vec<Frame>,
    log: &mut Log,
    driver: &mut super::judge::Driver,
    checked: &mut Gate,
    rule: &MigrateRule,
    survey: &KeyedShards<'_>,
    err: &mut dyn io::Write,
) -> Result<Option<Repair>> {
    let mut set = basis.ordinary.clone();
    let mut image = crate::image::Image::from_post(
        basis.store,
        &slip_exec::worker::PostImage::Overlay(checked.id),
    )
    .map_err(Failure::Input)?
    .overlay_of()
    .unwrap()
    .1
    .clone();
    let bound = log.sweep_budget(basis.args.passes, basis.args.judge_rounds);
    let mut last = BTreeSet::<Origin>::new();
    while log.sweeps < bound {
        let mut hits: BTreeSet<_> = origins(&set, &image, checked, frames)
            .into_iter()
            .map(|o| Origin::from_set(&set, o))
            .collect();
        if hits.is_empty() {
            // A site stepped back to base has no flat edit left. Preserve
            // its physical identity even when another file disappeared.
            hits = std::mem::take(&mut last);
        }
        if hits.is_empty() {
            hits.extend(
                set.flat
                    .iter()
                    .flat_map(|f| &f.provenance)
                    .flat_map(|p| &p.origins)
                    .filter(|s| s.pass == frames.len() as u64)
                    .map(|&o| Origin::from_set(&set, o)),
            );
        }
        let Some(first) = hits.first() else { break };
        let dropped = set
            .flat
            .iter()
            .flat_map(|f| f.provenance.iter().chain(&f.cancelled))
            .flat_map(|p| &p.origins)
            .filter(|o| o.pass > first.pass)
            .map(|&o| Origin::from_set(&set, o))
            .collect();
        let Some((pass, force)) = respond(frames, log, &hits, &dropped, bound) else { break };
        let frame = frames.last().expect("replay origin");
        let mut reason = String::new();
        let rebuilt = frame.rebuild(basis, pass, rule, survey, &mut reason)?;
        if !reason.is_empty()
            && let Some(Value::Object(event)) = log.replays.last_mut()
        {
            event.push(("abandoned".into(), Value::Str(reason)));
        }
        let Some(mut candidate) = rebuilt else { break };
        // As in `rebuild`, a recount after the clean gate replaces these.
        for f in frames.iter().take(pass as usize - 1) {
            candidate.movers.extend(f.movers.iter().map(|&k| f.first(k)));
        }
        *checked =
            gate(basis, &candidate.image, &candidate.movers, &candidate.declared, driver, err)?;
        log.sweeps += 1;
        if checked.clean {
            basis.publish(&candidate.set, candidate.image.edits)?;
            return Ok(Some(candidate));
        }
        if force {
            break;
        }
        last = hits
            .into_iter()
            .filter(|o| o.pass == pass)
            .map(|mut o| {
                o.rung = frame.ladders.sites.get(&o.site).map_or(0, |l| l.number() as u64);
                o
            })
            .collect();
        image = (*candidate.image).clone();
        set = candidate.set;
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_reduce::ladder::{Base as Start, Piece, Proposal, Proposals, Rung};

    const F: Digest = Digest([1; 32]);
    const G: Digest = Digest([2; 32]);
    const NEW: Digest = Digest([3; 32]);

    fn at(lo: u64) -> Site {
        Site::Range(Range { path: b"/source.h".to_vec(), lo, hi: lo + 1 })
    }

    fn frame() -> Frame {
        let mut proposals = Proposals::default();
        for (lo, key) in [(0, F), (2, F), (4, F), (6, G)] {
            proposals.add(Proposal {
                site: at(lo),
                subjects: vec![key],
                rungs: (1u8..=4)
                    .map(|r| (u32::from(r), Rung::replace(vec![Piece::Literal(vec![r])])))
                    .collect(),
                unit: if lo < 4 { vec![at(0), at(2)] } else { vec![] },
            });
        }
        Frame {
            map_round: 1,
            ladders: proposals.reduce(|_, _| Start { rank: u32::MAX, start: false }),
            table: Physical::default(),
            offers: super::super::judge_sites::Offers::default(),
            base: None,
            retained: BTreeSet::new(),
            heads: BTreeSet::new(),
            movers: BTreeSet::from([F, G]),
            stayed: BTreeSet::new(),
            creations: Creations::default(),
            declared: Declared::none(),
        }
    }

    /// A split has no error point. The replay steps back the writes on the
    /// entity it names, not the whole last pass.
    #[test]
    fn wp571_a_split_names_the_writes_to_replay() {
        use super::super::issues::{Issue, SPLIT, Source};
        use super::super::publication::{
            Verdict,
            tests::{golden_set, image},
        };
        use slip_model::editset::{EditProvenance, FlatSet};
        let mut set = golden_set();
        assert!(set.edits.len() > 1);
        let provenance = set.edits.iter().enumerate().map(|(i, edit)| {
            let mut row = EditProvenance::from_edit(1, 0, edit);
            row.subjects = vec![if i == 0 { F } else { G }];
            row
        });
        let provenance: Vec<_> = provenance.collect();
        let expected: BTreeSet<_> = provenance[0].origins.iter().copied().collect();
        set.flat = Some(FlatSet { provenance, cancelled: vec![] });
        let overlay = image(&set);
        let mut split = Issue::new(SPLIT, Source::Unit(F), vec![]);
        split.entity = Some(F);
        let verdict = Verdict { checked: true, issues: vec![split], ..Verdict::default() };
        let placement = crate::verify_diagnostics::Evidence::default();
        let mut gate = Gate { id: F, clean: false, verdict, points: vec![], placement };
        assert_eq!(origins(&set, &overlay, &gate, &[]), expected);
        gate.verdict.issues.clear();
        assert!(origins(&set, &overlay, &gate, &[]).is_empty());
    }

    /// A frame whose input has F under the key NEW.
    fn renamed() -> Frame {
        use super::super::publication::tests::{golden_set, image};
        let flat = golden_set();
        let base = Bank {
            id: F,
            overlay: Arc::new(image(&flat)),
            flat,
            bytes: BTreeMap::new(),
            survey: 1,
            judged: F,
            declared: Declared::none(),
            lines: slip_apply::LineCounts::default(),
            keys: FirstKeys(BTreeMap::from([(NEW, F)])),
        };
        Frame { base: Some(base), movers: BTreeSet::from([NEW]), ..frame() }
    }

    /// The gate names F, and the writes on it are the second pass's, under
    /// its new key.
    #[test]
    fn wp610_the_last_gate_finds_the_writes_and_the_movers_of_a_later_pass() {
        use super::super::issues::{Issue, SPLIT, Source, tests::fold_with_movers};
        use super::super::publication::{
            Verdict,
            tests::{golden_set, image},
        };
        use slip_model::editset::{EditProvenance, FlatSet};
        let mut set = golden_set();
        let provenance: Vec<_> = set
            .edits
            .iter()
            .enumerate()
            .map(|(i, edit)| {
                let mut row = EditProvenance::from_edit(if i == 0 { 2 } else { 1 }, 0, edit);
                row.subjects = vec![NEW];
                row
            })
            .collect();
        let expected: BTreeSet<_> = provenance[0].origins.iter().copied().collect();
        set.flat = Some(FlatSet { provenance, cancelled: vec![] });
        let mut split = Issue::new(SPLIT, Source::Unit(F), vec![]);
        split.entity = Some(F);
        let verdict = Verdict { checked: true, issues: vec![split], ..Verdict::default() };
        let placement = crate::verify_diagnostics::Evidence::default();
        let gate = Gate { id: F, clean: false, verdict, points: vec![], placement };
        let frames = [frame(), renamed()];
        assert_eq!(origins(&set, &image(&set), &gate, &frames), expected);

        let mut reported = fold_with_movers(&[NEW]);
        assert_eq!(image_movers(&reported, &frames).mover_units, [F, G]);
        let file = b"/m.cpp".to_vec();
        reported.local_movers.insert((NEW, file.clone()));
        let prior = fold_with_movers(&[]);
        include_movers(&mut reported, &prior, &frames[1], &mut BTreeMap::new());
        assert_eq!(reported.local_movers, BTreeSet::from([(F, file)]));

        let mut prior = fold_with_movers(&[]);
        for (stayed, key) in [(vec![], F), (vec![NEW], NEW)] {
            prior.stayer_units = stayed;
            let mut reported = fold_with_movers(&[]);
            reported.stayer_units = vec![NEW];
            let mut pins = BTreeMap::from([(NEW, BTreeSet::from(["judge".to_owned()]))]);
            include_movers(&mut reported, &prior, &frames[1], &mut pins);
            assert_eq!(reported.stayer_units, [key]);
            assert!(pins.contains_key(&key));
        }
        // Each pass moved a declaration of F. It is one mover.
        let prior = fold_with_movers(&[F]);
        let mut reported = fold_with_movers(&[NEW]);
        include_movers(&mut reported, &prior, &frames[1], &mut BTreeMap::new());
        assert_eq!(reported.mover_units, [F]);
    }

    /// WP-1132 (`spec/landed/migrate/WP-1132.md`): a reader that names two entities at a place
    /// has an obligation for each. A later pass that edits the place keeps each under its own key.
    #[test]
    fn wp1132_a_later_judgment_asks_for_every_entity_of_a_place_read_twice() {
        use slip_model::overlay::{Content, Obligation, OverlayFile, OverlaySpan, SpellingRole};
        let reader = Digest([9; 32]);
        let image = |keys: [Digest; 2]| {
            let [pre, post] = [F, G].map(|content| Content { size: 20, content });
            let spans = vec![OverlaySpan { pre_lo: 4, pre_hi: 8, post_lo: 4, post_hi: 8 }];
            let path = b"/line.inc".to_vec();
            let role = |spelling| SpellingRole {
                spelling,
                observer: reader,
                role: 2,
                pre_lo: 4,
                pre_hi: 8,
                candidate_only: true,
            };
            Overlay {
                edits: F,
                files: vec![OverlayFile { path, pre, post, spans }],
                spellings: keys.map(|key| Obligation { file: 0, lo: 4, hi: 8, key }).into(),
                heads: vec![],
                spelling_roles: vec![role(0), role(1)],
                residue: vec![],
            }
        };
        // The pass before gave F the key NEW, which this one reads.
        let base = Bank { overlay: Arc::new(image([F, G])), ..renamed().base.unwrap() };
        let mut carried = Overlay { spellings: vec![], ..image([F, G]) };
        carried.spelling_roles.clear();
        carry_obligations(&base, &image([G, NEW]), &mut carried, &Creations::default()).unwrap();
        carried.validate().unwrap();
        assert_eq!(carried.spellings, image([F, G]).spellings);
        assert_eq!(carried.spelling_roles, image([F, G]).spelling_roles);
    }

    #[test]
    fn wp571_the_last_gate_knows_every_entity_the_passes_moved() {
        let only = |key| Frame { movers: BTreeSet::from([key]), ..frame() };
        let reported = super::super::issues::tests::fold_with_movers(&[G]);
        let image = image_movers(&reported, &[only(G), only(F)]);
        assert_eq!(image.mover_units, [F, G]);
        // A TU-local entity is known by its key and file.
        let mut prior = super::super::issues::tests::fold_with_movers(&[F]);
        prior.local_movers.insert((F, b"/m.cpp".to_vec()));
        let mut reported = reported;
        include_movers(&mut reported, &prior, &frame(), &mut BTreeMap::new());
        assert_eq!(reported.mover_units, [F, G]);
        assert_eq!(image_movers(&reported, &[]).local_movers, prior.local_movers);
    }

    #[test]
    fn wp476_perturbed_independent_answers_leave_both_stay_sets_alone() {
        for outcomes in 0..16 {
            let mut frames = [frame(), frame()];
            for (i, f) in frames.iter_mut().enumerate() {
                for (j, lo) in [4, 6].into_iter().enumerate() {
                    let rejected = outcomes & (1 << (2 * i + j)) != 0;
                    if rejected {
                        assert!(step(f, &at(lo), false).is_empty());
                    }
                    assert_eq!(f.ladders.sites[&at(lo)].number(), 1 + usize::from(rejected));
                }
                assert_eq!(f.movers, BTreeSet::from([F, G]));
                assert!(f.stayed.is_empty());
            }
        }
    }

    #[test]
    fn wp610_a_key_goes_back_to_the_original_image_over_every_pass() {
        let k = |n: u8| Digest([n; 32]);
        let pass = |base: Option<&FirstKeys>, pairs: &[(u8, u8)]| {
            FirstKeys::after(base, &pairs.iter().map(|&(a, b)| (k(a), k(b))).collect())
        };
        // 1 becomes 2, then 3. 5 becomes 6 in the first pass alone, and 7
        // becomes 8 in the second.
        let first = pass(None, &[(2, 1), (6, 5)]);
        let second = pass(Some(&first), &[(3, 2), (8, 7)]);
        assert_eq!([2, 6, 9].map(|n| first.of(k(n))), [1, 5, 9].map(k));
        assert_eq!([3, 6, 8, 9].map(|n| second.of(k(n))), [1, 5, 7, 9].map(k));
        // Two entities end at one key, the second time with one that was there
        // before. Neither is it, now or after another pass.
        for pairs in [[(6, 5), (6, 7)], [(9, 7), (9, 9)]] {
            let shared = pass(None, &pairs);
            let none = shared.of(k(pairs[0].0));
            assert!((0..=u8::MAX).all(|n| none != k(n)));
            assert_eq!(pass(Some(&shared), &[(4, pairs[0].0)]).of(k(4)), none);
        }
        // The one that was there before left in the same pass.
        assert_eq!(pass(None, &[(9, 7), (8, 9)]).of(k(9)), k(7));
        // Two readers which give one entity two names for its key agree.
        assert_eq!(pass(Some(&first), &[(3, 1), (3, 2)]).of(k(3)), k(1));
    }

    #[test]
    fn wp476_reserve_the_last_sweep_for_confirmation() {
        let bound = 10;
        for (sweeps, undo) in [(bound - 2, false), (bound - 1, true)] {
            let mut frames = vec![frame()];
            let mut log = Log { sweeps, ..Log::default() };
            let rejected = BTreeSet::from([Origin { pass: 1, site: at(4), rung: 1 }]);
            assert_eq!(
                respond(&mut frames, &mut log, &rejected, &BTreeSet::new(), bound),
                Some((1, undo))
            );
            let [event] = log.replays.as_slice() else { panic!() };
            assert_eq!(
                event.get("action").and_then(Value::as_str),
                Some(if undo { "undo" } else { "step_back" })
            );
            assert_eq!(frames[0].stayed.contains(&F), undo);
            if undo {
                assert_eq!(list(event, "units_undone"), [Value::Str(F.to_string())]);
            } else {
                assert!(list(event, "units_undone").is_empty());
            }
        }
    }

    #[test]
    fn wp511_forced_undo_marks_only_the_discarded_pass_undone() {
        let bound = 10;
        for (sweeps, expected) in [(bound - 2, "stepped_back"), (bound - 1, "undone")] {
            let mut frames = vec![frame(), frame()];
            let mut log = Log { sweeps, ..Log::default() };
            for pass in 1..=2 {
                log.rows.push(json_obj(vec![
                    ("pass", json_u64(pass)),
                    ("state", Value::Str("banked".into())),
                ]));
            }
            let hits = BTreeSet::from([Origin { pass: 1, site: at(4), rung: 1 }]);
            assert_eq!(
                respond(&mut frames, &mut log, &hits, &BTreeSet::new(), bound),
                Some((1, expected == "undone"))
            );
            assert_eq!(frames.len(), 1);
            let [first, second] = log.rows.as_slice() else { panic!("{:?}", log.rows) };
            assert_eq!(first.get("state").and_then(Value::as_str), Some("banked"));
            assert_eq!(second.get("state").and_then(Value::as_str), Some(expected));
        }
    }

    #[test]
    fn wp476_two_replays_then_undo_the_unit_and_list_every_dropped_origin() {
        let mut frames = vec![frame(), frame()];
        let mut log = Log::default();
        let mut suffix = BTreeSet::from([Origin { pass: 2, site: at(6), rung: 1 }]);
        for rung in 1..=3 {
            let rejected = BTreeSet::from([Origin { pass: 1, site: at(4), rung }]);
            let forced = rung == 3;
            assert_eq!(respond(&mut frames, &mut log, &rejected, &suffix, 10), Some((1, forced)));
            log.sweeps += 1;
            suffix.clear();
            assert_eq!(frames.len(), 1);
            let f = &frames[0];
            assert_eq!(f.ladders.sites[&at(6)].number(), 1);
            assert_eq!(f.movers.contains(&F), !forced);
            assert_eq!(f.stayed.contains(&F), forced);
            assert_eq!(
                f.ladders.sites[&at(4)].number(),
                if forced { 0 } else { rung as usize + 1 }
            );
            for decl in [at(0), at(2)] {
                assert_eq!(f.ladders.sites[&decl].number(), usize::from(!forced));
            }
        }
        assert_eq!(list(&log.replays[0], "dropped").len(), 1);
        let last = &log.replays[2];
        assert_eq!(last.get("action").and_then(Value::as_str), Some("undo"));
        assert_eq!(list(last, "units_undone"), [Value::Str(F.to_string())]);
    }
}
