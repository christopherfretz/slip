//! Read a retained migrate-run store. No reparse or changes to the store.
//! Arguments: STORE SUMMARY HEADER_SUFFIX ROOT SITE_LO [SITE_HI].
use slip_model::{
    Shard,
    json::{Value, parse},
    migrate::{DirectiveScope, DirectivesFact, FACT_KIND_DIRECTIVES, FactBlob, MigrateRule},
};
use std::{env, fs, path::Path};
fn text(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap().to_owned()
}
fn rows<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).unwrap_or_default()
}
fn main() {
    let args: Vec<String> = env::args().collect();
    let store = Path::new(&args[1]);
    let report = parse(&fs::read(&args[2]).unwrap()).unwrap();
    let path = args[3].as_bytes();
    let root = args[4].as_bytes();
    let start = args[5].parse::<u64>().unwrap();
    let end = args.get(6).map(|s| s.parse::<u64>().unwrap()).unwrap_or(start + root.len() as u64);
    let shards = store.join("shards").join(text(&report, "plan"));
    let mut n = 0;
    for unit in rows(&report, "units") {
        let id = text(unit, "observer");
        let map = shards.join("map.0").join(format!("{id}.shard"));
        let Ok(bytes) = fs::read(&map) else {
            eprintln!("No map.0 record for {id}");
            continue;
        };
        let shard = Shard::from_bytes(&bytes).unwrap();
        assert_eq!(shard.observer.to_string(), id);
        let Some(input) = shard.inputs.iter().flatten().find(|f| f.path.ends_with(path)) else {
            continue;
        };
        n += 1;
        println!(
            "reader={} {} file={} pre={}",
            id,
            text(unit, "main_path"),
            String::from_utf8_lossy(&input.path),
            input.content
        );
        let mut count = 0;
        for hash in shard.facts.iter().flat_map(|f| &f.blobs) {
            let raw = fs::read(store.join("blobs").join(hash.to_string())).unwrap();
            let fact = FactBlob::from_bytes(&raw).unwrap();
            if fact.file != input.path {
                continue;
            }
            let Some(payload) = fact.row(FACT_KIND_DIRECTIVES) else {
                continue;
            };
            for d in DirectivesFact::from_bytes(payload).unwrap().entries {
                if d.nominated.len() != 1 || d.nominated[0] != root {
                    continue;
                }
                count += 1;
                println!(
                    "  map directive={} unit_pos={} scope={} reached={} unkeyed={} witnesses={:?} before={} after={}",
                    d.file_offset,
                    d.unit_pos,
                    match &d.scope {
                        DirectiveScope::Namespace(path) if path.is_empty() => "::".to_owned(),
                        DirectiveScope::Namespace(path) => MigrateRule::format_path(path),
                        DirectiveScope::Block { end_unit_pos } =>
                            format!("block ending {end_unit_pos}"),
                    },
                    d.reached.len(),
                    d.reached_unkeyed,
                    d.witnesses,
                    d.before_sample.len(),
                    d.after_sample.len()
                );
            }
        }
        println!("  mapped root directives in this header={count}");
        for round in rows(&report, "rounds") {
            let Some(ladder) = round.get("site_ladders") else {
                continue;
            };
            for b in rows(ladder, "blame") {
                let number = b.get("verify_round").and_then(Value::as_u64).unwrap();
                let file = shards.join(format!("verify.{number}")).join(format!("{id}.shard"));
                if let Ok(bytes) = fs::read(&file) {
                    let judge = Shard::from_bytes(&bytes).unwrap();
                    assert_eq!((judge.observer, judge.round), (shard.observer, number));
                    if let Some(read) = judge.inputs.iter().flatten().find(|f| f.path == input.path)
                    {
                        println!(
                            "  verify.{number} worker={:?} post={} overlay={}",
                            judge.outcome.status,
                            read.content,
                            text(b, "overlay")
                        );
                    }
                }
                for r in rows(b, "refutations") {
                    if r.get("reader").and_then(Value::as_str) != Some(&id) {
                        continue;
                    }
                    let Some(t) = r.get("target") else { continue };
                    if t.get("path")
                        .and_then(Value::as_str)
                        .is_none_or(|s| !s.as_bytes().ends_with(path))
                        || t.get("lo").and_then(Value::as_u64) != Some(start)
                        || t.get("hi").and_then(Value::as_u64) != Some(end)
                    {
                        continue;
                    }
                    let Some(ev) = r.get("evidence") else {
                        continue;
                    };
                    println!(
                        "    {} {}",
                        text(r, "reason"),
                        ev.get("kind").and_then(Value::as_str).unwrap_or_default()
                    );
                    for k in ["pre", "post"] {
                        if let Some(hit) = ev.get(k).filter(|h| {
                            h.get("node").and_then(Value::as_str) == Some("using_directive")
                        }) {
                            println!(
                                "      {k} directive {} {}",
                                hit.get("offset").and_then(Value::as_u64).unwrap_or_default(),
                                text(hit, "what")
                            );
                        }
                    }
                    for point in rows(ev, "sites") {
                        if point.get("kind").and_then(Value::as_str) == Some("Caret") {
                            println!(
                                "      caret {} {}",
                                text(point, "path"),
                                point.get("lo").and_then(Value::as_u64).unwrap()
                            );
                        }
                    }
                }
            }
        }
    }
    println!("matched survey readers={n}");
}
