//! Banked migration passes. A worker always sees one image over the source tree.
use std::io;
use std::sync::Arc;

use slip_apply::Files;
use slip_model::Overlay;
use slip_reduce::ladder::{Insertion, Ladders, Range, Site};

use super::{
    BTreeMap, Digest, DiskFileSource, DiskFiles, EditSet, Failure, KeyedShards, MigrateRule,
    Object, Phase, Result, Shard, Status, Store, Value, blame, commands, json_obj, json_u64,
    map_to_json, original_image, observations, sweep,
};

pub(super) struct Base<'a> {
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
}

impl Bank {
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
        let dir = observations(store,self.survey)?;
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
            let data=std::fs::read(dir.join(observer.to_string())).map_err(|e|Failure::Input(e.to_string()))?;
            let (row,id) = Shard::from_bytes_with_id(&data).map_err(|e|Failure::Input(e.to_string()))?;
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
        Ok(KeyedShards::new(store, self.flat.plan, plan, selection, ids)
            .from_observations(dir))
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
    let empty = original_image(next.plan, next.transform);
    let prior = base.map_or(&empty, |b| &b.flat);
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
        declared: &slip_model::declared::Declared,
        survey: u64,
        judged: Digest,
    ) -> Result<Self> {
        let problem = |e| commands::store_failure(store.root(), &e);
        let flat_id = store.publish_object(Object::EditSet, &flat.to_bytes()).map_err(problem)?;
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
        Ok(Self { id, flat, overlay, bytes, survey, judged })
    }
}

pub(super) const REPLAYS: u64 = 2;

#[derive(Default)]
pub(super) struct Log {
    pub rows: Vec<Value>,
    pub sweeps: u64,
    pub replays: Vec<Value>,
}

fn list<'a>(v: &'a Value, name: &str) -> &'a [Value] {
    v.get(name).and_then(Value::as_array).unwrap_or_default()
}

impl Log {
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
        let judges = list(&result.report, "blame").len() as u64;
        self.sweeps += 1 + judges;
        self.rows.push(json_obj(vec![
            ("pass", json_u64(self.rows.len() as u64 + 1)),
            ("state", Value::Str(state.into())),
            ("cause", Value::Str(result.stop.clone())),
            ("sweeps", json_u64(1 + judges)),
            ("proposed", json_u64(sites.len() as u64)),
            ("accepted_by_rung", map_to_json(&accepted)),
            ("refuted_by_cause", map_to_json(&refuted)),
            ("unchanged", json_u64(unchanged)),
            ("movers_gained", json_u64(gained)),
            ("wall_ns", json_u64(wall)),
            ("image", image.map_or(Value::Null, |id| Value::Str(id.to_string()))),
            ("judge_round", result.gate.as_ref().map_or(Value::Null, |g| json_u64(g.verify_round))),
        ]));
    }

    pub fn append(self, doc: &mut Value, limit: u64, rounds: u64) {
        if let Value::Object(fields) = doc {
            fields.push(("passes".into(), Value::Array(self.rows)));
            fields.push(("sweeps".into(), json_u64(self.sweeps + 1)));
            fields.push((
                "sweep_bound".into(),
                json_u64(
                    limit.saturating_mul(rounds.saturating_add(1)).saturating_add(1 + REPLAYS),
                ),
            ));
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

pub fn combined(
    store: &Store,
    flat: &EditSet,
    prior: &Overlay,
    next: &Overlay,
) -> Result<Arc<Overlay>> {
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
            overlay.files.push(slip_model::overlay::OverlayFile {
                path: f.path.clone(),
                pre,
                post: f.post,
                spans: vec![],
            });
            overlay.files.sort_by(|a, b| a.path.cmp(&b.path));
        }
    }
    let mut roles = Vec::new();
    for source in [prior, next] {
        let earlier = std::ptr::eq(source, prior);
        for (index, mut s) in source.spellings.iter().copied().enumerate() {
            let path = &source.files[s.file as usize].path;
            if earlier {
                let file = &next.files[next.find(path).unwrap()];
                let Some((lo, hi)) = file.kept_post_range(s.lo, s.hi) else { continue };
                s.lo = lo;
                s.hi = hi;
            }
            s.file = overlay.find(path).unwrap() as u64;
            overlay.spellings.push(s);
            for mut role in
                source.spelling_roles.iter().filter(|r| r.spelling == index as u64).copied()
            {
                if !earlier && let Some(i) = prior.find(path) {
                    let f = &prior.files[i];
                    let inverse = slip_model::overlay::OverlayFile {
                        path: vec![],
                        pre: f.post,
                        post: f.pre,
                        spans: f
                            .spans
                            .iter()
                            .map(|e| slip_model::overlay::OverlaySpan {
                                pre_lo: e.post_lo,
                                pre_hi: e.post_hi,
                                post_lo: e.pre_lo,
                                post_hi: e.pre_hi,
                            })
                            .collect(),
                    };
                    let range = inverse
                        .kept_post_range(role.pre_lo, role.pre_hi)
                        .or_else(|| {
                            f.spans
                                .iter()
                                .find(|e| e.post_lo <= role.pre_lo && e.post_hi >= role.pre_hi)
                                .map(|e| (e.pre_lo, e.pre_hi))
                        })
                        .ok_or_else(|| Failure::Input("no original spelling range".into()))?;
                    (role.pre_lo, role.pre_hi) = range;
                }
                roles.push((s, role));
            }
        }
        for mut h in source.heads.clone() {
            let path = &source.files[h.file as usize].path;
            if earlier {
                let Some((_, hi)) =
                    next.files[next.find(path).unwrap()].kept_post_range(h.hi - 1, h.hi)
                else {
                    continue;
                };
                h.hi = hi;
            }
            h.file = overlay.find(path).unwrap() as u64;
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
    overlay.validate().map_err(Failure::Input)?;
    Ok(Arc::new(overlay))
}

pub fn gate(
    basis: &mut super::judge::Basis<'_>,
    overlay: &Arc<Overlay>,
    declared: &slip_model::declared::Declared,
    driver: &mut super::judge::Driver,
    err: &mut dyn io::Write,
) -> Result<(bool, Digest, super::publication::Verdict)> {
    let problem = |e| commands::store_failure(basis.store.root(), &e);
    let id = basis.store.publish_object(Object::Overlay, &overlay.to_bytes()).map_err(problem)?;
    let decl = basis.store.publish_declared(&declared.to_bytes()).map_err(problem)?;
    let round = driver.take_gate_round()?;
    let sites = slip_verify::run::migration::final_sites(overlay)
        .ok_or_else(|| Failure::Input("invalid final spelling scope".into()))?;
    let (report, checked, _) = basis.compare(
        round,
        (id, &crate::image::Image::overlay(id, Arc::clone(overlay))),
        (declared, decl),
        &sites,
        Some(&mut crate::verify_diagnostics::Evidence::new()),
        err,
    )?;
    let verdict =
        super::publication::verdict_of(&report, &checked, round, std::collections::BTreeSet::new());
    let clean = sweep::publishable(&checked, &verdict, sites.len(), basis.plan.observers.len());
    Ok((clean, id, verdict))
}
