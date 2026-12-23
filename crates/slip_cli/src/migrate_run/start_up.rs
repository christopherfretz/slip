//! The publication gate for the start-up order of instantiated variables
//! (`spec/landed/migrate/WP-631.md`).
//!
//! It is a step of the publication, once per run on the final image: every
//! unit the edits reach is parsed again for what it starts, in both images.
//! No digest of these parses is stored or compared. The answer for the
//! pre-image is kept in the store. No round and no pin answers a finding:
//! the run ends with the list, or an operator accepts the units by path, or
//! by a variable that the front end finds constant.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use slip_digest::map::with_input;
use slip_digest::start_up::{
    By, StartUp, Variable, Why, constants, decides, start_up, why, without,
};
use slip_exec::store::Store;
use slip_exec::worker::PostImage;
use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::json::Value;
use slip_model::keys::RuleTable;
use slip_model::migrate::MigrateRule;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, End, FileRef, Job, Observer, Overlay, Phase, Shard, Status};

use super::{json_obj, json_u64, path_covered_by, placement, real_paths};
use crate::args::RunArgs;
use crate::commands::{self, Failure};
use crate::image::Image;
use crate::migrate_survey::{WorkerPeaks, run_survey_pool};
use crate::survey_key::{self, Key};
use crate::verify_job::pre_cache;
use crate::worker::post;

/// Separate from semantic rounds and the other reserved ones.
const ROUND: u64 = (1 << 60) + 1;

/// The stop reason of a run that this gate ends.
pub(super) const STOP: &str = "startup_order_unproven";

/// How many units the refusal lists.
const SHOWN: usize = 50;

// ---------------------------------------------------------------------------
// The worker

pub(crate) struct Request<'a> {
    pub(crate) store: &'a Store,
    pub(crate) dir: &'a Path,
    pub(crate) plan: &'a Digest,
    pub(crate) overlay: &'a Digest,
    pub(crate) rule: &'a MigrateRule,
}

/// Writes what `observer` starts before and after the overlay. The shard is
/// the second parse's, without a digest.
pub(crate) fn job(r: &Request<'_>, observer: &Observer, round: u64) -> Result<Shard, String> {
    let (pre, inputs) = before(r, observer)?;
    let (shard, post) = after(r, observer, round, &inputs)?;
    if let Some(post) = post {
        let mut e = Encoder::new();
        pre.encode(&mut e);
        post.encode(&mut e);
        placement::publish_file(r.dir, &observer.id.to_string(), e.into_bytes())?;
    }
    Ok(shard)
}

fn options<'a>() -> ParseOptions<'a> {
    let mut opts = ParseOptions::default();
    opts.start_up = true;
    opts
}

fn read(unit: &Unit<'_>, rule: &MigrateRule) -> Result<StartUp, String> {
    let rules = RuleTable::new(vec![rule.to_key_rule()]).map_err(|e| format!("rule table: {e}"))?;
    with_input(unit, &<[u8]>::to_vec, |input| start_up(input, &rules))?
}

/// The pre-image's answer: the store's, or a parse that read what the
/// round-0 survey read. With it, the files that survey read.
fn before(r: &Request<'_>, observer: &Observer) -> Result<(StartUp, Vec<FileRef>), String> {
    let (shard, id) = r
        .store
        .read_shard(r.plan, Phase::Map, 0, &observer.id)
        .map_err(|e| e.to_string())?
        .and_then(|bytes| Shard::from_bytes_with_id(&bytes).ok())
        .filter(|(s, _)| {
            s.observer == observer.id && s.round == 0 && s.outcome.status == Status::Ok
        })
        .ok_or("the round-0 survey has no parse of this unit")?;
    let inputs = shard.inputs.clone().ok_or("the round-0 survey names no files of this unit")?;
    let cache = r.store.start_up();
    let key = survey_key::running_image()
        .and_then(|tool| pre_cache::start_up_key(observer, &shard, tool, &r.rule.to_key_rule()));
    if let Some(key) = &key
        && let Ok(Some(bytes)) = cache.read(key)
        && let mut d = Decoder::new(&bytes)
        && let Ok(kept) = StartUp::decode(&mut d)
        && d.finish().is_ok()
        && pre_cache::unchanged(shard.clone(), id)
    {
        return Ok((kept, inputs));
    }
    let (now, ran) = parse_observer_with(observer, Phase::Map, ROUND, options(), |unit| {
        (unit.inputs() == inputs).then(|| read(unit, r.rule))
    })?;
    if now.outcome.status != Status::Ok {
        return Err(format!("the pre-image no longer parses: {}", now.outcome.message));
    }
    let answer =
        ran.flatten().ok_or("a file of the pre-image changed since the round-0 survey")??;
    if let Some(key) = &key {
        let mut e = Encoder::new();
        answer.encode(&mut e);
        // A full disk or a read-only store costs the next run a parse.
        let _ = cache.publish(key, e.into_bytes());
    }
    Ok((answer, inputs))
}

/// The post-image's shard, and its answer when it parses. As verify does,
/// the parse starts with every overlay file that the pre-image read. The loop
/// below adds a file only when a parse reaches the end of the unit, and one
/// with the moved main file alone can stop at the error limit before that.
fn after(
    r: &Request<'_>,
    observer: &Observer,
    round: u64,
    inputs: &[FileRef],
) -> Result<(Shard, Option<StartUp>), String> {
    let image = Image::from_post(r.store, &PostImage::Overlay(*r.overlay))?;
    let (id, overlay) = image.overlay_of().ok_or("the post-image is no overlay")?;
    let mut loaded = post::Loaded::new(overlay, id);
    loaded.index()?;
    loaded.load(r.store, &mut inputs.iter().map(|f| f.path.as_slice()))?;
    loop {
        let mut opts = options();
        opts.overlay = loaded.entries();
        let l = &loaded;
        let (shard, step) = parse_observer_with(observer, Phase::Map, round, opts, |unit| {
            let read_as = post::reads(unit);
            let missing = l.missing(unit.inputs(), &read_as);
            if !missing.is_empty() {
                return Err(missing);
            }
            if let Some(path) = l.not_overlaid(unit.inputs(), &read_as) {
                return Ok(Err(format!(
                    "overlay file {} was not read through the overlay",
                    crate::image::show_path(path)
                )));
            }
            Ok(read(unit, r.rule))
        })?;
        match step {
            Some(Err(missing)) => {
                if loaded.load_indices(r.store, &mut missing.into_iter())? == 0 {
                    return Err("an overlay file that was given is missing".to_owned());
                }
            }
            Some(Ok(answer)) if shard.outcome.status == Status::Ok => {
                return Ok((shard, Some(answer?)));
            }
            _ => return Ok((shard, None)),
        }
    }
}

// ---------------------------------------------------------------------------
// The coordinator

/// Why a unit has the finding.
enum Cause {
    Unproven(Why),
    /// The second parse gave no answer.
    Undecided {
        timed_out: bool,
        message: String,
    },
}

/// A unit with the finding.
struct Row {
    observer: Digest,
    main: Vec<u8>,
    cause: Cause,
    /// The instantiated variables that start in either image.
    variables: BTreeSet<String>,
    /// The most ordinary ones that start in an image.
    ordinary: u64,
    /// It has the finding only for variables that the front end finds
    /// constant and that are not declared so.
    undeclared: bool,
    /// It has the finding only for functions that run at start-up or exit.
    functions: bool,
    /// The variables that `--allow-startup-constant` takes out of the unit. The
    /// rest of the row is what they leave, or the unit's own finding when they
    /// leave none.
    constants: Vec<String>,
    /// The variables that an option can take out so that no finding is left.
    nameable: Vec<String>,
    /// The acceptance that covers it.
    accepted: Option<Accepted>,
}

/// The option that accepts a unit, with its path.
enum Accepted {
    Order(Vec<u8>),
    Constant(Vec<u8>),
}

impl Row {
    fn cause(&self) -> &'static str {
        match &self.cause {
            Cause::Unproven(Why::OrderSensitive) => "order_sensitive",
            Cause::Unproven(Why::OneImageOnly) => "one_image_only",
            Cause::Unproven(Why::NoLongerConstant(_)) => "no_longer_constant",
            Cause::Undecided { .. } => "undecided",
        }
    }

    fn detail(&self) -> String {
        let names = |list: &mut dyn Iterator<Item = &str>| list.collect::<Vec<_>>().join(", ");
        let started = names(&mut self.variables.iter().map(String::as_str));
        let mut text = match &self.cause {
            Cause::Unproven(Why::OrderSensitive) => format!(
                "an instantiated variable is not the only one that starts: {started}; {} not instantiated",
                self.ordinary
            ),
            Cause::Unproven(Why::OneImageOnly) => {
                format!("instantiated variables start in one image only: {started}")
            }
            Cause::Unproven(Why::NoLongerConstant(list)) => format!(
                "not constant after the move, and constant or not there before it: {}",
                names(&mut list.iter().map(String::as_str))
            ),
            Cause::Undecided { timed_out: true, message } => {
                format!("undecided: the second parse timed out: {message}")
            }
            Cause::Undecided { timed_out: false, message } => {
                format!("undecided: the second parse failed: {message}")
            }
        };
        if self.undeclared {
            text.push_str("; the front end finds a constant where none is declared `constexpr` or `constinit`");
        }
        if self.functions {
            text.push_str("; a function is declared `constructor` or `destructor`");
        }
        if !self.constants.is_empty() && !matches!(self.accepted, Some(Accepted::Constant(_))) {
            text.push_str("; this is without ");
            text.push_str(&self.constants.join(", "));
        }
        text
    }

    fn json(&self) -> Value {
        let list = |names: &mut dyn Iterator<Item = &String>| {
            Value::Array(names.map(|n| Value::Str(n.clone())).collect())
        };
        let mut fields = vec![
            ("observer", Value::Str(self.observer.to_string())),
            ("main", text(&self.main)),
            ("why", Value::Str(self.cause().to_owned())),
            ("variables", list(&mut self.variables.iter())),
            ("ordinary", json_u64(self.ordinary)),
            ("only_undeclared", Value::Bool(self.undeclared)),
            ("only_functions", Value::Bool(self.functions)),
        ];
        match &self.cause {
            Cause::Unproven(Why::NoLongerConstant(names)) => {
                fields.push(("no_longer_constant", list(&mut names.iter())));
            }
            Cause::Undecided { timed_out, message } => {
                let how = if *timed_out { "timed_out" } else { "failed" };
                fields.push(("second_parse", Value::Str(how.to_owned())));
                fields.push(("message", Value::Str(message.clone())));
            }
            Cause::Unproven(_) => {}
        }
        fields.push(("accepted_constants", list(&mut self.constants.iter())));
        let by = match &self.accepted {
            Some(Accepted::Order(path) | Accepted::Constant(path)) => text(path),
            None => Value::Null,
        };
        fields.push(("accepted_by", by));
        json_obj(fields)
    }
}

fn text(path: &[u8]) -> Value {
    Value::Str(String::from_utf8_lossy(path).into_owned())
}

/// The acceptances of a run.
#[derive(Clone, Default)]
pub(super) struct Allowed {
    /// `--allow-startup-order`.
    paths: Vec<Vec<u8>>,
    /// `--allow-startup-constant`.
    constants: Vec<Constant>,
}

#[derive(Clone)]
struct Constant {
    path: Vec<u8>,
    /// The qualified name of a variable, or of the member of a class template.
    name: String,
    how: How,
}

/// What became of a [`Constant`].
#[derive(Clone, PartialEq, Eq)]
enum How {
    /// No variable of that name starts in a unit there that the edits reach.
    Unused,
    /// One does, and no unit there has a finding that counts it.
    NoFinding,
    Used,
    /// In this unit there something runs for it, so it is not taken out.
    NotConstant(Vec<u8>),
}

impl Allowed {
    /// # Errors
    ///
    /// A path does not exist.
    pub(super) fn new(
        paths: &[PathBuf],
        constants: &[(PathBuf, String)],
    ) -> commands::Result<Allowed> {
        let constants = constants.iter().map(|(path, name)| {
            let path = real_paths(std::slice::from_ref(path))?.remove(0);
            Ok(Constant { path, name: name.clone(), how: How::Unused })
        });
        Ok(Allowed {
            paths: real_paths(paths)?,
            constants: constants.collect::<commands::Result<_>>()?,
        })
    }
}

impl Constant {
    fn option(&self) -> String {
        let path = String::from_utf8_lossy(&self.path);
        format!("--allow-startup-constant {}", quoted(&format!("{path}={}", self.name)))
    }

    /// The key of the entity that the name means in `units`, which is the same
    /// before and after the move. `None`: it does not start in a unit of the
    /// path.
    ///
    /// # Errors
    ///
    /// It means more than one.
    fn entity(&self, units: &[Asked]) -> commands::Result<Option<Digest>> {
        let keys = |u: &Asked| -> BTreeSet<Digest> {
            let images = u.answer.iter().flat_map(|(pre, post)| [pre, post]);
            images
                .flat_map(|i| i.starts.iter().map(Variable::entity))
                .filter(|(name, _)| *name == self.name)
                .filter_map(|(_, key)| key)
                .collect()
        };
        let there = |u: &&Asked| path_covered_by(&u.observer.main.path, &self.path);
        let found: BTreeSet<Digest> = units.iter().filter(there).flat_map(keys).collect();
        if found.len() > 1 {
            return Err(Failure::Input(format!(
                "{}: more than one variable of that name starts there",
                self.option()
            )));
        }
        Ok(found.into_iter().next())
    }
}

/// A unit that was parsed again.
struct Asked {
    observer: Observer,
    answer: Result<(StartUp, StartUp), String>,
    timed_out: bool,
}

/// What the gate said of a run. `Default`: nothing was to be published, and
/// it did not run.
#[derive(Default)]
pub(super) struct Report {
    ran: bool,
    rows: Vec<Row>,
    allowed: Allowed,
    /// How many units were parsed again.
    parsed: u64,
    pub(super) peaks: WorkerPeaks,
}

impl Report {
    pub(super) fn not_run(allowed: Allowed) -> Report {
        Report { allowed, ..Report::default() }
    }

    fn open(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|r| r.accepted.is_none())
    }

    pub(super) fn refused(&self) -> bool {
        self.open().next().is_some()
    }

    /// The acceptances that cover no unit with the finding. Without a run
    /// nothing is known of them.
    fn unused(&self) -> impl Iterator<Item = &Vec<u8>> {
        let by = |r: &Row, a: &[u8]| matches!(&r.accepted, Some(Accepted::Order(p)) if p == a);
        self.allowed
            .paths
            .iter()
            .filter(move |a| self.ran && !self.rows.iter().any(|r| by(r, a.as_slice())))
    }

    /// How many units an option of each kind accepts: by path, by constant.
    fn accepted(&self) -> [usize; 2] {
        let count = |f: fn(&Accepted) -> bool| {
            self.rows.iter().filter(|r| r.accepted.as_ref().is_some_and(f)).count()
        };
        [count(|a| matches!(a, Accepted::Order(_))), count(|a| matches!(a, Accepted::Constant(_)))]
    }

    /// The variables that the units accepted by name needed.
    fn accepted_constants(&self) -> BTreeSet<&String> {
        let by_name = |r: &&Row| matches!(r.accepted, Some(Accepted::Constant(_)));
        self.rows.iter().filter(by_name).flat_map(|r| &r.constants).collect()
    }

    fn state(&self) -> &'static str {
        match (self.ran, self.refused(), self.rows.is_empty()) {
            (false, ..) => "not_run",
            (_, true, _) => "refused",
            (.., true) => "none",
            _ => "accepted",
        }
    }

    pub(super) fn json(&self) -> Value {
        let [by_path, by_constant] = self.accepted().map(|n| json_u64(n as u64));
        let constants = self.allowed.constants.iter().map(|c| {
            let how = match c.how {
                _ if !self.ran => Value::Null,
                How::Unused | How::NoFinding => Value::Str("unused".to_owned()),
                How::Used => Value::Str("used".to_owned()),
                How::NotConstant(_) => Value::Str("not_constant".to_owned()),
            };
            json_obj(vec![
                ("path", text(&c.path)),
                ("variable", Value::Str(c.name.clone())),
                ("state", how),
            ])
        });
        json_obj(vec![
            ("state", Value::Str(self.state().to_owned())),
            ("parsed", json_u64(self.parsed)),
            ("units", Value::Array(self.rows.iter().map(Row::json).collect())),
            ("allowed", Value::Array(self.allowed.paths.iter().map(|p| text(p)).collect())),
            ("unused", Value::Array(self.unused().map(|p| text(p)).collect())),
            ("constants", Value::Array(constants.collect())),
            ("accepted_by_path", by_path),
            ("accepted_by_constant", by_constant),
            (
                "accepted_constants",
                Value::Array(
                    self.accepted_constants().into_iter().cloned().map(Value::Str).collect(),
                ),
            ),
        ])
    }

    /// The refusal, with the option that accepts each unit.
    pub(super) fn write_refusal(&self, err: &mut dyn Write) {
        let n = self.open().count();
        let _ = writeln!(
            err,
            "slip: migrate run: {STOP}: nothing is published; the start-up order of {n} unit(s) is not proven:"
        );
        for row in self.open().take(SHOWN) {
            let main = String::from_utf8_lossy(&row.main);
            let _ = writeln!(err, "  {main}: {}", row.detail());
            // It takes all of them.
            for (i, name) in row.nameable.iter().enumerate() {
                let lead = if i == 0 { "to accept it" } else { "         and" };
                let given = quoted(&format!("{main}={name}"));
                let _ = writeln!(err, "    {lead}: --allow-startup-constant {given}");
            }
            if row.nameable.is_empty() {
                let _ = writeln!(err, "    to accept it: --allow-startup-order {}", quoted(&main));
            }
        }
        if n > SHOWN {
            let _ = writeln!(err, "  ... and {} more", n - SHOWN);
        }
    }

    /// The accepted units and the unused acceptances.
    pub(super) fn write_accepted(&self, out: &mut dyn Write) {
        for row in &self.rows {
            let main = String::from_utf8_lossy(&row.main);
            let by = match &row.accepted {
                Some(Accepted::Order(path)) => {
                    format!("--allow-startup-order {}", quoted(&String::from_utf8_lossy(path)))
                }
                Some(Accepted::Constant(_)) => {
                    format!("--allow-startup-constant for {}", row.constants.join(", "))
                }
                None => continue,
            };
            let _ = writeln!(out, "start-up order accepted by {by}: {main}: {}", row.detail());
        }
        for path in self.unused() {
            let _ = writeln!(
                out,
                "unused --allow-startup-order {}: no unit there has the finding",
                quoted(&String::from_utf8_lossy(path))
            );
        }
        for c in self.allowed.constants.iter().filter(|_| self.ran) {
            let why = match &c.how {
                How::Used => continue,
                How::NotConstant(main) => {
                    let _ = writeln!(
                        out,
                        "refused {}: the front end does not find it constant in {}",
                        c.option(),
                        String::from_utf8_lossy(main)
                    );
                    continue;
                }
                How::Unused => {
                    "no variable of that name starts in a unit there that the edits reach"
                }
                How::NoFinding => "no unit there has the finding for it",
            };
            let _ = writeln!(out, "unused {}: {why}", c.option());
        }
    }

    /// The end of the run's last line.
    pub(super) fn suffix(&self) -> String {
        if self.rows.is_empty() {
            return String::new();
        }
        let open = self.open().count();
        let [by_path, by_constant] = self.accepted();
        let named = self.accepted_constants().len();
        let constant = match by_constant {
            0 => String::new(),
            n => format!(" {n} accepted_by_constant ({named} named)"),
        };
        format!(", startup_order {open} unproven {by_path} accepted{constant}")
    }
}

/// `path` as one shell word.
fn quoted(path: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+=:,@%".contains(c);
    if !path.is_empty() && path.chars().all(plain) {
        path.to_owned()
    } else {
        format!("'{}'", path.replace('\'', "'\\''"))
    }
}

/// A unit of the run and the files its round-0 parse read, when known.
pub(super) struct Reader<'a> {
    pub(super) observer: &'a Observer,
    pub(super) inputs: Option<&'a BTreeSet<Vec<u8>>>,
}

/// The files the overlay changes, asked by path or by identity.
struct Reach<'a> {
    loaded: post::Loaded<'a>,
    seen: HashMap<&'a [u8], bool>,
}

impl<'a> Reach<'a> {
    fn hits(&mut self, path: &'a [u8]) -> bool {
        let loaded = &self.loaded;
        *self.seen.entry(path).or_insert_with(|| {
            loaded.entry_of(path).is_some_and(|i| {
                let f = &loaded.overlay().files[i];
                f.pre.content != f.post.content
            })
        })
    }
}

pub(super) struct Gate<'a> {
    pub(super) store: &'a Store,
    pub(super) key: &'a Key,
    pub(super) args: &'a RunArgs,
    pub(super) allowed: Allowed,
}

/// Parses every unit again that `overlay` reaches, and says which have the
/// finding. A unit whose files are not known is reached.
pub(super) fn gate(
    g: Gate<'_>,
    (overlay_id, overlay): (Digest, &Overlay),
    readers: &[Reader<'_>],
    err: &mut dyn Write,
) -> commands::Result<Report> {
    let mut loaded = post::Loaded::new(overlay, overlay_id);
    loaded.index().map_err(Failure::Input)?;
    let mut reach = Reach { loaded, seen: HashMap::new() };
    let reached: Vec<Observer> = readers
        .iter()
        .filter(|r| r.inputs.is_none_or(|files| files.iter().any(|f| reach.hits(f))))
        .map(|r| r.observer.clone())
        .collect();
    let mut report =
        Report { ran: true, parsed: reached.len() as u64, ..Report::not_run(g.allowed) };
    if reached.is_empty() {
        return Ok(report);
    }
    let dir = g
        .store
        .scratch_dir()
        .map_err(|e| commands::store_failure(g.store.root(), &e))?
        // test-scratch: one case owner: the CLI test supplies a private store.
        .join(format!("start-up-{}", std::process::id()));
    placement::create(&dir, &placement::Pass::StartUp { plan: g.key.plan, overlay: overlay_id })?;
    let summary = run_survey_pool(g.store, g.key, &reached, ROUND, Some(&dir), g.args, err);
    let summary = summary?;
    report.peaks = WorkerPeaks::from_run(&summary.run);
    let timed_out = timed_out(&summary.run.jobs);
    let units: Vec<Asked> = reached
        .into_iter()
        .zip(&summary.outcomes)
        .map(|(observer, outcome)| {
            let answer = if outcome.status == Status::Ok {
                answer(&dir, &observer.id)
            } else {
                Err(outcome.message.clone())
            };
            let timed_out = timed_out.contains(&observer.id);
            Asked { observer, answer, timed_out }
        })
        .collect();
    let _ = fs::remove_dir_all(dir);
    let mut named = Vec::new();
    for constant in &mut report.allowed.constants {
        let key = constant.entity(&units)?;
        if key.is_some() {
            constant.how = How::NoFinding;
        }
        named.push(key);
    }
    for unit in units {
        report.rows.extend(row(unit, &mut report.allowed, &named));
    }
    Ok(report)
}

/// The units whose parse ran out of time. It is not tried again.
fn timed_out(jobs: &[Job]) -> BTreeSet<Digest> {
    jobs.iter().filter(|j| j.end == End::KilledTime).map(|j| j.observer).collect()
}

/// The finding of a unit, when it has one, from the answers for its images or
/// from why there are none. `named` has the entity of each constant of
/// `allowed`.
fn row(unit: Asked, allowed: &mut Allowed, named: &[Option<Digest>]) -> Option<Row> {
    let main = unit.observer.main.path;
    let by_path = allowed.paths.iter().find(|p| path_covered_by(&main, p)).cloned();
    let mut row = Row {
        observer: unit.observer.id,
        main,
        cause: Cause::Undecided { timed_out: unit.timed_out, message: String::new() },
        variables: BTreeSet::new(),
        ordinary: 0,
        undeclared: false,
        functions: false,
        constants: Vec::new(),
        nameable: Vec::new(),
        accepted: by_path.map(Accepted::Order),
    };
    let (mut pre, mut post) = match unit.answer {
        Ok(images) => images,
        Err(message) => {
            row.cause = Cause::Undecided { timed_out: unit.timed_out, message };
            return Some(row);
        }
    };
    let mut why_there = why(&pre, &post)?;

    // All variables that are named for the unit are taken out together.
    let can_go = constants(&pre, &post);
    let starts = |key: &Digest| {
        pre.starts.iter().chain(&post.starts).any(|v| v.entity().1.as_ref() == Some(key))
    };
    let mut gone = BTreeSet::new();
    let mut by = None;
    for (constant, key) in allowed.constants.iter_mut().zip(named) {
        let Some(key) = key.filter(|k| path_covered_by(&row.main, &constant.path) && starts(k))
        else {
            continue;
        };
        if let Some(name) = can_go.get(&key) {
            if gone.insert(key) {
                row.constants.push(name.clone());
            }
            by.get_or_insert_with(|| constant.path.clone());
            if constant.how == How::NoFinding {
                constant.how = How::Used;
            }
        } else {
            constant.how = How::NotConstant(row.main.clone());
        }
    }
    if !gone.is_empty() {
        let (pre_rest, post_rest) = (without(&pre, &gone), without(&post, &gone));
        match why(&pre_rest, &post_rest) {
            None => row.accepted = by.map(Accepted::Constant),
            Some(rest) => (why_there, pre, post) = (rest, pre_rest, post_rest),
        }
    }

    row.variables = pre.instantiated().chain(post.instantiated()).map(str::to_owned).collect();
    row.ordinary = pre.ordinary().max(post.ordinary());
    row.undeclared = decides(&pre, &post, By::Undeclared);
    row.functions = decides(&pre, &post, By::Function);
    let left = constants(&pre, &post);
    let keys: BTreeSet<Digest> = left.keys().copied().collect();
    if row.undeclared && why(&without(&pre, &keys), &without(&post, &keys)).is_none() {
        // A name of two variables would be an input error.
        let distinct: BTreeSet<String> = left.values().cloned().collect();
        if distinct.len() == left.len() {
            row.nameable = distinct.into_iter().collect();
        }
    }
    row.cause = Cause::Unproven(why_there);
    Some(row)
}

fn answer(dir: &Path, observer: &Digest) -> Result<(StartUp, StartUp), String> {
    let path = dir.join(observer.to_string());
    let bytes = fs::read(&path).map_err(|e| format!("no answer: {e}"))?;
    let mut d = Decoder::new(&bytes);
    let decode = || {
        let both = (StartUp::decode(&mut d)?, StartUp::decode(&mut d)?);
        d.finish()?;
        Ok::<_, slip_model::wire::Error>(both)
    };
    decode().map_err(|e| format!("a damaged answer: {e}"))
}

#[cfg(test)]
mod tests {
    use slip_exec::store::Access;
    use slip_model::{FileRef, Language, Origin};

    use super::*;

    fn unit(main: &[u8]) -> Observer {
        Observer {
            id: slip_model::hash::content_digest(main),
            command: slip_model::Command {
                directory: b"/src".to_vec(),
                argv: vec![b"clang++".to_vec(), main.to_vec()],
                env: Vec::new(),
            },
            language: Language::Cxx,
            main: FileRef { path: main.to_vec(), size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        }
    }

    /// The row of a unit that gave no answer.
    fn no_answer(main: &[u8], why: &str, timed_out: bool, allowed: &[Vec<u8>]) -> Option<Row> {
        let unit = Asked { observer: unit(main), answer: Err(why.to_owned()), timed_out };
        row(unit, &mut Allowed { paths: allowed.to_vec(), constants: Vec::new() }, &[])
    }

    fn report(rows: impl IntoIterator<Item = Row>, allowed: &[Vec<u8>]) -> Report {
        Report {
            ran: true,
            rows: rows.into_iter().collect(),
            allowed: Allowed { paths: allowed.to_vec(), constants: Vec::new() },
            ..Report::default()
        }
    }

    fn refusal(r: &Report) -> String {
        let mut out = Vec::new();
        r.write_refusal(&mut out);
        String::from_utf8(out).unwrap()
    }

    /// `spec/landed/migrate/WP-631.md` §2: a second parse without an answer
    /// is a finding that says how it ended, and it can be accepted.
    #[test]
    fn a_second_parse_without_an_answer_is_undecided() {
        for (timed_out, how, said) in [
            (false, "failed", "the second parse failed"),
            (true, "timed_out", "the second parse timed out"),
        ] {
            let row = |allowed| no_answer(b"/src/a.cpp", "some reason", timed_out, allowed);
            let r = report(row(&[]), &[]);
            assert!(r.refused());
            let json = slip_model::json::write_compact(&r.json()).unwrap();
            assert!(json.contains("\"why\":\"undecided\""), "{json}");
            assert!(json.contains(&format!("\"second_parse\":\"{how}\"")), "{json}");
            assert!(json.contains("\"message\":\"some reason\""), "{json}");
            let text = refusal(&r);
            assert!(text.contains(&format!("undecided: {said}: some reason\n")), "{text}");
            assert!(text.contains("--allow-startup-order /src/a.cpp\n"), "{text}");

            let allowed = [b"/src".to_vec()];
            let r = report(row(&allowed), &allowed);
            assert_eq!((r.refused(), r.state()), (false, "accepted"));
        }
    }

    #[test]
    fn only_a_parse_that_ran_out_of_time_is_marked() {
        let job = |unit: u8, attempt, end| Job {
            observer: Digest([unit; 32]),
            attempt,
            end,
            shard: None,
            queued_ns: 0,
            wall_ns: 0,
            cpu_ns: 0,
            peak_rss: 0,
            estimate: 0,
            verify: None,
        };
        let jobs = [
            job(1, 1, End::Crashed),
            job(2, 1, End::KilledTime),
            job(3, 1, End::KilledMemory),
            job(4, 1, End::Completed),
            job(1, 2, End::KilledTime),
        ];
        assert_eq!(timed_out(&jobs), BTreeSet::from([Digest([1; 32]), Digest([2; 32])]));
    }

    /// The row names what either image starts, and has the larger count.
    #[test]
    fn a_row_is_of_both_images() {
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let start = "int f(); template<class T> struct X{ static const int m; };\n\
                     template<class T> const int X<T>::m=f();\n";
        for standard in ["c++17", "c++20", "c++23"] {
            let image = |rest: &str| {
                let root = crate::case_scratch::Scratch::in_temp("slip-start-up-row").unwrap();
                let text = format!("{start}{rest}\n");
                let files = [("a.cpp", text.as_bytes())];
                let tree = slip_kiln::tree::Tree::new(&root, "tree", &files).unwrap();
                let observer = tree.observer("a.cpp", standard, &[]);
                let (_, answer) =
                    parse_observer_with(&observer, Phase::Map, 0, options(), |u| read(u, &rule))
                        .unwrap();
                answer.unwrap().unwrap()
            };
            let one = image("int a=f(); int b=f(); int c(){ return X<int>::m; }");
            let two = image("int a=f(); int c(){ return X<long>::m; }");
            for answer in [(one.clone(), two.clone()), (two, one)] {
                let unit =
                    Asked { observer: unit(b"/a.cpp"), answer: Ok(answer), timed_out: false };
                let row = row(unit, &mut Allowed::default(), &[]).unwrap();
                assert_eq!(row.variables, ["X<int>::m", "X<long>::m"].map(str::to_owned).into());
                assert_eq!(row.ordinary, 2);
            }
        }
    }

    /// A worker that wrote no answer, or a damaged one, gave none.
    #[test]
    fn an_answer_that_cannot_be_read_is_none() {
        let dir = crate::case_scratch::Scratch::in_temp("slip-start-up-answer").unwrap();
        let id = Digest([7; 32]);
        assert!(answer(&dir, &id).unwrap_err().starts_with("no answer: "));
        let mut e = Encoder::new();
        StartUp::default().encode(&mut e);
        fs::write(dir.join(id.to_string()), e.as_bytes()).unwrap();
        assert!(answer(&dir, &id).unwrap_err().starts_with("a damaged answer: "));
        StartUp::default().encode(&mut e);
        fs::write(dir.join(id.to_string()), e.as_bytes()).unwrap();
        assert_eq!(answer(&dir, &id), Ok(Default::default()));
        fs::write(dir.join(id.to_string()), [e.as_bytes(), b"x"].concat()).unwrap();
        assert!(answer(&dir, &id).unwrap_err().starts_with("a damaged answer: "));
    }

    /// `spec/landed/exec/WP-631.md`: the answer for the pre-image is that of
    /// the files the round-0 parse read, whether it is kept or not.
    #[test]
    fn a_file_that_changed_since_the_survey_has_no_answer() {
        for standard in ["c++17", "c++20", "c++23"] {
            let scratch = crate::case_scratch::Scratch::in_temp("slip-start-up-changed").unwrap();
            let text = b"int f(); int a=f();\n";
            let tree = slip_kiln::tree::Tree::new(&scratch, "tree", &[("a.cpp", text)]).unwrap();
            let observer = tree.observer("a.cpp", standard, &[]);
            let store = Store::open(&scratch.join("store"), Access::Exclusive).unwrap();
            let shard = crate::worker::map_observer(&observer, 0, true).unwrap();
            let plan = Digest([1; 32]);
            store.publish_shard(&plan, Phase::Map, 0, &observer.id, &shard.to_bytes()).unwrap();
            let rule = MigrateRule::parse("legacy", "acme").unwrap();
            let request = Request {
                store: &store,
                dir: &scratch,
                plan: &plan,
                overlay: &Digest([2; 32]),
                rule: &rule,
            };
            let main = tree.root().join("a.cpp");
            let changed = "a file of the pre-image changed since the round-0 survey";

            fs::write(&main, "int f(); int a=1;\n").unwrap();
            assert_eq!(before(&request, &observer).unwrap_err(), changed, "nothing is kept");
            fs::write(&main, text).unwrap();
            for from in ["a parse", "the store"] {
                let (answer, inputs) = before(&request, &observer).unwrap();
                let read = shard.inputs.clone().unwrap();
                assert_eq!((answer.ordinary(), inputs), (1, read), "{from}");
            }
            assert_eq!(fs::read_dir(store.root().join("start-up")).unwrap().count(), 1);
            fs::write(&main, "int f(); int a=1;\n").unwrap();
            assert_eq!(before(&request, &observer).unwrap_err(), changed, "it is kept");
        }
    }

    /// The option in the refusal is one that a shell passes on as the path.
    #[test]
    fn the_refusal_quotes_a_path_and_is_cut_after_fifty_units() {
        let rows = (0..52).map(|i| {
            let main = format!("/src/it's {i}.cpp");
            no_answer(main.as_bytes(), "e", false, &[]).unwrap()
        });
        let text = refusal(&report(rows, &[]));
        assert!(text.contains("--allow-startup-order '/src/it'\\''s 0.cpp'\n"), "{text}");
        assert_eq!(text.matches("--allow-startup-order").count(), SHOWN);
        assert!(text.contains("of 52 unit(s)") && text.ends_with("... and 2 more\n"), "{text}");
    }
}
