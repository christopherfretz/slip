//! Review probes for PR #69 (read_only_cuts), reviewer-only.
#![allow(dead_code, unused_imports)]
#![cfg(target_os = "linux")]

mod common;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command as Process, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use slip_cli::image::{Image, RootMap};
use slip_cli::verify_job::{Params, verify};
use slip_cli::worker::MapTask;
use slip_exec::store::{Access, Object, Store};
use slip_exec::worker::{Job, Task};
use slip_model::declared::Declared;
use slip_model::formats::content_id;
use slip_model::hash::content_digest;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::overlay::{Content, Overlay, OverlayFile};
use slip_model::transform::Ownership;
use slip_model::verdict::VerdictKind;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Shard};
use slip_verify::run::{Header, MapShard, Report, RunVerdict};

static LOCK: Mutex<()> = Mutex::new(());

const PLAN: Digest = Digest([7; 32]);

fn bytes(p: &Path) -> Vec<u8> {
    p.to_str().unwrap().as_bytes().to_vec()
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The trees of one test, removed on drop; the lock is held while it
/// lives.
struct Tree {
    base: PathBuf,
    store: Store,
    _lock: MutexGuard<'static, ()>,
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// How the post-image is given.
enum Form<'a> {
    /// `s -> ps` and `b -> pb`.
    TwoRoots,
    /// `s -> ps` only: `b/` is the same in both images.
    SubjectRoot,
    /// An overlay of these files (relative paths), whose post bytes are
    /// those the test wrote under `ps/`, `pb/` (or, for a file of
    /// another directory, the subject's bytes).
    Overlay(&'a [&'a str]),
    /// The identity: the post-image is the subject as it is on disk (a
    /// test rewrites it in place after the map phase, [`run_with`]).
    Identity,
}

impl Tree {
    /// Each `(rel, text)` of `pre` is written at `rel` (`s/…`, `b/…`,
    /// `d/…`, `opt/…`); one under `s/` or `b/` is also written to its post
    /// tree (`ps/…`, `pb/…`), and then each of `post` (`s/…` or `b/…`, its
    /// post tree's counterpart written). `{base}` in a text is replaced by
    /// the tree's directory.
    fn new(name: &str, pre: &[(&str, &str)], post: &[(&str, &str)]) -> Tree {
        static N: AtomicUsize = AtomicUsize::new(0);
        let lock = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let base = common::work_root().join(format!("wp118-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let base = std::fs::canonicalize(&base).unwrap();
        for d in ["s", "b", "ps", "pb"] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        let t = Tree {
            store: Store::open(&base.join("store"), Access::Shared).unwrap(),
            base,
            _lock: lock,
        };
        let base = t.base.to_str().unwrap().to_owned();
        for (rel, text) in pre {
            let text = text.replace("{base}", &base);
            write(&t.path(rel), &text);
            if let Some(p) = t.post_of(rel) {
                write(&p, &text);
            }
        }
        for (rel, text) in post {
            let text = text.replace("{base}", &base);
            write(&t.post_of(rel).expect("a post file under s/ or b/"), &text);
        }
        t
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.base.join(rel)
    }

    fn b(&self, rel: &str) -> Vec<u8> {
        bytes(&self.path(rel))
    }

    fn post_of(&self, rel: &str) -> Option<PathBuf> {
        if let Some(r) = rel.strip_prefix("s/") {
            Some(self.base.join("ps").join(r))
        } else {
            rel.strip_prefix("b/").map(|r| self.base.join("pb").join(r))
        }
    }

    /// The observer of `main` with `flags` (`{base}` replaced by the
    /// base directory), its command's `directory` being `directory`.
    fn observer(&self, main: &str, flags: &[&str], directory: &str) -> Observer {
        let base = self.base.to_str().unwrap();
        let mut argv: Vec<Vec<u8>> = vec![b"c++".to_vec(), b"-std=c++20".to_vec()];
        argv.extend(flags.iter().map(|f| f.replace("{base}", base).into_bytes()));
        argv.push(self.b(main));
        let command = Command { directory: self.b(directory), argv, env: Vec::new() };
        Observer {
            id: command.observer_id(),
            command,
            language: Language::Cxx,
            main: FileRef { path: self.b(main), size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        }
    }

    fn job(&self, observer: &Observer, phase: Phase, round: u64) -> Job {
        Job {
            store: bytes(self.store.root()),
            plan: PLAN,
            phase,
            round,
            observer: observer.clone(),
            transform: None,
            post: None,
            files: None,
        }
    }

    /// The map shard of `observer`, made by the map task and published.
    fn map(&self, observer: &Observer) {
        let job = self.job(observer, Phase::Map, 0);
        let shard = MapTask::new().run(&job).unwrap();
        assert_eq!(shard.outcome.status, slip_model::Status::Ok, "{:?}", shard.outcome);
        self.store.publish_shard(&PLAN, Phase::Map, 0, &observer.id, &shard.to_bytes()).unwrap();
    }

    fn image(&self, form: &Form<'_>) -> Image {
        let map = |s: &str, p: &str| RootMap { subject: self.b(s), post: self.b(p) };
        match form {
            Form::TwoRoots => Image::new(vec![map("s", "ps"), map("b", "pb")]).unwrap(),
            Form::SubjectRoot => Image::new(vec![map("s", "ps")]).unwrap(),
            Form::Identity => Image::identity(),
            Form::Overlay(files) => {
                let mut entries: Vec<OverlayFile> = files
                    .iter()
                    .map(|rel| {
                        let pre = std::fs::read(self.path(rel)).unwrap();
                        let post = self.post_of(rel).map_or_else(
                            || pre.clone(),
                            |p| std::fs::read(p).unwrap_or_else(|_| pre.clone()),
                        );
                        self.store.publish_blob(&post).unwrap();
                        OverlayFile {
                            path: self.b(rel),
                            pre: content(&pre),
                            post: content(&post),
                            spans: Vec::new(),
                        }
                    })
                    .collect();
                entries.sort_by(|a, b| a.path.cmp(&b.path));
                let overlay =
                    Overlay { edits: Digest([0x0e; 32]), files: entries, spellings: Vec::new() };
                overlay.validate().unwrap();
                let id = self.store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap();
                Image::overlay(id, Arc::new(overlay))
            }
        }
    }

    /// The run's files: `s` owned, and the lists given (relative paths).
    fn files(&self, readonly: &[&str], rebuilt: &[&str]) -> Ownership {
        let list = |l: &[&str]| {
            let mut v: Vec<Vec<u8>> = l.iter().map(|r| self.b(r)).collect();
            v.sort();
            v
        };
        Ownership { owned: vec![self.b("s")], readonly: list(readonly), rebuilt: list(rebuilt) }
    }

    fn params(&self, declared: Declared, form: &Form<'_>) -> Params {
        let declared_id = content_id(&declared.to_bytes()).unwrap();
        Params { pre: 0, declared, declared_id, image: self.image(form), limit: 64, locate: 16 }
    }

    /// The verify task's shard of `observer`, round 1, validated.
    fn verify(&self, observer: &Observer, params: &Params) -> Shard {
        let shard = verify(&self.store, &self.job(observer, Phase::Verify, 1), params).unwrap();
        shard.validate().unwrap();
        shard
    }

    fn stored_map(&self, observer: &Observer) -> MapShard {
        let bytes = self.store.read_shard(&PLAN, Phase::Map, 0, &observer.id).unwrap().unwrap();
        let shard = Shard::from_bytes(&bytes).unwrap();
        MapShard::Read { status: shard.outcome.status, id: content_id(&bytes).unwrap() }
    }
}

fn content(b: &[u8]) -> Content {
    Content { size: b.len() as u64, content: content_digest(b) }
}

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}

/// `relocate old => :: fresh`: the rule `fresh -> old`, kind namespace.
fn old_to_fresh() -> Declared {
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: ident("fresh"),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident("old"),
    };
    Declared::new(vec![rule], vec![], vec![], vec![]).unwrap()
}

/// The declared changes of `slip declare` text `text`, resolved over the
/// records of the one-file snippets `pre` and `post` (every file owned
/// there): for `kept` lines and per-entity rules, whose keys the snippet
/// gives.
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

/// What a run said: per observer its verdict kind and reason, the run's
/// verdict, and the report's text and JSON.
struct Ran {
    kinds: Vec<(VerdictKind, String)>,
    verdict: RunVerdict,
    text: String,
    json: String,
}

/// Maps every observer of `observers` (`(main, flags, directory)`), then
/// verifies each with `declared` (its files set) through `form`, and folds
/// the run's report.
fn run(
    t: &Tree,
    declared: Declared,
    files: Ownership,
    form: &Form<'_>,
    observers: &[(&str, &[&str], &str)],
) -> Ran {
    run_with(t, declared, files, form, observers, |_| {})
}

/// [`run`], with `between` called after the map phase and before the
/// verify phase (a file rewritten in place).
fn run_with(
    t: &Tree,
    declared: Declared,
    files: Ownership,
    form: &Form<'_>,
    observers: &[(&str, &[&str], &str)],
    between: impl Fn(&Tree),
) -> Ran {
    let params = t.params(declared.with_files(Some(files)), form);
    let header = Header {
        plan: PLAN,
        round: 1,
        declared: params.declared_id,
        rules: params.declared.rules_id(),
        image: match form {
            Form::Overlay(_) => Vec::new(),
            _ => params.image.maps().iter().map(|m| (m.subject.clone(), m.post.clone())).collect(),
        },
        limit: params.limit as u64,
        locate: params.locate as u64,
        plan_observers: observers.len() as u64,
        run: b"runs/0001.run".to_vec(),
    };
    let mut report = Report::new(header, &params.declared);
    if let Some((id, o)) = params.image.overlay_of() {
        report.overlay(id, o);
    }
    let mut kinds = Vec::new();
    let os: Vec<Observer> = observers.iter().map(|(m, f, d)| t.observer(m, f, d)).collect();
    for o in &os {
        t.map(o);
    }
    between(t);
    for (i, o) in os.iter().enumerate() {
        let v = t.verify(o, &params);
        let verdict = v.verdict.as_ref().expect("a verdict");
        kinds.push((verdict.kind, verdict.reason.clone()));
        report.add_at(i as u64, &o.id, &o.main.path, Some(&v), Some(t.stored_map(o)));
        report.directory_at(i as u64, &o.command.directory);
    }
    let json = slip_model::json::write_compact(&report.to_json()).unwrap();
    Ran { kinds, verdict: report.verdict(), text: report.to_text(), json }
}

fn lines_with<'a>(text: &'a str, prefix: &str) -> Vec<&'a str> {
    text.lines().filter(|l| l.starts_with(prefix)).collect()
}

const LIBP: &str = "#pragma once\nnamespace old { int f(); }\n";
const LIBQ: &str = "#pragma once\nnamespace fresh { int f(); }\n";
const MAIN_DEP_PRE: &str = "#include \"dep.h\"\nint use() { return old::f(); }\n";
const MAIN_DEP_POST: &str = "#include \"dep.h\"\nint use() { return fresh::f(); }\n";
const OPT: &[&str] = &["-I{base}/s", "-I{base}/opt"];

fn notes(ran: &Ran) -> Vec<String> {
    lines_with(&ran.text, "note: read-only includer").iter().map(|s| (*s).to_owned()).collect()
}

fn cuts_json(json: &str) -> &str {
    let at = json.find("\"read_only_cuts\":").map_or("", |i| &json[i..]);
    at
}

/// Q2: `#include MACRO` from a read-only file names that file, entered lib.h.
#[test]
fn zz_q2_macro_include() {
    let dep = "#define DEP_TARGET \"lib.h\"\n#include DEP_TARGET\n";
    let pre = [("s/lib.h", LIBP), ("s/main.cpp", MAIN_DEP_PRE), ("opt/dep.h", dep)];
    let post = [("s/lib.h", LIBQ), ("s/main.cpp", MAIN_DEP_POST)];
    let t = Tree::new("zz-macro", &pre, &post);
    let ran = run(&t, old_to_fresh(), t.files(&[], &[]), &Form::SubjectRoot, &[("s/main.cpp", OPT, "b")]);
    eprintln!("MACRO {:?}\n{:?}", ran.kinds, notes(&ran));
    let n = notes(&ran);
    assert_eq!(n.len(), 1, "{}", ran.text);
    assert!(n[0].contains(&format!("includer {} ", t.path("opt/dep.h").display())), "{}", n[0]);
    assert!(n[0].contains(&format!("entered: {}", t.path("s/lib.h").display())), "{}", n[0]);
}

/// Q2: `#include_next` from a read-only shim names the shim.
#[test]
fn zz_q2_include_next() {
    let shim = "#include_next <lib.h>\n";
    let main_pre = "#include <lib.h>\nint use() { return old::f(); }\n";
    let main_post = "#include <lib.h>\nint use() { return fresh::f(); }\n";
    let pre = [("s/lib.h", LIBP), ("s/main.cpp", main_pre), ("opt/lib.h", shim)];
    let post = [("s/lib.h", LIBQ), ("s/main.cpp", main_post)];
    let flags: &[&str] = &["-I{base}/opt", "-I{base}/s"];
    let t = Tree::new("zz-next", &pre, &post);
    let ran = run(&t, old_to_fresh(), t.files(&[], &[]), &Form::SubjectRoot, &[("s/main.cpp", flags, "b")]);
    eprintln!("NEXT {:?}\n{:?}", ran.kinds, notes(&ran));
    let n = notes(&ran);
    assert_eq!(n.len(), 1, "{}", ran.text);
    assert!(n[0].contains(&format!("includer {} ", t.path("opt/lib.h").display())), "{}", n[0]);
    assert!(n[0].contains(&format!("entered: {}", t.path("s/lib.h").display())), "{}", n[0]);
}

/// Q2: a chain of two read-only files in different directories. The note
/// names only the nearest; following its advice leaves the run `mismatch`
/// and the next note names the outer file, whose `entered` is now a
/// rebuilt (not owned) file.
#[test]
fn zz_q2_two_read_only_cutters_in_a_chain() {
    let outer = "#include \"inner.h\"\n";
    let inner = "#include \"lib.h\"\n";
    let main_pre = "#include \"outer.h\"\nint use() { return old::f(); }\n";
    let main_post = "#include \"outer.h\"\nint use() { return fresh::f(); }\n";
    let pre = [("s/lib.h", LIBP), ("s/main.cpp", main_pre), ("opt/outer.h", outer), ("opt2/inner.h", inner)];
    let post = [("s/lib.h", LIBQ), ("s/main.cpp", main_post)];
    let flags: &[&str] = &["-I{base}/s", "-I{base}/opt", "-I{base}/opt2"];
    let obs: &[(&str, &[&str], &str)] = &[("s/main.cpp", flags, "b")];
    let t = Tree::new("zz-chain-a", &pre, &post);
    let a = run(&t, old_to_fresh(), t.files(&[], &[]), &Form::SubjectRoot, obs);
    let na = notes(&a);
    eprintln!("CHAIN-A {:?}\n{na:?}", a.kinds);
    let inner_p = t.path("opt2/inner.h").display().to_string();
    let outer_p = t.path("opt/outer.h").display().to_string();
    drop(t);
    let t = Tree::new("zz-chain-b", &pre, &post);
    let b = run(&t, old_to_fresh(), t.files(&[], &["opt2/inner.h"]), &Form::SubjectRoot, obs);
    let nb = notes(&b);
    eprintln!("CHAIN-B {:?}\n{nb:?}", b.kinds);
    let inner_b = t.path("opt2/inner.h").display().to_string();
    let outer_b = t.path("opt/outer.h").display().to_string();
    drop(t);
    let t = Tree::new("zz-chain-c", &pre, &post);
    let c = run(&t, old_to_fresh(), t.files(&[], &["opt/outer.h", "opt2/inner.h"]), &Form::SubjectRoot, obs);
    eprintln!("CHAIN-C {:?}\n{:?}", c.kinds, notes(&c));
    assert_eq!(a.kinds[0].0, VerdictKind::Mismatch);
    assert_eq!(na.len(), 1);
    assert!(na[0].contains(&format!("includer {inner_p} ")) && !na[0].contains(&outer_p), "{}", na[0]);
    assert_eq!(b.kinds[0].0, VerdictKind::Mismatch, "advice followed, still mismatch");
    assert_eq!(nb.len(), 1);
    assert!(nb[0].contains(&format!("includer {outer_b} ")) && nb[0].contains(&format!("entered: {inner_b}")), "{}", nb[0]);
    assert_eq!(c.kinds[0].0, VerdictKind::Verified);
}

/// Q3: command-line `-include` of a read-only file, and of an owned file
/// that reaches a read-only one.
#[test]
fn zz_q3_cmdline_include() {
    let pre_h = "#include \"lib.h\"\n";
    let main_pre = "int use() { return old::f(); }\n";
    let main_post = "int use() { return fresh::f(); }\n";
    let pre = [("s/lib.h", LIBP), ("s/main.cpp", main_pre), ("opt/pre.h", pre_h)];
    let post = [("s/lib.h", LIBQ), ("s/main.cpp", main_post)];
    let flags: &[&str] = &["-I{base}/s", "-include", "{base}/opt/pre.h"];
    let t = Tree::new("zz-cmd-a", &pre, &post);
    let ran = run(&t, old_to_fresh(), t.files(&[], &[]), &Form::SubjectRoot, &[("s/main.cpp", flags, "b")]);
    eprintln!("CMD-A {:?}\n{:?}", ran.kinds, notes(&ran));
    let n = notes(&ran);
    assert_eq!(n.len(), 1, "{}", ran.text);
    assert!(n[0].contains(&format!("includer {} ", t.path("opt/pre.h").display())), "{}", n[0]);
    assert!(n[0].contains(&format!("entered: {}", t.path("s/lib.h").display())), "{}", n[0]);
    drop(t);
    let hook = "#pragma once\n#include \"dep.h\"\n";
    let dep = "#include \"lib.h\"\n";
    let pre = [("s/lib.h", LIBP), ("s/main.cpp", main_pre), ("s/hook.h", hook), ("opt/dep.h", dep)];
    let flags: &[&str] = &["-I{base}/s", "-I{base}/opt", "-include", "{base}/s/hook.h"];
    let t = Tree::new("zz-cmd-b", &pre, &post);
    let ran = run(&t, old_to_fresh(), t.files(&[], &[]), &Form::SubjectRoot, &[("s/main.cpp", flags, "b")]);
    eprintln!("CMD-B {:?}\n{:?}", ran.kinds, notes(&ran));
    let n = notes(&ran);
    assert_eq!(n.len(), 1, "{}", ran.text);
    assert!(n[0].contains(&format!("includer {} ", t.path("opt/dep.h").display())), "{}", n[0]);
    assert!(n[0].contains(&format!("entered: {}", t.path("s/lib.h").display())), "{}", n[0]);
}

/// Q3: include cycle under a read-only file: the boundary is the file the
/// read-only file includes (a.h), for declarations in a.h and in b.h.
#[test]
fn zz_q3_cycle() {
    let a = "#ifndef A_H\n#define A_H\n#include \"b.h\"\nnamespace old { int fa(); }\n#endif\n";
    let b = "#ifndef B_H\n#define B_H\n#include \"a.h\"\nnamespace old { int fb(); }\n#endif\n";
    let aq = "#ifndef A_H\n#define A_H\n#include \"b.h\"\nnamespace fresh { int fa(); }\n#endif\n";
    let bq = "#ifndef B_H\n#define B_H\n#include \"a.h\"\nnamespace fresh { int fb(); }\n#endif\n";
    let dep = "#include \"a.h\"\n";
    let main_pre = "#include \"dep.h\"\nint use() { return old::fa() + old::fb(); }\n";
    let main_post = "#include \"dep.h\"\nint use() { return fresh::fa() + fresh::fb(); }\n";
    let pre = [("s/a.h", a), ("s/b.h", b), ("s/main.cpp", main_pre), ("opt/dep.h", dep)];
    let post = [("s/a.h", aq), ("s/b.h", bq), ("s/main.cpp", main_post)];
    let t = Tree::new("zz-cycle", &pre, &post);
    let ran = run(&t, old_to_fresh(), t.files(&[], &[]), &Form::SubjectRoot, &[("s/main.cpp", OPT, "b")]);
    eprintln!("CYCLE {:?}\n{:?}", ran.kinds, notes(&ran));
    let n = notes(&ran);
    assert_eq!(n.len(), 1, "{}", ran.text);
    // The self-skip of a.h inside b.h (under the read-only chain) seeds a
    // WP-180 taint: both files are reported as tainted by opt/dep.h.
    assert!(n[0].contains(&format!("includer {} ", t.path("opt/dep.h").display())), "{}", n[0]);
    assert!(n[0].contains(&format!("WP-180 tainted: {}, {}", t.path("s/a.h").display(), t.path("s/b.h").display())), "{}", n[0]);
}

/// Q3: `#pragma once` file reached first through a read-only file, then
/// through an owned one (skipped): entered, not tainted.
#[test]
fn zz_q3_pragma_once_two_ways() {
    let dep = "#include \"lib.h\"\n";
    let hook = "#pragma once\n#include \"lib.h\"\n";
    let main_pre = "#include \"dep.h\"\n#include \"hook.h\"\nint use() { return old::f(); }\n";
    let main_post = "#include \"dep.h\"\n#include \"hook.h\"\nint use() { return fresh::f(); }\n";
    let pre = [("s/lib.h", LIBP), ("s/hook.h", hook), ("s/main.cpp", main_pre), ("opt/dep.h", dep)];
    let post = [("s/lib.h", LIBQ), ("s/main.cpp", main_post)];
    let t = Tree::new("zz-once", &pre, &post);
    let ran = run(&t, old_to_fresh(), t.files(&[], &[]), &Form::SubjectRoot, &[("s/main.cpp", OPT, "b")]);
    eprintln!("ONCE {:?}\n{:?}", ran.kinds, notes(&ran));
    let n = notes(&ran);
    assert_eq!(n.len(), 1, "{}", ran.text);
    assert!(n[0].contains(&format!("entered: {});", t.path("s/lib.h").display())), "{}", n[0]);
    assert!(!n[0].contains("tainted"), "{}", n[0]);
}

/// Q3: caps. 17 read-only cutters in one observer (the 17th is dropped
/// with no count anywhere), and one cutter entering 20 owned files from two
/// observers: the fold is the same whatever the plan order.
#[test]
fn zz_q3_caps_and_order() {
    let mut files: Vec<(String, String)> = Vec::new();
    let mut posts: Vec<(String, String)> = Vec::new();
    let mut big = String::new();
    let mut uses = String::new();
    let mut uses_q = String::new();
    for i in 0..20 {
        files.push((format!("s/h{i:02}.h"), format!("#pragma once\nnamespace old {{ int f{i:02}(); }}\n")));
        posts.push((format!("s/h{i:02}.h"), format!("#pragma once\nnamespace fresh {{ int f{i:02}(); }}\n")));
        big.push_str(&format!("#include \"h{i:02}.h\"\n"));
        uses.push_str(&format!(" + old::f{i:02}()"));
        uses_q.push_str(&format!(" + fresh::f{i:02}()"));
    }
    let mut many = String::new();
    for i in 0..17 {
        files.push((format!("opt/c{i:02}.h"), format!("#include \"h{i:02}.h\"\n")));
        many.push_str(&format!("#include \"c{i:02}.h\"\n"));
    }
    files.push(("opt/big.h".to_owned(), big));
    let u17: String = (0..17).map(|i| format!(" + old::f{i:02}()")).collect();
    let u17q: String = (0..17).map(|i| format!(" + fresh::f{i:02}()")).collect();
    let m1 = format!("{many}int use() {{ return 0{u17}; }}\n");
    let m1q = format!("{many}int use() {{ return 0{u17q}; }}\n");
    let m2 = format!("#include \"big.h\"\nint use() {{ return 0{uses}; }}\n");
    let m2q = format!("#include \"big.h\"\nint use() {{ return 0{uses_q}; }}\n");
    files.push(("s/m1.cpp".into(), m1));
    files.push(("s/m2.cpp".into(), m2));
    posts.push(("s/m1.cpp".into(), m1q));
    posts.push(("s/m2.cpp".into(), m2q));
    let pre: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let post: Vec<(&str, &str)> = posts.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let o12: &[(&str, &[&str], &str)] = &[("s/m1.cpp", OPT, "b"), ("s/m2.cpp", OPT, "b")];
    let o21: &[(&str, &[&str], &str)] = &[("s/m2.cpp", OPT, "b"), ("s/m1.cpp", OPT, "b")];
    let t = Tree::new("zz-caps-a", &pre, &post);
    let a = run(&t, old_to_fresh(), t.files(&[], &[]), &Form::SubjectRoot, o12);
    let base_a = t.path("").display().to_string();
    drop(t);
    let t = Tree::new("zz-caps-b", &pre, &post);
    let b = run(&t, old_to_fresh(), t.files(&[], &[]), &Form::SubjectRoot, o21);
    let base_b = t.path("").display().to_string();
    drop(t);
    let norm = |j: &str, base: &str| {
        let s = cuts_json(j).replace(base, "<B>/");
        s.replace("\"first\":\"<B>/s/m1.cpp\"", "\"first\":M").replace("\"first\":\"<B>/s/m2.cpp\"", "\"first\":M")
    };
    let ja = norm(&a.json, &base_a);
    let jb = norm(&b.json, &base_b);
    eprintln!("CAPS kinds {:?}\nJSON {ja}\nNOTES {:?}", a.kinds, notes(&a));
    assert_eq!(ja, jb, "fold differs with plan order");
    assert!(ja.contains("c15.h"), "{ja}");
    assert!(!ja.contains("c16.h"), "17th cutter expected dropped: {ja}");
    assert!(ja.contains("\"entered_more\":true"), "{ja}");
}

/// Q2: an observer that mismatches for a reason unrelated to any cut (a
/// real semantic edit in the main file) still gets the note advising
/// `--rebuilt` for a read-only file whose cut touched nothing that differs.
#[test]
fn zz_q2_unrelated_mismatch_gets_the_note() {
    let unrel = "#pragma once\nint unrelated_fn();\n";
    let dep = "#include \"unrel.h\"\n";
    let main_pre = "#include \"lib.h\"\n#include \"dep.h\"\nint use() { return old::f() + unrelated_fn(); }\n";
    let main_post = "#include \"lib.h\"\n#include \"dep.h\"\nint use() { return fresh::f() + 1 + unrelated_fn(); }\n";
    let pre = [("s/lib.h", LIBP), ("s/unrel.h", unrel), ("s/main.cpp", main_pre), ("opt/dep.h", dep)];
    let post = [("s/lib.h", LIBQ), ("s/main.cpp", main_post)];
    let t = Tree::new("zz-unrelated", &pre, &post);
    let ran = run(&t, old_to_fresh(), t.files(&[], &[]), &Form::SubjectRoot, &[("s/main.cpp", OPT, "b")]);
    eprintln!("UNREL {:?}\n{:?}", ran.kinds, notes(&ran));
    assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch);
    let n = notes(&ran);
    assert_eq!(n.len(), 1, "{}", ran.text);
    assert!(n[0].contains(&format!("includer {} ", t.path("opt/dep.h").display())), "{}", n[0]);
    assert!(n[0].contains("pass --rebuilt"), "{}", n[0]);
    assert!(!n[0].contains("only if no binary outside this run"), "{}", n[0]);
}

/// Q1: a verified observer with a read-only cut leaves the RUN verified
/// (kills the mutant where the fold touches `all_good`).
#[test]
fn zz_q1_cut_on_verified_observer_keeps_run_verified() {
    let unrel = "#pragma once\nint unrelated_fn();\n";
    let dep = "#include \"unrel.h\"\n";
    let main_pre = "#include \"lib.h\"\n#include \"dep.h\"\nint use() { return old::f() + unrelated_fn(); }\n";
    let main_post = "#include \"lib.h\"\n#include \"dep.h\"\nint use() { return fresh::f() + unrelated_fn(); }\n";
    let pre = [("s/lib.h", LIBP), ("s/unrel.h", unrel), ("s/main.cpp", main_pre), ("opt/dep.h", dep)];
    let post = [("s/lib.h", LIBQ), ("s/main.cpp", main_post)];
    let t = Tree::new("zz-q1", &pre, &post);
    let ran = run(&t, old_to_fresh(), t.files(&[], &[]), &Form::SubjectRoot, &[("s/main.cpp", OPT, "b")]);
    assert_eq!(ran.kinds[0].0, VerdictKind::Verified, "{}", ran.text);
    assert!(ran.json.contains("\"read_only_cuts\""), "{}", ran.json);
    assert_eq!(ran.verdict, RunVerdict::Verified, "{}", ran.text);
}
