//! Wrong images that `slip verify` must not accept (`docs/wp/WP-220.md`).
//!
//! Each fixture under `tests/wrong-images/<unit>/<probe>/` is a wrong image
//! that a review of WP-193, WP-194 or WP-195 found, a direct probe of
//! revisit §7 (unit `revisit7`), a `kept` line of WP-220 fix round 2
//! (unit `wp220`), or a declared line verify must observe (unit
//! `unobserved`, re-check c of WP-220 fix round 2):
//! - `pre/`: the subject;
//! - `post/`: the proposed image, which clang rejects or which means something
//!   else. The WP-291 cases supply a one-token edit directly;
//! - `rule`: the declared text (`spec/verify.md` §2.3) of the policy the
//!   planner was given;
//! - `observers` (optional): one `<tu> <flag>…` per line; the default is
//!   every `pre/*.cpp` with no flag;
//! - `compiler` (optional): the compiler the compilation database names; the
//!   default is `clang++`. WP-386's K2 needs the corpus's `clang++-19`;
//! - `README`: the finding the image comes from, and clang's verdict;
//! - `expect`: what the data-driven test must show. The WP-291 tests pin their
//!   outcomes in code alongside their Clang witnesses.
//!
//! The test drives the `slip` executable as a user would: a compilation
//! database over `pre/`, `slip parse`, `slip declare --from rule`, then
//! `slip verify --root pre --post post` and its report (`spec/verify.md`
//! §7.1). When `declare` refuses a line with `no unit`, that line is left
//! out and `declare` runs again (as in `pitfalls.rs`), and the line is
//! recorded as refused (and so is a `kept` line that is then refused as
//! `kept` without a rule). The image is accepted when no line was refused and
//! the verdict is `verified`. The data-driven tests check the lines of `expect`:
//! - `declare ok` or `declare refuses <line>`: the refused lines, in order;
//! - `declare error <kind>: <line>` (WP-220 fix round 2): `slip declare`
//!   refuses the rule with an error of that kind (`refused`, `duplicate`,
//!   …, `spec/verify.md` §2.3) at that line, which no `no unit` retry
//!   drops; nothing is verified;
//! - `states <state>…`: the report's observer states, other than `plan`
//!   and `selected`;
//! - `finding <kind> <name>`: a finding group of the report;
//! - `no finding <kind> <name>` (WP-261): no finding group of the report is
//!   that one;
//! - `findings <n>` (WP-261): the report has exactly `n` finding groups;
//! - `stale kept_via` or `stale direct`: an observer the report finds stale
//!   (`agreement.stale`, `spec/verify.md` §9.2) by that count;
//! - `stale observers <n>`: the report has exactly `n` stale entries;
//! - `stale left <name>` or `stale moved <name>` (WP-220 fix round 2): a
//!   stale entry names the entity `<name>` (its display name in the
//!   post-image) as one its `direct` (`left`) or `kept_via` (`moved`) count
//!   stands for (`agreement.stale[].entities`, §9.4);
//! - `kept unheld`, `kept via` or `kept unfit` (WP-220 fix round 2): a key
//!   of `agreement.kept` that no observer held, that a unit has through a
//!   rule, or that an entity of an unfit kind has (§9.2);
//! - `kept name <name>` (WP-220 fix round 2): a key of `agreement.kept`
//!   named `<name>` (an entity that has it through a rule, §9.4);
//! - `accept`: a control, whose image is right and must be accepted;
//! - `tier <n>` (WP-342): the report counts `n` observers
//!   `verified_by_outcome` (`spec/verify.md` §4 step 5, §7.1) and lists
//!   as many; the tier is not acceptance, so a tier observer's image is
//!   still not accepted;
//! - `waived <cause> <kind> <keys>` and `template <keys> <name>` (WP-342):
//!   a tier observer waived `keys` keys of that cause and key kind, or of
//!   that template;
//! - `refused <rule>` (WP-342): the verify shards count the tier's refusal
//!   `verify.outcome.refused.<rule>` once and no other refusal (§7.2): the
//!   rule that kept the observer out of the tier;
//! - `cause <groups> <cause>` (WP-279): the report's `causes` table has
//!   `groups` indeterminate finding groups of that cause (`-`: none named,
//!   §4 step 5 "Causes", §7.1);
//! - `causes <n>` (WP-279): the table has exactly `n` rows;
//! - `not_waived <rule> <kind> <keys> <cause>` (WP-279): the report's
//!   `not_waived` has that rule, kind and cause, holding back `keys` keys
//!   (§4 step 5 "What was not waived"); `not_waived none`: it has none.
//! - `group_field <name> => <field>` and `group_reason <name> => <reason>`
//!   (WP-287): the finding group named `<name>` has that `field` (the first
//!   field where its two units differ) or `reason` (why an attempt was not
//!   proven), `-` for none (§4 step 5 "Blame", §7.1);
//! - `class <observers> <keys> <class>` (WP-287): the report's `classes`
//!   table has that class, of `keys` findings over `observers` observers.
//!
//! A wrong image whose rule asks for a namespace no pre-image has (a
//! `created` line), or whose only finding is a namespace's, has a control
//! `<probe>-right` beside it: the right image under the same rule, which
//! must be accepted. Without it a finding the rule alone causes (`added
//! acme` with no `created acme`) passes for the wrong image's (review-220
//! V4/V5).
//!
//! An empty `expect` asserts only that the image is not accepted. That is
//! the case for the ignored ones, which verify accepts today because Kiln
//! accepts the invalid post-image (`#[ignore = "Kiln accepts-invalid: …"]`).
//! They pass once Kiln diagnoses the post-image.
//!
//! Each `slip` runs with `-j 1`, so a test holds at most one token of the
//! host's jobserver (`spec/harness.md` §5).

mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

#[path = "verify_wrong_images/block_scope_names.rs"]
mod block_scope_names;
#[path = "verify_wrong_images/trait_builtin_constrained.rs"]
mod trait_builtin_constrained;
#[path = "verify_wrong_images/wp284.rs"]
mod wp284;
#[path = "verify_wrong_images/wp285.rs"]
mod wp285;
#[path = "verify_wrong_images/wp289.rs"]
mod wp289;
#[path = "verify_wrong_images/wp291.rs"]
mod wp291;
#[path = "verify_wrong_images/wp489.rs"]
mod wp489;
#[path = "verify_wrong_images/wp492.rs"]
mod wp492;
#[path = "verify_wrong_images/wp611.rs"]
mod wp611;
#[path = "verify_wrong_images/wp783.rs"]
mod wp783;

use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use slip_model::json::{self, Value};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

/// The bound on one `slip` command.
const BOUND: Duration = Duration::from_mins(3);

/// The fixtures' directory.
fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("wrong-images")
}

// ----- running `slip` -------------------------------------------------------------------

struct Out {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

impl Out {
    fn code(&self) -> Option<i32> {
        self.status.code()
    }

    fn value(&self, key: &str) -> Option<&str> {
        self.stdout.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
    }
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

/// `slip <args>` in `dir`, bounded by [`BOUND`].
fn slip(dir: &Path, args: &[&str]) -> Out {
    let mut cmd = proc::program(SLIP);
    cmd.args(args).current_dir(dir);
    if args.starts_with(&["migrate", "run"]) {
        cmd.env("SLIP_HARNESS", "1");
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = slip_exec::process::spawn_retry_etxtbsy(&mut cmd)
        .unwrap_or_else(|e| panic!("cannot start {cmd:?}: {e}"));
    let stdout = reader(child.stdout.take().expect("piped"));
    let stderr = reader(child.stderr.take().expect("piped"));
    let status = wait_bounded(&mut child).unwrap_or_else(|e| panic!("slip {args:?}: {e}"));
    Out {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    }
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

fn path_str(p: &Path) -> &str {
    p.to_str().expect("the fixture's path is UTF-8")
}

// ----- one fixture ----------------------------------------------------------------------

/// What one run of a fixture showed.
#[derive(Debug)]
struct Run {
    /// The declared lines `slip declare` refused with `no unit`, in order.
    refused: Vec<String>,
    /// `slip declare`'s error other than `no unit`, as `<kind>: <line>`;
    /// nothing is verified then.
    declare_error: Option<String>,
    verdict: String,
    verify_code: Option<i32>,
    /// The report's observer states with a count, other than `plan` and `selected`.
    states: Vec<String>,
    /// The report's finding groups, `(kind, name)`.
    findings: Vec<(String, String)>,
    /// The report's stale entries, `(direct, kept_via)`.
    stale: Vec<(u64, u64)>,
    /// The entities the stale entries name, `(how, name)`.
    entities: Vec<(String, String)>,
    /// The report's `agreement.kept` entries, `(held, via, unfit)`.
    kept: Vec<(u64, u64, u64)>,
    /// The names of the `agreement.kept` entries that have one.
    kept_names: Vec<String>,
    /// `observers.verified_by_outcome`, and how many observers the
    /// `verified_by_outcome` member lists (WP-342).
    tier: (u64, usize),
    /// The tier observers' waived rows, `(cause, kind, keys)`.
    waived: Vec<(String, String, u64)>,
    /// The tier observers' templates, `(keys, name)`.
    templates: Vec<(u64, String)>,
    /// The report's `causes` table, `(cause, groups)`, `-` for none
    /// (WP-279).
    causes: Vec<(String, u64)>,
    /// The report's `not_waived`, `(rule, kind, keys, cause)` (WP-279).
    not_waived: Vec<(String, String, u64, String)>,
    /// Each finding group's `(name, cause)`, `-` for none (WP-279).
    group_causes: Vec<(String, String)>,
    /// Each finding group's `(name, field, reason)`, `-` for none (WP-287).
    group_blame: Vec<(String, String, String)>,
    /// The report's `classes` table, `(class, observers, keys)` (WP-287).
    classes: Vec<(String, u64, u64)>,
}

impl Run {
    fn accepted(&self) -> bool {
        self.refused.is_empty() && self.declare_error.is_none() && self.verdict == "verified"
    }
}

/// The observers of the fixture `dir`: `(tu, flags)`.
fn observers(dir: &Path) -> Vec<(String, Vec<String>)> {
    if let Ok(text) = std::fs::read_to_string(dir.join("observers")) {
        return text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| {
                let mut words = l.split_whitespace().map(str::to_owned);
                let tu = words.next().expect("a non-empty line");
                (tu, words.collect())
            })
            .collect();
    }
    let mut tus: Vec<(String, Vec<String>)> = std::fs::read_dir(dir.join("pre"))
        .expect("pre/")
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| Path::new(n).extension().is_some_and(|e| e == "cpp"))
        .map(|n| (n, Vec::new()))
        .collect();
    tus.sort();
    tus
}

/// The 1-based line of the declared file that a `slip declare` refusal
/// names with `no unit`, if that is the refusal.
fn no_unit_line(stderr: &str) -> Option<usize> {
    stderr.lines().find_map(|l| {
        let i = l.find(": no unit: ")?;
        l[..i].rsplit(':').next()?.parse::<usize>().ok()
    })
}

/// The line (1-based) and kind of a `slip declare` refusal of the rule
/// file (`slip: <file>:<line>: <kind>: <detail>`).
fn declare_error(stderr: &str) -> Option<(usize, String)> {
    stderr.lines().find_map(|l| {
        let rest = l.strip_prefix("slip: ")?;
        let i = rest.find("rule.txt:")? + "rule.txt:".len();
        let (n, rest) = rest[i..].split_once(": ")?;
        let (kind, _) = rest.split_once(": ")?;
        Some((n.parse().ok()?, kind.to_owned()))
    })
}

/// Runs the fixture `rel` under `work`.
fn run(rel: &str, work: &Path) -> Run {
    run_with_post(rel, work, &fixtures().join(rel).join("post"))
}

/// The compilation database of the fixture `rel` over its `pre/` and
/// `slip parse` of it in `work`: the canonical `pre/` and the plan.
fn parse_fixture(rel: &str, work: &Path) -> (PathBuf, String) {
    let dir = fixtures().join(rel);
    let pre = std::fs::canonicalize(dir.join("pre")).expect("pre/");
    let std_ = std::fs::read_to_string(dir.join("std"))
        .map_or("c++20".to_owned(), |s| s.trim().to_owned());
    let cxx = std::fs::read_to_string(dir.join("compiler"))
        .map_or("clang++".to_owned(), |s| s.trim().to_owned());
    std::fs::create_dir_all(work).expect("the work directory");
    let entries: Vec<String> = observers(&dir)
        .iter()
        .map(|(tu, flags)| {
            let mut cmd = format!("{cxx} -std={std_} -I. -Idep");
            for f in flags {
                cmd.push(' ');
                cmd.push_str(f);
            }
            let _ = write!(cmd, " -c {tu}");
            format!(
                "{{\"directory\": {}, \"file\": {}, \"command\": {}}}",
                json_string(path_str(&pre)),
                json_string(tu),
                json_string(&cmd)
            )
        })
        .collect();
    std::fs::write(work.join("cdb.json"), format!("[\n{}\n]\n", entries.join(",\n"))).expect("cdb");
    let out = slip(work, &["parse", "--db", "cdb.json", "--store", "store", "-j", "1"]);
    assert_eq!(out.code(), Some(0), "{rel}: slip parse: {}", out.stderr);
    let plan = out.value("plan").expect("slip parse prints the plan").to_owned();
    (pre, plan)
}

/// [`run`] with `post` as the post-image.
#[allow(clippy::too_many_lines, reason = "the commands of one fixture, in order")]
fn run_with_post(rel: &str, work: &Path, post: &Path) -> Run {
    let dir = fixtures().join(rel);
    let post = std::fs::canonicalize(post).expect("post/");
    let (pre, plan) = parse_fixture(rel, work);
    let image = ["--root", path_str(&pre), "--post", path_str(&post)];

    let text = std::fs::read_to_string(dir.join("rule")).expect("rule");
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let effective =
        |ls: &[String]| ls.iter().any(|l| !l.trim().is_empty() && !l.trim().starts_with('#'));
    let mut refused = Vec::new();
    let mut declared = false;
    let dep = pre.join("dep");
    while effective(&lines) {
        std::fs::write(work.join("rule.txt"), lines.join("\n") + "\n").expect("rule.txt");
        let mut args = vec!["declare", "--plan", &plan, "--store", "store", "--from", "rule.txt"];
        args.extend(["--out", "d.decl", "--owned", path_str(&pre)]);
        if dep.is_dir() {
            args.extend(["--readonly", path_str(&dep)]);
        }
        args.extend(image);
        let out = slip(work, &args);
        if out.code() == Some(0) {
            declared = true;
            break;
        }
        match no_unit_line(&out.stderr) {
            Some(n)
                if out.code() == Some(1)
                    && n >= 1
                    && n <= lines.len()
                    && !lines[n - 1].trim().is_empty() =>
            {
                refused.push(lines[n - 1].trim().to_owned());
                lines[n - 1].clear();
            }
            // A `kept` line left without a rule because its rule was
            // refused above: refused with it (WP-220 fix round 2).
            _ if !refused.is_empty() && out.stderr.contains("`kept` without a rule") => {
                let n = declare_error(&out.stderr).map_or(0, |(n, _)| n);
                assert!(n >= 1 && n <= lines.len(), "{rel}: slip declare: {}", out.stderr);
                refused.push(lines[n - 1].trim().to_owned());
                lines[n - 1].clear();
            }
            _ => match declare_error(&out.stderr) {
                Some((n, kind)) if out.code() == Some(1) && n >= 1 && n <= lines.len() => {
                    let declare_error = Some(format!("{kind}: {}", lines[n - 1].trim()));
                    let (verdict, states, findings, stale, entities, kept, kept_names) = (
                        String::new(),
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                    );
                    return Run {
                        refused,
                        declare_error,
                        verdict,
                        verify_code: None,
                        states,
                        findings,
                        stale,
                        entities,
                        kept,
                        kept_names,
                        tier: (0, 0),
                        waived: Vec::new(),
                        templates: Vec::new(),
                        causes: Vec::new(),
                        not_waived: Vec::new(),
                        group_causes: Vec::new(),
                        group_blame: Vec::new(),
                        classes: Vec::new(),
                    };
                }
                _ => panic!("{rel}: slip declare refuses the rule: {}", out.stderr),
            },
        }
    }

    let mut args = vec!["verify", "--plan", &plan, "--store", "store", "--round", "1"];
    if declared {
        args.extend(["--declared", "d.decl"]);
    }
    args.extend(image);
    args.extend(["--findings", "100000", "--locate", "100000", "--report", "rep.json"]);
    let out = slip(work, &args);
    assert!(
        matches!(out.code(), Some(0 | 1)),
        "{rel}: slip verify: {:?}: {}",
        out.code(),
        out.stderr
    );
    let bytes = std::fs::read(work.join("rep.json"))
        .unwrap_or_else(|e| panic!("{rel}: no report: {e}: {}", out.stderr));
    let report = json::parse(&bytes).unwrap_or_else(|e| panic!("{rel}: the report: {e:?}"));
    let verdict = report.get("verdict").and_then(Value::as_str).expect("a verdict").to_owned();
    let mut states: Vec<String> = report
        .get("observers")
        .and_then(Value::as_object)
        .expect("observers")
        .iter()
        .filter(|(k, v)| k != "plan" && k != "selected" && v.as_u64().is_some_and(|n| n > 0))
        .map(|(k, _)| k.clone())
        .collect();
    states.sort();
    let groups = report
        .get("findings")
        .and_then(|f| f.get("groups"))
        .and_then(Value::as_array)
        .expect("findings.groups");
    let group_str = |g: &Value, k: &str, none: &str| {
        g.get(k).and_then(Value::as_str).unwrap_or(none).to_owned()
    };
    let findings =
        groups.iter().map(|g| (group_str(g, "kind", ""), group_str(g, "name", ""))).collect();
    let group_causes =
        groups.iter().map(|g| (group_str(g, "name", ""), group_str(g, "cause", "-"))).collect();
    let group_blame = groups
        .iter()
        .map(|g| {
            (group_str(g, "name", ""), group_str(g, "field", "-"), group_str(g, "reason", "-"))
        })
        .collect();
    let classes = report
        .get("classes")
        .and_then(Value::as_array)
        .map_or(&[][..], |v| v)
        .iter()
        .map(|c| {
            let n = |k: &str| c.get(k).and_then(Value::as_u64).expect("a count");
            (group_str(c, "class", ""), n("observers"), n("keys"))
        })
        .collect();
    let stale = report
        .get("agreement")
        .and_then(|a| a.get("stale"))
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .map(|s| {
            let n = |k: &str| s.get(k).and_then(Value::as_u64).expect("a count");
            (n("direct"), n("kept_via"))
        })
        .collect();
    let str_of =
        |v: &Value, k: &str| v.get(k).and_then(Value::as_str).expect("a string").to_owned();
    let entities = report
        .get("agreement")
        .and_then(|a| a.get("stale"))
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .flat_map(|s| s.get("entities").and_then(Value::as_array).expect("entities"))
        .map(|e| (str_of(e, "how"), str_of(e, "name")))
        .collect();
    let kept_json = report
        .get("agreement")
        .and_then(|a| a.get("kept"))
        .and_then(Value::as_array)
        .map_or(&[][..], |v| v);
    let kept = kept_json
        .iter()
        .map(|k| {
            let n = |m: &str| k.get(m).and_then(Value::as_u64).expect("a count");
            (n("held"), n("via"), n("unfit"))
        })
        .collect();
    let kept_names = kept_json
        .iter()
        .filter_map(|k| k.get("name").and_then(Value::as_str).map(str::to_owned))
        .collect();
    let (tier, waived, templates) = tier_of(&report);
    let (causes, not_waived) = causes_of(&report);
    Run {
        refused,
        declare_error: None,
        verdict,
        verify_code: out.code(),
        states,
        findings,
        stale,
        entities,
        kept,
        kept_names,
        tier,
        waived,
        templates,
        causes,
        not_waived,
        group_causes,
        group_blame,
        classes,
    }
}

/// What the report says of the causes (WP-279, `spec/verify.md` §7.1):
/// its `causes` table and its `not_waived`, each empty when absent.
#[allow(clippy::type_complexity, reason = "the two parts of `Run` it fills")]
fn causes_of(report: &Value) -> (Vec<(String, u64)>, Vec<(String, String, u64, String)>) {
    let list = |k: &str| report.get(k).and_then(Value::as_array).map_or(&[][..], |v| v);
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).expect("a string").to_owned();
    let n = |v: &Value, k: &str| v.get(k).and_then(Value::as_u64).expect("a count");
    let causes = list("causes")
        .iter()
        .map(|c| {
            let cause = c.get("cause").and_then(Value::as_str).unwrap_or("-").to_owned();
            (cause, n(c, "groups"))
        })
        .collect();
    let not_waived = list("not_waived")
        .iter()
        .map(|e| (s(e, "rule"), s(e, "kind"), n(e, "keys"), s(e, "cause")))
        .collect();
    (causes, not_waived)
}

/// The counters `verify.outcome.*` that are not 0 in the verify shards of
/// the store in `work`, read with `slip dump` (WP-342, §7.2), ascending.
/// Read for a `refused` line only.
fn outcome_counters(rel: &str, work: &Path) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let dir = |p: &Path| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p)
            .unwrap_or_else(|e| panic!("{rel}: {}: {e}", p.display()))
            .map(|e| e.expect("an entry").path())
            .collect();
        v.sort();
        v
    };
    for plan in dir(&work.join("store").join("shards")) {
        let verify = dir(&plan).into_iter().filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("verify."))
        });
        for shard in verify.flat_map(|p| dir(&p)) {
            let dump = slip(work, &["dump", path_str(&shard)]);
            assert_eq!(dump.code(), Some(0), "{rel}: slip dump: {}", dump.stderr);
            let v = json::parse(dump.stdout.as_bytes())
                .unwrap_or_else(|e| panic!("{rel}: the shard: {e:?}"));
            let counters = v
                .get("sections")
                .and_then(|s| s.get("counters"))
                .and_then(Value::as_array)
                .expect("the shard's counters");
            for c in counters {
                let name = c.get("name").and_then(Value::as_str).expect("a name");
                let value = c.get("value").and_then(Value::as_u64).expect("a value");
                if name.starts_with("verify.outcome.") && value > 0 {
                    out.push((name.to_owned(), value));
                }
            }
        }
    }
    out.sort();
    out
}

/// What the report says of the tier (WP-342, `spec/verify.md` §7.1):
/// `observers.verified_by_outcome` and the length of the
/// `verified_by_outcome` member (absent when empty), every waived row and
/// every template of its observers.
#[allow(clippy::type_complexity, reason = "the three parts of `Run` it fills")]
fn tier_of(report: &Value) -> ((u64, usize), Vec<(String, String, u64)>, Vec<(u64, String)>) {
    let count = report
        .get("observers")
        .and_then(|o| o.get("verified_by_outcome"))
        .and_then(Value::as_u64)
        .expect("observers.verified_by_outcome");
    let listed = report
        .get("verified_by_outcome")
        .map_or(&[][..], |v| v.as_array().expect("verified_by_outcome is an array"));
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).expect("a string").to_owned();
    let n = |v: &Value| v.get("keys").and_then(Value::as_u64).expect("keys");
    let rows = |e: &'_ Value, k: &str| -> Vec<Value> {
        e.get(k).and_then(Value::as_array).expect("a tier list").to_vec()
    };
    let waived = listed
        .iter()
        .flat_map(|e| rows(e, "waived"))
        .map(|w| (s(&w, "cause"), s(&w, "kind"), n(&w)))
        .collect();
    let templates =
        listed.iter().flat_map(|e| rows(e, "templates")).map(|t| (n(&t), s(&t, "name"))).collect();
    ((count, listed.len()), waived, templates)
}

/// The test of the fixture `rel`.
fn check(rel: &str) {
    let work = case_scratch::Scratch::from_root(
        common::work_root,
        &format!("verify-wrong-images-{}", rel.replace('/', "__")),
    )
    .unwrap();
    let r = run(rel, &work);
    let expect = std::fs::read_to_string(fixtures().join(rel).join("expect")).expect("expect");
    let lines: Vec<&str> = expect.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines == ["accept"] {
        assert!(r.accepted(), "{rel}: a control is not accepted: {r:?}");
    } else {
        assert!(!r.accepted(), "{rel}: verify ACCEPTS a wrong image: {r:?}");
        let mut declare: Option<Vec<String>> = None;
        let mut declare_error = None;
        for l in &lines {
            if let Some(e) = l.strip_prefix("declare error ") {
                declare_error = Some(e.to_owned());
                continue;
            }
            if *l == "declare ok" {
                declare.get_or_insert_with(Vec::new);
            } else if let Some(line) = l.strip_prefix("declare refuses ") {
                declare.get_or_insert_with(Vec::new).push(line.to_owned());
            } else if let Some(s) = l.strip_prefix("states ") {
                let want: Vec<&str> = s.split_whitespace().collect();
                assert_eq!(r.states, want, "{rel}: the observer states: {r:?}");
            } else if let Some(n) = l.strip_prefix("stale observers ") {
                let n: usize = n.parse().unwrap_or_else(|_| panic!("{rel}: expect: {l}"));
                assert_eq!(r.stale.len(), n, "{rel}: the stale entries: {r:?}");
            } else if let Some(name) = l.strip_prefix("kept name ") {
                assert!(
                    r.kept_names.iter().any(|n| n == name),
                    "{rel}: no kept key named {name}: {r:?}"
                );
            } else if let Some((how, name)) = l
                .strip_prefix("stale left ")
                .map(|n| ("direct", n))
                .or_else(|| l.strip_prefix("stale moved ").map(|n| ("kept_via", n)))
            {
                assert!(
                    r.entities.iter().any(|(h, n)| h == how && n == name),
                    "{rel}: no stale entry names {how} {name}: {r:?}"
                );
            } else if let Some(c) = l.strip_prefix("kept ") {
                let by = |k: &(u64, u64, u64)| match c {
                    "unheld" => k.0 == 0,
                    "via" => k.1 > 0,
                    "unfit" => k.2 > 0,
                    _ => panic!("{rel}: expect: {l}"),
                };
                assert!(r.kept.iter().any(by), "{rel}: no kept key {c}: {r:?}");
            } else if let Some(c) = l.strip_prefix("stale ") {
                let by = |e: &(u64, u64)| match c {
                    "kept_via" => e.1 > 0,
                    "direct" => e.0 > 0,
                    _ => panic!("{rel}: expect: {l}"),
                };
                assert!(r.stale.iter().any(by), "{rel}: no observer stale by {c}: {r:?}");
            } else if let Some(f) = l.strip_prefix("no finding ") {
                let (kind, name) =
                    f.split_once(' ').unwrap_or_else(|| panic!("{rel}: expect: {l}"));
                assert!(
                    !r.findings.iter().any(|(k, n)| k == kind && n == name),
                    "{rel}: a finding `{kind} {name}`: {r:?}"
                );
            } else if let Some(n) = l.strip_prefix("findings ") {
                let n: usize = n.parse().unwrap_or_else(|_| panic!("{rel}: expect: {l}"));
                assert_eq!(r.findings.len(), n, "{rel}: the finding groups: {r:?}");
            } else if check_tier(rel, &r, l, &work) {
            } else if let Some(f) = l.strip_prefix("finding ") {
                let (kind, name) =
                    f.split_once(' ').unwrap_or_else(|| panic!("{rel}: expect: {l}"));
                assert!(
                    r.findings.iter().any(|(k, n)| k == kind && n == name),
                    "{rel}: no finding `{kind} {name}`: {r:?}"
                );
            } else {
                panic!("{rel}: expect: unknown line `{l}`");
            }
        }
        if let Some(d) = declare {
            assert_eq!(r.refused, d, "{rel}: the lines declare refused: {r:?}");
        }
        assert_eq!(r.declare_error, declare_error, "{rel}: declare's error: {r:?}");
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// The tier lines of an `expect` (WP-342): `tier <n>`, `waived <cause>
/// <kind> <keys>`, `template <keys> <name>` and `refused <rule>`, and the
/// cause lines (WP-279): `cause <groups> <cause>`, `causes <n>`,
/// `not_waived <rule> <kind> <keys> <cause>` and `group_cause <name> =>
/// <cause>` (the cause of the finding group named `<name>`, `-` for none);
/// the blame lines (WP-287): `group_field <name> => <field>`,
/// `group_reason <name> => <reason>` and `class <observers> <keys>
/// <class>`; false for another line.
fn check_tier(rel: &str, r: &Run, l: &str, work: &Path) -> bool {
    if let Some(n) = l.strip_prefix("tier ") {
        let n: usize = n.parse().unwrap_or_else(|_| panic!("{rel}: expect: {l}"));
        assert_eq!(r.tier, (n as u64, n), "{rel}: the tier: {r:?}");
    } else if let Some(w) = l.strip_prefix("waived ") {
        let w: Vec<&str> = w.split(' ').collect();
        let [cause, kind, keys] = w[..] else { panic!("{rel}: expect: {l}") };
        let keys: u64 = keys.parse().unwrap_or_else(|_| panic!("{rel}: expect: {l}"));
        assert!(
            r.waived.iter().any(|(c, k, n)| c == cause && k == kind && *n == keys),
            "{rel}: no waived `{cause} {kind} {keys}`: {r:?}"
        );
    } else if let Some(rule) = l.strip_prefix("refused ") {
        let name = format!("verify.outcome.refused.{rule}");
        let outcome = outcome_counters(rel, work);
        let refused: Vec<&(String, u64)> =
            outcome.iter().filter(|(n, _)| n.starts_with("verify.outcome.refused.")).collect();
        assert_eq!(refused, [&(name, 1)], "{rel}: the tier's refusal: {outcome:?} {r:?}");
    } else if let Some(c) = l.strip_prefix("cause ") {
        let (groups, cause) = c.split_once(' ').unwrap_or_else(|| panic!("{rel}: expect: {l}"));
        let groups: u64 = groups.parse().unwrap_or_else(|_| panic!("{rel}: expect: {l}"));
        assert!(
            r.causes.iter().any(|(c, g)| c == cause && *g == groups),
            "{rel}: no cause `{groups} {cause}`: {r:?}"
        );
    } else if let Some(g) = l.strip_prefix("group_cause ") {
        let (name, cause) = g.split_once(" => ").unwrap_or_else(|| panic!("{rel}: expect: {l}"));
        let named: Vec<&(String, String)> =
            r.group_causes.iter().filter(|(n, _)| n == name).collect();
        assert_eq!(named.len(), 1, "{rel}: not one finding group named `{name}`: {r:?}");
        assert_eq!(named[0].1, cause, "{rel}: the cause of `{name}`: {r:?}");
    } else if let Some(g) = l.strip_prefix("group_field ") {
        let (name, field) = g.split_once(" => ").unwrap_or_else(|| panic!("{rel}: expect: {l}"));
        let named: Vec<_> = r.group_blame.iter().filter(|(n, _, _)| n == name).collect();
        assert_eq!(named.len(), 1, "{rel}: not one finding group named `{name}`: {r:?}");
        assert_eq!(named[0].1, field, "{rel}: the field of `{name}`: {r:?}");
    } else if let Some(g) = l.strip_prefix("group_reason ") {
        let (name, reason) = g.split_once(" => ").unwrap_or_else(|| panic!("{rel}: expect: {l}"));
        let named: Vec<_> = r.group_blame.iter().filter(|(n, _, _)| n == name).collect();
        assert_eq!(named.len(), 1, "{rel}: not one finding group named `{name}`: {r:?}");
        assert_eq!(named[0].2, reason, "{rel}: the reason of `{name}`: {r:?}");
    } else if let Some(c) = l.strip_prefix("class ") {
        let c: Vec<&str> = c.splitn(3, ' ').collect();
        let [observers, keys, class] = c[..] else { panic!("{rel}: expect: {l}") };
        let n = |v: &str| -> u64 { v.parse().unwrap_or_else(|_| panic!("{rel}: expect: {l}")) };
        assert!(
            r.classes.iter().any(|(c, o, k)| c == class && *o == n(observers) && *k == n(keys)),
            "{rel}: no class `{observers} {keys} {class}`: {r:?}"
        );
    } else if let Some(n) = l.strip_prefix("causes ") {
        let n: usize = n.parse().unwrap_or_else(|_| panic!("{rel}: expect: {l}"));
        assert_eq!(r.causes.len(), n, "{rel}: the causes table: {r:?}");
    } else if l == "not_waived none" {
        assert!(r.not_waived.is_empty(), "{rel}: not_waived: {r:?}");
    } else if let Some(w) = l.strip_prefix("not_waived ") {
        let w: Vec<&str> = w.splitn(4, ' ').collect();
        let [rule, kind, keys, cause] = w[..] else { panic!("{rel}: expect: {l}") };
        let keys: u64 = keys.parse().unwrap_or_else(|_| panic!("{rel}: expect: {l}"));
        assert!(
            r.not_waived
                .iter()
                .any(|(r, k, n, c)| r == rule && k == kind && *n == keys && c == cause),
            "{rel}: no not_waived `{rule} {kind} {keys} {cause}`: {r:?}"
        );
    } else if let Some(t) = l.strip_prefix("template ") {
        let (keys, name) = t.split_once(' ').unwrap_or_else(|| panic!("{rel}: expect: {l}"));
        let keys: u64 = keys.parse().unwrap_or_else(|_| panic!("{rel}: expect: {l}"));
        assert!(
            r.templates.iter().any(|(n, t)| *n == keys && t == name),
            "{rel}: no template `{keys} {name}`: {r:?}"
        );
    } else {
        return false;
    }
    true
}

/// WP-255: the publication gate rejects every revisit7 shape. Each wrong image is
/// a mismatch with direct findings, and none of them is a dropped nomination Kiln's
/// directive witnesses clear: the removed and added directives of `s2`, `s5` and
/// `s8` change their nominee's key, and the aliases of `s3`, `s6` and `s9` are
/// never cleared (`spec/migrate.md`, publication gate; `spec/verify.md` R1).
#[test]
fn wp255_revisit7_nominations_are_not_cleared() {
    for s in [
        "s2-using-directive",
        "s3-namespace-alias",
        "s5-global-using-directive",
        "s6-global-alias",
        "s8-dep-using-directive",
        "s9-dep-alias",
    ] {
        let rel = format!("revisit7/{s}");
        let work = case_scratch::Scratch::from_root(
            common::work_root,
            &format!("verify-wrong-images-wp255-{s}"),
        )
        .unwrap();
        let r = run(&rel, &work);
        assert_eq!(r.states, ["mismatch"], "{rel}: {r:?}");
        let bytes = std::fs::read(work.join("rep.json")).expect("the report");
        let report = json::parse(&bytes).expect("a report");
        let rows = report.get("not_verified").and_then(Value::as_array).expect("not_verified");
        assert!(!rows.is_empty(), "{rel}: {r:?}");
        for row in rows {
            let n = |k: &str| row.get(k).and_then(Value::as_u64).unwrap_or(0);
            assert!(n("nominations") > 0, "{rel}: no nomination finding: {row:?}");
            assert!(n("findings") > n("indeterminate"), "{rel}: no direct finding: {row:?}");
            assert_eq!(n("nominations_clear"), 0, "{rel}: a cleared nomination: {row:?}");
        }
        let _ = std::fs::remove_dir_all(&work);
    }
}

/// Copies the tree `from` to `to`.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("a directory");
    for e in std::fs::read_dir(from).expect("a tree") {
        let e = e.expect("an entry");
        let t = to.join(e.file_name());
        if e.file_type().expect("a type").is_dir() {
            copy_tree(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), t).expect("a copy");
        }
    }
}

/// review-220 MF1 (`zz_r220_q3a_fixture_refusal_is_not_about_the_move`): q3a's
/// observers are the review's (`a.cpp -DA` and `b.cpp`), so on the identity image
/// (post = pre) `slip declare` takes every `kept` line: `legacy::s()` exists in the
/// `b.cpp` view. With `a.cpp -DA` alone it was refused there too, and the fixture's
/// refusal said nothing about the move.
#[test]
fn wp194_q3a_identity_image_takes_every_kept_line() {
    let rel = "wp194/q3a-keep-whole-in-one-view-rename-in-other";
    let work =
        case_scratch::Scratch::from_root(common::work_root, "verify-wrong-images-q3a-identity")
            .unwrap();
    let _ = std::fs::remove_dir_all(&work);
    let identity = work.join("identity-post");
    copy_tree(&fixtures().join(rel).join("pre"), &identity);
    let r = run_with_post(rel, &work.join("run"), &identity);
    assert_eq!(r.refused, Vec::<String>::new(), "{r:?}");
    let _ = std::fs::remove_dir_all(&work);
}

/// WP-220 fix round 4 (design 220r2 §6, "owner right"): two `stayer` lines of members
/// of `legacy::C` have one cover, `C`; `Declared.kept` holds it once, and verify proves
/// it `held` (`unobserved/owner-stays-right`, accepted).
#[test]
fn owner_stays_right_keeps_the_owner_once() {
    let rel = "unobserved/owner-stays-right";
    let work =
        case_scratch::Scratch::from_root(common::work_root, "verify-wrong-images-owner-once")
            .unwrap();
    let _ = std::fs::remove_dir_all(&work);
    let r = run(rel, &work);
    assert!(r.accepted(), "{r:?}");
    assert_eq!(r.kept, [(1, 0, 0)], "{r:?}");
    let _ = std::fs::remove_dir_all(&work);
}

macro_rules! wrong_images {
    ($($(#[$attr:meta])* $name:ident => $rel:literal;)*) => {
        $(
            #[test]
            $(#[$attr])*
            fn $name() {
                check($rel);
            }
        )*
        /// Every fixture with a test, as `<unit>/<probe>`.
        const ALL: &[&str] = &[$($rel),*];
    };
}

/// Every fixture directory has a test above, and every test a fixture.
#[test]
fn every_fixture_has_a_test() {
    let mut found = Vec::new();
    for unit in std::fs::read_dir(fixtures()).expect("wrong-images/") {
        let unit = unit.expect("an entry");
        if !unit.file_type().expect("a type").is_dir() {
            continue;
        }
        for probe in std::fs::read_dir(unit.path()).expect("a unit") {
            let probe = probe.expect("an entry");
            if probe.file_type().expect("a type").is_dir() {
                found.push(format!(
                    "{}/{}",
                    unit.file_name().to_string_lossy(),
                    probe.file_name().to_string_lossy()
                ));
            }
        }
    }
    found.sort();
    let mut listed: Vec<String> = ALL
        .iter()
        .chain(wp285::FIXTURES)
        .chain(wp289::FIXTURES)
        .chain(wp291::FIXTURES)
        .map(|s| (*s).to_owned())
        .collect();
    listed.sort();
    assert_eq!(found, listed);
}

wrong_images! {
    wp474_new_root_captures_the_call => "wp474/new-root-capture";
    wp193_a_p04b_inline_multi_to => "wp193/a-p04b-inline-multi-to";
    wp193_a_p04b_inline_multi_to_right => "wp193/a-p04b-inline-multi-to-right";
    wp193_a_p06c_define_name_qualifier => "wp193/a-p06c-define-name-qualifier";
    wp193_a_p08_two_views => "wp193/a-p08-two-views";
    wp193_b_w2_forward_inline_mismatch_root_dep => "wp193/b-w2-forward-inline-mismatch-root-dep";
    wp193_b_w2_reverse_inline_mismatch_root => "wp193/b-w2-reverse-inline-mismatch-root";
    wp193_b_w2_to_existing_class => "wp193/b-w2-to-existing-class";
    wp193_b_w2_to_existing_class_component => "wp193/b-w2-to-existing-class-component";
    wp193_b_w2_to_existing_collision => "wp193/b-w2-to-existing-collision";
    wp193_b_w2_to_existing_noninline_root_inline => "wp193/b-w2-to-existing-noninline-root-inline";
    wp193_c_wc1_macro_acme_cmdline => "wp193/c-wc1-macro-acme-cmdline";
    wp193_c_wc1_macro_acme_dep => "wp193/c-wc1-macro-acme-dep";
    wp193_c_wc1_macro_acme_empty => "wp193/c-wc1-macro-acme-empty";
    // Un-ignored in WP-233: fixed by Kiln WP-3856.
    wp193_c_wc2_block_extern => "wp193/c-wc2-block-extern";
    // Un-ignored in WP-233: fixed by Kiln WP-3856.
    wp193_c_wc3_attr_one_view => "wp193/c-wc3-attr-one-view";
    wp193_c_wc3_attr_one_view_right => "wp193/c-wc3-attr-one-view-right";
    // Un-ignored in WP-233: fixed by Kiln WP-3856.
    wp193_d_wd1_inline_parent_sibling => "wp193/d-wd1-inline-parent-sibling";
    wp193_d_wd2_inline_renamed_away => "wp193/d-wd2-inline-renamed-away";
    // Un-ignored in WP-233: fixed by Kiln WP-3856.
    wp193_d_wd3_attr_macro_empty => "wp193/d-wd3-attr-macro-empty";
    wp193_d_wd3_attr_macro_empty_right => "wp193/d-wd3-attr-macro-empty-right";
    wp193_e_we1_root_dep_directive => "wp193/e-we1-root-dep-directive";
    wp193_e_we1_root_dep_directive_values => "wp193/e-we1-root-dep-directive-values";
    wp193_e_we2_multi_parent_directive_silent => "wp193/e-we2-multi-parent-directive-silent";
    wp193_e_we2_multi_parent_directive_silent_values => "wp193/e-we2-multi-parent-directive-silent-values";
    wp193_e_we3_prefix_directive_dep_use => "wp193/e-we3-prefix-directive-dep-use";
    wp193_e_we3_prefix_directive_dep_use_values => "wp193/e-we3-prefix-directive-dep-use-values";
    wp193_f_adl => "wp193/f-adl";
    wp193_f_adl_values => "wp193/f-adl-values";
    wp193_f_adlm => "wp193/f-adlm";
    wp193_f_adlm_values => "wp193/f-adlm-values";
    wp193_f_adlt => "wp193/f-adlt";
    wp193_f_adlt_values => "wp193/f-adlt-values";
    wp193_f_au => "wp193/f-au";
    wp193_f_aun => "wp193/f-aun";
    wp193_f_ets => "wp193/f-ets";
    wp193_f_ets2 => "wp193/f-ets2";
    wp193_f_ets2_values => "wp193/f-ets2-values";
    wp193_f_fc => "wp193/f-fc";
    wp193_f_fc_values => "wp193/f-fc-values";
    wp193_f_fc2 => "wp193/f-fc2";
    wp193_f_hf => "wp193/f-hf";
    wp193_f_hf_values => "wp193/f-hf-values";
    wp193_f_hfg => "wp193/f-hfg";
    wp193_f_hfg_values => "wp193/f-hfg-values";
    wp193_f_ue => "wp193/f-ue";
    wp193_f_ue_values => "wp193/f-ue-values";
    // Un-ignored in WP-233: fixed by Kiln WP-3856.
    wp193_f_uem => "wp193/f-uem";
    // Un-ignored in WP-233: fixed by Kiln WP-3856.
    wp193_f_uem_values => "wp193/f-uem-values";
    wp193_f_ueu => "wp193/f-ueu";
    wp193_f_ueu_values => "wp193/f-ueu-values";
    wp193_g_a1_comment => "wp193/g-a1-comment";
    wp193_g_a1_comment_values => "wp193/g-a1-comment-values";
    wp193_g_a1_macro => "wp193/g-a1-macro";
    wp193_g_a1_trigraph => "wp193/g-a1-trigraph";
    wp193_g_dep_nodecl => "wp193/g-dep-nodecl";
    wp193_g_dep_nodecl_targs => "wp193/g-dep-nodecl-targs";
    wp193_h_h1c => "wp193/h-h1c";
    wp193_h_h1c_values => "wp193/h-h1c-values";
    wp193_h_h1f => "wp193/h-h1f";
    wp193_i_i1f => "wp193/i-i1f";
    wp193_i_i1f_values => "wp193/i-i1f-values";
    wp193_i_i1h => "wp193/i-i1h";
    wp193_i_i1h_values => "wp193/i-i1h-values";
    wp193_j_j5 => "wp193/j-j5";
    wp193_j_j5_values => "wp193/j-j5-values";
    wp194_c_d1 => "wp194/c-d1";
    wp194_c_f1 => "wp194/c-f1";
    wp194_e_i1f => "wp194/e-i1f";
    wp194_e_i1f_values => "wp194/e-i1f-values";
    wp194_e_i1g => "wp194/e-i1g";
    wp194_e_i1g_values => "wp194/e-i1g-values";
    wp194_e_i1h => "wp194/e-i1h";
    wp194_e_i1h_values => "wp194/e-i1h-values";
    wp194_f1 => "wp194/f1";
    wp194_f1_kept_typo => "wp194/f1-kept-typo";
    wp194_f2 => "wp194/f2";
    wp194_f4 => "wp194/f4";
    wp194_f5 => "wp194/f5";
    wp194_f5_values => "wp194/f5-values";
    wp194_f6 => "wp194/f6";
    wp194_f6_right => "wp194/f6-right";
    wp194_p19_alias_inside => "wp194/p19-alias-inside";
    wp194_q2b_ro_begin_uses_owned_begin_two_blocks => "wp194/q2b-ro-begin-uses-owned-begin-two-blocks";
    wp194_q3a_keep_whole_in_one_view_rename_in_other => "wp194/q3a-keep-whole-in-one-view-rename-in-other";
    wp194_q3g_f6_empty_inline_first_opening_stays => "wp194/q3g-f6-empty-inline-first-opening-stays";
    wp194_q3g_f6_empty_inline_first_opening_stays_right => "wp194/q3g-f6-empty-inline-first-opening-stays-right";
    wp194_q4a_pragma_from_macro_in_header => "wp194/q4a-pragma-from-macro-in-header";
    wp194_q4a_pragma_from_macro_in_header_values => "wp194/q4a-pragma-from-macro-in-header-values";
    wp194_q4c_header_macro_redefined_in_body => "wp194/q4c-header-macro-redefined-in-body";
    wp194_q4d_attr_macro_redefined_in_body => "wp194/q4d-attr-macro-redefined-in-body";
    wp194_q4j_owned_nsname_macro_two_uses => "wp194/q4j-owned-nsname-macro-two-uses";
    wp195_k1_captured_directive => "wp195/k1-captured-directive";
    wp195_k1_captured_directive_values => "wp195/k1-captured-directive-values";
    wp195_k2_captured_block_alias => "wp195/k2-captured-block-alias";
    wp195_k2_captured_block_alias_values => "wp195/k2-captured-block-alias-values";
    wp195_k3_captured_directive_qualified => "wp195/k3-captured-directive-qualified";
    wp195_k3_captured_directive_qualified_values => "wp195/k3-captured-directive-qualified-values";
    wp195_k4_captured_ns_alias => "wp195/k4-captured-ns-alias";
    wp195_k4_captured_ns_alias_values => "wp195/k4-captured-ns-alias-values";
    wp195_k5_captured_ns_directive => "wp195/k5-captured-ns-directive";
    wp195_k5_captured_ns_directive_values => "wp195/k5-captured-ns-directive-values";
    wp195_b01_arg_qualifier_body_name => "wp195/b01-arg-qualifier-body-name";
    wp195_b01_arg_qualifier_body_name_values => "wp195/b01-arg-qualifier-body-name-values";
    wp195_b10_alias_via_abs_directive_other_block => "wp195/b10-alias-via-abs-directive-other-block";
    wp195_b10_alias_via_abs_directive_other_block_values => "wp195/b10-alias-via-abs-directive-other-block-values";
    wp195_b11_ns_alias_via_abs_directive_other_block => "wp195/b11-ns-alias-via-abs-directive-other-block";
    wp195_b11_ns_alias_via_abs_directive_other_block_values => "wp195/b11-ns-alias-via-abs-directive-other-block-values";
    wp195_b12_blockscope_using_decl_moving_class => "wp195/b12-blockscope-using-decl-moving-class";
    wp195_b12_blockscope_using_decl_moving_class_values => "wp195/b12-blockscope-using-decl-moving-class-values";
    wp195_b14_alias_to_moving_alias => "wp195/b14-alias-to-moving-alias";
    wp195_b14_alias_to_moving_alias_values => "wp195/b14-alias-to-moving-alias-values";
    wp195_b15_moved_relative_directive_hides_global => "wp195/b15-moved-relative-directive-hides-global";
    wp195_b15_moved_relative_directive_hides_global_values => "wp195/b15-moved-relative-directive-hides-global-values";
    wp195_b20_dependent_adl_empty_found_set => "wp195/b20-dependent-adl-empty-found-set";
    wp195_b20_dependent_adl_empty_found_set_values => "wp195/b20-dependent-adl-empty-found-set-values";
    wp195_b24_both_relative_directive_pins => "wp195/b24-both-relative-directive-pins";
    wp195_b24_both_relative_directive_pins_values => "wp195/b24-both-relative-directive-pins-values";
    wp195_b26_pasted_name_needs_edit => "wp195/b26-pasted-name-needs-edit";
    wp195_b26_pasted_name_needs_edit_values => "wp195/b26-pasted-name-needs-edit-values";
    wp195_b27_pasted_qualified_needs_edit => "wp195/b27-pasted-qualified-needs-edit";
    wp195_b27_pasted_qualified_needs_edit_values => "wp195/b27-pasted-qualified-needs-edit-values";
    wp195_b40_alias_declared_after_use => "wp195/b40-alias-declared-after-use";
    wp195_b40_alias_declared_after_use_values => "wp195/b40-alias-declared-after-use-values";
    wp195_b42_directive_to_absolute_alias_moved => "wp195/b42-directive-to-absolute-alias-moved";
    wp195_b42_directive_to_absolute_alias_moved_values => "wp195/b42-directive-to-absolute-alias-moved-values";
    wp195_b48_using_decl_overload_snapshot => "wp195/b48-using-decl-overload-snapshot";
    wp195_b48_using_decl_overload_snapshot_values => "wp195/b48-using-decl-overload-snapshot-values";
    wp195_b49_macro_body_dependent_template_id_staying => "wp195/b49-macro-body-dependent-template-id-staying";
    wp195_b49_macro_body_dependent_template_id_staying_values => "wp195/b49-macro-body-dependent-template-id-staying-values";
    wp195_b50_operator_adl_class_stays => "wp195/b50-operator-adl-class-stays";
    wp195_b50_operator_adl_class_stays_values => "wp195/b50-operator-adl-class-stays-values";
    wp195_b51_operator_adl_only_class_stays => "wp195/b51-operator-adl-only-class-stays";
    wp195_b51_operator_adl_only_class_stays_values => "wp195/b51-operator-adl-only-class-stays-values";
    wp195_b52_udl_staying_global_fallback => "wp195/b52-udl-staying-global-fallback";
    wp195_b52_udl_staying_global_fallback_values => "wp195/b52-udl-staying-global-fallback-values";
    wp195_c02_out_of_line_def_same_file => "wp195/c02-out-of-line-def-same-file";
    wp195_c07_inc_reference_not_decl => "wp195/c07-inc-reference-not-decl";
    wp195_c07_inc_reference_not_decl_values => "wp195/c07-inc-reference-not-decl-values";
    wp195_e01_rewritten_ne_dep_gain => "wp195/e01-rewritten-ne-dep-gain";
    wp195_e01_rewritten_ne_dep_gain_values => "wp195/e01-rewritten-ne-dep-gain-values";
    wp195_e02_rewritten_lt_spaceship_dep_gain => "wp195/e02-rewritten-lt-spaceship-dep-gain";
    wp195_e02_rewritten_lt_spaceship_dep_gain_values => "wp195/e02-rewritten-lt-spaceship-dep-gain-values";
    wp195_e08c_directive_through_moving_alias_cured => "wp195/e08c-directive-through-moving-alias-cured";
    wp195_e08c_directive_through_moving_alias_cured_values => "wp195/e08c-directive-through-moving-alias-cured-values";
    wp195_e14_dep_directive_in_to_captures_global => "wp195/e14-dep-directive-in-to-captures-global";
    wp195_e14_dep_directive_in_to_captures_global_values => "wp195/e14-dep-directive-in-to-captures-global-values";
    wp195_e15_dep_using_decl_in_to_hides_global => "wp195/e15-dep-using-decl-in-to-hides-global";
    wp195_e15_dep_using_decl_in_to_hides_global_values => "wp195/e15-dep-using-decl-in-to-hides-global-values";
    wp195_e16_dep_inline_ns_in_to_hides_global => "wp195/e16-dep-inline-ns-in-to-hides-global";
    wp195_e16_dep_inline_ns_in_to_hides_global_values => "wp195/e16-dep-inline-ns-in-to-hides-global-values";
    wp195_e17_dep_direct_decl_in_to_control => "wp195/e17-dep-direct-decl-in-to-control";
    wp195_e17_dep_direct_decl_in_to_control_values => "wp195/e17-dep-direct-decl-in-to-control-values";
    wp195_e18_dep_inline_ns_class_member => "wp195/e18-dep-inline-ns-class-member";
    wp195_e18_dep_inline_ns_class_member_values => "wp195/e18-dep-inline-ns-class-member-values";
    wp195_e19_dep_directive_template_nondep => "wp195/e19-dep-directive-template-nondep";
    wp195_e19_dep_directive_template_nondep_values => "wp195/e19-dep-directive-template-nondep-values";
    wp195_e20_dep_directive_template_dependent => "wp195/e20-dep-directive-template-dependent";
    wp195_e20_dep_directive_template_dependent_values => "wp195/e20-dep-directive-template-dependent-values";
    wp195_e21_dep_inline_ns_template_dependent => "wp195/e21-dep-inline-ns-template-dependent";
    wp195_e21_dep_inline_ns_template_dependent_values => "wp195/e21-dep-inline-ns-template-dependent-values";
    wp195_e24_op_dep_directive_in_to => "wp195/e24-op-dep-directive-in-to";
    wp195_e24_op_dep_directive_in_to_values => "wp195/e24-op-dep-directive-in-to-values";
    wp195_p09_tier2_silent_expansion => "wp195/p09-tier2-silent-expansion";
    wp195_p09_tier2_silent_expansion_values => "wp195/p09-tier2-silent-expansion-values";
    wp195_p10_tier1_two_scopes => "wp195/p10-tier1-two-scopes";
    wp195_p10_tier1_two_scopes_values => "wp195/p10-tier1-two-scopes-values";
    wp195_p11_tier2_readonly_expansion => "wp195/p11-tier2-readonly-expansion";
    wp195_p11_tier2_readonly_expansion_values => "wp195/p11-tier2-readonly-expansion-values";
    wp195_p12_two_config_local => "wp195/p12-two-config-local";
    wp195_p12_two_config_local_values => "wp195/p12-two-config-local-values";
    wp195_p13_using_and_relative_alias => "wp195/p13-using-and-relative-alias";
    wp195_p13_using_and_relative_alias_values => "wp195/p13-using-and-relative-alias-values";
    wp195_p14_directives => "wp195/p14-directives";
    wp195_p14_directives_values => "wp195/p14-directives-values";
    wp195_p17_relative_alias_moved => "wp195/p17-relative-alias-moved";
    wp195_p17_relative_alias_moved_values => "wp195/p17-relative-alias-moved-values";
    wp195_p18_two_config_global => "wp195/p18-two-config-global";
    wp195_p18_two_config_global_values => "wp195/p18-two-config-global-values";
    wp195_p20_tier2_local_vs_mover => "wp195/p20-tier2-local-vs-mover";
    wp195_p20_tier2_local_vs_mover_values => "wp195/p20-tier2-local-vs-mover-values";
    wp220_kept_kind_beside_post_alias => "wp220/kept-kind-beside-post-alias";
    wp220_kept_moved_stayer => "wp220/kept-moved-stayer";
    wp220_kept_moved_stayer_right => "wp220/kept-moved-stayer-right";
    wp220_kept_namespace => "wp220/kept-namespace";
    wp220_kept_renamed_under_namespace_rule => "wp220/kept-renamed-under-namespace-rule";
    wp220_kept_signature_drift_left => "wp220/kept-signature-drift-left";
    wp220_kept_signature_drift_moved => "wp220/kept-signature-drift-moved";
    wp220_kept_stayer_deleted => "wp220/kept-stayer-deleted";
    wp220_kept_two_local_units => "wp220/kept-two-local-units";
    wp220_kept_typo_and_removed => "wp220/kept-typo-and-removed";
    wp220_kept_typo_unit_removed_no_line => "wp220/kept-typo-unit-removed-no-line";
    wp220_kept_under_entity_rule => "wp220/kept-under-entity-rule";
    wp220_kindless_kept_beside_post_alias => "wp220/kindless-kept-beside-post-alias";
    wp220_kindless_kept_beside_post_alias_right => "wp220/kindless-kept-beside-post-alias-right";
    unobserved_v1_kept_one_observer => "unobserved/v1-kept-one-observer";
    unobserved_v10_kept_into_inline_ns => "unobserved/v10-kept-into-inline-ns";
    unobserved_v11_kept_forwarder => "unobserved/v11-kept-forwarder";
    unobserved_v12_nested_rule => "unobserved/v12-nested-rule";
    unobserved_v13_placed_twice => "unobserved/v13-placed-twice";
    unobserved_v14_dependency_decl_owned_def_moved => "unobserved/v14-dependency-decl-owned-def-moved";
    unobserved_v16_definition_only_moved => "unobserved/v16-definition-only-moved";
    unobserved_v17_friend_left_in_moved_class => "unobserved/v17-friend-left-in-moved-class";
    unobserved_v18_c_linkage_moved_right => "unobserved/v18-c-linkage-moved-right";
    unobserved_v19_c_linkage_kept => "unobserved/v19-c-linkage-kept";
    unobserved_v2_placed_moved_elsewhere => "unobserved/v2-placed-moved-elsewhere";
    unobserved_v3_kept_class_beside_function => "unobserved/v3-kept-class-beside-function";
    unobserved_v4_chained_kept_moved => "unobserved/v4-chained-kept-moved";
    unobserved_v4b_chained_kept_second => "unobserved/v4b-chained-kept-second";
    unobserved_v5_existing_and_kept => "unobserved/v5-existing-and-kept";
    unobserved_v6_static_one_tu_moves => "unobserved/v6-static-one-tu-moves";
    unobserved_v7_inline_variable => "unobserved/v7-inline-variable";
    unobserved_v8_template_and_specialisation => "unobserved/v8-template-and-specialisation";
    unobserved_v8b_kept_specialisation => "unobserved/v8b-kept-specialisation";
    unobserved_v9_block_extern_moved => "unobserved/v9-block-extern-moved";
    unobserved_c_linkage_stayer_moved => "unobserved/c-linkage-stayer-moved";
    unobserved_c_linkage_stayer_moved_dep_declares => "unobserved/c-linkage-stayer-moved-dep-declares";
    unobserved_c_linkage_block_extern_moved_out => "unobserved/c-linkage-block-extern-moved-out";
    unobserved_c_linkage_block_extern_moved_out_right => "unobserved/c-linkage-block-extern-moved-out-right";
    unobserved_owner_fn_spec_removed => "unobserved/owner-fn-spec-removed";
    unobserved_owner_member_def_in_acme => "unobserved/owner-member-def-in-acme";
    unobserved_owner_member_removed => "unobserved/owner-member-removed";
    unobserved_owner_member_tmpl_spec_removed => "unobserved/owner-member-tmpl-spec-removed";
    unobserved_owner_moved_with_stayer_member => "unobserved/owner-moved-with-stayer-member";
    unobserved_owner_partial_spec_removed => "unobserved/owner-partial-spec-removed";
    unobserved_owner_spec_text_in_acme => "unobserved/owner-spec-text-in-acme";
    unobserved_owner_stays_right => "unobserved/owner-stays-right";
    unobserved_owner_tmpl_friend_def_moved => "unobserved/owner-tmpl-friend-def-moved";
    unobserved_owner_tmpl_friend_def_moved_unused => "unobserved/owner-tmpl-friend-def-moved-unused";
    unobserved_owner_tmpl_friend_removed => "unobserved/owner-tmpl-friend-removed";
    unobserved_stayer_chained_existing_held => "unobserved/stayer-chained-existing-held";
    unobserved_stayer_chained_existing_moved => "unobserved/stayer-chained-existing-moved";
    wp500_guard_ambiguous => "wp500/ambiguous";
    wp500_guard_overload => "wp500/overload";
    wp500_guard_conflict => "wp500/conflict";
    revisit7_s0_control => "revisit7/s0-control";
    revisit7_s1_static_assert => "revisit7/s1-static-assert";
    revisit7_s2_using_directive => "revisit7/s2-using-directive";
    revisit7_s3_namespace_alias => "revisit7/s3-namespace-alias";
    revisit7_s4_using_declaration => "revisit7/s4-using-declaration";
    revisit7_s5_global_using_directive => "revisit7/s5-global-using-directive";
    revisit7_s6_global_alias => "revisit7/s6-global-alias";
    revisit7_s7_dep_static_assert => "revisit7/s7-dep-static-assert";
    revisit7_s8_dep_using_directive => "revisit7/s8-dep-using-directive";
    revisit7_s9_dep_alias => "revisit7/s9-dep-alias";
    // WP-238 (FD-1) retired the `FriendForm.qualifier` mismatch on this right image, and
    // WP-241's pin (Kiln WP-4018, #1079: the friend owns the prototype `ParmVar` of a
    // qualified friend with a non-enclosing namespace qualifier) retired the remaining
    // `derived_changed acme::<operands>`: it is accepted.
    wp232_requalified_dependent_friend_right => "wp232/requalified-dependent-friend-right";
    wp232_requalified_dependent_friend_captured_by_global => "wp232/requalified-dependent-friend-captured-by-global";
    wp238_a1_friend_spec_captured_by_dest => "wp238/a1-friend-spec-captured-by-dest";
    wp238_a1_friend_spec_captured_by_dest_right => "wp238/a1-friend-spec-captured-by-dest-right";
    wp238_a2_friend_spec_more_constrained_arrival => "wp238/a2-friend-spec-more-constrained-arrival";
    wp238_a2_friend_spec_losing_arrival => "wp238/a2-friend-spec-losing-arrival";
    wp238_a2_friend_spec_losing_arrival_tmpl => "wp238/a2-friend-spec-losing-arrival-tmpl";
    wp238_a6_friend_type_captured_by_dest => "wp238/a6-friend-type-captured-by-dest";
    wp238_a6_friend_type_captured_by_dest_right => "wp238/a6-friend-type-captured-by-dest-right";
    wp238_friend_class_tmpl_using_decl_moved => "wp238/friend-class-tmpl-using-decl-moved";
    wp238_friend_class_tmpl_using_dir_moved => "wp238/friend-class-tmpl-using-dir-moved";
    wp238_friend_class_tmpl_inline_ns_split => "wp238/friend-class-tmpl-inline-ns-split";
    wp238_friend_class_tmpl_inline_ns_split_right => "wp238/friend-class-tmpl-inline-ns-split-right";
    wp238_friend_spec_split_no_param_ref_right => "wp238/friend-spec-split-no-param-ref-right";
    wp238_fr1_fn_dep_other_ns_wrong => "wp238/fn-dep-other-ns-wrong";
    wp238_fr1_fn_dep_other_ns_right => "wp238/fn-dep-other-ns-right";
    wp238_fr1_fn_dep_other_ns_inst_wrong => "wp238/fn-dep-other-ns-inst-wrong";
    wp238_fr1_two_view_dep_loser_right => "wp238/two-view-dep-loser-right";
    wp238_fr1_two_view_dep_loser_tmpl_overrefuse => "wp238/two-view-dep-loser-tmpl-overrefuse";
    wp238_close_two_view_fn_dep_split => "wp238/two-view-fn-dep-split";
    wp238_close_two_view_fn_dep_split_keep => "wp238/two-view-fn-dep-split-keep";
    wp238_close_two_view_fn_dep_split_inst => "wp238/two-view-fn-dep-split-inst";
    wp238_close_fn_dep_all_move_right => "wp238/fn-dep-all-move-right";
    wp238_close_a2_same_sig_no_call => "wp238/a2-same-sig-no-call";
    wp261_w01_hidden_dropped => "wp261/w01-hidden-dropped";
    wp261_w02_hidden_swapped => "wp261/w02-hidden-swapped";
    wp261_w03_abi_tag_first => "wp261/w03-abi-tag-first";
    wp261_w03_abi_tag_first_right => "wp261/w03-abi-tag-first-right";
    wp261_w04_abi_tag_lost => "wp261/w04-abi-tag-lost";
    wp261_w04_abi_tag_lost_right => "wp261/w04-abi-tag-lost-right";
    wp261_w05_deprecated_lost => "wp261/w05-deprecated-lost";
    wp261_w05_deprecated_lost_right => "wp261/w05-deprecated-lost-right";
    wp261_w06_inline_lost => "wp261/w06-inline-lost";
    wp261_w07_extern_c_lost => "wp261/w07-extern-c-lost";
    wp261_w08_pragma_vis_suspended => "wp261/w08-pragma-vis-suspended";
    wp261_w09_hidden_swapped_kinds => "wp261/w09-hidden-swapped-kinds";
    wp261_w10_type_visibility_swapped => "wp261/w10-type-visibility-swapped";
    wp261_w11_hidden_outer_swapped => "wp261/w11-hidden-outer-swapped";
    wp245_b5_user_kept_directive_moved => "wp245/b5-user-kept-directive-moved";
    wp245_b5_user_kept_directive_moved_right => "wp245/b5-user-kept-directive-moved-right";
    wp245_n3_type_kept => "wp245/n3-type-kept";
    wp245_n3_type_kept_right => "wp245/n3-type-kept-right";
    wp245_chain_inner_link_only_tied => "wp245/chain-inner-link-only-tied";
    wp305_retarget_with_stayer => "wp305/retarget-with-stayer";
    wp305_pair_missing_image_directive => "wp305/pair-missing-image-directive";
    wp305_pair_right => "wp305/pair-right";
    wp305_keep_all_moved => "wp305/keep-all-moved";
    wp305_keep_all_moved_right => "wp305/keep-all-moved-right";
    // WP-342 review: the verified-by-outcome tier on real images. The
    // control's only findings are waivable substitution units; the wrong
    // images change meaning through a lookup inside a substitution.
    wp342_tier_control => "wp342/c1-control";
    wp342_forced_emission => "wp342/w2-forced-emission";
    wp342_partial_specialisation_flip => "wp342/w3-partial-flip";
    wp342_candidate_added => "wp342/w4-candidate-added";
    wp342_callee_flip => "wp342/w5-callee-flip";
    wp342_causes_of_each_image => "wp342/j6-causes-each-side";
    wp342_unheld_post_image => "wp342/j7-unheld-post";
    wp342_unheld_pre_image => "wp342/j8-unheld-pre";
    wp342_unit_pre_image_only => "wp342/j9-unit-pre-only";
    wp342_unit_post_image_only => "wp342/j10-unit-post-only";
    // WP-279: an alias substituted through another alias's default
    // template argument. Its root reached the walk with no written form and
    // R3 refused its two spelling causes; since the walk reads the root as
    // the key's run built it, the move done right is verified.
    wp279_a_substituted_default_argument_is_spelled_from_the_built_root => "wp279/r3-substituted-default-argument";
    // WP-360 (the review of WP-352): LLVM's `ExponentialBackoff.cpp` in
    // small. An engine built from a seed sequence is in the tier since Kiln
    // WP-4824 reads the `If_seed_seq` alias arguments as written. WP-362
    // replaces `<random>` with a stand-in of its `_If_seed_seq` shape.
    wp342_seed_seq_alias_in_the_tier => "wp342/c2-seed-seq";
    // Kiln WP-4986 keys a dependent base-clause: c1-control's old images,
    // whose default argument read `::value` through such a base, verified.
    // Kiln WP-5018 charged the base-clause's `__is_empty`, a builtin trait
    // outside the pure list, and they verified by outcome; Kiln WP-5033
    // proves the trait through the extents it reads, and they verify again.
    wp342_base_clause_keyed_verified_since_kiln_wp5033 => "wp342/c3-base-clause-keyed";
    // Kiln WP-5018 charged `__is_convertible` in a base-clause key that only
    // the pre-image forms (the moved candidate's constructor constraint), so
    // R4 refused the outcome tier (K1 of `docs/wp/WP-386.md`, LLVM's
    // `FileOutputBuffer.cpp`). Verified once Kiln accounts the trait:
    // WP-5033 for a class operand, WP-5061 for `std::string`.
    wp386_k1_one_sided_is_convertible_verified_since_kiln_wp5033 => "wp386/k1-is-convertible-base-clause";
    wp386_k1_string_operand_verified_since_kiln_wp5061 => "wp386/k1-is-convertible-base-clause-string";
    // Kiln WP-5139 closes the variable-initializer keys that charged K2.
    wp386_k2_optional_eq_verified_since_kiln_wp5139 => "wp386/k2-optional-eq";
    // WP-345: a failed attempt on one side only is compared through the
    // selection it fed (`spec/verify.md` §4 step 3).
    wp345_operator_candidate_left => "wp345/a1-operator-candidate-left";
    wp345_converting_constructor_candidate_left => "wp345/a2-converting-ctor-candidate-left";
    wp345_operator_callee_changed => "wp345/w3-operator-callee-changed";
    wp345_range_for_candidate_left_by_outcome_since_wp299 => "wp345/a4-range-for-candidate-left";
    wp345_template_dependent_callee_changed => "wp345/w5-template-dependent-callee-changed";
    wp345_template_range_for_callee_changed => "wp345/w6-template-range-for-callee-changed";
    // WP-391: an attempt made inside another substitution is compared
    // through the outer key Kiln links it to (`subst:<outer key>`).
    wp391_nested_attempts_left => "wp391/a1-nested-attempts-left";
    wp391_nested_outer_callee_changed => "wp391/w1-nested-outer-callee-changed";
    // WP-298: a place whose operator selected a built-in operator proves
    // through its holder, as a function's does.
    wp298_builtin_candidate_left => "wp298/a1-builtin-candidate-left";
    wp298_builtin_to_function => "wp298/w1-builtin-to-function";
    wp298_function_to_builtin => "wp298/w2-function-to-builtin";
    wp298_spec_builtin_candidate_gained => "wp298/a2-spec-builtin-candidate-gained";
    wp298_spec_builtin_to_function => "wp298/w3-spec-builtin-to-function";
    wp299_indeterminate_candidate_left => "wp299/a1-indeterminate-candidate-left";
    wp299_indeterminate_callee_changed => "wp299/w1-indeterminate-callee-changed";
    wp299_std_indeterminate_candidate_left => "wp299/a2-std-indeterminate-candidate-left";
    // WP-469: a using-declaration of an overload set is respelled with no key,
    // so the digest comparison alone carries what its set denotes.
    wp469_set_lost => "wp469/set-lost";
    wp469_set_whole_right => "wp469/set-whole-right";
    wp469_other_namespace_function => "wp469/other-namespace-function";
    wp469_type_and_function_type_lost => "wp469/type-and-function-type-lost";
    wp469_type_and_function_right => "wp469/type-and-function-right";
    // WP-609: the row that the publication gate has to refuse.
    wp609_c_linkage_default_argument => "wp609/c-linkage-default-argument";
    wp571_split_in_one_file => "wp571/split-in-one-file";
    wp571_split_across_files => "wp571/split-across-files";
    wp571_split_across_files_right => "wp571/split-across-files-right";
    wp622_block_extern_left => "wp622/block-extern-left";
    wp622_block_extern_moved => "wp622/block-extern-moved";
    wp622_block_extern_variable_left => "wp622/block-extern-variable-left";
    wp622_block_extern_variable_moved => "wp622/block-extern-variable-moved";
    wp622_default_arguments_move_together => "wp622/default-arguments-move-together";
    wp622_default_edited => "wp622/default-edited";
    wp622_default_in_destination => "wp622/default-in-destination";
    wp622_default_in_destination_equal => "wp622/default-in-destination-equal";
    wp622_default_in_destination_template => "wp622/default-in-destination-template";
    wp622_default_in_destination_template_equal => "wp622/default-in-destination-template-equal";
    wp622_default_names_a_mover => "wp622/default-names-a-mover";
    wp622_default_names_another => "wp622/default-names-another";
    wp622_default_of_another_block => "wp622/default-of-another-block";
    wp622_default_of_another_block_equal => "wp622/default-of-another-block-equal";
    wp622_default_source_line => "wp622/default-source-line";
    wp622_default_source_line_equal => "wp622/default-source-line-equal";
    wp622_default_through_another_using => "wp622/default-through-another-using";
    wp622_default_through_another_using_equal => "wp622/default-through-another-using-equal";
    wp622_definition_stays_in_linkage_block => "wp622/definition-stays-in-linkage-block";
    wp622_definition_stays_in_linkage_block_inline => "wp622/definition-stays-in-linkage-block-inline";
    wp622_dep_declares_definition_moved => "wp622/dep-declares-definition-moved";
    wp622_dep_declares_definition_stays => "wp622/dep-declares-definition-stays";
    wp622_friend_definition_moved => "wp622/friend-definition-moved";
    wp622_halves_joined => "wp622/halves-joined";
    wp622_halves_joined_address => "wp622/halves-joined-address";
    wp622_halves_joined_called => "wp622/halves-joined-called";
    wp622_left_behind => "wp622/left-behind";
    wp622_left_behind_kept => "wp622/left-behind-kept";
    wp622_no_reader_sees_both => "wp622/no-reader-sees-both";
    wp622_own_first_definition_moved => "wp622/own-first-definition-moved";
    wp622_own_first_definition_stays => "wp622/own-first-definition-stays";
    wp622_owned_declaration_moved => "wp622/owned-declaration-moved";
    wp622_stays_beside_movers => "wp622/stays-beside-movers";
    wp622_stays_body_edited => "wp622/stays-body-edited";
    wp622_stays_default_edited => "wp622/stays-default-edited";
    wp622_three_namespaces_moved => "wp622/three-namespaces-moved";
    wp622_three_namespaces_split => "wp622/three-namespaces-split";
    wp622_using_declaration_of_another_function => "wp622/using-declaration-of-another-function";
    wp622_using_declaration_of_another_function_same_default => "wp622/using-declaration-of-another-function-same-default";
    wp622_variable_joined => "wp622/variable-joined";
    wp622_variable_moved => "wp622/variable-moved";
    wp622_variable_stays => "wp622/variable-stays";
}

/// WP-238 (FD-1) and WP-241 (Kiln WP-4018, #1079, pin `647e2d61f`):
/// `wp232/requalified-dependent-friend-right` is accepted with ZERO findings: no
/// `legacy::FS` or `<friend ...>` finding (FD-1's referent fix) and no
/// `derived_changed acme::<operands>` (the friend owns its prototype `ParmVar`).
#[test]
fn wp241_requalified_dependent_friend_right_accepted_since_kiln_wp4018() {
    let rel = "wp232/requalified-dependent-friend-right";
    let work = case_scratch::Scratch::from_root(
        common::work_root,
        "verify-wrong-images-wp238-wp4018-exact",
    )
    .unwrap();
    let _ = std::fs::remove_dir_all(&work);
    let r = run(rel, &work);
    assert!(r.accepted(), "the right image is accepted since Kiln WP-4018: {r:?}");
    assert!(r.findings.is_empty(), "no finding since Kiln WP-4018 and FD-1: {r:?}");
    let _ = std::fs::remove_dir_all(&work);
}

fn check_tu_non_matching_rule(
    side_dir_real: &Path,
    tu: &str,
    cxx: &str,
    std_: &str,
    flags: &[String],
    empty_rules: &slip_model::keys::RuleTable,
    ruled: &slip_model::keys::RuleTable,
) -> Option<Vec<String>> {
    use slip_digest::{Detail, Options, ReadOnly};
    use slip_kiln::ParseOptions;
    use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};

    let main_path = side_dir_real.join(tu);
    if !main_path.is_file() {
        return None;
    }
    let mut argv = vec![
        cxx.as_bytes().to_vec(),
        format!("-std={std_}").into_bytes(),
        b"-I.".to_vec(),
        b"-Idep".to_vec(),
    ];
    for f in flags {
        argv.push(f.as_bytes().to_vec());
    }
    argv.push(b"-c".to_vec());
    argv.push(tu.as_bytes().to_vec());
    let command = Command {
        directory: side_dir_real.as_os_str().as_encoded_bytes().to_vec(),
        argv,
        env: Vec::new(),
    };
    let observer = Observer {
        id: command.observer_id(),
        command,
        language: Language::Cxx,
        main: FileRef {
            path: main_path.as_os_str().as_encoded_bytes().to_vec(),
            size: 0,
            content: Digest([0; 32]),
        },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let mut parse_opts = ParseOptions::default();
    parse_opts.pp_record = true;
    parse_opts.lookups = true;
    match slip_kiln::parse_observer_with(&observer, Phase::Verify, 0, parse_opts, |unit| {
        if unit.errors() != 0 {
            return None;
        }
        let identity = |p: &[u8]| p.to_vec();
        let opts = |rules, read_only, rule_use| Options {
            rules,
            read_only,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            tokens: &[],
            detail: Detail::All,
            names: true,
            rule_use,
            reach_net: false,
            owned_lists: false,
        };
        let base = slip_digest::map::digest_unit(
            unit,
            &opts(empty_rules, ReadOnly::NO_FILE, false),
            &identity,
        )
        .expect("digest empty");
        let owned =
            slip_digest::map::digest_unit(unit, &opts(ruled, ReadOnly::NO_FILE, true), &identity)
                .expect("digest ruled owned");
        let ro = slip_digest::map::digest_unit(
            unit,
            &opts(ruled, ReadOnly::EVERY_FILE, true),
            &identity,
        )
        .expect("digest ruled ro");
        let mut diffs = Vec::new();
        for (label, got) in [("owned", &owned), ("every_file_ro", &ro)] {
            if base.digests != got.digests
                || base.names != got.names
                || base.causes != got.causes
                || !got.rule_use.is_empty()
            {
                diffs.push(format!(
                    "{label}: digests_eq={} names_eq={} causes_eq={} rule_use={}",
                    base.digests == got.digests,
                    base.names == got.names,
                    base.causes == got.causes,
                    got.rule_use.len()
                ));
            }
        }
        Some(diffs)
    }) {
        Ok((_, res)) => res.flatten(),
        Err(e) => {
            assert!(!e.contains("panicked"), "{tu}: callback panicked: {e}");
            None
        }
    }
}

fn collect_wrong_images_probe_dirs(root: &Path, representative_only: bool) -> Vec<PathBuf> {
    let mut unit_dirs = Vec::new();
    for unit_entry in std::fs::read_dir(root).expect("wrong-images root") {
        let unit_path = unit_entry.expect("unit dir").path();
        if unit_path.is_dir() {
            unit_dirs.push(unit_path);
        }
    }
    unit_dirs.sort();

    let mut probe_dirs = Vec::new();
    for unit_path in unit_dirs {
        let mut unit_probes = Vec::new();
        for probe_entry in std::fs::read_dir(&unit_path).expect("unit dir entries") {
            let probe_path = probe_entry.expect("probe dir").path();
            if probe_path.join("pre").is_dir() {
                unit_probes.push(probe_path);
            }
        }
        unit_probes.sort();
        if representative_only {
            if let Some(first) = unit_probes.first() {
                probe_dirs.push(first.clone());
            }
            if unit_probes.len() > 1
                && let Some(last) = unit_probes.last()
            {
                probe_dirs.push(last.clone());
            }
        } else {
            probe_dirs.extend(unit_probes);
        }
    }
    probe_dirs
}

fn run_wrong_images_non_matching_rule_sweep(representative_only: bool, min_checked: usize) {
    use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};

    let empty_rules = RuleTable::empty();
    let ruled = RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Function,
        name: Name::Identifier(b"__slip_non_matching_wrong_images_from__".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"__slip_non_matching_wrong_images_to__".to_vec()),
    }])
    .expect("valid non-matching rule");

    let root = fixtures();
    let probe_dirs = collect_wrong_images_probe_dirs(&root, representative_only);

    let mut checked = 0usize;
    let mut failures = Vec::new();
    for dir in &probe_dirs {
        let std_ = std::fs::read_to_string(dir.join("std"))
            .map_or("c++20".to_owned(), |s| s.trim().to_owned());
        let cxx = std::fs::read_to_string(dir.join("compiler"))
            .map_or("clang++".to_owned(), |s| s.trim().to_owned());
        let obs_list = observers(dir);
        for side_name in ["pre", "post"] {
            let side_dir = dir.join(side_name);
            if !side_dir.is_dir() {
                continue;
            }
            let Ok(side_dir_real) = slip_spelling::real_path(&side_dir) else {
                continue;
            };
            for (tu, flags) in &obs_list {
                let Some(diffs) = check_tu_non_matching_rule(
                    &side_dir_real,
                    tu,
                    &cxx,
                    &std_,
                    flags,
                    &empty_rules,
                    &ruled,
                ) else {
                    continue;
                };
                checked += 1;
                if !diffs.is_empty() {
                    let rel = dir.strip_prefix(&root).unwrap_or(dir);
                    failures.push(format!(
                        "{}/{side_name}/{tu}: {}",
                        rel.display(),
                        diffs.join("; ")
                    ));
                }
            }
        }
    }
    assert!(
        checked >= min_checked,
        "expected >= {min_checked} parseable wrong-images TUs to be checked, got {checked}"
    );
    assert!(
        failures.is_empty(),
        "{} of {checked} wrong-images TUs differed under a non-matching rule:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Representative parseable translation units from every wrong-image and
/// right-image unit directory (`tests/wrong-images/<unit>/<probe>/{pre,post}/`)
/// must produce identical digests, unit names, and causes under the empty rule
/// table and under a non-matching rule table (both owned and every-file
/// read-only; `spec/digest.md` §3.4 "Inert rules").
#[test]
fn wrong_images_suites_invariant_under_non_matching_rule() {
    run_wrong_images_non_matching_rule_sweep(true, 40);
}

/// Full sweep over every parseable translation unit of `tests/wrong-images/`
/// (~538 TUs). Kept `#[ignore]` so the default `verify_wrong_images` binary
/// stays within the CI CPU budget; run with `--ignored` for an exhaustive check.
#[test]
#[ignore = "full wrong-images sweep (~538 TUs); run with --ignored"]
fn wrong_images_suites_invariant_under_non_matching_rule_full() {
    run_wrong_images_non_matching_rule_sweep(false, 400);
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
