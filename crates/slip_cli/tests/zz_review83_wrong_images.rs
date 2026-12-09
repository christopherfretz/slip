//! Review probes for WP-345: wrong images whose selection changes when a failed
//! candidate leaves the set. Harness copied from verify_wrong_images.rs.
#![allow(dead_code, unused_imports, unused_macros)]

mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;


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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("zz_review83")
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

/// [`run`] with `post` as the post-image.
#[allow(clippy::too_many_lines, reason = "the commands of one fixture, in order")]
fn run_with_post(rel: &str, work: &Path, post: &Path) -> Run {
    let dir = fixtures().join(rel);
    let pre = std::fs::canonicalize(dir.join("pre")).expect("pre/");
    let post = std::fs::canonicalize(post).expect("post/");
    let std_ = std::fs::read_to_string(dir.join("std"))
        .map_or("c++20".to_owned(), |s| s.trim().to_owned());
    std::fs::create_dir_all(work).expect("the work directory");
    let entries: Vec<String> = observers(&dir)
        .iter()
        .map(|(tu, flags)| {
            let mut cmd = format!("clang++ -std={std_} -I. -Idep");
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
    let findings = report
        .get("findings")
        .and_then(|f| f.get("groups"))
        .and_then(Value::as_array)
        .expect("findings.groups")
        .iter()
        .map(|g| {
            let s = |k: &str| g.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
            (s("kind"), s("name"))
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
    }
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
/// <kind> <keys>`, `template <keys> <name>` and `refused <rule>`; false
/// for another line.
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
        const _ALL: &[&str] = &[$($rel),*];
    };
}

wrong_images! {
    zz_p1_range_for_callee_changed => "p1-range-for-callee-changed";
    zz_p2_lambda_callee_changed => "p2-lambda-callee-changed";
    zz_p3_default_arg_callee_changed => "p3-default-arg-callee-changed";
    zz_p4_nsdmi_callee_changed => "p4-nsdmi-callee-changed";
    zz_p5_template_nondependent_callee_changed => "p5-template-nondependent-callee-changed";
    zz_p6_template_dependent_callee_changed => "p6-template-dependent-callee-changed";
    zz_p7_static_init_callee_changed => "p7-static-init-callee-changed";
    zz_p8_namespace_static_assert_callee_changed => "p8-namespace-static-assert-callee-changed";
    zz_p9_class_static_assert_callee_changed => "p9-class-static-assert-callee-changed";
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
