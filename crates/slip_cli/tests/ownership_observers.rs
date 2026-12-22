//! WP-146 stage 0 (`spec/landed/verify/WP-146.md` §2.2, §3.4, §6): every
//! shape S1 to S23 of the proposal as a run over two observers (three for
//! S12; both orders for S1 and S10), with real shards made from sources by
//! the map task and the verify task, and the run's report over them
//! (`spec/verify.md` §7, §9), as the review of WP-140 ran its probes.
//!
//! Each test pins what the run says **today** (before stages 2 and 3):
//! per observer its verdict and its rule use, then the run's verdict, its
//! stale pairs and its unused rules, as one text (`summary`). Where today's
//! answer is a wrong `verified` (the proposal's **WV**), a second test,
//! ignored as this repository marks pending tests (`#[ignore = "pending:
//! ..."]`), states the answer the shape must have once stage 3 (a later
//! package: the fold and the verdict) is built: the run not verified. The
//! limits of §3.6 (S15, S16, S17, S22) are pinned with today's answer and
//! the reason, and have no pending test here: stage 3 does not turn them.
//!
//! Throughout, as in the proposal: `relocate old => :: fresh` (the rule
//! `fresh -> old`, kind namespace) unless a test says otherwise; files
//! under `dep/` are read-only; `u1` is the observer `X` (it reads the
//! entity as owned), `u0` the observer `Y` (it reads it as a dependency's).

mod common;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use slip_cli::image::{Image, RootMap};
use slip_cli::ownership_fold::OwnershipFolder;
use slip_cli::verify_job::{Params, verify};
use slip_cli::worker::MapTask;
use slip_exec::store::{Access, Store};
use slip_exec::worker::{Job, Task};
use slip_model::declared::Declared;
use slip_model::formats::content_id;
use slip_model::json::Value;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::transform::Ownership;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Shard};
use slip_verify::run::{Header, MapShard, Report, RunVerdict};

/// A subject tree `s/`, a post tree `post-tree/` and a store, in a
/// directory of their own that is removed on drop.
struct Tree {
    base: case_scratch::Scratch,
    subject: PathBuf,
    post: PathBuf,
    store: Store,
}

fn bytes(p: &Path) -> Vec<u8> {
    p.to_str().unwrap().as_bytes().to_vec()
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

impl Tree {
    /// `pre` in both trees, then `post` over the post tree.
    fn new(name: &str, pre: &[(&str, &str)], post: &[(&str, &str)]) -> Tree {
        let base = case_scratch::Scratch::from_root(common::work_root, &format!("wp146-{name}"))
            .unwrap()
            .canonicalized()
            .unwrap();
        let subject = base.join("s");
        let post_dir = base.join("post-tree");
        std::fs::create_dir_all(&subject).unwrap();
        std::fs::create_dir_all(&post_dir).unwrap();
        for (rel, text) in pre {
            write(&subject.join(rel), text);
            write(&post_dir.join(rel), text);
        }
        for (rel, text) in post {
            write(&post_dir.join(rel), text);
        }
        let store = Store::open(&base.join("store"), Access::Shared).unwrap();
        Tree { base, subject, post: post_dir, store }
    }

    fn observer_of(&self, main: &str, flags: &[&str]) -> Observer {
        let mut argv: Vec<Vec<u8>> = vec![b"c++".to_vec(), b"-std=c++20".to_vec()];
        argv.extend(flags.iter().map(|f| f.as_bytes().to_vec()));
        argv.push(bytes(&self.subject.join(main)));
        let command = Command { directory: bytes(&self.subject), argv, env: Vec::new() };
        Observer {
            id: command.observer_id(),
            command,
            language: Language::Cxx,
            main: FileRef {
                path: bytes(&self.subject.join(main)),
                size: 0,
                content: Digest([0; 32]),
            },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        }
    }

    fn job(&self, observer: &Observer, phase: Phase, round: u64) -> Job {
        Job {
            store: bytes(self.store.root()),
            plan: Digest([7; 32]),
            phase,
            round,
            observer: observer.clone(),
            transform: None,
            post: None,
            files: None,
            base_image: None,
        }
    }

    /// The map shard of `observer`, made by the map task and published.
    fn map(&self, observer: &Observer) -> Shard {
        let job = self.job(observer, Phase::Map, 0);
        let shard = MapTask::new().run(&job).unwrap();
        self.store
            .publish_shard(&job.plan, Phase::Map, 0, &observer.id, &shard.to_bytes())
            .unwrap();
        shard
    }

    fn image(&self) -> Image {
        Image::new(vec![RootMap { subject: bytes(&self.subject), post: bytes(&self.post) }])
            .unwrap()
    }

    /// The run's files: the subject owned, `readonly` of it read-only.
    fn files(&self, readonly: &[&str]) -> Ownership {
        let readonly = readonly.iter().map(|r| bytes(&self.subject.join(r))).collect();
        Ownership { owned: vec![bytes(&self.subject)], readonly, rebuilt: Vec::new() }
    }

    fn params(&self, declared: Declared) -> Params {
        let declared_id = content_id(&declared.to_bytes()).unwrap();
        Params {
            closed_world: false,
            pre: 0,
            declared,
            declared_id,
            image: self.image(),
            limit: 64,
            locate: 16,
        }
    }

    /// The verify task's shard of `observer`, round 1, validated.
    fn verify_with(&self, observer: &Observer, params: &Params) -> Shard {
        let job = self.job(observer, Phase::Verify, 1);
        let shard = verify(&self.store, &job, params).unwrap();
        shard.validate().unwrap();
        shard
    }

    /// The map shard as the run reads it: its status and content id.
    fn stored_map(&self, observer: &Observer) -> MapShard {
        let bytes =
            self.store.read_shard(&Digest([7; 32]), Phase::Map, 0, &observer.id).unwrap().unwrap();
        let shard = Shard::from_bytes(&bytes).unwrap();
        MapShard::Read { status: shard.outcome.status, id: content_id(&bytes).unwrap() }
    }
}

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}

/// `relocate old => :: fresh`: the rule `fresh -> old`, kind namespace.
fn old_to_fresh() -> Rule {
    Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: ident("fresh"),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident("old"),
    }
}

/// The declared changes of `slip declare` text `text` (`spec/verify.md`
/// §2.3), resolved over the records of the one-file snippets `pre` and
/// `post` (every file owned there: the keys of the entities named do not
/// depend on ownership in them). For rules on a function itself and for
/// `kept` lines, whose keys hold a signature.
fn declared_text(text: &str, pre: &str, post: &str) -> Declared {
    use slip_cli::declare::{finish, read, resolve};
    let lines = read(text).unwrap();
    let empty = RuleTable::empty();
    let resolved = resolve(&lines, &records_of(pre, &empty), &records_of(post, &empty))
        .unwrap_or_else(|e| panic!("{text}: {e}"));
    let mapped = records_of(post, &resolved.rules);
    finish(&lines, resolved, &mapped).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn records_of(source: &str, rules: &RuleTable) -> Vec<slip_digest::records::Record> {
    let files = [("main.cpp", source)];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
    let (r, errors) = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let (ast, sm, inclusions) = (p.ast, p.sm, p.inclusions());
        let r = std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn_scoped(scope, || {
                    let input = slip_digest::Input {
                        ast,
                        sm,
                        subject_path: &|file| paths.get(file.index()).cloned().unwrap_or_default(),
                        inclusions: Some(inclusions),
                    };
                    slip_digest::records::records(
                        &input,
                        rules,
                        slip_digest::ReadOnly::NO_FILE,
                        &[],
                        &[],
                        &[],
                    )
                })
                .expect("a thread for the walk")
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
        });
        (r, p.errors)
    })
    .expect("the snippet parses");
    assert_eq!(errors, 0, "{source}");
    r.expect("records")
}

/// One shape: the trees, the declared changes (`None`: `relocate old =>
/// :: fresh`), the read-only files and the observers in plan order (a
/// main file and its flags).
struct Shape<'a> {
    name: &'a str,
    pre: &'a [(&'a str, &'a str)],
    post: &'a [(&'a str, &'a str)],
    declared: Option<Declared>,
    readonly: &'a [&'a str],
    observers: &'a [(&'a str, &'a [&'a str])],
}

/// What the run said, one line per observer in plan order (its main
/// file, its verdict, its findings by kind and name, its rule use) and
/// one for the run (verdict, stale pairs, unused rules).
struct Ran {
    _tree: Tree,
    summary: String,
    verdict: RunVerdict,
    /// The run's report as text (`Report::to_text`).
    text: String,
    /// The run's report as JSON (`Report::to_json`).
    json: Value,
}

fn run(shape: Shape<'_>) -> Ran {
    let tree = Tree::new(shape.name, shape.pre, shape.post);
    let declared = shape
        .declared
        .unwrap_or_else(|| Declared::new(vec![old_to_fresh()], vec![], vec![], vec![]).unwrap());
    // The empty table takes no files (`spec/verify.md` §2.3).
    let files = (!declared.rules().is_empty()).then(|| tree.files(shape.readonly));
    let params = tree.params(declared.with_files(files));
    let header = Header {
        plan: Digest([7; 32]),
        round: 1,
        declared: params.declared_id,
        rules: params.declared.rules_id(),
        image: vec![(bytes(&tree.subject), bytes(&tree.post))],
        limit: params.limit as u64,
        locate: params.locate as u64,
        plan_observers: shape.observers.len() as u64,
        run: b"runs/0001.run".to_vec(),
    };
    let mut report = Report::new(header, &params.declared);
    let mut folder = report.has_rules().then(|| OwnershipFolder::new(&tree.store));
    let mut summary = String::new();
    let mut mains = Vec::with_capacity(shape.observers.len());
    for (pos, (main, flags)) in shape.observers.iter().enumerate() {
        let o = tree.observer_of(main, flags);
        tree.map(&o);
        let v = tree.verify_with(&o, &params);
        let verdict = v.verdict.as_ref().expect("a verdict");
        let mut line = format!("{main}: {:?}", verdict.kind);
        if !verdict.reason.is_empty() {
            let _ = write!(line, " ({})", verdict.reason);
        }
        for f in &verdict.findings {
            let _ = write!(line, " [{:?} {}]", f.kind, f.name);
        }
        // Section 44 (WP-180 fix round 4): the finding the walk dropped.
        if let Some(p) = &v.ownership_pending {
            let root = format!("{}/", tree.subject.display());
            let file = String::from_utf8_lossy(&p.file);
            let file = file.strip_prefix(root.as_str()).unwrap_or(&file);
            let _ =
                write!(line, " [pending {} {file}:{}:{}]", p.causes.join(","), p.line, p.column);
        }
        if let Some(u) = &v.rule_use {
            for x in &u.uses {
                let _ = write!(
                    line,
                    " use {} via {} direct {} kept_via {}",
                    x.rule, x.via, x.direct, x.kept_via
                );
            }
        }
        summary.push_str(line.trim_end());
        summary.push('\n');
        let map = tree.stored_map(&o);
        if let Some(f) = folder.as_mut() {
            f.add_observer(&mut report, pos as u64, &o.id, &o.main.path, Some(&v), Some(map))
                .expect("ownership fold add_observer");
        } else {
            report.add_at(pos as u64, &o.id, &o.main.path, Some(&v), Some(map));
        }
        mains.push(o.main.path);
    }
    let peak = folder.map(|f| {
        f.finish(&mut report, params.limit, &|pos| {
            mains.get(pos as usize).cloned().unwrap_or_default()
        })
        .expect("ownership fold finish")
    });
    if let Some(peak) = peak {
        report.set_ownership_counters(peak.counters());
    }
    let verdict = report.verdict();
    let _ = writeln!(
        summary,
        "run: {verdict:?} stale {} unused {}",
        report.stale().len(),
        report.unused().len()
    );
    let text = report.to_text();
    let json = report.to_json();
    Ran { _tree: tree, summary, verdict, text, json }
}

/// Pins today's summary of `shape`.
fn pin(shape: Shape<'_>, want: &str) {
    let ran = run(shape);
    assert_eq!(ran.summary, want, "\n{}", ran.summary);
}

/// The answer stage 3 gives a shape whose lists join (WP-150 item 8,
/// WP-146 ruling 2 F4): the run is not verified, and its report has an
/// `ownership` finding of `kind` (`"split"` or `"merge"`) in both text and
/// JSON, naming the entity by `name` with a 64-hex key and naming each of
/// `files` (the files of the two entries, or where both are one file, that
/// file and the two observers' main files).
fn ownership_finding(shape: Shape<'_>, kind: &str, name: &str, files: &[&str]) {
    let ran = run(shape);
    assert_eq!(ran.verdict, RunVerdict::NotVerified, "\n{}", ran.summary);
    let found_text = ran.text.lines().any(|l| {
        let low = l.to_lowercase();
        low.contains("ownership")
            && low.contains(kind)
            && l.contains(name)
            && files.iter().all(|f| l.contains(f))
    });
    assert!(
        found_text,
        "no ownership {kind} finding for {name} naming {files:?} in text:\n{}",
        ran.text
    );
    let listed = ran
        .json
        .get("ownership")
        .and_then(|o| o.get("conflicts"))
        .and_then(|c| c.get("listed"))
        .and_then(Value::as_array)
        .expect("ownership.conflicts.listed array in JSON");
    let found_json = listed.iter().any(|c| {
        let got_kind = c.get("kind").and_then(Value::as_str) == Some(kind);
        let got_key = c
            .get("key")
            .and_then(Value::as_str)
            .is_some_and(|k| k.len() == 64 && k.bytes().all(|b| b.is_ascii_hexdigit()));
        let got_name = c.get("name").and_then(Value::as_str).is_some_and(|n| n.contains(name));
        let made = c.get("made");
        let fixed = c.get("fixed");
        let paths: Vec<&str> = [
            made.and_then(|m| m.get("file")).and_then(Value::as_str),
            made.and_then(|m| m.get("first")).and_then(Value::as_str),
            fixed.and_then(|f| f.get("file")).and_then(Value::as_str),
            fixed.and_then(|f| f.get("through")).and_then(Value::as_str),
            fixed.and_then(|f| f.get("first")).and_then(Value::as_str),
        ]
        .into_iter()
        .flatten()
        .collect();
        let got_files = files.iter().all(|want| paths.iter().any(|p| p.contains(want)));
        got_kind && got_key && got_name && got_files
    });
    assert!(
        found_json,
        "no ownership {kind} finding for {name} naming {files:?} in JSON:\n{}",
        slip_model::json::write_pretty(&ran.json).unwrap()
    );
}

const RO: &[&str] = &["dep"];

// ---------------------------------------------------------------------------
// S1: the hook pair (the package's). dep/d.h declares old::hook; u1
// defines it, does not include d.h, and moves it with `old`; u0 includes
// d.h and calls the dependency's old::hook, unchanged. §3.4: WV today;
// stage 3: a finding (T), the run not verified. Both orders (§3.1
// "Attacks": the answer does not depend on the order of observers).

const S1_D: &str = "namespace old { int hook(int); }\n";
const S1_U1: &str = "namespace old { int hook(int x) { return x; } }\n";
const S1_U1_POST: &str = "namespace fresh { int hook(int x) { return x; } }\n";
const S1_U0: &str = "#include \"dep/d.h\"\nint r = old::hook(1);\n";

fn s1(observers: &'static [(&'static str, &'static [&'static str])]) -> Shape<'static> {
    Shape {
        name: "s1",
        pre: &[("dep/d.h", S1_D), ("u1.cpp", S1_U1), ("u0.cpp", S1_U0)],
        post: &[("u1.cpp", S1_U1_POST)],
        declared: None,
        readonly: RO,
        observers,
    }
}

const U0_U1: &[(&str, &[&str])] = &[("u0.cpp", &[]), ("u1.cpp", &[])];
const U1_U0: &[(&str, &[&str])] = &[("u1.cpp", &[]), ("u0.cpp", &[])];

#[test]
fn s1_hook_pair_today() {
    // Stage 3: each observer stays `Verified`, while the run is `NotVerified`
    // because the ownership fold joins T on `old::hook(int)`.
    pin(
        s1(U0_U1),
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 0 unused 0\n",
    );
    pin(
        s1(U1_U0),
        "u1.cpp: Verified use 0 via 1 direct 0 kept_via 0\nu0.cpp: Verified\n\
         run: NotVerified stale 0 unused 0\n",
    );
}

#[test]
fn s1_hook_pair_stage3() {
    for order in [U0_U1, U1_U0] {
        ownership_finding(s1(order), "split", "old::hook(int)", &["dep/d.h", "u1.cpp"]);
    }
}

// ---------------------------------------------------------------------------
// S10: the mirror (§0.1). dep/e.h already declares fresh::g; u1 defines
// old::g, does not include e.h, and moves it to fresh; u0 includes e.h and
// calls the dependency's fresh::g. After the edit the two are one
// function. §3.4: WV today, by reading; stage 3: a finding (M). Both
// orders; and under a rule on the function itself (`relocate old::g(int)
// => fresh :: =`), WV too by reading (§0.3).

const S10_E: &str = "namespace fresh { int g(int); }\n";
const S10_U1: &str = "namespace old { int g(int x) { return x; } }\n";
const S10_U1_POST: &str = "namespace fresh { int g(int x) { return x; } }\n";
const S10_U0: &str = "#include \"dep/e.h\"\nint r = fresh::g(1);\n";
const S10_U1_OWN: &str =
    "namespace old { int g(int x) { return x; } int o; }\nnamespace fresh { int m; }\n";
const S10_U1_OWN_POST: &str =
    "namespace old { int o; }\nnamespace fresh { int m; int g(int x) { return x; } }\n";

fn s10(
    observers: &'static [(&'static str, &'static [&'static str])],
    own_key: bool,
) -> Shape<'static> {
    // Under a rule on the function alone the namespaces stay: each keeps
    // a member of its own.
    let (u1, u1_post) = if own_key { (S10_U1_OWN, S10_U1_OWN_POST) } else { (S10_U1, S10_U1_POST) };
    let declared =
        own_key.then(|| declared_text("relocate old::g(int) => fresh :: =\n", u1, u1_post));
    let pre: &'static [(&str, &str)] =
        Box::leak(Box::new([("dep/e.h", S10_E), ("u1.cpp", u1), ("u0.cpp", S10_U0)]));
    let post: &'static [(&str, &str)] = Box::leak(Box::new([("u1.cpp", u1_post)]));
    Shape { name: "s10", pre, post, declared, readonly: RO, observers }
}

#[test]
fn s10_mirror_today() {
    // Stage 3: each observer stays `Verified`, while the run is `NotVerified`
    // because the ownership fold joins M on `fresh::g(int)`.
    pin(
        s10(U0_U1, false),
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 0 unused 0\n",
    );
    pin(
        s10(U1_U0, false),
        "u1.cpp: Verified use 0 via 1 direct 0 kept_via 0\nu0.cpp: Verified\n\
         run: NotVerified stale 0 unused 0\n",
    );
    // Under the rule on the function itself: also caught by M join.
    pin(
        s10(U0_U1, true),
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 0 unused 0\n",
    );
}

#[test]
fn s10_mirror_stage3() {
    for (order, own_key) in [(U0_U1, false), (U1_U0, false), (U0_U1, true)] {
        ownership_finding(s10(order, own_key), "merge", "fresh::g(int)", &["dep/e.h", "u1.cpp"]);
    }
}

// ---------------------------------------------------------------------------
// S23: S1 under a rule on the function itself, `relocate old::hook(int)
// => fresh :: =`. §0.3, §3.4: by reading, u0's dependency entity has the
// key the rule produces (`rule_use::unmapped`: direct), so u0 is stale and
// the run is not verified today (H); stage 3 adds the finding.

fn s23() -> Shape<'static> {
    // The namespaces stay: each keeps a member of its own.
    const U1: &str =
        "namespace old { int hook(int x) { return x; } int o; }\nnamespace fresh { int m; }\n";
    const U1_POST: &str =
        "namespace old { int o; }\nnamespace fresh { int m; int hook(int x) { return x; } }\n";
    Shape {
        pre: &[("dep/d.h", S1_D), ("u1.cpp", U1), ("u0.cpp", S1_U0)],
        post: &[("u1.cpp", U1_POST)],
        declared: Some(declared_text("relocate old::hook(int) => fresh :: =\n", U1, U1_POST)),
        ..s1(U0_U1)
    }
}

#[test]
fn s23_own_key_rule_pair_today() {
    pin(
        s23(),
        "u0.cpp: Verified use 0 via 0 direct 1 kept_via 0\n\
         u1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 1 unused 0\n",
    );
}

#[test]
fn s23_own_key_rule_pair_stage3() {
    ownership_finding(s23(), "split", "old::hook(int)", &["dep/d.h", "u1.cpp"]);
}

// ---------------------------------------------------------------------------
// S2: a class the dependency forward-declares and owned code defines.
// §3.4: WV today, by reading; stage 3: a finding at old::W.

fn s2() -> Shape<'static> {
    Shape {
        name: "s2",
        pre: &[
            ("dep/d.h", "namespace old { struct W; void take(W*); }\n"),
            ("own/w.h", "namespace old { struct W { int x; }; }\n"),
            ("u1.cpp", "#include \"own/w.h\"\nint a = sizeof(old::W);\n"),
            ("u0.cpp", "#include \"dep/d.h\"\nvoid f(old::W* p) { old::take(p); }\n"),
        ],
        post: &[
            ("own/w.h", "namespace fresh { struct W { int x; }; }\n"),
            ("u1.cpp", "#include \"own/w.h\"\nint a = sizeof(fresh::W);\n"),
        ],
        declared: None,
        readonly: RO,
        observers: U0_U1,
    }
}

#[test]
fn s2_class_forward_declared_today() {
    pin(
        s2(),
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 0 unused 0\n",
    );
}

#[test]
fn s2_class_forward_declared_stage3() {
    ownership_finding(s2(), "split", "old::W", &["dep/d.h", "own/w.h"]);
}

// ---------------------------------------------------------------------------
// S3: a variable a dependency declares `extern`. WV today; stage 3: a
// finding.

fn s3() -> Shape<'static> {
    Shape {
        name: "s3",
        pre: &[
            ("dep/d.h", "namespace old { extern int level; }\n"),
            ("u1.cpp", "namespace old { int level = 0; }\n"),
            ("u0.cpp", "#include \"dep/d.h\"\nint r = old::level;\n"),
        ],
        post: &[("u1.cpp", "namespace fresh { int level = 0; }\n")],
        declared: None,
        readonly: RO,
        observers: U0_U1,
    }
}

#[test]
fn s3_extern_variable_today() {
    pin(
        s3(),
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 0 unused 0\n",
    );
}

#[test]
fn s3_extern_variable_stage3() {
    ownership_finding(s3(), "split", "old::level", &["dep/d.h", "u1.cpp"]);
}

// ---------------------------------------------------------------------------
// S4: a function template owned code defines and a dependency declares.
// WV today; stage 3: a finding.

fn s4() -> Shape<'static> {
    Shape {
        name: "s4",
        pre: &[
            ("dep/d.h", "namespace old { template <class T> T conv(T); }\n"),
            ("u1.cpp", "namespace old { template <class T> T conv(T t) { return t; } }\n"),
            ("u0.cpp", "#include \"dep/d.h\"\nint r = old::conv(1);\n"),
        ],
        post: &[("u1.cpp", "namespace fresh { template <class T> T conv(T t) { return t; } }\n")],
        declared: None,
        readonly: RO,
        observers: U0_U1,
    }
}

#[test]
fn s4_function_template_today() {
    pin(
        s4(),
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 0 unused 0\n",
    );
}

#[test]
fn s4_function_template_stage3() {
    ownership_finding(s4(), "split", "old::conv", &["dep/d.h", "u1.cpp"]);
}

// ---------------------------------------------------------------------------
// S5: a namespace. dep/d.h opens old; u1 moves its own old to fresh. The
// unit `old` merges by rule (`spec/verify.md` §2.1): verified, rightly
// (H), today and after stage 3 (no entry for a namespace).

#[test]
fn s5_namespace_today() {
    pin(
        Shape {
            name: "s5",
            pre: &[
                ("dep/d.h", "namespace old { struct D; }\n"),
                ("u1.cpp", "namespace old { struct A {}; }\nint a = sizeof(old::A);\n"),
                ("u0.cpp", "#include \"dep/d.h\"\nold::D* p = nullptr;\n"),
            ],
            post: &[("u1.cpp", "namespace fresh { struct A {}; }\nint a = sizeof(fresh::A);\n")],
            declared: None,
            readonly: RO,
            observers: U0_U1,
        },
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: Verified stale 0 unused 0\n",
    );
}

// ---------------------------------------------------------------------------
// S6: an inline function defined in an owned header that a dependency
// header also declares. WV where u0 includes only the dependency's header;
// a collision in u0 (H) where it includes both.

fn s6(u0_both: bool) -> Shape<'static> {
    let u0 = if u0_both {
        "#include \"dep/d.h\"\n#include \"own/t.h\"\nint r = old::twice(1);\n"
    } else {
        "#include \"dep/d.h\"\nint r = old::twice(1);\n"
    };
    let u0_post = if u0_both {
        "#include \"dep/d.h\"\n#include \"own/t.h\"\nint r = fresh::twice(1);\n"
    } else {
        u0
    };
    let pre: &'static [(&str, &str)] = Box::leak(Box::new([
        ("dep/d.h", "namespace old { int twice(int); }\n"),
        ("own/t.h", "namespace old { inline int twice(int x) { return 2 * x; } }\n"),
        ("u1.cpp", "#include \"own/t.h\"\nint a = old::twice(1);\n"),
        ("u0.cpp", u0),
    ]));
    let post: &'static [(&str, &str)] = Box::leak(Box::new([
        ("own/t.h", "namespace fresh { inline int twice(int x) { return 2 * x; } }\n"),
        ("u1.cpp", "#include \"own/t.h\"\nint a = fresh::twice(1);\n"),
        ("u0.cpp", u0_post),
    ]));
    Shape { name: "s6", pre, post, declared: None, readonly: RO, observers: U0_U1 }
}

#[test]
fn s6_inline_function_today() {
    pin(
        s6(false),
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 0 unused 0\n",
    );
    // u0 includes both: the collision of one observer (H).
    pin(
        s6(true),
        "u0.cpp: Mismatch [Indeterminate old::twice(int)] use 0 via 1 direct 0 kept_via 0\n\
         u1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 0 unused 0\n",
    );
}

#[test]
fn s6_inline_function_stage3() {
    ownership_finding(s6(false), "split", "old::twice(int)", &["dep/d.h", "own/t.h"]);
}

// ---------------------------------------------------------------------------
// S7: a specialisation of a dependency's template. Where owned code
// redeclares the template (own/fwd.h), u1 reads the template as owned and
// moves it with its specialisation: WV (S2 for the template); stage 3: a
// finding at old::box. Where every observer that sees the specialisation
// sees the dependency's template (own/spec.h includes d.h), the
// specialisation follows the template's ownership: H.

fn s7() -> Shape<'static> {
    Shape {
        name: "s7",
        pre: &[
            ("dep/d.h", "namespace old { template <class T> struct box {}; }\n"),
            (
                "own/fwd.h",
                "namespace old { template <class T> struct box; struct Mine {};\n\
                 template <> struct box<Mine> { int v; }; }\n",
            ),
            ("u1.cpp", "#include \"own/fwd.h\"\nint a = sizeof(old::box<old::Mine>);\n"),
            ("u0.cpp", "#include \"dep/d.h\"\nold::box<int> b;\n"),
        ],
        post: &[
            (
                "own/fwd.h",
                "namespace fresh { template <class T> struct box; struct Mine {};\n\
                 template <> struct box<Mine> { int v; }; }\n",
            ),
            ("u1.cpp", "#include \"own/fwd.h\"\nint a = sizeof(fresh::box<fresh::Mine>);\n"),
        ],
        declared: None,
        readonly: RO,
        observers: U0_U1,
    }
}

#[test]
fn s7_specialisation_today() {
    pin(
        s7(),
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 0 unused 0\n",
    );
    // Every observer that sees the specialisation sees the dependency's
    // template: Mine moves, the specialisation stays the template's.
    pin(
        Shape {
            name: "s7-h",
            pre: &[
                ("dep/d.h", "namespace old { template <class T> struct box {}; }\n"),
                (
                    "own/spec.h",
                    "#include \"../dep/d.h\"\nnamespace old { struct Mine {}; }\n\
                     template <> struct old::box<old::Mine> { int v; };\n",
                ),
                ("u1.cpp", "#include \"own/spec.h\"\nint a = sizeof(old::box<old::Mine>);\n"),
                ("u0.cpp", "#include \"dep/d.h\"\nold::box<int> b;\n"),
            ],
            post: &[
                (
                    "own/spec.h",
                    "#include \"../dep/d.h\"\nnamespace fresh { struct Mine {}; }\n\
                     template <> struct old::box<fresh::Mine> { int v; };\n",
                ),
                ("u1.cpp", "#include \"own/spec.h\"\nint a = sizeof(old::box<fresh::Mine>);\n"),
            ],
            declared: None,
            readonly: RO,
            observers: U0_U1,
        },
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: Verified stale 0 unused 0\n",
    );
}

#[test]
fn s7_specialisation_stage3() {
    ownership_finding(s7(), "split", "old::box", &["dep/d.h", "own/fwd.h"]);
}

// ---------------------------------------------------------------------------
// S8: a friend a dependency's class declares and owned code defines. u1
// sees only the dependency's forward declaration of D. §3.4: WV today, by
// reading; stage 3: a finding at old::peek(const old::D &).

fn s8() -> Shape<'static> {
    Shape {
        name: "s8",
        pre: &[
            ("dep/d.h", "namespace old { struct D { friend int peek(const D&); int v; }; }\n"),
            ("dep/fwd.h", "namespace old { struct D; }\n"),
            (
                "u1.cpp",
                "#include \"dep/fwd.h\"\nnamespace old { int peek(const D&) { return 0; } }\n",
            ),
            ("u0.cpp", "#include \"dep/d.h\"\nint r(const old::D& d) { return peek(d); }\n"),
        ],
        post: &[(
            "u1.cpp",
            "#include \"dep/fwd.h\"\nnamespace fresh { int peek(const old::D&) { return 0; } }\n",
        )],
        declared: None,
        readonly: RO,
        observers: U0_U1,
    }
}

#[test]
fn s8_friend_of_dependency_class_today() {
    pin(
        s8(),
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 0 unused 0\n",
    );
}

#[test]
fn s8_friend_of_dependency_class_stage3() {
    ownership_finding(s8(), "split", "old::peek(const old::D &)", &["dep/d.h", "u1.cpp"]);
}

// ---------------------------------------------------------------------------
// S9: `a4-owned-header-both-ways` across observers. own/own.h is entered
// through the read-only dep/ro_inc.h in u0 (read-only there by the
// include-chain rule) and directly in u1. The entity moved: u0 is a
// mismatch (H for the verdict); stage 3 adds the finding (M).

fn s9() -> Shape<'static> {
    Shape {
        name: "s9",
        pre: &[
            ("dep/ro_inc.h", "#include \"../own/own.h\"\n"),
            ("own/own.h", "namespace old { int g(int); }\n"),
            ("u1.cpp", "#include \"own/own.h\"\nint a = old::g(1);\n"),
            ("u0.cpp", "#include \"dep/ro_inc.h\"\nint r = old::g(1);\n"),
        ],
        post: &[
            ("own/own.h", "namespace fresh { int g(int); }\n"),
            ("u1.cpp", "#include \"own/own.h\"\nint a = fresh::g(1);\n"),
            ("u0.cpp", "#include \"dep/ro_inc.h\"\nint r = fresh::g(1);\n"),
        ],
        declared: None,
        readonly: RO,
        observers: U0_U1,
    }
}

#[test]
fn s9_owned_header_both_ways_today() {
    pin(
        s9(),
        "u0.cpp: Mismatch [Changed r] [Removed old] [Removed old::g(int)] [Added fresh] \
         [Added fresh::g(int)]\n\
         u1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 0 unused 0\n",
    );
}

#[test]
fn s9_owned_header_both_ways_stage3() {
    // Both entries are in own/own.h: the finding names it and the two
    // observers.
    ownership_finding(s9(), "merge", "fresh::g(int)", &["own/own.h", "u0.cpp", "u1.cpp"]);
}

// ---------------------------------------------------------------------------
// S11: S1 with the hook not moved and `kept old::hook(int)`; u0 moves
// something of its own so that the rule is used. Verified, rightly (H).

#[test]
fn s11_hook_kept_today() {
    let u0 = "#include \"dep/d.h\"\nnamespace old { inline int f0() { return 0; } }\n\
              int r = old::f0() + old::hook(1);\n";
    let u0_post = "#include \"dep/d.h\"\nnamespace fresh { inline int f0() { return 0; } }\n\
                   int r = fresh::f0() + old::hook(1);\n";
    let snippet_pre =
        "namespace old { int hook(int x) { return x; } inline int f0() { return 0; } }\n";
    let snippet_post = "namespace old { int hook(int x) { return x; } }\n\
                        namespace fresh { inline int f0() { return 0; } }\n";
    pin(
        Shape {
            name: "s11",
            pre: &[("dep/d.h", S1_D), ("u1.cpp", S1_U1), ("u0.cpp", u0)],
            post: &[("u0.cpp", u0_post)],
            declared: Some(declared_text(
                "relocate old => :: fresh\nkept old::hook(int)\n",
                snippet_pre,
                snippet_post,
            )),
            readonly: RO,
            observers: U0_U1,
        },
        "u0.cpp: Verified use 0 via 1 direct 0 kept_via 0\nu1.cpp: Verified\n\
         run: Verified stale 0 unused 0\n",
    );
}

// ---------------------------------------------------------------------------
// S12: S1 with a third observer that sees neither declaration. As S1: WV
// today; stage 3: the finding; the third changes nothing.

fn s12() -> Shape<'static> {
    Shape {
        name: "s12",
        pre: &[("dep/d.h", S1_D), ("u1.cpp", S1_U1), ("u0.cpp", S1_U0), ("u2.cpp", "int z;\n")],
        observers: &[("u0.cpp", &[]), ("u1.cpp", &[]), ("u2.cpp", &[])],
        ..s1(U0_U1)
    }
}

#[test]
fn s12_third_observer_today() {
    pin(
        s12(),
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\nu2.cpp: Verified\n\
         run: NotVerified stale 0 unused 0\n",
    );
}

#[test]
fn s12_third_observer_stage3() {
    ownership_finding(s12(), "split", "old::hook(int)", &["dep/d.h", "u1.cpp"]);
}

// ---------------------------------------------------------------------------
// S13: WP-140's two views of a namespace: dep/d.h opens fresh; u0 moves
// old into it beside the dependency's members, u1 does not include d.h.
// By rule (the owned view): verified, rightly (H).

#[test]
fn s13_two_view_namespace_today() {
    let u0 = "#include \"dep/d.h\"\nnamespace old { inline int f0() { return 0; } }\n\
              int u0() { return old::f0() + sizeof(fresh::D); }\n";
    let u1 = "namespace old { inline int f1() { return 1; } }\nint u1() { return old::f1(); }\n";
    pin(
        Shape {
            name: "s13",
            pre: &[
                ("dep/d.h", "namespace fresh { struct D {}; }\n"),
                ("u0.cpp", u0),
                ("u1.cpp", u1),
            ],
            post: &[
                ("u0.cpp", &*Box::leak(u0.replace("old", "fresh").into_boxed_str())),
                ("u1.cpp", &*Box::leak(u1.replace("old", "fresh").into_boxed_str())),
            ],
            declared: None,
            readonly: RO,
            observers: U0_U1,
        },
        "u0.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         u1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: Verified stale 0 unused 0\n",
    );
}

// ---------------------------------------------------------------------------
// S14: an entity a dependency declares that the edit does not move:
// dep/d.h declares old::other, u1 defines it and leaves it (and moves f).
// u1 is stale by `direct` unless `kept old::other(int)`; with it, verified,
// rightly (H).

#[test]
fn s14_dependency_declares_not_moved_today() {
    const U1: &str = "namespace old { int other(int x) { return x; } int f() { return 1; } }\n";
    const U1_POST: &str = "namespace old { int other(int x) { return x; } }\n\
                           namespace fresh { int f() { return 1; } }\n";
    let (u1, u1_post) = (U1, U1_POST);
    let shape = |declared| Shape {
        name: "s14",
        pre: &[
            ("dep/d.h", "namespace old { int other(int); }\n"),
            ("u1.cpp", U1),
            ("u0.cpp", "#include \"dep/d.h\"\nint r = old::other(1);\n"),
        ],
        post: &[("u1.cpp", U1_POST)],
        declared,
        readonly: RO,
        observers: U0_U1,
    };
    pin(
        shape(None),
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 1 kept_via 0\n\
         run: NotVerified stale 1 unused 0\n",
    );
    pin(
        shape(Some(declared_text("relocate old => :: fresh\nkept old::other(int)\n", u1, u1_post))),
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: Verified stale 0 unused 0\n",
    );
}

// ---------------------------------------------------------------------------
// S15, a limit (§3.6): no observer of the run includes the dependency's
// header (`tests/rules/owned/observer-includes-owned-only`). dep/d.h
// forward-declares old::Both; two owned observers define and use it and
// move it. No observer shows the dependency's reading: WV today, and
// still after stage 3 (no fixed entry anywhere); `spec/verify.md` §8 and
// "Open questions" ("A dependency's header no observer includes").

#[test]
fn s15_no_observer_includes_the_header_today() {
    pin(
        Shape {
            name: "s15",
            pre: &[
                ("dep/d.h", "namespace old { struct Both; }\n"),
                ("own/both.h", "namespace old { struct Both { int v; }; }\n"),
                ("u1.cpp", "#include \"own/both.h\"\nint a = sizeof(old::Both);\n"),
                ("u0.cpp", "#include \"own/both.h\"\nint r(old::Both b) { return b.v; }\n"),
            ],
            post: &[
                ("own/both.h", "namespace fresh { struct Both { int v; }; }\n"),
                ("u1.cpp", "#include \"own/both.h\"\nint a = sizeof(fresh::Both);\n"),
                ("u0.cpp", "#include \"own/both.h\"\nint r(fresh::Both b) { return b.v; }\n"),
            ],
            declared: None,
            readonly: RO,
            observers: U0_U1,
        },
        "u0.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         u1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: Verified stale 0 unused 0\n",
    );
}

// ---------------------------------------------------------------------------
// S16, a limit (§3.6): a name pasted by a dependency's macro
// (`tests/rules/owned/dependency-macro-name-pasted`). The name is spelled
// in scratch space and decided by its expansion location: owned in every
// observer, no fixed entry. WV today and after stage 3; WP-116 is to
// close it.

#[test]
fn s16_pasted_name_today() {
    let d = "#define DECL_INIT() void legacy_##init();\n";
    let u0 = "#include \"dep/d.h\"\nnamespace old { DECL_INIT() }\nvoid user() { old::legacy_init(); }\n";
    let u1 = "#include \"dep/d.h\"\nnamespace old { DECL_INIT() }\nvoid other() { old::legacy_init(); }\n";
    pin(
        Shape {
            name: "s16",
            pre: &[("dep/d.h", d), ("u0.cpp", u0), ("u1.cpp", u1)],
            post: &[
                ("u0.cpp", &*Box::leak(u0.replace("old", "fresh").into_boxed_str())),
                ("u1.cpp", &*Box::leak(u1.replace("old", "fresh").into_boxed_str())),
            ],
            declared: None,
            readonly: RO,
            observers: U0_U1,
        },
        "u0.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         u1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: Verified stale 0 unused 0\n",
    );
}

// ---------------------------------------------------------------------------
// S17, a limit (§3.6): an inclusion the walk cannot see
// (`dependency-built-against-owned-type-direct-first`). own/user_types.h
// is owned; the read-only dep/dep.h includes it; every observer enters it
// directly first and dep.h's `#include` is skipped by `#pragma once`: owned
// everywhere, WV today and after stage 3 (Kiln's WP-2111). Where one
// observer enters it through the dependency first, that observer is a
// mismatch (H; `-through-dependency-first`).

fn s17(through_first: bool) -> Shape<'static> {
    let pre_types = "#pragma once\nnamespace old { struct UserData { int v; }; }\n\
                     namespace old_cfg { typedef old::UserData data_t; }\n";
    let post_types = "#pragma once\nnamespace fresh { struct UserData { int v; }; }\n\
                      namespace old_cfg { typedef fresh::UserData data_t; }\n";
    let dep =
        "#include \"../own/user_types.h\"\nnamespace old { void consume(old_cfg::data_t*); }\n";
    let u = |name: &str, ns: &str, first: bool| -> &'static str {
        let includes = if first {
            "#include \"dep/dep.h\"\n#include \"own/user_types.h\"\n"
        } else {
            "#include \"own/user_types.h\"\n#include \"dep/dep.h\"\n"
        };
        Box::leak(
            format!("{includes}void {name}({ns}::UserData* p) {{ old::consume(p); }}\n")
                .into_boxed_str(),
        )
    };
    let pre: &'static [(&str, &str)] = Box::leak(Box::new([
        ("own/user_types.h", pre_types),
        ("dep/dep.h", dep),
        ("u0.cpp", u("user0", "old", through_first)),
        ("u1.cpp", u("user1", "old", false)),
    ]));
    let post: &'static [(&str, &str)] = Box::leak(Box::new([
        ("own/user_types.h", post_types),
        ("u0.cpp", u("user0", "fresh", through_first)),
        ("u1.cpp", u("user1", "fresh", false)),
    ]));
    Shape { name: "s17", pre, post, declared: None, readonly: RO, observers: U0_U1 }
}

#[test]
fn s17_guard_skipped_inclusion_today() {
    // WP-180 closed S17 per observer: even when own/user_types.h is entered
    // directly first, dep/dep.h's #pragma once-skipped #include makes it
    // read-only, so both u0 and u1 mismatch and the run is NotVerified.
    pin(
        s17(false),
        "u0.cpp: Mismatch [Changed old_cfg::data_t] [Removed old::consume(old::UserData *)] \
         [Removed old::UserData] [Removed old::UserData::v] [Removed user0(old::UserData *)] \
         [Added fresh] [Added old::consume(fresh::UserData *)] [Added fresh::UserData::v] \
         [Added fresh::UserData] [Added user0(fresh::UserData *)]\n\
         u1.cpp: Mismatch [Changed old_cfg::data_t] [Removed old::consume(old::UserData *)] \
         [Removed old::UserData] [Removed old::UserData::v] [Removed user1(old::UserData *)] \
         [Added fresh] [Added old::consume(fresh::UserData *)] [Added fresh::UserData::v] \
         [Added fresh::UserData] [Added user1(fresh::UserData *)]\n\
         run: NotVerified stale 0 unused 1\n",
    );
    pin(
        s17(true),
        "u0.cpp: Mismatch [Changed old_cfg::data_t] [Removed old::consume(old::UserData *)] \
         [Removed old::UserData] [Removed old::UserData::v] [Removed user0(old::UserData *)] \
         [Added fresh] [Added old::consume(fresh::UserData *)] [Added fresh::UserData::v] \
         [Added fresh::UserData] [Added user0(fresh::UserData *)]\n\
         u1.cpp: Mismatch [Changed old_cfg::data_t] [Removed old::consume(old::UserData *)] \
         [Removed old::UserData] [Removed old::UserData::v] [Removed user1(old::UserData *)] \
         [Added fresh] [Added old::consume(fresh::UserData *)] [Added fresh::UserData::v] \
         [Added fresh::UserData] [Added user1(fresh::UserData *)]\n\
         run: NotVerified stale 0 unused 1\n",
    );
}

#[test]
fn s17_through_dependency_first_stage3() {
    // WP-180 closes S17 per observer, so both u0 (through-first) and u1
    // (direct-first with dep/dep.h skipping own/user_types.h) now agree that
    // own/user_types.h is read-only (`observer mismatch 2`, `conflicts 0`).
    // To exercise a cross-TU ownership conflict where one observer does not
    // include dep/dep.h at all, see `s17_cross_tu_skip_tainted_stage3`.
    let out = run(s17(true));
    assert_eq!(out.verdict, RunVerdict::NotVerified, "{}", out.text);
    assert!(out.text.contains("observer mismatch 2"), "{}", out.text);
    assert!(out.text.contains("ownership observers 2 of 2 conflicts 0"), "{}", out.text);
}

#[test]
fn s17_cross_tu_skip_tainted_stage3() {
    // WP-180 FR2 cross-TU probe (`zz_cross_tu`): u0 includes ONLY own/user_types.h
    // (owned -> Verified, made fresh::UserData); u1 includes own/user_types.h
    // directly first and then dep/dep.h (skip-tainted -> Mismatch, fixed M
    // fresh::UserData). The run is NotVerified with a WP-150 Stage 3 ownership
    // merge conflict naming own/user_types.h, u0.cpp, and u1.cpp.
    let pre_types = "#pragma once\nnamespace old { struct UserData { int v; }; }\n\
                     namespace old_cfg { typedef old::UserData data_t; }\n";
    let post_types = "#pragma once\nnamespace fresh { struct UserData { int v; }; }\n\
                      namespace old_cfg { typedef fresh::UserData data_t; }\n";
    let dep =
        "#include \"../own/user_types.h\"\nnamespace old { void consume(old_cfg::data_t*); }\n";
    let u0_pre = "#include \"own/user_types.h\"\nint user0(old::UserData* p) { return p->v; }\n";
    let u0_post = "#include \"own/user_types.h\"\nint user0(fresh::UserData* p) { return p->v; }\n";
    let u1_pre = "#include \"own/user_types.h\"\n#include \"dep/dep.h\"\n\
                  void user1(old::UserData* p) { old::consume(p); }\n";
    let u1_post = "#include \"own/user_types.h\"\n#include \"dep/dep.h\"\n\
                   void user1(fresh::UserData* p) { old::consume(p); }\n";
    let shape = Shape {
        name: "s17-cross-tu",
        pre: &[
            ("own/user_types.h", pre_types),
            ("dep/dep.h", dep),
            ("u0.cpp", u0_pre),
            ("u1.cpp", u1_pre),
        ],
        post: &[("own/user_types.h", post_types), ("u0.cpp", u0_post), ("u1.cpp", u1_post)],
        declared: None,
        readonly: RO,
        observers: U0_U1,
    };
    ownership_finding(shape, "merge", "fresh::UserData", &["own/user_types.h", "u0.cpp", "u1.cpp"]);

    // With a skipped group in own/user_types.h: u0 stays Verified, while u1
    // gets Mismatch plus [Indeterminate <order>], and the run is NotVerified.
    let pre_types_cond = "#pragma once\n#if 0\n#include \"unused.h\"\n#endif\n\
                          namespace old { struct UserData { int v; }; }\n\
                          namespace old_cfg { typedef old::UserData data_t; }\n";
    let post_types_cond = "#pragma once\n#if 0\n#include \"unused.h\"\n#endif\n\
                           namespace fresh { struct UserData { int v; }; }\n\
                           namespace old_cfg { typedef fresh::UserData data_t; }\n";
    let shape_cond = Shape {
        name: "s17-cross-tu-cond",
        pre: &[
            ("own/user_types.h", pre_types_cond),
            ("dep/dep.h", dep),
            ("u0.cpp", u0_pre),
            ("u1.cpp", u1_pre),
        ],
        post: &[("own/user_types.h", post_types_cond), ("u0.cpp", u0_post), ("u1.cpp", u1_post)],
        declared: None,
        readonly: RO,
        observers: U0_U1,
    };
    let out = run(shape_cond);
    assert_eq!(out.verdict, RunVerdict::NotVerified, "{}", out.text);
    assert!(
        out.text.contains("ownership/skipped-group-in-tainted-file"),
        "expected W1 cause in cross-TU skipped-group report:\n{}",
        out.text
    );

    // Reverse observer order (`u1` skip-tainted BEFORE `u0` owned-only):
    // Stage 3 ownership merge conflict must be completely order-independent.
    let u1_u0: &[(&str, &[&str])] = &[("u1.cpp", &[]), ("u0.cpp", &[])];
    let shape_rev = Shape {
        name: "s17-cross-tu-reverse",
        pre: &[
            ("own/user_types.h", pre_types),
            ("dep/dep.h", dep),
            ("u0.cpp", u0_pre),
            ("u1.cpp", u1_pre),
        ],
        post: &[("own/user_types.h", post_types), ("u0.cpp", u0_post), ("u1.cpp", u1_post)],
        declared: None,
        readonly: RO,
        observers: u1_u0,
    };
    ownership_finding(
        shape_rev,
        "merge",
        "fresh::UserData",
        &["own/user_types.h", "u0.cpp", "u1.cpp"],
    );
}

// ---------------------------------------------------------------------------
// S18: a declaration whose name a dependency macro spells in u0 (-DUSE_DEP
// includes dep/m.h) and an owned macro in u1 (own/m.h); the text of both
// is `struct Thing {};`. In u0 Thing is the dependency's and moved: a
// mismatch (H).

fn s18() -> Shape<'static> {
    let m = "#define THING struct Thing { int v; };\n";
    let u = |ns: &str| -> &'static str {
        Box::leak(
            format!(
                "#ifdef USE_DEP\n#include \"dep/m.h\"\n#else\n#include \"own/m.h\"\n#endif\n\
                 namespace {ns} {{ THING }}\nint a = sizeof({ns}::Thing);\n"
            )
            .into_boxed_str(),
        )
    };
    Shape {
        name: "s18",
        pre: Box::leak(Box::new([("dep/m.h", m), ("own/m.h", m), ("u.cpp", u("old"))])),
        post: Box::leak(Box::new([("u.cpp", u("fresh"))])),
        declared: None,
        readonly: RO,
        observers: &[("u.cpp", &["-DUSE_DEP"]), ("u.cpp", &[])],
    }
}

#[test]
fn s18_name_token_both_ways_today() {
    pin(
        s18(),
        "u.cpp: Mismatch [Changed a] [Removed old::Thing::v] [Removed old::Thing] \
         [Added fresh (the dependency's part of fresh)] [Added fresh::Thing::v] \
         [Added fresh::Thing] use 0 via 1 direct 0 kept_via 0\n\
         u.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 0 unused 0\n",
    );
}

#[test]
fn s18_name_token_both_ways_stage3() {
    ownership_finding(s18(), "merge", "fresh::Thing", &["dep/m.h", "own/m.h"]);
}

// ---------------------------------------------------------------------------
// S19: internal linkage. dep/d.h has its own `static` old::helper; u1 has
// another and moves it. Two entities by the language, alike by key: not to
// be reported. Verified, rightly (H).

#[test]
fn s19_internal_linkage_today() {
    pin(
        Shape {
            name: "s19",
            pre: &[
                ("dep/d.h", "namespace old { static int helper() { return 0; } }\n"),
                (
                    "u1.cpp",
                    "namespace old { static int helper() { return 1; } }\nint a = old::helper();\n",
                ),
                ("u0.cpp", "#include \"dep/d.h\"\nint r = old::helper();\n"),
            ],
            post: &[(
                "u1.cpp",
                "namespace fresh { static int helper() { return 1; } }\nint a = fresh::helper();\n",
            )],
            declared: None,
            readonly: RO,
            observers: U0_U1,
        },
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: Verified stale 0 unused 0\n",
    );
}

// ---------------------------------------------------------------------------
// S20: `extern "C"`. The key's parent is `c_linkage`; no namespace rule
// changes it and the symbol is the same: verified, rightly (H).

#[test]
fn s20_extern_c_today() {
    pin(
        Shape {
            name: "s20",
            pre: &[
                ("dep/d.h", "extern \"C\" int c_hook(int);\n"),
                ("u1.cpp", "namespace old { extern \"C\" { int c_hook(int x) { return x; } } }\n"),
                ("u0.cpp", "#include \"dep/d.h\"\nint r = c_hook(1);\n"),
            ],
            post: &[(
                "u1.cpp",
                "namespace fresh { extern \"C\" { int c_hook(int x) { return x; } } }\n",
            )],
            declared: None,
            readonly: RO,
            observers: U0_U1,
        },
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: Verified stale 0 unused 0\n",
    );
}

// ---------------------------------------------------------------------------
// S21: an alias a dependency declares and owned code redeclares and
// moves. Verified today; no binary holds an alias. By ruling 4 (every kind
// that collides in one observer, less internal linkage) stage 3 reports
// it: pending, the run not verified.

fn s21() -> Shape<'static> {
    Shape {
        name: "s21",
        pre: &[
            ("dep/d.h", "namespace old { typedef int id_t; }\n"),
            ("u1.cpp", "namespace old { typedef int id_t; }\nold::id_t a = 0;\n"),
            ("u0.cpp", "#include \"dep/d.h\"\nold::id_t r = 1;\n"),
        ],
        post: &[("u1.cpp", "namespace fresh { typedef int id_t; }\nfresh::id_t a = 0;\n")],
        declared: None,
        readonly: RO,
        observers: U0_U1,
    }
}

#[test]
fn s21_alias_today() {
    pin(
        s21(),
        "u0.cpp: Verified\nu1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 0 unused 0\n",
    );
}

#[test]
fn s21_alias_stage3() {
    ownership_finding(s21(), "split", "old::id_t", &["dep/d.h", "u1.cpp"]);
}

// ---------------------------------------------------------------------------
// S22: a dependency's class template declares a friend. u1 defines and
// moves old::peek(old::D<int>&); u0 instantiates old::D<int> from d.h and
// calls peek. The template's grant exposes the split to u1 even without
// instantiating the class there (Kiln WP-5134, Slip WP-434).

fn s22() -> Shape<'static> {
    const D: &str =
        "namespace old { template <class T> struct D { friend int peek(D<int>&); T v; }; }\n";
    Shape {
        name: "s22",
        pre: &[
            ("dep/d.h", D),
            (
                "u1.cpp",
                "#include \"dep/d.h\"\nnamespace old { int peek(D<int>& d) { return 0; } }\n",
            ),
            ("u0.cpp", "#include \"dep/d.h\"\nold::D<int> x;\nint r = peek(x);\n"),
        ],
        post: &[(
            "u1.cpp",
            "#include \"dep/d.h\"\nnamespace fresh { int peek(old::D<int>& d) { return 0; } }\n",
        )],
        declared: None,
        readonly: RO,
        observers: U0_U1,
    }
}

#[test]
fn s22_friend_of_class_template_detects_split_without_instantiation() {
    pin(
        s22(),
        "u0.cpp: Verified\nu1.cpp: Mismatch [Changed old::D] \
         [Removed old::D::<friend old::peek(old::D<int> &)>] \
         [Added old::D::friend old::peek(old::D<int> &)] \
         [Added old::D::<friend old::peek(old::D<int> &)>] use 0 via 1 direct 0 kept_via 0\n\
         run: NotVerified stale 0 unused 0\n",
    );
}

#[test]
fn s22_friend_of_class_template_stage3() {
    ownership_finding(s22(), "split", "old::peek(old::D<int> &)", &["dep/d.h", "u1.cpp"]);
}

// ---------------------------------------------------------------------------
// WP-150 stage 2: section 35 (`ownership`), content-addressed OwnershipList
// blobs, counters `verify.ownership.{made,fixed,lists,bytes}`, worker blob
// deduplication, and inertness for verdicts (`spec/model.md` §8.9).

fn counter_value(shard: &Shard, name: &str) -> Option<u64> {
    shard.counters.iter().find(|c| c.name == name).map(|c| c.value)
}

fn read_lists(store: &Store, shard: &Shard) -> Vec<(Digest, slip_model::OwnershipList, usize)> {
    let ids = shard.ownership.as_ref().expect("section 35 present");
    assert!(ids.windows(2).all(|w| w[0] < w[1]), "section 35 not strictly ascending");
    ids.iter()
        .map(|id| {
            let bytes = store
                .read_blob(id)
                .expect("read_blob")
                .unwrap_or_else(|| panic!("blob {id} missing from store"));
            let list = slip_model::OwnershipList::from_bytes(&bytes)
                .unwrap_or_else(|e| panic!("blob {id} failed to decode: {e}"));
            let len = bytes.len();
            (*id, list, len)
        })
        .collect()
}

#[test]
fn wp150_stage2_blobs_and_counters_end_to_end() {
    use slip_model::ownership::FixedAs;

    // S1: u0 has fixed T old::hook(int) in dep/d.h; u1 has made fresh::hook(int) in u1.cpp.
    let tree = Tree::new(
        "wp150-s1",
        &[("dep/d.h", S1_D), ("u1.cpp", S1_U1), ("u0.cpp", S1_U0)],
        &[("u1.cpp", S1_U1_POST)],
    );
    let declared = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(RO)));
    let params = tree.params(declared);
    let u0 = tree.observer_of("u0.cpp", &[]);
    let u1 = tree.observer_of("u1.cpp", &[]);
    tree.map(&u0);
    tree.map(&u1);

    let s0 = tree.verify_with(&u0, &params);
    let s1 = tree.verify_with(&u1, &params);

    // Check u0's section 35, blob and counters.
    let lists0 = read_lists(&tree.store, &s0);
    assert_eq!(lists0.len(), 1);
    let (_, l0, len0) = &lists0[0];
    assert_eq!(l0.file, bytes(&tree.subject.join("dep/d.h")));
    assert!(l0.through.is_empty());
    assert!(l0.made.is_empty());
    assert_eq!(l0.fixed.len(), 1);
    assert_eq!(l0.fixed[0].as_, FixedAs::T);
    assert_eq!(l0.fixed[0].name, "old::hook(int)");
    assert_eq!(counter_value(&s0, "verify.ownership.made"), Some(0));
    assert_eq!(counter_value(&s0, "verify.ownership.fixed"), Some(1));
    assert_eq!(counter_value(&s0, "verify.ownership.lists"), Some(1));
    assert_eq!(counter_value(&s0, "verify.ownership.bytes"), Some(*len0 as u64));
    assert_eq!(counter_value(&s0, "verify.ownership.clipped"), Some(0));

    // Check u1's section 35, blob and counters, and verify T join key matches u0's fixed key.
    let lists1 = read_lists(&tree.store, &s1);
    assert_eq!(lists1.len(), 1);
    let (_, l1, len1) = &lists1[0];
    assert_eq!(l1.file, bytes(&tree.subject.join("u1.cpp")));
    assert!(l1.through.is_empty());
    assert!(l1.fixed.is_empty());
    assert_eq!(l1.made.len(), 1);
    assert_eq!(l1.made[0].rule, 0);
    assert_eq!(l1.made[0].key, l0.fixed[0].key, "T join key matches across stored blobs");
    assert!(l1.made[0].post.is_some());
    assert_eq!(counter_value(&s1, "verify.ownership.made"), Some(1));
    assert_eq!(counter_value(&s1, "verify.ownership.fixed"), Some(0));
    assert_eq!(counter_value(&s1, "verify.ownership.lists"), Some(1));
    assert_eq!(counter_value(&s1, "verify.ownership.bytes"), Some(*len1 as u64));
    assert_eq!(counter_value(&s1, "verify.ownership.clipped"), Some(0));

    // S9: own/own.h entered through dep/ro_inc.h records `through`.
    let includer_tree = Tree::new(
        "wp150-s9",
        &[
            ("dep/ro_inc.h", "#include \"../own/own.h\"\n"),
            ("own/own.h", "namespace old { int g(int); }\n"),
            ("u0.cpp", "#include \"dep/ro_inc.h\"\nint r = old::g(1);\n"),
        ],
        &[
            ("own/own.h", "namespace fresh { int g(int); }\n"),
            ("u0.cpp", "#include \"dep/ro_inc.h\"\nint r = fresh::g(1);\n"),
        ],
    );
    let includer_decl = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(includer_tree.files(RO)));
    let includer_params = includer_tree.params(includer_decl);
    let includer_obs = includer_tree.observer_of("u0.cpp", &[]);
    includer_tree.map(&includer_obs);
    let includer_shard = includer_tree.verify_with(&includer_obs, &includer_params);
    let includer_lists = read_lists(&includer_tree.store, &includer_shard);
    assert_eq!(includer_lists.len(), 1);
    assert_eq!(includer_lists[0].1.file, bytes(&includer_tree.subject.join("own/own.h")));
    assert_eq!(includer_lists[0].1.through, bytes(&includer_tree.subject.join("dep/ro_inc.h")));
    assert_eq!(includer_lists[0].1.fixed.len(), 1);
    assert_eq!(includer_lists[0].1.fixed[0].as_, FixedAs::M);

    // Observer with 0 entries under rules (S19 internal linkage): section 35
    // is present and empty `[]`, counters are all 0.
    let internal_tree = Tree::new(
        "wp150-s19",
        &[("u.cpp", "namespace old { static int helper() { return 0; } }\n")],
        &[("u.cpp", "namespace fresh { static int helper() { return 0; } }\n")],
    );
    let internal_decl = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(internal_tree.files(RO)));
    let internal_params = internal_tree.params(internal_decl);
    let internal_obs = internal_tree.observer_of("u.cpp", &[]);
    internal_tree.map(&internal_obs);
    let internal_shard = internal_tree.verify_with(&internal_obs, &internal_params);
    assert_eq!(internal_shard.ownership, Some(vec![]));
    for name in [
        "verify.ownership.made",
        "verify.ownership.fixed",
        "verify.ownership.lists",
        "verify.ownership.bytes",
        "verify.ownership.clipped",
        "verify.ownership.unkeyable",
    ] {
        assert_eq!(counter_value(&internal_shard, name), Some(0), "{name}");
    }

    // Empty rules: no section 35, no verify.ownership.* counters.
    let empty_tree = Tree::new("wp150-empty", &[("a.cpp", "int x = 1;\n")], &[]);
    let empty_params = empty_tree.params(Declared::none());
    let empty_u = empty_tree.observer_of("a.cpp", &[]);
    empty_tree.map(&empty_u);
    let empty_shard = empty_tree.verify_with(&empty_u, &empty_params);
    assert_eq!(empty_shard.ownership, None);
    assert!(!empty_shard.counters.iter().any(|c| c.name.starts_with("verify.ownership.")));
}

#[test]
fn wp150_stage2_worker_remembers_published_blobs() {
    use slip_cli::verify_job::verify_caching;
    use std::collections::HashSet;

    let tree = Tree::new(
        "wp150-dedup",
        &[
            ("dep/d.h", S1_D),
            ("a.cpp", "#include \"dep/d.h\"\nint a = old::hook(1);\n"),
            ("b.cpp", "#include \"dep/d.h\"\nint b = old::hook(2);\n"),
        ],
        &[],
    );
    let declared = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(RO)));
    let params = tree.params(declared);
    let oa = tree.observer_of("a.cpp", &[]);
    let ob = tree.observer_of("b.cpp", &[]);
    tree.map(&oa);
    tree.map(&ob);

    let mut published = HashSet::new();
    let sa = verify_caching(&tree.store, &tree.job(&oa, Phase::Verify, 1), &params, &mut published)
        .unwrap();
    let ids_a = sa.ownership.as_ref().unwrap();
    assert_eq!(ids_a.len(), 1);
    let blob_id = ids_a[0];
    assert!(published.contains(&blob_id));
    let blob_path = tree.store.blob_path(&blob_id);
    assert!(blob_path.exists());

    // Remove the blob file on disk to prove the second job skips
    // `publish_blob` when `published` already remembers `blob_id`, yet still
    // records the same section 35 and deterministic counters!
    std::fs::remove_file(&blob_path).unwrap();
    let sb = verify_caching(&tree.store, &tree.job(&ob, Phase::Verify, 1), &params, &mut published)
        .unwrap();
    assert_eq!(sb.ownership.as_ref().unwrap(), &[blob_id]);
    assert!(!blob_path.exists(), "worker skipped redundant publish_blob via cache");
    assert_eq!(
        counter_value(&sb, "verify.ownership.bytes"),
        counter_value(&sa, "verify.ownership.bytes"),
        "bytes counter stays deterministic regardless of cache"
    );

    // A fresh worker without the id in its cache republishes the blob.
    let mut fresh = HashSet::new();
    let sb2 =
        verify_caching(&tree.store, &tree.job(&ob, Phase::Verify, 1), &params, &mut fresh).unwrap();
    assert_eq!(sb2.ownership.as_ref().unwrap(), &[blob_id]);
    assert!(blob_path.exists(), "fresh worker publishes the blob");
}

// WP-150 stage 2 fix round 1 (SF1 #9): switching stores in `VerifyTask` clears
// the worker's published-id cache and re-publishes the ownership list blob into
// the second store.
#[test]
fn wp150_stage2_verify_task_store_switch_clears_cache() {
    use slip_cli::worker::VerifyTask;
    use slip_exec::worker::Post;

    let tree = Tree::new("wp150-store-switch", &[("dep/d.h", S1_D), ("u0.cpp", S1_U0)], &[]);
    let store_a = Store::open(&tree.base.join("store-a"), Access::Shared).unwrap();
    let store_b = Store::open(&tree.base.join("store-b"), Access::Shared).unwrap();
    let declared = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(RO)));
    let declared_bytes = declared.to_bytes();
    let declared_id = store_a.publish_declared(&declared_bytes).unwrap();
    assert_eq!(store_b.publish_declared(&declared_bytes).unwrap(), declared_id);

    let obs = tree.observer_of("u0.cpp", &[]);
    let plan = Digest([7; 32]);
    let map_job = Job {
        store: bytes(store_a.root()),
        plan,
        phase: Phase::Map,
        round: 0,
        observer: obs.clone(),
        transform: None,
        post: None,
        files: None,
        base_image: None,
    };
    let map_shard = MapTask::new().run(&map_job).unwrap();
    let map_bytes = map_shard.to_bytes();
    store_a.publish_shard(&plan, Phase::Map, 0, &obs.id, &map_bytes).unwrap();
    store_b.publish_shard(&plan, Phase::Map, 0, &obs.id, &map_bytes).unwrap();

    let post = Post { pre: 0, declared: declared_id, image: tree.image().to_post() };
    let job_a = Job {
        store: bytes(store_a.root()),
        plan,
        phase: Phase::Verify,
        round: 1,
        observer: obs.clone(),
        transform: None,
        post: Some(post.clone()),
        files: None,
        base_image: None,
    };
    let job_b = Job { store: bytes(store_b.root()), ..job_a.clone() };

    let mut task = VerifyTask::new(64, 16);
    let sa = task.run(&job_a).unwrap();
    let ids_a = sa.ownership.as_ref().expect("section 35 in store A");
    assert_eq!(ids_a.len(), 1);
    let blob_id = ids_a[0];
    assert!(store_a.blob_path(&blob_id).exists(), "blob published to store A");
    assert!(!store_b.blob_path(&blob_id).exists(), "store B has no blob yet");

    // Same VerifyTask instance switches to store B: cache must clear so blob is
    // published into store B as well.
    let sb = task.run(&job_b).unwrap();
    assert_eq!(sb.ownership.as_ref().unwrap(), &[blob_id]);
    assert!(
        store_b.blob_path(&blob_id).exists(),
        "store switch must clear published cache and publish blob into store B"
    );
    assert!(store_b.read_blob(&blob_id).unwrap().is_some());
}

/// WP-180 fix round 3 (review C, cross-translation-unit form of WA-C1):
/// the owned header `own/user_types.h` (guard `Y_H`) is owned in `u0`
/// (no dependency) and read-only-skipped in `u1`, where read-only
/// `dep/dep.h` includes it under a condition on the owned guard, either
/// directly (`#ifndef Y_H`, the external guard of rule (2)) or laundered
/// through a read-only macro it defines under `#ifdef Y_H`
/// (`DEP_SKIP_Y`, influenced: `spec/verify.md` §2.1 rule (2)). Both
/// observer orders: the run is never `Verified`.
fn wp180_fr3_cross(
    observers: &'static [(&'static str, &'static [&'static str])],
    ext: bool,
) -> Shape<'static> {
    let pre_types =
        "#ifndef Y_H\n#define Y_H\nnamespace old { struct UserData { int v; }; }\n#endif\n";
    let post_types =
        "#ifndef Y_H\n#define Y_H\nnamespace fresh { struct UserData { int v; }; }\n#endif\n";
    let dep: &'static str = if ext {
        "#ifndef Y_H\n#include \"../own/user_types.h\"\n#endif\nnamespace old { void consume(int); }\n"
    } else {
        "#ifdef Y_H\n#define DEP_SKIP_Y 1\n#endif\n#ifndef DEP_SKIP_Y\n#include \"../own/user_types.h\"\n#endif\nnamespace old { void consume(int); }\n"
    };
    let pre: &'static [(&str, &str)] = Box::leak(Box::new([
        ("own/user_types.h", pre_types),
        ("dep/dep.h", dep),
        ("u0.cpp", "#include \"own/user_types.h\"\nint user0(old::UserData* p) { return p->v; }\n"),
        (
            "u1.cpp",
            "#include \"own/user_types.h\"\n#include \"dep/dep.h\"\nint user1(old::UserData* p) { return p->v; }\n",
        ),
    ]));
    let post: &'static [(&str, &str)] = Box::leak(Box::new([
        ("own/user_types.h", post_types),
        (
            "u0.cpp",
            "#include \"own/user_types.h\"\nint user0(fresh::UserData* p) { return p->v; }\n",
        ),
        (
            "u1.cpp",
            "#include \"own/user_types.h\"\n#include \"dep/dep.h\"\nint user1(fresh::UserData* p) { return p->v; }\n",
        ),
    ]));
    Shape {
        name: if ext { "fr3_ext" } else { "fr3_launder" },
        pre,
        post,
        declared: None,
        readonly: RO,
        observers,
    }
}

#[test]
fn wp180_fr3_cross_tu_external_guard_and_launder() {
    for (n, obs) in [("u0u1", U0_U1), ("u1u0", U1_U0)] {
        for ext in [true, false] {
            let r = run(wp180_fr3_cross(obs, ext));
            assert_eq!(r.verdict, RunVerdict::NotVerified, "{n} ext={ext}\n{}", r.summary);
        }
    }
}

// WP-180 fix round 3, the deferral of the skipped-group causes
// (`spec/digest.md` §3.4; the coordinator's variant (c)): two translation
// units share read-only `dep/dep.h`, whose `#ifndef DEP_SKIP_Y` is
// skipped by a macro derived from the owned `Y_H`. u1 declares `old`
// (the rule matches a key of it) and is refused; u2 defines `Y_H` itself
// and declares nothing a rule matches, so it is the walk under no rule
// and verified, its dropped cause in section 44 (fix round 4, MF-D1: the
// run is not verified by it as well). The fold does not launder u1's
// refusal, in either order.
fn wp180_fr3_shared_header(
    observers: &'static [(&'static str, &'static [&'static str])],
) -> Shape<'static> {
    let dep = "#ifdef Y_H\n#define DEP_SKIP_Y 1\n#endif\n#ifndef DEP_SKIP_Y\n#include \"../own/user_types.h\"\nnamespace depns { int off(); }\n#endif\nnamespace depns { void consume(int); }\n";
    let u2 = "#define Y_H 1\n#include \"dep/dep.h\"\nint user2() { return 2; }\n";
    let pre: &'static [(&str, &str)] = Box::leak(Box::new([
        (
            "own/user_types.h",
            "#ifndef Y_H\n#define Y_H\nnamespace old { struct UserData { int v; }; }\n#endif\n",
        ),
        ("dep/dep.h", dep),
        (
            "u1.cpp",
            "#include \"own/user_types.h\"\n#include \"dep/dep.h\"\nint user1(old::UserData* p) { return p->v; }\n",
        ),
        ("u2.cpp", u2),
    ]));
    let post: &'static [(&str, &str)] = Box::leak(Box::new([
        (
            "own/user_types.h",
            "#ifndef Y_H\n#define Y_H\nnamespace fresh { struct UserData { int v; }; }\n#endif\n",
        ),
        (
            "u1.cpp",
            "#include \"own/user_types.h\"\n#include \"dep/dep.h\"\nint user1(fresh::UserData* p) { return p->v; }\n",
        ),
        ("u2.cpp", u2),
    ]));
    Shape { name: "fr3_shared", pre, post, declared: None, readonly: RO, observers }
}

const U1_U2: &[(&str, &[&str])] = &[("u1.cpp", &[]), ("u2.cpp", &[])];
const U2_U1: &[(&str, &[&str])] = &[("u2.cpp", &[]), ("u1.cpp", &[])];

#[test]
fn wp180_fr3_shared_header_refuses_only_the_matching_tu() {
    let u1 = "u1.cpp: Mismatch [Indeterminate <order>] use 0 via 1 direct 0 kept_via 0\n";
    let u2 = "u2.cpp: Verified [pending unsupported ownership/skipped-group-reads-owned-macro \
              dep/dep.h:4:1]\n";
    let run = "run: NotVerified stale 0 unused 0\n";
    pin(wp180_fr3_shared_header(U1_U2), &format!("{u1}{u2}{run}"));
    pin(wp180_fr3_shared_header(U2_U1), &format!("{u2}{u1}{run}"));
}

// ---------------------------------------------------------------------------
// WP-180 fix round 4, MF-D1 (review D's WA-D1): the deferral of the
// skipped-group causes (`spec/digest.md` §3.4) drops them in a translation
// unit none of whose keys a rule matches; the skipped group can hide the
// only part of the unit a rule could match. Read-only `dep/dep.h` skips its
// `#include` of the owned `own/user_types.h` because of the owned feature
// macro `DEP_NO_Y`; the dependency's own build includes it and bakes in
// `old::UserData`, which u0 moves. u2 is the only observer that includes
// `dep.h`, and has no key a rule matches: its digests stay the empty table's,
// and section 44 carries the dropped cause, so the run is not verified, in
// either order, with the opener in the report.

/// x1 (`consume` outside the group), x1c (`consume(old::UserData*)` inside
/// it) and x1b (u2 also declares an `old` entity: a rule matches, and its
/// `<order>` is indeterminate as before).
fn wp180_fr4_witness(
    name: &'static str,
    dep: &'static str,
    u2: &'static str,
    observers: &'static [(&'static str, &'static [&'static str])],
) -> Shape<'static> {
    let pre_types =
        "#ifndef Y_H\n#define Y_H\nnamespace old { struct UserData { int v; }; }\n#endif\n";
    let post_types =
        "#ifndef Y_H\n#define Y_H\nnamespace fresh { struct UserData { int v; }; }\n#endif\n";
    let u0 = "#include \"own/user_types.h\"\nint user0(old::UserData* p) { return p->v; }\n";
    let u0_post = "#include \"own/user_types.h\"\nint user0(fresh::UserData* p) { return p->v; }\n";
    let pre: &'static [(&str, &str)] = Box::leak(Box::new([
        ("own/user_types.h", pre_types),
        ("dep/dep.h", dep),
        ("u0.cpp", u0),
        ("u2.cpp", u2),
    ]));
    let post: &'static [(&str, &str)] = Box::leak(Box::new([
        ("own/user_types.h", post_types),
        ("u0.cpp", u0_post),
        ("u2.cpp", u2),
    ]));
    Shape { name, pre, post, declared: None, readonly: RO, observers }
}

const U0_U2: &[(&str, &[&str])] = &[("u0.cpp", &[]), ("u2.cpp", &[])];
const U2_U0: &[(&str, &[&str])] = &[("u2.cpp", &[]), ("u0.cpp", &[])];

const X1_DEP: &str = "#ifndef DEP_NO_Y\n#include \"../own/user_types.h\"\n#endif\n\
                      namespace depns { void consume(int); }\n";
const X1C_DEP: &str = "#ifndef DEP_NO_Y\n#include \"../own/user_types.h\"\n\
                       namespace depns { void consume(old::UserData*); }\n#endif\n\
                       namespace depns { void other(int); }\n";
const X1_U2: &str = "#define DEP_NO_Y 1\n#include \"dep/dep.h\"\nint user2() { return 2; }\n";
const X1C_U2: &str =
    "#define DEP_NO_Y 1\n#include \"dep/dep.h\"\nint user2() { depns::other(1); return 2; }\n";
const PENDING: &str = "unsupported ownership/skipped-group-reads-owned-macro";

/// The run of `shape`, which must be not verified with exactly the pending
/// observers `mains`, each located at `at`, in the summary, the text and
/// the JSON of the report.
fn wp180_fr4_pending(shape: Shape<'_>, want: &str, mains: &[&str], at: &str) {
    let ran = run(shape);
    assert_eq!(ran.summary, want, "\n{}", ran.summary);
    assert_eq!(ran.verdict, RunVerdict::NotVerified, "\n{}", ran.summary);
    let lines: Vec<&str> =
        ran.text.lines().filter(|l| l.starts_with("ownership pending ")).collect();
    assert_eq!(lines.len(), mains.len(), "{}", ran.text);
    for (l, m) in lines.iter().zip(mains) {
        assert!(l.contains(PENDING) && l.contains(at) && l.contains(m), "{l}");
    }
    let pending = ran.json.get("agreement").and_then(|a| a.get("ownership_pending"));
    let Some(Value::Array(entries)) = pending else {
        panic!("no agreement.ownership_pending in the report: {:?}", ran.json)
    };
    assert_eq!(entries.len(), mains.len());
}

#[test]
fn wp180_fr4_x1_only_witness_matches_nothing() {
    let u0 = "u0.cpp: Verified use 0 via 1 direct 0 kept_via 0\n";
    let u2 = format!("u2.cpp: Verified [pending {PENDING} dep/dep.h:1:1]\n");
    let run = "run: NotVerified stale 0 unused 0\n";
    let shape = |o| wp180_fr4_witness("fr4_x1", X1_DEP, X1_U2, o);
    wp180_fr4_pending(shape(U0_U2), &format!("{u0}{u2}{run}"), &["u2.cpp"], "dep/dep.h:1:1");
    wp180_fr4_pending(shape(U2_U0), &format!("{u2}{u0}{run}"), &["u2.cpp"], "dep/dep.h:1:1");
}

#[test]
fn wp180_fr4_x1c_dependency_signature_in_the_skipped_group() {
    let u0 = "u0.cpp: Verified use 0 via 1 direct 0 kept_via 0\n";
    let u2 = format!("u2.cpp: Verified [pending {PENDING} dep/dep.h:1:1]\n");
    let run = "run: NotVerified stale 0 unused 0\n";
    let shape = |o| wp180_fr4_witness("fr4_x1c", X1C_DEP, X1C_U2, o);
    wp180_fr4_pending(shape(U0_U2), &format!("{u0}{u2}{run}"), &["u2.cpp"], "dep/dep.h:1:1");
    wp180_fr4_pending(shape(U2_U0), &format!("{u2}{u0}{run}"), &["u2.cpp"], "dep/dep.h:1:1");
}

#[test]
fn wp180_fr4_x1b_left_behind_entity_is_stale() {
    // u2 also declares `old::user2` and the post-image leaves it there:
    // not verified by the stale pair (§9.2) as at fix round 3, and now by
    // u2's dropped cause too (the inverse table applied to the post-image
    // matches no key of u2: `old::user2` is a key a rule produces).
    let u2b = "#define DEP_NO_Y 1\n#include \"dep/dep.h\"\nnamespace old { int user2(); }\n";
    let u0 = "u0.cpp: Verified use 0 via 1 direct 0 kept_via 0\n";
    let u2 = format!(
        "u2.cpp: Verified [pending {PENDING} dep/dep.h:1:1] use 0 via 0 direct 1 kept_via 0\n"
    );
    let run = "run: NotVerified stale 1 unused 0\n";
    let shape = |o| wp180_fr4_witness("fr4_x1b", X1_DEP, u2b, o);
    wp180_fr4_pending(shape(U0_U2), &format!("{u0}{u2}{run}"), &["u2.cpp"], "dep/dep.h:1:1");
    wp180_fr4_pending(shape(U2_U0), &format!("{u2}{u0}{run}"), &["u2.cpp"], "dep/dep.h:1:1");
}

// ---------------------------------------------------------------------------
// WP-290 (`spec/verify.md` §9.3): the fr4 witnesses as twins. Whether
// section 44 bars the run is the declaration's: under a namespace rule (the
// tests above, and beside a rename rule below) it is the run reason
// `ownership_pending` and the run is not verified, as before; under rename
// rules only it is the limit `open_configuration`, the run is verified, and
// the report names the opener and the observer.

const FR4_PRE_TYPES: &str =
    "#ifndef Y_H\n#define Y_H\nnamespace old { struct UserData { int v; }; }\n#endif\n";
const FR4_POST_TYPES: &str =
    "#ifndef Y_H\n#define Y_H\nnamespace fresh { struct UserData { int v; }; }\n#endif\n";
const WP290_RENAMED_TYPES: &str =
    "#ifndef Y_H\n#define Y_H\nnamespace old { struct Data { int v; }; }\n#endif\n";

/// fr4's witness `wp180_fr4_witness(name, dep, u2, observers)` under the
/// rename rule `relocate old::UserData => old :: Data` (kind class) only:
/// `own/user_types.h` and u0 renamed in the post tree, u2 and the
/// read-only `dep/dep.h` as in fr4.
fn wp290_rename_only(
    name: &'static str,
    dep: &'static str,
    u2: &'static str,
    observers: &'static [(&'static str, &'static [&'static str])],
) -> Shape<'static> {
    let u0_post = "#include \"own/user_types.h\"\nint user0(old::Data* p) { return p->v; }\n";
    let post: &'static [(&str, &str)] = Box::leak(Box::new([
        ("own/user_types.h", WP290_RENAMED_TYPES),
        ("u0.cpp", u0_post),
        ("u2.cpp", u2),
    ]));
    let text = "relocate old::UserData => old :: Data\n";
    Shape {
        post,
        declared: Some(declared_text(text, FR4_PRE_TYPES, WP290_RENAMED_TYPES)),
        ..wp180_fr4_witness(name, dep, u2, observers)
    }
}

/// fr4's namespace rule `relocate old => :: fresh` beside the rename rule
/// `relocate other::f(int) => other :: g` (on an entity no observer reads).
fn wp290_namespace_beside_rename() -> Declared {
    let pre = format!("{FR4_PRE_TYPES}namespace other {{ void f(int); }}\n");
    let post = format!("{FR4_POST_TYPES}namespace other {{ void g(int); }}\n");
    let d = declared_text(
        "relocate old => :: fresh\nrelocate other::f(int) => other :: g\n",
        &pre,
        &post,
    );
    let kinds: Vec<KeyKind> = d.rules().rules().iter().map(|r| r.kind).collect();
    assert!(kinds.contains(&KeyKind::Namespace) && kinds.len() == 2, "{kinds:?}");
    d
}

/// The run of `shape` under rename rules only: verified, no `ownership
/// pending` line or JSON member, and one `limit open_configuration` line
/// per observer of `mains` (plan order), naming the opener `at`, the
/// observer's main file and the cause `cause`; the JSON `limits` the same.
fn wp290_open_configuration(shape: Shape<'_>, want: &str, mains: &[&str], at: &str, cause: &str) {
    let ran = run(shape);
    assert_eq!(ran.summary, want, "\n{}", ran.summary);
    assert_eq!(ran.verdict, RunVerdict::Verified, "\n{}", ran.summary);
    assert!(!ran.text.contains("ownership pending"), "{}", ran.text);
    let lines: Vec<&str> =
        ran.text.lines().filter(|l| l.starts_with("limit open_configuration at ")).collect();
    assert_eq!(lines.len(), mains.len(), "{}", ran.text);
    for (l, m) in lines.iter().zip(mains) {
        assert!(l.contains(cause) && l.contains(at) && l.contains(m), "{l}");
    }
    assert!(ran.json.get("agreement").and_then(|a| a.get("ownership_pending")).is_none());
    let Some(Value::Array(limits)) = ran.json.get("limits") else {
        panic!("no limits in the report: {:?}", ran.json)
    };
    assert_eq!(limits.len(), mains.len());
    for (l, m) in limits.iter().zip(mains) {
        assert_eq!(l.get("limit").and_then(Value::as_str), Some("open_configuration"));
        let causes = l.get("causes").and_then(Value::as_array).unwrap();
        assert_eq!(causes.iter().filter_map(Value::as_str).collect::<Vec<_>>(), [cause]);
        let main = l.get("main").and_then(Value::as_str).unwrap();
        assert!(main.ends_with(m), "{main}");
        let file = l.get("file").and_then(Value::as_str).unwrap();
        let (path, line_col) = at.split_once(':').unwrap();
        assert!(file.ends_with(path), "{file}");
        let got = format!(
            "{}:{}",
            l.get("line").and_then(Value::as_u64).unwrap(),
            l.get("column").and_then(Value::as_u64).unwrap()
        );
        assert_eq!(got, line_col);
    }
}

#[test]
fn wp290_fr4_x1_rename_rule_only_is_a_limit() {
    let u0 = "u0.cpp: Verified use 0 via 1 direct 0 kept_via 0\n";
    let u2 = format!("u2.cpp: Verified [pending {PENDING} dep/dep.h:1:1]\n");
    let run = "run: Verified stale 0 unused 0\n";
    let shape = |o| wp290_rename_only("wp290_x1", X1_DEP, X1_U2, o);
    let at = "dep/dep.h:1:1";
    wp290_open_configuration(shape(U0_U2), &format!("{u0}{u2}{run}"), &["u2.cpp"], at, PENDING);
    wp290_open_configuration(shape(U2_U0), &format!("{u2}{u0}{run}"), &["u2.cpp"], at, PENDING);
}

#[test]
fn wp290_fr4_x1c_rename_rule_only_is_a_limit() {
    let u0 = "u0.cpp: Verified use 0 via 1 direct 0 kept_via 0\n";
    let u2 = format!("u2.cpp: Verified [pending {PENDING} dep/dep.h:1:1]\n");
    let run = "run: Verified stale 0 unused 0\n";
    let shape = |o| wp290_rename_only("wp290_x1c", X1C_DEP, X1C_U2, o);
    let at = "dep/dep.h:1:1";
    wp290_open_configuration(shape(U0_U2), &format!("{u0}{u2}{run}"), &["u2.cpp"], at, PENDING);
    wp290_open_configuration(shape(U2_U0), &format!("{u2}{u0}{run}"), &["u2.cpp"], at, PENDING);
}

/// The namespace rule beside a rename rule still bars the run: section 44
/// is the reason `ownership_pending`, with today's lines and no limit.
#[test]
fn wp290_fr4_namespace_rule_beside_a_rename_rule_still_blocks() {
    for (name, dep, u2) in [("wp290_ns_x1", X1_DEP, X1_U2), ("wp290_ns_x1c", X1C_DEP, X1C_U2)] {
        for observers in [U0_U2, U2_U0] {
            let shape = Shape {
                declared: Some(wp290_namespace_beside_rename()),
                ..wp180_fr4_witness(name, dep, u2, observers)
            };
            let ran = run(shape);
            assert_eq!(ran.verdict, RunVerdict::NotVerified, "{name}:\n{}", ran.summary);
            let line = format!("u2.cpp: Verified [pending {PENDING} dep/dep.h:1:1]");
            assert!(ran.summary.lines().any(|l| l == line), "{name}:\n{}", ran.summary);
            let pending: Vec<&str> =
                ran.text.lines().filter(|l| l.starts_with("ownership pending ")).collect();
            assert_eq!(pending.len(), 1, "{}", ran.text);
            assert!(!ran.text.contains("limit open_configuration"), "{}", ran.text);
            assert!(ran.json.get("limits").is_none());
            assert!(ran.json.get("agreement").and_then(|a| a.get("ownership_pending")).is_some());
        }
    }
}

/// A variant of x1 (fix round 4's required variants, `docs/wp/WP-180.md`):
/// read-only files `ro`, owned files `owned` (besides `own/user_types.h`
/// and u0, as in x1), each unchanged by the transform, and the observers
/// `observers` with their flags, run in the order given and reversed.
struct Fr4Variant {
    name: &'static str,
    ro: &'static [(&'static str, &'static str)],
    owned: &'static [(&'static str, &'static str)],
    observers: &'static [(&'static str, &'static [&'static str])],
}

impl Fr4Variant {
    fn shape(&self, reversed: bool) -> Shape<'static> {
        let pre_types =
            "#ifndef Y_H\n#define Y_H\nnamespace old { struct UserData { int v; }; }\n#endif\n";
        let post_types =
            "#ifndef Y_H\n#define Y_H\nnamespace fresh { struct UserData { int v; }; }\n#endif\n";
        let u0 = "#include \"own/user_types.h\"\nint user0(old::UserData* p) { return p->v; }\n";
        let u0_post =
            "#include \"own/user_types.h\"\nint user0(fresh::UserData* p) { return p->v; }\n";
        let mut pre = vec![("own/user_types.h", pre_types), ("u0.cpp", u0)];
        pre.extend_from_slice(self.ro);
        pre.extend_from_slice(self.owned);
        let mut post = vec![("own/user_types.h", post_types), ("u0.cpp", u0_post)];
        post.extend_from_slice(self.owned);
        let mut observers = self.observers.to_vec();
        if reversed {
            observers.reverse();
        }
        Shape {
            name: self.name,
            pre: Box::leak(pre.into_boxed_slice()),
            post: Box::leak(post.into_boxed_slice()),
            declared: None,
            readonly: RO,
            observers: Box::leak(observers.into_boxed_slice()),
        }
    }

    /// Both orders: the run is not verified, and each of `lines` is an
    /// observer's summary line, whatever the order.
    fn check(&self, lines: &[&str], pending: usize, at: &str) {
        for reversed in [false, true] {
            let ran = run(self.shape(reversed));
            assert_eq!(ran.verdict, RunVerdict::NotVerified, "{}:\n{}", self.name, ran.summary);
            for l in lines {
                assert!(
                    ran.summary.lines().any(|s| s == *l),
                    "{}: no line {l:?} in\n{}",
                    self.name,
                    ran.summary
                );
            }
            let text: Vec<&str> =
                ran.text.lines().filter(|l| l.starts_with("ownership pending ")).collect();
            assert_eq!(text.len(), pending, "{}:\n{}", self.name, ran.text);
            assert!(text.iter().all(|l| l.contains(PENDING) && l.contains(at)), "{text:?}");
        }
    }
}

const FR4_U0: &str = "u0.cpp: Verified use 0 via 1 direct 0 kept_via 0";

fn fr4_pending_line(main: &str, at: &str) -> String {
    format!("{main}: Verified [pending {PENDING} {at}]")
}

/// The skip by `#ifdef`, `#if defined`, `#if MACRO != 1` and
/// `__has_include` with the owned macro, for x1 (`consume` outside the
/// group) and x1c (inside it).
#[test]
fn wp180_fr4_variants_of_the_condition() {
    const U2: &[(&str, &str)] = &[("u2.cpp", X1C_U2)];
    const OBS: &[(&str, &[&str])] = &[("u0.cpp", &[]), ("u2.cpp", &[])];
    let x1 = "namespace depns { void consume(int); }\n";
    let x1c = "namespace depns { void consume(old::UserData*); }\n";
    let tail = "namespace depns { void other(int); }\n";
    let conditions = [
        ("ifdef", "#ifdef DEP_NO_Y\n#else\n"),
        ("if_defined", "#if !defined(DEP_NO_Y)\n"),
        ("if_eq", "#if DEP_NO_Y != 1\n"),
        ("has_include", "#if __has_include(\"../own/user_types.h\") && !defined(DEP_NO_Y)\n"),
    ];
    for (cond, open) in conditions {
        for (shape, inside, after) in [("x1", "", x1), ("x1c", x1c, "")] {
            let dep =
                format!("{open}#include \"../own/user_types.h\"\n{inside}#endif\n{after}{tail}");
            let ro: &'static [(&str, &str)] =
                Box::leak(Box::new([("dep/dep.h", &*Box::leak(dep.into_boxed_str()))]));
            let name: &'static str = Box::leak(format!("fr4_{shape}_{cond}").into_boxed_str());
            // `#ifdef .. #else`: the group skipped is the `#else` one, and
            // its opener is the `#else`, on line 2.
            let at = if cond == "ifdef" { "dep/dep.h:2:1" } else { "dep/dep.h:1:1" };
            let v = Fr4Variant { name, ro, owned: U2, observers: OBS };
            v.check(&[FR4_U0, &fr4_pending_line("u2.cpp", at)], 1, at);
        }
    }
}

/// The witness matches a key elsewhere (it includes the owned header
/// after `dep.h`): the cause is applied and the answer is the same, not
/// verified, with no pending entry.
#[test]
fn wp180_fr4_variant_witness_matches_elsewhere() {
    let u2 = "#define DEP_NO_Y 1\n#include \"dep/dep.h\"\n#include \"own/user_types.h\"\n\
              int user2(fresh::UserData* p) { return p->v; }\n";
    let u2_pre = "#define DEP_NO_Y 1\n#include \"dep/dep.h\"\n#include \"own/user_types.h\"\n\
                  int user2(old::UserData* p) { return p->v; }\n";
    for reversed in [false, true] {
        let mut shape = wp180_fr4_witness("fr4_elsewhere", X1_DEP, u2_pre, U0_U2);
        let mut post = shape.post.to_vec();
        for e in &mut post {
            if e.0 == "u2.cpp" {
                e.1 = u2;
            }
        }
        shape.post = Box::leak(post.into_boxed_slice());
        if reversed {
            shape.observers = U2_U0;
        }
        let ran = run(shape);
        assert_eq!(ran.verdict, RunVerdict::NotVerified, "\n{}", ran.summary);
        assert!(
            ran.summary.contains("u2.cpp: Mismatch [Indeterminate <order>]"),
            "\n{}",
            ran.summary
        );
        assert!(!ran.summary.contains("[pending"), "\n{}", ran.summary);
        assert!(ran.json.get("agreement").and_then(|a| a.get("ownership_pending")).is_none());
    }
}

/// Two witnesses, each matching nothing: two entries.
#[test]
fn wp180_fr4_variant_two_witnesses() {
    const RO_FILES: &[(&str, &str)] = &[("dep/dep.h", X1_DEP)];
    const OWNED: &[(&str, &str)] = &[("u2.cpp", X1_U2), ("u3.cpp", X1_U2)];
    const OBS: &[(&str, &[&str])] = &[("u2.cpp", &[]), ("u0.cpp", &[]), ("u3.cpp", &[])];
    let at = "dep/dep.h:1:1";
    let v = Fr4Variant { name: "fr4_two", ro: RO_FILES, owned: OWNED, observers: OBS };
    v.check(&[FR4_U0, &fr4_pending_line("u2.cpp", at), &fr4_pending_line("u3.cpp", at)], 2, at);
}

/// A chain of two read-only headers: u2 includes `dep/outer.h`, which
/// includes `dep/dep.h`, whose group is skipped.
#[test]
fn wp180_fr4_variant_read_only_chain() {
    const RO_FILES: &[(&str, &str)] = &[
        ("dep/outer.h", "#include \"dep.h\"\nnamespace depns { int outer(); }\n"),
        ("dep/dep.h", X1C_DEP),
    ];
    const OWNED: &[(&str, &str)] = &[(
        "u2.cpp",
        "#define DEP_NO_Y 1\n#include \"dep/outer.h\"\nint user2() { depns::other(1); return 2; }\n",
    )];
    let at = "dep/dep.h:1:1";
    let v = Fr4Variant { name: "fr4_chain", ro: RO_FILES, owned: OWNED, observers: U0_U2 };
    v.check(&[FR4_U0, &fr4_pending_line("u2.cpp", at)], 1, at);
}

/// The macro from the command line (named limit (iii)), and the owned
/// macro from an owned header (from the main file: x1 itself).
#[test]
fn wp180_fr4_variant_where_the_macro_is_defined() {
    const RO_FILES: &[(&str, &str)] = &[("dep/dep.h", X1C_DEP)];
    const BARE: &[(&str, &str)] =
        &[("u2.cpp", "#include \"dep/dep.h\"\nint user2() { depns::other(1); return 2; }\n")];
    const D: &[(&str, &[&str])] = &[("u0.cpp", &[]), ("u2.cpp", &["-DDEP_NO_Y=1"])];
    const HDR: &[(&str, &str)] = &[
        ("own/cfg.h", "#define DEP_NO_Y 1\n"),
        (
            "u2.cpp",
            "#include \"own/cfg.h\"\n#include \"dep/dep.h\"\nint user2() { depns::other(1); return 2; }\n",
        ),
    ];
    let at = "dep/dep.h:1:1";
    let v = Fr4Variant { name: "fr4_cmdline", ro: RO_FILES, owned: BARE, observers: D };
    // `-D` is not an owned definition: named limit (iii) of §2.1
    // (`wp180_fr3_command_line_macros_are_a_named_limit`), not this class.
    // Since WP-216 (D2) it is indeterminate: the pending cause
    // `kiln/skipped-include-rows` makes the run not verified, and counter
    // `verify.ownership.cmdline_skipped_groups` + per-site note are emitted.
    for reversed in [false, true] {
        let ran = run(v.shape(reversed));
        assert_eq!(ran.verdict, RunVerdict::NotVerified, "\n{}", ran.summary);
        assert!(ran.summary.lines().any(|l| l == LIMIT_III_U2), "\n{}", ran.summary);
        assert!(
            ran.text.contains("note: verify.ownership.cmdline_skipped_groups 1 across 1 site(s)"),
            "{}",
            ran.text
        );
        assert!(
            ran.text.contains("note: cmdline skipped group at ")
                && ran.text.contains("dep/dep.h:1:1 (DEP_NO_Y) in 1 observer(s)"),
            "{}",
            ran.text
        );
        let cs = ran
            .json
            .get("agreement")
            .and_then(|a| a.get("cmdline_skipped"))
            .expect("agreement.cmdline_skipped");
        assert_eq!(cs.get("groups").and_then(Value::as_u64), Some(1));
        assert_eq!(cs.get("sites").and_then(Value::as_u64), Some(1));
        assert_eq!(
            ran.json
                .get("ownership")
                .and_then(|o| o.get("counters"))
                .and_then(|c| c.get("verify.ownership.cmdline_skipped_groups"))
                .and_then(Value::as_u64),
            Some(1)
        );
    }
    let v = Fr4Variant { name: "fr4_ownhdr", ro: RO_FILES, owned: HDR, observers: U0_U2 };
    v.check(&[FR4_U0, &fr4_pending_line("u2.cpp", at)], 1, at);
}

/// The empty table (no files, `spec/verify.md` §2.3): no walk counts, no
/// section 44, no section 47, and the identity run verified as before.
#[test]
fn wp180_fr4_variant_empty_table() {
    let pre: &'static [(&str, &str)] = &[
        ("own/user_types.h", "namespace old { struct UserData { int v; }; }\n"),
        ("dep/dep.h", X1C_DEP),
        ("u2.cpp", X1C_U2),
    ];
    let shape = Shape {
        name: "fr4_empty",
        pre,
        post: pre,
        declared: Some(Declared::new(vec![], vec![], vec![], vec![]).unwrap()),
        readonly: RO,
        observers: &[("u2.cpp", &[])],
    };
    let ran = run(shape);
    assert_eq!(ran.summary, "u2.cpp: Verified\nrun: Verified stale 0 unused 0\n");
    assert!(!ran.text.contains("ownership pending"), "{}", ran.text);
    assert!(!ran.text.contains("cmdline"), "{}", ran.text);
}

/// WP-180 re-check e SF-E1: an observer whose pre-image map shard is missing
/// (verdict `Unverifiable`, "pre-image: no map shard") STILL carries section 44
/// (`ownership_pending`) on its post shard, and folding it into `Report`
/// reports the `ownership pending` line and makes the run `NotVerified`
/// (never merely `Incomplete`). Kills mutant `M5_only_det`.
#[test]
fn wp180_sf_e1_unverifiable_witness_still_carries_section_44() {
    let shape = wp180_fr4_witness("sf_e1_unv", X1C_DEP, X1C_U2, U0_U2);
    let tree = Tree::new(shape.name, shape.pre, shape.post);
    let declared = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![]).unwrap();
    let files = Some(tree.files(shape.readonly));
    let declared = declared.with_files(files);
    let params = tree.params(declared.clone());
    let o0 = tree.observer_of("u0.cpp", &[]);
    let o2 = tree.observer_of("u2.cpp", &[]);
    // u0 is mapped and verified; u2 has NO map shard -> Unverifiable.
    let m0 = tree.map(&o0);
    let v0 = tree.verify_with(&o0, &params);
    let v2 = tree.verify_with(&o2, &params);
    assert_eq!(
        v2.verdict.as_ref().map(|x| x.kind),
        Some(slip_model::verdict::VerdictKind::Unverifiable)
    );
    let pending = v2.ownership_pending.as_ref().expect("unverifiable shard still carries s44");
    assert!(pending.causes.iter().any(|c| c.contains(PENDING)), "{pending:?}");

    let header = Header {
        plan: Digest([7; 32]),
        round: 1,
        declared: content_id(&declared.to_bytes()).unwrap(),
        rules: declared.rules_id(),
        image: vec![(bytes(&tree.subject), bytes(&tree.post))],
        limit: 64,
        locate: 64,
        plan_observers: 2,
        run: Vec::new(),
    };
    let mut report = Report::new(header, &declared);
    let mut folder = OwnershipFolder::new(&tree.store);
    let m0_id = content_id(&m0.to_bytes()).unwrap();
    folder
        .add_observer(
            &mut report,
            0,
            &o0.id,
            &o0.main.path,
            Some(&v0),
            Some(MapShard::Read { status: m0.outcome.status, id: m0_id }),
        )
        .unwrap();
    folder.add_observer(&mut report, 1, &o2.id, &o2.main.path, Some(&v2), None).unwrap();
    let _ = folder.finish(&mut report, 64, &|_| Vec::new()).unwrap();
    assert_eq!(report.verdict(), RunVerdict::NotVerified);
    let text = report.to_text();
    assert!(
        text.contains("ownership pending")
            && text.contains(PENDING)
            && text.contains("dep/dep.h:1:1"),
        "{text}"
    );
    let pending_json = report
        .to_json()
        .get("agreement")
        .and_then(|a| a.get("ownership_pending"))
        .and_then(Value::as_array)
        .expect("agreement.ownership_pending")
        .len();
    assert_eq!(pending_json, 1);
}

/// WP-180 re-check e SF-E2: the other dropped cause,
/// `ownership/skipped-group-in-tainted-file`, is carried in section 44 when no
/// rule matches a key of `u2` (tainted owned `own/x.h` included first, then
/// skipped via read-only `dep/dep.h`). Kills mutant `M5_tainted_only`.
#[test]
fn wp180_sf_e2_tainted_skipped_group_dropped_and_carried() {
    const X: &str = "#pragma once\n#if DEP_WANTS_Y\n#include \"user_types.h\"\n\
                     namespace depns { void consume(old::UserData*); }\n#endif\n\
                     namespace cfgns { int z(); }\n";
    const DEP: &str =
        "#define DEP_WANTS_Y 1\n#include \"../own/x.h\"\nnamespace depns { void other(int); }\n";
    const U2: &str = "#include \"own/x.h\"\n#include \"dep/dep.h\"\nint user2() { depns::other(1); return 2; }\n";
    const TAINTED: &str = "unsupported ownership/skipped-group-in-tainted-file";

    for obs in [U0_U2, U2_U0] {
        let mut shape = wp180_fr4_witness("sf_e2_taint2", DEP, U2, obs);
        let mut pre = shape.pre.to_vec();
        pre.push(("own/x.h", X));
        shape.pre = Box::leak(pre.into_boxed_slice());
        let mut post = shape.post.to_vec();
        post.push(("own/x.h", X));
        shape.post = Box::leak(post.into_boxed_slice());
        let ran = run(shape);
        assert_eq!(ran.verdict, RunVerdict::NotVerified, "\n{}", ran.summary);
        assert!(
            ran.summary.contains(&format!("u2.cpp: Verified [pending {TAINTED} own/x.h:2:1]")),
            "\n{}",
            ran.summary
        );
        assert!(
            ran.text.contains("ownership pending")
                && ran.text.contains(TAINTED)
                && ran.text.contains("own/x.h:2:1"),
            "{}",
            ran.text
        );
        let pending = ran
            .json
            .get("agreement")
            .and_then(|a| a.get("ownership_pending"))
            .and_then(Value::as_array)
            .expect("agreement.ownership_pending");
        assert_eq!(pending.len(), 1);
    }
}

/// u2's summary line when limit (iii) makes it indeterminate (WP-216, D2).
const LIMIT_III_U2: &str =
    "u2.cpp: Verified [pending unsupported kiln/skipped-include-rows dep/dep.h:1:1]";

/// WP-180 limit (iii) option (c), indeterminate since WP-216 (D2):
/// `x1c_D` (`-DDEP_NO_Y=1`, `-DDEP_NO_Y`,
/// `-UDEP_WANT_Y`, `-DDEP_WANT_Y=1 -UDEP_WANT_Y`, both orders), `-include`
/// owned control (refused), mixed `-D` + owned `#define` (refused AND counted),
/// multi-TU aggregation & order-independence, and absence when no cmdline
/// read-only skipped group occurs.
#[allow(
    clippy::too_many_lines,
    reason = "multi-case x1c_D, -U, -include, mixed, multi-TU, and clean control"
)]
#[test]
fn wp180_limit_iii_x1c_d_counts_and_notes_without_refusal() {
    const BARE: &str = "#include \"dep/dep.h\"\nint user2() { depns::other(1); return 2; }\n";
    const DEP_IFDEF: &str = "#ifdef DEP_WANT_Y\n#include \"../own/user_types.h\"\n\
                             namespace depns { void consume(old::UserData*); }\n#endif\n\
                             namespace depns { void other(int); }\n";

    // 1. x1c_D with `-DDEP_NO_Y=1`, `-DDEP_NO_Y`, `-DDEP_WANT_Y=1 -UDEP_WANT_Y`
    // (both orders): pending `kiln/skipped-include-rows` (not verified, WP-216)
    // + counter 1 + note. Plain `-UDEP_WANT_Y` (never defined, N-F1 / f11)
    // produces 0 groups and no section 47 (case 7).
    for (tag, dep, flags, macro_name) in [
        ("D_eq1", X1C_DEP, &["-DDEP_NO_Y=1"][..], "DEP_NO_Y"),
        ("D_empty", X1C_DEP, &["-DDEP_NO_Y"][..], "DEP_NO_Y"),
        ("D_then_U", DEP_IFDEF, &["-DDEP_WANT_Y=1", "-UDEP_WANT_Y"][..], "DEP_WANT_Y"),
    ] {
        for rev in [false, true] {
            let obs: Vec<(&str, &[&str])> = if rev {
                vec![("u2.cpp", flags), ("u0.cpp", &[])]
            } else {
                vec![("u0.cpp", &[]), ("u2.cpp", flags)]
            };
            let shape = wp180_fr4_witness("iii_x1c", dep, BARE, Box::leak(obs.into_boxed_slice()));
            let ran = run(shape);
            assert_eq!(ran.verdict, RunVerdict::NotVerified, "{tag} rev={rev}:\n{}", ran.summary);
            assert!(
                ran.summary.lines().any(|l| l == LIMIT_III_U2),
                "{tag} rev={rev}:\n{}",
                ran.summary
            );
            assert!(
                ran.text
                    .contains("note: verify.ownership.cmdline_skipped_groups 1 across 1 site(s)"),
                "{tag} rev={rev}:\n{}",
                ran.text
            );
            assert!(
                ran.text.contains(&format!("dep/dep.h:1:1 ({macro_name}) in 1 observer(s)")),
                "{tag} rev={rev}:\n{}",
                ran.text
            );
            assert_eq!(
                ran.json
                    .get("ownership")
                    .and_then(|o| o.get("counters"))
                    .and_then(|c| c.get("verify.ownership.cmdline_skipped_groups"))
                    .and_then(Value::as_u64),
                Some(1),
                "{tag} rev={rev}"
            );
        }
    }

    // 2. Verify shard carries exact counter `verify.ownership.cmdline_skipped_groups = 1`
    // and section 47, while clean u0 shard carries NEITHER!
    let shape = wp180_fr4_witness(
        "iii_shard",
        X1C_DEP,
        BARE,
        &[("u0.cpp", &[]), ("u2.cpp", &["-DDEP_NO_Y=1"])],
    );
    let tree = Tree::new(shape.name, shape.pre, shape.post);
    let declared = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(shape.readonly)));
    let params = tree.params(declared);
    let o0 = tree.observer_of("u0.cpp", &[]);
    let o2 = tree.observer_of("u2.cpp", &["-DDEP_NO_Y=1"]);
    let _ = tree.map(&o0);
    let _ = tree.map(&o2);
    let v0 = tree.verify_with(&o0, &params);
    let v2 = tree.verify_with(&o2, &params);
    assert!(
        v0.counters.iter().all(|c| c.name != "verify.ownership.cmdline_skipped_groups"),
        "u0 must not emit cmdline counter: {:?}",
        v0.counters
    );
    assert!(v0.cmdline_skipped.is_none());
    assert_eq!(
        v2.counters
            .iter()
            .find(|c| c.name == "verify.ownership.cmdline_skipped_groups")
            .map(|c| c.value),
        Some(1)
    );
    let s47 = v2.cmdline_skipped.as_ref().expect("u2 section 47");
    assert_eq!(s47.len(), 1);
    assert_eq!((s47[0].line, s47[0].column, s47[0].count), (1, 1, 1));
    assert_eq!(s47[0].macros, vec!["DEP_NO_Y"]);

    // 3. `-include own/cfg.h` (forced include of an owned header): REFUSED (section 44), NOT cmdline!
    let mut shape_inc = wp180_fr4_witness(
        "iii_inc_own",
        X1C_DEP,
        BARE,
        &[("u0.cpp", &[]), ("u2.cpp", &["-include", "own/cfg.h"])],
    );
    let mut pre = shape_inc.pre.to_vec();
    pre.push(("own/cfg.h", "#define DEP_NO_Y 1\n"));
    shape_inc.pre = Box::leak(pre.into_boxed_slice());
    let mut post = shape_inc.post.to_vec();
    post.push(("own/cfg.h", "#define DEP_NO_Y 1\n"));
    shape_inc.post = Box::leak(post.into_boxed_slice());
    let ran_inc = run(shape_inc);
    assert_eq!(ran_inc.verdict, RunVerdict::NotVerified);
    assert!(!ran_inc.text.contains("cmdline"), "{}", ran_inc.text);

    // 4. Mixed: u2 uses `-DDEP_NO_Y=1` (counted+noted), u3 uses `#define DEP_NO_Y 1` (refused).
    let mut shape_mix = wp180_fr4_witness(
        "iii_mixed",
        X1C_DEP,
        BARE,
        &[("u0.cpp", &[]), ("u2.cpp", &["-DDEP_NO_Y=1"]), ("u3.cpp", &[])],
    );
    let mut pre = shape_mix.pre.to_vec();
    pre.push(("u3.cpp", X1C_U2));
    shape_mix.pre = Box::leak(pre.into_boxed_slice());
    let mut post = shape_mix.post.to_vec();
    post.push(("u3.cpp", X1C_U2));
    shape_mix.post = Box::leak(post.into_boxed_slice());
    let ran_mix = run(shape_mix);
    assert_eq!(ran_mix.verdict, RunVerdict::NotVerified);
    assert!(ran_mix.text.contains("ownership pending"), "{}", ran_mix.text);
    assert!(
        ran_mix.text.contains("note: verify.ownership.cmdline_skipped_groups 1 across 1 site(s)"),
        "{}",
        ran_mix.text
    );

    // 5. Multi-TU (u2 and u3 both use `-DDEP_NO_Y=1`): summed groups == 2, 1 site, 2 observers,
    // `first` = least plan position (u2.cpp when [u0, u2, u3], u3.cpp when [u3, u2, u0]).
    let mut shape_multi = wp180_fr4_witness(
        "iii_multi",
        X1C_DEP,
        BARE,
        &[("u0.cpp", &[]), ("u2.cpp", &["-DDEP_NO_Y=1"]), ("u3.cpp", &["-DDEP_NO_Y=1"])],
    );
    let mut pre = shape_multi.pre.to_vec();
    pre.push(("u3.cpp", BARE));
    shape_multi.pre = Box::leak(pre.into_boxed_slice());
    let mut post = shape_multi.post.to_vec();
    post.push(("u3.cpp", BARE));
    shape_multi.post = Box::leak(post.into_boxed_slice());
    let ran_multi = run(shape_multi);
    assert_eq!(ran_multi.verdict, RunVerdict::NotVerified);
    assert!(
        ran_multi.text.contains("note: verify.ownership.cmdline_skipped_groups 2 across 1 site(s)"),
        "{}",
        ran_multi.text
    );
    assert!(
        ran_multi.text.contains("dep/dep.h:1:1 (DEP_NO_Y) in 2 observer(s)")
            && ran_multi.text.contains("u2.cpp)"),
        "{}",
        ran_multi.text
    );
    assert_eq!(
        ran_multi
            .json
            .get("ownership")
            .and_then(|o| o.get("counters"))
            .and_then(|c| c.get("verify.ownership.cmdline_skipped_groups"))
            .and_then(Value::as_u64),
        Some(2)
    );

    // 6. Clean control (no cmdline read-only skipped groups): counter & notes completely absent!
    let clean_dep = "namespace depns { void other(int); }\n";
    let shape_clean =
        wp180_fr4_witness("iii_clean", clean_dep, BARE, &[("u0.cpp", &[]), ("u2.cpp", &[])]);
    let ran_clean = run(shape_clean);
    assert_eq!(ran_clean.verdict, RunVerdict::Verified);
    assert!(!ran_clean.text.contains("cmdline"), "{}", ran_clean.text);
    assert!(ran_clean.json.get("agreement").and_then(|a| a.get("cmdline_skipped")).is_none());
    assert!(
        ran_clean
            .json
            .get("ownership")
            .and_then(|o| o.get("counters"))
            .and_then(|c| c.get("verify.ownership.cmdline_skipped_groups"))
            .is_none()
    );

    // 7. Plain `-UDEP_WANT_Y` (never defined, N-F1 / f11): Verified, 0 groups, no section 47.
    let shape_plain_u = wp180_fr4_witness(
        "iii_plain_u",
        DEP_IFDEF,
        BARE,
        &[("u0.cpp", &[]), ("u2.cpp", &["-UDEP_WANT_Y"])],
    );
    let ran_plain_u = run(shape_plain_u);
    assert_eq!(ran_plain_u.verdict, RunVerdict::Verified);
    assert!(!ran_plain_u.text.contains("cmdline"), "{}", ran_plain_u.text);
    assert!(ran_plain_u.json.get("agreement").and_then(|a| a.get("cmdline_skipped")).is_none());
}

/// WP-180 limit (iii) follow-up end-to-end observer tests:
/// - `f01` and `f01b` (SF-F1 derived macros): 2 groups across 2 sites
///   (`dep/cfg.h` and `dep/dep.h`), naming `DEP_FAST`; `NotVerified`, because
///   `dep/dep.h`'s derived group holds a skipped inclusion (WP-216 D2,
///   since WP-216 round 4 merged this test).
/// - `f13` (SF-F3, kills `F-M1`): `NotVerified`, `cmdline_skipped` absent.
/// - `F-M6` (SF-F4): unguarded RO header included twice in one shard with
///   `#undef`/`#define` between -> shard counter 2, `groups == 2`, `sites == 1`,
///   `listed[0].groups == 2`, `listed[0].observers == 1`; `NotVerified`, its
///   group holds a skipped inclusion (WP-216 D2).
#[allow(clippy::too_many_lines, reason = "end-to-end observer checks for f01, f01b, f13, F-M6")]
#[test]
fn wp180_limit_iii_fu_f01_f01b_f13_and_fm6_end_to_end() {
    const BARE: &str = "#include \"dep/dep.h\"\nint user2() { depns::other(1); return 2; }\n";
    const DEP_USE_F: &str = "#include \"cfg.h\"\n#if USE_F\n#include \"../own/user_types.h\"\n\
                             namespace depns { void consume(old::UserData*); }\n#endif\n\
                             namespace depns { void other(int); }\n";

    // 1. f01 & f01b end-to-end.
    for (tag, cfg, cfg_line) in [
        (
            "f01",
            "#ifdef DEP_FAST\n#define USE_F 0\n#endif\n#ifndef USE_F\n#define USE_F 1\n#endif\n",
            4u64,
        ),
        ("f01b", "#ifdef DEP_FAST\n#define USE_F 0\n#else\n#define USE_F 1\n#endif\n", 3u64),
    ] {
        let mut shape = wp180_fr4_witness(
            tag,
            DEP_USE_F,
            BARE,
            &[("u0.cpp", &[]), ("u2.cpp", &["-DDEP_FAST"])],
        );
        let mut pre = shape.pre.to_vec();
        let mut post = shape.post.to_vec();
        pre.push(("dep/cfg.h", cfg));
        post.push(("dep/cfg.h", cfg));
        shape.pre = Box::leak(pre.into_boxed_slice());
        shape.post = Box::leak(post.into_boxed_slice());
        let ran = run(shape);
        assert_eq!(ran.verdict, RunVerdict::NotVerified, "{tag}:\n{}", ran.summary);
        assert!(
            ran.summary.lines().any(|l| l
                == "u2.cpp: Verified [pending unsupported kiln/skipped-include-rows dep/dep.h:2:1]"),
            "{tag}:\n{}",
            ran.summary
        );
        assert!(
            ran.text.contains("note: verify.ownership.cmdline_skipped_groups 2 across 2 site(s)"),
            "{tag}:\n{}",
            ran.text
        );
        assert!(
            ran.text.contains("note: cmdline skipped by macro: DEP_FAST=2\n"),
            "{tag}:\n{}",
            ran.text
        );
        assert!(
            ran.text.contains(&format!("dep/cfg.h:{cfg_line}:1 (DEP_FAST)"))
                && ran.text.contains("dep/dep.h:2:1 (DEP_FAST)"),
            "{tag}:\n{}",
            ran.text
        );
        let cs = ran
            .json
            .get("agreement")
            .and_then(|a| a.get("cmdline_skipped"))
            .expect("agreement.cmdline_skipped");
        assert_eq!(cs.get("groups").and_then(Value::as_u64), Some(2), "{tag}");
        assert_eq!(cs.get("sites").and_then(Value::as_u64), Some(2), "{tag}");
        let by_macro = cs.get("by_macro").and_then(Value::as_array).expect("by_macro");
        assert_eq!(by_macro.len(), 1, "{tag}");
        assert_eq!(by_macro[0].get("macro").and_then(Value::as_str), Some("DEP_FAST"), "{tag}");
        assert_eq!(by_macro[0].get("groups").and_then(Value::as_u64), Some(2), "{tag}");
    }

    // 2. f13 end-to-end (SF-F3, kills F-M1): refused by rule (2) through the walk route,
    //    `NotVerified` with section 44, zero cmdline_skipped groups.
    let f13_dep = "#if defined(A) || !defined(X)\n#include \"../own/user_types.h\"\n\
                   namespace depns { void consume(old::UserData*); }\n#endif\n\
                   namespace depns { void other(int); }\n";
    let f13_u2 = "#include \"dep/pre.h\"\n#undef A\n#include \"dep/dep.h\"\n\
                  int user2() { depns::other(1); return 2; }\n";
    let mut shape_f13 =
        wp180_fr4_witness("fu_f13", f13_dep, f13_u2, &[("u0.cpp", &[]), ("u2.cpp", &["-DX"])]);
    let mut pre = shape_f13.pre.to_vec();
    let mut post = shape_f13.post.to_vec();
    pre.push(("dep/pre.h", "#define A 1\n"));
    post.push(("dep/pre.h", "#define A 1\n"));
    shape_f13.pre = Box::leak(pre.into_boxed_slice());
    shape_f13.post = Box::leak(post.into_boxed_slice());
    let ran_f13 = run(shape_f13);
    assert_eq!(ran_f13.verdict, RunVerdict::NotVerified, "f13:\n{}", ran_f13.summary);
    assert!(ran_f13.summary.contains("[pending"), "f13:\n{}", ran_f13.summary);
    assert!(
        ran_f13.json.get("agreement").and_then(|a| a.get("cmdline_skipped")).is_none(),
        "f13 must not record cmdline_skipped: {}",
        ran_f13.text
    );

    // 3. F-M6 end-to-end (SF-F4): unguarded RO header included twice in ONE observer
    //    with `#undef`/`#define` between -> shard counter == 2, `groups == 2`, `sites == 1`,
    //    `listed[0].groups == 2`, `listed[0].observers == 1`.
    let twice_h = "#ifndef DEP_NO_Y\n#include \"../own/user_types.h\"\n\
                   namespace depns { void consume(old::UserData*); }\n#endif\n";
    let twice_u2 = "#define XTAG 1\n#include \"dep/dep.h\"\n\
                    #undef XTAG\n#define XTAG 2\n#include \"dep/dep.h\"\n\
                    int user2() { return XTAG; }\n";
    let shape_twice = wp180_fr4_witness(
        "fu_fm6",
        twice_h,
        twice_u2,
        &[("u0.cpp", &[]), ("u2.cpp", &["-DDEP_NO_Y=1"])],
    );
    let tree = Tree::new(shape_twice.name, shape_twice.pre, shape_twice.post);
    let declared = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(shape_twice.readonly)));
    let params = tree.params(declared);
    let o2 = tree.observer_of("u2.cpp", &["-DDEP_NO_Y=1"]);
    let _ = tree.map(&o2);
    let v2 = tree.verify_with(&o2, &params);
    assert_eq!(
        v2.counters
            .iter()
            .find(|c| c.name == "verify.ownership.cmdline_skipped_groups")
            .map(|c| c.value),
        Some(2),
        "F-M6: shard counter must sum count (2), not site count (1): {:?}",
        v2.counters
    );
    let s47 = v2.cmdline_skipped.as_ref().expect("u2 section 47");
    assert_eq!(s47.len(), 1);
    assert_eq!((s47[0].line, s47[0].column, s47[0].count), (1, 1, 2));

    let ran_twice = run(shape_twice);
    assert_eq!(ran_twice.verdict, RunVerdict::NotVerified, "F-M6:\n{}", ran_twice.summary);
    assert!(ran_twice.summary.lines().any(|l| l == LIMIT_III_U2), "F-M6:\n{}", ran_twice.summary);
    assert!(
        ran_twice.text.contains("note: verify.ownership.cmdline_skipped_groups 2 across 1 site(s)"),
        "F-M6:\n{}",
        ran_twice.text
    );
    let cs = ran_twice
        .json
        .get("agreement")
        .and_then(|a| a.get("cmdline_skipped"))
        .expect("agreement.cmdline_skipped");
    assert_eq!(cs.get("groups").and_then(Value::as_u64), Some(2));
    assert_eq!(cs.get("sites").and_then(Value::as_u64), Some(1));
    let listed = cs.get("listed").and_then(Value::as_array).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].get("groups").and_then(Value::as_u64), Some(2));
    assert_eq!(listed[0].get("observers").and_then(Value::as_u64), Some(1));
}

/// WP-247 fix round 1 (review 247 finding 1; `spec/verify.md` §2.1 (iii),
/// §7.2): a once skip of a read-only file that a command-line `-D`
/// decided (`o.h`'s `#pragma once` under `#if defined(CMD_ONCE)`, `dep.h`
/// includes `o.h` twice, `u2.cpp` built `-DCMD_ONCE`; clang 19: one entry
/// here, two there) is counted in
/// `verify.ownership.cmdline_once_guard_skips` from Kiln's inclusion-row
/// provenance, noted in the text report, and is NOT a section 44 cause:
/// the run is verified in either order. Without the flag nothing is
/// counted. Mutant `IgnoreCmdlineProv` fails it.
#[test]
fn wp247_r1_cmdline_once_skip_counted_not_pending() {
    const O: &str =
        "#if defined(CMD_ONCE)\n#pragma once\n#endif\nnamespace depns { void other(int); }\n";
    const DEP: &str = "#include \"o.h\"\n#include \"o.h\"\n";
    const U2: &str = "#include \"dep/dep.h\"\nint user2() { depns::other(1); return 2; }\n";
    const COUNTER: &str = "verify.ownership.cmdline_once_guard_skips";
    const FLAG: &[(&str, &[&str])] = &[("u0.cpp", &[]), ("u2.cpp", &["-DCMD_ONCE"])];
    const FLAG_REV: &[(&str, &[&str])] = &[("u2.cpp", &["-DCMD_ONCE"]), ("u0.cpp", &[])];
    let counter = |ran: &Ran| {
        ran.json
            .get("ownership")
            .and_then(|o| o.get("counters"))
            .and_then(|c| c.get(COUNTER))
            .and_then(Value::as_u64)
    };
    let shape = |obs: &'static [(&'static str, &'static [&'static str])]| {
        let base = wp180_fr4_witness("wp247_r1_cmdline_once", DEP, U2, obs);
        let mut pre = base.pre.to_vec();
        pre.push(("dep/o.h", O));
        Shape { pre: Box::leak(pre.into_boxed_slice()), ..base }
    };
    for obs in [FLAG, FLAG_REV] {
        let ran = run(shape(obs));
        assert_eq!(ran.verdict, RunVerdict::Verified, "\n{}", ran.summary);
        assert!(ran.json.get("agreement").and_then(|a| a.get("ownership_pending")).is_none());
        assert_eq!(counter(&ran), Some(1), "{:?}", ran.json);
        assert!(
            ran.text.lines().any(|l| l.starts_with(&format!("note: {COUNTER} 1 (guard or once "))),
            "{}",
            ran.text
        );
    }
    let ran = run(shape(U0_U2));
    assert_eq!(ran.verdict, RunVerdict::Verified, "\n{}", ran.summary);
    assert_eq!(counter(&ran), None, "{:?}", ran.json);
    assert!(!ran.text.contains(COUNTER), "{}", ran.text);
}

/// WP-216 round 4 (operator option B; ledger row 86; `spec/verify.md`
/// §2.1 (iii)): a read-only group skipped by a compiler predefine alone
/// (`__cplusplus < 201103L`) that holds an `#include` of owned code is
/// counted in `verify.ownership.predefine_skipped_includes`, a lower bound
/// until Kiln WP-3865, and is NOT a section 44 cause: the run is verified
/// in either order with no `agreement.ownership_pending`. The control
/// (the same group also reading a command-line `-D`) stays pending
/// `kiln/skipped-include-rows` and carries no predefine counter.
#[test]
fn wp216_r4_predefine_skipped_include_counted_not_pending() {
    const BARE: &str = "#include \"dep/dep.h\"\nint user2() { depns::other(1); return 2; }\n";
    const PREDEF_DEP: &str = "#if __cplusplus < 201103L\n#include \"../own/user_types.h\"\n\
                              namespace depns { void consume(old::UserData*); }\n#endif\n\
                              namespace depns { void other(int); }\n";
    const MIXED_DEP: &str = "#if __cplusplus < 201103L || !defined(DEP_NEW)\n\
                             #include \"../own/user_types.h\"\n\
                             namespace depns { void consume(old::UserData*); }\n#endif\n\
                             namespace depns { void other(int); }\n";
    const COUNTER: &str = "verify.ownership.predefine_skipped_includes";
    let counter = |ran: &Ran| {
        ran.json
            .get("ownership")
            .and_then(|o| o.get("counters"))
            .and_then(|c| c.get(COUNTER))
            .and_then(Value::as_u64)
    };
    let pending =
        |ran: &Ran| ran.json.get("agreement").and_then(|a| a.get("ownership_pending")).is_some();
    for obs in [U0_U2, U2_U0] {
        let ran = run(wp180_fr4_witness("wp216_r4_predef", PREDEF_DEP, BARE, obs));
        assert_eq!(ran.verdict, RunVerdict::Verified, "\n{}", ran.summary);
        assert!(!ran.summary.contains("[pending"), "\n{}", ran.summary);
        assert!(!pending(&ran), "{:?}", ran.json);
        assert_eq!(counter(&ran), Some(1), "{:?}", ran.json);
        assert!(
            ran.text.lines().any(|l| l.starts_with(&format!("note: {COUNTER} 1 (predefine "))),
            "{}",
            ran.text
        );
        assert!(!ran.text.contains("cmdline_skipped_groups"), "{}", ran.text);
    }
    for rev in [false, true] {
        let flags: &'static [&'static str] = &["-DDEP_NEW"];
        let obs: Vec<(&str, &[&str])> = if rev {
            vec![("u2.cpp", flags), ("u0.cpp", &[])]
        } else {
            vec![("u0.cpp", &[]), ("u2.cpp", flags)]
        };
        let shape = wp180_fr4_witness(
            "wp216_r4_predef_d",
            MIXED_DEP,
            BARE,
            Box::leak(obs.into_boxed_slice()),
        );
        let ran = run(shape);
        assert_eq!(ran.verdict, RunVerdict::NotVerified, "rev={rev}:\n{}", ran.summary);
        assert!(ran.summary.lines().any(|l| l == LIMIT_III_U2), "rev={rev}:\n{}", ran.summary);
        assert!(pending(&ran), "rev={rev}: {:?}", ran.json);
        assert_eq!(counter(&ran), None, "rev={rev}: {:?}", ran.json);
        assert!(!ran.text.contains(COUNTER), "rev={rev}: {}", ran.text);
    }
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

/// WP-290 (`spec/verify.md` §9.3): the case the limit knowingly no longer
/// stops. Read-only `dep/dep.h` calls owned `owned::f` in a group under
/// `#ifdef DEP_WITH_OUR_API`, which the dependency's own build enters;
/// renaming `owned::f` breaks that build, and no observer parses the group.
/// u2 includes `dep.h` and matches no rule key. Where u2's command line
/// decides the group (`-D` then `-U` of the macro: `kiln/skipped-include-rows`)
/// the walk holds a cause: under the rename rule the run is verified and the
/// report names the opener `dep/dep.h:1:1` (the limit `open_configuration`),
/// and under a namespace rule the same shape still bars the run.
///
/// The plain arm (no configuration input reads the macro: none defines,
/// undefines or ends it) is the limit of §2.1 (iii), not this package's
/// limit, and the arm pins its silence: no section 44, no limit line and
/// no bar under either rule, as before WP-290. Kiln records the plain
/// group as it records the command-line one (the skipped conditional,
/// with its skipped inclusion, unresolved in verify); the walk holds a
/// cause only for a condition that read a command-line `-D`/`-U`
/// (`kiln/skipped-include-rows`), so the plain group gets none. When the
/// walk holds a cause for every such group, the plain arm under the rename
/// rule prints one `limit open_configuration at .../dep/dep.h:1:1` line,
/// and this arm changes with it.
#[test]
fn wp290_dep_with_our_api_on_the_command_line_is_a_limit() {
    const API_PRE: &str = "namespace owned { void f(); }\n";
    const API_POST: &str = "namespace owned { void h(); }\n";
    const API_NS: &str = "namespace fresh { void f(); }\n";
    const DEP: &str = "#ifdef DEP_WITH_OUR_API\n#include \"../owned/api.h\"\n\
                       inline void g() { owned::f(); }\n#endif\n\
                       namespace depns { void consume(int); }\n";
    const U2: &str = "#include \"dep/dep.h\"\nint user2() { return 2; }\n";
    const CMDLINE: &[&str] = &["-DDEP_WITH_OUR_API", "-UDEP_WITH_OUR_API"];
    const ROWS: &str = "unsupported kiln/skipped-include-rows";
    let rename = declared_text("relocate owned::f() => owned :: h\n", API_PRE, API_POST);
    let namespace = declared_text("relocate owned => :: fresh\n", API_PRE, API_NS);
    let shape = |name: &'static str, ns: bool, flags: &'static [&'static str]| {
        let (api_post, u1_post) = if ns {
            (API_NS, "#include \"owned/api.h\"\nvoid fresh::f() {}\n")
        } else {
            (API_POST, "#include \"owned/api.h\"\nvoid owned::h() {}\n")
        };
        let pre: &'static [(&str, &str)] = Box::leak(Box::new([
            ("owned/api.h", API_PRE),
            ("dep/dep.h", DEP),
            ("u1.cpp", "#include \"owned/api.h\"\nvoid owned::f() {}\n"),
            ("u2.cpp", U2),
        ]));
        let post: &'static [(&str, &str)] =
            Box::leak(Box::new([("owned/api.h", api_post), ("u1.cpp", u1_post), ("u2.cpp", U2)]));
        let observers: &'static [(&str, &[&str])] =
            Box::leak(Box::new([("u1.cpp", &[][..]), ("u2.cpp", flags)]));
        let declared = Some(if ns { namespace.clone() } else { rename.clone() });
        Shape { name, pre, post, declared, readonly: RO, observers }
    };
    // The command line decides the group: a limit under the rename rule.
    let u1 = "u1.cpp: Verified use 0 via 1 direct 0 kept_via 0\n";
    let u2 = format!("u2.cpp: Verified [pending {ROWS} dep/dep.h:1:1]\n");
    let run_line = "run: Verified stale 0 unused 0\n";
    let want = format!("{u1}{u2}{run_line}");
    let at = "dep/dep.h:1:1";
    wp290_open_configuration(shape("wp290_dep_cmd", false, CMDLINE), &want, &["u2.cpp"], at, ROWS);
    let ran = run(shape("wp290_dep_cmd_text", false, CMDLINE));
    let line = ran.text.lines().find(|l| l.starts_with("limit open_configuration at ")).unwrap();
    assert!(
        line.contains("/dep/dep.h:1:1 in ") && line.contains(&format!("/u2.cpp: {ROWS} (")),
        "{line}"
    );
    // The same shape under a namespace rule: barred, as before WP-290.
    let ran = run(shape("wp290_dep_cmd_ns", true, CMDLINE));
    assert_eq!(ran.verdict, RunVerdict::NotVerified, "\n{}", ran.summary);
    assert!(ran.summary.contains(&format!("u2.cpp: Verified [pending {ROWS} dep/dep.h:1:1]")));
    assert_eq!(ran.text.lines().filter(|l| l.starts_with("ownership pending ")).count(), 1);
    assert!(!ran.text.contains("limit open_configuration"), "{}", ran.text);
    // The plain arm, the limit of §2.1 (iii): no configuration input reads
    // the macro, so no cause, no section 44, no limit, under either rule.
    for ns in [false, true] {
        let ran = run(shape(if ns { "wp290_dep_plain_ns" } else { "wp290_dep_plain" }, ns, &[]));
        assert_eq!(ran.verdict, RunVerdict::Verified, "\n{}", ran.summary);
        assert!(ran.summary.contains("u2.cpp: Verified\n"), "{}", ran.summary);
        assert!(!ran.text.contains("ownership pending"), "{}", ran.text);
        assert!(!ran.text.contains("limit open_configuration"), "{}", ran.text);
    }
}
