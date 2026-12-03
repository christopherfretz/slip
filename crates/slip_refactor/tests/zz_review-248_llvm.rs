//! Review-248 copy (zz, not for merge): verbatim implementer harness + a diagnosis test.
//! Scratch (not for merge): WP-248 (195-K K1) census over LLVM lib/Support, llvm => acme.
//! Round 0: extract (RQ_THREADS threads) and fold. Round 1: every TU parsed again and
//! surveyed (`requalify::survey_unit`): rows by class, P0 outcomes by class, H
//! violations, token-less selections, the shared-header contest tally, errors, and
//! the process's wall, user and peak RSS per phase. Writes `$RQ_OUT`.
//! Env: RQ_OUT (output file, required), RQ_THREADS (default 6), RQ_LIMIT (first N TUs
//! of the sorted list, default all).
#![allow(clippy::all)]
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::sites::Sites;
use slip_model::hash::content_digest;
use slip_model::migrate::MigrateRule;
use slip_model::transform::Ownership;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};
use slip_reduce::Shards;
use slip_reduce::fold::{FileSource, FoldOptions, fold};
use slip_refactor::relocate::requalify::{ContestTally, SiteProposal, survey_unit};
use slip_refactor::relocate::{extract_facts, publish_facts};

fn proc_stats() -> (f64, f64, u64) {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
    let rest = &stat[stat.rfind(')').unwrap() + 2..];
    let f: Vec<&str> = rest.split(' ').collect();
    let (u, s) = (f[11].parse::<f64>().unwrap() / 100.0, f[12].parse::<f64>().unwrap() / 100.0);
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let hwm = status
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .map(|v| v.trim().trim_end_matches(" kB").parse::<u64>().unwrap())
        .unwrap_or(0);
    (u, s, hwm)
}

struct Mem {
    items: Vec<(Digest, Vec<u8>, String)>,
}

impl Shards for Mem {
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

struct Disk;
impl FileSource for Disk {
    fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(std::fs::read(String::from_utf8_lossy(path).as_ref()).ok())
    }
}

fn observer(dir: &str, file: &str, argv: &[Vec<u8>]) -> Observer {
    let main_bytes = std::fs::read(file).unwrap();
    let command = Command { directory: dir.as_bytes().to_vec(), argv: argv.to_vec(), env: Vec::new() };
    Observer {
        id: command.observer_id(),
        command,
        language: Language::Cxx,
        main: FileRef {
            path: file.as_bytes().to_vec(),
            size: main_bytes.len() as u64,
            content: content_digest(&main_bytes),
        },
        cost_hint: main_bytes.len() as u64,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    }
}

fn spawn_pool<F: Fn(String, String, Vec<Vec<u8>>) + Send + Sync + 'static>(
    jobs: &[(String, String, Vec<Vec<u8>>)],
    threads: usize,
    f: F,
) {
    let queue = Arc::new(Mutex::new(jobs.to_vec()));
    let f = Arc::new(f);
    let mut hs = Vec::new();
    for _ in 0..threads {
        let (queue, f) = (queue.clone(), f.clone());
        hs.push(
            std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn(move || loop {
                    let Some((dir, file, argv)) = queue.lock().unwrap().pop() else { break };
                    f(dir, file, argv);
                })
                .unwrap(),
        );
    }
    for h in hs {
        h.join().unwrap();
    }
}

#[test]
fn zz_rq_llvm_support() {
    let out_path = std::env::var("RQ_OUT").expect("RQ_OUT");
    let threads: usize = std::env::var("RQ_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(6);
    let limit: usize = std::env::var("RQ_LIMIT").ok().and_then(|v| v.parse().ok()).unwrap_or(usize::MAX);
    let list = std::fs::read_to_string("/Volumes/AgentWork/slip-helper/.build/impl-193-k1/k1_tus.txt").unwrap();
    let mut jobs: Vec<(String, String, Vec<Vec<u8>>)> = list
        .lines()
        .filter(|l| !l.is_empty() && l.contains("/lib/Support/"))
        .map(|l| {
            let mut it = l.split('\t');
            let dir = it.next().unwrap().to_owned();
            let file = it.next().unwrap().to_owned();
            let argv = it.next().unwrap().split('\x1f').map(|s| s.as_bytes().to_vec()).collect();
            (dir, file, argv)
        })
        .collect();
    jobs.sort();
    jobs.truncate(limit);
    let own = Ownership {
        owned: vec![b"/build/slip-helper/corpus/llvm/src/llvm".to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };
    let rule = MigrateRule::parse("llvm", "acme").unwrap();

    // Round 0: extract and fold.
    let t0 = Instant::now();
    let store = Arc::new(Mutex::new(BTreeMap::<Digest, Vec<u8>>::new()));
    let shards = Arc::new(Mutex::new(Vec::<(Digest, Vec<u8>, String)>::new()));
    let errors = Arc::new(Mutex::new(Vec::<String>::new()));
    {
        let (store, shards, errors, own, rule) =
            (store.clone(), shards.clone(), errors.clone(), own.clone(), rule.clone());
        spawn_pool(&jobs, threads, move |dir, file, argv| {
            let obs = observer(&dir, &file, &argv);
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let res = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |unit| {
                let sp = |f: FileId| -> Vec<u8> { unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec) };
                extract_facts(unit, &rule, &own, &sp)
            });
            match res {
                Ok((mut shard, Some(Ok(facts)))) => {
                    let mut st = store.lock().unwrap();
                    shard.facts = Some(publish_facts(&facts, &mut *st).unwrap());
                    drop(st);
                    shards.lock().unwrap().push((obs.id, shard.to_bytes(), file));
                }
                Ok((_, Some(Err(e)))) => errors.lock().unwrap().push(format!("r0 {file}\textract_error={e}")),
                Ok((_, None)) => errors.lock().unwrap().push(format!("r0 {file}\tno unit")),
                Err(e) => errors.lock().unwrap().push(format!("r0 {file}\tERROR {e}")),
            }
        });
    }
    let t_extract = t0.elapsed().as_secs_f64();
    let (u1, s1, hwm1) = proc_stats();
    let store = store.lock().unwrap().clone();
    let mut items = shards.lock().unwrap().clone();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    let t1 = Instant::now();
    let mem = Mem { items };
    let mut fo = FoldOptions::new(rule.clone(), own.clone());
    let mut unknown_pins: Vec<String> = Vec::new();
    let folded = loop {
        let r = fold(&mem, &store, &Disk, &mut fo);
        match &r {
            Err(slip_reduce::fold::FoldError::MoverUnknown { key, name })
            | Err(slip_reduce::fold::FoldError::UnitUnknown { key, name })
                if unknown_pins.len() < 4 =>
            {
                unknown_pins.push(name.clone().unwrap_or_default());
                fo.pins.push(*key);
            }
            _ => break r,
        }
    };
    let t_fold = t1.elapsed().as_secs_f64();
    let (u2, s2, hwm2) = proc_stats();
    let folded = match folded {
        Ok(f) => f,
        Err(e) => {
            std::fs::write(&out_path, format!("fold error: {e}\n")).unwrap();
            panic!("fold error: {e}");
        }
    };
    drop(mem);
    drop(store);
    let basis = Arc::new((folded.basis.clone(), folded.parts_bytes.clone()));
    drop(folded);

    // Round 1: the census.
    let t2 = Instant::now();
    let counters = Arc::new(Mutex::new(BTreeMap::<String, u64>::new()));
    let sites = Arc::new(Mutex::new(Vec::<(String, Vec<SiteProposal>)>::new()));
    let h_units = Arc::new(Mutex::new(BTreeMap::<String, u64>::new()));
    {
        let (counters, sites, h_units, errors, own, rule, basis) = (
            counters.clone(),
            sites.clone(),
            h_units.clone(),
            errors.clone(),
            own.clone(),
            rule.clone(),
            basis.clone(),
        );
        spawn_pool(&jobs, threads, move |dir, file, argv| {
            let obs = observer(&dir, &file, &argv);
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let res = slip_kiln::parse_observer_with(&obs, Phase::Map, 1, opts, |unit| {
                let sp = |f: FileId| -> Vec<u8> { unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec) };
                let st = Sites::new(unit, &own);
                let fref = |f: FileId| st.file_ref(f);
                survey_unit(unit, &rule, &own, &basis.0, &basis.1, &fref, &sp)
            });
            match res {
                Ok((_, Some(Ok(s)))) => {
                    let mut c = counters.lock().unwrap();
                    for k in &s.counters {
                        *c.entry(k.name.clone()).or_default() += k.value;
                    }
                    *c.entry("units".to_owned()).or_default() += 1;
                    drop(c);
                    let mut h = h_units.lock().unwrap();
                    for v in &s.h_violations {
                        *h.entry(v.unit.clone()).or_default() += 1;
                    }
                    drop(h);
                    sites.lock().unwrap().push((file, s.sites));
                }
                Ok((_, Some(Err(e)))) => errors.lock().unwrap().push(format!("r1 {file}\tsurvey_error={e}")),
                Ok((_, None)) => errors.lock().unwrap().push(format!("r1 {file}\tno unit")),
                Err(e) => errors.lock().unwrap().push(format!("r1 {file}\tERROR {e}")),
            }
        });
    }
    let t_census = t2.elapsed().as_secs_f64();
    let (u3, s3, hwm3) = proc_stats();
    let mut per_tu = sites.lock().unwrap().clone();
    per_tu.sort_by(|a, b| a.0.cmp(&b.0));
    let mut tally = ContestTally::default();
    for (_, s) in &per_tu {
        tally.add(s);
    }
    // Contested sites, by the proposals observers made (diagnosis only).
    let mut by_site: BTreeMap<(Vec<u8>, u32, u32), BTreeMap<String, u64>> = BTreeMap::new();
    for (_, s) in &per_tu {
        for x in s {
            *by_site.entry((x.path.clone(), x.lo, x.hi)).or_default().entry(x.proposal.clone()).or_default() += 1;
        }
    }
    let mut kinds: BTreeMap<String, u64> = BTreeMap::new();
    let mut sample = Vec::new();
    for ((path, lo, hi), props) in &by_site {
        if props.len() < 2 {
            continue;
        }
        let key: Vec<String> = props.keys().map(|k| k.split(' ').next().unwrap().to_owned()).collect();
        *kinds.entry(key.join("|")).or_default() += 1;
        let text = std::fs::read(String::from_utf8_lossy(path).as_ref()).unwrap_or_default();
        let line = text[..(*lo as usize).min(text.len())].iter().filter(|&&b| b == b'\n').count() + 1;
        let name = String::from_utf8_lossy(&text[(*lo as usize).min(text.len())..(*hi as usize).min(text.len())]).into_owned();
        let root_ns = name == "llvm" || name == "::llvm";
        *kinds.entry(if root_ns { "names the root".to_owned() } else { "other name".to_owned() }).or_default() += 1;
        if !root_ns && sample.len() < 40 {
            sample.push(format!("contested {}:{line} `{name}` {props:?}", String::from_utf8_lossy(path)));
        }
    }
    let mut c = counters.lock().unwrap().clone();
    for k in tally.counters() {
        c.insert(k.name, k.value);
    }

    let mut o = Vec::new();
    o.push(format!("tus={} errors={}", jobs.len(), errors.lock().unwrap().len()));
    o.push(format!("unknown_units_pinned={} {:?}", unknown_pins.len(), unknown_pins));
    for (k, v) in &c {
        o.push(format!("{k}={v}"));
    }
    for (k, v) in &kinds {
        o.push(format!("contested kinds {k} = {v}"));
    }
    o.extend(sample);
    let h = h_units.lock().unwrap();
    o.push(format!("h_violation distinct units={}", h.len()));
    for (u, n) in h.iter().take(40) {
        o.push(format!("h_violation {u} x{n}"));
    }
    let mut errs = errors.lock().unwrap().clone();
    errs.sort();
    for e in &errs {
        o.push(e.chars().take(400).collect());
    }
    // Timing lines last, so two runs' census lines compare with `head -n -4`.
    o.push(format!("extract: wall={t_extract:.1}s user={u1:.1}s sys={s1:.1}s peak_rss={} MiB", hwm1 / 1024));
    o.push(format!("fold: wall={t_fold:.1}s cumulative user={u2:.1}s sys={s2:.1}s peak_rss={} MiB", hwm2 / 1024));
    o.push(format!("census: wall={t_census:.1}s cumulative user={u3:.1}s sys={s3:.1}s peak_rss={} MiB", hwm3 / 1024));
    o.push(format!("threads={threads}"));
    std::fs::write(&out_path, o.join("\n") + "\n").unwrap();
}


/// Review diagnosis: for every H violation (first per unit name), the stay reasons and
/// the stance at its root opening; for the contested non-root sites, every observer's
/// found declaration, its π and the stance at that declaration's root opening.
#[test]
fn zz_r248_diag() {
    use slip_digest::query::Keys;
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::ast::ids::DeclId;
    use slip_kiln::sites::Located;
    use slip_model::migrate::BasisLookup;
    use slip_refactor::relocate::blocks::{MigrateClaimBuilder, plan_blocks};
    use slip_refactor::relocate::requalify::World;
    let out_path = std::env::var("RQ_OUT").expect("RQ_OUT");
    let threads: usize = std::env::var("RQ_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(4);
    let list = std::fs::read_to_string("/Volumes/AgentWork/slip-helper/.build/impl-193-k1/k1_tus.txt").unwrap();
    let mut jobs: Vec<(String, String, Vec<Vec<u8>>)> = list
        .lines()
        .filter(|l| !l.is_empty() && l.contains("/lib/Support/"))
        .map(|l| {
            let mut it = l.split('\t');
            let dir = it.next().unwrap().to_owned();
            let file = it.next().unwrap().to_owned();
            let argv = it.next().unwrap().split('\x1f').map(|s| s.as_bytes().to_vec()).collect();
            (dir, file, argv)
        })
        .collect();
    jobs.sort();
    let own = Ownership {
        owned: vec![b"/build/slip-helper/corpus/llvm/src/llvm".to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };
    let rule = MigrateRule::parse("llvm", "acme").unwrap();
    let store = Arc::new(Mutex::new(BTreeMap::<Digest, Vec<u8>>::new()));
    let shards = Arc::new(Mutex::new(Vec::<(Digest, Vec<u8>, String)>::new()));
    {
        let (store, shards, own, rule) = (store.clone(), shards.clone(), own.clone(), rule.clone());
        spawn_pool(&jobs, threads, move |dir, file, argv| {
            let obs = observer(&dir, &file, &argv);
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let res = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |unit| {
                let sp = |f: FileId| -> Vec<u8> { unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec) };
                extract_facts(unit, &rule, &own, &sp)
            });
            if let Ok((mut shard, Some(Ok(facts)))) = res {
                let mut st = store.lock().unwrap();
                shard.facts = Some(publish_facts(&facts, &mut *st).unwrap());
                drop(st);
                shards.lock().unwrap().push((obs.id, shard.to_bytes(), file));
            }
        });
    }
    let store = store.lock().unwrap().clone();
    let mut items = shards.lock().unwrap().clone();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    let mem = Mem { items };
    let mut fo = FoldOptions::new(rule.clone(), own.clone());
    let folded = fold(&mem, &store, &Disk, &mut fo).unwrap();
    let basis = Arc::new((folded.basis.clone(), folded.parts_bytes.clone()));
    let targets: Vec<(&str, u32)> = vec![
        ("ADT/StringExtras.h", 196),
        ("Support/FormatCommon.h", 39),
        ("Support/FormatVariadic.h", 116),
        ("Support/YAMLTraits.h", 1006),
    ];
    let lines_out = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen_h = Arc::new(Mutex::new(std::collections::BTreeSet::<String>::new()));
    {
        let (lines_out, seen_h, own, rule, basis) =
            (lines_out.clone(), seen_h.clone(), own.clone(), rule.clone(), basis.clone());
        spawn_pool(&jobs, threads, move |dir, file, argv| {
            let obs = observer(&dir, &file, &argv);
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let targets = targets.clone();
            let _ = slip_kiln::parse_observer_with(&obs, Phase::Map, 1, opts, |unit| {
                let sp = |f: FileId| -> Vec<u8> { unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec) };
                let st = Sites::new(unit, &own);
                let fref = |f: FileId| st.file_ref(f);
                let survey = survey_unit(unit, &rule, &own, &basis.0, &basis.1, &fref, &sp).unwrap();
                let input = slip_digest::Input { ast: unit.ast(), sm: unit.sm(), subject_path: &sp, inclusions: unit.inclusions() };
                let mut keys = Keys::new(&input);
                let mut lookup = BasisLookup::new(&basis.0, &basis.1);
                let mut builder = MigrateClaimBuilder::new();
                builder.waive_unplanned();
                plan_blocks(unit, &rule, &own, &mut keys, &mut lookup, &fref, &sp, &mut builder).unwrap();
                let mut world = World::build(unit, &rule, &own, &builder).unwrap();
                let ast = unit.ast();
                let sm = unit.sm();
                let loc_of = |d: DeclId| -> String {
                    match ast.decl_extents.get(d) {
                        Some(e) => {
                            let l = if e.name.lo.is_macro() { sm.expansion_loc(e.name.lo) } else { e.name.lo };
                            match sm.line_col(l) {
                                Some(lc) => format!("{}:{}", sm.file_name(lc.file).rsplit("/include/llvm/").next().unwrap(), lc.line),
                                None => "?".into(),
                            }
                        }
                        None => "<noext>".into(),
                    }
                };
                // The root opening holding `d` lexically, and the stances at its name.
                let root_of = |d: DeclId| -> Option<DeclId> {
                    let mut cur = Some(d);
                    let mut last_ns = None;
                    for _ in 0..1024 {
                        let c = cur?;
                        let n = ast.decls.get(c);
                        if n.kind() == DeclKind::Namespace { last_ns = Some(c); }
                        if n.kind() == DeclKind::TranslationUnit { return last_ns; }
                        cur = ast.decls.lexical_ctx(c);
                    }
                    None
                };
                let stance = |d: DeclId| -> String {
                    let Some(r) = root_of(d) else { return "noroot".into() };
                    let Some(e) = ast.decl_extents.get(r) else { return "noext".into() };
                    match st.name_token(e.name, b"llvm") {
                        Located::At { file, lo, hi, .. } => format!("root@{} {:?}", loc_of(r), builder.stances_at(file, lo, hi)),
                        Located::Refused { reason, .. } => format!("root@{} refused {reason:?}", loc_of(r)),
                    }
                };
                let mut out = Vec::new();
                for v in &survey.h_violations {
                    if !seen_h.lock().unwrap().insert(v.unit.clone()) { continue; }
                    let ent = keys.entity(v.decl);
                    let why = match keys.unit_id(ent) {
                        Ok(k) => format!("{:?}", lookup.stay_reasons(&k)),
                        Err(e) => format!("no unit id {e:?}"),
                    };
                    out.push(format!("H {} at {} π={:?} σ={:?} stay={why} {}", v.unit, loc_of(v.decl), v.pi, v.sigma, stance(v.decl)));
                }
                let wr = &ast.written_refs;
                for row in &survey.rows {
                    let Some((f, lo)) = row.at else { continue };
                    let name = sm.file_name(f);
                    let Some(lc) = sm.line_col(sm.loc(f, lo)) else { continue };
                    if !targets.iter().any(|(t, l)| name.ends_with(t) && lc.line == *l) { continue; }
                    let r = wr.get(row.id);
                    let fd = r.found.or(r.entity);
                    let fdesc = fd.map_or("-".into(), |d| format!("{}@{} π={:?} {}", slip_digest::display_name(ast, d), loc_of(d), world.side(d), stance(d)));
                    let holder = r.enclosing.map_or("-".into(), |h| format!("{:?} {}", world.side(h), stance(h)));
                    out.push(format!("ROW tu={} {}:{} class={:?} p0={} found={} holder={}", file.rsplit('/').next().unwrap(), name.rsplit("/include/llvm/").next().unwrap(), lc.line, row.class, row.proposal.name(), fdesc, holder));
                }
                lines_out.lock().unwrap().extend(out);
            });
        });
    }
    let mut l = lines_out.lock().unwrap().clone();
    l.sort();
    std::fs::write(&out_path, l.join("\n") + "\n").unwrap();
}
