//! The publication gate for the start-up order of instantiated variables
//! (`spec/landed/migrate/WP-631.md`).
//!
//! It is a step of the publication, once per run on the final image: every
//! unit the edits reach is parsed again for what it starts, in both images.
//! No digest of these parses is stored or compared. The answer for the
//! pre-image is kept in the store. No round and no pin answers a finding:
//! the run ends with the list, or an operator accepts the units by path.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::Write;
use std::path::Path;

use slip_digest::map::with_input;
use slip_digest::start_up::{By, StartUp, Why, decides, start_up, why};
use slip_exec::store::Store;
use slip_exec::worker::PostImage;
use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::json::Value;
use slip_model::keys::RuleTable;
use slip_model::migrate::MigrateRule;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, End, FileRef, Observer, Overlay, Phase, Shard, Status};

use super::{json_obj, json_u64, path_covered_by, placement};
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
    /// The acceptance that covers it.
    accepted_by: Option<Vec<u8>>,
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
        fields.push(("accepted_by", self.accepted_by.as_deref().map_or(Value::Null, text)));
        json_obj(fields)
    }
}

fn text(path: &[u8]) -> Value {
    Value::Str(String::from_utf8_lossy(path).into_owned())
}

/// What the gate said of a run. `Default`: nothing was to be published, and
/// it did not run.
#[derive(Default)]
pub(super) struct Report {
    ran: bool,
    rows: Vec<Row>,
    allowed: Vec<Vec<u8>>,
    /// How many units were parsed again.
    parsed: u64,
    pub(super) peaks: WorkerPeaks,
}

impl Report {
    pub(super) fn not_run(allowed: Vec<Vec<u8>>) -> Report {
        Report { allowed, ..Report::default() }
    }

    fn open(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|r| r.accepted_by.is_none())
    }

    pub(super) fn refused(&self) -> bool {
        self.open().next().is_some()
    }

    /// The acceptances that cover no unit with the finding. Without a run
    /// nothing is known of them.
    fn unused(&self) -> impl Iterator<Item = &Vec<u8>> {
        self.allowed
            .iter()
            .filter(|a| self.ran && !self.rows.iter().any(|r| r.accepted_by.as_ref() == Some(a)))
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
        json_obj(vec![
            ("state", Value::Str(self.state().to_owned())),
            ("parsed", json_u64(self.parsed)),
            ("units", Value::Array(self.rows.iter().map(Row::json).collect())),
            ("allowed", Value::Array(self.allowed.iter().map(|p| text(p)).collect())),
            ("unused", Value::Array(self.unused().map(|p| text(p)).collect())),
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
            let _ = writeln!(err, "    to accept it: --allow-startup-order {}", quoted(&main));
        }
        if n > SHOWN {
            let _ = writeln!(err, "  ... and {} more", n - SHOWN);
        }
    }

    /// The accepted units and the unused acceptances.
    pub(super) fn write_accepted(&self, out: &mut dyn Write) {
        for row in &self.rows {
            if let Some(by) = &row.accepted_by {
                let _ = writeln!(
                    out,
                    "start-up order accepted by --allow-startup-order {}: {}: {}",
                    quoted(&String::from_utf8_lossy(by)),
                    String::from_utf8_lossy(&row.main),
                    row.detail()
                );
            }
        }
        for path in self.unused() {
            let _ = writeln!(
                out,
                "unused --allow-startup-order {}: no unit there has the finding",
                quoted(&String::from_utf8_lossy(path))
            );
        }
    }

    /// The end of the run's last line.
    pub(super) fn suffix(&self) -> String {
        if self.rows.is_empty() {
            return String::new();
        }
        let open = self.open().count();
        format!(", startup_order {open} unproven {} accepted", self.rows.len() - open)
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
    pub(super) allowed: Vec<Vec<u8>>,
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
    let timed_out: HashMap<Digest, bool> =
        summary.run.jobs.iter().map(|j| (j.observer, j.end == End::KilledTime)).collect();
    for (observer, outcome) in reached.iter().zip(&summary.outcomes) {
        let answer = if outcome.status == Status::Ok {
            answer(&dir, &observer.id)
        } else {
            Err(outcome.message.clone())
        };
        let timed_out = timed_out.get(&observer.id).copied().unwrap_or(false);
        report.rows.extend(row(observer, answer, timed_out, &report.allowed));
    }
    let _ = fs::remove_dir_all(dir);
    Ok(report)
}

/// The finding of a unit, when it has one, from the answers for its images or
/// from why there are none.
fn row(
    observer: &Observer,
    answer: Result<(StartUp, StartUp), String>,
    timed_out: bool,
    allowed: &[Vec<u8>],
) -> Option<Row> {
    let (cause, variables, ordinary, [undeclared, functions]) = match answer {
        Ok((pre, post)) => {
            let why = why(&pre, &post)?;
            let names = pre.instantiated().chain(post.instantiated()).map(str::to_owned);
            let ordinary = pre.ordinary().max(post.ordinary());
            let only = [By::Undeclared, By::Function].map(|by| decides(&pre, &post, by));
            (Cause::Unproven(why), names.collect(), ordinary, only)
        }
        Err(message) => (Cause::Undecided { timed_out, message }, BTreeSet::new(), 0, [false; 2]),
    };
    let main = observer.main.path.clone();
    let accepted_by = allowed.iter().find(|p| path_covered_by(&main, p)).cloned();
    Some(Row {
        observer: observer.id,
        main,
        cause,
        variables,
        ordinary,
        undeclared,
        functions,
        accepted_by,
    })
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

    fn report(rows: impl IntoIterator<Item = Row>, allowed: &[Vec<u8>]) -> Report {
        Report {
            ran: true,
            rows: rows.into_iter().collect(),
            allowed: allowed.to_vec(),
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
            let answer = || Err("some reason".to_owned());
            let r = report(row(&unit(b"/src/a.cpp"), answer(), timed_out, &[]), &[]);
            assert!(r.refused());
            let json = slip_model::json::write_compact(&r.json()).unwrap();
            assert!(json.contains("\"why\":\"undecided\""), "{json}");
            assert!(json.contains(&format!("\"second_parse\":\"{how}\"")), "{json}");
            assert!(json.contains("\"message\":\"some reason\""), "{json}");
            let text = refusal(&r);
            assert!(text.contains(&format!("undecided: {said}: some reason\n")), "{text}");
            assert!(text.contains("--allow-startup-order /src/a.cpp\n"), "{text}");

            let allowed = [b"/src".to_vec()];
            let r = report(row(&unit(b"/src/a.cpp"), answer(), timed_out, &allowed), &allowed);
            assert_eq!((r.refused(), r.state()), (false, "accepted"));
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
            row(&unit(main.as_bytes()), Err("e".to_owned()), false, &[]).unwrap()
        });
        let text = refusal(&report(rows, &[]));
        assert!(text.contains("--allow-startup-order '/src/it'\\''s 0.cpp'\n"), "{text}");
        assert_eq!(text.matches("--allow-startup-order").count(), SHOWN);
        assert!(text.contains("of 52 unit(s)") && text.ends_with("... and 2 more\n"), "{text}");
    }
}
