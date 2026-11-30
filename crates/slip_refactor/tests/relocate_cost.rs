//! The map cost of the migration on a real corpus (WP-194 fix round 1, the cost
//! guide's 10% budget): round 0 (digest and facts), the fold, and round 1 (facts
//! and every claim writer, `plan_unit`) over the units of `lib/Support` of the
//! LLVM corpus, under the rule `llvm => acme` with no policy. Prints the wall
//! time of each phase and the process's peak resident set (`VmHWM`).
//!
//! By hand, in release mode:
//! `SLIP_CORPUS_DIR=/build/slip-helper/corpus cargo test --release -p slip_refactor
//! --test relocate_cost -- --ignored --nocapture`; `SLIP_COST_JOBS` (default 6, at
//! most 8) parses that many units at once, `SLIP_COST_ONLY` (a substring of the
//! file path, default `/llvm/lib/Support/`) selects the units.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::sites::Sites;
use slip_model::hash::content_digest;
use slip_model::keys::RuleTable;
use slip_model::migrate::{BasisPartLoader, MigrateRule, Policy};
use slip_model::transform::Ownership;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, FileSource, FoldOptions, fold};
use slip_refactor::relocate::{
    BlobSink, digest_options, extract_facts_from_digest, plan_unit, publish_facts,
};

#[derive(Default)]
struct Store {
    blobs: BTreeMap<Digest, Vec<u8>>,
}

impl BlobSink for Store {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.blobs.contains_key(id))
    }
    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        self.blobs.insert(*id, bytes.to_vec());
        Ok(())
    }
}

impl BlobStore for Store {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        Ok(self.blobs.get(id).cloned())
    }
}

impl BasisPartLoader for Store {
    fn load_part(&self, digest: &Digest) -> Result<Vec<u8>, String> {
        self.blobs.get(digest).cloned().ok_or_else(|| format!("missing basis part {digest}"))
    }
}

struct Disk;

impl FileSource for Disk {
    fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(std::fs::read(String::from_utf8_lossy(path).as_ref()).ok())
    }
}

struct Table {
    items: Vec<(Digest, Vec<u8>, String)>,
}

impl Shards for Table {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.items[index].1.clone()))
    }
    fn len(&self) -> usize {
        self.items.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.items[index].0
    }
    fn observer_file(&self, index: usize) -> Option<String> {
        Some(self.items[index].2.clone())
    }
}

/// The process's peak resident set, in KiB.
fn vm_hwm_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines().find_map(|l| {
                l.strip_prefix("VmHWM:")
                    .and_then(|v| v.trim().trim_end_matches("kB").trim().parse().ok())
            })
        })
        .unwrap_or(0)
}

fn observers(corpus: &std::path::Path, only: &str) -> Vec<(Observer, String)> {
    let cdb = corpus.join("llvm/build/compile_commands.json");
    let raw = std::fs::read(&cdb).unwrap_or_else(|e| panic!("{}: {e}", cdb.display()));
    let slip_model::json::Value::Array(arr) = slip_model::json::parse(&raw).unwrap() else {
        panic!("compile_commands.json is not an array");
    };
    let str_of = |v: Option<&slip_model::json::Value>| match v {
        Some(slip_model::json::Value::Str(s)) => s.clone(),
        _ => String::new(),
    };
    let mut out = Vec::new();
    for (idx, item) in arr.iter().enumerate() {
        let file = str_of(item.get("file"));
        if !file.contains(only)
            || !std::path::Path::new(&file)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("cpp"))
        {
            continue;
        }
        let dir = str_of(item.get("directory"));
        let argv: Vec<Vec<u8>> =
            str_of(item.get("command")).split_whitespace().map(|s| s.as_bytes().to_vec()).collect();
        let bytes = std::fs::read(&file).unwrap();
        let command = Command { directory: dir.into_bytes(), argv, env: Vec::new() };
        let obs = Observer {
            id: command.observer_id(),
            command,
            language: Language::Cxx,
            main: FileRef {
                path: file.clone().into_bytes(),
                size: bytes.len() as u64,
                content: content_digest(&bytes),
            },
            cost_hint: bytes.len() as u64,
            origins: vec![Origin { configuration: 0, entry: idx as u64 }],
        };
        out.push((obs, file));
    }
    out
}

/// Runs `job` on every observer with `jobs` threads (each with the digest's
/// stack), returning the results in observer order.
fn par_map<T: Send>(
    obs: &[(Observer, String)],
    jobs: usize,
    job: &(dyn Fn(&Observer) -> T + Sync),
) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let out: Mutex<BTreeMap<usize, T>> = Mutex::new(BTreeMap::new());
    std::thread::scope(|s| {
        for _ in 0..jobs {
            std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn_scoped(s, || {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= obs.len() {
                            break;
                        }
                        let r = job(&obs[i].0);
                        out.lock().unwrap().insert(i, r);
                    }
                })
                .unwrap();
        }
    });
    out.into_inner().unwrap().into_values().collect()
}

#[test]
#[ignore = "by hand, in release mode: needs the LLVM corpus (SLIP_CORPUS_DIR)"]
#[allow(clippy::too_many_lines)]
fn migrate_map_cost_on_lib_support() {
    let Some(corpus) = std::env::var_os("SLIP_CORPUS_DIR").map(PathBuf::from) else {
        eprintln!("SKIP: SLIP_CORPUS_DIR is not set");
        return;
    };
    let only = std::env::var("SLIP_COST_ONLY").unwrap_or_else(|_| "/llvm/lib/Support/".to_owned());
    let jobs: usize =
        std::env::var("SLIP_COST_JOBS").ok().and_then(|v| v.parse().ok()).unwrap_or(6).clamp(1, 8);
    let obs = observers(&corpus, &only);
    assert!(!obs.is_empty(), "no unit matches {only}");
    let llvm = corpus.join("llvm");
    let mut readonly =
        vec![llvm.join("build").to_string_lossy().into_owned().into_bytes(), b"/usr".to_vec()];
    readonly.sort();
    let own = Ownership {
        owned: vec![llvm.join("src").to_string_lossy().into_owned().into_bytes()],
        readonly,
        rebuilt: Vec::new(),
    };
    let rule = MigrateRule::parse("llvm", "acme").unwrap();
    let opts = || {
        let mut o = ParseOptions::default();
        o.pp_record = true;
        o.written = true;
        o
    };

    // Round 0: digest and facts.
    let t0 = Instant::now();
    let store = Mutex::new(Store::default());
    let r0 = par_map(&obs, jobs, &|o: &Observer| {
        let (mut shard, res) = slip_kiln::parse_observer_with(o, Phase::Map, 0, opts(), |unit| {
            let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
            let rules = RuleTable::new(vec![rule.to_key_rule()]).unwrap();
            let ro = slip_digest::ReadOnlyFiles::new(Some(&own), unit.sm(), &sp);
            let input = slip_digest::Input {
                ast: unit.ast(),
                sm: unit.sm(),
                subject_path: &sp,
                inclusions: unit.inclusions(),
            };
            let d = slip_digest::digest(&input, &digest_options(&rules, &ro));
            extract_facts_from_digest(unit, &d, &rule, &own, &sp)
        })
        .unwrap();
        match res {
            Some(Ok(facts)) => {
                shard.facts = Some(publish_facts(&facts, &mut *store.lock().unwrap()).unwrap());
                Some((shard.outcome.errors, shard.to_bytes()))
            }
            _ => None,
        }
    });
    let round0 = t0.elapsed();
    let mut kept: Vec<(Observer, String)> = Vec::new();
    let mut items = Vec::new();
    let mut skipped = 0usize;
    for ((o, f), r) in obs.iter().zip(r0) {
        match r {
            Some((0, bytes)) => {
                items.push((o.id, bytes, f.clone()));
                kept.push((o.clone(), f.clone()));
            }
            _ => skipped += 1,
        }
    }

    // The fold.
    let t1 = Instant::now();
    let store = store.into_inner().unwrap();
    let mut fo = FoldOptions::new(rule.clone());
    fo.policy = Policy::parse("").unwrap();
    let out =
        fold(&Table { items }, &store, &Disk, &mut fo).unwrap_or_else(|e| panic!("fold: {e}"));
    let folded = t1.elapsed();
    let mut parts = Store::default();
    for (id, bytes) in &out.parts_bytes {
        parts.blobs.insert(*id, bytes.clone());
    }

    // Round 1: facts and every claim writer.
    let t2 = Instant::now();
    let r1 = par_map(&kept, jobs, &|o: &Observer| {
        let (_, res) = slip_kiln::parse_observer_with(o, Phase::Map, 1, opts(), |unit| {
            let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
            let rules = RuleTable::new(vec![rule.to_key_rule()]).unwrap();
            let ro = slip_digest::ReadOnlyFiles::new(Some(&own), unit.sm(), &sp);
            let input = slip_digest::Input {
                ast: unit.ast(),
                sm: unit.sm(),
                subject_path: &sp,
                inclusions: unit.inclusions(),
            };
            let d = slip_digest::digest(&input, &digest_options(&rules, &ro));
            let facts = extract_facts_from_digest(unit, &d, &rule, &own, &sp)?;
            let sites = Sites::new(unit, &own);
            let files = |f: FileId| sites.file_ref(f);
            let plan =
                plan_unit(unit, &rule, &own, Digest([7; 32]), &out.basis, &parts, &files, &sp)?;
            Ok::<_, String>((facts.blobs.len(), plan.counters))
        })
        .unwrap();
        res
    });
    let round1 = t2.elapsed();
    let mut counters: BTreeMap<String, u64> = BTreeMap::new();
    let mut failed = 0usize;
    for r in r1 {
        match r {
            Some(Ok((_, cs))) => {
                for c in cs {
                    *counters.entry(c.name.clone()).or_default() += c.value;
                }
            }
            _ => failed += 1,
        }
    }
    eprintln!(
        "COST|units={}|skipped_with_errors={skipped}|round1_failed={failed}|jobs={jobs}|round0_s={:.2}|fold_s={:.2}|round1_s={:.2}|total_s={:.2}|peak_rss_mib={}",
        obs.len(),
        round0.as_secs_f64(),
        folded.as_secs_f64(),
        round1.as_secs_f64(),
        (round0 + folded + round1).as_secs_f64(),
        vm_hwm_kib() / 1024
    );
    for (k, v) in counters.iter().filter(|(k, _)| k.starts_with("m4.")) {
        eprintln!("COUNTER|{k}|{v}");
    }
}
