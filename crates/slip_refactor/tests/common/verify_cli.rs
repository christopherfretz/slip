//! `slip verify` on an image a planner accepted, run through the executable
//! as a user would run it (`docs/wp/WP-220.md`, part 2). A case driver calls
//! [`verify_image`] on every converged image. If verify does not accept the
//! image, the planner predicted something verify does not confirm, and
//! [`assert_verifies`] fails the case unless a [`Pin`] states the very
//! shape of the rejection (class `I`, `P1` or `H`); it does not let the
//! case pass silently.
//!
//! The steps are a compilation database over the pre-image, `slip parse`,
//! `slip declare --from <declared text>` and `slip verify --root <pre>
//! --post <post>`, then the report (`spec/verify.md` §7.1).
//!
//! The executable is `$SLIP_BIN` when that is set. Otherwise it is `slip` in
//! the directory above the test binary's `deps/`, which is where the gate's
//! `kiln` step builds it, since it builds `slip_cli`'s tests in the same
//! invocation. There is no skip (WP-220 SF1): no executable, or one older
//! than a source file of the workspace's crates, fails the case with the
//! command that builds it ([`slip_bin`]).
//!
//! The 193/194/195 branches' `migrate_driver.rs` can adopt this as it is:
//! write the pre and post trees, then call [`assert_verifies`] with the
//! rule's `relocate` line, the stayers' keys and the policy's `stay` lines.

use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime};

use slip_model::Digest;
use slip_model::json::{self, Value};

/// The bound on one `slip` command.
const BOUND: Duration = Duration::from_mins(3);

/// One image to verify.
#[derive(Debug, Clone, Copy)]
pub struct Image<'a> {
    /// The pre-image's root, every file of it owned except `dep/`, which is
    /// read-only.
    pub pre: &'a Path,
    /// The post-image's root, laid out as `pre`.
    pub post: &'a Path,
    /// The observers: the main file and its extra front-end words.
    pub observers: &'a [(&'a str, &'a [&'a str])],
    /// The declared text (`spec/verify.md` §2.3): `relocate`, `kept`, … lines.
    pub declared: &'a str,
    /// The stayers, by key: each becomes a `kept` line naming the unit of
    /// that key as `slip units` names it in the post-image (in the
    /// pre-image when the post-image has no unit of that key, for a stayer
    /// whose signature names a mover), appended to `declared`.
    pub kept_keys: &'a [Digest],
    /// The targets of the policy's `stay` lines, as the user wrote them
    /// (WP-220 SF4: the `kept` lines must not come from the planner's own
    /// stay set alone). Each becomes a `kept` line per unit whose name, or
    /// name before its parameter list, is the target: in the post-image if
    /// any unit there has it, else in the pre-image (`slip declare` then
    /// resolves it in the pre-images: a moved stayer is stale). A unit
    /// whose key a line already names is not named twice. A target no unit
    /// of either image is named by is not written: it is a rejection of its
    /// own ([`Rejection::unnamed`]), which only a pin naming it takes, and
    /// the image is still verified with the other lines. Never dropped.
    pub stays: &'a [&'a str],
    /// The language standard, as in `-std=<std>`.
    pub std: &'a str,
}

/// What verify said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// `slip declare` took every line and the verdict is `verified`.
    Verified,
    /// A refusal of a declared line, or a report that is not `verified`.
    Rejected(Rejection),
    /// The run did not finish (a command failed, a tree is missing, no
    /// report): never what a [`Pin`] expects.
    Failed(String),
}

/// A rejection, with what a [`Pin`] compares.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rejection {
    /// The declared line `slip declare` refused, as written; `None` when
    /// it took every line and the rest is the report's.
    pub declare: Option<String>,
    /// The report's observer counts by state, and `indeterminate_only`.
    pub observers: Vec<(String, u64)>,
    /// Every finding group, `(kind, name)`.
    pub groups: Vec<(String, String)>,
    /// Every `agreement.stale` entry, `(direct, kept_via)`.
    pub stale: Vec<(u64, u64)>,
    /// The pre-image's units, `(flags, name)` (`spec/exec.md` §8.9).
    pub pre_units: Vec<(String, String)>,
    /// The policy `stay` targets no unit of either image is named by, so
    /// no `kept` line names them ([`Image::stays`]): the check of those
    /// stayers is not made, which no verdict may hide.
    pub unnamed: Vec<String>,
    /// All of it, for a person.
    pub text: String,
}

impl Rejection {
    fn count(&self, state: &str) -> u64 {
        self.observers.iter().find(|(k, _)| k == state).map_or(0, |(_, n)| *n)
    }
}

/// Whether a unit's `slip units` flags say it has no key a `kept` line can
/// name: indeterminate (`i`) or a fallback key (`f`) (`spec/exec.md` §8.9).
fn keyless(flags: &str) -> bool {
    flags.contains('i') || flags.contains('f')
}

/// The finding kinds that say "cannot decide" (`spec/verify.md` §6).
const INDETERMINATE: &[&str] = &["indeterminate", "derived_indeterminate"];

/// The observer states that are not a comparison's (`spec/verify.md` §7).
const NOT_COMPARED: &[&str] = &["not_parsed", "unverifiable", "never_parsed", "failed"];

/// The class of a pinned case (`docs/wp/WP-220.md`, part 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Verify cannot decide: every finding indeterminate.
    I,
    /// Verify rejects what the planner predicted: a prediction miss or a
    /// verify gap.
    P1,
    /// The harness or tooling, not the planner's prediction.
    H,
}

/// One part of the shape a pin expects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expect {
    /// `finding <kind> <name>`: this finding group.
    Finding(String, String),
    /// `declare <line>`: `slip declare` refuses this line.
    Declare(String),
    /// `stale <name>`: a pre-image unit an observer may be stale for, by
    /// `direct` only (for class `I`, a keyless unit, flag `i` or `f`, that
    /// the report finds `indeterminate`).
    Stale(String),
    /// `kept_via <name>`: a pre-image unit a `kept` line names that an
    /// observer moved (`kept_via`, `spec/verify.md` §9.2): never for class
    /// `I`, whose cause is a unit that has no key to keep.
    KeptVia(String),
    /// `unnamed <target>`: a policy `stay` target no unit is named by
    /// ([`Rejection::unnamed`]).
    Unnamed(String),
}

/// A converged image verify does not accept, known, with the shape of its
/// rejection (WP-220 MF2: a pin made for one cause must not hide another).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub tag: String,
    pub class: Class,
    /// Why, for a person.
    pub why: &'static str,
    pub expect: Vec<Expect>,
}

impl Pin {
    /// Reads `<expect> | <expect> …` (each `finding <kind> <name>`,
    /// `declare <line>`, `stale <name>`, `kept_via <name>` or
    /// `unnamed <target>`).
    pub fn parse_expect(text: &str) -> Result<Vec<Expect>, String> {
        let mut out = Vec::new();
        for part in text.split(" | ").map(str::trim).filter(|p| !p.is_empty()) {
            let (word, rest) = part.split_once(' ').ok_or(format!("`{part}`"))?;
            out.push(match word {
                "finding" => {
                    let (k, n) = rest.split_once(' ').ok_or(format!("`{part}`"))?;
                    Expect::Finding(k.to_owned(), n.to_owned())
                }
                "declare" => Expect::Declare(rest.to_owned()),
                "stale" => Expect::Stale(rest.to_owned()),
                "kept_via" => Expect::KeptVia(rest.to_owned()),
                "unnamed" => Expect::Unnamed(rest.to_owned()),
                _ => {
                    return Err(format!(
                        "`{part}`: not finding, declare, stale, kept_via or unnamed"
                    ));
                }
            });
        }
        Ok(out)
    }

    /// Whether `r` is the rejection this pin states: `Err` says how not.
    ///
    /// - The `stay` targets no unit is named by are those the pin names
    ///   (`unnamed`), no more and no fewer.
    /// - A `declare` refusal is the pin's when the pin names that line.
    /// - Otherwise no observer is in a state that is not a comparison's;
    ///   for class `I`, every observer in `mismatch` is `indeterminate_only`
    ///   and every finding group is indeterminate; for `P1` and `H`, every
    ///   group the pin names is there, and every other group is
    ///   indeterminate.
    /// - A stale entry is allowed only with `direct` at most the number of
    ///   `stale` units the pin names and `kept_via` at most the number of
    ///   `kept_via` units it names (none for class `I`), each a unit of the
    ///   pre-image (for class `I`, a keyless one, flag `i` or `f`, that the
    ///   report finds `indeterminate`).
    pub fn matches(&self, r: &Rejection) -> Result<(), String> {
        let unnamed: Vec<&String> = self
            .expect
            .iter()
            .filter_map(|e| if let Expect::Unnamed(t) = e { Some(t) } else { None })
            .collect();
        for t in &r.unnamed {
            if !unnamed.contains(&t) {
                return Err(format!(
                    "no unit is named by the stay target `{t}`; the pin does not name it"
                ));
            }
        }
        for t in &unnamed {
            if !r.unnamed.contains(t) {
                return Err(format!(
                    "the pin names the stay target `{t}`, which a unit is named by"
                ));
            }
        }
        let declares: Vec<&String> = self
            .expect
            .iter()
            .filter_map(|e| if let Expect::Declare(l) = e { Some(l) } else { None })
            .collect();
        if let Some(line) = &r.declare {
            return if declares.contains(&line) {
                Ok(())
            } else {
                Err(format!("slip declare refuses `{line}`, which the pin does not name"))
            };
        }
        if let Some(l) = declares.first() {
            return Err(format!("the pin names the refusal of `{l}`; slip declare took it"));
        }
        for s in NOT_COMPARED {
            if r.count(s) > 0 {
                return Err(format!("observers in state {s}: {}", r.count(s)));
            }
        }
        let named: Vec<(&String, &String)> = self
            .expect
            .iter()
            .filter_map(|e| if let Expect::Finding(k, n) = e { Some((k, n)) } else { None })
            .collect();
        match self.class {
            Class::I => {
                if !named.is_empty() {
                    return Err("a class I pin names no finding".to_owned());
                }
                let (mm, io) = (r.count("mismatch"), r.count("indeterminate_only"));
                if mm != io {
                    return Err(format!("{mm} observers in mismatch, {io} indeterminate only"));
                }
            }
            Class::P1 | Class::H => {
                if named.is_empty()
                    && !self.expect.iter().any(|e| {
                        matches!(e, Expect::Stale(_) | Expect::KeptVia(_) | Expect::Unnamed(_))
                    })
                {
                    return Err(
                        "a P1 or H pin names its finding, refusal, stale unit or unnamed target"
                            .to_owned(),
                    );
                }
                for (k, n) in &named {
                    if !r.groups.iter().any(|(gk, gn)| gk == *k && gn == *n) {
                        return Err(format!("no finding group `{k} {n}`"));
                    }
                }
            }
        }
        for (k, n) in &r.groups {
            if !INDETERMINATE.contains(&k.as_str()) && !named.contains(&(k, n)) {
                return Err(format!("a finding group the pin does not name: `{k} {n}`"));
            }
        }
        self.stale_matches(r)
    }

    /// The stale part of [`Pin::matches`].
    fn stale_matches(&self, r: &Rejection) -> Result<(), String> {
        let stale: Vec<&String> = self
            .expect
            .iter()
            .filter_map(|e| if let Expect::Stale(n) = e { Some(n) } else { None })
            .collect();
        for name in &stale {
            // Two units may share a name (one per key); one keyless one is enough.
            let units: Vec<&String> =
                r.pre_units.iter().filter(|(_, n)| n == *name).map(|(f, _)| f).collect();
            if units.is_empty() {
                return Err(format!("the stale unit `{name}` is no unit of the pre-image"));
            }
            let found = r.groups.iter().any(|(k, n)| k == "indeterminate" && n == *name);
            if self.class == Class::I && !(found && units.iter().any(|f| keyless(f))) {
                return Err(format!(
                    "the stale unit `{name}` of a class I pin is not keyless (flag `i` or `f`) \
                     and indeterminate in the report"
                ));
            }
        }
        let moved: Vec<&String> = self
            .expect
            .iter()
            .filter_map(|e| if let Expect::KeptVia(n) = e { Some(n) } else { None })
            .collect();
        if self.class == Class::I && !moved.is_empty() {
            return Err("a class I pin names no moved kept unit (`kept_via`)".to_owned());
        }
        for name in &moved {
            if !r.pre_units.iter().any(|(_, n)| n == *name) {
                return Err(format!("the kept unit `{name}` is no unit of the pre-image"));
            }
        }
        for &(direct, kept_via) in &r.stale {
            if direct > stale.len() as u64 || kept_via > moved.len() as u64 {
                return Err(format!(
                    "stale direct {direct} kept_via {kept_via}; the pin allows direct {} ({stale:?}), kept_via {} ({moved:?})",
                    stale.len(),
                    moved.len()
                ));
            }
        }
        Ok(())
    }
}

/// The newest modification time of a file under `dir`, recursively.
fn newest(dir: &Path, best: &mut Option<(SystemTime, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() {
            newest(&e.path(), best);
        } else if let Ok(m) = e.metadata().and_then(|m| m.modified())
            && best.as_ref().is_none_or(|(b, _)| m > *b)
        {
            *best = Some((m, e.path()));
        }
    }
}

/// The newest source the `slip` executable is built from: a file under
/// `crates/*/src`, a `crates/*/Cargo.toml` or `build.rs`, `resource/`
/// (embedded), `Cargo.lock`, and the same of each Kiln crate `Cargo.lock`
/// names (`kiln/crates/<name>`: every one is in the executable's graph,
/// through `slip_kiln`).
fn newest_source() -> Option<(SystemTime, PathBuf)> {
    let ws = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut best = None;
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(ws.join("crates"))
        .map(|rd| rd.flatten().map(|c| c.path()).collect())
        .unwrap_or_default();
    let lock = std::fs::read_to_string(ws.join("Cargo.lock")).unwrap_or_default();
    for l in lock.lines() {
        if let Some(name) = l.strip_prefix("name = \"kiln_").and_then(|r| r.strip_suffix('"')) {
            dirs.push(ws.join("kiln/crates").join(format!("kiln_{name}")));
        }
    }
    {
        for c in &dirs {
            newest(&c.join("src"), &mut best);
            for f in ["Cargo.toml", "build.rs"] {
                if let Ok(m) = std::fs::metadata(c.join(f)).and_then(|m| m.modified())
                    && best.as_ref().is_none_or(|(b, _)| m > *b)
                {
                    best = Some((m, c.join(f)));
                }
            }
        }
    }
    newest(&ws.join("resource"), &mut best);
    if let Ok(m) = std::fs::metadata(ws.join("Cargo.lock")).and_then(|m| m.modified())
        && best.as_ref().is_none_or(|(b, _)| m > *b)
    {
        best = Some((m, ws.join("Cargo.lock")));
    }
    best
}

/// Whether `bin` is at least as new as every source it is built from
/// ([`newest_source`]): `Err` names the newer source.
pub fn check_fresh(bin: &Path) -> Result<(), String> {
    let built = std::fs::metadata(bin)
        .and_then(|m| m.modified())
        .map_err(|e| format!("{}: {e}", bin.display()))?;
    match newest_source() {
        Some((t, src)) if t > built => Err(format!(
            "{} is older than {}: rebuild it (cargo build -p slip_cli --bin slip)",
            bin.display(),
            src.display()
        )),
        _ => Ok(()),
    }
}

/// The `slip` executable: `slip_bin_var` (`$SLIP_BIN`) when given, else
/// `slip` beside the test binary's `deps/`. `Err` when there is none or it
/// is stale ([`check_fresh`]).
pub fn locate_bin(slip_bin_var: Option<std::ffi::OsString>) -> Result<PathBuf, String> {
    let p = if let Some(p) = slip_bin_var {
        PathBuf::from(p)
    } else {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        exe.parent().and_then(Path::parent).ok_or("no target directory")?.join("slip")
    };
    if !p.is_file() {
        return Err(format!(
            "no slip executable at {} (set SLIP_BIN, or cargo build -p slip_cli --bin slip)",
            p.display()
        ));
    }
    check_fresh(&p)?;
    Ok(p)
}

/// [`locate_bin`] of `$SLIP_BIN`, once per process; a failure fails the
/// case (WP-220 SF1: a missing or stale executable must not pass a case,
/// and there is no skip).
pub fn slip_bin() -> PathBuf {
    static BIN: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    match BIN.get_or_init(|| locate_bin(std::env::var_os("SLIP_BIN"))) {
        Ok(p) => p.clone(),
        Err(e) => panic!("WP-220: {e}"),
    }
}

struct Out {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

fn reader(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = r.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn wait_bounded(child: &mut Child) -> Result<ExitStatus, String> {
    let deadline = Instant::now() + BOUND;
    let mut pause = Duration::from_millis(1);
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Ok(status);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("did not finish within {BOUND:?}"));
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(25));
    }
}

fn run(bin: &Path, dir: &Path, args: &[&str]) -> Result<Out, String> {
    let mut cmd = Command::new(bin);
    cmd.args(args).current_dir(dir);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("cannot start {cmd:?}: {e}"))?;
    let stdout = reader(child.stdout.take().expect("piped"));
    let stderr = reader(child.stderr.take().expect("piped"));
    let status = wait_bounded(&mut child).map_err(|e| format!("slip {args:?}: {e}"))?;
    Ok(Out {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

fn json_string(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn utf8(p: &Path) -> Result<&str, String> {
    p.to_str().ok_or_else(|| format!("{}: not UTF-8", p.display()))
}

/// Runs `slip verify` on `img`, with its databases, store and report under
/// `work` (made here, removed when the image verifies).
pub fn verify_image(work: &Path, img: &Image<'_>) -> Outcome {
    let bin = slip_bin();
    match try_verify(&bin, work, img) {
        Ok(o) => {
            if o == Outcome::Verified {
                let _ = std::fs::remove_dir_all(work);
            }
            o
        }
        Err(e) => Outcome::Failed(format!("the run failed: {e}")),
    }
}

/// One unit as `slip units` prints it: `(key prefix, flags, [<kind>] <name>,
/// <name>)` (`spec/exec.md` §8.9).
type UnitLine = (String, String, String, String);

fn units(
    bin: &Path,
    work: &Path,
    plan: &str,
    image: [&str; 4],
    post: bool,
) -> Result<Vec<UnitLine>, String> {
    let mut args = vec!["units", "--plan", plan, "--store", "store"];
    args.extend(image);
    if post {
        args.push("--post-image");
    }
    let out = run(bin, work, &args)?;
    if out.status.code() != Some(0) {
        return Err(format!("slip units: {}", out.stderr.trim()));
    }
    // `<key, 16 hex> <kind> <class> <flags> <name>` (`spec/exec.md` §8.9).
    Ok(out
        .stdout
        .lines()
        .filter_map(|l| {
            let mut w = l.splitn(5, ' ');
            // The entity as `[<kind>] <text>` (§2.3): units of two kinds
            // can share a name (`typedef struct F F;`).
            let key = w.next()?.to_owned();
            let kind = w.next()?;
            let _class = w.next()?;
            let flags = w.next()?.to_owned();
            let name = w.next()?.to_owned();
            Some((key, flags, format!("[{kind}] {name}"), name))
        })
        .collect())
}

/// The `kept` entities, `[<kind>] <name>`, each once: of each stayer key,
/// as `slip units` names it in the post-image, else in the pre-image (a
/// stayer whose signature names a mover has another key in the
/// post-image); then of each policy `stay` target ([`Image::stays`]).
fn kept_names(
    img: &Image<'_>,
    pre_units: &[UnitLine],
    post_units: &[UnitLine],
) -> Result<(Vec<String>, Vec<String>), String> {
    let mut names: Vec<String> = Vec::new();
    // The keys a line names already: `slip declare` refuses a second line
    // for one unit (a block-scope `extern` and its namespace's declaration
    // are one unit under two names).
    let mut keys: Vec<String> = Vec::new();
    let mut push = |u: &UnitLine| {
        if !keys.contains(&u.0) && !names.contains(&u.2) {
            keys.push(u.0.clone());
            names.push(u.2.clone());
        }
    };
    for k in img.kept_keys {
        let hex = k.to_string();
        let of_key = |us| -> Option<&UnitLine> {
            <[UnitLine]>::iter(us).find(|(key, ..)| hex.starts_with(key.as_str()))
        };
        let Some(unit) = of_key(post_units).or_else(|| of_key(pre_units)) else {
            return Err(format!("the stayer {hex} is no unit of either image"));
        };
        push(unit);
    }
    let mut unnamed = Vec::new();
    for t in img.stays {
        let t = t.strip_prefix("::").unwrap_or(t).trim();
        let hits = |us: &[UnitLine]| -> Vec<UnitLine> {
            us.iter()
                .filter(|u| u.3 == t || (!t.contains('(') && u.3.split('(').next() == Some(t)))
                .cloned()
                .collect()
        };
        let mut found = hits(post_units);
        if found.is_empty() {
            found = hits(pre_units);
        }
        if found.is_empty() && !unnamed.iter().any(|u| u == t) {
            unnamed.push(t.to_owned());
        }
        for u in &found {
            push(u);
        }
    }
    Ok((names, unnamed))
}

#[allow(clippy::too_many_lines, reason = "the five commands of one image, in order")]
fn try_verify(bin: &Path, work: &Path, img: &Image<'_>) -> Result<Outcome, String> {
    let _ = std::fs::remove_dir_all(work);
    std::fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    let pre = std::fs::canonicalize(img.pre).map_err(|e| format!("{}: {e}", img.pre.display()))?;
    let post =
        std::fs::canonicalize(img.post).map_err(|e| format!("{}: {e}", img.post.display()))?;
    let (pre_s, post_s) = (utf8(&pre)?, utf8(&post)?);
    let entries: Vec<String> = img
        .observers
        .iter()
        .map(|(main, words)| {
            let mut cmd = format!("clang++ -std={} -I. -Idep", img.std);
            for w in *words {
                cmd.push(' ');
                cmd.push_str(w);
            }
            cmd.push_str(" -c ");
            cmd.push_str(main);
            format!(
                "{{\"directory\": {}, \"file\": {}, \"command\": {}}}",
                json_string(pre_s),
                json_string(main),
                json_string(&cmd)
            )
        })
        .collect();
    std::fs::write(work.join("cdb.json"), format!("[\n{}\n]\n", entries.join(",\n")))
        .map_err(|e| e.to_string())?;
    let out = run(bin, work, &["parse", "--db", "cdb.json", "--store", "store", "-j", "1"])?;
    if out.status.code() != Some(0) {
        return Err(format!("slip parse: {}", out.stderr.trim()));
    }
    let plan = out
        .stdout
        .lines()
        .find_map(|l| l.strip_prefix("plan "))
        .ok_or("slip parse printed no plan")?
        .to_owned();
    let image = ["--root", pre_s, "--post", post_s];
    let pre_units = units(bin, work, &plan, image, false)?;
    let mut declared = img.declared.to_owned();
    let mut unnamed = Vec::new();
    if !img.kept_keys.is_empty() || !img.stays.is_empty() {
        let post_units = units(bin, work, &plan, image, true)?;
        let (names, not_named) = kept_names(img, &pre_units, &post_units)?;
        for name in names {
            let _ = writeln!(declared, "kept {name}");
        }
        unnamed = not_named;
    }
    std::fs::write(work.join("declared.txt"), &declared).map_err(|e| e.to_string())?;
    let pre_units: Vec<(String, String)> =
        pre_units.into_iter().map(|(_, flags, _, name)| (flags, name)).collect();
    let dep = pre.join("dep");
    let dep_s = utf8(&dep)?;
    let mut args = vec!["declare", "--plan", &plan, "--store", "store", "--from", "declared.txt"];
    args.extend(["--out", "d.decl", "--owned", pre_s]);
    if dep.is_dir() {
        args.extend(["--readonly", dep_s]);
    }
    args.extend(image);
    let out = run(bin, work, &args)?;
    // A `relocate` whose entity no pre-image has: the rule applies to
    // nothing, and the image must be the pre-image (verify with no rule).
    let no_root = out.status.code() == Some(1)
        && out.stderr.contains("declared.txt:1: no unit: no unit of the pre-images is named");
    if out.status.code() == Some(1) && !no_root {
        // `slip: declared.txt:<n>: <kind>: <detail>` (`spec/exec.md` §8.8).
        let line = out
            .stderr
            .split_once("declared.txt:")
            .and_then(|(_, r)| r.split(':').next()?.parse::<usize>().ok())
            .and_then(|n| declared.lines().nth(n.checked_sub(1)?))
            .ok_or_else(|| format!("slip declare: {}", out.stderr.trim()))?;
        return Ok(Outcome::Rejected(Rejection {
            declare: Some(line.trim().to_owned()),
            pre_units,
            unnamed,
            text: format!("slip declare: {}; work {}", out.stderr.trim(), work.display()),
            ..Rejection::default()
        }));
    }
    if out.status.code() != Some(0) && !no_root {
        return Err(format!("slip declare: {:?}: {}", out.status.code(), out.stderr.trim()));
    }
    let mut args = vec!["verify", "--plan", &plan, "--store", "store", "--round", "1"];
    if !no_root {
        args.extend(["--declared", "d.decl"]);
    }
    args.extend(image);
    args.extend(["--findings", "100000", "--locate", "100", "--report", "rep.json"]);
    let out = run(bin, work, &args)?;
    if !matches!(out.status.code(), Some(0 | 1)) {
        return Err(format!("slip verify: {:?}: {}", out.status.code(), out.stderr.trim()));
    }
    let bytes = std::fs::read(work.join("rep.json")).map_err(|e| format!("the report: {e}"))?;
    let report = json::parse(&bytes).map_err(|e| format!("the report: {e:?}"))?;
    let verdict = report.get("verdict").and_then(Value::as_str).unwrap_or("?");
    if verdict == "verified" && unnamed.is_empty() {
        return Ok(Outcome::Verified);
    }
    let mut r = rejection(&report);
    r.pre_units = pre_units;
    r.unnamed = unnamed;
    r.text = format!(
        "verdict {verdict}; {}; stay targets no unit is named by {:?}; work {}",
        r.text,
        r.unnamed,
        work.display()
    );
    Ok(Outcome::Rejected(r))
}

/// What a report that is not `verified` says: the observer states, the
/// finding groups, the not-verified messages, and the stale observers
/// (`agreement.stale`, `spec/verify.md` §9.2).
fn rejection(report: &Value) -> Rejection {
    let observers: Vec<(String, u64)> = report
        .get("observers")
        .and_then(Value::as_object)
        .unwrap_or(&[])
        .iter()
        .filter(|(k, v)| k != "plan" && k != "selected" && v.as_u64().is_some_and(|n| n > 0))
        .map(|(k, v)| (k.clone(), v.as_u64().unwrap_or(0)))
        .collect();
    let groups: Vec<(String, String)> = report
        .get("findings")
        .and_then(|f| f.get("groups"))
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .map(|g| {
            let s = |k: &str| g.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
            (s("kind"), s("name"))
        })
        .collect();
    let messages: Vec<String> = report
        .get("not_verified")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .take(4)
        .filter_map(|n| {
            let st = n.get("state").and_then(Value::as_str)?;
            let m = n.get("message").and_then(Value::as_str).unwrap_or_default();
            Some(format!("{st}: {m}"))
        })
        .collect();
    let stale: Vec<(u64, u64)> = report
        .get("agreement")
        .and_then(|a| a.get("stale"))
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .map(|s| {
            let n = |k: &str| s.get(k).and_then(Value::as_u64).unwrap_or(u64::MAX);
            (n("direct"), n("kept_via"))
        })
        .collect();
    let shown: Vec<String> = groups.iter().take(8).map(|(k, n)| format!("{k} {n}")).collect();
    let text =
        format!("observers {observers:?}; findings {shown:?}; {messages:?}; stale {stale:?}");
    Rejection { declare: None, observers, groups, stale, text, ..Rejection::default() }
}

/// The shape of `r` as a pin's expects would state it, for a person
/// writing one (`SLIP_P1_LIST=1`): every non-indeterminate group, the
/// refused line, and the keyless pre-image units when an observer is stale.
pub fn shape(r: &Rejection) -> String {
    let unnamed = r.unnamed.iter().fold(String::new(), |mut o, t| {
        let _ = write!(o, " | unnamed {t}");
        o
    });
    if let Some(l) = &r.declare {
        return format!("declare {l}{unnamed}");
    }
    let mut parts: Vec<String> = r
        .groups
        .iter()
        .filter(|(k, _)| !INDETERMINATE.contains(&k.as_str()))
        .map(|(k, n)| format!("finding {k} {n}"))
        .collect();
    if !r.stale.is_empty() {
        let keyless: Vec<&String> = r
            .pre_units
            .iter()
            .filter(|(f, n)| {
                keyless(f) && r.groups.iter().any(|(k, g)| k == "indeterminate" && g == n)
            })
            .map(|(_, n)| n)
            .collect();
        parts.push(format!("stale? {:?} keyless {keyless:?}", r.stale));
    }
    parts.extend(r.unnamed.iter().map(|t| format!("unnamed {t}")));
    let io = (r.count("mismatch"), r.count("indeterminate_only"));
    format!("io {io:?} | {}", parts.join(" | "))
}

/// Runs [`verify_image`] and fails the case unless verify accepts the
/// image, or a pin in `pins` names the case and [`Pin::matches`] the
/// rejection. A pinned case must still be rejected (the case fails once
/// verify accepts it, so that the pin is removed), and is counted on
/// standard error, `known <tag>: <why>`, not passed silently. A run that
/// failed satisfies no pin. `SLIP_P1_LIST=1` prints every rejection's
/// [`shape`] (`P1 new <tag>` or `P1 pinned <tag>`), and `P1 accepted <tag>`
/// for a pinned case verify accepts, instead of failing, to
/// survey a driver's cases in one run; never set in the gate.
pub fn assert_verifies(
    tag: &str,
    work: &Path,
    img: &Image<'_>,
    pins: &[Pin],
    context: &dyn Fn() -> String,
) {
    let pin = pins.iter().find(|p| p.tag == tag);
    let list = std::env::var_os("SLIP_P1_LIST").is_some_and(|v| v == "1");
    let declared = || std::fs::read_to_string(work.join("declared.txt")).unwrap_or_default();
    match (verify_image(work, img), pin) {
        (Outcome::Verified, None) => {}
        (Outcome::Verified, Some(p)) if list => eprintln!("P1 accepted {tag}: {}", p.why),
        (Outcome::Verified, Some(p)) => panic!(
            "{tag}: slip verify now accepts the image of this pinned case ({}): remove the pin",
            p.why
        ),
        (Outcome::Failed(why), _) => {
            panic!("{tag}: {why}\ndeclared:\n{}\n{}", declared(), context())
        }
        (Outcome::Rejected(r), _) if list => {
            let state = if pin.is_some() { "pinned" } else { "new" };
            eprintln!("P1 {state} {tag}: {} || {}", shape(&r), r.text);
        }
        (Outcome::Rejected(r), Some(p)) => match p.matches(&r) {
            Ok(()) => {
                eprintln!("known {tag}: {}: {}", p.why, r.text);
                let _ = std::fs::remove_dir_all(work);
            }
            Err(e) => panic!(
                "{tag}: the rejection is not the pinned one ({}): {e}\n{}\ndeclared:\n{}\n{}",
                p.why,
                r.text,
                declared(),
                context()
            ),
        },
        (Outcome::Rejected(r), None) => panic!(
            "{tag}: P1 (prediction miss): the planner converged, slip verify does not accept the image: {}\ndeclared:\n{}\n{}",
            r.text,
            declared(),
            context()
        ),
    }
}
