//! Inspect the proof behind a stringization without rebuilding an image.
use slip_digest::{
    map::with_input, markable_edits_from_overlay, spelling::check_pre_string_claims,
};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::{Phase, Plan, Shard, Status, hash::content_digest, overlay::Overlay};
use std::{env, ffi::OsStr, fs, os::unix::ffi::OsStrExt, path::Path};

fn main() {
    let args: Vec<_> = env::args().collect();
    assert!(
        args.len() >= 7,
        "usage: literal-claims STORE PLAN_ID OVERLAY_ID VERIFY_ROUND HEADER READER.cpp ..."
    );
    let store = Path::new(&args[1]);
    let (plan, pid) = Plan::from_bytes_with_id(
        &fs::read(store.join(format!("plans/{}.plan", args[2]))).expect("plan"),
    )
    .expect("decode plan");
    let (overlay, oid) = Overlay::from_bytes_with_id(
        &fs::read(store.join(format!("overlays/{}.ovly", args[3]))).expect("overlay"),
    )
    .expect("decode overlay");
    assert_eq!(pid.to_string(), args[2]);
    assert_eq!(oid.to_string(), args[3]);
    let round = args[4].parse::<u64>().expect("decimal verify round");
    let edits = markable_edits_from_overlay(&overlay);
    println!("plan={pid} overlay={oid} edits={} round={round}", overlay.edits);
    let mut found = false;
    for (index, file) in overlay.files.iter().enumerate() {
        let path = Path::new(OsStr::from_bytes(&file.path));
        if !path.ends_with(&args[5]) {
            continue;
        }
        found = true;
        let post =
            fs::read(store.join("blobs").join(file.post.content.to_string())).expect("post blob");
        assert_eq!(content_digest(&post), file.post.content);
        println!("header={} pre={} post={}", path.display(), file.pre.content, file.post.content);
        for s in &file.spans {
            let text = String::from_utf8_lossy(&post[s.post_lo as usize..s.post_hi as usize]);
            println!("span {}..{} -> {}..{} {text:?}", s.pre_lo, s.pre_hi, s.post_lo, s.post_hi);
        }
        let local: Vec<_> = edits.iter().filter(|m| m.file == file.path).cloned().collect();
        for i in overlay.obligations_of(index) {
            let ob = overlay.spellings[i];
            let mark = local.iter().find(|m| m.claim_id == i as u64).map(|m| m.pre_lo..m.pre_hi);
            println!("claim={i} post={}..{} key={} markable_pre={mark:?}", ob.lo, ob.hi, ob.key);
        }
        for name in &args[6..] {
            let mut matched = false;
            for observer in &plan.observers {
                if !Path::new(OsStr::from_bytes(&observer.main.path)).ends_with(name) {
                    continue;
                }
                matched = true;
                let id = observer.id;
                let shard = Shard::from_bytes(
                    &fs::read(store.join(format!("shards/{pid}/verify.{round}/{id}.shard")))
                        .expect("verify shard"),
                )
                .expect("decode shard");
                assert_eq!(shard.observer, id);
                let binding = shard.binding.as_ref().expect("binding");
                assert_eq!(binding.overlay, Some(oid), "wrong judgment");
                println!(
                    "reader={name} observer={id} declared={} outcome={:?} verdict={:?}",
                    binding.declared,
                    shard.outcome.status,
                    shard.verdict.as_ref().map(|v| v.kind)
                );
                let pre = env::var_os("CHECK_PRE").map(|_| {
                    assert_eq!(
                        content_digest(&fs::read(path).expect("original header")),
                        file.pre.content
                    );
                    let mut opts = ParseOptions::default();
                    opts.written = true;
                    opts.pp_record = true;
                    opts.lookups = true;
                    let (parsed, out) =
                        parse_observer_with(observer, Phase::Map, 0, opts, |unit| {
                            with_input(unit, &|p| p.to_vec(), |input| {
                                check_pre_string_claims(unit, input, &local)
                            })
                        })
                        .expect("parse pre");
                    assert_eq!(parsed.outcome.status, Status::Ok, "{:?}", parsed.outcome);
                    out.expect("missing pre").expect("pre claims")
                });
                let Some(s) = shard.spellings.as_ref() else {
                    println!("no spelling section");
                    continue;
                };
                for i in overlay.obligations_of(index).map(|i| i as u64) {
                    let before = pre.as_ref().map(|set| set.contains(&i));
                    let post =
                        s.held.iter().any(|span| span.first <= i && i < span.first + span.count);
                    let failed = s.failed.iter().find(|row| row.index == i);
                    println!("claim={i} pre_held={before:?} post_held={post} failure={failed:?}");
                }
                for c in &shard.counters {
                    if c.name.contains("relax") || c.name.contains("strings") {
                        println!("{}={}", c.name, c.value);
                    }
                }
            }
            assert!(matched, "no observer for {name}");
        }
    }
    assert!(found, "no matching overlay file");
}
