//! WP-1008: the readers of what stays read their definition sets again in the
//! workers, as the map and the judgment do (`spec/landed/migrate/WP-1008.md`).
//!
//! The pool runs over a store of its own in the scratch directory of the run's
//! store, so the run's store gets no shard, no run record and no log of it.
//! Beside that store lie one request, the sites of each reader and what each
//! reader answered.
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use slip_exec::pool::{self, JobExtra, PoolError};
use slip_exec::process::ProcSampler;
use slip_exec::store::{Access, Store};
use slip_model::migrate::MigrateRule;
use slip_model::wire::{self, Decoder, Encoder};
use slip_model::{Digest, FileRef, Observer, Phase, RunRecord, Shard, Status};
use slip_refactor::relocate::requalify::recheck::{
    self, DefinitionSite, Failure as RecheckFailure,
};

use super::judge::Basis;
use super::judge_sites::{Asked, DefinitionKeys, checked_keys};
use super::placement::publish_file;
use crate::commands::{self, Failure, Result};

const REQUEST: &str = "request";
const SITES: &str = "sites";
const ANSWERS: &str = "answers";
const STORE: &str = "store";

/// The files among a reader's inputs that have a site, and the keys of its sites.
pub(super) type Read = (Vec<FileRef>, DefinitionKeys);

/// What every reader is asked with.
struct Request {
    /// The run's store, which has the readers' map shards.
    store: PathBuf,
    plan: Digest,
    live: BTreeSet<Digest>,
    /// The files of the banked image that a later pass reads.
    overlay: Vec<(Vec<u8>, Arc<[u8]>)>,
}

impl Request {
    fn encode(&self) -> Vec<u8> {
        let mut e = Encoder::new();
        e.bytes(self.store.as_os_str().as_encoded_bytes()).digest(&self.plan);
        e.count(self.live.len());
        for key in &self.live {
            e.digest(key);
        }
        e.count(self.overlay.len());
        for (path, bytes) in &self.overlay {
            e.bytes(path).bytes(bytes);
        }
        e.into_bytes()
    }

    fn decode(bytes: &[u8]) -> std::result::Result<Self, wire::Error> {
        let mut d = Decoder::new(bytes);
        let store = PathBuf::from(crate::args::os_from_bytes(d.bytes()?));
        let plan = d.digest()?;
        let live = (0..d.count()?).map(|_| d.digest()).collect::<std::result::Result<_, _>>()?;
        let mut overlay = Vec::new();
        for _ in 0..d.count()? {
            overlay.push((d.bytes()?.to_vec(), Arc::from(d.bytes()?)));
        }
        d.finish()?;
        Ok(Self { store, plan, live, overlay })
    }
}

/// The sites, each path once.
fn encode_sites(sites: &BTreeSet<DefinitionSite>) -> Vec<u8> {
    let sites: Vec<_> = sites.iter().collect();
    let files: Vec<_> = sites.chunk_by(|a, b| a.0 == b.0).collect();
    let mut e = Encoder::new();
    e.count(files.len());
    for file in files {
        e.bytes(&file[0].0).count(file.len());
        for (_, lo, hi) in file {
            e.uv(u64::from(*lo)).uv(u64::from(*hi));
        }
    }
    e.into_bytes()
}

fn decode_sites(bytes: &[u8]) -> std::result::Result<BTreeSet<DefinitionSite>, String> {
    let said = |e: wire::Error| e.to_string();
    let mut d = Decoder::new(bytes);
    let mut sites = BTreeSet::new();
    for _ in 0..d.count().map_err(said)? {
        let path = d.bytes().map_err(said)?.to_vec();
        for _ in 0..d.count().map_err(said)? {
            let mut at = || u32::try_from(d.uv().map_err(said)?).map_err(|e| e.to_string());
            sites.insert((path.clone(), at()?, at()?));
        }
    }
    d.finish().map_err(said)?;
    Ok(sites)
}

/// An answer has one key or none for each site, in their order. `Err` is what
/// ends the run.
fn encode_answer(
    answer: &std::result::Result<Read, String>,
    sites: &BTreeSet<DefinitionSite>,
) -> Vec<u8> {
    let mut e = Encoder::new();
    let (files, keys) = match answer {
        Ok(read) => read,
        Err(why) => {
            e.u8(0).str(why);
            return e.into_bytes();
        }
    };
    e.u8(match keys {
        Ok(_) => 1,
        Err(RecheckFailure::Unavailable) => 2,
        Err(RecheckFailure::Unit(_)) => 3,
    });
    e.count(files.len());
    for file in files {
        e.bytes(&file.path).uv(file.size).digest(&file.content);
    }
    match keys {
        Ok(keys) => {
            for site in sites {
                let key = keys.get(site);
                e.bool(key.is_some());
                if let Some(key) = key {
                    e.digest(key);
                }
            }
        }
        Err(RecheckFailure::Unavailable) => {}
        Err(RecheckFailure::Unit(key)) => {
            e.digest(key);
        }
    }
    e.into_bytes()
}

fn decode_answer(
    bytes: &[u8],
    sites: &BTreeSet<DefinitionSite>,
) -> std::result::Result<std::result::Result<Read, String>, wire::Error> {
    let mut d = Decoder::new(bytes);
    let at = d.offset();
    let tag = d.u8()?;
    if tag == 0 {
        let why = d.str()?.to_owned();
        d.finish()?;
        return Ok(Err(why));
    }
    let mut files = Vec::new();
    for _ in 0..d.count()? {
        files.push(FileRef { path: d.bytes()?.to_vec(), size: d.uv()?, content: d.digest()? });
    }
    let keys = match tag {
        1 => {
            let mut keys = BTreeMap::new();
            for site in sites {
                if d.bool()? {
                    keys.insert(site.clone(), d.digest()?);
                }
            }
            Ok(keys)
        }
        2 => Err(RecheckFailure::Unavailable),
        3 => Err(RecheckFailure::Unit(d.digest()?)),
        _ => return Err(wire::Error::new(wire::ErrorKind::Malformed, at, "unknown answer tag")),
    };
    d.finish()?;
    Ok(Ok((files, keys)))
}

/// The line of a failure, as the command would print it.
fn line(failure: Failure) -> String {
    match failure {
        Failure::Usage(line) | Failure::Input(line) => line,
        Failure::Interrupted => "interrupted".to_owned(),
    }
}

// ---------------------------------------------------------------------------
// The worker

/// A worker's part (`--migrate-reread <dir>`): one reader for each job.
#[derive(Debug)]
pub(crate) struct Rereader {
    dir: PathBuf,
    rule: MigrateRule,
    /// Read at the first job.
    request: Option<(Request, Store)>,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Request").field("plan", &self.plan).finish_non_exhaustive()
    }
}

impl Rereader {
    pub(crate) fn new(dir: PathBuf, rule: MigrateRule) -> Self {
        Self { dir, rule, request: None }
    }

    /// Reads `observer` once and publishes its answer. What the front end or the
    /// store refuses is an answer too, and the job fails with it.
    pub(crate) fn job(
        &mut self,
        observer: &Observer,
        round: u64,
    ) -> std::result::Result<Shard, String> {
        let name = observer.id.to_string();
        let answers = self.dir.join(ANSWERS);
        // The pool tries a failed job again. This one has its answer.
        if answers.join(&name).exists() {
            return Err("the reader was read before".to_owned());
        }
        let read =
            |path: PathBuf| std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()));
        if self.request.is_none() {
            let request = Request::decode(&read(self.dir.join(REQUEST))?)
                .map_err(|e| format!("the request to read again: {e}"))?;
            let store = Store::open_existing(&request.store)
                .map_err(|e| line(commands::store_failure(&request.store, &e)))?;
            self.request = Some((request, store));
        }
        let (request, store) = self.request.as_ref().expect("read above");
        let sites = decode_sites(&read(self.dir.join(SITES).join(&name))?)
            .map_err(|e| format!("the sites to read again: {e}"))?;
        let (shard, answer) = match read_again(request, store, &self.rule, observer, round, &sites)
        {
            Ok((shard, answer)) => (Ok(shard), Ok(answer)),
            Err(why) => (Err(why.clone()), Err(why)),
        };
        publish_file(&answers, &name, encode_answer(&answer, &sites))?;
        shard
    }
}

/// One parse, and the keys of `sites` in the movement of the request. They count
/// only on the inputs that the map read.
fn read_again(
    request: &Request,
    store: &Store,
    rule: &MigrateRule,
    observer: &Observer,
    round: u64,
    sites: &BTreeSet<DefinitionSite>,
) -> std::result::Result<(Shard, Read), String> {
    let mut parse = slip_kiln::ParseOptions::default();
    parse.written = true;
    parse.pp_record = true;
    parse.odr_uses = true;
    let entries: Vec<_> =
        request.overlay.iter().map(|(path, bytes)| (path.as_slice(), Arc::clone(bytes))).collect();
    parse.overlay = &entries;
    let (mut shard, answer) =
        slip_kiln::parse_observer_with(observer, Phase::Map, round, parse, |unit| {
            recheck::recheck_definitions(unit, rule, &request.live, sites)
        })?;
    let original = store
        .read_shard(&request.plan, Phase::Map, round, &observer.id)
        .map_err(|e| line(commands::store_failure(store.root(), &e)))?
        .map(|bytes| Shard::from_bytes(&bytes))
        .transpose()
        .map_err(|e| e.to_string())?;
    let keys = checked_keys(
        shard.outcome.status,
        shard.inputs.as_deref(),
        original.as_ref().and_then(|s| s.inputs.as_deref()),
        answer,
    );
    // The answer has what the run needs of them.
    let mut files = shard.inputs.take().unwrap_or_default();
    let named: BTreeSet<_> = sites.iter().map(|(path, _, _)| path).collect();
    files.retain(|file| named.contains(&file.path));
    Ok((shard, (files, keys)))
}

// ---------------------------------------------------------------------------
// The run

/// What the readers answered, on disk until this is dropped.
pub(super) struct Answers {
    dir: PathBuf,
}

impl Drop for Answers {
    fn drop(&mut self) {
        // What is left goes with the scratch directory of the run's store.
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Answers {
    /// What `observer` answered. A reader whose worker was lost has no keys, as
    /// one whose parse failed.
    pub(super) fn of(&self, observer: &Observer, sites: &BTreeSet<DefinitionSite>) -> Result<Read> {
        let path = self.dir.join(ANSWERS).join(observer.id.to_string());
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok((Vec::new(), Err(RecheckFailure::Unavailable)));
            }
            Err(e) => return Err(io_failure(&path, &e)),
        };
        decode_answer(&bytes, sites)
            .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?
            .map_err(Failure::Input)
    }
}

fn io_failure(path: &Path, e: &std::io::Error) -> Failure {
    Failure::Input(format!("{}: {e}", path.display()))
}

/// Reads every reader of `asked` once, as many at once as the run's `-j`, its job
/// slots and its memory budget allow.
pub(super) fn run(
    basis: &Basis<'_>,
    rule: &MigrateRule,
    live: &BTreeSet<Digest>,
    asked: &[Asked<'_>],
    err: &mut dyn Write,
) -> Result<Answers> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let failed = |store: &Store, e| commands::store_failure(store.root(), &e);
    let scratch = basis.store.scratch_dir().map_err(|e| failed(basis.store, e))?;
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let answers = Answers { dir: scratch.join(format!("reread.{n}")) };
    let dir = &answers.dir;
    for name in [SITES, ANSWERS] {
        let path = dir.join(name);
        std::fs::create_dir_all(&path).map_err(|e| io_failure(&path, &e))?;
    }
    let overlay = basis.pass.and_then(|p| p.bank).map(super::passes::Bank::entries);
    let request = Request {
        store: basis.store.root().to_path_buf(),
        plan: basis.plan_id,
        live: live.clone(),
        overlay: overlay
            .unwrap_or_default()
            .into_iter()
            .map(|(path, bytes)| (path.to_vec(), bytes))
            .collect(),
    };
    publish_file(dir, REQUEST, request.encode()).map_err(Failure::Input)?;
    drop(request);
    let mut readers = Vec::with_capacity(asked.len());
    for (observer, sites) in asked {
        let path = dir.join(SITES).join(observer.id.to_string());
        std::fs::write(&path, encode_sites(sites)).map_err(|e| io_failure(&path, &e))?;
        readers.push((*observer).clone());
    }

    let store = commands::open_store(&dir.join(STORE), Access::Shared)?;
    // The peaks of the map are what the budget admits these parses by.
    let peaks = basis.store.latest_run(&basis.plan_id, Phase::Map);
    if let Some(bytes) = peaks.map_err(|e| failed(basis.store, e))?
        && let Ok(RunRecord { run, .. }) = RunRecord::from_bytes(&bytes)
    {
        store
            .publish_run(&run.plan, run.phase, run.round, run.started_unix_ns, &bytes)
            .map_err(|e| failed(&store, e))?;
    }
    let args = &basis.args.run;
    let tokens = commands::token_pool(args.jobs);
    let mut options = commands::pool_options(args, tokens.jobs(), err);
    options.image_identity = crate::survey_key::cached_coordinator_image_identity();
    let mut worker = commands::worker_command(args)?;
    for (option, value) in [
        ("--survey-from", MigrateRule::format_path(&rule.from).into()),
        ("--survey-to", MigrateRule::format_path(&rule.to).into()),
        ("--migrate-reread", dir.as_os_str().to_owned()),
    ] {
        worker.args.extend([option.into(), value]);
    }
    let all = readers.len();
    let _ = writeln!(err, "slip: definition sets: re-read 0 of {all} readers");
    let t0 = Instant::now();
    let summary = pool::run_with(
        &store,
        &basis.plan_id,
        &readers,
        Phase::Map,
        basis.round,
        &JobExtra::default(),
        &worker,
        &options,
        &tokens,
        &ProcSampler,
    )
    .map_err(|e| match e {
        PoolError::Cancelled => Failure::Interrupted,
        PoolError::Store(e) => failed(&store, e),
        other => Failure::Input(format!("definition sets: {other}")),
    })?;
    let mut done = 0;
    for (observer, outcome) in readers.iter().zip(&summary.outcomes) {
        if dir.join(ANSWERS).join(observer.id.to_string()).exists() {
            done += 1;
        } else {
            debug_assert_eq!(outcome.status, Status::Failed, "a reader without an answer");
            let _ = write!(err, "slip: definition sets: not re-read: ");
            let _ = err.write_all(&observer.main.path);
            let _ = writeln!(err, ": {}", outcome.message);
        }
    }
    let _ = writeln!(
        err,
        "slip: definition sets: re-read {done} of {all} readers in {:.3} s, at most {} at once",
        t0.elapsed().as_secs_f64(),
        summary.run.run.workers_max,
    );
    Ok(answers)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sites() -> BTreeSet<DefinitionSite> {
        let at = |path: &[u8], lo| (path.to_vec(), lo, lo + 3);
        BTreeSet::from([at(b"/a.h", 7), at(b"/a.h", 90), at(b"/b\xff.h", 0)])
    }

    #[test]
    fn wp1008_a_request_and_its_sites_are_read_as_they_were_written() {
        let request = Request {
            store: PathBuf::from("/s"),
            plan: Digest([1; 32]),
            live: BTreeSet::from([Digest([2; 32]), Digest([3; 32])]),
            overlay: vec![(b"/a.h".to_vec(), Arc::from(&b"int a;"[..]))],
        };
        let bytes = request.encode();
        let read = Request::decode(&bytes).unwrap();
        assert_eq!((read.store, read.plan), (request.store, request.plan));
        assert_eq!((read.live, read.overlay), (request.live, request.overlay));
        assert!(Request::decode(&bytes[..bytes.len() - 1]).is_err());
        assert_eq!(decode_sites(&encode_sites(&sites())), Ok(sites()));
        assert_eq!(decode_sites(&encode_sites(&BTreeSet::new())), Ok(BTreeSet::new()));
        assert!(decode_sites(&[1]).is_err());
    }

    /// Each kind of answer, and a site without a key among those with one.
    #[test]
    fn wp1008_an_answer_is_read_as_it_was_given() {
        let sites = sites();
        let file = FileRef { path: b"/a.h".to_vec(), size: 9, content: Digest([4; 32]) };
        let some = sites.iter().skip(1).map(|s| (s.clone(), Digest([5; 32]))).collect();
        for keys in
            [Ok(some), Err(RecheckFailure::Unavailable), Err(RecheckFailure::Unit(Digest([6; 32])))]
        {
            let answer = Ok((vec![file.clone()], keys));
            let bytes = encode_answer(&answer, &sites);
            assert_eq!(decode_answer(&bytes, &sites).unwrap(), answer);
            assert!(decode_answer(&bytes[..bytes.len() - 1], &sites).is_err());
        }
        let ends = Err("m.cpp: why".to_owned());
        assert_eq!(decode_answer(&encode_answer(&ends, &sites), &sites).unwrap(), ends);
        assert!(decode_answer(&[9, 0], &sites).is_err());
    }

    /// A reader without an answer is one that could not be read. One that ends the
    /// run ends it with its line.
    #[test]
    fn wp1008_a_lost_reader_has_no_keys() {
        let scratch = crate::case_scratch::Scratch::in_test_root_or_temp("wp1008-lost").unwrap();
        let files = [("a.cpp", &b""[..]), ("b.cpp", b"")];
        let tree = slip_kiln::tree::Tree::new(&scratch, "shared", &files).unwrap();
        let [lost, ends] = ["a.cpp", "b.cpp"].map(|f| tree.observer(f, "c++20", &[]));
        let answers = Answers { dir: scratch.join("reread") };
        let dir = answers.dir.join(ANSWERS);
        std::fs::create_dir_all(&dir).unwrap();
        let why = encode_answer(&Err("b.cpp: why".to_owned()), &sites());
        publish_file(&dir, &ends.id.to_string(), why).unwrap();
        let (files, keys) = answers.of(&lost, &sites()).unwrap();
        assert_eq!((files.len(), keys), (0, Err(RecheckFailure::Unavailable)));
        let Err(Failure::Input(why)) = answers.of(&ends, &sites()) else { panic!("it ends") };
        assert_eq!(why, "b.cpp: why");
        let left = answers.dir.clone();
        drop(answers);
        assert!(!left.exists());
    }

    /// The answers of a worker for `t.cpp`: with the map's shard, with one of other
    /// inputs, and without one. A reader that has its answer is not read again.
    #[test]
    fn wp1008_a_worker_reads_a_reader_once_and_against_its_map() {
        let scratch = crate::case_scratch::Scratch::in_test_root_or_temp("wp1008-job").unwrap();
        let text =
            b"template<class T> int pick(T); template<class T> int f(T t) { return pick(t); }";
        let files = [("t.cpp", &text[..]), ("u.cpp", b"int u;")];
        let tree = slip_kiln::tree::Tree::new(&scratch, "shared", &files).unwrap();
        let [reader, other] = ["t.cpp", "u.cpp"].map(|f| tree.observer(f, "c++20", &[]));
        let map = |o: &Observer| slip_kiln::parse_observer(o, Phase::Map, 1).unwrap();
        let same = map(&reader);
        let mut changed = same.clone();
        changed.inputs.as_mut().unwrap()[0].content = Digest([9; 32]);
        assert_ne!(map(&other).inputs, same.inputs);
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        for (n, original, keyed) in
            [(0, Some(same), true), (1, Some(changed), false), (2, None, false)]
        {
            let store = Store::open(&scratch.join(format!("store{n}")), Access::Shared).unwrap();
            let plan = Digest([1; 32]);
            if let Some(shard) = original {
                let bytes = shard.to_bytes();
                store.publish_shard(&plan, Phase::Map, 1, &reader.id, &bytes).unwrap();
            }
            let answers = Answers { dir: scratch.join(format!("reread{n}")) };
            let dir = answers.dir.clone();
            let name = reader.id.to_string();
            for part in [SITES, ANSWERS] {
                std::fs::create_dir_all(dir.join(part)).unwrap();
            }
            let store = store.root().to_path_buf();
            let request = Request { store, plan, live: BTreeSet::new(), overlay: Vec::new() };
            publish_file(&dir, REQUEST, request.encode()).unwrap();
            let sites = BTreeSet::new();
            publish_file(&dir.join(SITES), &name, encode_sites(&sites)).unwrap();
            let mut worker = Rereader::new(dir, rule.clone());
            assert_eq!(worker.job(&reader, 1).unwrap().outcome.status, Status::Ok);
            let (_, keys) = answers.of(&reader, &sites).unwrap();
            let want = if keyed { Ok(BTreeMap::new()) } else { Err(RecheckFailure::Unavailable) };
            assert_eq!(keys, want, "{n}");
            assert_eq!(worker.job(&reader, 1), Err("the reader was read before".to_owned()));
        }
    }
}
