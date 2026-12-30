//! The command line (`spec/exec.md` §8): arguments to an [`Invocation`].
//! Pure: no file is read and nothing is printed.
//!
//! An option's value is the next argument, or follows `=` for a long option
//! (`--store=x`) and directly for `-j` (`-j4`). An option given twice is a
//! usage error unless it may repeat (`--db`, `--only`, `--root`, `--post`,
//! `--match`, `--name`). `--` ends the options. Paths and `--only` values are
//! byte strings. `--post-image`, `--key-fields`, `--fields`, `--strict-names`,
//! `--strict-strings`, `--strict-patterns`, `--closed-world` and
//! `--members-only` are the options without a value.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

use super::emitted::Compilers;

/// The usage text (§8), printed by `--help` and after a usage error. `__worker` and
/// `__panic` are not listed.
pub const USAGE: &str = "\
usage: slip plan [--closed-world] --db [<name>=]<compile_commands.json>...  [--store <dir>] [-j <n>]
       slip parse (--plan <id or file> | --db [<name>=]<compile_commands.json>...)
                  [--owned <path>]... [--readonly <path>]... [--rebuilt <path>]...
                  [--store <dir>] [-j <n>] [--only <substring>]... [--limit <n>]
                  [--memory <size>] [--observer-memory <size>] [--observer-timeout <seconds>]
                  [--estimate-base <size>] [--estimate-per-byte <n>]
                  [--worker-jobs <n>] [--worker-stack <size>]
       slip verify --plan <id or file> [--round <n>] [--declared <file>]
                  [[--root <dir>]... [--post <dir>]... | --overlay <id>] [--findings <n>] [--locate <n>] [--report <file>]
                  [--strict-names] [--strict-strings] [--strict-patterns] [--store <dir>] [-j <n>] [--only <substring>]... [--limit <n>]
                  [--memory <size>] [--observer-memory <size>] [--observer-timeout <seconds>]
                  [--estimate-base <size>] [--estimate-per-byte <n>]
                  [--worker-jobs <n>] [--worker-stack <size>]
       slip declare --plan <id or file> --from <file> --out <file>
                  [--owned <path>]... [--readonly <path>]... [--rebuilt <path>]...
                  [--existing-list <file>] [--members-only] [-j <n>]
                  [[--root <dir>]... [--post <dir>]... | --overlay <id>] [--store <dir>] [--only <substring>]... [--limit <n>]
       slip units --plan <id or file> [--post-image] [--key-fields | --fields] [--root <dir>]... [--post <dir>]...
                  [--store <dir>] [--only <substring>]... [--limit <n>] [--match <substring>]...
                  [--name <target>]...
       slip units --plan <id> --fields --diff <KeyId> --round <verify round>
                  [--store <dir>] [--observer <id> | --only <substring>... [--limit <n>]]
       slip map   (--plan <id or file> | --db [<name>=]<compile_commands.json>...)
                  (--from <qualified name> --to <identifier> [--kind function|variable|class|namespace]
                   [--free-in <qualified namespace>]... [--dependent offer|refuse|leave] (default: offer)
                   | --transform <file.cpp> [--transform-arg <option>]... [--indivisible])
                  --owned <path>... [--readonly <path>]... [--rebuilt <path>]...
                  [the store, selection, memory, timeout and worker options of parse]
       slip rename --from <qualified name> --to <identifier> [--kind function|variable|class|namespace]
                  [--free-in <qualified namespace>]... [--dependent offer|refuse|leave] (default: offer)
                  (--plan <id or file> | --db [<name>=]<compile_commands.json>...)
                  --owned <path>... [--readonly <path>]... [--rebuilt <path>]...
                  [--write | --patch <file>] [--candidate-patch <file>] [--relative-to <dir>]
                  [--report <file>]
                  [[--allow-residue] [--write-unjudged] | --strict-residue] [--allow-unparsed]
                  [--allow-partial] [--allow-errors] [--residue-ext <list>] [--findings <n>]
                  [--locate <n>] [--quiet]
                  [the store, selection, memory, timeout and worker options of parse]
       slip rename --renames <file> [--free-in <qualified namespace>]...
                  [the options of rename above, without --from, --to and --kind]
                  several renames in one run: one map, one image, one judgment; all are written or
                  none. A line is `rename <qualified name> <identifier> [function|variable|class]`,
                  a `#` comment or empty. Every name is as in the source before the run. Refused
                  before any work: two lines with one old name or one new identifier, and a new
                  identifier that is the last part of an old name. Namespaces are not taken.
       slip reduce --plan <id or file> --round <n> [--store <dir>] [-j <n>]
       slip check --plan <id or file> --round <n> --edits <id or file> [--declared <id or file>]
                  [--report <file>] [--allow-unparsed] [--residue-ext <list>]
                  [--candidate-patch <file> [--relative-to <dir>]] [--findings <n>] [--locate <n>]
                  [the store, selection, memory, timeout and worker options of parse]
       slip apply --result <id> (--write | --patch <file>) [--relative-to <dir>]
                  [--allow-residue] [--allow-partial] [--allow-errors] [--store <dir>]
       slip apply --recover [--store <dir>]
       slip migrate survey (--plan <id or file> | --db [<name>=]<compile_commands.json>...)
                  --from <namespace> --to <namespace>
                  --owned <path>... [--readonly <path>]... [--rebuilt <path>]...
                  [--unlisted-readonly]
                  [--steps <file>] [--format text|json] [--relative-to <dir>]
                  [the store, selection, memory, timeout and worker options of parse]
       slip census start-up --db [<name>=]<compile_commands.json>... --out <dir>
                  [the selection, memory, timeout and worker options of parse]
       slip dump  <file>
       slip resource --write <dir>
       slip toolchain [--json]
       slip --version
       slip --help
<size> is a decimal number with an optional suffix K, M, G or T (powers of 1024).
exit status: 0 done, 1 findings, 2 usage error, 3 input error,
             4 incomplete, or a migration is published with commands that were not compiled,
             5 a migration is published with a reader that is not confirmed, 70 internal error
";

/// The store when `--store` is not given (§2).
pub const DEFAULT_STORE: &str = ".slip";

/// `--worker-jobs` by default (§5.2).
pub const DEFAULT_WORKER_JOBS: u64 = 1;

/// `--worker-jobs` by default for `map --transform` (§5.2, WP-092 rule 3):
/// each worker compiles the transform once, for its first job, so a worker
/// that serves one job pays the whole compile. Provisional until WP-093
/// has measured compile time per worker and memory growth across jobs.
pub const DEFAULT_SCRIPT_WORKER_JOBS: u64 = 16;

/// `--worker-stack` by default (§5.2): 1 GiB.
pub const DEFAULT_WORKER_STACK: u64 = 1 << 30;

/// `--findings` by default: the findings a verdict keeps (`spec/verify.md`
/// §5, `limit`).
pub const DEFAULT_FINDINGS: u64 = 64;

/// `--locate` by default: the findings that are named and localised
/// (`spec/verify.md` §5, §6.1).
pub const DEFAULT_LOCATE: u64 = 16;

/// `--max-rounds` default for hidden `slip migrate run` (`docs/wp/WP-272.md`).
pub const DEFAULT_MIGRATE_MAX_ROUNDS: u64 = 4;
pub const DEFAULT_MIGRATE_JUDGE_ROUNDS: u64 = 4;
/// `--look-past` (WP-950).
const DEFAULT_LOOK_PAST: u64 = 2;

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invocation {
    /// `slip --version`.
    Version,
    /// `slip --help` or `slip -h`: the usage text on standard output.
    Help,
    Plan(PlanArgs),
    Parse(ParseArgs),
    Dump {
        file: PathBuf,
    },
    /// `slip resource --write <dir>` (§8.10): the embedded resource files
    /// written under `dir`.
    Resource {
        write: PathBuf,
    },
    /// `slip toolchain [--json]` (§8.15, WP-257): prints Kiln's resolved host
    /// toolchain.
    Toolchain {
        json: bool,
    },
    /// `slip verify` (§8.7).
    Verify(VerifyArgs),
    /// `slip declare` (§8.8).
    Declare(DeclareArgs),
    /// `slip units` (§8.9).
    Units(UnitsArgs),
    /// `slip map` (§8.11).
    Map(MapArgs),
    /// `slip rename` (§8.11).
    Rename(RenameArgs),
    /// `slip reduce` (§8.12).
    Reduce(ReduceArgs),
    /// `slip check` (§8.13).
    Check(CheckArgs),
    /// `slip apply` (§8.14).
    Apply(ApplyArgs),
    /// `slip census start-up` (`spec/landed/exec/WP-651.md`).
    Census(CensusArgs),
    /// `slip migrate survey` (`09` §3.1, `spec/migrate.md` §10, WP-192).
    MigrateSurvey(MigrateSurveyArgs),
    /// Hidden harness-only `slip migrate run` (`docs/wp/WP-272.md`, `spec/migrate.md` §9 N-D2).
    MigrateRun(MigrateRunArgs),
    /// The hidden `slip __worker` (§8.4).
    Worker(WorkerArgs),
    /// The hidden `slip __panic`: panics on purpose, for the test of exit
    /// status 70 (§8.5).
    Panic,
}

/// One `--db` value: `[<name>=]<path>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Db {
    /// The configuration name, when the value has one.
    pub name: Option<String>,
    pub path: PathBuf,
}

/// `slip plan`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanArgs {
    pub closed_world: bool,
    /// At least one; several are all named, with distinct names.
    pub dbs: Vec<Db>,
    pub store: PathBuf,
    /// `-j`: at least 1.
    pub jobs: Option<usize>,
}

/// Where `parse` gets its plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanSource {
    /// `--plan <id prefix or file>`, as given.
    Plan(OsString),
    /// `--db …`, with the rules of [`PlanArgs::dbs`].
    Db(Vec<Db>),
}

/// `slip parse`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseArgs {
    pub source: PlanSource,
    /// `--owned`, `--readonly` and `--rebuilt` (WP-172): the run's files, as
    /// given (made real paths by the command); `--readonly` and `--rebuilt`
    /// only with `--owned`.
    pub owned: Vec<PathBuf>,
    pub readonly: Vec<PathBuf>,
    pub rebuilt: Vec<PathBuf>,
    pub run: RunArgs,
}

/// `slip census start-up` (`spec/landed/exec/WP-651.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CensusArgs {
    /// `--db …`, with the rules of [`PlanArgs::dbs`].
    pub dbs: Vec<Db>,
    /// `--out`: the one directory the command writes in.
    pub out: PathBuf,
    /// Its store is in [`CensusArgs::out`].
    pub run: RunArgs,
}

/// The options `parse` and `verify` share (§8.2, §8.7): the store, the
/// selection, memory admission, the timeout and the workers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunArgs {
    pub store: PathBuf,
    pub jobs: Option<usize>,
    /// `--only`, in the order given (byte strings).
    pub only: Vec<Vec<u8>>,
    pub limit: Option<u64>,
    /// `--memory`: 0 disables admission.
    pub memory: Option<u64>,
    pub observer_memory: Option<u64>,
    /// `--observer-timeout`, seconds: 0 disables it.
    pub observer_timeout: Option<u64>,
    pub estimate_base: Option<u64>,
    pub estimate_per_byte: Option<u64>,
    /// `--worker-jobs`: at least 1.
    pub worker_jobs: u64,
    /// `--worker-stack`, bytes: at least 1.
    pub worker_stack: u64,
    /// The namespaces of a migration that compares what compilers write: its
    /// workers keep the front end's symbols (WP-713). No option of a command
    /// line.
    pub symbols: Option<(String, String)>,
    /// The file that says whose names these are (`crate::symbols::Compilers`),
    /// once the run has looked the compilers up. No option of a command line.
    pub symbols_compilers: Option<PathBuf>,
    /// Whether the workers see the trial switch of WP-827: only those of a
    /// `migrate run --judged-control` do. No option of its own.
    pub trial_friend_lines: bool,
}

/// `slip verify` (§8.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyArgs {
    /// `--plan <id prefix or file>`, as given.
    pub plan: OsString,
    /// `--round` (default 0).
    pub round: u64,
    /// `--declared <file>`: a `DECL` container.
    pub declared: Option<PathBuf>,
    pub image: ImageArgs,
    /// `--overlay <id>`: an `OVLY` content id in the store (mutually exclusive
    /// with `--root`/`--post`).
    pub overlay: Option<slip_model::Digest>,
    /// `--findings` (default [`DEFAULT_FINDINGS`]).
    pub findings: u64,
    /// `--locate` (default [`DEFAULT_LOCATE`]).
    pub locate: u64,
    /// `--report <file>`: where the JSON report is written.
    pub report: Option<PathBuf>,
    /// `--strict-names`: the names notes are findings (`spec/verify.md`
    /// §7.1).
    pub strict_names: bool,
    /// `--strict-strings`: stringised-argument notes are findings of kind
    /// `strings_changed` (`spec/verify.md` §7.1, WP-188).
    pub strict_strings: bool,
    /// Use the open-world pattern comparison and outcome rules.
    pub strict_patterns: bool,
    /// Harness-only file containing one selected observer id per line.
    pub harness_selection: Option<PathBuf>,
    pub run: RunArgs,
}

/// `slip declare` (§8.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclareArgs {
    pub plan: OsString,
    /// `--from`: the text of `spec/verify.md` §2.3.
    pub from: PathBuf,
    /// `--out`: the `DECL` container written.
    pub out: PathBuf,
    /// `--owned`, `--readonly` and `--rebuilt` (WP-118): the run's files,
    /// as given (made real paths by the command); `--readonly` and
    /// `--rebuilt` only with `--owned`.
    pub owned: Vec<PathBuf>,
    pub readonly: Vec<PathBuf>,
    pub rebuilt: Vec<PathBuf>,
    /// `--existing-list <file>` (WP-172): review list written beside the file
    /// and renamed; requires an `enumerate` line.
    pub existing_list: Option<PathBuf>,
    /// `--members-only` (WP-172): do not list namespaces whole when
    /// enumerating; requires an `enumerate` line.
    pub members_only: bool,
    /// `-j <n>` (WP-172): thread cap for reading shards and owned lists.
    pub jobs: Option<usize>,
    pub image: ImageArgs,
    /// `--overlay <id>`: an `OVLY` content id in the store (mutually exclusive
    /// with `--root`/`--post`).
    pub overlay: Option<slip_model::Digest>,
    pub store: PathBuf,
    pub only: Vec<Vec<u8>>,
    pub limit: Option<u64>,
}

/// The store-bound field comparison of §8.9.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitDiff {
    pub round: u64,
    pub key: slip_model::Digest,
    pub observer: Option<slip_model::Digest>,
}

/// `slip units` (§8.9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitsArgs {
    /// The verify round and unit key to replay, optionally by exact observer.
    pub diff: Option<UnitDiff>,
    pub plan: OsString,
    /// `--post-image`: the post-image's records instead of the pre-image's.
    pub post_image: bool,
    /// `--key-fields`: each line also gives the parent and the name of the
    /// unit's `Key` (§8.9).
    pub key_fields: bool,
    pub image: ImageArgs,
    pub store: PathBuf,
    pub only: Vec<Vec<u8>>,
    pub limit: Option<u64>,
    /// `--match`, in the order given (byte strings).
    pub matches: Vec<Vec<u8>>,
    /// `--fields` (`224r` §2): each line the tab-separated fields of §8.9.
    pub fields: bool,
    /// `--name`, in the order given (byte strings): only the units a policy
    /// name target of that text binds (`224r` §1.3 step 3, §5).
    pub names: Vec<Vec<u8>>,
}

/// `slip reduce` (§8.12, `spec/edits.md` §10.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReduceArgs {
    /// `--plan <id prefix or file>`: always [`PlanSource::Plan`].
    pub plan: PlanSource,
    /// `--round`, required.
    pub round: u64,
    /// `--store`; `None`: [`DEFAULT_STORE`].
    pub store: Option<PathBuf>,
    /// `-j`: at least 1.
    pub jobs: Option<usize>,
}

/// The transform `slip map` runs (`spec/edits.md` §10.1 step 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapTransform {
    /// `--from`, `--to`, `--kind`: a native rename, as given (checked
    /// against §3 by the command, before the store is opened).
    Rename(RenameTarget),
    /// `--transform <file>`, `--transform-arg`…, `--indivisible`: a script
    /// (`docs/wp/WP-092.md`).
    Script { file: PathBuf, options: Vec<OsString>, indivisible: bool },
}

/// `--from`, `--to` and `--kind` of `map` and `rename`, as given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameTarget {
    pub from: OsString,
    pub to: OsString,
    /// `--kind function|variable|class|namespace`; `None`: any of the first three.
    pub kind: Option<slip_model::transform::TargetKind>,
    /// Each `--free-in`, as given (`spec/edits.md` §9.5; WP-943).
    pub free_in: Vec<OsString>,
}

/// What `slip rename` renames, as given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameInput {
    One(RenameTarget),
    /// `--renames <file>` (`spec/landed/edits/WP-1005.md`), with each
    /// `--free-in`, for every line.
    File {
        file: PathBuf,
        free_in: Vec<OsString>,
    },
}

/// `slip map` (§8.11, `spec/edits.md` §10.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapArgs {
    pub source: PlanSource,
    pub transform: MapTransform,
    /// `--owned` (at least one) and `--readonly`.
    pub options: TransformOptions,
    pub run: RunArgs,
}

/// `slip rename` (§8.11, `spec/edits.md` §10.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameArgs {
    pub source: PlanSource,
    pub target: RenameInput,
    /// `--write` or `--patch <file>`; `None`: nothing outside the store.
    pub output: Option<ApplyAction>,
    /// `--candidate-patch <file>` (`spec/edits.md` §8.6): the patch of the
    /// edit set whatever the result, marked as a candidate.
    pub candidate_patch: Option<PathBuf>,
    pub report: Option<PathBuf>,
    pub findings: u64,
    pub locate: u64,
    /// `--owned` (at least one), `--readonly`, the `--allow-*` options,
    /// `--relative-to`, `--residue-ext`.
    pub options: TransformOptions,
    /// `--quiet`: nothing on standard error of how far the command is (WP-1009).
    pub quiet: bool,
    pub run: RunArgs,
}

/// `slip check` (§8.13, `spec/edits.md` §10.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckArgs {
    pub plan: OsString,
    pub round: u64,
    /// `--edits <id or file>`, as given.
    pub edits: OsString,
    /// `--declared <id or file>`, as given.
    pub declared: Option<OsString>,
    /// `--candidate-patch <file>` (`spec/edits.md` §8.6): the patch of the
    /// edit set whatever the result, marked as a candidate.
    pub candidate_patch: Option<PathBuf>,
    pub report: Option<PathBuf>,
    pub findings: u64,
    pub locate: u64,
    /// `--allow-unparsed`, `--residue-ext`, `--relative-to` (with
    /// `--candidate-patch` only).
    pub options: TransformOptions,
    pub run: RunArgs,
}

/// What `slip apply` does (§8.14).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyAction {
    /// `--write`: the working tree (`spec/edits.md` §7.3).
    Write,
    /// `--patch <file>`: the unified patch (§7.2).
    Patch(PathBuf),
    /// `--recover`: finishes an unfinished write (§7.3).
    Recover,
}

/// `slip apply` (§8.14).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyArgs {
    /// `--result <id>`: 4 to 64 hexadecimal digits, lower-cased; `None`
    /// exactly for [`ApplyAction::Recover`].
    pub result: Option<String>,
    pub action: ApplyAction,
    pub relative_to: Option<PathBuf>,
    pub allow_residue: bool,
    pub allow_partial: bool,
    pub allow_errors: bool,
    /// `--store`; `None`: [`DEFAULT_STORE`].
    pub store: Option<PathBuf>,
}

/// The options the commands of a transform share (§8, `spec/edits.md`
/// §10), parsed in one place: `apply` uses some, and `map`, `rename` and
/// `check` (`docs/wp/WP-076.md`) the others. Each is as given; what a
/// command does not accept its parser refuses before this is made.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[allow(clippy::struct_excessive_bools, reason = "one per option of the command line")]
pub struct TransformOptions {
    /// `--owned`, `--readonly`, `--rebuilt` (WP-118), as given (made real
    /// paths by the command).
    pub owned: Vec<PathBuf>,
    pub readonly: Vec<PathBuf>,
    pub rebuilt: Vec<PathBuf>,
    pub allow_residue: bool,
    /// `rename`'s `--strict-residue` (`spec/edits.md` §8.4, WP-947).
    pub strict_residue: bool,
    /// `rename`'s `--write-unjudged` (`spec/edits.md` §8.4, WP-962).
    pub write_unjudged: bool,
    pub allow_unparsed: bool,
    pub allow_partial: bool,
    pub allow_errors: bool,
    pub relative_to: Option<PathBuf>,
    /// `--residue-ext <list>`: split at commas, no entry empty.
    pub residue_ext: Option<Vec<Vec<u8>>>,
    /// `--round` (may be 0).
    pub round: Option<u64>,
    /// `--edits <id or file>`, `--declared <id or file>`, as given.
    pub edits: Option<OsString>,
    pub declared: Option<OsString>,
    /// `--result <id>`: 4 to 64 hexadecimal digits, lower-cased.
    pub result: Option<String>,
    /// `--dependent offer|refuse|leave` (`spec/edits.md` §10.1): the rename
    /// request's `dependent`; `None`, not given (the request's default,
    /// `offer`). `map` (with `--from` and `--to`, not `--transform`) and
    /// `rename` accept it; `check`, `reduce` and `apply` refuse it as an
    /// option not theirs.
    pub dependent: Option<slip_model::transform::Dependent>,
}

/// The value of `--dependent` (`spec/edits.md` §10.1): `offer`, `refuse` or
/// `leave`.
///
/// # Errors
///
/// Any other value, as the usage error the command prints.
pub fn parse_dependent(value: &OsStr) -> Result<slip_model::transform::Dependent, UsageError> {
    match value.to_str().and_then(slip_model::transform::Dependent::from_name) {
        Some(d) => Ok(d),
        None => usage(format!(
            "`--dependent`: `{}` is not `offer`, `refuse` or `leave`",
            value.to_string_lossy()
        )),
    }
}

/// Output format of `slip migrate survey` (`09` §11.1, WP-192).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SurveyFormat {
    #[default]
    Text,
    Json,
}

/// `slip migrate survey` (`09` §3.1, `spec/migrate.md` §10, WP-192).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrateSurveyArgs {
    pub source: PlanSource,
    pub from: OsString,
    pub to: OsString,
    pub owned: Vec<PathBuf>,
    pub readonly: Vec<PathBuf>,
    pub rebuilt: Vec<PathBuf>,
    /// OWN-G2: restore the old read-only default for unlisted files that declare
    /// an entity under `--from` (instead of failing with an input error).
    pub unlisted_readonly: bool,
    pub policy: Option<PathBuf>,
    pub format: SurveyFormat,
    pub relative_to: Option<PathBuf>,
    pub run: RunArgs,
}

/// `--spelling-query`: what is done with the spellings that the front end gives for
/// the names that an image refutes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpellingQuery {
    #[default]
    Off,
    /// They are stored and counted (WP-985).
    Ask,
    /// The judged control proposes them too (WP-987).
    Use,
}

impl SpellingQuery {
    pub fn asks(self) -> bool {
        self != Self::Off
    }

    pub fn uses(self) -> bool {
        self == Self::Use
    }
}

/// What `migrate run --outcome-digest` asks the front end's digest for
/// (`spec/landed/migrate/WP-953.md`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DigestUse {
    /// Nothing: no digest is made.
    #[default]
    Off,
    /// A reader whose digest is equal is accepted, any other one goes on to the
    /// comparison of the compiled code.
    First,
    /// A reader whose digest is not equal is refused. No compiler decides.
    Only,
}

/// Hidden harness-only `slip migrate run` (`docs/wp/WP-272.md`, `spec/migrate.md` §9 N-D2).
/// Never accepts `--write`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "independent harness switches")]
pub struct MigrateRunArgs {
    pub source: PlanSource,
    pub closed_world: bool,
    pub placement_assumptions: bool,
    /// `--assert-flatten-i4`: assert Invariant I4 (`spec/edits.md` §8, M4) on
    /// the run's accepted edit set against its built overlay.
    pub assert_flatten_i4: bool,
    pub from: OsString,
    pub to: OsString,
    pub owned: Vec<PathBuf>,
    pub readonly: Vec<PathBuf>,
    pub rebuilt: Vec<PathBuf>,
    pub unobserved: Vec<PathBuf>,
    pub unlisted_readonly: bool,
    pub policy: Option<PathBuf>,
    pub max_rounds: u64,
    /// `--max-pins`: stop with `max_pins` before the pins in force pass it (design
    /// 09 §11.3; WP-295). Absent, the harness measures past the budget.
    pub max_pins: Option<u64>,
    /// An explicit budget, including zero, bounds residue before any reader withdrawal.
    pub residue_budget: Option<u64>,
    /// Total post-image judge pass limit. Zero uses C-plan only.
    pub passes: u64,
    pub judge_rounds: u64,
    pub site_ladders: bool,
    pub judged_control: bool,
    /// `--back-out`: after a rejected search units stay and the run plans again.
    /// Without it one plan is searched and a rejection ends the run (WP-942).
    /// For comparisons, so no usage text names it.
    pub back_out: bool,
    /// `--look-past`: how many more plans a judged run makes to see what its
    /// collisions of declarations hide (WP-950). None of them is published.
    pub look_past: u64,
    /// `--compiler`, `--allow-not-compiled` and `--allow-not-asked` (WP-713).
    pub(crate) compilers: Compilers,
    /// `--records-only`: what is emitted is not compared (WP-794).
    pub records_only: bool,
    /// `--hold-unseen-rows`: a row that differs holds the reader unless the
    /// front end's record says that the reader compiles its place (WP-799).
    pub hold_unseen_rows: bool,
    /// `--outcome-digest`: whether the front end's digest of what a reader
    /// resolves to is asked before its compiler (WP-953).
    pub outcome_digest: DigestUse,
    /// `--spelling-query`: whether the front end says, for each name that an image
    /// refutes, which spellings reach the wanted declaration (WP-985).
    pub spelling_query: SpellingQuery,
    /// `--cross-check-compiled`: the compiler is asked about every reader that
    /// it would be asked about without a digest, and another answer ends the run.
    pub cross_check_compiled: bool,
    /// `--publish-unconfirmed`: one reader each (WP-713).
    pub(crate) unconfirmed: Vec<Vec<u8>>,
    pub no_old_spelling_aliases: bool,
    pub patch: Option<PathBuf>,
    pub vfs: Option<PathBuf>,
    pub declared: Option<PathBuf>,
    pub rounds_dir: Option<PathBuf>,
    pub summary: Option<PathBuf>,
    pub relative_to: Option<PathBuf>,
    /// `--quiet` and `-v`: nothing, or also the details, of what the run says of
    /// itself on standard error (WP-1009).
    pub quiet: bool,
    pub verbose: bool,
    pub run: RunArgs,
}

/// `slip __worker` (§8.4).
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "one per option of the command line")]
pub struct WorkerArgs {
    pub closed_world: bool,
    /// `--closed-world-declared`: the plan declares its closed world,
    /// whichever observers the verify phase selected (WP-242).
    pub closed_world_declared: bool,
    /// `--rename-request`: `Params::rename_request` of every verify job.
    pub rename_request: bool,
    pub worker_jobs: u64,
    pub worker_stack: u64,
    /// `--findings`: `limit` of every verify job the worker serves.
    pub findings: u64,
    /// `--locate`: `locate` of every verify job the worker serves.
    pub locate: u64,
    /// `--survey-from` / `--survey-to`: round-0 survey migration rule (WP-192).
    pub survey_from: Option<String>,
    pub survey_to: Option<String>,
    /// The round-0 survey also records the unruled pre-image keys for DECL.
    pub survey_cover_records: bool,
    /// `--migrate-basis` / `--migrate-transform`: hidden harness-only round >= 1
    /// migration planning parameters (`docs/wp/WP-272.md`, N-D2).
    pub migrate_basis: Option<slip_model::Digest>,
    pub migrate_transform: Option<slip_model::Digest>,
    /// `--migrate-sites-dir`: scratch directory for per-observer requalify site
    /// proposals aggregated by `ContestTally` (`docs/wp/WP-272.md`).
    pub migrate_sites_dir: Option<PathBuf>,
    pub migrate_judge_sites: bool,
    pub migrate_physical: bool,
    /// `--migrate-judged`: the plan is for the judged search.
    pub migrate_judged: bool,
    /// `--migrate-census`: the worker also writes its refusal chains
    /// (`<observer>.chains` in the sites directory; `spec/harness.md` §6.6).
    pub migrate_census: bool,
    /// Scratch directory for D-1 post-parse physical diagnostic points.
    pub verify_diagnostics_dir: Option<PathBuf>,
    /// Collect written error sites and instantiation frames, including on stopped readers.
    pub verify_ladders: bool,
    /// Compare the front end's outcome digests of each reader (WP-953).
    pub outcome_digest: bool,
    /// `--verify-spelling-query`, and `--verify-spelling-ranges` for `use`:
    /// `Params::spelling_query` of every verify job.
    pub spelling_query: SpellingQuery,
    pub migrate_pre: bool,
    /// `--symbols-from`, `--symbols-to`: [`RunArgs::symbols`].
    pub symbols: Option<(String, String)>,
    /// `--symbols-compilers`: [`RunArgs::symbols_compilers`].
    pub symbols_compilers: Option<PathBuf>,
    /// `--start-up-census`: every map job writes what its unit starts to
    /// this directory, and nothing else (`spec/landed/exec/WP-651.md`).
    pub start_up_census: Option<PathBuf>,
    /// `--migrate-reread`: every map job reads the definition sets of its reader
    /// again, as this directory asks (`spec/landed/migrate/WP-1008.md`).
    pub migrate_reread: Option<PathBuf>,
}

/// The post-image of the command line (`--root`, `--post`; §8.7): the
/// directories as given, `roots[i]` mapped to `posts[i]`. Equal lengths.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImageArgs {
    pub roots: Vec<PathBuf>,
    pub posts: Vec<PathBuf>,
}

/// A usage error (§8.5 status 2): the one line, without the `slip: `
/// prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError(pub String);

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UsageError {}

fn usage<T>(message: impl Into<String>) -> Result<T, UsageError> {
    Err(UsageError(message.into()))
}

/// `<size>` (§8): decimal digits with an optional suffix `K`, `M`, `G` or
/// `T` (powers of 1024). `None` if malformed or above `u64::MAX`.
pub fn parse_size(text: &str) -> Option<u64> {
    let (digits, shift) = match text.as_bytes().last()? {
        b'K' => (&text[..text.len() - 1], 10),
        b'M' => (&text[..text.len() - 1], 20),
        b'G' => (&text[..text.len() - 1], 30),
        b'T' => (&text[..text.len() - 1], 40),
        _ => (text, 0),
    };
    parse_number(digits)?.checked_mul(1u64 << shift)
}

/// Decimal digits only (no sign, no white space), at most `u64::MAX`.
fn parse_number(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Parses the arguments after `argv[0]`.
pub fn parse(args: &[OsString]) -> Result<Invocation, UsageError> {
    let Some((command, rest)) = args.split_first() else {
        return usage("no command given");
    };
    match command.to_str() {
        Some("--version") if rest.is_empty() => Ok(Invocation::Version),
        Some("--version") => usage("`--version` takes no arguments"),
        Some("--help" | "-h") if rest.is_empty() => Ok(Invocation::Help),
        Some("--help" | "-h") => usage("`--help` takes no arguments"),
        Some("plan") => parse_plan(rest),
        Some("parse") => parse_parse(rest),
        Some("verify") => parse_verify(rest),
        Some("declare") => parse_declare(rest),
        Some("units") => parse_units(rest),
        Some("map") => parse_map(rest),
        Some("rename") => parse_rename(rest),
        Some("reduce") => parse_reduce(rest),
        Some("check") => parse_check(rest),
        Some("apply") => parse_apply(rest),
        Some("census") => parse_census(rest),
        Some("migrate") => parse_migrate(rest),
        Some("dump") => parse_dump(rest),
        Some("resource") => parse_resource(rest),
        Some("toolchain") => parse_toolchain(rest),
        Some("__worker") => parse_worker(rest),
        Some("__panic") if rest.is_empty() => Ok(Invocation::Panic),
        _ => usage(format!("unknown command `{}`", command.to_string_lossy())),
    }
}

// ----- the scanner ------------------------------------------------------------

/// The options of §8 that take no value.
const FLAGS: &[&str] = &[
    "--post-image",
    "--key-fields",
    "--fields",
    "--strict-names",
    "--strict-strings",
    "--strict-patterns",
    "--closed-world",
    "--closed-world-declared",
    "--rename-request",
    "--placement-assumptions",
    "--no-old-spelling-aliases",
    "--assert-flatten-i4",
    "--site-ladders",
    "--judged-control",
    "--back-out",
    "--records-only",
    "--hold-unseen-rows",
    "--cross-check-compiled",
    "--members-only",
    "--json",
    "--unlisted-readonly",
    "--quiet",
    "-v",
];

/// The options of the commands of a transform that take no value (§8):
/// `--write` is one here, where `resource --write` takes a directory.
const TRANSFORM_FLAGS: &[&str] = &[
    "--write",
    "--recover",
    "--allow-residue",
    "--strict-residue",
    "--write-unjudged",
    "--allow-unparsed",
    "--allow-partial",
    "--allow-errors",
    "--indivisible",
    "--quiet",
];

/// One element of the command line after the command.
enum Item<'a> {
    /// An option and its value (every option of §8 but [`FLAGS`] takes one).
    Option { name: &'static str, value: &'a OsStr, joined: Option<OsString> },
    /// An option of [`FLAGS`].
    Flag(&'static str),
    /// An argument that is not an option.
    Positional(&'a OsStr),
}

/// Splits the arguments into options with their values and positionals.
/// `options` are the names this command accepts (`-j` included where it
/// is accepted).
fn scan<'a>(args: &'a [OsString], options: &[&'static str]) -> Result<Vec<Item<'a>>, UsageError> {
    scan_with(args, options, FLAGS)
}

/// [`scan`], with `flags` the options that take no value.
fn scan_with<'a>(
    args: &'a [OsString],
    options: &[&'static str],
    flags: &[&str],
) -> Result<Vec<Item<'a>>, UsageError> {
    let mut items = Vec::new();
    let mut i = 0;
    let mut options_ended = false;
    while i < args.len() {
        let arg = &args[i];
        i += 1;
        let bytes: &[u8] = &os_bytes(arg);
        if options_ended || bytes.first() != Some(&b'-') || bytes == b"-" {
            items.push(Item::Positional(arg));
            continue;
        }
        if bytes == b"--" {
            options_ended = true;
            continue;
        }
        // `-j4`, `-j 4`.
        if options.contains(&"-j") && bytes.starts_with(b"-j") && !bytes.starts_with(b"--") {
            if bytes.len() > 2 {
                let value = os_from_bytes(&bytes[2..]);
                items.push(Item::Option { name: "-j", value: arg, joined: Some(value) });
            } else {
                let Some(value) = args.get(i) else { return usage("`-j` needs a value") };
                i += 1;
                items.push(Item::Option { name: "-j", value, joined: None });
            }
            continue;
        }
        // `--name=value`, `--name value`.
        let (name_bytes, joined) = match bytes.iter().position(|&b| b == b'=') {
            Some(eq) if bytes.starts_with(b"--") => {
                (&bytes[..eq], Some(os_from_bytes(&bytes[eq + 1..])))
            }
            _ => (bytes, None),
        };
        let Some(&name) = options.iter().find(|o| o.as_bytes() == name_bytes && **o != "-j") else {
            return usage(format!("unknown option `{}`", arg.to_string_lossy()));
        };
        if flags.contains(&name) {
            if joined.is_some() {
                return usage(format!("`{name}` takes no value"));
            }
            items.push(Item::Flag(name));
        } else if joined.is_some() {
            items.push(Item::Option { name, value: arg, joined });
        } else {
            let Some(value) = args.get(i) else { return usage(format!("`{name}` needs a value")) };
            i += 1;
            items.push(Item::Option { name, value, joined: None });
        }
    }
    Ok(items)
}

impl Item<'_> {
    fn value(&self) -> OsString {
        match self {
            Item::Option { joined: Some(v), .. } => v.clone(),
            Item::Option { value, .. } | Item::Positional(value) => (*value).to_owned(),
            Item::Flag(_) => OsString::new(),
        }
    }
}

/// Collects option values, refusing a single option given twice.
#[derive(Default)]
struct Values {
    seen: Vec<(&'static str, OsString)>,
}

impl Values {
    fn push(
        &mut self,
        name: &'static str,
        value: OsString,
        repeats: bool,
    ) -> Result<(), UsageError> {
        if !repeats && self.seen.iter().any(|(n, _)| *n == name) {
            return usage(format!("`{name}` is given more than once"));
        }
        self.seen.push((name, value));
        Ok(())
    }

    fn all(&self, name: &str) -> impl Iterator<Item = &OsString> {
        self.seen.iter().filter(move |(n, _)| *n == name).map(|(_, v)| v)
    }

    fn one(&self, name: &str) -> Option<&OsString> {
        self.all(name).next()
    }

    fn number(&self, name: &str, min: u64) -> Result<Option<u64>, UsageError> {
        self.one(name)
            .map(|v| match v.to_str().and_then(parse_number) {
                Some(n) if n >= min => Ok(n),
                Some(_) => usage(format!("`{name}` must be at least {min}")),
                None => usage(format!("`{name}`: `{}` is not a number", v.to_string_lossy())),
            })
            .transpose()
    }

    fn digest_opt(&self, name: &str) -> Result<Option<slip_model::Digest>, UsageError> {
        self.one(name)
            .map(|v| {
                let s = v.to_str().ok_or_else(|| {
                    UsageError(format!(
                        "`{name}`: `{}` is not a 64-hex digest",
                        v.to_string_lossy()
                    ))
                })?;
                slip_model::Digest::from_hex(s)
                    .ok_or_else(|| UsageError(format!("`{name}`: `{s}` is not a 64-hex digest")))
            })
            .transpose()
    }

    fn size(&self, name: &str, min: u64) -> Result<Option<u64>, UsageError> {
        self.one(name)
            .map(|v| match v.to_str().and_then(parse_size) {
                Some(n) if n >= min => Ok(n),
                Some(_) => usage(format!("`{name}` must be at least {min}")),
                None => usage(format!("`{name}`: `{}` is not a size", v.to_string_lossy())),
            })
            .transpose()
    }

    fn jobs(&self) -> Result<Option<usize>, UsageError> {
        self.number("-j", 1)?
            .map(|n| usize::try_from(n).or_else(|_| usage("`-j` is too large")))
            .transpose()
    }

    fn store(&self) -> PathBuf {
        self.one("--store").map_or_else(|| PathBuf::from(DEFAULT_STORE), PathBuf::from)
    }

    fn paths(&self, name: &str) -> Vec<PathBuf> {
        self.all(name).map(PathBuf::from).collect()
    }

    fn bytes(&self, name: &str) -> Vec<Vec<u8>> {
        self.all(name).map(|v| os_bytes(v).into_owned()).collect()
    }

    /// `--plan`, which `command` requires.
    fn plan(&self, command: &str) -> Result<OsString, UsageError> {
        match self.one("--plan") {
            Some(p) => Ok(p.clone()),
            None => usage(format!("`{command}` needs `--plan`")),
        }
    }

    /// A path option `command` requires.
    fn required_path(&self, command: &str, name: &str) -> Result<PathBuf, UsageError> {
        match self.one(name) {
            Some(p) => Ok(PathBuf::from(p)),
            None => usage(format!("`{command}` needs `{name}`")),
        }
    }

    /// `--root` and `--post` (§8 "Images"): the k-th of each is one root
    /// map, so their numbers must be equal.
    fn image(&self) -> Result<ImageArgs, UsageError> {
        let image = ImageArgs { roots: self.paths("--root"), posts: self.paths("--post") };
        if image.roots.len() != image.posts.len() {
            return usage(format!(
                "`--root` and `--post` come in pairs: {} `--root` and {} `--post` given",
                image.roots.len(),
                image.posts.len()
            ));
        }
        Ok(image)
    }

    /// The options of [`RunArgs`].
    fn run(&self) -> Result<RunArgs, UsageError> {
        Ok(RunArgs {
            store: self.store(),
            jobs: self.jobs()?,
            only: self.bytes("--only"),
            limit: self.number("--limit", 0)?,
            memory: self.size("--memory", 0)?,
            observer_memory: self.size("--observer-memory", 1)?,
            observer_timeout: self.number("--observer-timeout", 0)?,
            estimate_base: self.size("--estimate-base", 0)?,
            estimate_per_byte: self.number("--estimate-per-byte", 0)?,
            worker_jobs: self.number("--worker-jobs", 1)?.unwrap_or(DEFAULT_WORKER_JOBS),
            worker_stack: self.size("--worker-stack", 1)?.unwrap_or(DEFAULT_WORKER_STACK),
            symbols: None,
            symbols_compilers: None,
            trial_friend_lines: false,
        })
    }

    fn dbs(&self) -> Result<Vec<Db>, UsageError> {
        let dbs: Vec<Db> = self.all("--db").map(|v| split_db(v)).collect();
        if dbs.len() > 1 {
            if let Some(unnamed) = dbs.iter().find(|d| d.name.is_none()) {
                return usage(format!(
                    "several databases need names (`--db <name>=<path>`); `{}` has none",
                    unnamed.path.display()
                ));
            }
            for (i, d) in dbs.iter().enumerate() {
                if dbs[..i].iter().any(|e| e.name == d.name) {
                    return usage(format!(
                        "the configuration name `{}` is given more than once",
                        d.name.as_deref().unwrap_or_default()
                    ));
                }
            }
        }
        Ok(dbs)
    }
}

/// Every item an option of `options`; a positional is refused.
fn options_only(
    args: &[OsString],
    options: &[&'static str],
    repeating: &[&str],
) -> Result<Values, UsageError> {
    options_only_with(args, options, FLAGS, repeating)
}

/// [`options_only`], with `flags` the options that take no value.
fn options_only_with(
    args: &[OsString],
    options: &[&'static str],
    flags: &[&str],
    repeating: &[&str],
) -> Result<Values, UsageError> {
    let mut values = Values::default();
    for item in scan_with(args, options, flags)? {
        match &item {
            Item::Option { name, .. } | Item::Flag(name) => {
                values.push(name, item.value(), repeating.contains(name))?;
            }
            Item::Positional(p) => {
                return usage(format!("unexpected argument `{}`", p.to_string_lossy()));
            }
        }
    }
    Ok(values)
}

/// A `--db` value split at its first `=` when what precedes it is a
/// non-empty name of ASCII letters, digits, `_`, `-` and `.` (§8).
fn split_db(value: &OsStr) -> Db {
    let bytes = os_bytes(value);
    if let Some(eq) = bytes.iter().position(|&b| b == b'=') {
        let name = &bytes[..eq];
        if !name.is_empty()
            && name.iter().all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        {
            return Db {
                name: Some(String::from_utf8_lossy(name).into_owned()),
                path: PathBuf::from(os_from_bytes(&bytes[eq + 1..])),
            };
        }
    }
    Db { name: None, path: PathBuf::from(value) }
}

// ----- the commands -----------------------------------------------------------

fn parse_plan(args: &[OsString]) -> Result<Invocation, UsageError> {
    let values = options_only(args, &["--db", "--store", "-j", "--closed-world"], &["--db"])?;
    let dbs = values.dbs()?;
    if dbs.is_empty() {
        return usage("`plan` needs `--db`");
    }
    Ok(Invocation::Plan(PlanArgs {
        dbs,
        store: values.store(),
        jobs: values.jobs()?,
        closed_world: values.flag("--closed-world"),
    }))
}

/// The options of [`RunArgs`].
const RUN_OPTIONS: &[&str] = &[
    "--store",
    "-j",
    "--only",
    "--limit",
    "--memory",
    "--observer-memory",
    "--observer-timeout",
    "--estimate-base",
    "--estimate-per-byte",
    "--worker-jobs",
    "--worker-stack",
];

/// `options` followed by [`RUN_OPTIONS`].
fn with_run_options(options: &[&'static str]) -> Vec<&'static str> {
    options.iter().chain(RUN_OPTIONS).copied().collect()
}

fn parse_parse(args: &[OsString]) -> Result<Invocation, UsageError> {
    let values = options_only(
        args,
        &with_run_options(&["--plan", "--db", "--owned", "--readonly", "--rebuilt"]),
        &["--db", "--only", "--owned", "--readonly", "--rebuilt"],
    )?;
    let dbs = values.dbs()?;
    let source = match (values.one("--plan"), dbs.is_empty()) {
        (Some(_), false) => return usage("`--plan` and `--db` cannot both be given"),
        (None, true) => return usage("`parse` needs `--plan` or `--db`"),
        (Some(plan), true) => PlanSource::Plan(plan.clone()),
        (None, false) => PlanSource::Db(dbs),
    };
    let (owned, readonly, rebuilt) =
        (values.paths("--owned"), values.paths("--readonly"), values.paths("--rebuilt"));
    needs_owned_for(&owned, &readonly, &rebuilt)?;
    Ok(Invocation::Parse(ParseArgs { source, owned, readonly, rebuilt, run: values.run()? }))
}

fn parse_census(args: &[OsString]) -> Result<Invocation, UsageError> {
    let Some((what, rest)) = args.split_first().filter(|(what, _)| *what == "start-up") else {
        return usage("`census` counts one thing: `start-up`");
    };
    let command = format!("census {}", what.to_string_lossy());
    let values = options_only(rest, &with_run_options(&["--db", "--out"]), &["--db", "--only"])?;
    let dbs = values.dbs()?;
    if dbs.is_empty() {
        return usage(format!("`{command}` needs `--db`"));
    }
    if values.one("--store").is_some() {
        return usage(format!("`{command}` takes no `--store`: its store is in `--out`"));
    }
    let out = values.required_path(&command, "--out")?;
    Ok(Invocation::Census(CensusArgs { dbs, out, run: values.run()? }))
}

fn parse_verify(args: &[OsString]) -> Result<Invocation, UsageError> {
    let own = [
        "--plan",
        "--round",
        "--declared",
        "--root",
        "--post",
        "--overlay",
        "--findings",
        "--locate",
        "--report",
        "--strict-names",
        "--harness-selection",
        "--strict-strings",
        "--strict-patterns",
    ];
    let values = options_only(args, &with_run_options(&own), &["--only", "--root", "--post"])?;
    let image = values.image()?;
    let overlay = values.digest_opt("--overlay")?;
    if overlay.is_some() && !image.roots.is_empty() {
        return usage("`--overlay` cannot be given with `--root` or `--post`");
    }
    let harness_selection = values.one("--harness-selection").map(PathBuf::from);
    let run = values.run()?;
    if harness_selection.is_some() {
        slip_refactor::relocate::harness::require_harness_gate().map_err(UsageError)?;
        if !run.only.is_empty() || run.limit.is_some() {
            return usage("`--harness-selection` cannot be given with `--only` or `--limit`");
        }
    }
    Ok(Invocation::Verify(VerifyArgs {
        plan: values.plan("verify")?,
        round: values.number("--round", 0)?.unwrap_or(0),
        declared: values.one("--declared").map(PathBuf::from),
        image,
        overlay,
        findings: values.number("--findings", 0)?.unwrap_or(DEFAULT_FINDINGS),
        locate: values.number("--locate", 0)?.unwrap_or(DEFAULT_LOCATE),
        report: values.one("--report").map(PathBuf::from),
        strict_names: values.one("--strict-names").is_some(),
        strict_strings: values.flag("--strict-strings"),
        strict_patterns: values.flag("--strict-patterns"),
        harness_selection,
        run,
    }))
}

fn parse_declare(args: &[OsString]) -> Result<Invocation, UsageError> {
    let values = options_only(
        args,
        &[
            "--plan",
            "--from",
            "--out",
            "--owned",
            "--readonly",
            "--rebuilt",
            "--existing-list",
            "--members-only",
            "-j",
            "--root",
            "--post",
            "--overlay",
            "--store",
            "--only",
            "--limit",
        ],
        &["--only", "--root", "--post", "--owned", "--readonly", "--rebuilt"],
    )?;
    let (owned, readonly, rebuilt) =
        (values.paths("--owned"), values.paths("--readonly"), values.paths("--rebuilt"));
    needs_owned_for(&owned, &readonly, &rebuilt)?;
    let image = values.image()?;
    let overlay = values.digest_opt("--overlay")?;
    if overlay.is_some() && !image.roots.is_empty() {
        return usage("`--overlay` cannot be given with `--root` or `--post`");
    }
    Ok(Invocation::Declare(DeclareArgs {
        plan: values.plan("declare")?,
        from: values.required_path("declare", "--from")?,
        out: values.required_path("declare", "--out")?,
        owned,
        readonly,
        rebuilt,
        existing_list: values.one("--existing-list").map(PathBuf::from),
        members_only: values.one("--members-only").is_some(),
        jobs: values.jobs()?,
        image,
        overlay,
        store: values.store(),
        only: values.bytes("--only"),
        limit: values.number("--limit", 0)?,
    }))
}

fn parse_units(args: &[OsString]) -> Result<Invocation, UsageError> {
    let values = options_only(
        args,
        &[
            "--plan",
            "--post-image",
            "--diff",
            "--round",
            "--observer",
            "--key-fields",
            "--fields",
            "--root",
            "--post",
            "--store",
            "--only",
            "--limit",
            "--match",
            "--name",
        ],
        &["--only", "--root", "--post", "--match", "--name"],
    )?;
    if values.flag("--key-fields") && values.flag("--fields") {
        return usage("`units` takes `--key-fields` or `--fields`, not both");
    }
    let plan = values.plan("units")?;
    let diff = match (values.digest_opt("--diff")?, values.number("--round", 0)?) {
        (Some(key), Some(round)) if values.flag("--fields") => {
            if ["--root", "--post", "--post-image", "--name", "--match"]
                .iter()
                .any(|name| values.flag(name))
            {
                return usage(
                    "`--diff` takes both images from the verify run and selects by KeyId",
                );
            }
            let observer = values.digest_opt("--observer")?;
            if observer.is_some() && (values.flag("--only") || values.flag("--limit")) {
                return usage("`--observer` cannot be combined with `--only` or `--limit`");
            }
            values.digest_opt("--plan")?;
            Some(UnitDiff { round, key, observer })
        }
        (None, None) if !values.flag("--observer") => None,
        _ => return usage("a unit diff needs `--fields --diff <KeyId> --round <verify round>`"),
    };
    Ok(Invocation::Units(UnitsArgs {
        plan,
        diff,
        post_image: values.one("--post-image").is_some(),
        key_fields: values.one("--key-fields").is_some(),
        image: values.image()?,
        store: values.store(),
        only: values.bytes("--only"),
        limit: values.number("--limit", 0)?,
        matches: values.bytes("--match"),
        fields: values.flag("--fields"),
        names: values.bytes("--name"),
    }))
}

impl Values {
    fn flag(&self, name: &str) -> bool {
        self.one(name).is_some()
    }

    /// The options of [`TransformOptions`] among those given.
    fn transform_options(&self) -> Result<TransformOptions, UsageError> {
        let (owned, readonly, rebuilt) =
            (self.paths("--owned"), self.paths("--readonly"), self.paths("--rebuilt"));
        needs_owned_for(&owned, &readonly, &rebuilt)?;
        let residue_ext = self
            .one("--residue-ext")
            .map(|v| {
                let list: Vec<Vec<u8>> =
                    os_bytes(v).split(|&b| b == b',').map(<[u8]>::to_vec).collect();
                if list.iter().any(Vec::is_empty) {
                    return usage(format!(
                        "`--residue-ext`: `{}` has an empty entry",
                        v.to_string_lossy()
                    ));
                }
                Ok(list)
            })
            .transpose()?;
        let result = self
            .one("--result")
            .map(|v| match v.to_str() {
                Some(t)
                    if (4..=64).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_hexdigit()) =>
                {
                    Ok(t.to_ascii_lowercase())
                }
                _ => usage(format!(
                    "`--result`: `{}` is not an id (4 to 64 hexadecimal digits)",
                    v.to_string_lossy()
                )),
            })
            .transpose()?;
        let dependent = self.one("--dependent").map(|v| parse_dependent(v)).transpose()?;
        Ok(TransformOptions {
            owned,
            readonly,
            rebuilt,
            allow_residue: self.flag("--allow-residue"),
            strict_residue: self.flag("--strict-residue"),
            write_unjudged: self.flag("--write-unjudged"),
            allow_unparsed: self.flag("--allow-unparsed"),
            allow_partial: self.flag("--allow-partial"),
            allow_errors: self.flag("--allow-errors"),
            relative_to: self.one("--relative-to").map(PathBuf::from),
            residue_ext,
            round: self.number("--round", 0)?,
            edits: self.one("--edits").cloned(),
            declared: self.one("--declared").cloned(),
            result,
            dependent,
        })
    }
}

fn parse_reduce(args: &[OsString]) -> Result<Invocation, UsageError> {
    let values =
        options_only_with(args, &["--plan", "--round", "--store", "-j"], TRANSFORM_FLAGS, &[])?;
    let plan = PlanSource::Plan(values.plan("reduce")?);
    let Some(round) = values.transform_options()?.round else {
        return usage("`reduce` needs `--round`");
    };
    Ok(Invocation::Reduce(ReduceArgs {
        plan,
        round,
        store: values.one("--store").map(PathBuf::from),
        jobs: values.jobs()?,
    }))
}

/// `--plan` or `--db`, exactly one (§8.2).
fn plan_or_db(values: &Values, command: &str) -> Result<PlanSource, UsageError> {
    let dbs = values.dbs()?;
    match (values.one("--plan"), dbs.is_empty()) {
        (Some(_), false) => usage("`--plan` and `--db` cannot both be given"),
        (None, true) => usage(format!("`{command}` needs `--plan` or `--db`")),
        (Some(plan), true) => Ok(PlanSource::Plan(plan.clone())),
        (None, false) => Ok(PlanSource::Db(dbs)),
    }
}

/// `--kind function|variable|class|namespace` (`spec/edits.md` §3).
fn target_kind(values: &Values) -> Result<Option<slip_model::transform::TargetKind>, UsageError> {
    use slip_model::transform::TargetKind;
    match values.one("--kind").map(|v| v.to_str()) {
        None => Ok(None),
        Some(Some("function")) => Ok(Some(TargetKind::Function)),
        Some(Some("variable")) => Ok(Some(TargetKind::Variable)),
        Some(Some("class")) => Ok(Some(TargetKind::Class)),
        Some(Some("namespace")) => Ok(Some(TargetKind::Namespace)),
        Some(v) => usage(format!(
            "`--kind`: `{}` is not `function`, `variable`, `class` or `namespace`",
            v.unwrap_or("<not UTF-8>")
        )),
    }
}

/// `--from` and `--to`, both required by `command`, `--kind` and every
/// `--free-in`.
fn rename_target(values: &Values, command: &str) -> Result<RenameTarget, UsageError> {
    let from = values.one("--from").cloned();
    let to = values.one("--to").cloned();
    match (from, to) {
        (Some(from), Some(to)) => Ok(RenameTarget {
            from,
            to,
            kind: target_kind(values)?,
            free_in: values.all("--free-in").cloned().collect(),
        }),
        (None, _) => usage(format!("`{command}` needs `--from`")),
        (Some(_), None) => usage(format!("`{command}` needs `--to`")),
    }
}

/// `--renames`, or else [`rename_target`].
fn rename_input(values: &Values) -> Result<RenameInput, UsageError> {
    let Some(file) = values.one("--renames") else {
        return rename_target(values, "rename").map(RenameInput::One);
    };
    if let Some(o) = ["--from", "--to", "--kind"].into_iter().find(|o| values.one(o).is_some()) {
        return usage(format!("`--renames` cannot be given with `{o}`"));
    }
    let free_in = values.all("--free-in").cloned().collect();
    Ok(RenameInput::File { file: PathBuf::from(file), free_in })
}

/// `--readonly` and `--rebuilt` (WP-118 R1.1) only with `--owned`.
fn needs_owned_for(
    owned: &[PathBuf],
    readonly: &[PathBuf],
    rebuilt: &[PathBuf],
) -> Result<(), UsageError> {
    if owned.is_empty() && !readonly.is_empty() {
        return usage("`--readonly` needs `--owned`");
    }
    if owned.is_empty() && !rebuilt.is_empty() {
        return usage("`--rebuilt` needs `--owned`");
    }
    Ok(())
}

/// `--owned`, which `map` and `rename` require (`spec/exec.md` §8).
fn needs_owned(t: &TransformOptions, command: &str) -> Result<(), UsageError> {
    if t.owned.is_empty() { usage(format!("`{command}` needs `--owned`")) } else { Ok(()) }
}

fn parse_map(args: &[OsString]) -> Result<Invocation, UsageError> {
    let own = [
        "--plan",
        "--db",
        "--from",
        "--to",
        "--kind",
        "--free-in",
        "--transform",
        "--transform-arg",
        "--indivisible",
        "--dependent",
        "--owned",
        "--readonly",
        "--rebuilt",
    ];
    let values = options_only_with(
        args,
        &with_run_options(&own),
        TRANSFORM_FLAGS,
        &["--db", "--free-in", "--only", "--owned", "--readonly", "--rebuilt", "--transform-arg"],
    )?;
    let source = plan_or_db(&values, "map")?;
    let rename = ["--from", "--to", "--kind"].into_iter().find(|o| values.one(o).is_some());
    let script = values.one("--transform");
    let transform = match (rename, script) {
        (Some(_), Some(_)) => {
            return usage("`--transform` and `--from`, `--to`, `--kind` cannot both be given");
        }
        (None, None) => return usage("`map` needs `--from` and `--to`, or `--transform`"),
        (Some(_), None) => {
            if let Some(o) =
                ["--transform-arg", "--indivisible"].into_iter().find(|o| values.one(o).is_some())
            {
                return usage(format!("`{o}` needs `--transform`"));
            }
            MapTransform::Rename(rename_target(&values, "map")?)
        }
        (None, Some(_)) if values.one("--dependent").is_some() => {
            return usage("`--dependent` needs `--from` and `--to`, not `--transform`");
        }
        (None, Some(_)) if values.one("--free-in").is_some() => {
            return usage("`--free-in` needs `--from` and `--to`, not `--transform`");
        }
        (None, Some(file)) => MapTransform::Script {
            file: PathBuf::from(file),
            options: values.all("--transform-arg").cloned().collect(),
            indivisible: values.flag("--indivisible"),
        },
    };
    let options = values.transform_options()?;
    needs_owned(&options, "map")?;
    let mut run = values.run()?;
    if matches!(transform, MapTransform::Script { .. }) && values.one("--worker-jobs").is_none() {
        run.worker_jobs = DEFAULT_SCRIPT_WORKER_JOBS;
    }
    Ok(Invocation::Map(MapArgs { source, transform, options, run }))
}

fn parse_rename(args: &[OsString]) -> Result<Invocation, UsageError> {
    let own = [
        "--renames",
        "--from",
        "--to",
        "--kind",
        "--free-in",
        "--dependent",
        "--plan",
        "--db",
        "--owned",
        "--readonly",
        "--rebuilt",
        "--write",
        "--patch",
        "--candidate-patch",
        "--relative-to",
        "--report",
        "--allow-residue",
        "--strict-residue",
        "--write-unjudged",
        "--allow-unparsed",
        "--allow-partial",
        "--allow-errors",
        "--residue-ext",
        "--findings",
        "--locate",
        "--quiet",
    ];
    let values = options_only_with(
        args,
        &with_run_options(&own),
        TRANSFORM_FLAGS,
        &["--db", "--free-in", "--only", "--owned", "--readonly", "--rebuilt"],
    )?;
    let source = plan_or_db(&values, "rename")?;
    let target = rename_input(&values)?;
    let output = match (values.flag("--write"), values.one("--patch")) {
        (true, Some(_)) => return usage("`--write` and `--patch` cannot both be given"),
        (true, None) => Some(ApplyAction::Write),
        (false, Some(file)) => Some(ApplyAction::Patch(PathBuf::from(file))),
        (false, None) => None,
    };
    let options = values.transform_options()?;
    if options.allow_residue && options.strict_residue {
        return usage("`--allow-residue` and `--strict-residue` cannot both be given");
    }
    if options.write_unjudged && options.strict_residue {
        return usage("`--write-unjudged` and `--strict-residue` cannot both be given");
    }
    needs_owned(&options, "rename")?;
    let candidate_patch = values.one("--candidate-patch").map(PathBuf::from);
    if let (Some(c), Some(ApplyAction::Patch(p))) = (&candidate_patch, &output)
        && c == p
    {
        return usage("`--patch` and `--candidate-patch` name the same file");
    }
    Ok(Invocation::Rename(RenameArgs {
        source,
        target,
        output,
        candidate_patch,
        report: values.one("--report").map(PathBuf::from),
        findings: values.number("--findings", 0)?.unwrap_or(DEFAULT_FINDINGS),
        locate: values.number("--locate", 0)?.unwrap_or(DEFAULT_LOCATE),
        options,
        quiet: values.flag("--quiet"),
        run: values.run()?,
    }))
}

fn parse_check(args: &[OsString]) -> Result<Invocation, UsageError> {
    let own = [
        "--plan",
        "--round",
        "--edits",
        "--declared",
        "--report",
        "--allow-unparsed",
        "--residue-ext",
        "--candidate-patch",
        "--relative-to",
        "--findings",
        "--locate",
    ];
    let values = options_only_with(args, &with_run_options(&own), TRANSFORM_FLAGS, &["--only"])?;
    let plan = values.plan("check")?;
    let options = values.transform_options()?;
    let candidate_patch = values.one("--candidate-patch").map(PathBuf::from);
    if candidate_patch.is_none() && options.relative_to.is_some() {
        return usage("`check` takes `--relative-to` with `--candidate-patch` only");
    }
    let Some(round) = options.round else { return usage("`check` needs `--round`") };
    let Some(edits) = options.edits.clone() else { return usage("`check` needs `--edits`") };
    Ok(Invocation::Check(CheckArgs {
        plan,
        round,
        edits,
        declared: options.declared.clone(),
        candidate_patch,
        report: values.one("--report").map(PathBuf::from),
        findings: values.number("--findings", 0)?.unwrap_or(DEFAULT_FINDINGS),
        locate: values.number("--locate", 0)?.unwrap_or(DEFAULT_LOCATE),
        options,
        run: values.run()?,
    }))
}

fn parse_apply(args: &[OsString]) -> Result<Invocation, UsageError> {
    let values = options_only_with(
        args,
        &[
            "--result",
            "--write",
            "--patch",
            "--recover",
            "--relative-to",
            "--allow-residue",
            "--allow-partial",
            "--allow-errors",
            "--store",
        ],
        TRANSFORM_FLAGS,
        &[],
    )?;
    let t = values.transform_options()?;
    let store = values.one("--store").map(PathBuf::from);
    if values.flag("--recover") {
        if let Some(other) = [
            "--result",
            "--write",
            "--patch",
            "--relative-to",
            "--allow-residue",
            "--allow-partial",
            "--allow-errors",
        ]
        .into_iter()
        .find(|o| values.one(o).is_some())
        {
            return usage(format!("`--recover` cannot be given with `{other}`"));
        }
        return Ok(Invocation::Apply(ApplyArgs {
            result: None,
            action: ApplyAction::Recover,
            relative_to: None,
            allow_residue: false,
            allow_partial: false,
            allow_errors: false,
            store,
        }));
    }
    let Some(result) = t.result else {
        return usage("`apply` needs `--result` or `--recover`");
    };
    let action = match (values.flag("--write"), values.one("--patch")) {
        (true, Some(_)) => return usage("`--write` and `--patch` cannot both be given"),
        (true, None) => ApplyAction::Write,
        (false, Some(file)) => ApplyAction::Patch(PathBuf::from(file)),
        (false, None) => return usage("`apply --result` needs `--write` or `--patch`"),
    };
    Ok(Invocation::Apply(ApplyArgs {
        result: Some(result),
        action,
        relative_to: t.relative_to,
        allow_residue: t.allow_residue,
        allow_partial: t.allow_partial,
        allow_errors: t.allow_errors,
        store,
    }))
}

fn parse_dump(args: &[OsString]) -> Result<Invocation, UsageError> {
    let mut files = Vec::new();
    for item in scan(args, &[])? {
        match item {
            Item::Positional(p) => files.push(p),
            Item::Option { .. } | Item::Flag(_) => unreachable!("`dump` accepts no option"),
        }
    }
    match files.as_slice() {
        [file] => Ok(Invocation::Dump { file: PathBuf::from(file) }),
        [] => usage("`dump` needs a file"),
        _ => usage("`dump` takes one file"),
    }
}

fn parse_resource(args: &[OsString]) -> Result<Invocation, UsageError> {
    let values = options_only(args, &["--write"], &[])?;
    match values.one("--write") {
        Some(dir) => Ok(Invocation::Resource { write: PathBuf::from(dir) }),
        None => usage("`resource` needs `--write`"),
    }
}

fn parse_toolchain(args: &[OsString]) -> Result<Invocation, UsageError> {
    let values = options_only(args, &["--json"], &[])?;
    Ok(Invocation::Toolchain { json: values.flag("--json") })
}

fn parse_migrate(args: &[OsString]) -> Result<Invocation, UsageError> {
    match args.split_first() {
        Some((sub, rest)) if sub.to_str() == Some("survey") => parse_migrate_survey(rest),
        // Hidden harness-only command (`docs/wp/WP-272.md`, `spec/migrate.md` §9 N-D2).
        Some((sub, rest)) if sub.to_str() == Some("run") => parse_migrate_run(rest),
        // Other `slip migrate` subcommands and user CLI callers belong to M4-C1 / K6b.
        _ => usage("unknown command `migrate`"),
    }
}

fn with_pass_default(args: &[OsString]) -> Vec<OsString> {
    // The bare opt-in selects two passes. Preserve the existing argument
    // checks for duplicates, zero, malformed counts and non-ladder runs.
    let mut expanded = Vec::new();
    for (i, arg) in args.iter().enumerate() {
        expanded.push(arg.clone());
        if arg == "--passes"
            && args
                .get(i + 1)
                .is_none_or(|v| v == "-j" || v == "-v" || v.as_encoded_bytes().starts_with(b"--"))
        {
            expanded.push("2".into());
        }
    }
    expanded
}

#[allow(clippy::too_many_lines, reason = "flat flag parser for migrate run")]
fn parse_migrate_run(args: &[OsString]) -> Result<Invocation, UsageError> {
    let args = &with_pass_default(args);
    let own = [
        "--plan",
        "--closed-world",
        "--placement-assumptions",
        "--assert-flatten-i4",
        "--db",
        "--from",
        "--to",
        "--owned",
        "--readonly",
        "--rebuilt",
        "--unobserved",
        "--unlisted-readonly",
        "--policy",
        "--steps",
        "--max-rounds",
        "--max-pins",
        "--residue-budget",
        "--passes",
        "--judge-rounds",
        "--look-past",
        "--site-ladders",
        "--judged-control",
        "--back-out",
        "--compiler",
        "--allow-not-compiled",
        "--allow-not-asked",
        "--publish-unconfirmed",
        "--hold-unseen-rows",
        "--records-only",
        "--outcome-digest",
        "--spelling-query",
        "--cross-check-compiled",
        "--no-old-spelling-aliases",
        "--patch",
        "--vfs",
        "--declared",
        "--rounds-dir",
        "--summary",
        "--relative-to",
        "--quiet",
        "-v",
    ];
    // Never accepts `--write` (`docs/wp/WP-272.md` Scope 1).
    let values = options_only(
        args,
        &with_run_options(&own),
        &[
            "--db",
            "--only",
            "--owned",
            "--readonly",
            "--rebuilt",
            "--unobserved",
            "--compiler",
            "--allow-not-compiled",
            "--allow-not-asked",
            "--publish-unconfirmed",
        ],
    )?;
    let source = plan_or_db(&values, "migrate run")?;
    let closed_world = values.flag("--closed-world");
    if closed_world && matches!(source, PlanSource::Plan(_)) {
        return usage("`--closed-world` requires `--db`; `--plan` carries its own premise");
    }
    let from = values
        .one("--from")
        .ok_or_else(|| UsageError("`migrate run` needs `--from`".to_owned()))?
        .clone();
    let to = values
        .one("--to")
        .ok_or_else(|| UsageError("`migrate run` needs `--to`".to_owned()))?
        .clone();
    let owned: Vec<PathBuf> = values.all("--owned").map(PathBuf::from).collect();
    if owned.is_empty() {
        return usage("`migrate run` needs at least one `--owned`");
    }
    let readonly: Vec<PathBuf> = values.all("--readonly").map(PathBuf::from).collect();
    let rebuilt: Vec<PathBuf> = values.all("--rebuilt").map(PathBuf::from).collect();
    let unobserved: Vec<PathBuf> = values.all("--unobserved").map(PathBuf::from).collect();
    let unlisted_readonly = values.flag("--unlisted-readonly");
    let policy = steps_file(&values)?;
    let max_rounds = values.number("--max-rounds", 1)?.unwrap_or(DEFAULT_MIGRATE_MAX_ROUNDS);
    let max_pins = values.number("--max-pins", 0)?;
    let residue_budget = values.number("--residue-budget", 0)?;
    let judged_control = values.flag("--judged-control");
    let site_ladders = judged_control || values.flag("--site-ladders");
    let back_out = values.flag("--back-out");
    if back_out && !judged_control {
        return usage("`--back-out` requires `--judged-control`");
    }
    let look_past = values.number("--look-past", 0)?;
    if look_past.is_some() && !judged_control {
        return usage("`--look-past` requires `--judged-control`");
    }
    if look_past.is_some_and(|plans| plans > 0) && back_out {
        return usage("`--look-past` is not for `--back-out`, whose plans can be published");
    }
    let look_past = look_past.unwrap_or(DEFAULT_LOOK_PAST);
    let no_old_spelling_aliases = values.flag("--no-old-spelling-aliases");
    if no_old_spelling_aliases && !site_ladders {
        return usage("`--no-old-spelling-aliases` requires `--site-ladders`");
    }
    let compilers = parse_compilers(&values)?;
    let unconfirmed: Vec<_> =
        values.all("--publish-unconfirmed").map(|v| v.as_encoded_bytes().to_vec()).collect();
    if !unconfirmed.is_empty() && !site_ladders {
        return usage("`--publish-unconfirmed` requires `--site-ladders`");
    }
    if compilers != Compilers::default() && !site_ladders {
        return usage(
            "`--compiler`, `--allow-not-compiled` and `--allow-not-asked` require `--site-ladders`",
        );
    }
    let records_only = values.flag("--records-only");
    if records_only && !site_ladders {
        return usage("`--records-only` requires `--judged-control` or `--site-ladders`");
    }
    if records_only && (compilers != Compilers::default() || !unconfirmed.is_empty()) {
        return usage(
            "`--records-only` compares nothing: it excludes `--compiler`, \
             `--allow-not-compiled`, `--allow-not-asked` and `--publish-unconfirmed`",
        );
    }
    let hold_unseen_rows = values.flag("--hold-unseen-rows");
    if hold_unseen_rows && (!site_ladders || records_only) {
        return usage(
            "`--hold-unseen-rows` requires `--judged-control` or `--site-ladders`, \
             and excludes `--records-only`",
        );
    }
    let (outcome_digest, cross_check_compiled) =
        parse_digest_use(&values, judged_control && !records_only)?;
    let spelling_query = parse_spelling_query(&values, judged_control)?;
    let passes = values.number("--passes", 1)?;
    if passes.is_some() && !site_ladders {
        return usage("`--passes` requires `--site-ladders`");
    }
    let judge_rounds = values.number("--judge-rounds", u64::from(site_ladders))?.unwrap_or(match (
        judged_control,
        site_ladders,
    ) {
        (true, _) => 40,
        (_, true) => 3,
        _ => DEFAULT_MIGRATE_JUDGE_ROUNDS,
    });
    let patch = values.one("--patch").map(PathBuf::from);
    let vfs = values.one("--vfs").map(PathBuf::from);
    let declared = values.one("--declared").map(PathBuf::from);
    let rounds_dir = values.one("--rounds-dir").map(PathBuf::from);
    let summary = values.one("--summary").map(PathBuf::from);
    let relative_to = values.one("--relative-to").map(PathBuf::from);
    let (quiet, verbose) = (values.flag("--quiet"), values.flag("-v"));
    if quiet && verbose {
        return usage("`--quiet` and `-v` exclude each other");
    }
    let mut run = values.run()?;
    // The second judge pairs symbols by the front end's names of them. With
    // `--records-only` there is none, and nothing says whose names they are.
    if site_ladders
        && !records_only
        && let (Some(from), Some(to)) = (from.to_str(), to.to_str())
    {
        run.symbols = Some((from.to_owned(), to.to_owned()));
    }
    Ok(Invocation::MigrateRun(MigrateRunArgs {
        source,
        closed_world,
        placement_assumptions: values.flag("--placement-assumptions"),
        assert_flatten_i4: values.flag("--assert-flatten-i4"),
        from,
        to,
        owned,
        readonly,
        rebuilt,
        unobserved,
        unlisted_readonly,
        policy,
        max_rounds,
        max_pins,
        residue_budget,
        passes: passes.unwrap_or(1),
        judge_rounds,
        site_ladders,
        judged_control,
        back_out,
        look_past,
        records_only,
        hold_unseen_rows,
        outcome_digest,
        spelling_query,
        cross_check_compiled,
        compilers,
        unconfirmed,
        no_old_spelling_aliases,
        patch,
        vfs,
        declared,
        rounds_dir,
        summary,
        relative_to,
        quiet,
        verbose,
        run: RunArgs { trial_friend_lines: judged_control, ..run },
    }))
}

/// `--spelling-query`. `judged`: the run has the judged control, whose images are
/// parsed with the evidence that the query needs.
fn parse_spelling_query(values: &Values, judged: bool) -> Result<SpellingQuery, UsageError> {
    match values.one("--spelling-query").map(|v| v.to_str()) {
        None | Some(Some("off")) => Ok(SpellingQuery::Off),
        Some(Some("ask")) if judged => Ok(SpellingQuery::Ask),
        Some(Some("use")) if judged => Ok(SpellingQuery::Use),
        Some(Some(word @ ("ask" | "use"))) => {
            usage(format!("`--spelling-query {word}` requires `--judged-control`"))
        }
        Some(_) => usage("`--spelling-query` takes `off`, `ask` or `use`"),
    }
}

/// `--outcome-digest` and `--cross-check-compiled`. `judged`: the run has a
/// judge that compares what the compilers write.
fn parse_digest_use(values: &Values, judged: bool) -> Result<(DigestUse, bool), UsageError> {
    let digest = match values.one("--outcome-digest").map(|v| v.to_str()) {
        None | Some(Some("off")) => DigestUse::Off,
        Some(Some("first")) => DigestUse::First,
        Some(Some("only")) => DigestUse::Only,
        Some(_) => return usage("`--outcome-digest` takes `off`, `first` or `only`"),
    };
    if digest != DigestUse::Off && !judged {
        return usage(
            "`--outcome-digest` requires `--judged-control`, and excludes `--records-only`",
        );
    }
    let cross_check = values.flag("--cross-check-compiled");
    if cross_check && digest == DigestUse::Off {
        return usage(
            "`--cross-check-compiled` requires `--outcome-digest first` or `--outcome-digest only`",
        );
    }
    if cross_check && values.flag("--back-out") {
        return usage("`--cross-check-compiled` excludes `--back-out`");
    }
    Ok((digest, cross_check))
}

/// `--steps <file>`, or `--policy <file>`, its name before WP-952.
fn steps_file(values: &Values) -> Result<Option<PathBuf>, UsageError> {
    match (values.one("--steps"), values.one("--policy")) {
        (Some(_), Some(_)) => usage("`--steps` and `--policy` name the same file: give one"),
        (steps, policy) => Ok(steps.or(policy).map(PathBuf::from)),
    }
}

/// `--compiler <as written>=<path>`, `--allow-not-compiled=<as written>` and
/// `--allow-not-asked=<as written>`.
fn parse_compilers(values: &Values) -> Result<Compilers, UsageError> {
    let mut compilers = Compilers::default();
    for value in values.all("--compiler") {
        let bytes = value.as_encoded_bytes();
        let Some(at) = bytes.iter().rposition(|b| *b == b'=').filter(|at| *at > 0) else {
            return usage("`--compiler` needs `<compiler as written>=<path>`");
        };
        let path = PathBuf::from(OsString::from_vec(bytes[at + 1..].to_vec()));
        if !path.is_absolute() {
            return usage("`--compiler` needs an absolute path after `=`");
        }
        if compilers.named.insert(bytes[..at].to_vec(), path).is_some() {
            return usage("`--compiler` names one compiler twice");
        }
    }
    let allowed = values.all("--allow-not-compiled").map(|v| v.as_encoded_bytes().to_vec());
    compilers.not_compiled.extend(allowed);
    let not_asked = values.all("--allow-not-asked").map(|v| v.as_encoded_bytes().to_vec());
    compilers.not_asked.extend(not_asked);
    Ok(compilers)
}

fn parse_migrate_survey(args: &[OsString]) -> Result<Invocation, UsageError> {
    let own = [
        "--plan",
        "--db",
        "--from",
        "--to",
        "--owned",
        "--readonly",
        "--rebuilt",
        "--unlisted-readonly",
        "--policy",
        "--steps",
        "--format",
        "--relative-to",
    ];
    let values = options_only(
        args,
        &with_run_options(&own),
        &["--db", "--only", "--owned", "--readonly", "--rebuilt"],
    )?;
    let source = plan_or_db(&values, "migrate survey")?;
    let from = values
        .one("--from")
        .ok_or_else(|| UsageError("`migrate survey` needs `--from`".to_owned()))?
        .clone();
    let to = values
        .one("--to")
        .ok_or_else(|| UsageError("`migrate survey` needs `--to`".to_owned()))?
        .clone();
    let owned: Vec<PathBuf> = values.all("--owned").map(PathBuf::from).collect();
    if owned.is_empty() {
        return usage("`migrate survey` needs at least one `--owned`");
    }
    let readonly: Vec<PathBuf> = values.all("--readonly").map(PathBuf::from).collect();
    let rebuilt: Vec<PathBuf> = values.all("--rebuilt").map(PathBuf::from).collect();
    let unlisted_readonly = values.flag("--unlisted-readonly");
    let policy = steps_file(&values)?;
    let format = match values.one("--format") {
        None => SurveyFormat::Text,
        Some(v) if v.to_str() == Some("text") => SurveyFormat::Text,
        Some(v) if v.to_str() == Some("json") => SurveyFormat::Json,
        Some(v) => {
            return usage(format!("`--format`: `{}` is not `text` or `json`", v.to_string_lossy()));
        }
    };
    let relative_to = values.one("--relative-to").map(PathBuf::from);
    Ok(Invocation::MigrateSurvey(MigrateSurveyArgs {
        source,
        from,
        to,
        owned,
        readonly,
        rebuilt,
        unlisted_readonly,
        policy,
        format,
        relative_to,
        run: values.run()?,
    }))
}

#[allow(clippy::too_many_lines, reason = "flat flag parser for the worker")]
fn parse_worker(args: &[OsString]) -> Result<Invocation, UsageError> {
    let values = options_only_with(
        args,
        &[
            "--worker-jobs",
            "--worker-stack",
            "--findings",
            "--locate",
            "--survey-from",
            "--survey-to",
            "--survey-cover-records",
            "--migrate-basis",
            "--migrate-transform",
            "--migrate-sites-dir",
            "--migrate-judge-sites",
            "--migrate-physical",
            "--migrate-judged",
            "--migrate-census",
            "--verify-diagnostics-dir",
            "--verify-ladders",
            "--verify-outcome-digest",
            "--verify-spelling-query",
            "--verify-spelling-ranges",
            "--migrate-pre",
            "--closed-world",
            "--closed-world-declared",
            "--rename-request",
            "--start-up-census",
            "--migrate-reread",
            "--symbols-from",
            "--symbols-to",
            "--symbols-compilers",
        ],
        &[
            "--survey-cover-records",
            "--closed-world",
            "--closed-world-declared",
            "--rename-request",
            "--migrate-judge-sites",
            "--migrate-census",
            "--verify-ladders",
            "--verify-outcome-digest",
            "--verify-spelling-query",
            "--verify-spelling-ranges",
            "--migrate-pre",
            "--migrate-physical",
            "--migrate-judged",
        ],
        &[],
    )?;
    let text = |option: &str| {
        let value = values.one(option).map(|v| v.to_str().map(str::to_owned));
        match value {
            Some(None) => usage(format!("`{option}` must be valid UTF-8")),
            value => Ok(value.flatten()),
        }
    };
    let (survey_from, survey_to) = (text("--survey-from")?, text("--survey-to")?);
    let symbols = match (text("--symbols-from")?, text("--symbols-to")?) {
        (None, None) => None,
        (Some(from), Some(to)) => Some((from, to)),
        _ => return usage("`--symbols-from` and `--symbols-to` must be given together"),
    };
    let symbols_compilers = values.one("--symbols-compilers").map(PathBuf::from);
    if symbols.is_some() != symbols_compilers.is_some() {
        return usage("`--symbols-from` and `--symbols-compilers` must be given together");
    }
    if survey_from.is_some() != survey_to.is_some() {
        return usage("`--survey-from` and `--survey-to` must be given together");
    }
    let migrate_basis = values.digest_opt("--migrate-basis")?;
    let migrate_transform = values.digest_opt("--migrate-transform")?;
    if migrate_basis.is_some() != migrate_transform.is_some() {
        return usage("`--migrate-basis` and `--migrate-transform` must be given together");
    }
    if migrate_basis.is_some() && survey_from.is_none() {
        return usage("`--migrate-basis` requires `--survey-from` and `--survey-to`");
    }
    let migrate_sites_dir = values.one("--migrate-sites-dir").map(PathBuf::from);
    let migrate_judge_sites = values.flag("--migrate-judge-sites");
    if migrate_judge_sites && (migrate_basis.is_none() || migrate_sites_dir.is_none()) {
        return usage("`--migrate-judge-sites` requires the migration plan and sites directory");
    }
    let migrate_physical = values.flag("--migrate-physical");
    if migrate_physical && (migrate_basis.is_none() || migrate_sites_dir.is_none()) {
        return usage("`--migrate-physical` requires the migration plan and sites directory");
    }
    let migrate_judged = values.flag("--migrate-judged");
    if migrate_judged && !(migrate_judge_sites && migrate_physical) {
        return usage(
            "`--migrate-judged` requires `--migrate-judge-sites` and `--migrate-physical`",
        );
    }
    let migrate_census = values.flag("--migrate-census");
    if migrate_census && (migrate_basis.is_none() || migrate_sites_dir.is_none()) {
        return usage("`--migrate-census` requires the migration plan and sites directory");
    }
    let migrate_reread = values.one("--migrate-reread").map(PathBuf::from);
    if migrate_reread.is_some() && (survey_from.is_none() || migrate_basis.is_some()) {
        return usage("`--migrate-reread` requires the rule and no migration plan");
    }
    let survey_cover_records = values.flag("--survey-cover-records");
    if survey_cover_records && (survey_from.is_none() || migrate_basis.is_some()) {
        return usage("`--survey-cover-records` requires a round-0 survey");
    }
    Ok(Invocation::Worker(WorkerArgs {
        closed_world: values.flag("--closed-world"),
        closed_world_declared: values.flag("--closed-world-declared"),
        rename_request: values.flag("--rename-request"),
        worker_jobs: values.number("--worker-jobs", 1)?.unwrap_or(DEFAULT_WORKER_JOBS),
        worker_stack: values.size("--worker-stack", 1)?.unwrap_or(DEFAULT_WORKER_STACK),
        findings: values.number("--findings", 0)?.unwrap_or(DEFAULT_FINDINGS),
        locate: values.number("--locate", 0)?.unwrap_or(DEFAULT_LOCATE),
        survey_from,
        survey_cover_records,
        survey_to,
        migrate_basis,
        migrate_transform,
        migrate_sites_dir,
        migrate_judge_sites,
        migrate_physical,
        migrate_judged,
        migrate_census,
        migrate_pre: values.flag("--migrate-pre"),
        symbols,
        symbols_compilers,
        verify_ladders: values.flag("--verify-ladders"),
        outcome_digest: values.flag("--verify-outcome-digest"),
        spelling_query: match values.flag("--verify-spelling-query") {
            false => SpellingQuery::Off,
            true if values.flag("--verify-spelling-ranges") => SpellingQuery::Use,
            true => SpellingQuery::Ask,
        },
        start_up_census: values.one("--start-up-census").map(PathBuf::from),
        migrate_reread,
        verify_diagnostics_dir: values.one("--verify-diagnostics-dir").map(PathBuf::from),
    }))
}

// ----- byte strings -------------------------------------------------------------

#[cfg(unix)]
pub(crate) fn os_bytes(s: &OsStr) -> std::borrow::Cow<'_, [u8]> {
    use std::os::unix::ffi::OsStrExt;
    std::borrow::Cow::Borrowed(s.as_bytes())
}

#[cfg(unix)]
pub(crate) fn os_from_bytes(b: &[u8]) -> OsString {
    use std::os::unix::ffi::OsStrExt;
    OsStr::from_bytes(b).to_owned()
}

#[cfg(not(unix))]
pub(crate) fn os_bytes(s: &OsStr) -> std::borrow::Cow<'_, [u8]> {
    match s.to_string_lossy() {
        std::borrow::Cow::Borrowed(t) => std::borrow::Cow::Borrowed(t.as_bytes()),
        std::borrow::Cow::Owned(t) => std::borrow::Cow::Owned(t.into_bytes()),
    }
}

#[cfg(not(unix))]
pub(crate) fn os_from_bytes(b: &[u8]) -> OsString {
    OsString::from(String::from_utf8_lossy(b).into_owned())
}
