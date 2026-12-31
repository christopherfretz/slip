//! WP-1008: the readers of what stays read their definition sets again in the
//! workers, as the map and the judgment do (`spec/landed/migrate/WP-1008.md`).
//!
//! The pool runs over a store of its own in the scratch directory of the run's
//! store, so the run's store gets no shard, no run record and no log of it.
//! Beside that store lie one request, the sites of each reader and what each
//! reader answered. A reader without an answer there is read by the run itself
//! (`spec/landed/migrate/WP-1015.md`).
//!
//! WP-1048: one parse of a reader answers for several movements, and what it said
//! is [`Held`] for the next image that asks the same.
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use slip_exec::pool::{self, JobExtra, PoolError};
use slip_exec::process::ProcSampler;
use slip_exec::store::{Access, Store};
use slip_model::hash::tagged_digest;
use slip_model::migrate::MigrateRule;
use slip_model::wire::{self, Decoder, Encoder};
use slip_model::{Digest, FileRef, Observer, Phase, Shard, Status};
use slip_refactor::relocate::requalify::recheck::{
    self, DefinitionSite, Failure as RecheckFailure,
};

use super::judge::Basis;
use super::judge_sites::{DefinitionKeys, checked_keys};
use super::placement::publish_file;
use crate::commands::{self, Failure, Result};

mod held;
#[cfg(test)]
pub(super) use fault::loses_held;
pub(super) use held::{Answered, Held, Question, ask};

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
    /// What moves, for each movement that a reader is asked about.
    movements: Vec<BTreeSet<Digest>>,
    /// The files of the banked image that a later pass reads.
    overlay: Vec<(Vec<u8>, Arc<[u8]>)>,
}

impl Request {
    fn encode(&self) -> Vec<u8> {
        let mut e = Encoder::new();
        e.bytes(self.store.as_os_str().as_encoded_bytes()).digest(&self.plan);
        e.count(self.movements.len());
        for live in &self.movements {
            encode_keys(&mut e, live);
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
        let mut movements = Vec::new();
        for _ in 0..d.count()? {
            let live = (0..d.count()?).map(|_| d.digest());
            movements.push(live.collect::<std::result::Result<_, _>>()?);
        }
        let mut overlay = Vec::new();
        for _ in 0..d.count()? {
            overlay.push((d.bytes()?.to_vec(), Arc::from(d.bytes()?)));
        }
        d.finish()?;
        Ok(Self { store, plan, movements, overlay })
    }
}

fn encode_keys(e: &mut Encoder, keys: &BTreeSet<Digest>) {
    e.count(keys.len());
    for key in keys {
        e.digest(key);
    }
}

/// One question to a reader: the number of the movement in the request, and the sites.
type Part = (usize, BTreeSet<DefinitionSite>);

fn encode_parts(parts: &[Part]) -> Vec<u8> {
    let mut e = Encoder::new();
    e.count(parts.len());
    for (movement, sites) in parts {
        e.count(*movement).bytes(&encode_sites(sites));
    }
    e.into_bytes()
}

fn decode_parts(bytes: &[u8]) -> std::result::Result<Vec<Part>, String> {
    let said = |e: wire::Error| e.to_string();
    let mut d = Decoder::new(bytes);
    let mut parts = Vec::new();
    for _ in 0..d.count().map_err(said)? {
        // Not a count of what follows, so it is read as a number.
        let movement = usize::try_from(d.uv().map_err(said)?).map_err(|e| e.to_string())?;
        parts.push((movement, decode_sites(d.bytes().map_err(said)?)?));
    }
    d.finish().map_err(said)?;
    Ok(parts)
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

/// What one parse of a reader answered.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Answer {
    /// Of the files that it read ([`inputs_id`]), if it parsed and they are those that
    /// its map read.
    inputs: Option<Digest>,
    /// For each question in its order, as [`encode_read`] writes it.
    parts: Vec<Vec<u8>>,
}

/// The paths and the bytes of what a reader read.
fn inputs_id(inputs: &[FileRef]) -> Digest {
    let mut e = Encoder::new();
    e.count(inputs.len());
    for file in inputs {
        e.bytes(&file.path).uv(file.size).digest(&file.content);
    }
    tagged_digest("slip.reread.inputs.v1", e.as_bytes())
}

/// The files that an answer is held for: all that a whole parse read, if they are those
/// of the map. A parse that ended early may have met a limit, which the next one need not.
fn answered_for(
    status: Status,
    inputs: Option<&[FileRef]>,
    original: Option<&[FileRef]>,
) -> Option<Digest> {
    inputs.filter(|_| status == Status::Ok && inputs == original).map(inputs_id)
}

/// One key or none for each site, in their order.
fn encode_read((files, keys): &Read, sites: &BTreeSet<DefinitionSite>) -> Vec<u8> {
    let mut e = Encoder::new();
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

fn decode_read(
    bytes: &[u8],
    sites: &BTreeSet<DefinitionSite>,
) -> std::result::Result<Read, wire::Error> {
    let mut d = Decoder::new(bytes);
    let at = d.offset();
    let tag = d.u8()?;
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
    Ok((files, keys))
}

/// `Err` is what ends the run.
fn encode_answer(answer: &std::result::Result<Answer, String>) -> Vec<u8> {
    let mut e = Encoder::new();
    match answer {
        Err(why) => {
            e.u8(0).str(why);
        }
        Ok(Answer { inputs, parts }) => {
            e.u8(1).bool(inputs.is_some());
            if let Some(inputs) = inputs {
                e.digest(inputs);
            }
            for part in parts {
                e.bytes(part);
            }
        }
    }
    e.into_bytes()
}

/// An answer that does not fit the questions is none.
fn decode_answer(
    bytes: &[u8],
    asked: &[Part],
) -> std::result::Result<std::result::Result<Answer, String>, wire::Error> {
    let mut d = Decoder::new(bytes);
    let at = d.offset();
    let answer = match d.u8()? {
        0 => Err(d.str()?.to_owned()),
        1 => {
            let inputs = if d.bool()? { Some(d.digest()?) } else { None };
            let mut parts = Vec::with_capacity(asked.len());
            for (_, sites) in asked {
                let part = d.bytes()?;
                decode_read(part, sites).map(drop)?;
                parts.push(part.to_vec());
            }
            Ok(Answer { inputs, parts })
        }
        _ => return Err(wire::Error::new(wire::ErrorKind::Malformed, at, "unknown answer tag")),
    };
    d.finish()?;
    Ok(answer)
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
        if answers.join(&name).is_file() {
            return Err("the reader was read before".to_owned());
        }
        #[cfg(test)]
        let answers = fault::before(answers, observer);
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
        let parts = decode_parts(&read(self.dir.join(SITES).join(&name))?)
            .map_err(|e| format!("the sites to read again: {e}"))?;
        let (shard, answer) = match read_again(request, store, &self.rule, observer, round, &parts)
        {
            Ok((shard, answer)) => (Ok(shard), Ok(answer)),
            Err(why) => (Err(why.clone()), Err(why)),
        };
        publish_file(&answers, &name, encode_answer(&answer))?;
        shard
    }
}

/// One parse, and for each part the keys of its sites in its movement. They count
/// only on the inputs that the map read.
fn read_again(
    request: &Request,
    store: &Store,
    rule: &MigrateRule,
    observer: &Observer,
    round: u64,
    parts: &[Part],
) -> std::result::Result<(Shard, Answer), String> {
    let movements = parts.iter().map(|(n, _)| request.movements.get(*n));
    let movements: Vec<_> =
        movements.collect::<Option<_>>().ok_or("the request has no such movement")?;
    let mut parse = slip_kiln::ParseOptions::default();
    parse.written = true;
    parse.pp_record = true;
    parse.odr_uses = true;
    let entries: Vec<_> =
        request.overlay.iter().map(|(path, bytes)| (path.as_slice(), Arc::clone(bytes))).collect();
    parse.overlay = &entries;
    let (mut shard, answer) =
        slip_kiln::parse_observer_with(observer, Phase::Map, round, parse, |unit| {
            let asked = movements.iter().zip(parts);
            let keys = asked
                .map(|(live, (_, sites))| recheck::recheck_definitions(unit, rule, live, sites));
            keys.collect::<Vec<_>>()
        })?;
    let original = store
        .read_shard(&request.plan, Phase::Map, round, &observer.id)
        .map_err(|e| line(commands::store_failure(store.root(), &e)))?
        .map(|bytes| Shard::from_bytes(&bytes))
        .transpose()
        .map_err(|e| e.to_string())?;
    let original = original.as_ref().and_then(|s| s.inputs.as_deref());
    let inputs = shard.inputs.as_deref();
    let mut keys = answer.map(Vec::into_iter);
    let read = |(_, sites): &Part| {
        let key = keys.as_mut().and_then(Iterator::next);
        let keys = checked_keys(shard.outcome.status, inputs, original, key);
        let named: BTreeSet<_> = sites.iter().map(|(path, _, _)| path).collect();
        let files = inputs.unwrap_or_default().iter().filter(|f| named.contains(&f.path));
        encode_read(&(files.cloned().collect(), keys), sites)
    };
    let parts = parts.iter().map(read).collect();
    let inputs = answered_for(shard.outcome.status, inputs, original);
    // The answer has what the run needs of them.
    shard.inputs = None;
    Ok((shard, Answer { inputs, parts }))
}

// ---------------------------------------------------------------------------
// The run

/// What the readers answered, on disk until this is dropped, and what it takes to
/// read one that did not.
struct Answers<'a> {
    dir: PathBuf,
    request: Request,
    /// The run's store, as in `request`.
    store: &'a Store,
    rule: &'a MigrateRule,
    round: u64,
    /// Why the pool gave up a reader that left no answer.
    lost: BTreeMap<Digest, String>,
}

impl Drop for Answers<'_> {
    fn drop(&mut self) {
        // What is left goes with the scratch directory of the run's store.
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Answers<'_> {
    /// What `observer` answered. That no answer can be had from a worker says
    /// nothing of the reader, so it is then read here, as every reader was before
    /// there were workers for it, and `err` gets a line with the cause.
    fn of(
        &self,
        observer: &Observer,
        parts: &[Part],
        err: &mut dyn Write,
    ) -> std::result::Result<Answer, String> {
        let path = self.dir.join(ANSWERS).join(observer.id.to_string());
        let answer = match std::fs::read(&path) {
            Ok(bytes) => decode_answer(&bytes, parts).map_err(|e| format!("its answer: {e}")),
            Err(e) => Err(match self.lost.get(&observer.id) {
                Some(why) => why.clone(),
                None => format!("its answer: {e}"),
            }),
        };
        let why = match answer {
            Ok(answer) => return answer,
            Err(why) => why,
        };
        let _ = write!(err, "slip: definition sets: read in this process: ");
        let _ = err.write_all(&observer.main.path);
        let _ = writeln!(err, ": {why}");
        read_again(&self.request, self.store, self.rule, observer, self.round, parts)
            .map(|(_, answer)| answer)
    }
}

fn io_failure(path: &Path, e: &std::io::Error) -> Failure {
    Failure::Input(format!("{}: {e}", path.display()))
}

/// Gives `to` the map records of `plan` that the pool takes the peaks of a map from
/// (`spec/exec.md` §6.1 "Estimate"). They are what the budget admits these parses by,
/// so a reader that the newest record lacks has the peak of an older one.
fn carry_peaks(from: &Store, to: &Store, plan: &Digest) -> Result<()> {
    let failed = |store: &Store, e| commands::store_failure(store.root(), &e);
    for record in pool::peak_records(from, plan, Phase::Map).map_err(|e| failed(from, e))? {
        let record = record.map_err(|e| failed(from, e))?;
        let run = &record.run;
        to.publish_run(&run.plan, run.phase, run.round, run.started_unix_ns, &record.to_bytes())
            .map_err(|e| failed(to, e))?;
    }
    Ok(())
}

/// The store of the step in `dir`, with the peaks of `plan` that `from` has.
fn step_store(dir: &Path, from: &Store, plan: &Digest) -> Result<Store> {
    let store = commands::open_store(&dir.join(STORE), Access::Shared)?;
    carry_peaks(from, &store, plan)?;
    Ok(store)
}

/// Reads every reader of `asked` once, as many at once as the run's `-j`, its job
/// slots and its memory budget allow. The parts name `movements` by their number.
fn run<'a>(
    basis: &Basis<'a>,
    rule: &'a MigrateRule,
    movements: Vec<BTreeSet<Digest>>,
    asked: &[(&Observer, Vec<Part>)],
    err: &mut dyn Write,
) -> Result<Answers<'a>> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let failed = |store: &Store, e| commands::store_failure(store.root(), &e);
    let scratch = basis.store.scratch_dir().map_err(|e| failed(basis.store, e))?;
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let overlay = basis.pass.and_then(|p| p.bank).map(super::passes::Bank::entries);
    let mut answers = Answers {
        dir: scratch.join(format!("reread.{n}")),
        request: Request {
            store: basis.store.root().to_path_buf(),
            plan: basis.plan_id,
            movements,
            overlay: overlay
                .unwrap_or_default()
                .into_iter()
                .map(|(path, bytes)| (path.to_vec(), bytes))
                .collect(),
        },
        store: basis.store,
        rule,
        round: basis.round,
        lost: BTreeMap::new(),
    };
    let dir = &answers.dir;
    for name in [SITES, ANSWERS] {
        let path = dir.join(name);
        std::fs::create_dir_all(&path).map_err(|e| io_failure(&path, &e))?;
    }
    publish_file(dir, REQUEST, answers.request.encode()).map_err(Failure::Input)?;
    let mut readers = Vec::with_capacity(asked.len());
    for (observer, parts) in asked {
        let path = dir.join(SITES).join(observer.id.to_string());
        std::fs::write(&path, encode_parts(parts)).map_err(|e| io_failure(&path, &e))?;
        readers.push((*observer).clone());
    }

    let store = step_store(dir, basis.store, &basis.plan_id)?;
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
    for (observer, outcome) in readers.iter().zip(summary.outcomes) {
        if !dir.join(ANSWERS).join(observer.id.to_string()).is_file() {
            debug_assert_eq!(outcome.status, Status::Failed, "a reader without an answer");
            answers.lost.insert(observer.id, outcome.message);
        }
    }
    let done = all - answers.lost.len();
    let _ = writeln!(
        err,
        "slip: definition sets: re-read {done} of {all} readers in {:.3} s, at most {} at once",
        t0.elapsed().as_secs_f64(),
        summary.run.run.workers_max,
    );
    Ok(answers)
}

/// Jobs that end without an answer, and answers that are not held, for the
/// `wp530_driver` test executable only.
#[cfg(test)]
mod fault {
    use super::*;
    use std::time::Duration;

    /// With `WP1048_HELD=lose` no answer is held for a later question. So each unit of a
    /// refuted batch has an open one, and waits.
    pub(in super::super) fn loses_held() -> bool {
        std::env::var_os("WP1048_HELD").is_some_and(|how| how == "lose")
    }

    /// `WP1015_LOSE` is `<how>:<end of the reader's path>`. The directory where the
    /// answer is to be written, if the job gets that far.
    pub(super) fn before(answers: PathBuf, observer: &Observer) -> PathBuf {
        let Ok(lose) = std::env::var("WP1015_LOSE") else { return answers };
        let (how, reader) = lose.split_once(':').unwrap();
        if !observer.main.path.ends_with(reader.as_bytes()) {
            return answers;
        }
        match how {
            "write" => return answers.join("missing"),
            "crash" => std::process::abort(),
            // The pool ends these two.
            "time" => std::thread::sleep(Duration::from_mins(2)),
            "memory" => {
                let held = vec![1u8; 1 << 30];
                std::thread::sleep(Duration::from_mins(2));
                assert_eq!(std::hint::black_box(held)[1 << 29], 1);
            }
            _ => panic!("WP1015_LOSE={lose}"),
        }
        panic!("the pool did not end the job: {lose}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sites() -> BTreeSet<DefinitionSite> {
        let at = |path: &[u8], lo| (path.to_vec(), lo, lo + 3);
        BTreeSet::from([at(b"/a.h", 7), at(b"/a.h", 90), at(b"/b\xff.h", 0)])
    }

    /// `spec/landed/migrate/WP-1048.md` §1.
    #[test]
    fn wp1048_only_a_whole_parse_of_the_files_of_the_map_is_held() {
        let files = |byte| {
            let content = Digest([byte; 32]);
            [FileRef { path: b"/a.h".to_vec(), size: 3, content }]
        };
        let (map, other) = (files(1), files(2));
        let held = answered_for(Status::Ok, Some(&map), Some(&map));
        assert_eq!(held, Some(inputs_id(&map)));
        assert_ne!(inputs_id(&map), inputs_id(&other));
        for status in [Status::Diagnosed, Status::Rejected, Status::Failed] {
            assert_eq!(answered_for(status, Some(&map), Some(&map)), None, "{status:?}");
        }
        assert_eq!(answered_for(Status::Ok, Some(&other), Some(&map)), None);
        assert_eq!(answered_for(Status::Ok, Some(&map), None), None);
        assert_eq!(answered_for(Status::Ok, None, None), None);
    }

    #[test]
    fn wp1008_a_request_and_its_sites_are_read_as_they_were_written() {
        let request = Request {
            store: PathBuf::from("/s"),
            plan: Digest([1; 32]),
            movements: vec![
                BTreeSet::from([Digest([2; 32]), Digest([3; 32])]),
                BTreeSet::new(),
                BTreeSet::from([Digest([3; 32])]),
            ],
            overlay: vec![(b"/a.h".to_vec(), Arc::from(&b"int a;"[..]))],
        };
        let bytes = request.encode();
        let read = Request::decode(&bytes).unwrap();
        assert_eq!((read.store, read.plan), (request.store, request.plan));
        assert_eq!((read.movements, read.overlay), (request.movements, request.overlay));
        assert!(Request::decode(&bytes[..bytes.len() - 1]).is_err());
        assert_eq!(decode_sites(&encode_sites(&sites())), Ok(sites()));
        assert_eq!(decode_sites(&encode_sites(&BTreeSet::new())), Ok(BTreeSet::new()));
        assert!(decode_sites(&[1]).is_err());
        let parts = vec![(7, sites()), (0, BTreeSet::new()), (7, BTreeSet::new())];
        let bytes = encode_parts(&parts);
        assert_eq!(decode_parts(&bytes), Ok(parts));
        assert!(decode_parts(&bytes[..bytes.len() - 1]).is_err());
    }

    /// Each kind of answer, and a site without a key among those with one.
    #[test]
    fn wp1008_an_answer_is_read_as_it_was_given() {
        let sites = sites();
        let file = FileRef { path: b"/a.h".to_vec(), size: 9, content: Digest([4; 32]) };
        let some = sites.iter().skip(1).map(|s| (s.clone(), Digest([5; 32]))).collect();
        let mut parts = Vec::new();
        for keys in
            [Ok(some), Err(RecheckFailure::Unavailable), Err(RecheckFailure::Unit(Digest([6; 32])))]
        {
            let read = (vec![file.clone()], keys);
            let bytes = encode_read(&read, &sites);
            assert_eq!(decode_read(&bytes, &sites).unwrap(), read);
            assert!(decode_read(&bytes[..bytes.len() - 1], &sites).is_err());
            parts.push(bytes);
        }
        assert!(decode_read(&[9, 0], &sites).is_err());
        let asked = [0, 1, 2].map(|n| (n, sites.clone()));
        for inputs in [None, Some(Digest([8; 32]))] {
            let answer = Ok(Answer { inputs, parts: parts.clone() });
            let bytes = encode_answer(&answer);
            assert_eq!(decode_answer(&bytes, &asked).unwrap(), answer);
            assert!(decode_answer(&bytes[..bytes.len() - 1], &asked).is_err());
            // It has an answer to each question and to no other.
            assert!(decode_answer(&bytes, &asked[..2]).is_err());
        }
        let ends = Err("m.cpp: why".to_owned());
        assert_eq!(decode_answer(&encode_answer(&ends), &asked).unwrap(), ends);
        assert!(decode_answer(&[9, 0], &asked).is_err());
    }

    /// `spec/landed/migrate/WP-1008.md` §2. The newest map record lacks a unit that the
    /// one before has. The pool of the step then admits it by the older peak, not by the
    /// size of its file. The worker is a program that answers nothing: what is reserved
    /// for a job is in the run's record however the job ends.
    #[test]
    fn wp1052_the_step_takes_a_peak_that_the_newest_record_lacks() {
        use slip_exec::admission::Config;
        use slip_exec::jobserver::Pool;
        use slip_model::{Command, End, Job, Language, Origin, Run, RunRecord};

        const MIB: u64 = 1 << 20;
        let plan = Digest([1; 32]);
        let scratch = crate::case_scratch::Scratch::in_test_root_or_temp("wp1052-peaks").unwrap();
        let from = Store::open(&scratch.join("from"), Access::Shared).unwrap();
        let reader = |name: &str| {
            let argv = vec![b"c++".to_vec(), name.as_bytes().to_vec()];
            let command = Command { directory: b"/".to_vec(), argv, env: vec![] };
            Observer {
                id: command.observer_id(),
                command,
                language: Language::Cxx,
                main: FileRef {
                    path: format!("/{name}").into_bytes(),
                    size: 100,
                    content: Digest([7; 32]),
                },
                cost_hint: 100,
                origins: vec![Origin { configuration: 0, entry: 0 }],
            }
        };
        let readers = ["a.cpp", "b.cpp", "c.cpp"].map(reader);
        for (ns, peaks) in [(1, &[40, 40][..]), (2, &[20])] {
            let job = |(reader, peak): (&Observer, &u64)| Job {
                observer: reader.id,
                attempt: 1,
                end: End::Completed,
                shard: Some(Digest([9; 32])),
                queued_ns: 0,
                wall_ns: 1,
                cpu_ns: 1,
                peak_rss: peak * MIB,
                estimate: 1,
                verify: None,
            };
            let run = Run {
                tool_slip: String::new(),
                tool_kiln: String::new(),
                plan,
                phase: Phase::Map,
                round: 0,
                started_unix_ns: ns,
                wall_ns: 1,
                cores: 1,
                workers_max: 1,
                memory_budget: 0,
                peak_rss_sum: 0,
            };
            let record = RunRecord { run, jobs: readers.iter().zip(peaks).map(job).collect() };
            from.publish_run(&plan, Phase::Map, 0, ns, &record.to_bytes()).unwrap();
        }
        // As the step does (WP-1057): it opens its store with the peaks in it.
        let to = step_store(&scratch.join("step"), &from, &plan).ok().unwrap();

        let admission =
            Config { estimate_base: MIB, estimate_per_byte: 0, ..Config::with_budget(0) };
        let worker = pool::WorkerCommand {
            program: "/bin/false".into(),
            args: Vec::new(),
            env_remove: Vec::new(),
        };
        let options = pool::Options::new(1, admission);
        let extra = JobExtra::default();
        let run = pool::run_with(
            &to,
            &plan,
            &readers,
            Phase::Map,
            0,
            &extra,
            &worker,
            &options,
            &Pool::none(),
            &ProcSampler,
        );
        let jobs = run.unwrap().run.jobs;
        let estimate =
            |reader: &Observer| jobs.iter().find(|job| job.observer == reader.id).unwrap().estimate;
        assert_eq!(readers.each_ref().map(estimate), [25 * MIB, 50 * MIB, MIB]);
    }

    const TEXT: &[u8] = b"namespace legacy { template<class T> int pick(T t) { return int(t); } }
template<class T> int f(T t) { return legacy::pick(t); }
";

    /// The readers `t.cpp` and `u.cpp`, and the step's directory for `t.cpp` before a
    /// worker has it.
    struct Step {
        // Its sources are there as long as it is.
        _tree: slip_kiln::tree::Tree,
        scratch: crate::case_scratch::Scratch,
        reader: Observer,
        other: Observer,
        rule: MigrateRule,
        /// Of `t.cpp`: the name in the dependent call.
        sites: BTreeSet<DefinitionSite>,
    }

    impl Step {
        fn new(tag: &str) -> Self {
            let scratch = crate::case_scratch::Scratch::in_test_root_or_temp(tag).unwrap();
            let files = [("t.cpp", TEXT), ("u.cpp", b"int u;")];
            let tree = slip_kiln::tree::Tree::new(&scratch, "shared", &files).unwrap();
            let [reader, other] = ["t.cpp", "u.cpp"].map(|f| tree.observer(f, "c++20", &[]));
            let map = slip_kiln::parse_observer(&reader, Phase::Map, 1).unwrap();
            let file = map.inputs.unwrap().into_iter().find(|f| f.path.ends_with(b"/t.cpp"));
            let name = b"legacy::pick";
            let lo = TEXT.windows(name.len()).position(|w| w == name).unwrap();
            let lo = u32::try_from(lo).unwrap();
            let sites = BTreeSet::from([(file.unwrap().path, lo, lo + 12)]);
            let rule = MigrateRule::parse("legacy", "acme").unwrap();
            Self { _tree: tree, scratch, reader, other, rule, sites }
        }

        fn store(&self, name: &str, original: Option<&Shard>) -> Store {
            let store = Store::open(&self.scratch.join(name), Access::Shared).unwrap();
            if let Some(shard) = original {
                let bytes = shard.to_bytes();
                store.publish_shard(&PLAN, Phase::Map, 1, &self.reader.id, &bytes).unwrap();
            }
            store
        }

        /// The step as [`run`] leaves it to the pool.
        fn begin<'a>(
            &'a self,
            name: &str,
            store: &'a Store,
            overlay: &[(&[u8], &[u8])],
        ) -> Answers<'a> {
            self.begin_with(name, store, overlay, (vec![BTreeSet::new()], &self.parts()))
        }

        /// The same with these movements and questions.
        fn begin_with<'a>(
            &'a self,
            name: &str,
            store: &'a Store,
            overlay: &[(&[u8], &[u8])],
            (movements, parts): (Vec<BTreeSet<Digest>>, &[Part]),
        ) -> Answers<'a> {
            let dir = self.scratch.join(name);
            for part in [SITES, ANSWERS] {
                std::fs::create_dir_all(dir.join(part)).unwrap();
            }
            let overlay = overlay.iter().map(|(p, b)| (p.to_vec(), Arc::from(*b))).collect();
            let store_dir = store.root().to_path_buf();
            let request = Request { store: store_dir, plan: PLAN, movements, overlay };
            publish_file(&dir, REQUEST, request.encode()).unwrap();
            let id = self.reader.id.to_string();
            publish_file(&dir.join(SITES), &id, encode_parts(parts)).unwrap();
            Answers { dir, request, store, rule: &self.rule, round: 1, lost: BTreeMap::new() }
        }

        fn parts(&self) -> [Part; 1] {
            [(0, self.sites.clone())]
        }

        fn worker(&self, answers: &Answers<'_>) -> Rereader {
            Rereader::new(answers.dir.clone(), self.rule.clone())
        }

        /// The answer for `t.cpp`, and what the run says of it.
        fn of(&self, answers: &Answers<'_>) -> (std::result::Result<Read, String>, String) {
            let mut said = Vec::new();
            let answer = answers.of(&self.reader, &self.parts(), &mut said);
            let read = answer.map(|a| decode_read(&a.parts[0], &self.sites).unwrap());
            (read, String::from_utf8(said).unwrap())
        }
    }

    const PLAN: Digest = Digest([1; 32]);

    /// The answers of a worker for `t.cpp`: with the map's shard, with one of other
    /// inputs, and without one. A reader that has its answer is not read again.
    #[test]
    fn wp1008_a_worker_reads_a_reader_once_and_against_its_map() {
        let step = Step::new("wp1008-job");
        let map = |o: &Observer| slip_kiln::parse_observer(o, Phase::Map, 1).unwrap();
        let same = map(&step.reader);
        let mut changed = same.clone();
        changed.inputs.as_mut().unwrap()[0].content = Digest([9; 32]);
        assert_ne!(map(&step.other).inputs, same.inputs);
        for (n, original, keyed) in
            [(0, Some(same), true), (1, Some(changed), false), (2, None, false)]
        {
            let store = step.store(&format!("store{n}"), original.as_ref());
            let answers = step.begin(&format!("reread{n}"), &store, &[]);
            let mut worker = step.worker(&answers);
            assert_eq!(worker.job(&step.reader, 1).unwrap().outcome.status, Status::Ok);
            let (read, said) = step.of(&answers);
            let (files, keys) = read.unwrap();
            assert_eq!((files.len(), said), (1, String::new()));
            match keys {
                Ok(keys) => assert!(keyed && keys.keys().eq(&step.sites), "{n}: {keys:?}"),
                Err(e) => assert!(!keyed && e == RecheckFailure::Unavailable, "{n}: {e:?}"),
            }
            let again = worker.job(&step.reader, 1);
            assert_eq!(again, Err("the reader was read before".to_owned()));
        }
    }

    /// WP-1048, `spec/landed/migrate/WP-1048.md` section 2. One job is asked in two
    /// movements, not in their order in the request. Each question has the answer of a
    /// job that is asked it alone, and the two differ: the key names where `pick` is.
    #[test]
    fn wp1048_each_part_of_a_job_is_answered_in_its_own_movement() {
        let step = Step::new("wp1048-movements");
        let mut options = slip_kiln::ParseOptions::default();
        options.written = true;
        let units = |unit: &slip_kiln::Unit<'_>| {
            slip_digest::map::with_input(unit, &<[u8]>::to_vec, |input| {
                let mut keys = slip_digest::query::Keys::new(input);
                unit.ast().decls.ids().filter_map(|d| keys.unit_id(d).ok()).collect()
            })
        };
        let (map, all) =
            slip_kiln::parse_observer_with(&step.reader, Phase::Map, 1, options, units).unwrap();
        let movements: [BTreeSet<Digest>; 2] = [BTreeSet::new(), all.unwrap().unwrap()];
        let store = step.store("store", Some(&map));
        let ask = |name: &str, movements: &[BTreeSet<Digest>], parts: &[Part]| {
            let answers = step.begin_with(name, &store, &[], (movements.to_vec(), parts));
            step.worker(&answers).job(&step.reader, 1).unwrap();
            let mut said = Vec::new();
            let answer = answers.of(&step.reader, parts, &mut said).unwrap();
            assert!(said.is_empty());
            let read = |(part, (_, sites)): (&Vec<u8>, &Part)| decode_read(part, sites).unwrap();
            answer.parts.iter().zip(parts).map(read).collect::<Vec<_>>()
        };
        let [stays, moves] = [0, 1].map(|n| {
            let [read] = &ask(&format!("alone{n}"), &movements[n..=n], &step.parts())[..] else {
                panic!("one answer to one question")
            };
            assert_eq!(read.1.as_ref().unwrap().len(), 1);
            read.clone()
        });
        assert_ne!(stays, moves);
        let parts = [1, 0, 1].map(|n| (n, step.sites.clone()));
        assert_eq!(ask("together", &movements, &parts), [moves.clone(), stays, moves]);
    }

    /// WP-1015, `spec/landed/migrate/WP-1015.md` section 1. Whatever keeps a job from
    /// leaving an answer, the run has the one that a worker would have given, and
    /// says why it read the reader itself.
    #[test]
    fn wp1015_a_reader_without_an_answer_is_read_by_the_run() {
        let step = Step::new("wp1015-lost");
        let map = slip_kiln::parse_observer(&step.reader, Phase::Map, 1).unwrap();
        let store = step.store("store", Some(&map));
        let id = step.reader.id.to_string();
        let given = step.begin("given", &store, &[]);
        step.worker(&given).job(&step.reader, 1).unwrap();
        let (want, said) = step.of(&given);
        assert!(said.is_empty(), "{said}");
        assert_eq!(want.as_ref().unwrap().1.as_ref().unwrap().len(), 1);

        for case in ["request", "sites", "store", "answers", "torn", "none"] {
            let mut answers = step.begin(&format!("lost-{case}"), &store, &[]);
            let dir = answers.dir.clone();
            let kept = dir.join("kept");
            // What the worker is given, or its answer, is spoiled after the run wrote it.
            let part = match case {
                "request" => Some(dir.join(REQUEST)),
                "sites" => Some(dir.join(SITES).join(&id)),
                "answers" => Some(dir.join(ANSWERS)),
                _ => None,
            };
            if let Some(part) = &part {
                std::fs::rename(part, kept).unwrap();
            }
            if case == "store" {
                let gone = Request {
                    store: step.scratch.join("gone"),
                    plan: PLAN,
                    movements: vec![BTreeSet::new()],
                    overlay: Vec::new(),
                };
                publish_file(&dir, REQUEST, gone.encode()).unwrap();
            }
            let cause = match case {
                "torn" => {
                    let read = encode_read(want.as_ref().unwrap(), &step.sites);
                    let bytes = encode_answer(&Ok(Answer { inputs: None, parts: vec![read] }));
                    let torn = bytes[..bytes.len() - 1].to_vec();
                    publish_file(&dir.join(ANSWERS), &id, torn).unwrap();
                    "its answer: ".to_owned()
                }
                // No worker had it, and nothing is known of why.
                "none" => "its answer: ".to_owned(),
                _ => {
                    let why = step.worker(&answers).job(&step.reader, 1).unwrap_err();
                    let named = part.unwrap_or_else(|| step.scratch.join("gone"));
                    assert!(why.contains(named.to_str().unwrap()), "{case}: {why}");
                    // As the pool says it.
                    answers.lost.insert(step.reader.id, why.clone());
                    why
                }
            };
            let (read, said) = step.of(&answers);
            assert_eq!(read, want, "{case}");
            let reader = String::from_utf8_lossy(&step.reader.main.path);
            let start = format!("slip: definition sets: read in this process: {reader}: {cause}");
            assert!(said.starts_with(&start) && said.lines().count() == 1, "{case}: {said}");
        }
        let left = given.dir.clone();
        drop(given);
        assert!(!left.exists());
    }

    /// WP-1015, section 2. The front end refuses the image of the request, which has a
    /// file that is not there. That ends the run with the front end's line, whether a
    /// worker read the reader or the run.
    #[test]
    fn wp1015_an_error_of_the_front_end_in_a_worker_ends_the_run() {
        let step = Step::new("wp1015-ends");
        let store = step.store("store", None);
        let missing = step.scratch.join("missing.h");
        let overlay = [(missing.as_os_str().as_encoded_bytes(), &b"int a;"[..])];
        let given = step.begin("given", &store, &overlay);
        let why = step.worker(&given).job(&step.reader, 1).unwrap_err();
        assert!(why.contains("overlay: ") && why.contains(missing.to_str().unwrap()), "{why}");
        assert_eq!(step.of(&given), (Err(why.clone()), String::new()));
        let lost = step.begin("lost", &store, &overlay);
        let (read, said) = step.of(&lost);
        assert_eq!((read, said.lines().count()), (Err(why), 1));
    }
}
