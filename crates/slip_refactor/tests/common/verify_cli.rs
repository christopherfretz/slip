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

use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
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
    /// The stayers, by key: each becomes a line `kept @<key>` (WP-220 fix
    /// round 2: `slip declare` binds it to the pre-image unit of that key,
    /// and no C++ name is read), appended to `declared`. A key that follows
    /// an owner (a specialisation, a hidden friend, a member) is written as
    /// its owner's key, C language linkage not at all (fix round 3, the
    /// owner ruling; [`kept_lines`]).
    pub kept_keys: &'a [Digest],
    /// The targets of the policy's `stay` lines, as the user wrote them
    /// (WP-220 SF4: the `kept` lines must not come from the planner's own
    /// stay set alone). Each becomes a line `kept @<key>` per unit of the
    /// PRE-image whose display name, or display name before its parameter
    /// list, is the target ([`kept_lines`], ledgered as fix-up until Kiln's
    /// designated-members query, `docs/requests/kiln-workarounds.md` row
    /// 48). A unit whose key a line already names is not named twice. A
    /// target no pre-image unit is named by, one that leaves a unit of its
    /// simple name unbound (`partial`), or whose line `slip declare` cannot bind,
    /// is an `unbound` line of the signature, which only a pin naming it
    /// takes; the image is still verified with the other lines. Never
    /// dropped.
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
/// unbound <reason> <target>                    a policy stay target (or `@<key16>`) not kept: `no_unit`,
///                                               `ambiguous`, `uncheckable`, `partial`, `unfit_stay_owner_moves`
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
/// `observers`, an indeterminate `finding`, or a `stale … left -` line (an
/// entity whose key carries a cause).
fn indeterminate_line(line: &str) -> bool {
    let w: Vec<&str> = line.splitn(6, ' ').collect();
    match w[0] {
        "verdict" | "observers" => true,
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

/// One unit of the pre-image as `slip units --key-fields` prints it
/// (`spec/exec.md` §8.9): the fields of the unit's `Key` are Kiln's parent
/// and name records as the walk keys the unit, not a reading of the display
/// name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// The `KeyId`, 16 hexadecimal digits.
    pub key: String,
    /// `KeyKind`'s name (`namespace`, `class`, `function`, …).
    pub kind: String,
    /// `-`, `i`, `f` or `if`.
    pub flags: String,
    /// `root`, `c_linkage`, `builtin`, the parent's `KeyId` (16 digits), or
    /// `-` for a fallback key.
    pub parent: String,
    /// The `Key`'s name (`spec/exec.md` §8.9), `-` for a fallback key.
    pub simple: String,
    /// The display name (`spec/verify.md` §6.1).
    pub name: String,
}

impl Unit {
    /// Reads a `--key-fields` line: `<key> <kind> <class> <flags> <parent>
    /// <simple name> <name>`.
    pub fn parse(line: &str) -> Option<Unit> {
        let mut w = line.splitn(7, ' ');
        let key = w.next()?.to_owned();
        let kind = w.next()?.to_owned();
        let _class = w.next()?;
        let flags = w.next()?.to_owned();
        let parent = w.next()?.to_owned();
        let simple = w.next()?.to_owned();
        let name = w.next()?.to_owned();
        Some(Unit { key, kind, flags, parent, simple, name })
    }
}

fn units(bin: &Path, work: &Path, plan: &str, image: [&str; 4]) -> Result<Vec<Unit>, String> {
    let mut args = vec!["units", "--key-fields", "--plan", plan, "--store", "store"];
    args.extend(image);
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

/// Where a key the harness would keep stands (WP-220 fix round 3, the
/// owner ruling, `spec/verify.md` §2.3): from the `Key`'s parent chain in
/// `units`, never from a name.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Owner {
    /// The key's parent is a namespace or the root: it is kept itself.
    Fit,
    /// C language linkage somewhere on the chain: its key holds no
    /// namespace, nothing is written for it.
    CLinkage,
    /// Its parent is a class, function or template: the nearest owner on
    /// the chain whose parent is a namespace or the root (16 digits).
    Owned(String),
    /// A link of the chain is not a unit of `units` (or is `builtin`, or a
    /// fallback key): fail closed.
    Unknown,
}

/// The [`Owner`] of the unit of key prefix `key` (16 digits).
fn owner_of(key: &str, units: &[Unit]) -> Owner {
    let find = |k: &str| units.iter().find(|u| u.key == k);
    let Some(mut at) = find(key) else { return Owner::Unknown };
    let mut owned = false;
    // A chain is at most as long as there are units.
    for _ in 0..=units.len() {
        match at.parent.as_str() {
            "root" => break,
            "c_linkage" => return Owner::CLinkage,
            "-" | "builtin" => return Owner::Unknown,
            p => {
                let Some(parent) = find(p) else { return Owner::Unknown };
                if parent.kind == "namespace" {
                    break;
                }
                owned = true;
                at = parent;
            }
        }
    }
    if owned { Owner::Owned(at.key.clone()) } else { Owner::Fit }
}

/// Whether the policy `stay` target `t`, which binds the units `found` by display name
/// (ledger row 48), binds them only in part (WP-220 fix round 3, re-check c MF1, the
/// coordinator's ruling): a target with no parameter list is `partial` unless every unit
/// of `units` whose simple name (the `Key`'s name, `slip units --key-fields`) is one a
/// unit of `found` has, **whatever its parent**, is bound by some policy target
/// (`bound`). Coarse on purpose: it reads no lookup (an inline namespace's members, a
/// block-scope `extern` and an unrelated namespace's entity of the name all count), so
/// it over-rejects and never accepts a set bound in part. KQ2 (Kiln WP-3872) or design
/// 224r replaces it; it is one function so that it can be swapped whole.
fn partial(t: &str, found: &[&Unit], bound: &[(&str, Vec<&Unit>)], units: &[Unit]) -> bool {
    if t.contains('(') {
        return false;
    }
    let names: Vec<&str> =
        found.iter().filter(|u| u.simple != "-").map(|u| u.simple.as_str()).collect();
    units
        .iter()
        .filter(|u| names.contains(&u.simple.as_str()))
        .any(|u| !bound.iter().any(|(_, us)| us.iter().any(|b| b.key == u.key)))
}

/// The `kept @<key>` lines and the `unbound` lines of the signature (WP-220
/// fix rounds 2 and 3, design 220r §5; `spec/verify.md` §2.3):
///
/// - Per stayer key of the plan: `kept @<key>` when its parent is a
///   namespace or the root. A key that follows an owner (a specialisation,
///   a hidden friend, a member) is written as its owner's key when the
///   owner stays (a stayer key or a unit a `stay` target binds), else
///   `unbound unfit_stay_owner_moves @<key16>`. C language linkage: nothing
///   (its key holds no namespace; `nm` shows one symbol wherever it is
///   declared). An owner not among `units`: `unbound uncheckable @<key16>`.
/// - Per policy `stay` target: the pre-image units whose display name, or
///   display name before the parameter list, is the target (fix-up, ledger
///   row 48, until Kiln's designated-members query KQ2), mapped to owners
///   as above, except that a C-linkage unit is written as it is (`slip
///   declare` refuses it: `unbound uncheckable <target>`). No unit:
///   `unbound no_unit <target>`. A target with no parameter list that leaves
///   unbound a unit of a simple name it binds, in any scope, is `unbound
///   partial <target>` ([`partial`]; MF1 of re-check c: fail closed by the
///   `Key`'s fields, not by more name matching).
///
/// Each key is written once. Pure over `units` (`slip units --key-fields`).
#[allow(clippy::too_many_lines, reason = "the two writers of one declared text, in order")]
pub fn kept_lines(
    kept_keys: &[Digest],
    stays: &[&str],
    units: &[Unit],
) -> (Vec<KeptLine>, Vec<String>) {
    let mut lines: Vec<KeptLine> = Vec::new();
    let mut unbound: Vec<String> = Vec::new();
    let named = |lines: &[KeptLine], k: &str| {
        lines.iter().any(|(l, _)| {
            l.strip_prefix("kept @").is_some_and(|x| x.starts_with(k) || k.starts_with(x))
        })
    };
    let push = |v: &mut Vec<String>, l: String| {
        if !v.contains(&l) {
            v.push(l);
        }
    };
    // The policy's targets, bound by name (row 48): `(target, units)`.
    let bound: Vec<(&str, Vec<&Unit>)> = stays
        .iter()
        .map(|t| {
            let t = t.strip_prefix("::").unwrap_or(t).trim();
            let found = units
                .iter()
                .filter(|u| {
                    u.name == t || (!t.contains('(') && u.name.split('(').next() == Some(t))
                })
                .collect();
            (t, found)
        })
        .collect();
    // The stayers: the plan's keys and the units the policy binds.
    let stays_key = |k: &str| {
        kept_keys.iter().any(|d| d.to_string().starts_with(k))
            || bound.iter().any(|(_, us)| us.iter().any(|u| u.key == k))
    };
    // The key a stayer's line names: its own, or its owner's.
    let full = |k: &str| -> String {
        kept_keys
            .iter()
            .map(ToString::to_string)
            .find(|d| d.starts_with(k))
            .unwrap_or_else(|| k.to_owned())
    };
    for d in kept_keys {
        let hex = d.to_string();
        let k16 = &hex[..16];
        match owner_of(k16, units) {
            // A key no unit of the pre-image has: `slip declare` says why.
            Owner::Fit | Owner::Unknown if !units.iter().any(|u| u.key == k16) => {
                if !named(&lines, &hex) {
                    lines.push((format!("kept @{hex}"), format!("@{k16}")));
                }
            }
            Owner::Fit => {
                if !named(&lines, &hex) {
                    lines.push((format!("kept @{hex}"), format!("@{k16}")));
                }
            }
            Owner::CLinkage => {}
            Owner::Owned(o) if stays_key(&o) => {
                if !named(&lines, &o) {
                    lines.push((format!("kept @{}", full(&o)), format!("@{o}")));
                }
            }
            Owner::Owned(_) => push(&mut unbound, format!("unbound unfit_stay_owner_moves @{k16}")),
            Owner::Unknown => push(&mut unbound, format!("unbound uncheckable @{k16}")),
        }
    }
    for (t, found) in &bound {
        if found.is_empty() {
            push(&mut unbound, format!("unbound no_unit {t}"));
            continue;
        }
        if partial(t, found, &bound, units) {
            push(&mut unbound, format!("unbound partial {t}"));
        }
        for u in found {
            match owner_of(&u.key, units) {
                Owner::Owned(o) if stays_key(&o) => {
                    if !named(&lines, &o) {
                        lines.push((format!("kept @{}", full(&o)), (*t).to_owned()));
                    }
                }
                Owner::Owned(_) => {
                    push(&mut unbound, format!("unbound unfit_stay_owner_moves {t}"));
                }
                Owner::Fit | Owner::CLinkage | Owner::Unknown => {
                    if !named(&lines, &u.key) {
                        lines.push((format!("kept @{}", u.key), (*t).to_owned()));
                    }
                }
            }
        }
    }
    (lines, unbound)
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
/// target or stayer key: `no_unit`, `ambiguous` (a key prefix of two
/// units), `uncheckable` (a unit no `kept` line can name: C language
/// linkage, a class member, a namespace, a fallback key, §2.3); `None` for
/// a refusal that is no binding's.
fn unbound_reason(kind: &str) -> Option<&'static str> {
    match kind {
        "no unit" => Some("no_unit"),
        "ambiguous" => Some("ambiguous"),
        "refused" | "fallback key" => Some("uncheckable"),
        _ => None,
    }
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
    // The user's lines (no target), then the harness's.
    let mut lines: Vec<(String, Option<String>)> =
        img.declared.lines().map(|l| (l.to_owned(), None)).collect();
    let mut unbound = Vec::new();
    if !img.kept_keys.is_empty() || !img.stays.is_empty() {
        let pre_units = units(bin, work, &plan, image)?;
        let (kept, not_named) = kept_lines(img.kept_keys, img.stays, &pre_units);
        lines.extend(kept.into_iter().map(|(l, t)| (l, Some(t))));
        unbound = not_named;
    }
    let dep = pre.join("dep");
    let dep_s = utf8(&dep)?;
    // `slip declare`, until it takes every line: a harness line it cannot
    // bind is dropped, as an `unbound` line of the signature; a refusal of
    // the user's line is the rejection.
    let mut no_root = false;
    let mut declared;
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
        args.extend(image);
        let out = run(bin, work, &args)?;
        if out.status.code() == Some(0) {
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
                    let known = [
                        "kind",
                        "key",
                        "name",
                        "observers",
                        "first",
                        "file",
                        "pre",
                        "post",
                        "where",
                    ];
                    members_known(g, "findings.groups[]", &known)?;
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
