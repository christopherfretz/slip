//! Extract only headers actually read on the first map of a retained closure.
use slip_model::{Phase, Plan, Shard, Status, hash::content_digest};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
type Error = Box<dyn std::error::Error>;
fn main() -> Result<(), Error> {
    let args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [corpus, store, manifest, mains] = args.as_slice() else {
        return Err("expected CORPUS MIGRATE-STORE MANIFEST MAIN-LIST".into());
    };
    let corpus = corpus.canonicalize()?;
    let mut plans = Vec::new();
    for entry in fs::read_dir(store.join("plans"))? {
        let path = entry?.path();
        if path.extension().is_some_and(|s| s == "plan")
            && store.join("shards").join(path.file_stem().unwrap()).join("map.1").is_dir()
        {
            plans.push(path);
        }
    }
    let [p] = plans.as_slice() else {
        return Err(format!("expected one map.1 plan, found {}", plans.len()).into());
    };
    let (plan, id) = Plan::from_bytes_with_id(&fs::read(p)?)?;
    if p.file_stem().unwrap() != id.to_string().as_str() {
        return Err("wrong plan id".into());
    }
    let mut headers = BTreeMap::new();
    let mut units = BTreeSet::new();
    let mut other = BTreeSet::new();
    for o in &plan.observers {
        let main = std::str::from_utf8(&o.main.path)?;
        if main.contains(['\n', '\r']) || !Path::new(main).is_absolute() {
            return Err("bad main path".into());
        }
        units.insert(main);
        let path =
            store.join("shards").join(id.to_string()).join("map.1").join(format!("{}.shard", o.id));
        let shard =
            Shard::from_bytes(&fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?)?;
        if o.command.observer_id() != o.id
            || shard.observer != o.id
            || shard.phase != Phase::Map
            || shard.round != 1
            || shard.outcome.status != Status::Ok
        {
            return Err(format!("wrong or failed map.1 shard {}", o.id).into());
        }
        for input in shard.inputs.ok_or("no input record")? {
            let full = Path::new(std::str::from_utf8(&input.path)?);
            let Ok(rel) = full.strip_prefix(&corpus) else { continue };
            if !rel.starts_with("build/include") && !rel.starts_with("build/lib") {
                continue;
            }
            let name = rel.to_str().ok_or("non-UTF8 path")?;
            if !matches!(
                rel.extension().and_then(|s| s.to_str()),
                Some("h" | "H" | "hh" | "hpp" | "hxx" | "h++" | "inc" | "def" | "inl")
            ) {
                other.insert(name.to_owned());
                continue;
            }
            if name.contains(['\n', '\r'])
                || !rel.components().all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                return Err("invalid header path".into());
            }
            if let Some(old) = headers.insert(name.to_owned(), input.content) {
                if old != input.content {
                    return Err(format!("mixed contents for {name}").into());
                }
            } else if full.canonicalize()? != full
                || content_digest(&fs::read(full)?) != input.content
            {
                return Err(format!("changed or redirected input {name}").into());
            }
        }
    }
    eprintln!(
        "plan={id} observers={} mains={} headers={} other={other:?}",
        plan.observers.len(),
        units.len(),
        headers.len()
    );
    if headers.is_empty() {
        return Err("empty generated inventory".into());
    }
    fs::write(manifest, headers.keys().map(|s| format!("{s}\n")).collect::<String>())?;
    fs::write(mains, units.iter().map(|s| format!("{s}\n")).collect::<String>())?;
    Ok(())
}
