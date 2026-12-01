//! zz review 217 (not landed): copy of WP-217's LLVM harness, parametrised by
//! `ZZ_LIB` (a directory under `lib/`) and `ZZ_OWNED` (comma-separated, under the source root).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_model::hash::content_digest;
use slip_model::keys::RuleTable;
use slip_model::migrate::{FACT_KIND_OWNERSHIP, MigrateRule, OwnershipFact, Policy};
use slip_model::transform::Ownership;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, FileSource, FoldOptions, fold};
use slip_refactor::relocate::{BlobSink, digest_options, extract_facts_from_digest, publish_facts};

#[derive(Default)]
struct Store(BTreeMap<Digest, Vec<u8>>);
impl BlobSink for Store {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.0.contains_key(id))
    }
    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        self.0.insert(*id, bytes.to_vec());
        Ok(())
    }
}
impl BlobStore for Store {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get(id).cloned())
    }
}
struct Disk;
impl FileSource for Disk {
    fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(std::fs::read(std::str::from_utf8(path).unwrap()).ok())
    }
}
struct VecShards(Vec<(Digest, Vec<u8>, String)>);
impl Shards for VecShards {
    fn open(&self, i: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.0[i].1.clone()))
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn observer(&self, i: usize) -> Digest {
        self.0[i].0
    }
    fn observer_file(&self, i: usize) -> Option<String> {
        Some(self.0[i].2.clone())
    }
}

fn vm_kb(field: &str) -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines()
        .find(|l| l.starts_with(field))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

const SRC: &str = "/build/slip-helper/corpus/llvm/src/llvm";
const BLD: &str = "/build/slip-helper/corpus/llvm/build";

fn observer_for(tu: &str, lib: &str) -> Observer {
    if let Ok(flags) = std::env::var("ZZ_FLAGS") {
        let argv_s = format!("/usr/bin/clang++-19 {flags} -c {tu}");
        let argv: Vec<Vec<u8>> = argv_s.split_whitespace().map(|s| s.as_bytes().to_vec()).collect();
        let main_bytes = std::fs::read(tu).unwrap();
        let dir = std::path::Path::new(tu).parent().unwrap().to_string_lossy().into_owned();
        let command = Command { directory: dir.into_bytes(), argv, env: Vec::new() };
        return Observer {
            id: command.observer_id(),
            command,
            language: Language::Cxx,
            main: FileRef {
                path: tu.as_bytes().to_vec(),
                size: main_bytes.len() as u64,
                content: content_digest(&main_bytes),
            },
            cost_hint: main_bytes.len() as u64,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
    }
    let argv_s = format!(
        "/usr/bin/clang++-19 -DGTEST_HAS_RTTI=0 -D_GNU_SOURCE -D__STDC_CONSTANT_MACROS \
         -D__STDC_FORMAT_MACROS -D__STDC_LIMIT_MACROS -I{BLD}/lib/{lib} \
         -I{SRC}/lib/{lib} -I{BLD}/include -I{SRC}/include -DNDEBUG -std=c++17 \
         -fno-exceptions -fno-rtti -c {tu}"
    );
    let argv: Vec<Vec<u8>> = argv_s.split_whitespace().map(|s| s.as_bytes().to_vec()).collect();
    let main_bytes = std::fs::read(tu).unwrap();
    let command =
        Command { directory: format!("{BLD}/lib/{lib}").into_bytes(), argv, env: Vec::new() };
    Observer {
        id: command.observer_id(),
        command,
        language: Language::Cxx,
        main: FileRef {
            path: tu.as_bytes().to_vec(),
            size: main_bytes.len() as u64,
            content: content_digest(&main_bytes),
        },
        cost_hint: main_bytes.len() as u64,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    }
}

fn par_map<T: Send, R: Send>(items: Vec<T>, jobs: usize, f: impl Fn(T) -> R + Sync) -> Vec<R> {
    let n = items.len();
    let slots: Vec<Mutex<Option<T>>> = items.into_iter().map(|t| Mutex::new(Some(t))).collect();
    let out: Vec<Mutex<Option<R>>> = (0..n).map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..jobs.max(1).min(n.max(1)) {
            std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn_scoped(s, || {
                    loop {
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        if i >= n {
                            break;
                        }
                        let t = slots[i].lock().unwrap().take().unwrap();
                        let r = f(t);
                        *out[i].lock().unwrap() = Some(r);
                    }
                })
                .unwrap();
        }
    });
    out.into_iter().map(|m| m.into_inner().unwrap().unwrap()).collect()
}

struct R0 {
    tu: String,
    res: Result<(Digest, Vec<u8>), String>,
    extract: Duration,
    refs: u64,
    counter: u64,
}

#[test]
#[ignore = "needs the LLVM corpus; set ZZA1_OUT"]
#[allow(clippy::too_many_lines)]
fn zz_review227_llvm() {
    let Ok(out_path) = std::env::var("ZZA1_OUT") else { return };
    let jobs: usize = std::env::var("ZZA1_JOBS").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
    let lib = std::env::var("ZZ_LIB").unwrap_or_else(|_| "Support".to_owned());
    let dir = std::env::var("ZZ_DIR").unwrap_or_else(|_| format!("{SRC}/lib/{lib}"));
    let mut tus: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".cpp"))
        .collect();
    tus.sort();
    if let Ok(only) = std::env::var("ZZ_TU") {
        tus.retain(|t| only.split(',').any(|o| t == o));
    }
    let tus: Vec<String> = tus.into_iter().map(|t| format!("{dir}/{t}")).collect();
    let ownership = Ownership {
        owned: std::env::var("ZZ_OWNED")
            .unwrap_or_else(|_| "include/llvm/Support,lib/Support".to_owned())
            .split(',')
            .map(|d| if d.starts_with('/') { d.as_bytes().to_vec() } else { format!("{SRC}/{d}").into_bytes() })
            .collect(),
        readonly: vec![b"/".to_vec()],
        rebuilt: Vec::new(),
    };
    let rule = MigrateRule::parse(
        &std::env::var("ZZ_FROM").unwrap_or_else(|_| "llvm".to_owned()),
        &std::env::var("ZZ_TO").unwrap_or_else(|_| "acme".to_owned()),
    )
    .unwrap();
    let mut report = String::new();
    let _ = writeln!(report, "TUs={} jobs={jobs} VmHWM at start={} kB", tus.len(), vm_kb("VmHWM:"));
    let t0 = Instant::now();
    let store = Mutex::new(Store::default());
    let names: Mutex<BTreeMap<Digest, String>> = Mutex::new(BTreeMap::new());
    let r0: Vec<R0> = par_map(tus.clone(), jobs, |tu| {
        let obs = observer_for(&tu, &lib);
        let mut extract = Duration::ZERO;
        let mut refs = 0u64;
        let mut counter = 0u64;
        let res = (|| {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let (mut shard, facts) =
                slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    let rules =
                        RuleTable::new(vec![rule.to_key_rule()]).map_err(|e| e.to_string())?;
                    let ro = slip_digest::ReadOnlyFiles::new(Some(&ownership), unit.sm(), &sp);
                    let input = slip_digest::Input {
                        ast: unit.ast(),
                        sm: unit.sm(),
                        subject_path: &sp,
                        inclusions: unit.inclusions(),
                    };
                    let dopts = digest_options(&rules, &ro);
                    let d = slip_digest::digest(&input, &dopts);
                    let n = unit.ast().written_refs.len() as u64;
                    let t = Instant::now();
                    let r = extract_facts_from_digest(unit, &d, &rule, &ownership, &sp);
                    Ok::<_, String>((r, t.elapsed(), n))
                })
                .map_err(|e| format!("parse: {e:?}"))?;
            let (facts, el, n) = facts.ok_or("no unit")??;
            extract = el;
            refs = n;
            let facts = facts?;
            counter = zz_counter(&facts);
            {
                let mut nm = names.lock().unwrap();
                for (blob, _) in facts.blobs.values() {
                    if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                        for ent in OwnershipFact::from_bytes(pl).unwrap().entities {
                            nm.insert(ent.key, ent.name);
                        }
                    }
                }
            }
            shard.facts = Some(publish_facts(&facts, &mut *store.lock().unwrap())?);
            Ok::<_, String>((obs.id, shard.to_bytes()))
        })();
        R0 { tu, res, extract, refs, counter }
    });
    let _ = writeln!(report, "round0 wall {:?}", t0.elapsed());
    let mut ok = Vec::new();
    let mut err_kinds: BTreeMap<String, u64> = BTreeMap::new();
    let (mut ext, mut refs, mut counter) = (Duration::ZERO, 0u64, 0u64);
    for r in r0 {
        ext += r.extract;
        refs += r.refs;
        counter += r.counter;
        if r.counter > 0 {
            let _ = writeln!(report, "counter {} {}", r.tu, r.counter);
        }
        match r.res {
            Ok((id, b)) => ok.push((id, b, r.tu)),
            Err(e) => {
                let kind: String = e.split(':').take(2).collect::<Vec<_>>().join(":");
                *err_kinds.entry(kind).or_default() += 1;
                let _ = writeln!(report, "round0 ERROR {}: {e}", r.tu);
            }
        }
    }
    let _ = writeln!(
        report,
        "extract total {ext:?} refs {refs} us/ref {:.4}",
        ext.as_secs_f64() * 1e6 / refs.max(1) as f64
    );
    let _ = writeln!(report, "USED-disagreement counter {counter}");
    let _ = writeln!(report, "extract errors by kind {err_kinds:?}");
    let store = store.into_inner().unwrap();
    if let Ok(ex) = std::env::var("ZZ_EXCLUDE") {
        ok.retain(|sh| !ex.split(',').any(|e| sh.2.ends_with(e)));
        let _ = writeln!(report, "ZZ_EXCLUDE: {} TUs remain", ok.len());
    }
    let tf = Instant::now();
    let pol = std::env::var("ZZ_POLICY").unwrap_or_default().replace("\\n", "\n");
    // Converge as `--on-refusal pin` (at most 6 rounds).
    let mut pins: Vec<Digest> = Vec::new();
    for round in 0..6 {
        let mut o = FoldOptions::new(rule.clone(), ownership.clone());
        o.policy = Policy::parse(&pol).unwrap();
        o.pins.clone_from(&pins);
        match fold(&VecShards(ok.clone()), &store, &Disk, &mut o) {
            Err(e) => {
                let _ = writeln!(report, "CONVERGE round {round}: fold error {e}");
                break;
            }
            Ok(f) => {
                let mut kinds: BTreeMap<String, u64> = BTreeMap::new();
                let mut fresh: Vec<Digest> = Vec::new();
                for (pf, part) in &f.file_parts {
                    for b in &part.blocks {
                        for r in &b.refusals {
                            *kinds.entry(format!("{:?}", r.kind)).or_default() += 1;
                            {
                                let nm = names.lock().unwrap();
                                let some: Vec<String> = r.pins.iter().take(if std::env::var_os("ZZ_PINS").is_some() { usize::MAX } else { 4 }).map(|k| nm.get(k).cloned().unwrap_or_default()).collect();
                                let _ = writeln!(report, "  REFUSAL round {round} {} {}..{} {:?} pins {} e.g. {some:?}", String::from_utf8_lossy(pf), r.lo, r.hi, r.kind, r.pins.len());
                            }
                            fresh.extend(r.pins.iter().filter(|k| !pins.contains(k)).copied());
                        }
                    }
                }
                fresh.sort();
                fresh.dedup();
                let _ = writeln!(
                    report,
                    "CONVERGE round {round}: refusals {kinds:?} new pins {} stay_set {} ({:?})",
                    fresh.len(),
                    f.stay_set.entries.len(),
                    tf.elapsed()
                );
                if fresh.is_empty() {
                    break;
                }
                pins.extend(fresh);
            }
        }
    }
    let tf = Instant::now();
    let mut fopts = FoldOptions::new(rule.clone(), ownership.clone());
    fopts.policy = Policy::parse(&pol).unwrap();
    fopts.pins.clone_from(&pins);
    let _ = writeln!(report, "final fold with {} pins", pins.len());
    let folded = match fold(&VecShards(ok.clone()), &store, &Disk, &mut fopts) {
        Ok(f) => Some(f),
        Err(e) => {
            let _ = writeln!(report, "FOLD ERROR (all shards): {e}");
            let mut bad = Vec::new();
            for sh in &ok {
                let mut o1 = FoldOptions::new(rule.clone(), ownership.clone());
                o1.policy = Policy::parse(&pol).unwrap();
                if let Err(e1) = fold(&VecShards(vec![sh.clone()]), &store, &Disk, &mut o1) {
                    let _ = writeln!(report, "  fold alone fails: {} : {e1}", sh.2);
                    bad.push(sh.2.clone());
                }
            }
            ok.retain(|sh| !bad.contains(&sh.2));
            let _ = writeln!(report, "excluded {} TUs; {} remain", bad.len(), ok.len());
            let mut o2 = FoldOptions::new(rule.clone(), ownership.clone());
            o2.policy = Policy::parse(&pol).unwrap();
            match fold(&VecShards(ok.clone()), &store, &Disk, &mut o2) {
                Ok(f) => Some(f),
                Err(e2) => {
                    let _ = writeln!(report, "FOLD ERROR (after exclusion): {e2}");
                    None
                }
            }
        }
    };
    let _ = writeln!(report, "fold {:?}", tf.elapsed());
    if let Some(f) = folded {
        let mut kinds: BTreeMap<String, u64> = BTreeMap::new();
        for part in f.file_parts.values() {
            for b in &part.blocks {
                for r in &b.refusals {
                    *kinds.entry(format!("{:?}", r.kind)).or_default() += 1;
                }
            }
        }
        let mut disp: BTreeMap<String, u64> = BTreeMap::new();
        let mut runs = 0usize;
        for part in f.file_parts.values() {
            for b in &part.blocks {
                *disp.entry(format!("{:?}", b.disposition)).or_default() += 1;
                runs += b.runs.len();
            }
        }
        let mut stay: Vec<String> = f.stay_set.entries.iter().map(|e| format!("{e:?}")).collect();
        stay.sort();
        let fp = content_digest(stay.join("\n").as_bytes());
        let _ = writeln!(report, "PLAN dispositions {disp:?} runs {runs} stay_set digest {fp:?}");
        let _ = writeln!(
            report,
            "fold refusals by kind {kinds:?}; unkeyed_blocks {}; stay_set {}; notes {}",
            f.unkeyed_blocks,
            f.stay_set.entries.len(),
            f.notes.len()
        );
        if std::env::var("ZZ_STAYS").is_ok() {
            let nm = names.lock().unwrap();
            let mut v: Vec<String> = f
                .stay_set
                .entries
                .iter()
                .map(|e| format!("STAY {} {:?}", nm.get(&e.key).cloned().unwrap_or_default(), e.reasons))
                .collect();
            v.sort();
            for l in v {
                let _ = writeln!(report, "{l}");
            }
        }
        if let Ok(pat) = std::env::var("ZZ_SHOW") {
            let nm = names.lock().unwrap();
            for (k, n) in nm.iter() {
                if pat.split(',').any(|p| n.contains(p)) {
                    let _ = writeln!(report, "SHOW {} {n}", if f.stay_set.contains(k) { "stay" } else { "move" });
                }
            }
        }
    }
    let _ = writeln!(report, "VmHWM at end={} kB", vm_kb("VmHWM:"));
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let tail = stat.rsplit(')').next().unwrap_or("");
    let f: Vec<&str> = tail.split_whitespace().collect();
    let tick = |i: usize| f.get(i).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let _ = writeln!(report, "wall total {:?} user {:.1}s sys {:.1}s", t0.elapsed(), tick(11) as f64 / 100.0, tick(12) as f64 / 100.0);
    std::fs::write(&out_path, &report).unwrap();
}

fn zz_counter(f: &slip_refactor::relocate::ObserverFacts) -> u64 {
    let _ = f;
    0
}
