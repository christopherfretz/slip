//! Read-only replay of one retained map.1 observer. Never retarget diagnostics.
use slip_digest::{display_name, map::with_input, query::Keys};
use slip_kiln::kiln::ast::{
    ids::DeclId,
    written_refs::{RefLookup, RouteKind},
};
use slip_kiln::kiln::source::{FileId, Loc};
use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::{Digest, Phase, Plan, Shard, Status};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::PathBuf,
};

type Requests = BTreeMap<Vec<u8>, BTreeMap<u32, Vec<String>>>;

fn report(unit: &Unit<'_>, requests: &Requests) -> Result<Vec<String>, String> {
    let sm = unit.sm();
    let ast = unit.ast();
    let refs = &ast.written_refs;
    let mut wanted = HashMap::new();
    let mut out = Vec::new();
    for file in sm.file_ids() {
        let Some(path) = unit.real_path(file) else { continue };
        let Some(points) = requests.get(path) else { continue };
        wanted.insert(file, points);
        let b = sm.text(file).as_bytes();
        for (&p, ids) in points {
            let at = p as usize;
            if at >= b.len() {
                return Err(format!("caret {p} outside {file:?}"));
            }
            let context = String::from_utf8_lossy(&b[at.saturating_sub(20)..b.len().min(at + 40)]);
            for id in ids {
                out.push(format!(
                    "{id}\tquery\t{file:?}\t{p}\t{p}\t{:?}\t{:?}",
                    String::from_utf8_lossy(path),
                    context
                ));
            }
        }
    }
    if requests
        .keys()
        .any(|path| !wanted.keys().any(|&f| unit.real_path(f) == Some(path.as_slice())))
    {
        return Err("requested input absent in the replay".into());
    }
    let point = |loc: Loc| sm.offset_of(sm.spelling_loc(loc));
    let hits = |f: FileId, a: u32, b: u32, radius: u32| {
        let mut ret = Vec::new();
        if let Some(q) = wanted.get(&f) {
            for (&p, ids) in q.range(a.saturating_sub(radius)..=b.saturating_add(radius)) {
                let exact = a == p || (a < p && p < b);
                if !exact && radius == 0 {
                    continue;
                }
                for id in ids {
                    ret.push((id.as_str(), if exact { "at" } else { "near" }));
                }
            }
        }
        ret
    };
    with_input(unit, &|path| path.to_vec(), |input| {
        let mut keys = Keys::new(input);
        let mut ds = HashMap::new();
        let mut ident = |d: DeclId| -> String {
            ds.entry(d)
                .or_insert_with(|| {
                    let node = ast.decls.get(d);
                    let key = match keys.key_id(d) {
                        Ok(k) => k.to_string(),
                        Err(e) => keys
                            .content_key_id(d)
                            .map_or_else(|_| format!("error:{e:?}"), |k| format!("content:{k}")),
                    };
                    let place = point(node.loc())
                        .map(|(f, p)| format!("{}@{p}", sm.file_name(f)))
                        .unwrap_or_default();
                    format!("{d:?} {:?} {:?} {key} {place:?}", node.kind(), display_name(ast, d))
                })
                .clone()
        };
        macro_rules! record {
            ($matches:expr,$where:expr,$which:expr,$r:expr,$udir:expr,$how:expr,$state:expr,$routes:expr,$selected:expr) => {{
                let r = $r;
                let mut detail = format!(
                    "{} how={:?} state={:?} entity={} found={} udir={}",
                    $which,
                    $how,
                    $state,
                    r.entity.map(&mut ident).unwrap_or_default(),
                    r.found.map(&mut ident).unwrap_or_default(),
                    ($udir).map(&mut ident).unwrap_or_default()
                );
                for route in $routes {
                    let scope = match route.kind {
                        RouteKind::Ordinary { scope, .. } => scope,
                        RouteKind::Qualified { ns, .. } | RouteKind::AdlNamespace { ns } => ns,
                        RouteKind::AdlFriend { class } | RouteKind::Member { class, .. } => class,
                    };
                    detail.push_str(&format!(
                        " | selected={:?} {:?} found={} scope={} directives={:?} steps={:?}",
                        ($selected)(route),
                        route.kind,
                        ident(route.found),
                        ident(scope),
                        refs.route_udirs(route).iter().copied().map(&mut ident).collect::<Vec<_>>(),
                        refs.qual_steps(route)
                    ));
                }
                for &(i, association) in $matches {
                    out.push(format!("{i}\t{association}\t{}\t{detail}", $where));
                }
            }};
        }
        let mut entries = HashMap::new();
        for (id, e) in refs.iter() {
            let Some((f, a)) = point(e.range.lo) else { continue };
            if !wanted.contains_key(&f) {
                continue;
            }
            let Some((g, b)) = point(e.range.hi) else { continue };
            if g != f || b < a {
                continue;
            }
            let rows = hits(f, a, b, 12);
            if rows.is_empty() {
                continue;
            }
            let q = point(refs.qualified_lo(id)).filter(|&(ff, _)| ff == f).map(|(_, p)| p);
            let location = format!(
                "{f:?}\t{a}\t{b}\t{id:?} {:?} qualifier={:?} qualified_lo={q:?} flags={} macro={} spelling={:?}",
                e.role,
                e.qualifier,
                e.flags,
                e.range.lo.is_macro(),
                String::from_utf8_lossy(&sm.text(f).as_bytes()[a as usize..b as usize])
            );
            let location = format!(
                "{location} first_path={:?} directives={:?}",
                ast.udir_path_status(id),
                ast.udir_path(id).iter().copied().map(&mut ident).collect::<Vec<_>>()
            );
            let how = if e.how == RefLookup::None { e.default_how() } else { e.how };
            record!(
                &rows,
                location,
                "entry",
                e,
                refs.using_directive(id),
                how,
                refs.route_state(id),
                refs.routes(id),
                |route| Some(refs.route_selected(id, route))
            );
            entries.insert(id, (location, rows));
        }
        for (_, s) in refs.specs() {
            let Some((at, rows)) = entries.get(&s.entry) else { continue };
            let how =
                if s.how == RefLookup::None { s.default_how(refs.get(s.entry)) } else { s.how };
            record!(
                rows,
                at,
                format!("spec={:?}", s.spec),
                s,
                s.udir,
                how,
                refs.spec_route_state(s),
                refs.spec_routes(s),
                |route| Some(refs.spec_route_selected(s, route))
            );
        }
        for (key, _) in refs.subst_keys() {
            for s in refs.subst_rows(key) {
                let Some((at, rows)) = entries.get(&s.entry) else { continue };
                let how =
                    if s.how == RefLookup::None { s.default_how(refs.get(s.entry)) } else { s.how };
                record!(
                    rows,
                    at,
                    format!("subst={key:?}"),
                    s,
                    s.udir,
                    how,
                    refs.subst_route_state(s),
                    refs.subst_routes(s),
                    |route| Some(refs.subst_route_selected(s, route))
                );
            }
        }
        for t in refs.token_less_selections() {
            let Some((f, a)) = point(t.loc) else { continue };
            let rows = hits(f, a, a, 24);
            if rows.is_empty() {
                continue;
            }
            record!(
                &rows,
                format!("{f:?}\t{a}\t{a}\ttokenless"),
                format!("{:?}", t.cause),
                t,
                t.udir,
                t.how,
                refs.token_less_route_state(t),
                refs.token_less_routes(t),
                |_| None::<bool>
            );
        }
        for d in ast.decls.ids() {
            let Some((f, a)) = point(ast.decls.get(d).loc()) else { continue };
            for (i, _) in hits(f, a, a, 0) {
                out.push(format!("{i}\tdecl_anchor\t{f:?}\t{a}\t{a}\t{}", ident(d)));
            }
        }
        out.sort();
        out
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 4 {
        return Err("usage: wp556_lookup MIGRATE_STORE OBSERVER_HEX QUERIES.tsv".into());
    }
    let root = PathBuf::from(&args[1]);
    let reader = Digest::from_hex(&args[2]).ok_or("invalid reader id")?;
    let mut plans = Vec::new();
    for entry in fs::read_dir(root.join("plans"))? {
        let file = entry?.path();
        if file.extension().and_then(|s| s.to_str()) != Some("plan") {
            continue;
        }
        let shard = root
            .join("shards")
            .join(file.file_stem().unwrap())
            .join("map.1")
            .join(format!("{reader}.shard"));
        if shard.exists() {
            plans.push((file, shard));
        }
    }
    if plans.len() != 1 {
        return Err(format!("expected one matching map.1 plan, got {}", plans.len()).into());
    }
    let (p, s) = plans.pop().unwrap();
    let (plan, id) = Plan::from_bytes_with_id(&fs::read(&p)?)?;
    if p.file_stem().unwrap() != id.to_string().as_str() {
        return Err("plan id mismatch".into());
    }
    let observer =
        plan.observers.iter().find(|o| o.id == reader).ok_or("observer absent from plan")?;
    let old = Shard::from_bytes(&fs::read(&s)?)?;
    if observer.command.observer_id() != reader
        || old.observer != reader
        || old.phase != Phase::Map
        || old.round != 1
        || old.outcome.status != Status::Ok
    {
        return Err("wrong or failed map.1 shard".into());
    }
    let inputs = old.inputs.as_ref().ok_or("no recorded pre-inputs")?;
    let mut requests = Requests::new();
    for line in fs::read_to_string(&args[3])?.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        if fields.len() != 3 {
            return Err(format!("invalid query {line:?}").into());
        }
        let suffix = format!("/{}", fields[1]);
        let paths: Vec<_> =
            inputs.iter().filter(|file| file.path.ends_with(suffix.as_bytes())).collect();
        if paths.len() != 1 {
            return Err(
                format!("ambiguous or absent suffix {suffix:?}: {} matches", paths.len()).into()
            );
        }
        requests
            .entry(paths[0].path.clone())
            .or_default()
            .entry(fields[2].parse()?)
            .or_default()
            .push(fields[0].to_string());
    }
    if requests.is_empty() {
        return Err("empty request".into());
    }
    let mut opt = ParseOptions::default();
    opt.written = true;
    opt.pp_record = true;
    opt.odr_uses = true;
    opt.lookups = old.negatives.is_some();
    opt.resolve_skipped_includes = root.join("placement-hazards.1").exists();
    let (new, result) =
        parse_observer_with(observer, Phase::Map, 1, opt, |unit| report(unit, &requests))?;
    if new.outcome.status != Status::Ok || new.inputs != old.inputs {
        return Err(format!(
            "pre-image replay mismatch: {:?}, expected {} inputs got {}",
            new.outcome,
            inputs.len(),
            new.inputs.as_ref().map_or(0, Vec::len)
        )
        .into());
    }
    let rows = result.ok_or("no replay")??;
    eprintln!(
        "plan={id} observer={reader} matched_inputs={} command_id=ok paths_and_digests=ok rows={}",
        inputs.len(),
        rows.len()
    );
    for row in rows {
        println!("{row}");
    }
    Ok(())
}
