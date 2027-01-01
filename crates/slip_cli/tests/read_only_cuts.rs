//! WP-180 (`spec/verify.md` §9.4, `spec/landed/verify/WP-180.md`): a
//! read-only file that includes owned headers makes them read-only for its
//! observers. The verify task and the run's report say so with real parses:
//! the `note: read-only includer` lines, the member `read_only_cuts`, and the
//! causes `ownership/…` of a finding on the order. The same program with the
//! including file owned has no cut.
//!
//! The tests lay out, under one directory of their own: the subject `s/`
//! (owned), a second directory `b/`, their post trees `ps/` and `pb/`, other
//! directories as a test needs them (`d/`, `opt/`), and a store. Rules are
//! `relocate old => :: fresh` (the rule `fresh -> old`, kind namespace).
//!
//! A parse changes the process's current directory: every test that
//! parses holds [`LOCK`], and every path is absolute.

#![cfg(target_os = "linux")]

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use slip_cli::image::{Image, RootMap};
use slip_cli::verify_job::{Params, verify};
use slip_cli::worker::MapTask;
use slip_exec::store::{Access, Store};
use slip_exec::worker::{Job, Task};
use slip_model::declared::Declared;
use slip_model::formats::content_id;
use slip_model::keys::{KeyKind, Name, Parent, Rule};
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
    base: case_scratch::Scratch,
    store: Store,
    _lock: MutexGuard<'static, ()>,
}

/// How the post-image is given.
enum Form {
    /// `s -> ps` and `b -> pb`.
    TwoRoots,
    /// `s -> ps` only: `b/` is the same in both images.
    SubjectRoot,
}

impl Tree {
    /// Each `(rel, text)` of `pre` is written at `rel` (`s/…`, `b/…`,
    /// `d/…`, `opt/…`); one under `s/` or `b/` is also written to its post
    /// tree (`ps/…`, `pb/…`), and then each of `post` (`s/…` or `b/…`, its
    /// post tree's counterpart written). `{base}` in a text is replaced by
    /// the tree's directory.
    fn new(name: &str, pre: &[(&str, &str)], post: &[(&str, &str)]) -> Tree {
        let lock = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let base = case_scratch::Scratch::from_root(common::work_root, &format!("cuts-{name}"))
            .unwrap()
            .canonicalized()
            .unwrap();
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
            base_image: None,
        }
    }

    /// The map shard of `observer`, made by the map task and published.
    fn map(&self, observer: &Observer) {
        let job = self.job(observer, Phase::Map, 0);
        let shard = MapTask::new().run(&job).unwrap();
        assert_eq!(shard.outcome.status, slip_model::Status::Ok, "{:?}", shard.outcome);
        self.store.publish_shard(&PLAN, Phase::Map, 0, &observer.id, &shard.to_bytes()).unwrap();
    }

    fn image(&self, form: &Form) -> Image {
        let map = |s: &str, p: &str| RootMap { subject: self.b(s), post: self.b(p) };
        match form {
            Form::TwoRoots => Image::new(vec![map("s", "ps"), map("b", "pb")]).unwrap(),
            Form::SubjectRoot => Image::new(vec![map("s", "ps")]).unwrap(),
        }
    }

    /// The run's files (relative paths): `s` and those of `owned` owned, and
    /// those of `readonly` read-only by the user's choice.
    fn files(&self, readonly: &[&str], owned: &[&str]) -> Ownership {
        let list = |l: &[&str]| {
            let mut v: Vec<Vec<u8>> = l.iter().map(|r| self.b(r)).collect();
            v.sort();
            v
        };
        Ownership { owned: list(&[&["s"], owned].concat()), readonly: list(readonly) }
    }

    fn params(&self, declared: Declared, form: &Form) -> Params {
        let declared_id = content_id(&declared.to_bytes()).unwrap();
        Params {
            closed_world: false,
            skipped_includes: slip_cli::skipped_includes::SkippedIncludes::default(),
            pre: 0,
            declared,
            declared_id,
            image: self.image(form),
            moved: None,
            rename_request: false,
            outcome_digest: false,
            spelling_query: slip_cli::args::SpellingQuery::Off,
            evidence: None,
            symbols: None,
            limit: 64,
            locate: 16,
        }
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
    form: &Form,
    observers: &[(&str, &[&str], &str)],
) -> Ran {
    let params = t.params(declared.with_files(Some(files)), form);
    let header = Header {
        plan: PLAN,
        round: 1,
        declared: params.declared_id,
        rules: params.declared.rules_id(),
        image: params.image.maps().iter().map(|m| (m.subject.clone(), m.post.clone())).collect(),
        limit: params.limit as u64,
        locate: params.locate as u64,
        plan_observers: observers.len() as u64,
        run: b"runs/0001.run".to_vec(),
    };
    let mut report = Report::new(header, &params.declared);
    let mut kinds = Vec::new();
    let os: Vec<Observer> = observers.iter().map(|(m, f, d)| t.observer(m, f, d)).collect();
    for o in &os {
        t.map(o);
    }
    for (i, o) in os.iter().enumerate() {
        let v = t.verify(o, &params);
        let verdict = v.verdict.as_ref().expect("a verdict");
        kinds.push((verdict.kind, verdict.reason.clone()));
        report.add_at(i as u64, &o.id, &o.main.path, Some(&v), Some(t.stored_map(o)));
    }
    let json = slip_model::json::write_compact(&report.to_json()).unwrap();
    Ran { kinds, verdict: report.verdict(), text: report.to_text(), json }
}

fn lines_with<'a>(text: &'a str, prefix: &str) -> Vec<&'a str> {
    text.lines().filter(|l| l.starts_with(prefix)).collect()
}

/// WP-180 FR1 S1 & S4 (`m13`): a read-only `gen.inc` whose include of an owned
/// header is skipped (its guard is set), directly (`gen.inc -> lib.h`) and
/// through a skipped owned header (`gen.inc -> x.h -> lib.h`), makes `lib.h`
/// read-only, and the note names it. With `gen.inc` owned the run verifies.
#[test]
fn wp180_m13_skipped_chains_name_the_includer() {
    let lib_pre = "#pragma once\nnamespace old { int f(); }\n";
    let lib_post = "#pragma once\nnamespace fresh { int f(); }\n";
    let x_h = "#pragma once\n#include \"lib.h\"\n";
    let flags: &[&str] = &["-I{base}/s", "-I{base}/b"];
    let observers: &[(&str, &[&str], &str)] = &[("s/main.cpp", flags, "b")];
    for (name, first) in [("direct", "lib.h"), ("through", "x.h")] {
        let main_of = |ns: &str| {
            format!("#include \"{first}\"\n#include \"gen.inc\"\nint u() {{ return {ns}::f(); }}\n")
        };
        let (main_pre, main_post) = (main_of("old"), main_of("fresh"));
        let gen_inc = format!("#include \"{first}\"\n");
        let pre = [
            ("s/lib.h", lib_pre),
            ("s/x.h", x_h),
            ("s/main.cpp", main_pre.as_str()),
            ("b/gen.inc", gen_inc.as_str()),
        ];
        let post = [("s/lib.h", lib_post), ("s/main.cpp", main_post.as_str())];

        // `b/gen.inc` is read-only: nothing was said of it.
        let t = Tree::new(&format!("wp180-m13-{name}"), &pre, &post);
        let ran = run(&t, old_to_fresh(), t.files(&[], &[]), &Form::TwoRoots, observers);
        assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch, "{:?}\n{}", ran.kinds, ran.text);
        let notes = lines_with(&ran.text, "note: read-only includer");
        assert_eq!(notes.len(), 1, "{name}:\n{}", ran.text);
        let includer = format!("includer {} ", t.path("b/gen.inc").display());
        assert!(notes[0].contains(&includer), "{name}: {}", notes[0]);
        // `x.h` declares nothing, so it is not named.
        let tainted = format!("WP-180 tainted: {})", t.path("s/lib.h").display());
        assert!(notes[0].contains(&tainted), "{name}: {}", notes[0]);
        assert!(!notes[0].contains("entered:"), "{name}: {}", notes[0]);
        drop(t);

        // `b/gen.inc` is owned.
        let t = Tree::new(&format!("wp180-m13-{name}-owned"), &pre, &post);
        let ran = run(&t, old_to_fresh(), t.files(&[], &["b/gen.inc"]), &Form::TwoRoots, observers);
        assert_eq!(ran.kinds[0].0, VerdictKind::Verified, "{:?}\n{}", ran.kinds, ran.text);
        assert!(lines_with(&ran.text, "note: read-only includer").is_empty(), "{}", ran.text);
        assert!(!ran.json.contains("\"read_only_cuts\""), "{}", ran.json);
    }
}

/// WP-180 FR1 W1 end-to-end: localized finding on `<order>` names both
/// `ownership/skipped-group-in-tainted-file` and the opener's `file:line`.
#[test]
fn wp180_w1_located_cause_reports_opener_file_line() {
    let x_h = "#pragma once\n#if DEP_WANTS_Y\n#include \"y.h\"\n#endif\n";
    let y_pre = "#pragma once\nnamespace old { struct CondY { int v; }; }\n";
    let y_post = "#pragma once\nnamespace fresh { struct CondY { int v; }; }\n";
    let dep_h = "#define DEP_WANTS_Y 1\n#include \"x.h\"\n";
    let main_pre = "#include \"x.h\"\n#include \"y.h\"\n#include \"dep.h\"\nint u(old::CondY* p) { return p->v; }\n";
    let main_post = "#include \"x.h\"\n#include \"y.h\"\n#include \"dep.h\"\nint u(fresh::CondY* p) { return p->v; }\n";
    let flags: &[&str] = &["-I{base}/s", "-I{base}/d"];
    let observers: &[(&str, &[&str], &str)] = &[("s/main.cpp", flags, "s")];
    let pre = [("s/x.h", x_h), ("s/y.h", y_pre), ("s/main.cpp", main_pre), ("d/dep.h", dep_h)];
    let post = [("s/y.h", y_post), ("s/main.cpp", main_post)];
    let t = Tree::new("wp180-w1-locate", &pre, &post);
    let ran = run(&t, old_to_fresh(), t.files(&["d/dep.h"], &[]), &Form::SubjectRoot, observers);
    assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch, "{:?}\n{}", ran.kinds, ran.text);
    assert_eq!(ran.verdict, RunVerdict::NotVerified, "{}", ran.text);
    let xp = t.path("s/x.h").display().to_string();
    assert!(
        ran.text.contains("ownership/skipped-group-in-tainted-file"),
        "expected W1 cause in report:\n{}",
        ran.text
    );
    assert!(
        ran.text.contains(&format!("{xp}:2")),
        "expected opener {xp}:2 in report:\n{}",
        ran.text
    );
}

/// Two causes on `<order>`, from groups at two places: the finding prints
/// each cause with its own group's `file:line` (WP-242).
#[test]
fn wp242_each_cause_of_the_order_prints_its_own_place() {
    let x_h = "#pragma once\n#if DEP_WANTS_Y\n#include \"y.h\"\n#endif\n#define X_ON 1\n";
    let dep_h = "#define DEP_WANTS_Y 1\n#include \"x.h\"\n#if !X_ON\n#include \"z.h\"\n#endif\n";
    let y = |ns: &str| format!("#pragma once\nnamespace {ns} {{ struct CondY {{ int v; }}; }}\n");
    let main = |ns: &str| {
        format!(
            "#include \"x.h\"\n#include \"y.h\"\n#include \"dep.h\"\n\
             int u({ns}::CondY* p) {{ return p->v; }}\n"
        )
    };
    let flags: &[&str] = &["-I{base}/s", "-I{base}/d"];
    let observers: &[(&str, &[&str], &str)] = &[("s/main.cpp", flags, "s")];
    let (y_pre, y_post) = (y("old"), y("fresh"));
    let (main_pre, main_post) = (main("old"), main("fresh"));
    let pre = [("s/x.h", x_h), ("s/y.h", &y_pre), ("s/main.cpp", &main_pre), ("d/dep.h", dep_h)];
    let post = [("s/y.h", &*y_post), ("s/main.cpp", &*main_post)];
    let t = Tree::new("wp242-two-places", &pre, &post);
    let ran = run(&t, old_to_fresh(), t.files(&["d/dep.h"], &[]), &Form::SubjectRoot, observers);
    for (cause, file, line) in [
        ("ownership/skipped-group-in-tainted-file", "s/x.h", 2),
        ("ownership/skipped-group-reads-owned-macro", "d/dep.h", 3),
    ] {
        let said = format!("{cause} ({}:{line})", t.path(file).display());
        assert!(ran.text.contains(&said), "{said}\n{}", ran.text);
        assert_eq!(ran.text.matches(&format!("{cause} (")).count(), 1, "{}", ran.text);
    }
}

/// WP-180 FR2 WA1 end-to-end: localized finding on `<order>` names both
/// `ownership/skipped-group-reads-owned-macro` and the opener's `file:line`.
#[test]
fn wp180_fr2_wa1_located_cause_reports_opener_file_line() {
    let y_pre = "#ifndef Y_H\n#define Y_H\nnamespace old { struct CondY { int v; }; }\n#endif\n";
    let y_post = "#ifndef Y_H\n#define Y_H\nnamespace fresh { struct CondY { int v; }; }\n#endif\n";
    let dep_h = "#ifndef Y_H\n#include \"y.h\"\n#endif\nnamespace dep_ns { void take(int); }\n";
    let main_pre = "#include \"y.h\"\n#include \"dep.h\"\nint u(old::CondY* p) { return p->v; }\n";
    let main_post =
        "#include \"y.h\"\n#include \"dep.h\"\nint u(fresh::CondY* p) { return p->v; }\n";
    let flags: &[&str] = &["-I{base}/s", "-I{base}/d"];
    let observers: &[(&str, &[&str], &str)] = &[("s/main.cpp", flags, "s")];
    let pre = [("s/y.h", y_pre), ("s/main.cpp", main_pre), ("d/dep.h", dep_h)];
    let post = [("s/y.h", y_post), ("s/main.cpp", main_post)];
    let t = Tree::new("wp180-fr2-wa1-locate", &pre, &post);
    let ran = run(&t, old_to_fresh(), t.files(&["d/dep.h"], &[]), &Form::SubjectRoot, observers);
    assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch, "{:?}\n{}", ran.kinds, ran.text);
    assert_eq!(ran.verdict, RunVerdict::NotVerified, "{}", ran.text);
    let dp = t.path("d/dep.h").display().to_string();
    assert!(
        ran.text.contains("ownership/skipped-group-reads-owned-macro"),
        "expected WA1 cause in report:\n{}",
        ran.text
    );
    assert!(
        ran.text.contains(&format!("{dp}:1")),
        "expected opener {dp}:1 in report:\n{}",
        ran.text
    );
}

/// WP-180 FR2 sweep: owned `#undef` suppressing a read-only macro before a
/// read-only `#ifdef` triggers `ownership/skipped-group-reads-owned-macro`
/// localized to the read-only header's opener `file:line`.
#[test]
fn wp180_sweep_undef_located_cause_reports_opener_file_line() {
    let y_pre = "#pragma once\nnamespace old { struct CondY { int v; }; }\n";
    let y_post = "#pragma once\nnamespace fresh { struct CondY { int v; }; }\n";
    let dep_cfg = "#define DEP_WANTS_Y 1\n";
    let dep_h =
        "\n#ifdef DEP_WANTS_Y\n#include \"y.h\"\n#endif\nnamespace dep_ns { void take(int); }\n";
    let main_pre = "#include \"y.h\"\n#include \"dep_cfg.h\"\n#undef DEP_WANTS_Y\n#include \"dep.h\"\nint u(old::CondY* p) { return p->v; }\n";
    let main_post = "#include \"y.h\"\n#include \"dep_cfg.h\"\n#undef DEP_WANTS_Y\n#include \"dep.h\"\nint u(fresh::CondY* p) { return p->v; }\n";
    let flags: &[&str] = &["-I{base}/s", "-I{base}/d"];
    let observers: &[(&str, &[&str], &str)] = &[("s/main.cpp", flags, "s")];
    let pre =
        [("s/y.h", y_pre), ("s/main.cpp", main_pre), ("d/dep_cfg.h", dep_cfg), ("d/dep.h", dep_h)];
    let post = [("s/y.h", y_post), ("s/main.cpp", main_post)];
    let t = Tree::new("wp180-sweep-undef-locate", &pre, &post);
    let ran = run(
        &t,
        old_to_fresh(),
        t.files(&["d/dep_cfg.h", "d/dep.h"], &[]),
        &Form::SubjectRoot,
        observers,
    );
    assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch, "{:?}\n{}", ran.kinds, ran.text);
    assert_eq!(ran.verdict, RunVerdict::NotVerified, "{}", ran.text);
    let dp = t.path("d/dep.h").display().to_string();
    assert!(
        ran.text.contains("ownership/skipped-group-reads-owned-macro"),
        "expected WA1 cause in report:\n{}",
        ran.text
    );
    assert!(
        ran.text.contains(&format!("{dp}:2")),
        "expected opener {dp}:2 in report:\n{}",
        ran.text
    );
}

/// Minimal permanent fixture for the LLVM vendored-hook-includes-owned-header +
/// WP-180 guard-skip-taint shape (e.g., `gtest/gtest-printers.h` outside
/// `cmd.directory` including owned `gtest/internal/custom/gtest-printers.h`,
/// which transitively guard-skips owned `llvm/ADT/bit.h` already included by
/// the test file):
/// - (a) vendored header read-only -> `Mismatch` with `note: read-only includer`
///   naming the cutter, the entered owned hook, the WP-180 tainted header, and
///   `--owned` (even though `vendor/` is outside `cmd.directory`).
/// - (b) vendored header in `--owned` -> `Verified` with zero cut notes.
/// - (c) negative soundness control: a real semantic edit with `vendor/` in
///   `--owned` still fails with `Mismatch`.
#[test]
fn vendored_hook_and_wp180_taint_note_and_verified() {
    let bit_pre = "#ifndef BIT_H\n#define BIT_H\nnamespace old { template <class T> bool has_bit(T x) { return x != 0; } }\n#endif\n";
    let bit_post = "#ifndef BIT_H\n#define BIT_H\nnamespace fresh { template <class T> bool has_bit(T x) { return x != 0; } }\n#endif\n";
    let math_h = "#ifndef MATH_H\n#define MATH_H\n#include \"bit.h\"\n#endif\n";
    let custom_printers_pre = "#ifndef CUSTOM_PRINTERS_H\n#define CUSTOM_PRINTERS_H\n#include \"math_extras.h\"\nnamespace old { inline int print_helper() { return 1; } }\n#endif\n";
    let custom_printers_post = "#ifndef CUSTOM_PRINTERS_H\n#define CUSTOM_PRINTERS_H\n#include \"math_extras.h\"\nnamespace fresh { inline int print_helper() { return 1; } }\n#endif\n";
    let vendor_printers = "#ifndef VENDOR_PRINTERS_H\n#define VENDOR_PRINTERS_H\n#include \"custom/printers.h\"\n#endif\n";
    let main_pre = "#include \"bit.h\"\n#include \"vendor_printers.h\"\nbool check(unsigned x) { return old::has_bit(x); }\n";
    let main_post = "#include \"bit.h\"\n#include \"vendor_printers.h\"\nbool check(unsigned x) { return fresh::has_bit(x); }\n";
    let main_bad = "#include \"bit.h\"\n#include \"vendor_printers.h\"\nbool check(unsigned x) { return !fresh::has_bit(x); }\n";

    let pre = [
        ("s/bit.h", bit_pre),
        ("s/math_extras.h", math_h),
        ("s/custom/printers.h", custom_printers_pre),
        ("s/main.cpp", main_pre),
        ("opt/vendor/vendor_printers.h", vendor_printers),
    ];
    let post = [
        ("s/bit.h", bit_post),
        ("s/custom/printers.h", custom_printers_post),
        ("s/main.cpp", main_post),
    ];
    let flags: &[&str] = &["-I{base}/s", "-I{base}/opt/vendor"];
    // cmd.directory is `b` — `opt/vendor` is OUTSIDE `cmd.directory`.
    let observers: &[(&str, &[&str], &str)] = &[("s/main.cpp", flags, "b")];

    // (a) Vendored header is read-only: Mismatch + note naming cutter, entered hook,
    //     WP-180 tainted header, and --owned.
    let t = Tree::new("vendored-hook-ro", &pre, &post);
    let ran = run(&t, old_to_fresh(), t.files(&[], &[]), &Form::SubjectRoot, observers);
    assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch, "{:?}\n{}", ran.kinds, ran.text);
    assert_eq!(ran.verdict, RunVerdict::NotVerified, "{}", ran.text);
    let cutter = t.path("opt/vendor/vendor_printers.h").display().to_string();
    let hook = t.path("s/custom/printers.h").display().to_string();
    let bit = t.path("s/bit.h").display().to_string();
    let notes = lines_with(&ran.text, "note: read-only includer");
    assert_eq!(notes.len(), 1, "expected 1 read-only includer note, got {notes:?}\n{}", ran.text);
    let line = &notes[0];
    assert!(line.contains(&cutter), "missing cutter `{cutter}` in: {line}");
    assert!(line.contains(&format!("entered: {hook}")), "missing entered `{hook}` in: {line}");
    assert!(line.contains(&format!("WP-180 tainted: {bit}")), "missing tainted `{bit}` in: {line}");
    let advice = format!("add {cutter} (or its directory) to --owned");
    assert!(line.contains(&advice), "missing `{advice}` in: {line}");
    assert!(
        ran.json.contains("\"read_only_cuts\":") && ran.json.contains("\"affected_observers\":1"),
        "{}",
        ran.json
    );
    drop(t);

    // (b) Vendored directory in `--owned`: Verified, zero cut notes, no JSON read_only_cuts.
    let t = Tree::new("vendored-hook-owned", &pre, &post);
    let ran = run(&t, old_to_fresh(), t.files(&[], &["opt/vendor"]), &Form::SubjectRoot, observers);
    assert_eq!(ran.kinds[0].0, VerdictKind::Verified, "{:?}\n{}", ran.kinds, ran.text);
    assert_eq!(ran.verdict, RunVerdict::Verified, "{}", ran.text);
    assert!(lines_with(&ran.text, "note: read-only includer").is_empty(), "{}", ran.text);
    assert!(!ran.json.contains("\"read_only_cuts\""), "{}", ran.json);
    drop(t);

    // (c) Negative soundness control: real semantic mismatch with `--owned` still fails
    //     closed with `Mismatch`.
    let post_bad = [
        ("s/bit.h", bit_post),
        ("s/custom/printers.h", custom_printers_post),
        ("s/main.cpp", main_bad),
    ];
    let t = Tree::new("vendored-hook-neg-owned", &pre, &post_bad);
    let ran = run(&t, old_to_fresh(), t.files(&[], &["opt/vendor"]), &Form::SubjectRoot, observers);
    assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch, "{:?}\n{}", ran.kinds, ran.text);
    assert_eq!(ran.verdict, RunVerdict::NotVerified, "{}", ran.text);
    assert!(lines_with(&ran.text, "note: read-only includer").is_empty(), "{}", ran.text);
}

/// Variant sweep for section 64 (`read_only_cuts`):
/// - V1: cutter inside `cmd.directory` (`note: read-only includer` fires).
/// - V2: direct include of owned header (entered only, no WP-180 tainted clause).
/// - V3: WP-180 guard-skip taint only (no entered clause, WP-180 tainted clause present).
/// - V4: explicitly `--readonly` cutter (`note: read-only includer` fires, with no advice).
/// - V5: verified observer with read-only cutter on unrelated owned header (no false text note).
/// - V6: clean rename with read-only header that includes no owned header (no note, no JSON member).
#[test]
fn read_only_cuts_variant_sweep() {
    let lib_pre = "#pragma once\nnamespace old { int f(); }\n";
    let lib_post = "#pragma once\nnamespace fresh { int f(); }\n";
    let dep_inc = "#include \"lib.h\"\n";
    let main_pre = "#include \"dep.h\"\nint use() { return old::f(); }\n";
    let main_post = "#include \"dep.h\"\nint use() { return fresh::f(); }\n";

    // V1: cutter inside `cmd.directory` (`b/dep.h`, dir=`b`).
    let pre_v1 = [("s/lib.h", lib_pre), ("s/main.cpp", main_pre), ("b/dep.h", dep_inc)];
    let post_v1 = [("s/lib.h", lib_post), ("s/main.cpp", main_post)];
    let flags_b: &[&str] = &["-I{base}/s", "-I{base}/b"];
    let t = Tree::new("roc-v1-in-dir", &pre_v1, &post_v1);
    let ran = run(
        &t,
        old_to_fresh(),
        t.files(&[], &[]),
        &Form::SubjectRoot,
        &[("s/main.cpp", flags_b, "b")],
    );
    assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch, "{}", ran.text);
    let notes = lines_with(&ran.text, "note: read-only includer");
    assert_eq!(notes.len(), 1, "{}", ran.text);
    assert!(notes[0].contains(&t.path("b/dep.h").display().to_string()));
    assert!(notes[0].contains(&format!("entered: {}", t.path("s/lib.h").display())));
    assert!(!notes[0].contains("WP-180 tainted"), "{}", notes[0]);
    drop(t);

    // V2: direct include outside `cmd.directory` (`opt/dep.h`, dir=`b`), entered only.
    let pre_v2 = [("s/lib.h", lib_pre), ("s/main.cpp", main_pre), ("opt/dep.h", dep_inc)];
    let flags_opt: &[&str] = &["-I{base}/s", "-I{base}/opt"];
    let t = Tree::new("roc-v2-direct-out", &pre_v2, &post_v1);
    let ran = run(
        &t,
        old_to_fresh(),
        t.files(&[], &[]),
        &Form::SubjectRoot,
        &[("s/main.cpp", flags_opt, "b")],
    );
    assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch, "{}", ran.text);
    let notes = lines_with(&ran.text, "note: read-only includer");
    assert_eq!(notes.len(), 1, "{}", ran.text);
    assert!(notes[0].contains(&format!("entered: {}", t.path("s/lib.h").display())));
    assert!(!notes[0].contains("WP-180 tainted"), "{}", notes[0]);
    drop(t);

    // V3: WP-180 guard-skip taint only (lib.h included first from main.cpp, then skipped in opt/dep.h).
    let main_taint_pre = "#include \"lib.h\"\n#include \"dep.h\"\nint use() { return old::f(); }\n";
    let main_taint_post =
        "#include \"lib.h\"\n#include \"dep.h\"\nint use() { return fresh::f(); }\n";
    let pre_v3 = [("s/lib.h", lib_pre), ("s/main.cpp", main_taint_pre), ("opt/dep.h", dep_inc)];
    let post_v3 = [("s/lib.h", lib_post), ("s/main.cpp", main_taint_post)];
    let t = Tree::new("roc-v3-taint-only", &pre_v3, &post_v3);
    let ran = run(
        &t,
        old_to_fresh(),
        t.files(&[], &[]),
        &Form::SubjectRoot,
        &[("s/main.cpp", flags_opt, "b")],
    );
    assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch, "{}", ran.text);
    let notes = lines_with(&ran.text, "note: read-only includer");
    assert_eq!(notes.len(), 1, "{}", ran.text);
    assert!(!notes[0].contains("entered:"), "{}", notes[0]);
    assert!(notes[0].contains(&format!("WP-180 tainted: {}", t.path("s/lib.h").display())));
    drop(t);

    // V4: explicitly `--readonly` cutter still gets `note: read-only includer` on Mismatch,
    //     and MUST NOT advise `--owned` (WA4: Slip refuses one path given as both).
    let t = Tree::new("roc-v4-explicit-ro", &pre_v1, &post_v1);
    let ran = run(
        &t,
        old_to_fresh(),
        t.files(&["b/dep.h"], &[]),
        &Form::SubjectRoot,
        &[("s/main.cpp", flags_b, "b")],
    );
    assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch, "{}", ran.text);
    let notes = lines_with(&ran.text, "note: read-only includer");
    assert_eq!(notes.len(), 1, "{}", ran.text);
    assert!(
        notes[0].contains("read-only by your --readonly choice"),
        "explicit --readonly cutter should cite user's choice: {}",
        notes[0]
    );
    assert!(
        !notes[0].contains("--owned"),
        "explicit --readonly cutter must not advise --owned: {}",
        notes[0]
    );
}

/// Variant sweep (part 2) for section 64 (`read_only_cuts`):
/// - V5: verified observer with read-only cutter on unrelated owned header (no false text note,
///   and run verdict stays `Verified`, SF2 Q1).
/// - V6: clean rename with read-only header that includes no owned header (no note, no JSON member).
/// - V7: pure-forwarding owned hook (`opt/dep.h -> s/hook.h -> s/lib.h`): boundary file reported.
#[test]
fn read_only_cuts_variant_sweep_no_false_hint_and_forwarding() {
    let lib_pre = "#pragma once\nnamespace old { int f(); }\n";
    let lib_post = "#pragma once\nnamespace fresh { int f(); }\n";
    let main_pre = "#include \"dep.h\"\nint use() { return old::f(); }\n";
    let main_post = "#include \"dep.h\"\nint use() { return fresh::f(); }\n";
    let post_v1 = [("s/lib.h", lib_post), ("s/main.cpp", main_post)];
    let flags_opt: &[&str] = &["-I{base}/s", "-I{base}/opt"];

    // V5: Verified observer where read-only file includes an unrelated owned header ->
    //     ZERO false text notes, JSON records affected_observers=0, and RUN stays Verified (Q1).
    let unrel = "#pragma once\nint unrelated_fn();\n";
    let dep_unrel = "#include \"unrel.h\"\n";
    let main_v5_pre =
        "#include \"lib.h\"\n#include \"dep.h\"\nint use() { return old::f() + unrelated_fn(); }\n";
    let main_v5_post = "#include \"lib.h\"\n#include \"dep.h\"\nint use() { return fresh::f() + unrelated_fn(); }\n";
    let pre_v5 = [
        ("s/lib.h", lib_pre),
        ("s/unrel.h", unrel),
        ("s/main.cpp", main_v5_pre),
        ("opt/dep.h", dep_unrel),
    ];
    let post_v5 = [("s/lib.h", lib_post), ("s/main.cpp", main_v5_post)];
    let t = Tree::new("roc-v5-verified-no-false-hint", &pre_v5, &post_v5);
    let ran = run(
        &t,
        old_to_fresh(),
        t.files(&[], &[]),
        &Form::SubjectRoot,
        &[("s/main.cpp", flags_opt, "b")],
    );
    assert_eq!(ran.kinds[0].0, VerdictKind::Verified, "{}", ran.text);
    assert_eq!(ran.verdict, RunVerdict::Verified, "{}", ran.text);
    assert!(lines_with(&ran.text, "note: read-only includer").is_empty(), "{}", ran.text);
    assert!(ran.json.contains("\"affected_observers\":0"), "{}", ran.json);
    drop(t);

    // V6: Clean rename with read-only header that includes NO owned header ->
    //     Verified, zero notes, and no `"read_only_cuts"` in JSON.
    let dep_plain = "#pragma once\nnamespace vendor { int v(); }\n";
    let main_v6_pre =
        "#include \"lib.h\"\n#include \"dep.h\"\nint use() { return old::f() + vendor::v(); }\n";
    let main_v6_post =
        "#include \"lib.h\"\n#include \"dep.h\"\nint use() { return fresh::f() + vendor::v(); }\n";
    let pre_v6 = [("s/lib.h", lib_pre), ("s/main.cpp", main_v6_pre), ("opt/dep.h", dep_plain)];
    let post_v6 = [("s/lib.h", lib_post), ("s/main.cpp", main_v6_post)];
    let t = Tree::new("roc-v6-no-cuts", &pre_v6, &post_v6);
    let ran = run(
        &t,
        old_to_fresh(),
        t.files(&[], &[]),
        &Form::SubjectRoot,
        &[("s/main.cpp", flags_opt, "b")],
    );
    assert_eq!(ran.kinds[0].0, VerdictKind::Verified, "{}", ran.text);
    assert_eq!(ran.verdict, RunVerdict::Verified, "{}", ran.text);
    assert!(lines_with(&ran.text, "note: read-only includer").is_empty(), "{}", ran.text);
    assert!(!ran.json.contains("\"read_only_cuts\""), "{}", ran.json);
    drop(t);

    // V7: pure-forwarding owned hook (`opt/dep.h -> s/hook.h -> s/lib.h` where
    // `s/hook.h` has NO declarations of its own): `entered` MUST name the
    // boundary file `s/hook.h` directly included by `opt/dep.h`, NOT `s/lib.h`.
    let hook_fwd = "#pragma once\n#include \"lib.h\"\n";
    let dep_hook = "#include \"hook.h\"\n";
    let pre_v7 = [
        ("s/lib.h", lib_pre),
        ("s/hook.h", hook_fwd),
        ("s/main.cpp", main_pre),
        ("opt/dep.h", dep_hook),
    ];
    let t = Tree::new("roc-v7-forwarding-hook", &pre_v7, &post_v1);
    let ran = run(
        &t,
        old_to_fresh(),
        t.files(&[], &[]),
        &Form::SubjectRoot,
        &[("s/main.cpp", flags_opt, "b")],
    );
    assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch, "{}", ran.text);
    let notes = lines_with(&ran.text, "note: read-only includer");
    assert_eq!(notes.len(), 1, "{}", ran.text);
    assert!(
        notes[0].contains(&format!("entered: {}", t.path("s/hook.h").display())),
        "expected boundary file s/hook.h, got: {}",
        notes[0]
    );
    assert!(
        !notes[0].contains(&t.path("s/lib.h").display().to_string()),
        "leaf file s/lib.h should not replace boundary s/hook.h: {}",
        notes[0]
    );
}

/// MF1: an observer that mismatches for a reason unrelated to any cut still gets
/// the `note: read-only includer` line, which MUST say the cut "may explain" the
/// mismatch and carry the required safety condition for `--owned` (and
/// `(or its directory)`).
#[test]
fn read_only_cuts_unrelated_mismatch_safe_wording() {
    let lib_pre = "#pragma once\nnamespace old { int f(); }\n";
    let lib_post = "#pragma once\nnamespace fresh { int f(); }\n";
    let unrel = "#pragma once\nint unrelated_fn();\n";
    let dep = "#include \"unrel.h\"\n";
    let main_pre =
        "#include \"lib.h\"\n#include \"dep.h\"\nint use() { return old::f() + unrelated_fn(); }\n";
    let main_post = "#include \"lib.h\"\n#include \"dep.h\"\nint use() { return fresh::f() + 1 + unrelated_fn(); }\n";
    let pre =
        [("s/lib.h", lib_pre), ("s/unrel.h", unrel), ("s/main.cpp", main_pre), ("opt/dep.h", dep)];
    let post = [("s/lib.h", lib_post), ("s/main.cpp", main_post)];
    let flags: &[&str] = &["-I{base}/s", "-I{base}/opt"];
    let t = Tree::new("roc-mf1-unrelated", &pre, &post);
    let ran = run(
        &t,
        old_to_fresh(),
        t.files(&[], &[]),
        &Form::SubjectRoot,
        &[("s/main.cpp", flags, "b")],
    );
    assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch, "{}", ran.text);
    let notes = lines_with(&ran.text, "note: read-only includer");
    assert_eq!(notes.len(), 1, "{}", ran.text);
    let n = &notes[0];
    assert!(n.contains(&format!("includer {} ", t.path("opt/dep.h").display())), "{n}");
    assert!(n.contains("this cut may explain the mismatch"), "{n}");
    assert!(n.contains("if Slip may edit it and rename its entities"), "{n}");
    assert!(
        n.contains("only if no binary outside this run was compiled against it or that directory"),
        "{n}"
    );
}

/// WA1: every read-only file on an include chain MUST be named in ONE run
/// (not one link per run):
/// - (a) 2-link RO chain (`opt/outer.h -> opt2/inner.h -> s/lib.h`);
/// - (b) partial fix (`opt2/inner.h` owned) reports `opt/outer.h` with `entered: opt2/inner.h`;
/// - (c) 3-link RO chain (`opt1/a.h -> opt2/b.h -> opt3/c.h -> s/hook.h -> s/lib.h`).
#[test]
fn read_only_cuts_chain_names_every_link_in_one_run() {
    let lib_pre = "#pragma once\nnamespace old { int f(); }\n";
    let lib_post = "#pragma once\nnamespace fresh { int f(); }\n";
    let outer = "#include \"inner.h\"\n";
    let inner = "#include \"lib.h\"\n";
    let main_pre = "#include \"outer.h\"\nint use() { return old::f(); }\n";
    let main_post = "#include \"outer.h\"\nint use() { return fresh::f(); }\n";
    let pre = [
        ("s/lib.h", lib_pre),
        ("s/main.cpp", main_pre),
        ("opt/outer.h", outer),
        ("opt2/inner.h", inner),
    ];
    let post = [("s/lib.h", lib_post), ("s/main.cpp", main_post)];
    let flags: &[&str] = &["-I{base}/s", "-I{base}/opt", "-I{base}/opt2"];
    let obs: &[(&str, &[&str], &str)] = &[("s/main.cpp", flags, "b")];

    // (a) 2-link RO chain: BOTH opt/outer.h and opt2/inner.h named in one run.
    let tree = Tree::new("roc-wa1-2link-a", &pre, &post);
    let ran_both = run(&tree, old_to_fresh(), tree.files(&[], &[]), &Form::SubjectRoot, obs);
    assert_eq!(ran_both.kinds[0].0, VerdictKind::Mismatch, "{}", ran_both.text);
    let notes_both = lines_with(&ran_both.text, "note: read-only includer");
    assert_eq!(notes_both.len(), 2, "expected both RO links in one run:\n{}", ran_both.text);
    let outer_p = tree.path("opt/outer.h").display().to_string();
    let inner_p = tree.path("opt2/inner.h").display().to_string();
    let lib_p = tree.path("s/lib.h").display().to_string();
    assert!(
        notes_both.iter().any(|l| l.contains(&format!("includer {outer_p} "))
            && l.contains(&format!("entered: {lib_p}"))),
        "{notes_both:?}"
    );
    assert!(
        notes_both.iter().any(|l| l.contains(&format!("includer {inner_p} "))
            && l.contains(&format!("entered: {lib_p}"))),
        "{notes_both:?}"
    );
    drop(tree);

    // (b) Partial fix (only inner owned): outer reports the owned inner as entered.
    let tree = Tree::new("roc-wa1-2link-b", &pre, &post);
    let ran_part =
        run(&tree, old_to_fresh(), tree.files(&[], &["opt2/inner.h"]), &Form::SubjectRoot, obs);
    assert_eq!(ran_part.kinds[0].0, VerdictKind::Mismatch, "{}", ran_part.text);
    let notes_part = lines_with(&ran_part.text, "note: read-only includer");
    assert_eq!(notes_part.len(), 1, "{}", ran_part.text);
    assert!(
        notes_part[0].contains(&format!("includer {} ", tree.path("opt/outer.h").display()))
            && notes_part[0].contains("made owned header(s) read-only")
            && notes_part[0].contains(&format!("entered: {}", tree.path("opt2/inner.h").display())),
        "{}",
        notes_part[0]
    );
    drop(tree);

    // Owning both verifies on the next run.
    let tree = Tree::new("roc-wa1-2link-c", &pre, &post);
    let ran_ok = run(
        &tree,
        old_to_fresh(),
        tree.files(&[], &["opt/outer.h", "opt2/inner.h"]),
        &Form::SubjectRoot,
        obs,
    );
    assert_eq!(ran_ok.kinds[0].0, VerdictKind::Verified, "{}", ran_ok.text);
    assert_eq!(ran_ok.verdict, RunVerdict::Verified, "{}", ran_ok.text);
    drop(tree);

    // (c) 3-link RO chain with forwarding hook (`opt1/a.h -> opt2/b.h -> opt3/c.h -> s/hook.h -> s/lib.h`).
    let pre3 = [
        ("s/lib.h", lib_pre),
        ("s/hook.h", "#pragma once\n#include \"lib.h\"\n"),
        ("s/main.cpp", "#include \"a.h\"\nint use() { return old::f(); }\n"),
        ("opt1/a.h", "#include \"b.h\"\n"),
        ("opt2/b.h", "#include \"c.h\"\n"),
        ("opt3/c.h", "#include \"hook.h\"\n"),
    ];
    let post3 = [
        ("s/lib.h", lib_post),
        ("s/main.cpp", "#include \"a.h\"\nint use() { return fresh::f(); }\n"),
    ];
    let flags3: &[&str] = &["-I{base}/s", "-I{base}/opt1", "-I{base}/opt2", "-I{base}/opt3"];
    let tree = Tree::new("roc-wa1-3link", &pre3, &post3);
    let ran3 = run(
        &tree,
        old_to_fresh(),
        tree.files(&[], &[]),
        &Form::SubjectRoot,
        &[("s/main.cpp", flags3, "b")],
    );
    assert_eq!(ran3.kinds[0].0, VerdictKind::Mismatch, "{}", ran3.text);
    let notes3 = lines_with(&ran3.text, "note: read-only includer");
    assert_eq!(notes3.len(), 3, "expected all 3 RO links in one run:\n{}", ran3.text);
    let hook_p = tree.path("s/hook.h").display().to_string();
    for rel in ["opt1/a.h", "opt2/b.h", "opt3/c.h"] {
        let cutter_p = tree.path(rel).display().to_string();
        assert!(
            notes3.iter().any(|l| {
                l.contains(&format!("includer {cutter_p} "))
                    && l.contains(&format!("entered: {hook_p}"))
            }),
            "missing {rel} in {notes3:?}"
        );
    }
}

/// WA1 + WA4 chain variants:
/// - (a) non-adjacent RO chain with owned bridge (`opt/outer.h -> s/mid.h -> opt2/inner.h -> s/lib.h`);
/// - (b) mixed implicit RO + explicit `--readonly` on one chain (WA4 on inner, MF1 on outer);
/// - (c) 2-link RO chain causing WP-180 guard-skip taint (`opt/outer.h -> opt2/inner.h -> skip s/lib.h`).
#[test]
fn read_only_cuts_chain_variants_bridge_readonly_and_taint() {
    let lib_pre = "#pragma once\nnamespace old { int f(); }\n";
    let lib_post = "#pragma once\nnamespace fresh { int f(); }\n";
    let outer = "#include \"inner.h\"\n";
    let inner = "#include \"lib.h\"\n";
    let main_pre = "#include \"outer.h\"\nint use() { return old::f(); }\n";
    let main_post = "#include \"outer.h\"\nint use() { return fresh::f(); }\n";
    let pre = [
        ("s/lib.h", lib_pre),
        ("s/main.cpp", main_pre),
        ("opt/outer.h", outer),
        ("opt2/inner.h", inner),
    ];
    let post = [("s/lib.h", lib_post), ("s/main.cpp", main_post)];
    let flags: &[&str] = &["-I{base}/s", "-I{base}/opt", "-I{base}/opt2"];
    let obs: &[(&str, &[&str], &str)] = &[("s/main.cpp", flags, "b")];

    // (a) Non-adjacent RO files with an owned bridge (`opt/outer.h -> s/mid.h -> opt2/inner.h -> s/lib.h`).
    let pre_bridge = [
        ("s/lib.h", lib_pre),
        ("s/mid.h", "#pragma once\n#include \"inner.h\"\n"),
        ("s/main.cpp", main_pre),
        ("opt/outer.h", "#include \"mid.h\"\n"),
        ("opt2/inner.h", inner),
    ];
    let tree = Tree::new("roc-wa1-bridge", &pre_bridge, &post);
    let ran_bridge = run(&tree, old_to_fresh(), tree.files(&[], &[]), &Form::SubjectRoot, obs);
    let notes_bridge = lines_with(&ran_bridge.text, "note: read-only includer");
    assert_eq!(notes_bridge.len(), 2, "{notes_bridge:?}");
    assert!(
        notes_bridge.iter().any(|l| {
            l.contains(&format!("includer {} ", tree.path("opt/outer.h").display()))
                && l.contains(&format!("entered: {}", tree.path("s/mid.h").display()))
        }),
        "{notes_bridge:?}"
    );
    assert!(
        notes_bridge.iter().any(|l| {
            l.contains(&format!("includer {} ", tree.path("opt2/inner.h").display()))
                && l.contains(&format!("entered: {}", tree.path("s/lib.h").display()))
        }),
        "{notes_bridge:?}"
    );
    drop(tree);

    // (b) Mixed implicit RO (`opt/outer.h`) + explicit `--readonly` (`opt2/inner.h`) on one chain.
    let tree = Tree::new("roc-wa1-wa4-mixed", &pre, &post);
    let ran_mixed =
        run(&tree, old_to_fresh(), tree.files(&["opt2/inner.h"], &[]), &Form::SubjectRoot, obs);
    let notes_mixed = lines_with(&ran_mixed.text, "note: read-only includer");
    assert_eq!(notes_mixed.len(), 2, "{notes_mixed:?}");
    let outer_line = notes_mixed
        .iter()
        .find(|l| l.contains(&format!("includer {} ", tree.path("opt/outer.h").display())))
        .expect("outer note");
    let inner_line = notes_mixed
        .iter()
        .find(|l| l.contains(&format!("includer {} ", tree.path("opt2/inner.h").display())))
        .expect("inner note");
    assert!(outer_line.contains("to --owned"), "{outer_line}");
    assert!(
        !inner_line.contains("--owned")
            && inner_line.contains("read-only by your --readonly choice"),
        "{inner_line}"
    );
    drop(tree);

    // (c) 2-link RO chain causing WP-180 guard-skip taint (`s/lib.h` included first from main.cpp,
    //     then skipped inside `opt/outer.h -> opt2/inner.h`): BOTH RO links named in one run.
    let pre_taint = [
        ("s/lib.h", lib_pre),
        (
            "s/main.cpp",
            "#include \"lib.h\"\n#include \"outer.h\"\nint use() { return old::f(); }\n",
        ),
        ("opt/outer.h", outer),
        ("opt2/inner.h", inner),
    ];
    let post_taint = [
        ("s/lib.h", lib_post),
        (
            "s/main.cpp",
            "#include \"lib.h\"\n#include \"outer.h\"\nint use() { return fresh::f(); }\n",
        ),
    ];
    let tree = Tree::new("roc-wa1-2link-taint", &pre_taint, &post_taint);
    let ran_taint = run(&tree, old_to_fresh(), tree.files(&[], &[]), &Form::SubjectRoot, obs);
    assert_eq!(ran_taint.kinds[0].0, VerdictKind::Mismatch, "{}", ran_taint.text);
    let notes_taint = lines_with(&ran_taint.text, "note: read-only includer");
    assert_eq!(
        notes_taint.len(),
        2,
        "expected both RO links for WP-180 taint:\n{}",
        ran_taint.text
    );
    let lib_p = tree.path("s/lib.h").display().to_string();
    for rel in ["opt/outer.h", "opt2/inner.h"] {
        let cutter_p = tree.path(rel).display().to_string();
        assert!(
            notes_taint.iter().any(|l| {
                l.contains(&format!("includer {cutter_p} "))
                    && l.contains(&format!("WP-180 tainted: {lib_p}"))
            }),
            "missing taint cutter {rel} in {notes_taint:?}"
        );
    }
}

/// WA5: include cycle under a read-only file (`opt/dep.h -> s/a.h -> s/b.h -> skip s/a.h`)
/// reports `entered: s/a.h` and NOT false `WP-180 tainted`; when a separate header
/// `s/bit.h` is genuinely WP-180 tainted inside the cycle, `s/bit.h` IS reported under
/// `WP-180 tainted` while `s/a.h` stays under `entered`.
#[test]
fn read_only_cuts_include_cycle_not_false_taint() {
    let lib_pre = "#pragma once\nnamespace old { int f(); }\n";
    let lib_post = "#pragma once\nnamespace fresh { int f(); }\n";
    let flags_opt: &[&str] = &["-I{base}/s", "-I{base}/opt"];

    // (a) WA5: pure include cycle under a read-only cutter -> entered: a.h, NO false taint.
    let alpha_pre =
        "#ifndef A_H\n#define A_H\n#include \"b.h\"\nnamespace old { int fa(); }\n#endif\n";
    let beta_pre =
        "#ifndef B_H\n#define B_H\n#include \"a.h\"\nnamespace old { int fb(); }\n#endif\n";
    let alpha_post =
        "#ifndef A_H\n#define A_H\n#include \"b.h\"\nnamespace fresh { int fa(); }\n#endif\n";
    let beta_post =
        "#ifndef B_H\n#define B_H\n#include \"a.h\"\nnamespace fresh { int fb(); }\n#endif\n";
    let pre_cyc = [
        ("s/a.h", alpha_pre),
        ("s/b.h", beta_pre),
        ("s/main.cpp", "#include \"dep.h\"\nint use() { return old::fa() + old::fb(); }\n"),
        ("opt/dep.h", "#include \"a.h\"\n"),
    ];
    let post_cyc = [
        ("s/a.h", alpha_post),
        ("s/b.h", beta_post),
        ("s/main.cpp", "#include \"dep.h\"\nint use() { return fresh::fa() + fresh::fb(); }\n"),
    ];
    let tree = Tree::new("roc-wa5-cycle", &pre_cyc, &post_cyc);
    let ran = run(
        &tree,
        old_to_fresh(),
        tree.files(&[], &[]),
        &Form::SubjectRoot,
        &[("s/main.cpp", flags_opt, "b")],
    );
    assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch, "{}", ran.text);
    let notes = lines_with(&ran.text, "note: read-only includer");
    assert_eq!(notes.len(), 1, "{}", ran.text);
    assert!(
        notes[0].contains(&format!("includer {} ", tree.path("opt/dep.h").display())),
        "{}",
        notes[0]
    );
    assert!(
        notes[0].contains(&format!("entered: {}", tree.path("s/a.h").display())),
        "{}",
        notes[0]
    );
    assert!(
        !notes[0].contains("WP-180 tainted"),
        "cycle must not be reported as WP-180 taint: {}",
        notes[0]
    );
    drop(tree);

    // (b) WA5 variant: include cycle PLUS separate real WP-180 taint on `s/bit.h`.
    let cycle_b_pre = "#ifndef B_H\n#define B_H\n#include \"a.h\"\n#include \"bit.h\"\nnamespace old { int fb(); }\n#endif\n";
    let cycle_b_post = "#ifndef B_H\n#define B_H\n#include \"a.h\"\n#include \"bit.h\"\nnamespace fresh { int fb(); }\n#endif\n";
    let pre_both = [
        ("s/bit.h", lib_pre),
        ("s/a.h", alpha_pre),
        ("s/b.h", cycle_b_pre),
        (
            "s/main.cpp",
            "#include \"bit.h\"\n#include \"dep.h\"\nint use() { return old::f() + old::fa() + old::fb(); }\n",
        ),
        ("opt/dep.h", "#include \"a.h\"\n"),
    ];
    let post_both = [
        ("s/bit.h", lib_post),
        ("s/a.h", alpha_post),
        ("s/b.h", cycle_b_post),
        (
            "s/main.cpp",
            "#include \"bit.h\"\n#include \"dep.h\"\nint use() { return fresh::f() + fresh::fa() + fresh::fb(); }\n",
        ),
    ];
    let tree = Tree::new("roc-wa5-cycle-and-taint", &pre_both, &post_both);
    let ran = run(
        &tree,
        old_to_fresh(),
        tree.files(&[], &[]),
        &Form::SubjectRoot,
        &[("s/main.cpp", flags_opt, "b")],
    );
    assert_eq!(ran.kinds[0].0, VerdictKind::Mismatch, "{}", ran.text);
    let notes = lines_with(&ran.text, "note: read-only includer");
    assert_eq!(notes.len(), 1, "{}", ran.text);
    assert!(
        notes[0].contains(&format!(
            "entered: {}; WP-180 tainted: {})",
            tree.path("s/a.h").display(),
            tree.path("s/bit.h").display()
        )),
        "{}",
        notes[0]
    );
}

/// Preprocessor include forms promoted to permanent non-zz tests:
/// `#include MACRO`, `#include_next`, `-include`, and `#pragma once` reached two ways.
#[test]
fn read_only_cuts_preprocessor_forms() {
    let lib_pre = "#pragma once\nnamespace old { int f(); }\n";
    let lib_post = "#pragma once\nnamespace fresh { int f(); }\n";
    let flags_opt: &[&str] = &["-I{base}/s", "-I{base}/opt"];
    let check_entered = |name: &str,
                         pre: &[(&str, &str)],
                         post: &[(&str, &str)],
                         flags: &[&str],
                         cutter: &str,
                         entered: &str| {
        let tree = Tree::new(name, pre, post);
        let ran = run(
            &tree,
            old_to_fresh(),
            tree.files(&[], &[]),
            &Form::SubjectRoot,
            &[("s/main.cpp", flags, "b")],
        );
        let notes = lines_with(&ran.text, "note: read-only includer");
        assert_eq!(notes.len(), 1, "{name}:\n{}", ran.text);
        assert!(
            notes[0].contains(&format!("includer {} ", tree.path(cutter).display())),
            "{name}: {}",
            notes[0]
        );
        assert!(
            notes[0].contains(&format!("entered: {})", tree.path(entered).display())),
            "{name}: {}",
            notes[0]
        );
        assert!(!notes[0].contains("tainted"), "{name}: {}", notes[0]);
    };

    let main_pre = "#include \"dep.h\"\nint use() { return old::f(); }\n";
    let main_post = "#include \"dep.h\"\nint use() { return fresh::f(); }\n";
    check_entered(
        "roc-macro-inc",
        &[
            ("s/lib.h", lib_pre),
            ("s/main.cpp", main_pre),
            ("opt/dep.h", "#define DEP_TARGET \"lib.h\"\n#include DEP_TARGET\n"),
        ],
        &[("s/lib.h", lib_post), ("s/main.cpp", main_post)],
        flags_opt,
        "opt/dep.h",
        "s/lib.h",
    );
    check_entered(
        "roc-inc-next",
        &[
            ("s/lib.h", lib_pre),
            ("s/main.cpp", "#include <lib.h>\nint use() { return old::f(); }\n"),
            ("opt/lib.h", "#include_next <lib.h>\n"),
        ],
        &[
            ("s/lib.h", lib_post),
            ("s/main.cpp", "#include <lib.h>\nint use() { return fresh::f(); }\n"),
        ],
        &["-I{base}/opt", "-I{base}/s"],
        "opt/lib.h",
        "s/lib.h",
    );
    check_entered(
        "roc-cmdline-inc",
        &[
            ("s/lib.h", lib_pre),
            ("s/main.cpp", "int use() { return old::f(); }\n"),
            ("opt/pre.h", "#include \"lib.h\"\n"),
        ],
        &[("s/lib.h", lib_post), ("s/main.cpp", "int use() { return fresh::f(); }\n")],
        &["-I{base}/s", "-include", "{base}/opt/pre.h"],
        "opt/pre.h",
        "s/lib.h",
    );
    check_entered(
        "roc-pragma-once",
        &[
            ("s/lib.h", lib_pre),
            ("s/hook.h", "#pragma once\n#include \"lib.h\"\n"),
            (
                "s/main.cpp",
                "#include \"dep.h\"\n#include \"hook.h\"\nint use() { return old::f(); }\n",
            ),
            ("opt/dep.h", "#include \"lib.h\"\n"),
        ],
        &[
            ("s/lib.h", lib_post),
            (
                "s/main.cpp",
                "#include \"dep.h\"\n#include \"hook.h\"\nint use() { return fresh::f(); }\n",
            ),
        ],
        flags_opt,
        "opt/dep.h",
        "s/lib.h",
    );
}

/// WA2 + SF2 (`N6`, `Q3b`, `Q3`): producer caps (16 cutters + `cuts_more`, 16
/// entered files + `entered_more`), exact `"N more"` reporting in text and JSON,
/// and order-independent folding across observers `[m1, m2, m3]` vs `[m3, m2, m1]`.
#[test]
fn read_only_cuts_caps_and_order_independence() {
    use std::fmt::Write as _;

    let flags_opt: &[&str] = &["-I{base}/s", "-I{base}/opt"];
    let mut files: Vec<(String, String)> = Vec::new();
    let mut posts: Vec<(String, String)> = Vec::new();
    let mut big = String::new();
    let mut uses = String::new();
    let mut uses_post = String::new();
    for i in 0..20 {
        files.push((
            format!("s/h{i:02}.h"),
            format!("#pragma once\nnamespace old {{ int f{i:02}(); }}\n"),
        ));
        posts.push((
            format!("s/h{i:02}.h"),
            format!("#pragma once\nnamespace fresh {{ int f{i:02}(); }}\n"),
        ));
        let _ = writeln!(big, "#include \"h{i:02}.h\"");
        let _ = write!(uses, " + old::f{i:02}()");
        let _ = write!(uses_post, " + fresh::f{i:02}()");
    }
    let mut many = String::new();
    let mut u17 = String::new();
    let mut u17_post = String::new();
    for i in 0..17 {
        files.push((format!("opt/c{i:02}.h"), format!("#include \"h{i:02}.h\"\n")));
        let _ = writeln!(many, "#include \"c{i:02}.h\"");
        let _ = write!(u17, " + old::f{i:02}()");
        let _ = write!(u17_post, " + fresh::f{i:02}()");
    }
    files.push(("opt/big.h".to_owned(), big));
    // m1: 17 distinct cutters -> 16 recorded + cuts_more=1 (kills Q3b).
    files.push(("s/m1.cpp".into(), format!("{many}int use() {{ return 0{u17}; }}\n")));
    posts.push(("s/m1.cpp".into(), format!("{many}int use() {{ return 0{u17_post}; }}\n")));
    // m2: big.h enters 20 owned headers -> 16 recorded + entered_more=4 (kills N6).
    files.push((
        "s/m2.cpp".into(),
        format!("#include \"big.h\"\nint use() {{ return 0{uses}; }}\n"),
    ));
    posts.push((
        "s/m2.cpp".into(),
        format!("#include \"big.h\"\nint use() {{ return 0{uses_post}; }}\n"),
    ));
    // m3: big.h only touches h00.h (entered_more=0) -> folding with m2 kills Q3 (last-wins).
    files
        .push(("s/m3.cpp".into(), "#include \"big.h\"\nint use() { return old::f00(); }\n".into()));
    posts.push((
        "s/m3.cpp".into(),
        "#include \"big.h\"\nint use() { return fresh::f00(); }\n".into(),
    ));

    let pre: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let post: Vec<(&str, &str)> = posts.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let fwd_obs: &[(&str, &[&str], &str)] =
        &[("s/m1.cpp", flags_opt, "b"), ("s/m2.cpp", flags_opt, "b"), ("s/m3.cpp", flags_opt, "b")];
    let rev_obs: &[(&str, &[&str], &str)] =
        &[("s/m3.cpp", flags_opt, "b"), ("s/m2.cpp", flags_opt, "b"), ("s/m1.cpp", flags_opt, "b")];
    let tree_fwd = Tree::new("roc-caps-fwd", &pre, &post);
    let ran_fwd =
        run(&tree_fwd, old_to_fresh(), tree_fwd.files(&[], &[]), &Form::SubjectRoot, fwd_obs);
    let base_fwd = tree_fwd.path("").display().to_string();
    drop(tree_fwd);
    let tree_rev = Tree::new("roc-caps-rev", &pre, &post);
    let ran_rev =
        run(&tree_rev, old_to_fresh(), tree_rev.files(&[], &[]), &Form::SubjectRoot, rev_obs);
    let base_rev = tree_rev.path("").display().to_string();
    drop(tree_rev);

    let norm = |j: &str, base: &str| {
        let at = j.find("\"read_only_cuts\":").map_or("", |i| &j[i..]);
        at.replace(base, "<B>/")
            .replace("\"first\":\"<B>/s/m1.cpp\"", "\"first\":M")
            .replace("\"first\":\"<B>/s/m2.cpp\"", "\"first\":M")
            .replace("\"first\":\"<B>/s/m3.cpp\"", "\"first\":M")
    };
    let json_fwd = norm(&ran_fwd.json, &base_fwd);
    let json_rev = norm(&ran_rev.json, &base_rev);
    assert_eq!(
        json_fwd, json_rev,
        "folded read_only_cuts JSON must be identical across plan orders"
    );
    assert!(json_fwd.contains("c15.h"), "{json_fwd}");
    assert!(!json_fwd.contains("c16.h"), "17th cutter must be capped at shard cap: {json_fwd}");
    assert!(
        json_fwd.contains("\"cuts_more\":1"),
        "omitted 17th cutter must be counted in cuts_more: {json_fwd}"
    );
    assert!(
        json_fwd.contains("\"entered_more\":4"),
        "entered_more must be numeric count 4: {json_fwd}"
    );
    let notes_fwd = lines_with(&ran_fwd.text, "note: read-only includer");
    let big_note = notes_fwd.iter().find(|l| l.contains("opt/big.h")).expect("big.h note");
    // m2 omitted 4 of its 20 files, so the fold gives a bound (`spec/verify.md` §9.4 "Folded
    // counts"): max(16, 16 + 4) - 4.
    assert!(big_note.contains("at least 16 more)"), "expected a bound on big.h: {big_note}");
    assert!(!big_note.contains("+12+ more"), "must not print +12+ more: {big_note}");
    assert_eq!(
        notes_fwd.last().copied(),
        Some("note: read-only includer: 1 more (see the report)"),
        "text must report cuts_more=1 via N more line:\n{}",
        ran_fwd.text
    );
}

/// `opt/big.h` (read-only) includes, for observer `mK` (`-DSET_mK`), the owned
/// headers `s/hNN.h` of its range; each observer calls what it includes.
/// Returns the run's notes for `big.h` and the report JSON.
fn plus_n_run(
    name: &str,
    sets: &[(&str, std::ops::Range<usize>)],
) -> (case_scratch::Scratch, Vec<String>, String) {
    use std::fmt::Write as _;
    let top = sets.iter().map(|(_, r)| r.end).max().unwrap_or(0);
    let mut files: Vec<(String, String)> = Vec::new();
    let mut posts: Vec<(String, String)> = Vec::new();
    for i in 0..top {
        files.push((
            format!("s/h{i:02}.h"),
            format!("#pragma once\nnamespace old {{ int f{i:02}(); }}\n"),
        ));
        posts.push((
            format!("s/h{i:02}.h"),
            format!("#pragma once\nnamespace fresh {{ int f{i:02}(); }}\n"),
        ));
    }
    let mut big = String::new();
    for (k, (m, r)) in sets.iter().enumerate() {
        let _ = writeln!(big, "#{}if defined(SET_{m})", if k == 0 { "" } else { "el" });
        for i in r.clone() {
            let _ = writeln!(big, "#include \"h{i:02}.h\"");
        }
    }
    big.push_str("#endif\n");
    files.push(("opt/big.h".into(), big));
    let calls = |r: std::ops::Range<usize>, ns: &str| -> String {
        r.fold(String::new(), |mut acc, i| {
            let _ = write!(acc, " + {ns}::f{i:02}()");
            acc
        })
    };
    for (m, r) in sets {
        let body =
            |ns| format!("#include \"big.h\"\nint use() {{ return 0{}; }}\n", calls(r.clone(), ns));
        files.push((format!("s/{m}.cpp"), body("old")));
        posts.push((format!("s/{m}.cpp"), body("fresh")));
    }
    let pre: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let post: Vec<(&str, &str)> = posts.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let flags: Vec<Vec<String>> = sets
        .iter()
        .map(|(m, _)| {
            vec!["-I{base}/s".to_owned(), "-I{base}/opt".to_owned(), format!("-DSET_{m}")]
        })
        .collect();
    let flag_refs: Vec<Vec<&str>> =
        flags.iter().map(|f| f.iter().map(String::as_str).collect()).collect();
    let mains: Vec<String> = sets.iter().map(|(m, _)| format!("s/{m}.cpp")).collect();
    let observers: Vec<(&str, &[&str], &str)> =
        mains.iter().zip(&flag_refs).map(|(m, f)| (m.as_str(), f.as_slice(), "b")).collect();
    let t = Tree::new(name, &pre, &post);
    let ran = run(&t, old_to_fresh(), t.files(&[], &[]), &Form::SubjectRoot, &observers);
    for (kind, reason) in &ran.kinds {
        assert_eq!(*kind, VerdictKind::Mismatch, "{reason}\n{}", ran.text);
    }
    let big_path = t.path("opt/big.h").display().to_string();
    let notes: Vec<String> = lines_with(&ran.text, "note: read-only includer")
        .into_iter()
        .filter(|l| l.contains(&format!("includer {big_path} ")))
        .map(str::to_owned)
        .collect();
    assert_eq!(notes.len(), 1, "{}", ran.text);
    // Only the scratch outlives the run; the next fixture needs the constructor lock.
    (t.base, notes, ran.json)
}

/// PR #69 re-check b SF1 (`zzb_plus_n_more_exact_across_observers`): the
/// `+N more` of a cutter's `entered` list folded across observers whose
/// lists were capped is a lower bound, `at least max(u, 16 + m) - 4` (`u`
/// the union of the kept lists, `m` the greatest `entered_more`); exact
/// `+N more` only when no observer dropped a file (`spec/verify.md` §9.4,
/// "Folded counts"). The true counts are in each case's comment.
#[test]
fn read_only_cuts_plus_n_more_is_a_bound_across_capped_observers() {
    // The reviewer's case: m1 enters h00..h16 (keeps 16, omits h16), m2 enters h16..h19, which
    // lists the file m1 omitted. 20 distinct files, 16 not shown; `+17 more` was wrong.
    let (_scratch, n, j) = plus_n_run("roc-plusn-2", &[("m1", 0..17), ("m2", 16..20)]);
    assert!(n[0].contains("h03.h, at least 16 more)"), "{}", n[0]);
    assert!(j.contains(r#""entered_more":1,"#), "{j}");

    // Three observers, one capped: union h00..h21 (22), true 22: at least 18.
    let (_scratch, n, _) =
        plus_n_run("roc-plusn-3", &[("m1", 0..17), ("m2", 16..20), ("m3", 18..22)]);
    assert!(n[0].contains("h03.h, at least 18 more)"), "{}", n[0]);

    // One observer, no cap: exact.
    let (_scratch, n, j) = plus_n_run("roc-plusn-1", &[("m1", 0..10)]);
    assert!(n[0].contains("h03.h, +6 more)"), "{}", n[0]);
    assert!(j.contains(r#""entered_more":0,"#), "{j}");

    // One observer, capped: 17 files; the bound 16 + 1 - 4 = 13 is reached.
    let (_scratch, n, _) = plus_n_run("roc-plusn-1c", &[("m1", 0..17)]);
    assert!(n[0].contains("h03.h, at least 13 more)"), "{}", n[0]);

    // Two observers, neither capped, lists overlapping: union 15, exact.
    let (_scratch, n, _) = plus_n_run("roc-plusn-2u", &[("m1", 0..10), ("m2", 5..15)]);
    assert!(n[0].contains("h03.h, +11 more)"), "{}", n[0]);
    assert!(!n[0].contains("at least"), "{}", n[0]);

    // All observers capped: m1 keeps h00..h15 (omits 1), m2 keeps h03..h18 (omits 4). Union
    // 19, max(19, 16 + 4) - 4 = 16; true 23 files, 19 not shown.
    let (_scratch, n, j) = plus_n_run("roc-plusn-all", &[("m1", 0..17), ("m2", 3..23)]);
    assert!(n[0].contains("h03.h, at least 16 more)"), "{}", n[0]);
    assert!(j.contains(r#""entered_more":4,"#), "{j}");
}

/// PR #69 re-check b SF2 (kills B3, the taint-cutter closure made a no-op;
/// `zzb_propagated_taint_two_cutters`): `s/lib.h` (owned) is included by
/// `main.cpp`, then guard-skipped inside `opt/outer.h -> opt2/inner.h`;
/// `s/lib.h` includes `s/sub.h`, tainted by propagation. Both read-only
/// links name both files.
#[test]
fn read_only_cuts_propagated_taint_names_every_cutter() {
    let lib = "#pragma once\n#include \"sub.h\"\nnamespace old { int f(); }\n";
    let libq = "#pragma once\n#include \"sub.h\"\nnamespace fresh { int f(); }\n";
    let sub = "#pragma once\nnamespace old { int g(); }\n";
    let subq = "#pragma once\nnamespace fresh { int g(); }\n";
    let main_of = |ns: &str| {
        format!(
            "#include \"lib.h\"\n#include \"outer.h\"\nint use() {{ return {ns}::f() + {ns}::g(); }}\n"
        )
    };
    let (mp, mq) = (main_of("old"), main_of("fresh"));
    let pre = [
        ("s/lib.h", lib),
        ("s/sub.h", sub),
        ("s/main.cpp", mp.as_str()),
        ("opt/outer.h", "#include \"inner.h\"\n"),
        ("opt2/inner.h", "#include \"lib.h\"\n"),
    ];
    let post = [("s/lib.h", libq), ("s/sub.h", subq), ("s/main.cpp", mq.as_str())];
    let flags: &[&str] = &["-I{base}/s", "-I{base}/opt", "-I{base}/opt2"];
    let t = Tree::new("roc-proptaint", &pre, &post);
    let ran = run(
        &t,
        old_to_fresh(),
        t.files(&[], &[]),
        &Form::SubjectRoot,
        &[("s/main.cpp", flags, "b")],
    );
    let n = lines_with(&ran.text, "note: read-only includer");
    assert_eq!(n.len(), 2, "{}", ran.text);
    let tainted = format!(
        "WP-180 tainted: {}, {})",
        t.path("s/lib.h").display(),
        t.path("s/sub.h").display()
    );
    for r in ["opt/outer.h", "opt2/inner.h"] {
        let at = format!("includer {} ", t.path(r).display());
        let l = n.iter().find(|l| l.contains(&at)).unwrap_or_else(|| panic!("{r}: {n:#?}"));
        assert!(l.contains(&tainted), "{l}");
    }
}

/// PR #69 re-check b SF2 (kills B7, the cut-site memo keyed per file instead
/// of per `(file, include_loc)`; `zzb_unguarded_twice_two_cutters`): an
/// unguarded owned header entered twice, through two different read-only
/// files: both name it as entered.
#[test]
fn read_only_cuts_unguarded_header_through_two_cutters() {
    let x = "namespace old { int f(); }\n";
    let xq = "namespace fresh { int f(); }\n";
    let main_of = |ns: &str| {
        format!("#include \"a.h\"\n#include \"b.h\"\nint use() {{ return {ns}::f(); }}\n")
    };
    let (mp, mq) = (main_of("old"), main_of("fresh"));
    let pre = [
        ("s/x.h", x),
        ("s/main.cpp", mp.as_str()),
        ("opt/a.h", "#include \"x.h\"\n"),
        ("opt2/b.h", "#include \"x.h\"\n"),
    ];
    let post = [("s/x.h", xq), ("s/main.cpp", mq.as_str())];
    let flags: &[&str] = &["-I{base}/s", "-I{base}/opt", "-I{base}/opt2"];
    let t = Tree::new("roc-twice", &pre, &post);
    let ran = run(
        &t,
        old_to_fresh(),
        t.files(&[], &[]),
        &Form::SubjectRoot,
        &[("s/main.cpp", flags, "b")],
    );
    let n = lines_with(&ran.text, "note: read-only includer");
    assert_eq!(n.len(), 2, "{}", ran.text);
    let entered = format!("entered: {})", t.path("s/x.h").display());
    for r in ["opt/a.h", "opt2/b.h"] {
        let at = format!("includer {} ", t.path(r).display());
        assert!(n.iter().any(|l| l.contains(&at) && l.contains(&entered)), "{r}: {n:#?}");
    }
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
