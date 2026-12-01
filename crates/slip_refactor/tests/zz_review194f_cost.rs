//! Review 194f (not for merge): relocate_cost with the rule from ZZ_FROM / ZZ_TO.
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
    BlobSink, ChainOpening, FileCondMap, OpeningWriter, digest_options, extract_facts_from_digest,
    plan_unit, publish_facts,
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
    // `SLIP_COST_EXCLUDE`: comma-separated substrings of unit paths to leave out
    // (a unit Kiln cannot parse yet, such as `TypeSize.cpp`).
    let excl = std::env::var("SLIP_COST_EXCLUDE").unwrap_or_default();
    let obs: Vec<_> = observers(&corpus, &only)
        .into_iter()
        .filter(|(_, f)| excl.is_empty() || !excl.split(',').any(|x| f.contains(x)))
        .collect();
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
    let rule = MigrateRule::parse(&std::env::var("ZZ_FROM").unwrap_or_else(|_| "llvm".into()), &std::env::var("ZZ_TO").unwrap_or_else(|_| "acme".into())).unwrap();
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
                if shard.outcome.errors != 0 {
                    eprintln!("ZZSKIP|errors={}|{:?}", shard.outcome.errors, shard.outcome);
                }
                shard.facts = Some(publish_facts(&facts, &mut *store.lock().unwrap()).unwrap());
                Some((shard.outcome.errors, shard.to_bytes()))
            }
            Some(Err(e)) => {
                eprintln!("ZZSKIP|err|{e:?}");
                None
            }
            None => {
                eprintln!("ZZSKIP|none|errors={}", shard.outcome.errors);
                None
            }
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
    // The basis's size: its per-file parts (kind 41 among their extensions).
    let parts_bytes: usize = out.parts_bytes.values().map(Vec::len).sum();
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
            // Extracted as round 1 does, so its time is measured; not reported.
            let _facts = extract_facts_from_digest(unit, &d, &rule, &own, &sp)?;
            let sites = Sites::new(unit, &own);
            let files = |f: FileId| sites.file_ref(f);
            let plan =
                plan_unit(unit, &rule, &own, Digest([7; 32]), &out.basis, &parts, &files, &sp)?;
            // Each refusal as (file, offset, reason, cause): the cause is a
            // `cause kiln/...` note's query (WP-194 fix round 5), else `-`.
            let refusals: Vec<(Vec<u8>, u64, &'static str, String)> = plan
                .edits
                .claims
                .iter()
                .filter(|c| c.reason != slip_model::edits::Reason::None)
                .map(|c| {
                    let cause = c
                        .notes
                        .iter()
                        .find_map(|n| {
                            let n = String::from_utf8_lossy(n);
                            n.strip_prefix("cause ")
                                .and_then(|t| t.split(':').next())
                                .map(str::to_owned)
                        })
                        .unwrap_or_else(|| "-".to_owned());
                    let path = plan.edits.files[c.file as usize].path.clone();
                    (path, c.lo, c.reason.name(), cause)
                })
                .collect();
            Ok::<_, String>((refusals, plan.counters))
        })
        .unwrap();
        res
    });
    let round1 = t2.elapsed();
    let mut counters: BTreeMap<String, u64> = BTreeMap::new();
    let mut refusals: std::collections::BTreeSet<(Vec<u8>, u64, &'static str, String)> =
        std::collections::BTreeSet::new();
    let mut failed = 0usize;
    for r in r1 {
        match r {
            Some(Ok((rs, cs))) => {
                refusals.extend(rs);
                for c in cs {
                    *counters.entry(c.name.clone()).or_default() += c.value;
                }
            }
            _ => failed += 1,
        }
    }
    eprintln!(
        "COST|units={}|skipped_with_errors={skipped}|round1_failed={failed}|jobs={jobs}|round0_s={:.2}|fold_s={:.2}|round1_s={:.2}|total_s={:.2}|peak_rss_mib={}|basis_parts_bytes={parts_bytes}",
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
    // Refusals by reason and cause, each site counted once over every unit.
    let mut by_cause: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for (_, _, reason, cause) in &refusals {
        *by_cause.entry((reason, cause.as_str())).or_default() += 1;
    }
    for ((reason, cause), n) in &by_cause {
        eprintln!("REFUSALS|{reason}|{cause}|{n}");
    }
    for (path, lo, reason, cause) in refusals.iter().take(60) {
        eprintln!("REFUSAL_ROW|{}:{lo}|{reason}|{cause}", String::from_utf8_lossy(path));
    }
}

/// WP-194 fix round 2, ruling 7 (class D): how often the copied-header rule
/// refuses on real code. Over the units of `SLIP_COST_ONLY` (default
/// `/llvm/lib/Support/`), every namespace opening written in an owned file:
/// how many headers hold an expansion, and how many headers (with or without an
/// expansion, since fix round 3, ruling 1) a copy of the header's bytes at the
/// opening's `{` and at its closing brace (the farthest copy point) would refuse.
/// Each opening counts once over every unit (refused if any unit refuses).
#[test]
#[ignore = "by hand, in release mode: needs the LLVM corpus (SLIP_CORPUS_DIR)"]
#[allow(clippy::too_many_lines)]
fn class_d_over_refusal_on_corpus() {
    type Row = ((Vec<u8>, u64), (bool, bool, bool));
    let Some(corpus) = std::env::var_os("SLIP_CORPUS_DIR").map(PathBuf::from) else {
        eprintln!("SKIP: SLIP_CORPUS_DIR is not set");
        return;
    };
    let only = std::env::var("SLIP_COST_ONLY").unwrap_or_else(|_| "/llvm/lib/Support/".to_owned());
    let jobs: usize =
        std::env::var("SLIP_COST_JOBS").ok().and_then(|v| v.parse().ok()).unwrap_or(6).clamp(1, 8);
    let obs = observers(&corpus, &only);
    assert!(!obs.is_empty(), "no unit matches {only}");
    let src = corpus.join("llvm").join("src").to_string_lossy().into_owned().into_bytes();
    let opts = || {
        let mut o = ParseOptions::default();
        o.pp_record = true;
        o.written = true;
        o
    };
    let per_unit: Vec<Option<Vec<Row>>> = par_map(&obs, jobs, &|o: &Observer| {
        let (_, res) = slip_kiln::parse_observer_with(o, Phase::Map, 0, opts(), |unit| {
            let ast = unit.ast();
            let sm = unit.sm();
            let mut maps: BTreeMap<FileId, FileCondMap> = BTreeMap::new();
            let mut rows = Vec::new();
            let mut skip = [0usize; 5];
            for d in ast.decls.ids() {
                if ast.decls.get(d).kind() != slip_kiln::kiln::ast::decl::DeclKind::Namespace {
                    continue;
                }
                let Some(ext) = ast.decl_extents.get(d) else {
                    skip[0] += 1;
                    continue;
                };
                if ext.full.lo.is_macro() {
                    skip[1] += 1;
                    continue;
                }
                let (Some((f, lo, hi)), Some((bf, blo, bhi))) =
                    (sm.editable_file_range(ext.full), sm.editable_file_range(ext.body))
                else {
                    skip[2] += 1;
                    continue;
                };
                let Some(path) = unit.real_path(f) else {
                    skip[3] += 1;
                    continue;
                };
                if f != bf || !path.starts_with(&src) || bhi <= blo + 1 {
                    skip[4] += 1;
                    continue;
                }
                let op = ChainOpening {
                    decl: d,
                    root_name_decl: Some(d),
                    file: f,
                    open_offset: u64::from(lo),
                    body_lo: u64::from(blo) + 1,
                    body_hi: u64::from(bhi) - 1,
                    close_offset: u64::from(hi),
                    writer: OpeningWriter::File,
                };
                let map = maps.entry(f).or_insert_with(|| FileCondMap::build(unit, f));
                let has = map.header_expansions(unit, &op).is_some_and(|(_, e)| !e.is_empty());
                // Fix round 3 (ruling 1): any copied header is checked, with or
                // without an expansion in it (a header identifier may become a
                // macro); copied bytes, no new name written.
                let at_lo = map.header_macros_change(unit, &op, op.body_lo, true, &[]);
                let at_hi = map.header_macros_change(unit, &op, op.body_hi, true, &[]);
                rows.push(((path.to_vec(), op.open_offset), (has, at_lo, at_hi)));
            }
            if rows.is_empty() {
                eprintln!("CLASS_D_SKIP|{skip:?}");
            }
            rows
        })
        .unwrap();
        res
    });
    let mut all: BTreeMap<(Vec<u8>, u64), (bool, bool, bool)> = BTreeMap::new();
    let mut failed = 0usize;
    for r in per_unit {
        let Some(rows) = r else {
            failed += 1;
            continue;
        };
        for (k, (a, b, c)) in rows {
            let e = all.entry(k).or_default();
            *e = (e.0 || a, e.1 || b, e.2 || c);
        }
    }
    let with_exp = all.values().filter(|v| v.0).count();
    let refused_lo = all.values().filter(|v| v.1).count();
    let refused_hi = all.values().filter(|v| v.2).count();
    eprintln!(
        "CLASS_D|units={}|failed={failed}|openings={}|headers_with_expansion={with_exp}|refused_at_body_lo={refused_lo}|refused_at_close={refused_hi}",
        obs.len(),
        all.len()
    );
    for ((path, off), v) in all.iter().filter(|(_, v)| v.1 || v.2).take(40) {
        eprintln!(
            "CLASS_D_ROW|{}:{off}|expansion={}|refused_lo={}|refused_close={}",
            String::from_utf8_lossy(path),
            v.0,
            v.1,
            v.2
        );
    }
}
