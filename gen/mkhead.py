import sys
src = open(sys.argv[1]).read().split('\n')
head = '\n'.join(src[:514]) + '\n'
def rep(s, old, new, n=1):
    assert s.count(old) == n, (old, s.count(old))
    return s.replace(old, new)
head = rep(head, '#![allow(clippy::too_many_lines, reason = "each test lists its variants together")]',
 '#![allow(dead_code, unused, clippy::all)]')
head = rep(head, '    for _ in 0..4 {\n', '    let mut outs: Vec<FoldOutput> = Vec::new();\n    for _ in 0..max_rounds() {\n')
head = rep(head, '        let done = seen.is_empty();\n        rounds.push(seen);\n        if done {\n            last = Some(out);\n            break;\n        }\n',
 '        check_no_runs_under_refused_root(tag, &out);\n        let done = seen.is_empty();\n        rounds.push(seen);\n        if done {\n            last = Some(out);\n            break;\n        }\n        outs.push(out);\n')
head = rep(head, 'no convergence in 4 rounds', 'no convergence in max rounds')
head = rep(head, '        posts.push(format!("--- {rel}\\n{post}"));\n',
 '        posts.push(format!("--- {rel}\\n{post}"));\n        let keep = std::path::Path::new("/Volumes/AgentWork/slip-helper/.build/review-175/f/images").join(tag);\n        for (sub, text) in [("pre", pre.as_str()), ("post", post.as_str())] {\n            let p = keep.join(sub).join(rel);\n            std::fs::create_dir_all(p.parent().unwrap()).unwrap();\n            std::fs::write(p, text).unwrap();\n        }\n')
head += r'''
fn max_rounds() -> usize {
    std::env::var("ZZ_MAX_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(16)
}

/// Q5: in every round, a root opening that carries a block-level `include_split` or
/// `macro_body` refusal at its own bounds has no runs anywhere in its subtree.
fn check_no_runs_under_refused_root(tag: &str, out: &FoldOutput) {
    if std::env::var_os("ZZ_NO_RUNS_CHECK").is_none() {
        return;
    }
    for (file, part) in &out.file_parts {
        let bl = &part.blocks;
        for b in bl {
            let is_root = !bl.iter().any(|o| o.open_offset != b.open_offset && o.body_lo <= b.open_offset && b.close_offset <= o.body_hi);
            if !is_root { continue; }
            let at_root = b.refusals.iter().any(|r| r.lo == b.open_offset && r.hi == b.close_offset);
            if !at_root { continue; }
            for c in bl {
                if c.open_offset >= b.open_offset && c.close_offset <= b.close_offset {
                    assert!(c.runs.is_empty(), "{tag}: runs under a refused root in {}@{}", String::from_utf8_lossy(file), c.open_offset);
                }
            }
        }
    }
}

thread_local! {
    static LINKS: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Folds once and returns the raw output.
fn fold_once(fx: &Fixture, policy: &str, pins: &[Digest]) -> Result<FoldOutput, String> {
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse(policy).unwrap();
    opts.pins = pins.to_vec();
    fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts).map_err(|e| format!("{e}"))
}

fn dump_views(fx: &Fixture) -> String {
    let mut s = String::new();
    for ((f, o), v) in fx.views() {
        let _ = writeln!(s, "view {}@{o}: {v:?}", String::from_utf8_lossy(&f).rsplit('/').next().unwrap());
    }
    s
}

fn raw(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) -> String {
    let fx = Fixture::build(tag, files, obs);
    let names = fx.names();
    let by_key: BTreeMap<Digest, &String> = names.iter().map(|(n, k)| (*k, n)).collect();
    let mut s = dump_views(&fx);
    for o in &fx.extracted {
        for (blob, _) in o.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                let f = MembersFact::from_bytes(pl).unwrap();
                for op in &f.openings {
                    let ms: Vec<String> = op.members.iter().map(|m| format!("{}@{}..{}", by_key.get(&m.key).map_or("?".to_owned(), |n| (*n).clone()), m.lo, m.hi)).collect();
                    let _ = writeln!(s, "members {}@{}..{} path={:?} inc={} skipped={} {ms:?} barriers={:?}", String::from_utf8_lossy(&blob.file).rsplit('/').next().unwrap(), op.open_offset, op.close_offset, op.namespace_path.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>(), op.in_included_root, op.has_skipped_group, op.barriers.iter().map(|b| (b.lo, b.hi, b.kind)).collect::<Vec<_>>());
                }
            }
        }
    }
    match fold_once(&fx, policy, &[]) {
        Ok(out) => {
            for e in &out.stay_set.entries {
                let _ = writeln!(s, "stay {} {:?}", by_key.get(&e.key).map_or("?".to_owned(), |n| (*n).clone()), e.reasons);
            }
            for (f, p) in &out.file_parts {
                for b in &p.blocks {
                    let _ = writeln!(s, "block {}@{} {:?} runs={:?} refusals={:?}", String::from_utf8_lossy(f).rsplit('/').next().unwrap(), b.open_offset, b.disposition, b.runs.iter().map(|r| (r.lo, r.hi)).collect::<Vec<_>>(), b.refusals.iter().map(|r| (r.kind, r.lo, r.hi, r.pins.iter().map(|k| by_key.get(k).map_or("?".to_owned(), |n| (*n).clone())).collect::<Vec<_>>())).collect::<Vec<_>>());
                }
            }
        }
        Err(e) => { let _ = writeln!(s, "FOLD ERROR {e}"); }
    }
    s
}

/// Runs one case, catching a panic; prints the verdict and summary.
fn probe(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) -> bool {
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(tag, files, obs, policy).summary()));
    match res {
        Ok(s) => { eprintln!("PROBE {tag}: OK\n{s}"); true }
        Err(e) => {
            let m = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_owned())).unwrap_or_default();
            eprintln!("PROBE {tag}: FAILED\n{m}");
            eprintln!("RAW {tag}:\n{}", raw(&format!("{tag}_raw"), files, obs, policy));
            false
        }
    }
}
'''
open(sys.argv[2], 'w').write(head)
