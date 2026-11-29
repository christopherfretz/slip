//! The declared writer over real sources (WP-197, `spec/migrate.md` §8; 09
//! §17.4 "M4-V1"): per observer the raw facts (`slip_refactor::relocate`),
//! the fold, the names and the writer's lines; the lines read back through
//! `slip declare`'s reader (`declare.rs`) over the pre- and post-images'
//! records; and the run's `slip verify` (the map task, the verify task and
//! the run's report) with the `Declared` the writer means.
//!
//! Throughout: `relocate legacy => :: acme`; files under `dep/` are
//! read-only, the rest of the subject owned. Each test gives the lines
//! written for its basis literally.

mod common;

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use slip_cli::image::{Image, RootMap, Side};
use slip_cli::ownership_fold::OwnershipFolder;
use slip_cli::verify_job::{Params, verify};
use slip_cli::worker::MapTask;
use slip_digest::records::{Facts as RecordFacts, Record};
use slip_digest::{ReadOnly, ReadOnlyFiles};
use slip_exec::store::{Access, Store};
use slip_exec::worker::{Job, Task};
use slip_kiln::ParseOptions;
use slip_model::declared::Declared;
use slip_model::formats::content_id;
use slip_model::keys::RuleTable;
use slip_model::migrate::{MigrateRule, Policy};
use slip_model::transform::Ownership;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Shard};
use slip_reduce::Shards;
use slip_reduce::declare_writer::{
    Basis, Collisions, Declaration, DeclaredLines, EntityNames, EntityRef, WriteError,
    entity_names, write,
};
use slip_reduce::fold::{FoldOptions, FoldOutput, fold};
use slip_refactor::relocate::{extract_facts, publish_facts};
use slip_verify::run::{Header, MapShard, Report, RunVerdict};

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

fn bytes(p: &Path) -> Vec<u8> {
    p.to_str().unwrap().as_bytes().to_vec()
}

fn write_file(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

struct ShardList {
    items: Vec<(Digest, Vec<u8>)>,
}

impl Shards for ShardList {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.items[index].1.clone()))
    }
    fn len(&self) -> usize {
        self.items.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.items[index].0
    }
}

/// A subject tree `s/`, a post tree `post-tree/`, a store, the observers,
/// and the facts' shards and blobs, in a directory removed on drop.
struct Run {
    base: PathBuf,
    subject: PathBuf,
    post: PathBuf,
    store: Store,
    observers: Vec<Observer>,
    files: Ownership,
    shards: ShardList,
    blobs: BTreeMap<Digest, Vec<u8>>,
    sources: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

impl Run {
    /// `pre` in both trees, `post` over the post tree; `dep/` read-only; the
    /// observers' main files and flags.
    fn new(
        name: &str,
        pre: &[(&str, &str)],
        post: &[(&str, &str)],
        observers: &[(&str, &[&str])],
    ) -> Run {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let base = common::work_root().join(format!("wp197-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let base = std::fs::canonicalize(&base).unwrap();
        let subject = base.join("s");
        let post_dir = base.join("post-tree");
        std::fs::create_dir_all(&subject).unwrap();
        std::fs::create_dir_all(&post_dir).unwrap();
        let mut sources = BTreeMap::new();
        for (rel, text) in pre {
            write_file(&subject.join(rel), text);
            write_file(&post_dir.join(rel), text);
            sources.insert(bytes(&subject.join(rel)), text.as_bytes().to_vec());
        }
        for (rel, text) in post {
            write_file(&post_dir.join(rel), text);
        }
        let store = Store::open(&base.join("store"), Access::Shared).unwrap();
        let files = Ownership {
            owned: vec![bytes(&subject)],
            readonly: vec![bytes(&subject.join("dep"))],
            rebuilt: Vec::new(),
        };
        let mut run = Run {
            base,
            subject,
            post: post_dir,
            store,
            observers: Vec::new(),
            files,
            shards: ShardList { items: Vec::new() },
            blobs: BTreeMap::new(),
            sources,
        };
        for (main, flags) in observers {
            let o = run.observer_of(main, flags);
            run.facts_of(&o);
            run.observers.push(o);
        }
        run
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

    /// The observer's raw facts, published, and its facts shard.
    fn facts_of(&mut self, o: &Observer) {
        let r = rule();
        let own = self.files.clone();
        let obs = o.clone();
        let (mut shard, facts) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                slip_kiln::parse_observer_with(&obs, Phase::Map, 1, opts, |unit| {
                    let subject_path =
                        |f| -> Vec<u8> { unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec) };
                    extract_facts(unit, &r, &own, &subject_path)
                })
            })
            .unwrap()
            .join()
            .unwrap()
            .expect("parse");
        let facts = facts.expect("a unit").expect("extract_facts");
        shard.facts = Some(publish_facts(&facts, &mut self.blobs).expect("publish"));
        self.shards.items.push((o.id, shard.to_bytes()));
    }

    fn fold_with(&self, policy: &str) -> FoldOutput {
        self.fold_opts(policy, Vec::new(), Vec::new())
    }

    /// The fold with `policy`, `pins` (stay-set keys) and extra rules.
    fn fold_opts(
        &self,
        policy: &str,
        mut pins: Vec<Digest>,
        rules: Vec<Box<dyn slip_reduce::fold::FoldRule>>,
    ) -> FoldOutput {
        let mut opts = FoldOptions::new(rule());
        opts.policy = Policy::parse(policy).unwrap();
        pins.sort();
        opts.pins = pins;
        opts.rules = rules;
        fold(&self.shards, &self.blobs, &self.sources, &mut opts).expect("fold")
    }

    /// The key of the one entity or resident whose fact name is `name`
    /// (program-wide or local, raw key).
    fn key(&self, name: &str) -> Digest {
        let n = self.names();
        let mut found: Vec<Digest> = n
            .entities
            .iter()
            .chain(n.residents.iter())
            .chain(n.local.iter().map(|((k, _), v)| (k, v)))
            .chain(n.local_residents.iter().map(|((k, _), v)| (k, v)))
            .filter(|(_, v)| v.name == name)
            .map(|(k, _)| *k)
            .collect();
        found.sort();
        found.dedup();
        assert_eq!(found.len(), 1, "{name}: {n:?}");
        found[0]
    }

    fn path(&self, rel: &str) -> Vec<u8> {
        bytes(&self.subject.join(rel))
    }

    fn names(&self) -> EntityNames {
        entity_names(&self.shards, &self.blobs).expect("names")
    }

    fn lines(
        &self,
        out: &FoldOutput,
        collisions: Collisions<'_>,
    ) -> Result<DeclaredLines, WriteError> {
        write(Basis::of(out), &self.names(), &self.files, collisions)
    }

    fn image(&self) -> Image {
        Image::new(vec![RootMap { subject: bytes(&self.subject), post: bytes(&self.post) }])
            .unwrap()
    }

    /// Records of `side` of every observer, under `rules` (with the run's
    /// files and existing lists when there are rules), deduplicated as
    /// `slip declare` merges them; and with `facts`, the pre-images' facts.
    fn records(
        &self,
        side: Side,
        rules: &RuleTable,
        existing: (&[Digest], &[slip_model::declared::ExistingLocal]),
        facts: Option<&mut RecordFacts>,
    ) -> Vec<Record> {
        let image = self.image();
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        let mut all_facts = RecordFacts::default();
        for o in &self.observers {
            let files = self.files.clone();
            let rules = rules.clone();
            let (ex, exl) = (existing.0.to_vec(), existing.1.to_vec());
            let want_facts = facts.is_some();
            let walk = move |input: &slip_digest::Input<'_>| {
                let ro = ReadOnlyFiles::new(Some(&files), input.sm, input.subject_path);
                let records = if rules.rules().is_empty() {
                    slip_digest::records::records(input, &rules, ReadOnly::EVERY_FILE, &[], &[])
                } else {
                    slip_digest::records::records(input, &rules, ReadOnly::files(&ro), &ex, &exl)
                };
                let f =
                    want_facts.then(|| slip_digest::records::facts(input, ReadOnly::files(&ro)));
                records.map(|r| (r, f))
            };
            let (_, got) = image.parse(o, side, Phase::Map, 0, walk).expect("parse");
            let (records, f) = got.expect("parsed").expect("records");
            for r in records {
                if seen.insert(r.clone()) {
                    out.push(r);
                }
            }
            if let Some(f) = f {
                all_facts.merge(f);
            }
        }
        if let Some(facts) = facts {
            *facts = all_facts;
        }
        out
    }

    /// The lines read back as `slip declare` reads them (`spec/verify.md`
    /// §2.3, `spec/exec.md` §8.8), with the run's files.
    fn read_back(&self, text: &str) -> Result<Declared, String> {
        use slip_cli::declare::{finish, needs, read, resolve_with};
        let lines = read(text).map_err(|e| e.to_string())?;
        let none = RuleTable::empty();
        let mut facts = RecordFacts::default();
        let pre = self.records(Side::Pre, &none, (&[], &[]), Some(&mut facts));
        let post = if needs(&lines).post {
            self.records(Side::Post, &none, (&[], &[]), None)
        } else {
            Vec::new()
        };
        let resolved = resolve_with(&lines, &pre, &post, &facts).map_err(|e| e.to_string())?;
        let mapped = self.records(
            Side::Post,
            &resolved.rules,
            (&resolved.existing, &resolved.existing_local),
            None,
        );
        let d = finish(&lines, resolved, &mapped).map_err(|e| e.to_string())?;
        Ok(d.with_files(Some(self.files.clone())))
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
        }
    }

    /// The run's `slip verify` with `declared`: one line per observer (its
    /// main file, verdict, findings, rule use) and one for the run.
    fn verify(&self, declared: &Declared) -> (String, RunVerdict) {
        let declared_id = content_id(&declared.to_bytes()).unwrap();
        let params = Params {
            pre: 0,
            declared: declared.clone(),
            declared_id,
            image: self.image(),
            limit: 64,
            locate: 16,
        };
        let header = Header {
            plan: Digest([7; 32]),
            round: 1,
            declared: params.declared_id,
            rules: params.declared.rules_id(),
            image: vec![(bytes(&self.subject), bytes(&self.post))],
            limit: params.limit as u64,
            locate: params.locate as u64,
            plan_observers: self.observers.len() as u64,
            run: b"runs/0001.run".to_vec(),
        };
        let mut report = Report::new(header, &params.declared);
        let mut folder = report.has_rules().then(|| OwnershipFolder::new(&self.store));
        let mut summary = String::new();
        let mut mains = Vec::new();
        for (pos, o) in self.observers.iter().enumerate() {
            let map_job = self.job(o, Phase::Map, 0);
            let map = MapTask::new().run(&map_job).unwrap();
            self.store.publish_shard(&map_job.plan, Phase::Map, 0, &o.id, &map.to_bytes()).unwrap();
            let v = verify(&self.store, &self.job(o, Phase::Verify, 1), &params).unwrap();
            v.validate().unwrap();
            let verdict = v.verdict.as_ref().expect("a verdict");
            let main = String::from_utf8_lossy(&o.main.path);
            let main = main.rsplit('/').next().unwrap().to_owned();
            let mut line = format!("{main}: {:?}", verdict.kind);
            for f in &verdict.findings {
                let _ = write!(line, " [{:?} {}]", f.kind, f.name);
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
            let stored =
                self.store.read_shard(&Digest([7; 32]), Phase::Map, 0, &o.id).unwrap().unwrap();
            let shard = Shard::from_bytes(&stored).unwrap();
            let map =
                MapShard::Read { status: shard.outcome.status, id: content_id(&stored).unwrap() };
            if let Some(f) = folder.as_mut() {
                f.add_observer(&mut report, pos as u64, &o.id, &o.main.path, Some(&v), Some(map))
                    .unwrap();
            } else {
                report.add_at(pos as u64, &o.id, &o.main.path, Some(&v), Some(map));
            }
            mains.push(o.main.path.clone());
        }
        if let Some(f) = folder {
            f.finish(&mut report, params.limit, &|pos| {
                mains.get(pos as usize).cloned().unwrap_or_default()
            })
            .unwrap();
        }
        let verdict = report.verdict();
        let _ = writeln!(
            summary,
            "run: {verdict:?} stale {} unused {}",
            report.stale().len(),
            report.unused().len()
        );
        eprintln!("--- verify\n{summary}");
        (summary, verdict)
    }

    /// The writer's lines for the fold of `policy`, checked to read back to
    /// the `Declared` the writer means (`declared-lines-round-trip`).
    fn written(&self, policy: &str, collisions: Collisions<'_>) -> (FoldOutput, DeclaredLines) {
        let out = self.fold_with(policy);
        let lines = self.lines(&out, collisions).unwrap_or_else(|e| panic!("{e}"));
        let back = self.read_back(&lines.text).unwrap_or_else(|e| panic!("{}\n{e}", lines.text));
        assert_eq!(back, lines.declared, "{}", lines.text);
        eprintln!("--- lines\n{}", lines.text);
        (out, lines)
    }
}

/// The text without its first line (the basis's digest).
fn body(text: &str) -> String {
    let mut lines = text.lines();
    assert!(lines.next().unwrap().starts_with("# slip declare lines of the migration basis "));
    lines.flat_map(|l| [l, "\n"]).collect()
}

/// `lines.declared` with `kept` replaced.
fn with_kept(lines: &DeclaredLines, kept: Vec<Digest>) -> Declared {
    lines.declared.clone().with_kept(kept).unwrap()
}

// ===========================================================================
// Reviewer probes (WP-197 review). Each prints a block; none asserts.

struct Pr<'a> {
    name: &'a str,
    pre: &'a [(&'a str, &'a str)],
    post: &'a [(&'a str, &'a str)],
    obs: &'a [&'a str],
    policy: &'a str,
    pins: &'a [&'a str],
    checked: bool,
    pin_local: &'a [(&'a str, &'a str)],
}

fn short(p: &[u8]) -> String {
    let s = String::from_utf8_lossy(p);
    s.rsplit("/s/").next().unwrap_or(&s).to_owned()
}

fn probe(p: &Pr<'_>) -> String {
    let split: Vec<(&str, Vec<&str>)> = p
        .obs
        .iter()
        .map(|m| {
            let mut it = m.split('|');
            (it.next().unwrap(), it.collect())
        })
        .collect();
    let observers: Vec<(&str, &[&str])> = split.iter().map(|(m, f)| (*m, f.as_slice())).collect();
    let run = Run::new(p.name, p.pre, p.post, &observers);
    let mut o = format!("\n==== {}\n", p.name);
    let names = match entity_names(&run.shards, &run.blobs) {
        Ok(n) => n,
        Err(e) => {
            let _ = writeln!(o, "names: ERR {e}");
            return o;
        }
    };
    for (k, n) in &names.entities {
        let _ = writeln!(o, "  ent {} [{}] {}", &format!("{k}")[..8], n.kind.name(), n.name);
    }
    for ((k, f), n) in &names.local {
        let _ = writeln!(o, "  loc {} [{}] {} @{}", &format!("{k}")[..8], n.kind.name(), n.name, short(f));
    }
    for (k, n) in &names.residents {
        let _ = writeln!(o, "  res {} [{}] {}", &format!("{k}")[..8], n.kind.name(), n.name);
    }
    for ((k, f), n) in &names.local_residents {
        let _ = writeln!(o, "  lres {} [{}] {} @{}", &format!("{k}")[..8], n.kind.name(), n.name, short(f));
    }
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse(p.policy).unwrap();
    opts.pins = p.pins.iter().map(|n| run.key(n)).collect();
    for (n, f) in p.pin_local {
        opts.pins.push(slip_model::migrate::local_unit_key(&run.key(n), &run.path(f)));
    }
    opts.pins.sort();
    let out = match fold(&run.shards, &run.blobs, &run.sources, &mut opts) {
        Ok(x) => x,
        Err(e) => {
            let _ = writeln!(o, "fold: ERR {e}");
            return o;
        }
    };
    for e in &out.stay_set.entries {
        let _ = writeln!(o, "  stay {} {:?}", &format!("{}", e.key)[..8], e.reasons);
    }
    let col = if p.checked { Collisions::Checked(&[]) } else { Collisions::NotChecked };
    let lines = match write(Basis::of(&out), &names, &run.files, col) {
        Ok(l) => l,
        Err(e) => {
            let _ = writeln!(o, "writer: ERR {e}");
            return o;
        }
    };
    let _ = write!(o, "--lines\n{}", body(&lines.text));
    for e in lines.declared.existing_local() {
        let _ = writeln!(o, "  existing_local {} @{}", &format!("{}", e.key)[..8], short(&e.file));
    }
    match run.read_back(&lines.text) {
        Ok(d) if d == lines.declared => {
            let _ = writeln!(o, "readback: EQUAL");
        }
        Ok(d) => {
            let _ = writeln!(o, "readback: DIFFERENT {d:?}\n  writer {:?}", lines.declared);
        }
        Err(e) => {
            let _ = writeln!(o, "readback: ERR {e}");
        }
    }
    // declared_as over every name
    for (k, n) in &names.entities {
        let d = lines.declared_as(EntityRef::Key(*k)).map(|d| (d.declaration, d.line));
        let _ = writeln!(o, "  as {} -> {d:?}", n.name);
    }
    for ((k, f), n) in &names.local {
        let d = lines.declared_as(EntityRef::Local { key: *k, file: f }).map(|d| (d.declaration, d.line));
        let _ = writeln!(o, "  as local {} @{} -> {d:?}", n.name, short(f));
    }
    let (summary, _) = run.verify(&lines.declared);
    let _ = write!(o, "--verify\n{summary}");
    if !lines.declared.kept().is_empty() {
        let (s2, _) = run.verify(&with_kept(&lines, vec![]));
        let _ = writeln!(o, "--verify without kept: {}", s2.lines().last().unwrap_or(""));
        let _ = write!(o, "{s2}");
    }
    o
}

fn show(p: &Pr<'_>) {
    let s = probe(p);
    eprintln!("ZZOUT{s}");
}

// ---- Q1 ------------------------------------------------------------------

#[test]
fn zz_q1_s1_function_owned_in_one_observer() {
    show(&Pr {
        name: "q1a",
        pre: &[
            ("dep/dep.h", "namespace legacy { int df(int); }\n"),
            ("fwd.h", "namespace legacy { int df(int); struct Mine { int y; }; }\n"),
            ("a.cpp", "#include \"fwd.h\"\nint ua() { return legacy::df(1); }\nlegacy::Mine m;\n"),
            ("b.cpp", "#include \"dep/dep.h\"\n#include \"fwd.h\"\nint ub() { return legacy::df(2); }\n"),
        ],
        post: &[
            ("fwd.h", "namespace legacy { int df(int); }\nnamespace acme { struct Mine { int y; }; }\n"),
            ("a.cpp", "#include \"fwd.h\"\nint ua() { return legacy::df(1); }\nacme::Mine m;\n"),
        ],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_q1_inclusion_in_one_owned_in_other() {
    show(&Pr {
        name: "q1b",
        pre: &[
            ("own2.h", "#pragma once\nnamespace legacy { struct BI { int b; }; }\n"),
            ("dep/dep.h", "#pragma once\n#include \"../own2.h\"\n"),
            ("a.cpp", "#include \"own2.h\"\nnamespace legacy { struct Mv {}; }\nint ua() { return sizeof(legacy::BI); }\n"),
            ("b.cpp", "#include \"dep/dep.h\"\nint ub() { return sizeof(legacy::BI); }\n"),
        ],
        post: &[("a.cpp", "#include \"own2.h\"\nnamespace acme { struct Mv {}; }\nint ua() { return sizeof(legacy::BI); }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_q1_inclusion_function_in_one_owned_in_other() {
    // A function only by inclusion in b.cpp, owned in a.cpp, defined in o.cpp.
    show(&Pr {
        name: "q1b2",
        pre: &[
            ("own2.h", "#pragma once\nnamespace legacy { int bf(int); }\n"),
            ("dep/dep.h", "#pragma once\n#include \"../own2.h\"\n"),
            ("a.cpp", "#include \"own2.h\"\nnamespace legacy { int bf(int x) { return x; } struct Mv {}; }\n"),
            ("b.cpp", "#include \"dep/dep.h\"\nint ub() { return legacy::bf(2); }\n"),
        ],
        post: &[("a.cpp", "#include \"own2.h\"\nnamespace legacy { int bf(int x) { return x; } }\nnamespace acme { struct Mv {}; }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_q1_stayer_used_only_in_template_instantiated_in_one_tu() {
    let h = "#pragma once\nnamespace legacy {\nstruct C { int m(); int k; };\n\
             template <class T> int tu(T t) { return t.m(); }\n}\n";
    let h_post = "#pragma once\nnamespace legacy {\nstruct C { int m(); int k; };\n}\n\
                  namespace acme {\ntemplate <class T> int tu(T t) { return t.m(); }\n}\n";
    show(&Pr {
        name: "q1c",
        pre: &[
            ("h.h", h),
            ("a.cpp", "#include \"h.h\"\nint ua() { return legacy::tu(legacy::C{}); }\n"),
            ("b.cpp", "#include \"h.h\"\nint ub() { return sizeof(legacy::C); }\n"),
        ],
        post: &[
            ("h.h", h_post),
            ("a.cpp", "#include \"h.h\"\nint ua() { return acme::tu(legacy::C{}); }\n"),
        ],
        obs: &["b.cpp", "a.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_q1_s7_class_template_and_specialisations_multi_tu() {
    let h = "#pragma once\nnamespace legacy {\ntemplate <class T> struct Box { T v; int f(); };\n\
             template <class T> struct Box<T *> { T *p; };\nstruct Mv {};\n}\n";
    let h_post = "#pragma once\nnamespace legacy {\ntemplate <class T> struct Box { T v; int f(); };\n\
                  template <class T> struct Box<T *> { T *p; };\n}\nnamespace acme { struct Mv {}; }\n";
    let b = "#include \"h.h\"\nnamespace legacy { template <> struct Box<int> { int v; int g(); };\n\
             int Box<int>::g() { return 1; } }\nint ub() { return legacy::Box<int>{}.g(); }\n";
    show(&Pr {
        name: "q1d",
        pre: &[
            ("h.h", h),
            ("a.cpp", "#include \"h.h\"\nlegacy::Box<long> bl;\nlegacy::Mv mv;\n"),
            ("b.cpp", b),
        ],
        post: &[("h.h", h_post), ("a.cpp", "#include \"h.h\"\nlegacy::Box<long> bl;\nacme::Mv mv;\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "stay legacy::Box<int>\n",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_q1_pinned_class_out_of_line_members_other_file() {
    let h = "#pragma once\nnamespace legacy { struct P { int m(); static int s; struct In; }; struct Mv {}; }\n";
    let h_post = "#pragma once\nnamespace legacy { struct P { int m(); static int s; struct In; }; }\nnamespace acme { struct Mv {}; }\n";
    let p = "#include \"h.h\"\nnamespace legacy { int P::m() { return 1; } }\nint legacy::P::s = 0;\n\
             struct legacy::P::In { int i; };\n";
    show(&Pr {
        name: "q1e",
        pre: &[("h.h", h), ("p.cpp", p), ("a.cpp", "#include \"h.h\"\nlegacy::Mv mv;\nint ua() { return legacy::P{}.m(); }\n")],
        post: &[("h.h", h_post), ("a.cpp", "#include \"h.h\"\nacme::Mv mv;\nint ua() { return legacy::P{}.m(); }\n")],
        obs: &["p.cpp", "a.cpp"],
        policy: "stay legacy::P\n",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_q1_local_same_key_two_files_one_moves_one_stays() {
    // `h` local in a.cpp (moves) and in b.cpp (pinned stay).
    show(&Pr {
        name: "q1f",
        pre: &[
            ("a.cpp", "namespace legacy { static int h() { return 1; } struct Mv {}; }\nint ua() { return legacy::h(); }\n"),
            ("b.cpp", "namespace legacy { static int h() { return 2; } }\nint ub() { return legacy::h(); }\n"),
        ],
        post: &[("a.cpp", "namespace acme { static int h() { return 1; } struct Mv {}; }\nint ua() { return acme::h(); }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "stay legacy::h()\n",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_q1_local_same_key_dependency_file_and_owned_mover() {
    show(&Pr {
        name: "q1g",
        pre: &[
            ("dep/d.h", "namespace legacy { static int h() { return 2; } }\n"),
            ("a.cpp", "namespace legacy { static int h() { return 1; } struct Mv {}; }\nint ua() { return legacy::h(); }\n"),
            ("b.cpp", "#include \"dep/d.h\"\nint ub() { return legacy::h(); }\n"),
        ],
        post: &[("a.cpp", "namespace acme { static int h() { return 1; } struct Mv {}; }\nint ua() { return acme::h(); }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_q1_local_static_in_header_by_inclusion_in_one_tu() {
    // A local stayer: own2.h's static, reached through dep in b.cpp, directly in a.cpp.
    show(&Pr {
        name: "q1h",
        pre: &[
            ("own2.h", "#pragma once\nnamespace legacy { static int sh() { return 1; } }\n"),
            ("dep/dep.h", "#pragma once\n#include \"../own2.h\"\n"),
            ("a.cpp", "#include \"own2.h\"\nnamespace legacy { struct Mv {}; }\nint ua() { return legacy::sh(); }\n"),
            ("b.cpp", "#include \"dep/dep.h\"\nint ub() { return legacy::sh(); }\n"),
        ],
        post: &[("a.cpp", "#include \"own2.h\"\nnamespace acme { struct Mv {}; }\nint ua() { return legacy::sh(); }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_q1_inclusion_only_observer_only() {
    // own2.h reached ONLY through dep/dep.h in every observer: is it kept?
    show(&Pr {
        name: "q1i",
        pre: &[
            ("own2.h", "#pragma once\nnamespace legacy { int lone(int); struct LS { int z; }; }\n"),
            ("dep/dep.h", "#pragma once\n#include \"../own2.h\"\n"),
            ("a.cpp", "#include \"dep/dep.h\"\nnamespace legacy { struct Mv {}; }\n"),
            ("b.cpp", "#include \"dep/dep.h\"\nint ub() { return legacy::lone(1); }\n"),
        ],
        post: &[("a.cpp", "#include \"dep/dep.h\"\nnamespace acme { struct Mv {}; }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

// ---- Q3 ------------------------------------------------------------------

fn res_probe(name: &str, files: &[(&str, &str)], obs: &[&str]) {
    // Every file has the resident text; a.cpp also has the mover.
    let mut pre: Vec<(&str, String)> = files.iter().map(|(f, t)| (*f, (*t).to_owned())).collect();
    pre.push(("mv.cpp", "namespace legacy { struct Mv {}; }\nlegacy::Mv mv;\n".to_owned()));
    let pre_ref: Vec<(&str, &str)> = pre.iter().map(|(f, t)| (*f, t.as_str())).collect();
    let mut obs2: Vec<&str> = obs.to_vec();
    obs2.push("mv.cpp");
    show(&Pr {
        name,
        pre: &pre_ref,
        post: &[("mv.cpp", "namespace acme { struct Mv {}; }\nacme::Mv mv;\n")],
        obs: &obs2,
        policy: "",
        pins: &[],
        checked: true,
        pin_local: &[],
    });
}

#[test]
fn zz_q3_static_in_header_two_tus() {
    res_probe(
        "q3a",
        &[
            ("h.h", "#pragma once\nnamespace acme { static int hs() { return 1; } }\n"),
            ("a.cpp", "#include \"h.h\"\nint ua() { return acme::hs(); }\n"),
            ("b.cpp", "#include \"h.h\"\nint ub() { return acme::hs(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
}

#[test]
fn zz_q3_static_declared_in_header_defined_in_cpp() {
    res_probe(
        "q3a2",
        &[
            ("h.h", "#pragma once\nnamespace acme { static int hs(); }\n"),
            ("a.cpp", "#include \"h.h\"\nnamespace acme { static int hs() { return 1; } }\nint ua() { return acme::hs(); }\n"),
            ("b.cpp", "#include \"h.h\"\nnamespace acme { static int hs() { return 2; } }\nint ub() { return acme::hs(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
}

#[test]
fn zz_q3_unnamed_namespace_in_header() {
    res_probe(
        "q3b",
        &[
            ("h.h", "#pragma once\nnamespace acme { namespace { int un() { return 1; } struct UC {}; } }\n"),
            ("a.cpp", "#include \"h.h\"\nint ua() { return acme::un() + sizeof(acme::UC); }\n"),
            ("b.cpp", "#include \"h.h\"\nint ub() { return acme::un(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
}

#[test]
fn zz_q3_inline_variable_and_const() {
    res_probe(
        "q3c",
        &[
            ("h.h", "#pragma once\nnamespace acme { inline int iv = 3; const int cv = 4; constexpr int ce = 5; }\n"),
            ("a.cpp", "#include \"h.h\"\nint ua() { return acme::iv + acme::cv + acme::ce; }\n"),
            ("b.cpp", "#include \"h.h\"\nint ub() { return acme::iv + acme::cv; }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
}

#[test]
fn zz_q3_resident_header_owned_and_readonly_includer() {
    res_probe(
        "q3d",
        &[
            ("to.h", "#pragma once\nnamespace acme { struct TR { int t; }; static int ts() { return 1; } }\n"),
            ("dep/d.h", "#pragma once\n#include \"../to.h\"\n"),
            ("a.cpp", "#include \"to.h\"\nint ua() { return acme::ts() + sizeof(acme::TR); }\n"),
            ("b.cpp", "#include \"dep/d.h\"\nint ub() { return acme::ts() + sizeof(acme::TR); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
}

#[test]
fn zz_q3_inline_namespace() {
    res_probe(
        "q3e",
        &[("a.cpp", "namespace acme { inline namespace v1 { struct X { int x; }; int fx() { return 1; } } }\nint ua() { return acme::fx() + sizeof(acme::X); }\n")],
        &["a.cpp"],
    );
}

#[test]
fn zz_q3_unscoped_enum_enumerator() {
    res_probe(
        "q3f",
        &[("a.cpp", "namespace acme { enum E { e1, e2 }; enum class EC { x }; }\nint ua() { return acme::e2 + (int)acme::EC::x; }\n")],
        &["a.cpp"],
    );
}

#[test]
fn zz_q3_friend_first_declared_in_class() {
    res_probe(
        "q3g",
        &[(
            "a.cpp",
            "namespace acme {\nstruct F { friend int ff(F) { return 1; } friend int fg(F); };\nint fg(F) { return 2; }\n\
             template <class T> struct FT { friend int gg(FT) { return 3; } };\n}\n\
             int ua() { return ff(acme::F{}) + fg(acme::F{}) + gg(acme::FT<int>{}); }\n",
        )],
        &["a.cpp"],
    );
}

#[test]
fn zz_q3_friend_only_declared_in_class() {
    // A friend declared only in the class, defined later out of the class at namespace scope
    // in another file.
    res_probe(
        "q3g2",
        &[
            ("h.h", "#pragma once\nnamespace acme { struct F2 { friend int hf(F2); }; }\n"),
            ("a.cpp", "#include \"h.h\"\nint ua() { return hf(acme::F2{}); }\n"),
            ("b.cpp", "#include \"h.h\"\nnamespace acme { int hf(F2) { return 1; } }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
}

#[test]
fn zz_q3_using_declaration_in_target() {
    res_probe(
        "q3h",
        &[
            ("dep/o.h", "#pragma once\nnamespace other { struct O { int o; }; int of(); }\n"),
            ("a.cpp", "#include \"dep/o.h\"\nnamespace acme { using other::O; using other::of; using AL = int; }\n\
                       int ua() { return sizeof(acme::O) + sizeof(acme::AL); }\n"),
        ],
        &["a.cpp"],
    );
}

#[test]
fn zz_q3_specialisation_of_dependency_template_in_target() {
    // A resident class template specialised; and an explicit specialisation of a
    // resident function template.
    res_probe(
        "q3i",
        &[(
            "a.cpp",
            "namespace acme { template <class T> struct RT { T t; }; template <> struct RT<int> { int i; };\n\
             template <class T> int rf(T) { return 0; } template <> int rf<int>(int) { return 1; } }\n\
             int ua() { return sizeof(acme::RT<int>) + acme::rf(1) + acme::rf(1.0); }\n",
        )],
        &["a.cpp"],
    );
}

#[test]
fn zz_q3_extern_c_in_target() {
    res_probe(
        "q3j",
        &[("a.cpp", "namespace acme { extern \"C\" int acme_c(int); struct AR {}; }\nint ua() { return acme::acme_c(1) + sizeof(acme::AR); }\n")],
        &["a.cpp"],
    );
}

#[test]
fn zz_q3_program_wide_in_one_observer_local_in_other() {
    // -DLOCAL makes the resident static in one observer.
    show(&Pr {
        name: "q3k",
        pre: &[
            ("h.h", "#pragma once\n#ifdef LOCAL\nstatic\n#endif\ninline int dummy_() { return 0; }\nnamespace acme {\n#ifdef LOCAL\nstatic\n#endif\nint pl();\n}\n"),
            ("a.cpp", "#include \"h.h\"\nint ua() { return acme::pl(); }\n"),
            ("mv.cpp", "namespace legacy { struct Mv {}; }\nlegacy::Mv mv;\n"),
        ],
        post: &[("mv.cpp", "namespace acme { struct Mv {}; }\nacme::Mv mv;\n")],
        obs: &["a.cpp", "mv.cpp"],
        policy: "",
        pins: &[],
        checked: true,
        pin_local: &[],
    });
}

// ---- Q4 ------------------------------------------------------------------

#[test]
fn zz_q4_same_text_two_kinds_across_tus() {
    // `legacy::v` a variable in a.cpp and a class in b.cpp (an ODR clash, valid per TU); both pinned.
    show(&Pr {
        name: "q4a",
        pre: &[
            ("a.cpp", "namespace legacy { int v = 1; struct Mv {}; }\n"),
            ("b.cpp", "namespace legacy { struct v { int z; }; }\n"),
        ],
        post: &[("a.cpp", "namespace legacy { int v = 1; }\nnamespace acme { struct Mv {}; }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "stay legacy::v\n",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_q4_same_name_two_unnamed_namespaces() {
    show(&Pr {
        name: "q4b",
        pre: &[
            ("a.cpp", "namespace legacy { namespace { struct U { int a; }; } struct Mv {}; }\nint ua() { return sizeof(legacy::U); }\n"),
            ("b.cpp", "namespace legacy { namespace { struct U { int b; }; } }\nint ub() { return sizeof(legacy::U); }\n"),
        ],
        post: &[],
        obs: &["a.cpp", "b.cpp"],
        policy: "stay legacy::(anonymous namespace)::U\n",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_q4_function_template_vs_namespace_same_text() {
    show(&Pr {
        name: "q4c",
        pre: &[
            ("a.cpp", "namespace legacy { template <class T> int tf(T) { return 0; } struct Mv {}; }\n"),
            ("b.cpp", "namespace legacy { namespace tf { struct Z {}; } }\n"),
        ],
        post: &[
            ("a.cpp", "namespace legacy { template <class T> int tf(T) { return 0; } }\nnamespace acme { struct Mv {}; }\n"),
            ("b.cpp", "namespace acme { namespace tf { struct Z {}; } }\n"),
        ],
        obs: &["a.cpp", "b.cpp"],
        policy: "stay legacy::tf\n",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_q4_overloads_declared_only() {
    show(&Pr {
        name: "q4d",
        pre: &[("a.cpp", "namespace legacy { int ov(int); int ov(long); template <class T> T vt = T(); struct Mv {}; }\nint ua() { return legacy::ov(1) + legacy::vt<int>; }\n")],
        post: &[("a.cpp", "namespace legacy { int ov(int); int ov(long); template <class T> T vt = T(); }\nnamespace acme { struct Mv {}; }\nint ua() { return legacy::ov(1) + legacy::vt<int>; }\n")],
        obs: &["a.cpp"],
        policy: "stay legacy::vt\n",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

// ---- Q6 ------------------------------------------------------------------

#[test]
fn zz_q6_declared_as_alias_using_redecl_nested_ns() {
    show(&Pr {
        name: "q6",
        pre: &[
            ("h.h", "#pragma once\nnamespace legacy { int rf(int); namespace detail { struct D {}; } using DA = detail::D; using detail::D; }\n"),
            ("a.cpp", "#include \"h.h\"\nnamespace legacy { int rf(int x) { return x; } }\n"),
            ("b.cpp", "#include \"h.h\"\nint ub() { return legacy::rf(1); }\n"),
        ],
        post: &[
            ("h.h", "#pragma once\nnamespace acme { int rf(int); namespace detail { struct D {}; } using DA = detail::D; using detail::D; }\n"),
            ("a.cpp", "#include \"h.h\"\nnamespace acme { int rf(int x) { return x; } }\n"),
            ("b.cpp", "#include \"h.h\"\nint ub() { return acme::rf(1); }\n"),
        ],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

// ---- round 2 -------------------------------------------------------------

#[test]
fn zz_r2_q1_local_same_key_pin_one_file() {
    show(&Pr {
        name: "r2-q1f",
        pre: &[
            ("a.cpp", "namespace legacy { static int h() { return 1; } struct Mv {}; }\nint ua() { return legacy::h(); }\n"),
            ("b.cpp", "namespace legacy { static int h() { return 2; } }\nint ub() { return legacy::h(); }\n"),
        ],
        post: &[("a.cpp", "namespace acme { static int h() { return 1; } struct Mv {}; }\nint ua() { return acme::h(); }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[("legacy::h()", "b.cpp")],
    });
}

#[test]
fn zz_r2_q1_program_wide_kept_and_local_mover_same_raw_key() {
    // `legacy::h()` external (declared-only: S2) in b.cpp, static in a.cpp (moves).
    show(&Pr {
        name: "r2-q1pl",
        pre: &[
            ("a.cpp", "namespace legacy { static int h() { return 1; } struct Mv {}; }\nint ua() { return legacy::h(); }\n"),
            ("b.cpp", "namespace legacy { int h(); }\nint ub() { return legacy::h(); }\n"),
        ],
        post: &[("a.cpp", "namespace acme { static int h() { return 1; } struct Mv {}; }\nint ua() { return acme::h(); }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_r2_q2_inclusion_in_one_true_dependency_in_other() {
    // X2: by inclusion in a.cpp; in b.cpp it has a declaration read-only by path.
    show(&Pr {
        name: "r2-q2a",
        pre: &[
            ("own2.h", "#pragma once\nnamespace legacy { struct X2 { int x; }; }\n"),
            ("dep/dep.h", "#pragma once\n#include \"../own2.h\"\n"),
            ("dep/real.h", "#pragma once\nnamespace legacy { struct X2; }\n"),
            ("a.cpp", "#include \"dep/dep.h\"\nnamespace legacy { struct Mv {}; }\nint ua() { return sizeof(legacy::X2); }\n"),
            ("b.cpp", "#include \"dep/real.h\"\n#include \"dep/dep.h\"\nint ub() { return sizeof(legacy::X2); }\n"),
        ],
        post: &[("a.cpp", "#include \"dep/dep.h\"\nnamespace acme { struct Mv {}; }\nint ua() { return sizeof(legacy::X2); }\n")],
        obs: &["b.cpp", "a.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_r2_q3_program_wide_in_one_observer_local_in_other() {
    let h = "#pragma once\nnamespace acme {\n#ifdef LOCAL\nstatic\n#endif\nint pl() { return 1; }\n}\n";
    show(&Pr {
        name: "r2-q3k",
        pre: &[
            ("h.h", h),
            ("a.cpp", "#include \"h.h\"\nint ua() { return acme::pl(); }\n"),
            ("mv.cpp", "namespace legacy { struct Mv {}; }\nlegacy::Mv mv;\n"),
        ],
        post: &[("mv.cpp", "namespace acme { struct Mv {}; }\nacme::Mv mv;\n")],
        obs: &["a.cpp|-DLOCAL", "a.cpp", "mv.cpp"],
        policy: "",
        pins: &[],
        checked: true,
        pin_local: &[],
    });
}

#[test]
fn zz_r2_q1_mover_program_wide_one_observer_local_other() {
    let h = "#pragma once\nnamespace legacy {\n#ifdef LOCAL\nstatic\n#endif\nint ml() { return 1; }\n}\n";
    let hp = "#pragma once\nnamespace acme {\n#ifdef LOCAL\nstatic\n#endif\nint ml() { return 1; }\n}\n";
    show(&Pr {
        name: "r2-q1ml",
        pre: &[("h.h", h), ("a.cpp", "#include \"h.h\"\nint ua() { return legacy::ml(); }\n")],
        post: &[("h.h", hp), ("a.cpp", "#include \"h.h\"\nint ua() { return acme::ml(); }\n")],
        obs: &["a.cpp|-DLOCAL", "a.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_r2_q3_using_decl_only() {
    res_probe(
        "r2-q3h-using",
        &[
            ("dep/o.h", "#pragma once\nnamespace other { struct O { int o; }; }\n"),
            ("a.cpp", "#include \"dep/o.h\"\nnamespace acme { using other::O; }\nint ua() { return sizeof(acme::O); }\n"),
        ],
        &["a.cpp"],
    );
}

#[test]
fn zz_r2_q3_alias_only() {
    res_probe(
        "r2-q3h-alias",
        &[("a.cpp", "namespace acme { using AL = int; }\nint ua() { return sizeof(acme::AL); }\n")],
        &["a.cpp"],
    );
}

#[test]
fn zz_r2_q3_extern_c_only() {
    res_probe(
        "r2-q3j-c",
        &[("a.cpp", "namespace acme { extern \"C\" int acme_c(int); }\nint ua() { return acme::acme_c(1); }\n")],
        &["a.cpp"],
    );
}

#[test]
fn zz_r2_q3_control_class_only() {
    res_probe(
        "r2-q3-control",
        &[("a.cpp", "namespace acme { struct AR {}; }\nint ua() { return sizeof(acme::AR); }\n")],
        &["a.cpp"],
    );
}

#[test]
fn zz_r2_q3_using_decl_of_legacy_mover_in_target() {
    // A compatibility using-declaration in the new root naming a staying old-root entity.
    show(&Pr {
        name: "r2-q3-using-legacy",
        pre: &[("a.cpp", "namespace legacy { int st(int); struct Mv {}; }\nnamespace acme { using legacy::st; }\nint ua() { return acme::st(1); }\n")],
        post: &[("a.cpp", "namespace legacy { int st(int); }\nnamespace acme { struct Mv {}; }\nnamespace acme { using legacy::st; }\nint ua() { return acme::st(1); }\n")],
        obs: &["a.cpp"],
        policy: "",
        pins: &[],
        checked: true,
        pin_local: &[],
    });
}

#[test]
fn zz_r2_q4_unnamed_two_files_moved() {
    show(&Pr {
        name: "r2-q4b",
        pre: &[
            ("a.cpp", "namespace legacy { namespace { struct U { int a; }; } struct Mv {}; }\nint ua() { return sizeof(legacy::U); }\n"),
            ("b.cpp", "namespace legacy { namespace { struct U { int b; }; } }\nint ub() { return sizeof(legacy::U); }\n"),
        ],
        post: &[("a.cpp", "namespace legacy { namespace { struct U { int a; }; } }\nnamespace acme { struct Mv {}; }\nint ua() { return sizeof(legacy::U); }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "stay legacy::(anonymous namespace)::U\n",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_r2_q4_inline_namespace_kept_beside_dependency_same_display() {
    // Owned legacy::v1::k(int) declared-only (S2: kept), and a dependency's
    // legacy::k(int) in the same TU.
    show(&Pr {
        name: "r2-q4e-same-tu",
        pre: &[
            ("dep/d.h", "#pragma once\nnamespace legacy { int k(int); }\n"),
            ("a.cpp", "#include \"dep/d.h\"\nnamespace legacy { inline namespace v1 { int k(int); } struct Mv {}; }\n"),
        ],
        post: &[("a.cpp", "#include \"dep/d.h\"\nnamespace legacy { inline namespace v1 { int k(int); } }\nnamespace acme { struct Mv {}; }\n")],
        obs: &["a.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_r2_q4_inline_namespace_kept_beside_dependency_other_tu() {
    show(&Pr {
        name: "r2-q4e-other-tu",
        pre: &[
            ("dep/d.h", "#pragma once\nnamespace legacy { int k(int); }\n"),
            ("a.cpp", "namespace legacy { inline namespace v1 { int k(int); } struct Mv {}; }\n"),
            ("b.cpp", "#include \"dep/d.h\"\nint ub() { return legacy::k(1); }\n"),
        ],
        post: &[("a.cpp", "namespace legacy { inline namespace v1 { int k(int); } }\nnamespace acme { struct Mv {}; }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_r2_q4_inline_namespace_kept_beside_owned_mover_other_tu() {
    // Owned legacy::v1::k(int) kept (S2) in a.cpp; owned legacy::k(int) defined in b.cpp, moves.
    show(&Pr {
        name: "r2-q4f",
        pre: &[
            ("a.cpp", "namespace legacy { inline namespace v1 { int k(int); } struct Mv {}; }\n"),
            ("b.cpp", "namespace legacy { int k(int x) { return x; } }\n"),
        ],
        post: &[
            ("a.cpp", "namespace legacy { inline namespace v1 { int k(int); } }\nnamespace acme { struct Mv {}; }\n"),
            ("b.cpp", "namespace acme { int k(int x) { return x; } }\n"),
        ],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

// ---- round 3 -------------------------------------------------------------

#[test]
fn zz_r3_collide_program_wide_lied_checked() {
    show(&Pr {
        name: "r3-collide",
        pre: &[
            ("a.cpp", "namespace acme { struct W { int a; }; }\nint ua() { return sizeof(acme::W); }\n"),
            ("b.cpp", "namespace legacy { struct W { int b; }; }\nint ub() { return sizeof(legacy::W); }\n"),
        ],
        post: &[("b.cpp", "namespace acme { struct W { int b; }; }\nint ub() { return sizeof(acme::W); }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: true,
        pin_local: &[],
    });
}

#[test]
fn zz_r3_collide_function_lied_checked() {
    show(&Pr {
        name: "r3-collide-fn",
        pre: &[
            ("a.cpp", "namespace acme { int w(int x) { return x; } }\nint ua() { return acme::w(1); }\n"),
            ("b.cpp", "namespace legacy { int w(int x) { return x + 1; } }\nint ub() { return legacy::w(1); }\n"),
        ],
        post: &[("b.cpp", "namespace acme { int w(int x) { return x + 1; } }\nint ub() { return acme::w(1); }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: true,
        pin_local: &[],
    });
}

#[test]
fn zz_r3_using_shadow_texts() {
    let pre = "#include \"dep/o.h\"\nnamespace acme { using other::O; }\nint ua() { return sizeof(acme::O); }\n";
    let run = Run::new(
        "r3-using-text",
        &[
            ("dep/o.h", "#pragma once\nnamespace other { struct O { int o; }; }\n"),
            ("a.cpp", pre),
            ("mv.cpp", "namespace legacy { struct Mv {}; }\nlegacy::Mv mv;\n"),
        ],
        &[("mv.cpp", "namespace acme { struct Mv {}; }\nacme::Mv mv;\n")],
        &[("a.cpp", &[]), ("mv.cpp", &[])],
    );
    let mut o = String::from("\n==== r3-using-text\n");
    for text in [
        "relocate legacy => :: acme\n",
        "relocate legacy => :: acme\nexisting acme::<using other::O>\n",
        "relocate legacy => :: acme\nexisting acme::<shadow other::O>\n",
        "relocate legacy => :: acme\nexisting acme::<using other::O>\nexisting acme::<shadow other::O>\n",
    ] {
        let _ = writeln!(o, "-- text: {text:?}");
        match run.read_back(text) {
            Ok(d) => {
                let _ = writeln!(o, "  existing {:?} local {:?}", d.existing(), d.existing_local().len());
                let (s, _) = run.verify(&d);
                let _ = write!(o, "{s}");
            }
            Err(e) => {
                let _ = writeln!(o, "  readback ERR {e}");
            }
        }
    }
    eprintln!("ZZOUT{o}");
}

// ---- round 4 -------------------------------------------------------------

#[test]
fn zz_r4_kept_function_template_beside_dependency_namespace() {
    show(&Pr {
        name: "r4-tf-ns",
        pre: &[
            ("dep/d.h", "#pragma once\nnamespace legacy { namespace tf { struct Z {}; } }\n"),
            ("a.cpp", "namespace legacy { template <class T> int tf(T) { return 0; } struct Mv {}; }\n"),
            ("b.cpp", "#include \"dep/d.h\"\nlegacy::tf::Z z;\n"),
        ],
        post: &[("a.cpp", "namespace legacy { template <class T> int tf(T) { return 0; } }\nnamespace acme { struct Mv {}; }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "stay legacy::tf\n",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_r4_kept_function_template_beside_dependency_class() {
    show(&Pr {
        name: "r4-tf-class",
        pre: &[
            ("dep/d.h", "#pragma once\nnamespace legacy { struct tf { int z; }; }\n"),
            ("a.cpp", "namespace legacy { template <class T> int tf(T) { return 0; } struct Mv {}; }\n"),
            ("b.cpp", "#include \"dep/d.h\"\nint ub() { return sizeof(legacy::tf); }\n"),
        ],
        post: &[("a.cpp", "namespace legacy { template <class T> int tf(T) { return 0; } }\nnamespace acme { struct Mv {}; }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "stay legacy::tf\n",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_r4_inline_kept_beside_unused_dependency() {
    show(&Pr {
        name: "r4-inline-dep-unused",
        pre: &[
            ("dep/d.h", "#pragma once\nnamespace legacy { int k(int); }\n"),
            ("a.cpp", "namespace legacy { inline namespace v1 { int k(int); } struct Mv {}; }\n"),
            ("b.cpp", "#include \"dep/d.h\"\nint ub() { return 1; }\n"),
        ],
        post: &[("a.cpp", "namespace legacy { inline namespace v1 { int k(int); } }\nnamespace acme { struct Mv {}; }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_r4_byinc_hidden_friends() {
    show(&Pr {
        name: "r4-byinc-friend",
        pre: &[
            ("own2.h", "#pragma once\nnamespace legacy {\ntemplate <class T> struct FT { friend int gg(FT) { return 3; } };\n\
                         struct F { friend int ff(F) { return 1; } };\n}\n"),
            ("dep/dep.h", "#pragma once\n#include \"../own2.h\"\n"),
            ("a.cpp", "namespace legacy { struct Mv {}; }\n"),
            ("b.cpp", "#include \"dep/dep.h\"\nint ub() { return gg(legacy::FT<int>{}) + ff(legacy::F{}); }\n"),
        ],
        post: &[("a.cpp", "namespace acme { struct Mv {}; }\n")],
        obs: &["a.cpp", "b.cpp"],
        policy: "",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_r4_resident_hidden_friend_of_template_instantiated_two_tus() {
    res_probe(
        "r4-res-friend-tpl",
        &[
            ("h.h", "#pragma once\nnamespace acme { template <class T> struct FT { friend int gg(FT) { return 3; } }; }\n"),
            ("a.cpp", "#include \"h.h\"\nint ua() { return gg(acme::FT<int>{}); }\n"),
            ("b.cpp", "#include \"h.h\"\nint ub() { return gg(acme::FT<long>{}); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
}

#[test]
fn zz_r5_pinned_class_template_hidden_friend_owned() {
    show(&Pr {
        name: "r5-pin-friend",
        pre: &[
            ("h.h", "#pragma once\nnamespace legacy {\ntemplate <class T> struct FT { friend int gg(FT) { return 3; } };\nstruct Mv {};\n}\n"),
            ("a.cpp", "#include \"h.h\"\nint ua() { return gg(legacy::FT<int>{}); }\nlegacy::Mv mv;\n"),
        ],
        post: &[
            ("h.h", "#pragma once\nnamespace legacy {\ntemplate <class T> struct FT { friend int gg(FT) { return 3; } };\n}\nnamespace acme { struct Mv {}; }\n"),
            ("a.cpp", "#include \"h.h\"\nint ua() { return gg(legacy::FT<int>{}); }\nacme::Mv mv;\n"),
        ],
        obs: &["a.cpp"],
        policy: "stay legacy::FT\n",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}

#[test]
fn zz_r5_pinned_class_template_hidden_friend_not_instantiated() {
    show(&Pr {
        name: "r5-pin-friend-noinst",
        pre: &[("a.cpp", "namespace legacy {\ntemplate <class T> struct FT { friend int gg(FT) { return 3; } };\nstruct Mv {};\n}\n")],
        post: &[("a.cpp", "namespace legacy {\ntemplate <class T> struct FT { friend int gg(FT) { return 3; } };\n}\nnamespace acme { struct Mv {}; }\n")],
        obs: &["a.cpp"],
        policy: "stay legacy::FT\n",
        pins: &[],
        checked: false,
        pin_local: &[],
    });
}
