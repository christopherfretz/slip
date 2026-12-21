// Build in the same checkout with the existing slip_model rlib.
// trace SUMMARY STORE [INDEX ...] (defaults to all ordinary slots on small fixtures).
use slip_model::{
    Overlay, Shard,
    json::{self, Value},
};
use std::{env, fs, path::Path};
fn main() {
    let a: Vec<_> = env::args().collect();
    let summary = json::parse(&fs::read(&a[1]).unwrap()).unwrap();
    let store = Path::new(&a[2]);
    let plan = summary.get("plan").unwrap().as_str().unwrap();
    let pass = &summary.get("rounds").unwrap().as_array().unwrap()[0]
        .get("judge_passes")
        .unwrap()
        .as_array()
        .unwrap()[0];
    let id = pass.get("overlay").unwrap().as_str().unwrap();
    let round = pass.get("verify_round").unwrap().as_u64().unwrap();
    let (o, oid) =
        Overlay::from_bytes_with_id(&fs::read(store.join(format!("overlays/{id}.ovly"))).unwrap())
            .unwrap();
    assert_eq!(id, oid.to_string());
    let indices: Vec<usize> = if a.len() > 3 {
        a[3..].iter().map(|s| s.parse().unwrap()).collect()
    } else {
        (0..o.spellings.len().min(64)).collect()
    };
    println!(
        "image {id} judge {round} blinded {:?} slots {}",
        pass.get("m4.rq.judge.blinded").and_then(Value::as_u64),
        o.spellings.len()
    );
    for &i in &indices {
        let ob = &o.spellings[i];
        let file = &o.files[ob.file as usize];
        let text = fs::read(store.join(format!("blobs/{}", file.post.content))).ok();
        let bytes = text
            .as_ref()
            .and_then(|t| t.get(ob.lo as usize..ob.hi as usize))
            .map(|b| String::from_utf8_lossy(b));
        let roles: Vec<_> = o
            .spelling_roles
            .iter()
            .filter(|r| r.spelling == i as u64)
            .map(|r| {
                (
                    r.observer.to_string()[..12].to_string(),
                    r.role,
                    r.candidate_only,
                    r.pre_lo,
                    r.pre_hi,
                )
            })
            .collect();
        let file_name = String::from_utf8_lossy(file.path.rsplit(|b| *b == b'/').next().unwrap());
        println!(
            "slot {i} {file_name} {}..{} {:?} key {} roles {:?}",
            ob.lo, ob.hi, bytes, ob.key, roles
        );
    }
    let dir = store.join(format!("shards/{plan}"));
    for unit in summary.get("units").unwrap().as_array().unwrap() {
        let reader = unit.get("observer").unwrap().as_str().unwrap();
        let read = |phase: &str| {
            fs::read(dir.join(format!("{phase}/{reader}.shard")))
                .ok()
                .map(|b| Shard::from_bytes(&b).unwrap())
        };
        let pre = read("map.9223372036854775808");
        let post = read(&format!("verify.{round}"));
        if let Some(s) = &post {
            assert_eq!(reader, s.observer.to_string());
            assert_eq!(s.round, round);
            if let Some(binding) = &s.binding {
                assert_eq!(binding.overlay, Some(oid));
            }
        }
        let mut lines = vec![];
        for &i in &indices {
            let ob = &o.spellings[i];
            let file = &o.files[ob.file as usize];
            let state = |shard: &Option<Shard>, expected: slip_model::Digest| match shard
                .as_ref()
                .and_then(|s| s.inputs.as_ref())
            {
                None => "unknown",
                Some(files) => match files.iter().find(|f| f.path == file.path) {
                    Some(f) if f.content == expected => "match",
                    Some(_) => "other",
                    None => "absent",
                },
            };
            let before = state(&pre, file.pre.content);
            let after = state(&post, file.post.content);
            let vote = match post.as_ref().and_then(|s| s.spellings.as_ref()) {
                None => "no-section",
                Some(s)
                    if s.held
                        .iter()
                        .any(|h| (h.first..h.first + h.count).contains(&(i as u64))) =>
                {
                    "held"
                }
                Some(s) if s.failed.iter().any(|f| f.index == i as u64) => "failed",
                Some(_) => "unmarked",
            };
            let role = o
                .spelling_roles
                .iter()
                .any(|r| r.spelling == i as u64 && r.observer.to_string() == reader);
            if role
                || before == "match"
                || after == "match"
                || before == "other"
                || after == "other"
            {
                lines.push(format!("{i}:pre={before},post={after},role={role},{vote}"));
            }
        }
        if !lines.is_empty() {
            let main = unit
                .get("main_path")
                .unwrap()
                .as_str()
                .unwrap()
                .rsplit('/')
                .next()
                .unwrap();
            println!(
                "{} {main} {:?} {:?} {}",
                &reader[..12],
                post.as_ref().map(|s| s.outcome.status),
                post.as_ref()
                    .and_then(|s| s.verdict.as_ref())
                    .map(|v| v.kind),
                lines.join(" ")
            );
        }
    }
}
