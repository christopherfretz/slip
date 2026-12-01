//! MAIN'S COPY OF WP-220 PART 2'S HARNESS, for `relocate_refusals.rs` only
//! (WP-193 K2 took it from `wp/v0-verify-wrong-images` at part 2; WP-220 fix
//! round 4 kept it under this name when it merged `main`, so `main`'s
//! WA-K1/K3 verify checks run as they did). `verify_cli.rs` is the harness
//! of WP-220's later rounds (`CARGO_BIN_EXE_slip`, signatures, `stayer`
//! lines); this copy finds `slip` beside the test binary and skips without
//! one. Moving these checks onto `verify_cli.rs` needs a `slip_cli` target
//! for them, which is the coordinator's decision, not this round's.
//!
//! `slip verify` on an image a planner accepted, run through the executable
//! as a user would run it (`docs/wp/WP-220.md`, part 2). A case driver calls
//! [`verify_image`] on every converged image. If verify does not accept the
//! image, the planner predicted something verify does not confirm: class
//! **P1**, a prediction miss. [`assert_verifies`] fails the case with a
//! message that says so; it does not let the case pass silently.
//!
//! The steps are a compilation database over the pre-image, `slip parse`,
//! `slip declare --from <declared text>` and `slip verify --root <pre>
//! --post <post>`, then the report (`spec/verify.md` §7.1).
//!
//! The executable is `$SLIP_BIN` when that is set. Otherwise it is `slip` in
//! the directory above the test binary's `deps/`, which is where the gate's
//! `kiln` step builds it, since it builds `slip_cli`'s tests in the same
//! invocation. When neither exists, the check is skipped with one line that
//! says so; under `SLIP_REQUIRE_ALL=1` that is an error
//! (`spec/harness.md` §1).
//!
//! The 193/194/195 branches' `migrate_driver.rs` can adopt this as it is:
//! write the pre and post trees, then call [`assert_verifies`] with the
//! rule's `relocate` line and a `kept` line per stayer.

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
    /// The stayers, by key: each becomes a `kept` line naming the unit of
    /// that key as `slip units` names it in the post-image (in the
    /// pre-image when the post-image has no unit of that key, for a stayer
    /// whose signature names a mover), appended to `declared`.
    pub kept_keys: &'a [Digest],
    /// The language standard, as in `-std=<std>`.
    pub std: &'a str,
}

/// What verify said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// `slip declare` took every line and the verdict is `verified`.
    Verified,
    /// Anything else: the reason, the report's states and findings.
    Rejected(String),
    /// No executable to run.
    Skipped(String),
}

/// The `slip` executable, if there is one.
pub fn slip_bin() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SLIP_BIN") {
        return Some(PathBuf::from(p));
    }
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.parent()?.join("slip");
    p.is_file().then_some(p)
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
    let Some(bin) = slip_bin() else {
        let why = "no slip executable (set SLIP_BIN, or build slip_cli)".to_owned();
        assert!(
            std::env::var_os("SLIP_REQUIRE_ALL").is_none_or(|v| v != "1"),
            "{why} (SLIP_REQUIRE_ALL=1)"
        );
        return Outcome::Skipped(why);
    };
    match try_verify(&bin, work, img) {
        Ok(o) => {
            if o == Outcome::Verified {
                let _ = std::fs::remove_dir_all(work);
            }
            o
        }
        Err(e) => Outcome::Rejected(format!("the run failed: {e}")),
    }
}

/// The `kept` entity of each stayer key, `[<kind>] <name>` as `slip units`
/// names it in the post-image, else in the pre-image (a stayer whose
/// signature names a mover has another key in the post-image).
fn kept_names(
    bin: &Path,
    work: &Path,
    plan: &str,
    image: [&str; 4],
    keys: &[Digest],
) -> Result<Vec<String>, String> {
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let units = |post: bool| -> Result<Vec<(String, String)>, String> {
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
                let name = w.nth(2)?;
                Some((key, format!("[{kind}] {name}")))
            })
            .collect())
    };
    let (pre_units, post_units) = (units(false)?, units(true)?);
    let mut names = Vec::new();
    for k in keys {
        let hex = k.to_string();
        let of_key = |us: &[(String, String)]| {
            us.iter().find(|(key, _)| hex.starts_with(key.as_str())).map(|(_, n)| n.clone())
        };
        let Some(name) = of_key(&post_units).or_else(|| of_key(&pre_units)) else {
            return Err(format!("the stayer {hex} is no unit of either image"));
        };
        names.push(name);
    }
    Ok(names)
}

fn try_verify(bin: &Path, work: &Path, img: &Image<'_>) -> Result<Outcome, String> {
    let _ = std::fs::remove_dir_all(work);
    std::fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    let pre = std::fs::canonicalize(img.pre).map_err(|e| e.to_string())?;
    let post = std::fs::canonicalize(img.post).map_err(|e| e.to_string())?;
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
    let dep = pre.join("dep");
    let dep_s = utf8(&dep)?;
    let mut parse_args =
        vec!["parse", "--db", "cdb.json", "--store", "store", "-j", "1", "--owned", pre_s];
    if dep.is_dir() {
        parse_args.extend(["--readonly", dep_s]);
    }
    let out = run(bin, work, &parse_args)?;
    if out.status.code() != Some(0) {
        return Ok(Outcome::Rejected(format!("slip parse: {}", out.stderr.trim())));
    }
    let plan = out
        .stdout
        .lines()
        .find_map(|l| l.strip_prefix("plan "))
        .ok_or("slip parse printed no plan")?
        .to_owned();
    let image = ["--root", pre_s, "--post", post_s];
    let mut declared = img.declared.to_owned();
    for name in kept_names(bin, work, &plan, image, img.kept_keys)? {
        let _ = writeln!(declared, "kept {name}");
    }
    let has_rule = declared.lines().any(|l| {
        let t = l.trim();
        t.starts_with("relocate ") || t.starts_with("rename ")
    });
    if has_rule && !declared.lines().any(|l| l.trim() == "enumerate") {
        if !declared.is_empty() && !declared.ends_with('\n') {
            declared.push('\n');
        }
        declared.push_str("enumerate\n");
    }
    std::fs::write(work.join("declared.txt"), &declared).map_err(|e| e.to_string())?;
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
    if out.status.code() != Some(0) && !no_root {
        return Ok(Outcome::Rejected(format!("slip declare: {}", out.stderr.trim())));
    }
    let mut args = vec!["verify", "--plan", &plan, "--store", "store", "--round", "1"];
    if !no_root {
        args.extend(["--declared", "d.decl"]);
    }
    args.extend(image);
    args.extend(["--findings", "100", "--locate", "100", "--report", "rep.json"]);
    let out = run(bin, work, &args)?;
    if !matches!(out.status.code(), Some(0 | 1)) {
        return Err(format!("slip verify: {:?}: {}", out.status.code(), out.stderr.trim()));
    }
    let bytes = std::fs::read(work.join("rep.json")).map_err(|e| format!("the report: {e}"))?;
    let report = json::parse(&bytes).map_err(|e| format!("the report: {e:?}"))?;
    let verdict = report.get("verdict").and_then(Value::as_str).unwrap_or("?");
    if verdict == "verified" {
        return Ok(Outcome::Verified);
    }
    Ok(Outcome::Rejected(format!(
        "verdict {verdict}; {}; work {}",
        rejection(&report),
        work.display()
    )))
}

/// What a report that is not `verified` says: the observer states, the
/// first finding groups, the not-verified messages, and the stale observers
/// (`agreement.stale`, `spec/verify.md` §9.2).
fn rejection(report: &Value) -> String {
    let states: Vec<String> = report
        .get("observers")
        .and_then(Value::as_object)
        .unwrap_or(&[])
        .iter()
        .filter(|(k, v)| k != "plan" && k != "selected" && v.as_u64().is_some_and(|n| n > 0))
        .map(|(k, v)| format!("{k}={}", v.as_u64().unwrap_or(0)))
        .collect();
    let findings: Vec<String> = report
        .get("findings")
        .and_then(|f| f.get("groups"))
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .take(8)
        .map(|g| {
            let s = |k: &str| g.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
            format!("{} {}", s("kind"), s("name"))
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
    let stale = report
        .get("agreement")
        .and_then(|a| a.get("stale"))
        .and_then(Value::as_array)
        .map_or(0, <[Value]>::len);
    format!("observers {states:?}; findings {findings:?}; {messages:?}; stale {stale}")
}

/// A converged image `slip verify` does not accept, known and pinned: the
/// case's tag and why, `P1: …` (verify rejects it) or `I: …` (verify cannot
/// decide: every finding indeterminate) (`docs/wp/WP-220.md`, part 2).
pub type KnownP1 = (&'static str, &'static str);

/// Runs [`verify_image`] and fails the case unless verify accepts the image.
/// A tag listed in `known` is a pinned P1: it must still be rejected (the
/// case fails once verify accepts it, so that the pin is removed), and it is
/// counted on standard error, `known <tag>: <why>`, not passed silently.
/// `SLIP_P1_LIST=1` lists an unknown P1 (`P1 new <tag>: …`) instead of
/// failing, to survey a driver's cases in one run; never set in the gate.
pub fn assert_verifies(
    tag: &str,
    work: &Path,
    img: &Image<'_>,
    known: &[KnownP1],
    context: &dyn Fn() -> String,
) {
    let pinned = known.iter().find(|(t, _)| *t == tag).map(|(_, why)| *why);
    match (verify_image(work, img), pinned) {
        (Outcome::Verified, None) => {}
        (Outcome::Verified, Some(why)) => panic!(
            "{tag}: slip verify now accepts the image of this known P1 ({why}): remove the pin"
        ),
        (Outcome::Skipped(why), _) => eprintln!("{tag}: verify skipped: {why}"),
        (Outcome::Rejected(got), Some(why)) => {
            eprintln!("known {tag}: {why}: {got}");
            let _ = std::fs::remove_dir_all(work);
        }
        (Outcome::Rejected(why), None)
            if std::env::var_os("SLIP_P1_LIST").is_some_and(|v| v == "1") =>
        {
            eprintln!("P1 new {tag}: {why}");
        }
        (Outcome::Rejected(why), None) => panic!(
            "{tag}: P1 (prediction miss): the planner converged, slip verify does not accept the image: {why}\ndeclared:\n{}\n{}",
            std::fs::read_to_string(work.join("declared.txt")).unwrap_or_default(),
            context()
        ),
    }
}
