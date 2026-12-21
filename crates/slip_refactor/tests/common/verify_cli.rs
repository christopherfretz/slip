//! `slip verify` on an image a planner accepted, run through the executable
//! as a user would run it (`docs/wp/WP-220.md`, part 2). A case driver calls
//! [`verify_image`] on every converged image. If verify does not accept the
//! image, the planner predicted something verify does not confirm, and
//! [`assert_verifies`] fails the case unless a [`Pin`] states the exact
//! signature of the rejection (class `I`, `P1`, `H` or `K`); it does not let
//! the case pass silently.
//!
//! The steps are a compilation database over the pre-image, `slip parse`,
//! `slip declare --from <declared text>` and `slip verify --root <pre>
//! --post <post>`, then the report (`spec/verify.md` §7.1), read whole into
//! a [`Rejection`]'s signature (WP-220 fix round 2, design-220r §4).
//!
//! The executable is `CARGO_BIN_EXE_slip` (WP-220 fix round 2, design 220r
//! §6): the target that runs these images, `slip_cli`'s
//! `relocate_render_verify`, is built by Cargo with `slip` under the same
//! fingerprints, so the executable it runs is never older than its sources.
//! A target of another package has no such executable ([`slip_bin`] fails
//! the case; `slip_refactor`'s `relocate_render` never verifies).
//!
//! The 193/194/195 branches' `migrate_driver.rs` can adopt this from a
//! `slip_cli` test target: write the pre and post trees, then call [`assert_verifies`] with the
//! rule's `relocate` line, the stayers' keys and the policy's `stay` lines.

use super::proc;
#[path = "../../../slip_cli/tests/common/every_cause.rs"]
mod every_cause;
use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus, Stdio};
use std::time::{Duration, Instant};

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
    /// The stayers, by unit id (the planner's `StaySetPart.kept`, and
    /// `local_unit_key` of each `local_kept` entry: design 224r §2): each
    /// becomes a line `stayer @<id>`, verbatim, appended
    /// to `declared` (WP-220 fix round 4, design 220r2 §2; [`stayer_lines`]).
    /// The harness decides nothing about a key: `slip declare` binds it to
    /// the pre-image unit of that key and writes its cover, and verify proves
    /// it or rejects the run. Every key has a line of `slip declare`'s output
    /// or an `unbound no_unit @<key16>` line, or the outcome is `Failed`
    /// ([`planner_keys_lined`]).
    pub kept_keys: &'a [Digest],
    /// The targets of the policy's `stay` lines, as the user wrote them
    /// (WP-220 SF4: the stayers must not come from the planner's own stay
    /// set alone). Each binds pre-image units as the fold binds it
    /// ([`bind`], design 224r §5: `slip units --name`, else a byte-equal
    /// display name, ledgered until Kiln's designated-members query,
    /// `docs/requests/kiln-workarounds.md` row 83), one `stayer @<unit id>`
    /// line per unit no line names yet. A target that binds no pre-image
    /// unit is `unbound no_unit <target>` in the signature, which only a pin
    /// naming it takes; the image is still verified with the other lines.
    /// Never dropped.
    pub stays: &'a [&'a str],
    /// The language standard, as in `-std=<std>`.
    pub std: &'a str,
}

/// What verify said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// `slip declare` took every line and the verdict is `verified`.
    Verified,
    /// A refusal of a declared line, a `stay` target not bound, or a report
    /// that is not `verified`: its exact signature.
    Rejected(Rejection),
    /// The run did not finish (a command failed, a tree is missing, no
    /// report), or its report cannot be read exactly (a member the
    /// signature does not read, a list with a remainder): never what a
    /// [`Pin`] expects.
    Failed(String),
}

/// A rejection: its signature (design-220r §4), the sorted lines
///
/// ```text
/// declare <error kind> <line as written>        slip declare refused a line; only `unbound` lines follow
/// unbound no_unit <target>                     a policy stay target (or `@<key16>`) that binds no pre-image unit
/// verdict <not_verified|incomplete>
/// observers <state>=<n> …                       every state not 0, and indeterminate_only
/// finding <kind> <observers> <name>             every group, indeterminate ones included
/// stale <rule> <main> left <key16|-> <name>     an entity a stale pair's `direct` counts
/// stale <rule> <main> moved <key16> <name>      an entity a stale pair's `kept_via` counts
/// kept <unheld|unfit> <key16> <name|->          a kept key no observer held, or of an unfit kind
/// ownership <split|merge|…> <name>              every conflict (§9.6)
/// ownership unkeyable <kind> <name>
/// ownership pending <main> <causes>
/// names_changed <name>
/// unmarked_invalid observers=<n> declarations=<n>
/// verified_by_outcome <main> keys=<n>          an observer of the outcome tier (WP-342)
/// ```
///
/// `<main>` relative to the pre-image's root.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rejection {
    /// The signature, sorted (a multiset: two equal lines are two).
    pub lines: Vec<String>,
    /// All of it, for a person.
    pub text: String,
}

impl Rejection {
    /// The count of observers in `state`, from the `observers` line.
    fn count(&self, state: &str) -> u64 {
        self.lines
            .iter()
            .filter_map(|l| l.strip_prefix("observers "))
            .flat_map(str::split_whitespace)
            .filter_map(|w| w.split_once('='))
            .find(|(k, _)| *k == state)
            .and_then(|(_, n)| n.parse().ok())
            .unwrap_or(0)
    }
}

/// The finding kinds that say "cannot decide" (`spec/verify.md` §6).
const INDETERMINATE: &[&str] = &["indeterminate", "derived_indeterminate"];

/// The observer states that are not a comparison's (`spec/verify.md` §7).
const NOT_COMPARED: &[&str] = &["not_parsed", "unverifiable", "never_parsed", "failed"];

/// The first words of a signature's lines.
const WORDS: &[&str] = &[
    "declare",
    "unbound",
    "verdict",
    "observers",
    "finding",
    "stale",
    "kept",
    "ownership",
    "names_changed",
    "unmarked_invalid",
    "verified_by_outcome",
];

/// The class of a pinned case (`docs/wp/WP-220.md`, part 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Verify cannot decide: every line of the signature is a `verdict`,
    /// `observers`, indeterminate `finding` or keyless `stale … left -`
    /// line.
    I,
    /// Verify rejects what the planner predicted: a prediction miss or a
    /// verify gap.
    P1,
    /// The harness or tooling, not the planner's prediction.
    H,
    /// A right image rejected through a Kiln defect; the pin's cause names
    /// the Kiln work package, and a test asserts the right outcome under
    /// `#[ignore = "Kiln: …"]`.
    K,
}

/// Whether `line` is one a class `I` signature may hold: `verdict`,
/// `observers`, an indeterminate `finding`, a `stale … left -` line (an
/// entity whose key carries a cause), or a `verified_by_outcome` line (an
/// observer whose findings are all waived indeterminate ones, WP-342).
fn indeterminate_line(line: &str) -> bool {
    let w: Vec<&str> = line.splitn(6, ' ').collect();
    match w[0] {
        "verdict" | "observers" | "verified_by_outcome" => true,
        "finding" => w.get(1).is_some_and(|k| INDETERMINATE.contains(k)),
        "stale" => w.get(3) == Some(&"left") && w.get(4) == Some(&"-"),
        _ => false,
    }
}

/// A converged image verify does not accept, known, with the signature of
/// its rejection (WP-220 MF1, MF2: a pin made for one cause must not hide
/// another; fix round 2: equal as sorted line sets, nothing else).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub tag: String,
    pub class: Class,
    /// Why, for a person.
    pub why: &'static str,
    /// The signature, sorted ([`Pin::parse_expect`]).
    pub lines: Vec<String>,
}

impl Pin {
    /// Reads `<line> | <line> …`, each a signature line ([`Rejection`]),
    /// sorted.
    pub fn parse_expect(text: &str) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        for part in text.split(" | ").map(str::trim).filter(|p| !p.is_empty()) {
            let word = part.split(' ').next().unwrap_or_default();
            if !WORDS.contains(&word) {
                return Err(format!("`{part}`: not a signature line ({})", WORDS.join(", ")));
            }
            out.push(part.to_owned());
        }
        out.sort();
        Ok(out)
    }

    /// Whether the pin's lines fit its class: for `I`, every line is one
    /// [`indeterminate_line`] allows; for `P1`, `H` and `K`, at least one is
    /// not (WP-220 m9: a class `I` pin cannot hide a definite line).
    pub fn check_class(&self) -> Result<(), String> {
        match self.class {
            Class::I => match self.lines.iter().find(|l| !indeterminate_line(l)) {
                Some(l) => Err(format!("a class I pin holds a definite line: `{l}`")),
                None => Ok(()),
            },
            Class::P1 | Class::H | Class::K => {
                if self.lines.iter().all(|l| indeterminate_line(l)) {
                    Err(format!(
                        "a {:?} pin names a definite line (a finding, a keyed stale entity, a kept key, an ownership conflict, a refusal or an unbound target)",
                        self.class
                    ))
                } else {
                    Ok(())
                }
            }
        }
    }

    /// Whether `r` is the rejection this pin states: `Err` says how not.
    /// The pin fits its class ([`Pin::check_class`]), no observer is in a
    /// state that is not a comparison's, and the signatures are equal as
    /// sorted line sets.
    pub fn matches(&self, r: &Rejection) -> Result<(), String> {
        self.check_class()?;
        for s in NOT_COMPARED {
            if r.count(s) > 0 {
                return Err(format!("observers in state {s}: {}", r.count(s)));
            }
        }
        let mut pin = self.lines.clone();
        pin.sort();
        let mut got = r.lines.clone();
        got.sort();
        if pin == got {
            return Ok(());
        }
        let (mut extra, mut missing) = (Vec::new(), Vec::new());
        let (mut at_got, mut at_pin) = (0, 0);
        while at_got < got.len() || at_pin < pin.len() {
            match (got.get(at_got), pin.get(at_pin)) {
                (Some(have), Some(want)) if have == want => {
                    (at_got, at_pin) = (at_got + 1, at_pin + 1);
                }
                (Some(have), Some(want)) if have < want => {
                    extra.push(have.as_str());
                    at_got += 1;
                }
                (Some(have), None) => {
                    extra.push(have.as_str());
                    at_got += 1;
                }
                (_, Some(want)) => {
                    missing.push(want.as_str());
                    at_pin += 1;
                }
                (None, None) => break,
            }
        }
        Err(format!(
            "the rejection has lines the pin does not: {extra:?}; the pin has lines the rejection does not: {missing:?}"
        ))
    }
}

/// The `slip` executable Cargo built for this package's integration tests
/// (`CARGO_BIN_EXE_slip`, design 220r §6). PANICS in a package with no
/// `slip` binary: there is no skip (WP-220 SF1), and no executable is
/// looked for anywhere else.
pub fn slip_bin() -> PathBuf {
    match option_env!("CARGO_BIN_EXE_slip") {
        Some(p) => PathBuf::from(p),
        None => panic!(
            "WP-220: this target has no `slip` executable (run `slip_cli`'s relocate_render_verify)"
        ),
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
    let mut cmd = proc::program(bin);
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
    verify_image_with_rebuilt(work, img, conventional_rebuilt(img))
}

/// Verify with the same rebuilt roots the planner used for this fixture.
pub fn verify_image_with_rebuilt(work: &Path, img: &Image<'_>, rebuilt: &[&str]) -> Outcome {
    let bin = slip_bin();
    match try_verify_with_rebuilt(&bin, work, img, rebuilt) {
        Ok(o) => {
            if o == Outcome::Verified {
                let _ = std::fs::remove_dir_all(work);
            }
            o
        }
        Err(e) => Outcome::Failed(format!("the run failed: {e}")),
    }
}

/// One unit of an image as `slip units --fields` prints it (`spec/exec.md`
/// §8.9, design 224r §2): a line per unit id (a TU-local unit has one per
/// file it is declared in).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// The unit id, 64 hexadecimal digits, or `-` (a TU-local unit declared
    /// in no file has none).
    pub id: String,
    /// The `KeyId`, 64 hexadecimal digits.
    pub key: String,
    /// `KeyKind`'s name (`namespace`, `class`, `function`, …).
    pub kind: String,
    /// `-`, `i`, `f` or `if`.
    pub flags: String,
    /// The rendered designator (`224r` §1.1), or `-`.
    pub designator: String,
    /// The file of a TU-local unit, or `-`.
    pub file: String,
    /// The display name (`spec/verify.md` §6.1).
    pub name: String,
}

impl Unit {
    /// Reads a `--fields` line: `<unit id>\t<KeyId>\t<kind>\t<class>\t<flags>\t
    /// <designator>\t<file>\t<name>`.
    pub fn parse(line: &str) -> Option<Unit> {
        let mut w = line.splitn(8, '\t');
        let id = w.next()?.to_owned();
        let key = w.next()?.to_owned();
        let kind = w.next()?.to_owned();
        let _class = w.next()?;
        let flags = w.next()?.to_owned();
        let designator = w.next()?.to_owned();
        let file = w.next()?.to_owned();
        let name = w.next()?.to_owned();
        Some(Unit { id, key, kind, flags, designator, file, name })
    }
}

/// `slip units --fields` over the pre-image, with `--name <t>` when `name`
/// is given: the units a policy name target `t` binds, as the fold binds it
/// (`slip_model::designator::Index`, design 224r §1.3 step 3, §5). Never the
/// post-image: a `stay` target names pre-image units.
fn units(
    bin: &Path,
    work: &Path,
    plan: &str,
    image: [&str; 4],
    name: Option<&str>,
) -> Result<Vec<Unit>, String> {
    let mut args = vec!["units", "--fields", "--plan", plan, "--store", "store"];
    args.extend(image);
    if let Some(t) = name {
        args.extend(["--name", t]);
    }
    let out = run(bin, work, &args)?;
    if out.status.code() != Some(0) {
        return Err(format!("slip units: {}", out.stderr.trim()));
    }
    out.stdout
        .lines()
        .map(|l| Unit::parse(l).ok_or_else(|| format!("slip units: a line `{l}`")))
        .collect()
}

/// A line the harness adds to the declared text, and what it stands for:
/// `@<key16>` for a stayer key, the target for a policy `stay` line.
pub type KeptLine = (String, String);

/// What a policy `stay` target binds in the pre-image (design 224r §5,
/// ledger row 83).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Binding {
    /// A name target: the unit ids `slip units --name <t>` lists, the fold's
    /// own binding (every overload, every function template of the name,
    /// the inline namespace set, block-scope and hidden-friend entities,
    /// TU-local units in every file).
    Name(Vec<String>),
    /// A label target (no designator hit): the unit ids of the units whose
    /// display name is byte-equal to the target. Interim until Kiln's KQ2
    /// (WP-3872; ledger row 83).
    Label(Vec<String>),
    /// A unit-id target `@<hex>` (`spec/migrate.md` §7): the hex as written. The
    /// harness binds nothing itself: the line `stayer @<hex>` goes to `slip declare`,
    /// whose resolver is the fold's (`unit_ref::resolve`, design 224r §2); a hex that
    /// names no unit is `slip declare`'s refusal.
    Id(String),
    /// Neither: `unbound no_unit <t>` in the signature.
    Unbound,
}

/// The binding of target `t` (trimmed, no leading `::`): `named`, the lines
/// of `slip units --name <t>`, when there are any; otherwise the units of
/// `all` (every line of `slip units --fields`) whose display name is `t`,
/// byte for byte (no splitting, no "contains"); otherwise unbound. A unit
/// with no unit id (`-`) binds nothing.
pub fn bind(t: &str, named: &[Unit], all: &[Unit]) -> Binding {
    let ids = |us: &mut dyn Iterator<Item = &Unit>| -> Vec<String> {
        let mut v: Vec<String> = us.filter(|u| u.id != "-").map(|u| u.id.clone()).collect();
        v.sort();
        v.dedup();
        v
    };
    let n = ids(&mut named.iter());
    if !n.is_empty() {
        return Binding::Name(n);
    }
    let l = ids(&mut all.iter().filter(|u| u.name == t));
    if l.is_empty() { Binding::Unbound } else { Binding::Label(l) }
}

/// The `stayer` lines and the `unbound` lines of the signature (WP-220 fix
/// round 4, design 220r2 §2; design 224r §5; `spec/verify.md` §2.3):
///
/// - per stayer key of the plan, in order: `stayer @<key>`, verbatim. The
///   harness decides nothing about a key: `slip declare` covers it (its own
///   key, its owner's, or itself `unfit`), and verify proves the cover or
///   rejects the run;
/// - per policy `stay` target, in order, its [`Binding`]: a `stayer @<unit
///   id>` line per unit id it binds that no line names yet, or `unbound
///   no_unit <target>` when it binds none; a unit-id target `@<hex>` its own
///   `stayer @<hex>` line, unless a line's id starts with the hex.
///
/// Pure over the bindings, which the policy's targets alone read.
pub fn stayer_lines(
    kept_keys: &[Digest],
    stays: &[(&str, Binding)],
) -> (Vec<KeptLine>, Vec<String>) {
    let mut lines: Vec<KeptLine> = kept_keys
        .iter()
        .map(|d| {
            let hex = d.to_string();
            (format!("stayer @{hex}"), format!("@{}", &hex[..16]))
        })
        .collect();
    let mut unbound: Vec<String> = Vec::new();
    for (t, b) in stays {
        let ids = match b {
            Binding::Id(hex) => {
                // A kept key's line already names the unit when its id starts with
                // the hex (the planner kept what the target names).
                if !lines.iter().any(|(l, _)| {
                    l.strip_prefix("stayer @").is_some_and(|k| k.starts_with(hex.as_str()))
                }) {
                    lines.push((format!("stayer @{hex}"), (*t).to_owned()));
                }
                continue;
            }
            Binding::Name(ids) | Binding::Label(ids) => ids,
            Binding::Unbound => {
                let l = format!("unbound no_unit {t}");
                if !unbound.contains(&l) {
                    unbound.push(l);
                }
                continue;
            }
        };
        for id in ids {
            let line = format!("stayer @{id}");
            if !lines.iter().any(|(l, _)| *l == line) {
                lines.push((line, (*t).to_owned()));
            }
        }
    }
    (lines, unbound)
}

/// The policy's `stay` targets, each trimmed and without a leading `::`,
/// bound in the pre-image ([`bind`]): one `slip units --name` per target,
/// and one `slip units --fields` for the labels, run only when a target has
/// no name binding.
fn bindings<'t>(
    bin: &Path,
    work: &Path,
    plan: &str,
    image: [&str; 4],
    stays: &[&'t str],
) -> Result<Vec<(&'t str, Binding)>, String> {
    let mut all: Option<Vec<Unit>> = None;
    let mut out = Vec::with_capacity(stays.len());
    for t in stays {
        let t = t.trim();
        let t = t.strip_prefix("::").unwrap_or(t).trim();
        if let Some(hex) = t.strip_prefix('@') {
            out.push((t, Binding::Id(hex.to_owned())));
            continue;
        }
        let named = units(bin, work, plan, image, Some(t))?;
        if named.iter().all(|u| u.id == "-") && all.is_none() {
            all = Some(units(bin, work, plan, image, None)?);
        }
        out.push((t, bind(t, &named, all.as_deref().unwrap_or_default())));
    }
    Ok(out)
}

/// Check 2 of design 220r2 §2: every planner key has a line of `slip
/// declare`'s output (`stayer <key16> …`, `spec/exec.md` §8.8) or an
/// `unbound no_unit @<key16>` line. `Err` names the first that has neither:
/// a harness that failed to write a key, which is never a verdict.
///
/// A planner key is a unit id (design 224r §2): a TU-local unit's line is
/// its record's, which `slip declare` prints by its `KeyId`. `units` (the
/// pre-image's `slip units --fields`, its unit id and `KeyId` fields) takes
/// such a unit id to that `KeyId`; a program-wide unit's id is its `KeyId`.
pub fn planner_keys_lined(
    kept_keys: &[Digest],
    units: &[Unit],
    declare_stdout: &str,
    unbound: &[String],
) -> Result<(), String> {
    let written: Vec<&str> = declare_stdout
        .lines()
        .filter_map(|l| l.strip_prefix("stayer "))
        .filter_map(|l| l.split(' ').next())
        .collect();
    for d in kept_keys {
        let id = d.to_string();
        let k16 = &id[..16];
        let of_key = |u: &Unit| u.id == id && u.key.get(..16).is_some_and(|k| written.contains(&k));
        if !written.contains(&k16)
            && !units.iter().any(of_key)
            && !unbound.iter().any(|u| *u == format!("unbound no_unit @{k16}"))
        {
            return Err(format!("a planner key has no line: {k16}"));
        }
    }
    Ok(())
}

/// The line (from 1) and kind of a `slip declare` refusal of the declared
/// file: `slip: declared.txt:<n>: <kind>: <detail>` (`spec/exec.md` §8.8),
/// with `<kind>` one of `ErrorKind`'s names. `None` for any other error.
fn declare_refusal(stderr: &str) -> Option<(usize, &str)> {
    const KINDS: &[&str] = &[
        "syntax",
        "no unit",
        "ambiguous",
        "fallback key",
        "not renamable",
        "duplicate",
        "refused",
        "dependency entity",
        "order",
    ];
    stderr.lines().find_map(|l| {
        let rest = l.strip_prefix("slip: declared.txt:")?;
        let (n, rest) = rest.split_once(": ")?;
        let (kind, _) = rest.split_once(": ")?;
        KINDS.contains(&kind).then_some(())?;
        Some((n.parse().ok()?, kind))
    })
}

/// Why `slip declare` could not bind a line the harness wrote for a stay
/// target or stayer key: `no_unit` only (design 220r2 §2: the run goes on
/// so that the signature is whole). Every other refusal is terminal: the
/// signature is `declare <kind> <line>`.
fn unbound_reason(kind: &str) -> Option<&'static str> {
    (kind == "no unit").then_some("no_unit")
}

/// The first steps of [`try_verify`]: `work` made empty, the compilation database
/// over the pre-image, and `slip parse`. The real paths of the pre-image and the
/// post-image, and the plan's id.
fn parse_pre(
    bin: &Path,
    work: &Path,
    img: &Image<'_>,
    rebuilt: &[&str],
) -> Result<(PathBuf, PathBuf, String), String> {
    let _ = std::fs::remove_dir_all(work);
    std::fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    let pre = std::fs::canonicalize(img.pre).map_err(|e| format!("{}: {e}", img.pre.display()))?;
    let post =
        std::fs::canonicalize(img.post).map_err(|e| format!("{}: {e}", img.post.display()))?;
    let pre_s = utf8(&pre)?;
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
    let dep = pre.join("dep");
    let dep_s = utf8(&dep)?;
    let rebuilt: Vec<_> = rebuilt.iter().map(|path| pre.join(path)).collect();
    let mut parse_args =
        vec!["parse", "--db", "cdb.json", "--store", "store", "-j", "1", "--owned", pre_s];
    if dep.is_dir() {
        parse_args.extend(["--readonly", dep_s]);
    }
    for path in &rebuilt {
        parse_args.extend(["--rebuilt", utf8(path)?]);
    }
    let out = run(bin, work, &parse_args)?;
    if out.status.code() != Some(0) {
        return Err(format!("slip parse: {}", out.stderr.trim()));
    }
    let plan = out
        .stdout
        .lines()
        .find_map(|l| l.strip_prefix("plan "))
        .ok_or("slip parse printed no plan")?
        .to_owned();
    Ok((pre, post, plan))
}

/// What each of `img.stays` binds in the pre-image, as [`try_verify`] binds it
/// ([`bind`]; design 224r §5), under `work` (made here, left as it is): for a test
/// that compares the harness's binding with the fold's.
pub fn stay_bindings(work: &Path, img: &Image<'_>) -> Result<Vec<(String, Binding)>, String> {
    let bin = slip_bin();
    let (pre, post, plan) = parse_pre(&bin, work, img, conventional_rebuilt(img))?;
    let image = ["--root", utf8(&pre)?, "--post", utf8(&post)?];
    let bound = bindings(&bin, work, &plan, image, img.stays)?;
    Ok(bound.into_iter().map(|(t, b)| (t.to_owned(), b)).collect())
}

fn conventional_rebuilt(img: &Image<'_>) -> &'static [&'static str] {
    if img.pre.join("gen").is_dir() { &["gen"] } else { &[] }
}

/// [`verify_image`] without its clean-up: `work` (with `declared.txt`) stays whatever
/// the outcome, for a test that reads the lines the harness wrote.
pub fn try_verify(bin: &Path, work: &Path, img: &Image<'_>) -> Result<Outcome, String> {
    try_verify_with_rebuilt(bin, work, img, conventional_rebuilt(img))
}

#[allow(clippy::too_many_lines, reason = "the five commands of one image, in order")]
fn try_verify_with_rebuilt(
    bin: &Path,
    work: &Path,
    img: &Image<'_>,
    rebuilt: &[&str],
) -> Result<Outcome, String> {
    let (pre, post, plan) = parse_pre(bin, work, img, rebuilt)?;
    let (pre_s, post_s) = (utf8(&pre)?, utf8(&post)?);
    let dep = pre.join("dep");
    let dep_s = utf8(&dep)?;
    let rebuilt: Vec<_> = rebuilt.iter().map(|path| pre.join(path)).collect();
    let image = ["--root", pre_s, "--post", post_s];
    // The user's lines (no target), then the harness's.
    let mut lines: Vec<(String, Option<String>)> =
        img.declared.lines().map(|l| (l.to_owned(), None)).collect();
    // The planner's keys verbatim; the policy's targets bound in the pre-image.
    let bound = bindings(bin, work, &plan, image, img.stays)?;
    let (stayers, mut unbound) = stayer_lines(img.kept_keys, &bound);
    lines.extend(stayers.into_iter().map(|(l, t)| (l, Some(t))));
    // WP-223 Part 2: a rule's owned destination may already exist, so
    // `declare` enumerates the existing entries (with `parse --owned`).
    let has_rule = lines.iter().any(|(l, _)| {
        let t = l.trim();
        t.starts_with("relocate ") || t.starts_with("rename ")
    });
    if has_rule && !lines.iter().any(|(l, _)| l.trim() == "enumerate") {
        lines.push(("enumerate".to_owned(), None));
    }
    // `slip declare`, until it takes every line: a harness line it cannot
    // bind is dropped, as an `unbound` line of the signature; a refusal of
    // the user's line is the rejection.
    let mut no_root = false;
    let mut declared;
    let declare_out;
    loop {
        declared = lines.iter().fold(String::new(), |mut o, (l, _)| {
            let _ = writeln!(o, "{l}");
            o
        });
        std::fs::write(work.join("declared.txt"), &declared).map_err(|e| e.to_string())?;
        let mut args =
            vec!["declare", "--plan", &plan, "--store", "store", "--from", "declared.txt"];
        args.extend(["--out", "d.decl", "--owned", pre_s]);
        if dep.is_dir() {
            args.extend(["--readonly", dep_s]);
        }
        for path in &rebuilt {
            args.extend(["--rebuilt", utf8(path)?]);
        }
        args.extend(image);
        let out = run(bin, work, &args)?;
        if out.status.code() == Some(0) {
            declare_out = out.stdout;
            break;
        }
        let refusal = declare_refusal(&out.stderr)
            .filter(|&(n, _)| out.status.code() == Some(1) && n >= 1 && n <= lines.len());
        let Some((n, kind)) = refusal else {
            return Err(format!("slip declare: {:?}: {}", out.status.code(), out.stderr.trim()));
        };
        match (&lines[n - 1].1, unbound_reason(kind)) {
            (Some(target), Some(reason)) => {
                let line = format!("unbound {reason} {target}");
                if !unbound.contains(&line) {
                    unbound.push(line);
                }
                lines.remove(n - 1);
            }
            // A `relocate` whose entity no pre-image has (the structured
            // refusal of line 1, kind `no unit`): the rule applies to
            // nothing, and the image must be the pre-image (verify with no
            // rule).
            (None, _) if n == 1 && kind == "no unit" => {
                no_root = true;
                declare_out = String::new();
                break;
            }
            _ => {
                let mut sig = unbound;
                sig.push(format!("declare {} {}", kind.replace(' ', "_"), lines[n - 1].0.trim()));
                sig.sort();
                return Ok(Outcome::Rejected(Rejection {
                    lines: sig,
                    text: format!("slip declare: {}; work {}", out.stderr.trim(), work.display()),
                }));
            }
        }
    }
    // Check 2 (design 220r2 §2): no planner key without a line. With no
    // rule (`no_root`) the image must be the pre-image, and no line is read.
    if !no_root && planner_keys_lined(img.kept_keys, &[], &declare_out, &unbound).is_err() {
        // A TU-local unit id: its line is printed by its record's `KeyId`.
        let all = units(bin, work, &plan, image, None)?;
        if let Err(e) = planner_keys_lined(img.kept_keys, &all, &declare_out, &unbound) {
            return Ok(Outcome::Failed(format!("{e}; work {}", work.display())));
        }
    }
    let mut args = vec!["verify", "--plan", &plan, "--store", "store", "--round", "1"];
    if !no_root {
        args.extend(["--declared", "d.decl"]);
    }
    args.extend(image);
    // Every finding is located: the every-cause audit below reads a
    // finding's causes from its location, and Kiln WP-5018's charges took
    // a case past a cap of 100 (`wp319_size_impl_shadow`, 97 → 185).
    args.extend(["--findings", "100000", "--locate", "100000", "--report", "rep.json"]);
    let out = run(bin, work, &args)?;
    if !matches!(out.status.code(), Some(0 | 1)) {
        return Err(format!("slip verify: {:?}: {}", out.status.code(), out.stderr.trim()));
    }
    let bytes = std::fs::read(work.join("rep.json")).map_err(|e| format!("the report: {e}"))?;
    let report = json::parse(&bytes).map_err(|e| format!("the report: {e:?}"))?;
    // WP-341: every cause of each indeterminate finding is pinned.
    if let Err(e) = every_cause::check("relocate", &every_cause::case_of(work), &report) {
        return Ok(Outcome::Failed(format!("{e}; work {}", work.display())));
    }
    let verdict = report.get("verdict").and_then(Value::as_str).unwrap_or("?");
    if verdict == "verified" && unbound.is_empty() {
        return Ok(Outcome::Verified);
    }
    let mut sig = match signature(&report, pre_s) {
        Ok(s) => s,
        Err(e) => return Ok(Outcome::Failed(format!("{e}; work {}", work.display()))),
    };
    sig.extend(unbound);
    sig.sort();
    let text = format!("{}; work {}", sig.join(" | "), work.display());
    Ok(Outcome::Rejected(Rejection { lines: sig, text }))
}

/// The members of `v` must be among `known`: the signature reads every
/// member it is given (design-220r §4, "consumed, not sampled").
fn members_known(v: &Value, at: &str, known: &[&str]) -> Result<(), String> {
    let o = v.as_object().ok_or_else(|| format!("the report's {at} is not an object"))?;
    match o.iter().find(|(k, _)| !known.contains(&k.as_str())) {
        Some((k, _)) => {
            Err(format!("the report has a member the signature does not read: {at}.{k}"))
        }
        None => Ok(()),
    }
}

fn str_of<'a>(v: &'a Value, k: &str) -> Result<&'a str, String> {
    v.get(k).and_then(Value::as_str).ok_or_else(|| format!("the report: no string `{k}`"))
}

fn uv_of(v: &Value, k: &str) -> Result<u64, String> {
    v.get(k).and_then(Value::as_u64).ok_or_else(|| format!("the report: no count `{k}`"))
}

fn array_of<'a>(v: &'a Value, k: &str) -> Result<&'a [Value], String> {
    v.get(k).and_then(Value::as_array).ok_or_else(|| format!("the report: no list `{k}`"))
}

/// The first 16 hexadecimal digits of a key.
fn key16(v: &Value) -> Result<&str, String> {
    let k = str_of(v, "key")?;
    k.get(..16).ok_or_else(|| format!("the report: a key `{k}`"))
}

/// A `{ "total", "listed" }` member, exact or nothing.
fn listed<'a>(v: &'a Value, at: &str) -> Result<&'a [Value], String> {
    members_known(v, at, &["total", "listed"])?;
    let l = array_of(v, "listed")?;
    if (l.len() as u64) < uv_of(v, "total")? {
        return Err(format!(
            "the report lists {} of {} {at}: not exact",
            l.len(),
            uv_of(v, "total")?
        ));
    }
    Ok(l)
}

/// The members of a finding group the signature reads. `cause` (WP-279) is
/// the first cause of the group's `where` sides' `what`, which the
/// every-cause audit pins; it adds no line. `field` and `reason` (WP-287)
/// say where the group's two units differ and why an attempt was not
/// proven: report detail of a finding the signature already holds, so they
/// add no line either.
const GROUP_MEMBERS: [&str; 12] = [
    "kind",
    "key",
    "name",
    "observers",
    "first",
    "file",
    "pre",
    "post",
    "where",
    "cause",
    "field",
    "reason",
];

/// The signature of a report that is not `verified` ([`Rejection`]); `Err`
/// when a member is one the signature does not read or a list has a
/// remainder (the outcome is then `Failed`, never matched).
pub fn signature(report: &Value, root: &str) -> Result<Vec<String>, String> {
    let rel = |p: &str| -> String {
        p.strip_prefix(root).map_or(p, |r| r.trim_start_matches('/')).to_owned()
    };
    let mut out = Vec::new();
    let top = report.as_object().ok_or("the report is not an object")?;
    for (k, v) in top {
        match k.as_str() {
            // Ids, bounds, paths of the work directory, exemptions, the
            // not-verified messages (the `observers` line holds their
            // states), informational pattern notes.
            "report" | "plan" | "round" | "declared" | "rules" | "image" | "overlay" | "limit"
            | "locate" | "exemptions" | "not_verified" | "run" | "wall" | "peak_rss"
            | "patterns" => {}
            // Relocation fixtures in this harness use open plans. A
            // comparison under another premise cannot match their pins.
            "closed_world" | "closed_world_effective" | "strict_patterns" => {
                if v != &Value::Bool(false) {
                    return Err(format!("the relocation fixture requires `{k}` to be false"));
                }
            }
            "verdict" => {
                let s = v.as_str().ok_or("the report: verdict")?;
                if s != "verified" {
                    out.push(format!("verdict {s}"));
                }
            }
            "observers" => {
                let o = v.as_object().ok_or("the report: observers")?;
                let states: Vec<String> = o
                    .iter()
                    .filter(|(s, _)| s != "plan" && s != "selected")
                    .filter_map(|(s, n)| Some((s, n.as_u64()?)))
                    .filter(|(_, n)| *n > 0)
                    .map(|(s, n)| format!("{s}={n}"))
                    .collect();
                if !states.is_empty() {
                    out.push(format!("observers {}", states.join(" ")));
                }
            }
            "findings" => {
                members_known(v, "findings", &["total", "listed", "groups"])?;
                let groups = array_of(v, "groups")?;
                if uv_of(v, "listed")? < uv_of(v, "total")? {
                    return Err("the report does not list every finding: not exact".to_owned());
                }
                for g in groups {
                    members_known(g, "findings.groups[]", &GROUP_MEMBERS)?;
                    let (kind, name) = (str_of(g, "kind")?, str_of(g, "name")?);
                    out.push(format!("finding {kind} {} {name}", uv_of(g, "observers")?));
                }
            }
            "names_changed" => {
                for n in listed(v, "names_changed")? {
                    out.push(format!("names_changed {}", str_of(n, "name")?));
                }
            }
            "unmarked_invalid" => out.push(format!(
                "unmarked_invalid observers={} declarations={}",
                uv_of(v, "observers")?,
                uv_of(v, "declarations")?
            )),
            "agreement" => agreement(v, &rel, &mut out)?,
            // `spec/verify.md` §7.1 (WP-342): the tier's observers; their
            // waived causes are in the report, not the signature.
            "verified_by_outcome" => {
                for b in v.as_array().ok_or("the report: verified_by_outcome")? {
                    out.push(format!(
                        "verified_by_outcome {} keys={}",
                        rel(str_of(b, "main")?),
                        uv_of(b, "keys")?
                    ));
                }
            }
            "causes" | "not_waived" | "classes" | "overlay_read" => cause_census(k, v)?,
            "one_sided_derived" => one_sided_derived(v)?,
            "substitution_attempts" => substitution_attempts(v)?,
            "ownership" => {
                members_known(
                    v,
                    "ownership",
                    &["observers", "conflicts", "unkeyable", "counters"],
                )?;
                for c in listed(v.get("conflicts").ok_or("ownership.conflicts")?, "conflicts")? {
                    out.push(format!("ownership {} {}", str_of(c, "kind")?, str_of(c, "name")?));
                }
                for u in listed(v.get("unkeyable").ok_or("ownership.unkeyable")?, "unkeyable")? {
                    out.push(format!(
                        "ownership unkeyable {} {}",
                        str_of(u, "kind")?,
                        str_of(u, "name")?
                    ));
                }
            }
            _ => return Err(format!("the report has a member the signature does not read: {k}")),
        }
    }
    out.sort();
    Ok(out)
}

/// The `causes` and `not_waived` members (`spec/verify.md` §7.1, WP-279):
/// the run's cause table and what the outcome tier did not waive. Both
/// count the causes of the findings (pinned by the every-cause audit) for a
/// verdict the signature already holds, so they add no line; each entry is
/// read for its members. So are `classes` and `overlay_read` (WP-287): the
/// classes of the determinate findings and which observers read an overlay
/// file, report detail of a verdict the signature already holds.
fn cause_census(k: &str, v: &Value) -> Result<(), String> {
    let known: &[&str] = match k {
        "causes" => &["cause", "groups", "observers", "pre_equals_post"],
        "classes" => &["class", "observers", "keys"],
        "overlay_read" => &["state", "read", "not_read"],
        _ => &["rule", "cause", "kind", "observers", "keys"],
    };
    for e in v.as_array().ok_or_else(|| format!("the report: {k}"))? {
        members_known(e, &format!("{k}[]"), known)?;
    }
    Ok(())
}

/// WP-494 reports attempted substitutions separately from the findings.
/// Check the full listing without adding evidence to the rejection signature.
fn substitution_attempts(v: &Value) -> Result<(), String> {
    for cmd in v.as_array().ok_or("the report: substitution_attempts")? {
        members_known(
            cmd,
            "substitution_attempts[]",
            &["observer", "main", "total", "listed", "unplaced"],
        )?;
        str_of(cmd, "observer")?;
        if !matches!(cmd.get("main"), Some(Value::Str(_))) {
            let path = cmd.get("main").ok_or("missing main")?;
            members_known(path, "substitution_attempts[].main", &["hex"])?;
            str_of(path, "hex")?;
        }
        let entries = array_of(cmd, "listed")?;
        if uv_of(cmd, "total")? != entries.len() as u64 {
            return Err("the report: incomplete substitution_attempts".into());
        }
        for row in entries {
            members_known(
                row,
                "substitution_attempts[].listed[]",
                &["key", "kind", "pre", "places", "failure", "diagnostic"],
            )?;
            str_of(row, "key")?;
            str_of(row, "kind")?;
            if !matches!(row.get("pre"), Some(Value::Bool(_)))
                || !array_of(row, "places")?.iter().all(|p| p.as_str().is_some())
                || !["failure", "diagnostic"]
                    .iter()
                    .all(|k| matches!(row.get(k), Some(Value::Null | Value::Str(_))))
            {
                return Err("the report: malformed substitution attempt".into());
            }
        }
        for row in array_of(cmd, "unplaced")? {
            members_known(
                row,
                "substitution_attempts[].unplaced[]",
                &["kind", "reason", "pre", "post", "refused_pre", "refused_post"],
            )?;
            str_of(row, "kind")?;
            str_of(row, "reason")?;
            for (side, refused) in [("pre", "refused_pre"), ("post", "refused_post")] {
                if uv_of(row, refused)? > uv_of(row, side)? {
                    return Err("the report: too many unplaced refusals".into());
                }
            }
        }
    }
    Ok(())
}

/// The `one_sided_derived` member (`spec/verify.md` §7.1): report-only
/// diagnostic listing of unmarked one-sided derived keys (section 68). Adds no
/// signature line because it never affects the verdict; its members are checked
/// so schema drift is still caught.
fn one_sided_derived(v: &Value) -> Result<(), String> {
    members_known(v, "one_sided_derived", &["only_pre", "only_post", "listed"])?;
    for e in array_of(v, "listed")? {
        members_known(
            e,
            "one_sided_derived.listed[]",
            &["side", "key", "name", "file", "site", "observers", "first"],
        )?;
        if let Some(site) = e.get("site")
            && !matches!(site, Value::Null)
        {
            members_known(site, "one_sided_derived.listed[].site", &["file", "line", "column"])?;
        }
    }
    Ok(())
}

/// The `agreement` member's lines (`spec/verify.md` §9.4).
fn agreement(v: &Value, rel: &dyn Fn(&str) -> String, out: &mut Vec<String>) -> Result<(), String> {
    let known = [
        "rules",
        "stale",
        "unused",
        "kept",
        "surplus",
        "ownership_pending",
        "cmdline_skipped",
        "read_only_cuts",
    ];
    members_known(v, "agreement", &known)?;
    for s in array_of(v, "stale")? {
        let known = ["rule", "observer", "main", "direct", "kept_via", "entities", "entities_more"];
        members_known(s, "agreement.stale[]", &known)?;
        if uv_of(s, "entities_more")? > 0 {
            return Err("a stale pair does not list every entity: not exact".to_owned());
        }
        let entities = array_of(s, "entities")?;
        let counts = uv_of(s, "direct")? + uv_of(s, "kept_via")?;
        if entities.len() as u64 != counts {
            return Err(format!("a stale pair lists {} entities of {counts}", entities.len()));
        }
        let (rule, main) = (uv_of(s, "rule")?, rel(str_of(s, "main")?));
        for e in entities {
            members_known(e, "agreement.stale[].entities[]", &["how", "key", "keyed", "name"])?;
            let how = match str_of(e, "how")? {
                "direct" => "left",
                "kept_via" => "moved",
                h => return Err(format!("a stale entity of how `{h}`")),
            };
            let keyed = e.get("keyed").and_then(Value::as_bool).ok_or("entities[].keyed")?;
            let key = if keyed { key16(e)? } else { "-" };
            out.push(format!("stale {rule} {main} {how} {key} {}", str_of(e, "name")?));
        }
    }
    for k in v.get("kept").and_then(Value::as_array).unwrap_or(&[]) {
        members_known(k, "agreement.kept[]", &["key", "name", "held", "via", "unfit"])?;
        let name = k.get("name").and_then(Value::as_str).unwrap_or("-");
        if uv_of(k, "held")? == 0 {
            out.push(format!("kept unheld {} {name}", key16(k)?));
        }
        if uv_of(k, "unfit")? > 0 {
            out.push(format!("kept unfit {} {name}", key16(k)?));
        }
    }
    for p in v.get("ownership_pending").and_then(Value::as_array).unwrap_or(&[]) {
        let causes: Vec<&str> = array_of(p, "causes")?.iter().filter_map(Value::as_str).collect();
        out.push(format!("ownership pending {} {}", rel(str_of(p, "main")?), causes.join(",")));
    }
    Ok(())
}

/// Runs [`verify_image`] and fails the case unless verify accepts the
/// image, or a pin in `pins` names the case and [`Pin::matches`] the
/// rejection. A pinned case must still be rejected (the case fails once
/// verify accepts it, so that the pin is removed), and is counted on
/// standard error, `known <tag>: <why>`, not passed silently. A run that
/// failed satisfies no pin. `SLIP_P1_LIST=1` prints every rejection's
/// signature (`P1 new <tag>: <lines>` or `P1 pinned <tag> <class>: <lines>`),
/// `P1 accepted <tag>` for a pinned case verify accepts and `P1 failed
/// <tag>` for a run that failed, instead of failing, to survey a driver's
/// cases in one run; never set in the gate.
pub fn assert_verifies(
    tag: &str,
    work: &Path,
    img: &Image<'_>,
    pins: &[Pin],
    context: &dyn Fn() -> String,
) {
    assert_outcome(tag, work, verify_image(work, img), pins, context);
}

/// [`assert_verifies`] of an outcome already had (`work` is where its run
/// wrote): a harness that verified the same image under the same lines
/// reuses its outcome (WP-249 FR2, CI cost) and is judged alike.
pub fn assert_outcome(
    tag: &str,
    work: &Path,
    outcome: Outcome,
    pins: &[Pin],
    context: &dyn Fn() -> String,
) {
    let pin = pins.iter().find(|p| p.tag == tag);
    let list = std::env::var_os("SLIP_P1_LIST").is_some_and(|v| v == "1");
    let declared = || std::fs::read_to_string(work.join("declared.txt")).unwrap_or_default();
    match (outcome, pin) {
        (Outcome::Verified, None) => {}
        (Outcome::Verified, Some(p)) if list => eprintln!("P1 accepted {tag}: {}", p.why),
        (Outcome::Verified, Some(p)) => panic!(
            "{tag}: slip verify now accepts the image of this pinned case ({}): remove the pin",
            p.why
        ),
        (Outcome::Failed(why), _) if list => eprintln!("P1 failed {tag}: {why}"),
        (Outcome::Failed(why), _) => {
            panic!("{tag}: {why}\ndeclared:\n{}\n{}", declared(), context())
        }
        (Outcome::Rejected(r), p) if list => {
            let state = p.map_or("new".to_owned(), |p| format!("pinned {:?}", p.class));
            eprintln!("P1 {state} {tag}: {}", r.lines.join(" | "));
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
