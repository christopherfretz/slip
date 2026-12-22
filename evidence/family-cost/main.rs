//! Replay physical ties from retained survey shards. Does not parse sources or open a writable store.
use slip_model::{
    Digest,
    edits::GroupMember,
    editset::EditSet,
    migrate::{BasisRoot, HoldRow, RouteKind, UnitRef},
    overlay::Overlay,
    transform::Transform,
};
use slip_reduce::{
    Shards,
    fold::{BlobStore, Derived, FoldOptions, NoFiles, Physical, Wraps, fold},
};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
};
type Keys = Set<Digest>;
type Result<T> = std::result::Result<T, Box<dyn Error>>;
struct Survey {
    root: PathBuf,
    dir: PathBuf,
    ids: Vec<Digest>,
}
impl Shards for Survey {
    fn len(&self) -> usize {
        self.ids.len()
    }
    fn observer(&self, i: usize) -> Digest {
        self.ids[i]
    }
    fn open(&self, i: usize) -> std::result::Result<Option<Vec<u8>>, String> {
        load(self.dir.join(format!("{}.shard", self.ids[i])))
    }
}
fn load(p: PathBuf) -> std::result::Result<Option<Vec<u8>>, String> {
    fs::read(&p).map(Some).map_err(|e| format!("{}: {e}", p.display()))
}
impl BlobStore for Survey {
    fn get(&self, k: &Digest) -> std::result::Result<Option<Vec<u8>>, String> {
        load(self.root.join("blobs").join(k.to_string()))
    }
}
fn read(p: &Path) -> Result<Vec<u8>> {
    Ok(fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?)
}
fn unique(root: &Path, ext: &str, prefix: &str) -> Result<PathBuf> {
    let mut found = vec![];
    for e in fs::read_dir(root)? {
        let p = e?.path();
        if p.extension().is_some_and(|x| x == ext)
            && p.file_name().unwrap().to_string_lossy().starts_with(prefix)
        {
            found.push(p);
        }
    }
    if found.len() != 1 {
        return Err(format!(
            "expected one {prefix}*.{ext} in {}, found {}",
            root.display(),
            found.len()
        )
        .into());
    }
    Ok(found.pop().unwrap())
}
fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let root = PathBuf::from(
        args.next().ok_or("usage: family-cost MIGRATE_STORE OVERLAY_PREFIX [KEYS_FILE ...]")?,
    );
    if !root.join("basis.1").is_file() {
        return Err("pass the migrate-store directory containing basis.1".into());
    }
    let path = unique(
        &root.join("overlays"),
        "ovly",
        &args.next().ok_or("need control overlay id or unique prefix")?,
    )?;
    let (ov, oid) = Overlay::from_bytes_with_id(&read(&path)?)?;
    if path.file_stem().unwrap().to_string_lossy() != oid.to_string() {
        return Err("overlay ID mismatch".into());
    }
    let b = BasisRoot::from_bytes(&read(&root.join("basis.1"))?)?;
    let edts = root.join(format!("edits/{}.edts", ov.edits));
    let (set, plan, transform) = if edts.try_exists()? {
        let (set, eid) = EditSet::from_bytes_with_id(&read(&edts)?)?;
        if eid != ov.edits {
            return Err("edit ID mismatch".into());
        }
        let ids = (set.plan, set.transform);
        (Some(set), ids.0, ids.1)
    } else {
        let (plan, transform) = retained(&root, &b)?;
        (None, plan, transform)
    };
    let (tr, tid) =
        Transform::from_bytes_with_id(&read(&root.join(format!("transforms/{transform}.trfm")))?)?;
    if tid != transform {
        return Err("transform ID mismatch".into());
    }
    let maps = root.join(format!("shards/{plan}"));
    let lane = env::var("SURVEY").unwrap_or_else(|_| {
        if maps.join("map.2305843009213693952").is_dir() {
            "map.2305843009213693952".into()
        } else {
            "map.0".into()
        }
    });
    if !lane.starts_with("map.") || lane[4..].parse::<u64>().is_err() {
        return Err("invalid SURVEY".into());
    }
    let input = Survey { dir: maps.join(&lane), ids: b.observers.clone(), root };
    let mut opts = FoldOptions::new(b.rule.clone(), tr.ownership, Wraps::Wired, Derived::Unwired);
    opts.physical_only = true;
    opts.unlisted_readonly = true;
    opts.policy = b.policy.clone();
    let mut fo =
        fold(&input, &input, &NoFiles, &mut opts).map_err(|e| format!("fold {lane}: {e:?}"))?;
    if fo.root_digest != b.root_digest() {
        return Err(format!(
            "basis mismatch: stored {} replay {}, stays match={} pins match={} (check SURVEY)",
            b.root_digest(),
            fo.root_digest,
            b.stay_set == fo.basis.stay_set,
            b.pins == fo.basis.pins
        )
        .into());
    }
    let t = fo.physical.take().unwrap();
    let movers: Keys = fo.mover_units.iter().copied().collect();
    let owned = movers.len() + fo.stayer_units.len();
    eprintln!(
        "overlay={oid} basis={} survey={lane} observers={} owned={owned} movers={} names={} locations={} cap={}",
        b.root_digest(),
        input.len(),
        movers.len(),
        t.names.len(),
        t.lookups.values().map(Map::len).sum::<usize>(),
        owned / 100
    );
    drop(fo);
    let active = match set {
        Some(set) => groups(&input, &set)?,
        None => replay_groups(&input, &ov, tid, &t, &movers)?,
    };
    run(&t, &movers, active, owned / 100, args.collect())
}
fn label(t: &Physical, k: &Digest) -> String {
    format!("{}@{}", &k.to_string()[..12], t.label(k).unwrap_or("?"))
}
fn show(t: &Physical, ks: &Keys) -> String {
    ks.iter().map(|k| label(t, k)).collect::<Vec<_>>().join(",")
}
fn participants(row: &HoldRow) -> Keys {
    let mut keys = Keys::new();
    let mut add = |u: UnitRef| {
        if let UnitRef::Keyed(k) = u {
            keys.insert(k);
        }
    };
    if let Some(h) = row.holder {
        add(h)
    }
    for route in &row.routes {
        add(route.found);
        match &route.kind {
            RouteKind::AdlNs { bringers } => bringers.iter().copied().for_each(&mut add),
            RouteKind::OrdUdir { directives } => directives.iter().copied().for_each(&mut add),
            RouteKind::OrdNs => {}
        }
    }
    keys
}
fn groups(input: &Survey, set: &EditSet) -> Result<Vec<(String, Keys)>> {
    use slip_model::{
        Shard,
        migrate::{FACT_KIND_MEMBERS, FactBlob, MembersFact},
    };
    let mut spans = Map::<&[u8], Map<_, _>>::new();
    let mut groups: Vec<(String, Keys)> = vec![];
    for e in &set.edits {
        if e.subjects.len() > 1 {
            spans
                .entry(&set.files[e.file as usize].path)
                .or_default()
                .insert((e.lo, e.hi), &e.subjects);
        }
    }
    let mut seen = Keys::new();
    let mut openings = Set::new();
    for i in 0..input.len() {
        let s = Shard::from_bytes(&input.open(i)?.ok_or("missing survey")?)?;
        for id in s.facts.iter().flat_map(|facts| &facts.blobs) {
            if !seen.insert(*id) {
                continue;
            }
            let b = FactBlob::from_bytes(&input.get(id)?.ok_or("missing fact")?)?;
            let Some(active) = spans.get(b.file.as_slice()) else { continue };
            if let Some(data) = b.row(FACT_KIND_MEMBERS) {
                for op in MembersFact::from_bytes(data)?.openings {
                    if let Some(at) = op.name
                        && let Some(keys) = active.get(&at)
                        && openings.insert((b.file.clone(), at))
                    {
                        groups.push((
                            format!("opening:{}:{}", String::from_utf8_lossy(&b.file), at.0),
                            keys.iter().copied().collect(),
                        ));
                    }
                }
            }
        }
    }
    for (i, g) in set.groups.iter().enumerate() {
        groups.push((
            format!("atomic:{i}"),
            g.iter().flat_map(|&ix| set.edits[ix as usize].subjects.iter().copied()).collect(),
        ));
    }
    for (i, g) in set.insertions.groups.iter().enumerate() {
        groups.push((
            format!("insertion_group:{i}"),
            g.iter()
                .flat_map(|member| match *member {
                    GroupMember::Replace(j) => &set.edits[j as usize].subjects,
                    GroupMember::Insert(j) => &set.insertions.edits[j as usize].subjects,
                })
                .copied()
                .collect(),
        ));
    }
    groups.retain(|(_, ks)| ks.len() > 1);
    Ok(groups)
}
fn run(
    t: &Physical,
    movers: &Keys,
    active: Vec<(String, Keys)>,
    cap: usize,
    files: Vec<String>,
) -> Result<()> {
    let mut batches = vec![];
    if files.is_empty() {
        for name in ["AArch64", "Intrinsic", "StringLiteral", "StringRef"] {
            let keys: Keys = t
                .names
                .iter()
                .filter(|(_, (ns, d))| {
                    let parts: Vec<_> = ns.iter().map(Vec::as_slice).collect();
                    match name {
                        "AArch64" => {
                            parts == [b"llvm".as_slice(), b"AArch64"]
                                && matches!(
                                    d.spelling.as_slice(),
                                    b"CPUFeatures" | b"FMVInfo" | b"getFMVInfo"
                                )
                        }
                        "Intrinsic" => parts.starts_with(&[b"llvm".as_slice(), b"Intrinsic"]),
                        _ => parts == [b"llvm".as_slice()] && d.spelling == name.as_bytes(),
                    }
                })
                .map(|(k, _)| *k)
                .collect();
            batches.push((name.to_string(), keys));
        }
    } else {
        for file in files {
            let mut keys = Keys::new();
            for line in fs::read_to_string(&file)?.lines().map(str::trim).filter(|s| !s.is_empty())
            {
                let k = Digest::from_hex(line)
                    .ok_or_else(|| format!("invalid digest in {file}: {line}"))?;
                if !movers.contains(&k) && !t.names.contains_key(&k) {
                    return Err(format!("unknown key {k}").into());
                }
                keys.insert(k);
            }
            if keys.is_empty() {
                return Err(format!("no seed keys in {file}").into());
            }
            batches.push((file, keys));
        }
    }

    let stays = |k: &Digest| !movers.contains(k);
    let mut baseline = Set::new();
    for path in t.lookups.keys() {
        for row in t.broken(path, 0, u64::MAX, &stays) {
            baseline.insert(std::ptr::from_ref(row));
        }
    }
    eprintln!(
        "active_ties={} initially_broken={} (omitted from deltas)",
        active.len(),
        baseline.len()
    );
    let mut families = Map::<_, Keys>::new();
    for (&k, (ns, d)) in &t.names {
        if !d.scope.iter().any(|s| s.unnamed) {
            families.entry((ns, &d.scope, &d.name)).or_default().insert(k);
        }
    }
    let split: Vec<_> = families.values().filter(|g| g.len() > 1 && g.is_subset(movers)).collect();
    for (name, seeds) in batches {
        let start: Keys = seeds.intersection(movers).copied().collect();
        println!(
            "seed\t{name}\trecorded={}\tmoving={}\talready_stays={}\t{}",
            seeds.len(),
            start.len(),
            seeds.len() - start.len(),
            show(t, &seeds)
        );
        if seeds.is_empty() {
            println!("missing_seed\t{name}");
            continue;
        }
        for (path, decls) in &t.declarations {
            for d in decls.iter().filter(|d| !d.keys.is_disjoint(&seeds)) {
                println!(
                    "declaration\t{name}\t{}:{}..{}\t{}",
                    String::from_utf8_lossy(path),
                    d.lo,
                    d.hi,
                    show(t, &d.keys.intersection(&seeds).copied().collect())
                );
            }
        }
        for include_openings in [false, true] {
            let mode = if include_openings { "with_writes" } else { "replan" };
            let mut current = start.clone();
            let mut ever = Set::new();
            let mut step = 0;
            loop {
                step += 1;
                let mut next = current.clone();
                let mut counts = Map::<String, usize>::new();
                let mut add = |k: Digest, kind: &str, from: &str| {
                    if movers.contains(&k) && next.insert(k) {
                        *counts.entry(kind.split(':').next().unwrap().to_owned()).or_default() += 1;
                        println!(
                            "edge\t{name}\t{mode}\t{step}\t{kind}\t{from}\t{k}\t{}",
                            t.label(&k).unwrap_or("?")
                        );
                    }
                };
                for (k, (src, kind)) in t.closure_edges(&current) {
                    add(k, kind, &label(t, &src))
                }
                for (why, g) in &active {
                    if !include_openings && why.starts_with("opening:") {
                        continue;
                    }
                    if let Some(src) = g.intersection(&current).next() {
                        for k in g.difference(&current) {
                            add(*k, why, &label(t, src));
                        }
                    }
                }
                for g in &split {
                    if let Some(k) = g.intersection(&current).next() {
                        for &d in g.difference(&current) {
                            add(d, "name_family", &label(t, k))
                        }
                    }
                }
                let pinned = |k: &Digest| stays(k) || current.contains(k);
                let mut broken = 0;
                for path in t.lookups.keys() {
                    for r in t.broken(path, 0, u64::MAX, &pinned) {
                        let id = std::ptr::from_ref(r);
                        if baseline.contains(&id) {
                            continue;
                        }
                        broken += 1;
                        let loc = format!("{}:{}", String::from_utf8_lossy(path), r.site);
                        let subjects = participants(r);
                        let co = t.co_location(path, r.site, r.site + 1, &pinned);
                        let sm = t.smallest_tie(path, r.site, r.site + 1, &subjects, &pinned);
                        let desc = |p: &Option<Vec<Digest>>| {
                            p.as_ref()
                                .map(|keys| show(t, &keys.iter().copied().collect()))
                                .unwrap_or_else(|| "-".into())
                        };
                        if ever.insert(id) {
                            println!(
                                "break\t{name}\t{mode}\t{step}\t{loc}\t{:?}\tparticipants={}\tco={}\tsmallest={}\t{:?}",
                                r.class,
                                show(t, &subjects),
                                desc(&co),
                                desc(&sm),
                                r.routes
                            );
                        }
                        if let Some(keys) = sm {
                            for k in keys {
                                add(k, "lookup", &loc)
                            }
                        }
                    }
                }
                println!(
                    "round\t{name}\t{mode}\t{step}\tbefore={}\tbroken_vs_basis={broken}\tafter={}\t{counts:?}",
                    current.len(),
                    next.len()
                );
                if next == current {
                    println!(
                        "result\t{name}\t{mode}\tkeys={}\tcap={cap}\tover_cap={}\tbroken_ever={}\tstill_broken={broken}",
                        next.len(),
                        next.len() > cap,
                        ever.len()
                    );
                    break;
                }
                current = next;
            }
        }
    }
    Ok(())
}
// A failed publication has an OVLY and SHRDs but never publishes EDTS.
// Require a unique plan and match the request by the transform id in the map itself.
fn retained(root: &Path, b: &BasisRoot) -> Result<(Digest, Digest)> {
    let p = unique(&root.join("plans"), "plan", &env::var("PLAN").unwrap_or_default())?;
    let plan =
        Digest::from_hex(&p.file_stem().unwrap().to_string_lossy()).ok_or("invalid plan id")?;
    for observer in &b.observers {
        let path = root.join(format!("shards/{plan}/map.1/{observer}.shard"));
        if !path.is_file() {
            continue;
        }
        if let Some(e) = slip_model::Shard::from_bytes(&read(&path)?)?.edits {
            return Ok((plan, e.transform));
        }
    }
    let file =
        unique(&root.join("transforms"), "trfm", &env::var("TRANSFORM").unwrap_or_default())?;
    let tid = Digest::from_hex(&file.file_stem().unwrap().to_string_lossy())
        .ok_or("invalid transform id")?;
    Ok((plan, tid))
}

fn replay_groups(
    input: &Survey,
    ov: &Overlay,
    tid: Digest,
    t: &Physical,
    movers: &Keys,
) -> Result<Vec<(String, Keys)>> {
    use slip_model::edits::Piece;
    let mut by_file = Map::new();
    let mut active = Set::new();
    for f in &ov.files {
        let mut spans = Map::new();
        for span in &f.spans {
            spans
                .entry((span.pre_lo, span.pre_hi))
                .or_insert_with(Vec::new)
                .push(span.post_lo as usize..span.post_hi as usize);
        }
        if let Some(roots) = t.roots.get(&f.path) {
            for r in roots {
                for site in &r.sites {
                    if site.0 < site.1 && spans.contains_key(site) {
                        let keys: Keys = r.units.intersection(movers).copied().collect();
                        if keys.len() > 1 {
                            active.insert((
                                format!("opening:{}:{}", String::from_utf8_lossy(&f.path), site.0),
                                keys,
                            ));
                        }
                    }
                }
            }
        }
        by_file.insert(&f.path, (spans, f.post.content));
    }
    let mut blobs = Map::new();
    let mut seen = Set::new();
    let mut partial = 0;
    let mut map_rows = 0;
    for observer in &input.ids {
        let p = input.dir.with_file_name("map.1").join(format!("{observer}.shard"));
        if !p.is_file() {
            continue;
        }
        let Some(e) = slip_model::Shard::from_bytes(&read(&p)?)?.edits else { continue };
        if e.transform != tid {
            return Err("map transform mismatch".into());
        }
        map_rows += 1;
        for (kind, g) in e
            .groups
            .iter()
            .map(|g| ("atomic", g.iter().copied().map(GroupMember::Replace).collect::<Vec<_>>()))
            .chain(e.insert_groups.iter().cloned().map(|g| ("insertion_group", g)))
        {
            let mut keys = Keys::new();
            let mut matched = 0;
            let mut unknown = false;
            for item in &g {
                let (file, pos, pieces, subjects) = match *item {
                    GroupMember::Replace(i) => {
                        let c = &e.claims[i as usize];
                        (c.file, (c.lo, c.hi), &c.pieces, &c.subjects)
                    }
                    GroupMember::Insert(i) => {
                        let c = &e.insertions[i as usize];
                        (c.file, (c.at, c.at), &c.pieces, &c.subjects)
                    }
                };
                keys.extend(subjects);
                let path = &e.files[file as usize].path;
                let Some((spans, id)) = by_file.get(path) else { continue };
                let Some(ranges) = spans.get(&pos) else { continue };
                let mut text = Vec::new();
                for piece in pieces {
                    match piece {
                        Piece::Literal(b)
                        | Piece::Spelled { text: b, .. }
                        | Piece::Identifier { text: b, .. }
                        | Piece::Dependent { text: b, .. } => text.extend_from_slice(b),
                        Piece::Copy(_) => {
                            unknown = true;
                            break;
                        }
                    }
                }
                if unknown {
                    continue;
                }
                if !blobs.contains_key(id) {
                    blobs.insert(*id, input.get(id)?.ok_or("post blob missing")?);
                }
                let post = &blobs[id];
                if ranges.iter().any(|r| post.get(r.clone()) == Some(text.as_slice())) {
                    matched += 1;
                }
            }
            if keys.len() < 2 {
                continue;
            }
            if matched == g.len() {
                if seen.insert((kind, keys.clone())) {
                    active.insert((format!("{kind}:{}", seen.len()), keys));
                }
            } else if matched > 0 || unknown {
                partial += 1;
            }
        }
    }
    eprintln!(
        "source=OVLY+map.1 map_rows={map_rows}/{} partial_or_copy_group_observations={partial} (omitted); transient judge-only groups unavailable",
        input.len()
    );
    Ok(active.into_iter().collect())
}
