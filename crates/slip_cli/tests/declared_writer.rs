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

use slip_cli::declare::readback::Readback;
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
use slip_model::declared::ExistingLocal;
use slip_model::formats::content_id;
use slip_model::keys::{KeyKind, RuleTable};
use slip_model::migrate::{MigrateRule, Policy};
use slip_model::transform::Ownership;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Shard};
use slip_reduce::Shards;
use slip_reduce::declare_writer::{
    Basis, CheckedCollisions, Collision, Collisions, Declaration, DeclaredLines, EntityNames,
    EntityRef, LineEntity, LineResolver, LineSet, ReadBack, ReadBackError, WriteError,
    entity_names, undoing_rule, write,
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

    /// The key of the one pre-image record whose §6.1 name is `name`.
    fn record_key(&self, name: &str) -> Digest {
        let pre = self.records(Side::Pre, &RuleTable::empty(), (&[], &[]), None);
        let mut found: Vec<Digest> = pre.iter().filter(|r| r.name == name).map(|r| r.id).collect();
        found.sort();
        found.dedup();
        assert_eq!(found.len(), 1, "{name}");
        found[0]
    }

    fn path(&self, rel: &str) -> Vec<u8> {
        bytes(&self.subject.join(rel))
    }

    fn names(&self) -> EntityNames {
        entity_names(&self.shards, &self.blobs).expect("names")
    }

    /// The images the writer's resolver reads for the basis of `out`: the
    /// pre-images' records (no rules) and facts, and the post-images'
    /// records under the undoing rule and the basis's `existing` lists
    /// (`slip declare`'s `post_mapped` for the writer's `Declared`). The
    /// `relocate` line of `legacy => :: acme` needs no unmapped post-images.
    fn images(&self, out: &FoldOutput) -> Images {
        let none = RuleTable::empty();
        let mut facts = RecordFacts::default();
        let pre = self.records(Side::Pre, &none, (&[], &[]), Some(&mut facts));
        let rules = RuleTable::new(vec![undoing_rule(&rule())]).unwrap();
        let local: Vec<ExistingLocal> = out
            .residents
            .existing_local
            .iter()
            .map(|l| ExistingLocal { key: l.key, file: l.file.clone() })
            .collect();
        let mapped = self.records(Side::Post, &rules, (&out.residents.existing, &local), None);
        Images { pre, mapped, facts }
    }

    /// The writer's lines for `out`, through `slip declare`'s resolver.
    fn lines(
        &self,
        out: &FoldOutput,
        collisions: Collisions<'_>,
    ) -> Result<DeclaredLines, WriteError> {
        self.lines_via(out, collisions, &BTreeMap::new())
    }

    /// As [`Run::lines`], with the texts of `instead` given for their keys
    /// in place of the resolver's (each line still read back through it).
    fn lines_via(
        &self,
        out: &FoldOutput,
        collisions: Collisions<'_>,
        instead: &BTreeMap<Digest, String>,
    ) -> Result<DeclaredLines, WriteError> {
        let im = self.images(out);
        let real = Readback::new(&im.pre, &[], &im.mapped, &im.facts);
        let via = Instead { real: &real, instead };
        write(Basis::of(out), &self.names(), &self.files, collisions, &via)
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
        existing: (&[Digest], &[ExistingLocal]),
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
        let text = lines.checked_text();
        let back = self.read_back(text).unwrap_or_else(|e| panic!("{text}\n{e}"));
        assert_eq!(&back, lines.declared(), "{text}");
        eprintln!("--- lines\n{text}");
        (out, lines)
    }
}

/// See [`Run::images`].
struct Images {
    pre: Vec<Record>,
    mapped: Vec<Record>,
    facts: RecordFacts,
}

/// `slip declare`'s resolver, with some keys' texts replaced (a resolver
/// that names an entity wrongly, as `display_name` did): the read-back is
/// the real one.
struct Instead<'a> {
    real: &'a Readback<'a>,
    instead: &'a BTreeMap<Digest, String>,
}

impl LineResolver for Instead<'_> {
    fn entity(&self, set: LineSet, key: Digest, kind: KeyKind) -> Result<LineEntity, String> {
        match self.instead.get(&key) {
            Some(text) => Ok(LineEntity { kind, with_kind: false, text: text.clone() }),
            None => self.real.entity(set, key, kind),
        }
    }
    fn read_back(&self, text: &str) -> Result<ReadBack, ReadBackError> {
        self.real.read_back(text)
    }
}

/// S5's list, as a test gives it (no fold proves it yet).
fn checked(list: &[Collision]) -> Collisions<'_> {
    Collisions::Checked(CheckedCollisions::unproven_for_tests(list))
}

/// The text without its first line (the basis's digest).
fn body(text: &str) -> String {
    let mut lines = text.lines();
    assert!(lines.next().unwrap().starts_with("# slip declare lines of the migration basis "));
    lines.flat_map(|l| [l, "\n"]).collect()
}

/// `lines.declared` with `kept` replaced.
fn with_kept(lines: &DeclaredLines, kept: Vec<Digest>) -> Declared {
    lines.declared().clone().with_kept(kept).unwrap()
}

// ---------------------------------------------------------------------------
// `kept-s2`, `declared-lines-round-trip`, `stale-when-kept-missing`

const S2_API: &str = "namespace legacy {\nint declared_only(int);\nstruct M { int v; };\n}\n";
const S2_A: &str = "#include \"api.h\"\nnamespace legacy { int get(M m) { return m.v; } }\n";
const S2_API_POST: &str =
    "namespace legacy {\nint declared_only(int);\n}\nnamespace acme {\nstruct M { int v; };\n}\n";
const S2_A_POST: &str = "#include \"api.h\"\nnamespace acme { int get(M m) { return m.v; } }\n";

fn s2_run(name: &str) -> Run {
    Run::new(
        name,
        &[("api.h", S2_API), ("a.cpp", S2_A)],
        &[("api.h", S2_API_POST), ("a.cpp", S2_A_POST)],
        &[("a.cpp", &[])],
    )
}

#[test]
fn kept_s2() {
    let run = s2_run("kept-s2");
    let (out, lines) = run.written("", Collisions::NotChecked);
    assert_eq!(
        body(lines.checked_text()),
        "relocate legacy => :: acme\nkept legacy::declared_only(int)\n"
    );
    assert_eq!(out.stay_set.kept.len(), 1);
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
}

#[test]
fn stale_when_kept_missing() {
    // The same run without its kept line: the observer that left
    // `declared_only` in `legacy` is stale, `direct 1` (spec/verify.md §9.2).
    let run = s2_run("stale-when-kept-missing");
    let (_, lines) = run.written("", Collisions::NotChecked);
    let (summary, verdict) = run.verify(&with_kept(&lines, vec![]));
    assert_eq!(verdict, RunVerdict::NotVerified, "{summary}");
    assert!(summary.contains("direct 1 kept_via 0"), "{summary}");
    assert!(summary.contains("run: NotVerified stale 1"), "{summary}");
}

#[test]
fn kept_entry_for_a_mover_is_stale() {
    // Mutation 1 (a kept entry for a mover), as the verifier sees it: `M`
    // moved and is declared kept, `kept_via 1`.
    let run = s2_run("kept-entry-for-mover");
    let (out, lines) = run.written("", Collisions::NotChecked);
    let m =
        run.names().entities.iter().find(|(_, n)| n.name == "legacy::M").map(|(k, _)| *k).unwrap();
    assert!(!out.stay_set.contains(&m));
    assert_eq!(lines.declared_as(EntityRef::Key(m)).unwrap().declaration, Declaration::Relocated);
    let mut kept = lines.declared().kept().to_vec();
    kept.push(m);
    kept.sort();
    let (summary, verdict) = run.verify(&with_kept(&lines, kept));
    assert_eq!(verdict, RunVerdict::NotVerified, "{summary}");
    assert!(summary.contains("kept_via 1"), "{summary}");
}

#[test]
fn declared_lines_round_trip() {
    // Every kind of line in one basis of two observers: the rule, a kept
    // entity (S2), a program-wide resident and a local one in two files. The
    // text reads back through `slip declare` to the writer's `Declared`, the
    // options give the run's files, and each line is the one `declared_as`
    // names.
    let api = "namespace legacy {\nint declared_only(int);\nstruct M { int v; };\n}\n\
               namespace acme { struct R { int r; }; }\n";
    let api_post = "namespace legacy {\nint declared_only(int);\n}\n\
                    namespace acme {\nstruct M { int v; };\n}\n\
                    namespace acme { struct R { int r; }; }\n";
    let a = "#include \"api.h\"\nnamespace acme { static int s() { return 1; } }\n\
             namespace legacy { int get(M m) { return m.v + acme::s(); } }\n";
    let a_post = "#include \"api.h\"\nnamespace acme { static int s() { return 1; } }\n\
                  namespace acme { int get(M m) { return m.v + acme::s(); } }\n";
    let b = "#include \"api.h\"\nnamespace acme { static int s() { return 2; } }\n\
             int ub(acme::R r) { return acme::s() + r.r; }\n";
    let run = Run::new(
        "round-trip",
        &[("api.h", api), ("a.cpp", a), ("b.cpp", b)],
        &[("api.h", api_post), ("a.cpp", a_post)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    // `written` asserts the read-back equals the writer's `Declared`.
    let (out, lines) = run.written("", checked(&[]));
    assert_eq!(
        body(lines.checked_text()),
        "relocate legacy => :: acme\nkept legacy::declared_only(int)\n\
         existing acme::R\nexisting acme::s()\n"
    );
    assert_eq!(lines.declared().files(), Some(&run.files));
    let mut want_args = Vec::new();
    for (opt, list) in [
        ("--owned", &run.files.owned),
        ("--readonly", &run.files.readonly),
        ("--rebuilt", &run.files.rebuilt),
    ] {
        for p in list {
            want_args.push(opt.as_bytes().to_vec());
            want_args.push(p.clone());
        }
    }
    assert_eq!(lines.args(), want_args);
    assert!(!want_args.is_empty());
    let line = |e: EntityRef<'_>| lines.declared_as(e).map(|d| (d.declaration, d.line, d.text));
    let dro = run.key("legacy::declared_only(int)");
    let s = run.key("acme::s()");
    assert_eq!(
        line(EntityRef::Key(dro)),
        Some((Declaration::Kept, 3, "kept legacy::declared_only(int)"))
    );
    assert_eq!(
        line(EntityRef::Key(run.key("acme::R"))),
        Some((Declaration::Existing, 4, "existing acme::R"))
    );
    for f in ["a.cpp", "b.cpp"] {
        let path = run.path(f);
        assert_eq!(
            line(EntityRef::Local { key: s, file: &path }),
            Some((Declaration::Existing, 5, "existing acme::s()"))
        );
    }
    assert_eq!(
        line(EntityRef::Key(run.key("legacy::M"))),
        Some((Declaration::Relocated, 2, "relocate legacy => :: acme"))
    );
    assert!(out.stay_set.contains(&dro));
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
}

// ---------------------------------------------------------------------------
// `kept-s7`: an owned primary template held by its staying specialisation

#[test]
fn kept_s7() {
    let pre = "namespace legacy {\n\
               template <class T> struct Box { T v; };\n\
               template <> struct Box<int> { int v; };\n\
               struct Mover {};\n\
               }\n";
    let post = "namespace legacy {\n\
                template <class T> struct Box { T v; };\n\
                template <> struct Box<int> { int v; };\n\
                }\n\
                namespace acme {\n\
                struct Mover {};\n\
                }\n";
    let run = Run::new("kept-s7", &[("a.cpp", pre)], &[("a.cpp", post)], &[("a.cpp", &[])]);
    let (out, lines) = run.written("stay legacy::Box<int>\n", Collisions::NotChecked);
    let bx = run.key("legacy::Box");
    assert_eq!(out.stay_set.get(&bx), Some(&[slip_model::migrate::StayReason::S7Primary][..]));
    assert_eq!(
        body(lines.checked_text()),
        "relocate legacy => :: acme\nkept legacy::Box\nkept legacy::Box<int>\n"
    );
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
    // Without `Box` kept, the observer that left it is stale.
    let spec = run.key("legacy::Box<int>");
    let (summary, verdict) = run.verify(&with_kept(&lines, vec![spec]));
    assert_eq!(verdict, RunVerdict::NotVerified, "{summary}");
    assert!(summary.contains("direct 1"), "{summary}");
}

// ---------------------------------------------------------------------------
// `kept-pin` (variant: a pinned class's members follow it)

#[test]
fn kept_pin() {
    let pre = "namespace legacy {\n\
               struct P { int m(); static int s; struct In {}; };\n\
               int P::m() { return 1; }\n\
               int P::s = 0;\n\
               struct Mover {};\n\
               }\n";
    let post = "namespace legacy {\n\
                struct P { int m(); static int s; struct In {}; };\n\
                int P::m() { return 1; }\n\
                int P::s = 0;\n\
                }\n\
                namespace acme {\n\
                struct Mover {};\n\
                }\n";
    let run = Run::new("kept-pin", &[("a.cpp", pre)], &[("a.cpp", post)], &[("a.cpp", &[])]);
    let p = run.key("legacy::P");
    let out = run.fold_opts("", vec![p], Vec::new());
    assert_eq!(out.stay_set.get(&p), Some(&[slip_model::migrate::StayReason::S6Pin][..]));
    let lines = run.lines(&out, Collisions::NotChecked).unwrap();
    assert_eq!(lines.declared(), &run.read_back(lines.checked_text()).unwrap());
    assert_eq!(body(lines.checked_text()), "relocate legacy => :: acme\nkept legacy::P\n");
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
}

// ---------------------------------------------------------------------------
// `kept-dependency-in-other-observer` (variants: seen through owned
// declarations in one observer of three; a dependency's in two, owned in one)

const DEP_H: &str = "namespace legacy { struct Dep { int x; }; }\n";
const FWD_H: &str = "namespace legacy { struct Dep; struct Mine { int y; }; }\n";
const FWD_H_POST: &str =
    "namespace legacy { struct Dep; }\nnamespace acme { struct Mine { int y; }; }\n";
const U_A: &str = "#include \"fwd.h\"\nlegacy::Dep *p = nullptr;\nlegacy::Mine m;\n";
const U_A_POST: &str = "#include \"fwd.h\"\nlegacy::Dep *p = nullptr;\nacme::Mine m;\n";
const U_B: &str = "#include \"dep/dep.h\"\n#include \"fwd.h\"\nlegacy::Dep d;\n";
const U_C: &str = "#include \"dep/dep.h\"\n#include \"fwd.h\"\nint c = sizeof(legacy::Dep);\n";

#[test]
fn kept_dependency_in_other_observer() {
    let run = Run::new(
        "kept-dep-other",
        &[("dep/dep.h", DEP_H), ("fwd.h", FWD_H), ("a.cpp", U_A), ("b.cpp", U_B), ("c.cpp", U_C)],
        &[("fwd.h", FWD_H_POST), ("a.cpp", U_A_POST)],
        &[("b.cpp", &[]), ("a.cpp", &[]), ("c.cpp", &[])],
    );
    let (out, lines) = run.written("", Collisions::NotChecked);
    let dep = run.key("legacy::Dep");
    assert_eq!(out.stay_set.get(&dep), Some(&[slip_model::migrate::StayReason::S1Dependency][..]));
    assert_eq!(body(lines.checked_text()), "relocate legacy => :: acme\nkept legacy::Dep\n");
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
    // Mutation 2 (an S1 entity seen as owned in one observer left out): the
    // observer that sees `Dep` through owned code is stale.
    let (summary, verdict) = run.verify(&with_kept(&lines, vec![]));
    assert_eq!(verdict, RunVerdict::NotVerified, "{summary}");
    assert!(summary.contains("a.cpp: Verified use 0 via 1 direct 1"), "{summary}");
}

// ---------------------------------------------------------------------------
// `kept-not-listed-when-dependency-everywhere`

#[test]
fn kept_not_listed_when_dependency_everywhere() {
    // Every observer that declares `Dep` reads it as a dependency's (each
    // includes `dep/dep.h`): it stays and is not kept.
    let run = Run::new(
        "kept-dep-everywhere",
        &[("dep/dep.h", DEP_H), ("fwd.h", FWD_H), ("b.cpp", U_B), ("c.cpp", U_C)],
        &[("fwd.h", FWD_H_POST)],
        &[("b.cpp", &[]), ("c.cpp", &[])],
    );
    let (out, lines) = run.written("", Collisions::NotChecked);
    let dep = run.key("legacy::Dep");
    assert!(out.stay_set.contains(&dep));
    assert_eq!(body(lines.checked_text()), "relocate legacy => :: acme\n");
    assert_eq!(lines.declared_as(EntityRef::Key(dep)), None);
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
}

// ---------------------------------------------------------------------------
// D0 end to end: an S1 entity some observer sees only by inclusion is kept

#[test]
fn kept_only_by_inclusion_verifies() {
    // `own2.h` (owned) is reached only through read-only `dep/dep.h`;
    // `legacy::ByInc` is a dependency's there by the per-inclusion rule alone,
    // and counted as a member (spec/verify.md §9.2): kept. `legacy::G` has a
    // declaration in `dep/dep.h` itself: not kept.
    let dep = "#include \"../own2.h\"\n#include \"../own3.h\"\nnamespace legacy { struct G { int g; }; }\n";
    let own2 = "namespace legacy { struct ByInc { int b; }; }\n";
    let own3 = "namespace legacy { struct G; }\n";
    let a = "#include \"dep/dep.h\"\nnamespace legacy { struct Mv {}; }\n";
    let a_post = "#include \"dep/dep.h\"\nnamespace acme { struct Mv {}; }\n";
    let run = Run::new(
        "kept-only-by-inclusion",
        &[("dep/dep.h", dep), ("own2.h", own2), ("own3.h", own3), ("a.cpp", a)],
        &[("a.cpp", a_post)],
        &[("a.cpp", &[])],
    );
    let (_, lines) = run.written("", Collisions::NotChecked);
    assert_eq!(body(lines.checked_text()), "relocate legacy => :: acme\nkept legacy::ByInc\n");
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
    let (summary, verdict) = run.verify(&with_kept(&lines, vec![]));
    assert_eq!(verdict, RunVerdict::NotVerified, "{summary}");
    assert!(summary.contains("direct 1"), "{summary}");
}

// ---------------------------------------------------------------------------
// `existing-program-wide`

#[test]
fn existing_program_wide() {
    let pre =
        "namespace acme { struct R { int r; }; }\nnamespace legacy { struct M { int m; }; }\n";
    let post = "namespace acme { struct R { int r; }; }\nnamespace acme { struct M { int m; }; }\n";
    let run = Run::new("existing-pw", &[("a.cpp", pre)], &[("a.cpp", post)], &[("a.cpp", &[])]);
    let out = run.fold_with("");
    let err = run.lines(&out, Collisions::NotChecked).unwrap_err();
    assert!(matches!(err, WriteError::CollisionsNotChecked { movers: 1, .. }), "{err}");
    let (_, lines) = run.written("", checked(&[]));
    assert_eq!(body(lines.checked_text()), "relocate legacy => :: acme\nexisting acme::R\n");
    assert_eq!(lines.declared().existing(), &[run.key("acme::R")]);
    assert!(lines.declared().existing_local().is_empty());
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
    // Without it, `acme::R` is mapped by the rule and differs.
    let none = lines.declared().clone().with_existing(vec![], vec![]).unwrap();
    let (summary, verdict) = run.verify(&none);
    assert_eq!(verdict, RunVerdict::NotVerified, "{summary}");
}

// ---------------------------------------------------------------------------
// `existing-local-by-file` (variant: the same key local in two files)

#[test]
fn existing_local_by_file() {
    let a = "namespace acme { static int s() { return 1; } }\nnamespace legacy { struct M {}; }\n\
             int ua() { return acme::s(); }\n";
    let a_post = "namespace acme { static int s() { return 1; } }\nnamespace acme { struct M {}; }\n\
                  int ua() { return acme::s(); }\n";
    let b = "namespace acme { static int s() { return 2; } }\nint ub() { return acme::s(); }\n";
    let run = Run::new(
        "existing-local",
        &[("a.cpp", a), ("b.cpp", b)],
        &[("a.cpp", a_post)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let (_, lines) = run.written("", checked(&[]));
    assert_eq!(body(lines.checked_text()), "relocate legacy => :: acme\nexisting acme::s()\n");
    let s = run.key("acme::s()");
    assert!(lines.declared().existing().is_empty());
    let local: Vec<(Digest, Vec<u8>)> =
        lines.declared().existing_local().iter().map(|e| (e.key, e.file.clone())).collect();
    assert_eq!(local, vec![(s, run.path("a.cpp")), (s, run.path("b.cpp"))]);
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
    // Mutation 3 (a local resident listed program-wide): not verified.
    let pw = lines.declared().clone().with_existing(vec![s], vec![]).unwrap();
    let (summary, verdict) = run.verify(&pw);
    assert_eq!(verdict, RunVerdict::NotVerified, "{summary}");
}

// ---------------------------------------------------------------------------
// `probe-abort-indeterminate` (variant: in one observer of several)

#[test]
fn probe_abort_indeterminate() {
    let a = "namespace acme { int r() { return 0; } }\n\
             namespace legacy {\n  int g() { return 2; }\n  \
             template <class T> static auto f(T t) -> decltype([] { return 1; }(), t.size());\n}\n\
             int u() { return acme::r() + legacy::g(); }\n";
    let a_post = "namespace acme { int r() { return 0; } }\n\
                  namespace acme {\n  int g() { return 2; }\n  \
                  template <class T> static auto f(T t) -> decltype([] { return 1; }(), t.size());\n}\n\
                  int u() { return acme::r() + acme::g(); }\n";
    let b = "namespace legacy { struct B {}; }\n";
    let b_post = "namespace acme { struct B {}; }\n";
    let run = Run::new(
        "probe-abort",
        &[("a.cpp", a), ("b.cpp", b)],
        &[("a.cpp", a_post), ("b.cpp", b_post)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let (_, lines) = run.written("", checked(&[]));
    assert_eq!(body(lines.checked_text()), "relocate legacy => :: acme\nexisting acme::r()\n");
    let (summary, verdict) = run.verify(lines.declared());
    assert_ne!(verdict, RunVerdict::Verified, "{summary}");
    // The unit whose probe aborts is indeterminate, never verified.
    assert!(summary.contains("a.cpp: Mismatch [Indeterminate "), "{summary}");
    assert!(summary.contains("b.cpp: Verified"), "{summary}");
}

// ---------------------------------------------------------------------------
// Variants (the brief's list)

/// What one variant gave: the lines read back (`Ok` with the body when they
/// read back to the writer's `Declared`, `Err` with the cause otherwise)
/// and the last line of the run's verify summary with the writer's
/// `Declared` (empty if nothing was written).
struct Variant {
    back: Result<String, String>,
    run: String,
}

/// A one-file run `pre` -> `post` under `policy`, with the entities named
/// `pins` (fact names) pinned.
fn one_file(name: &str, pre: &str, post: &str, policy: &str, pins: &[&str]) -> Variant {
    let run = Run::new(name, &[("a.cpp", pre)], &[("a.cpp", post)], &[("a.cpp", &[])]);
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse(policy).unwrap();
    opts.pins = pins.iter().map(|n| run.key(n)).collect();
    opts.pins.sort();
    let out = match fold(&run.shards, &run.blobs, &run.sources, &mut opts) {
        Ok(o) => o,
        Err(e) => return Variant { back: Err(format!("fold: {e}")), run: String::new() },
    };
    let lines = match run.lines(&out, checked(&[])) {
        Ok(l) => l,
        Err(e) => return Variant { back: Err(format!("writer: {e}")), run: String::new() },
    };
    eprintln!("--- lines {name}\n{}", lines.checked_text());
    let back = match run.read_back(lines.checked_text()) {
        Ok(d) if &d == lines.declared() => Ok(body(lines.checked_text())),
        Ok(d) => Err(format!("read back to another Declared: {d:?}")),
        Err(e) => Err(format!("read back: {e}")),
    };
    let (summary, _) = run.verify(lines.declared());
    Variant { back, run: summary.lines().last().unwrap_or("").to_owned() }
}

const VERIFIED: &str = "run: Verified stale 0 unused 0";

/// A name variant: its label, pre and post sources, policy, pins and the
/// body of the lines it writes.
type NameCase<'a> = (&'a str, &'a str, &'a str, &'a str, &'a [&'a str], &'a str);

#[test]
fn variant_names_operators_udl_template_ids_anonymous() {
    // Names that need care in the text: operators, a literal operator, a
    // template id, an unnamed namespace, a function template's name.
    let cases: &[NameCase] = &[
        (
            "operator",
            "namespace legacy { struct S {}; bool operator==(const S &, const S &); struct Mv {}; }\n",
            "namespace legacy { struct S {}; bool operator==(const S &, const S &); }\nnamespace acme { struct Mv {}; }\n",
            "stay legacy::S\n",
            &[],
            "relocate legacy => :: acme\nkept legacy::S\nkept legacy::operator==(const legacy::S &, const legacy::S &)\n",
        ),
        (
            "udl",
            "namespace legacy { int operator\"\"_x(unsigned long long); struct Mv {}; }\n",
            "namespace legacy { int operator\"\"_x(unsigned long long); }\nnamespace acme { struct Mv {}; }\n",
            "",
            &[],
            "relocate legacy => :: acme\nkept legacy::operator\"\"_x(unsigned long long)\n",
        ),
        (
            "class-template-id",
            "namespace legacy { template <class T> struct Tc {}; template <> struct Tc<int> {}; struct Mv {}; }\n",
            "namespace legacy { template <class T> struct Tc {}; template <> struct Tc<int> {}; }\nnamespace acme { struct Mv {}; }\n",
            "stay legacy::Tc\n",
            &[],
            "relocate legacy => :: acme\nkept legacy::Tc\nkept legacy::Tc<int>\n",
        ),
        (
            "anonymous-namespace",
            "namespace legacy { namespace { struct AnonP {}; } struct Mv {}; }\n",
            "namespace legacy { namespace { struct AnonP {}; } }\nnamespace acme { struct Mv {}; }\n",
            "stay legacy::(anonymous namespace)::AnonP\n",
            &[],
            "relocate legacy => :: acme\nkept legacy::(anonymous namespace)::AnonP\n",
        ),
        (
            "macro-expansion-stayer",
            "#define DECL_ONLY(n) int n(int);\nnamespace legacy { DECL_ONLY(dm) struct Mv {}; }\n",
            "#define DECL_ONLY(n) int n(int);\nnamespace legacy { DECL_ONLY(dm) }\nnamespace acme { struct Mv {}; }\n",
            "",
            &[],
            "relocate legacy => :: acme\nkept legacy::dm(int)\n",
        ),
        (
            "alias-and-using-declaration-of-mover",
            "namespace legacy { namespace in { struct M {}; } using in::M; using MA = in::M; }\n",
            "namespace acme { namespace in { struct M {}; } using in::M; using MA = in::M; }\n",
            "",
            &[],
            "relocate legacy => :: acme\n",
        ),
    ];
    let mut failed = String::new();
    for (name, pre, post, policy, pins, want) in cases {
        let v = one_file(&format!("names-{name}"), pre, post, policy, pins);
        if v.back.as_deref() != Ok(*want) || v.run != VERIFIED {
            let _ = writeln!(failed, "{name}: {:?} | {}", v.back, v.run);
        }
    }
    assert!(failed.is_empty(), "{failed}");
}

#[test]
fn variant_function_templates_read_back() {
    // SF3 (FR1): a function template is named as the records name it
    // (`spec/verify.md` §6.1), with its head and parameters; the fact's
    // display name `legacy::tf` names no unit.
    let v = one_file(
        "names-function-template",
        "namespace legacy { template <class T> int tf(T) { return 0; } struct Mv {}; }\n",
        "namespace legacy { template <class T> int tf(T) { return 0; } }\nnamespace acme { struct Mv {}; }\n",
        "",
        &["legacy::tf"],
    );
    assert_eq!(
        v.back.as_deref(),
        Ok(
            "relocate legacy => :: acme\nkept template <class> int legacy::tf(type-parameter-0-0)\n"
        )
    );
    assert_eq!(v.run, VERIFIED);
    // Two overloads of one display name, both kept: one line each.
    let v = one_file(
        "names-function-template-overloads",
        "namespace legacy { template <class T> int tf(T) { return 0; }\n\
         template <class T> int tf(T *) { return 1; } struct Mv {}; }\n",
        "namespace legacy { template <class T> int tf(T) { return 0; }\n\
         template <class T> int tf(T *) { return 1; } }\nnamespace acme { struct Mv {}; }\n",
        "stay legacy::tf\n",
        &[],
    );
    assert_eq!(
        v.back.as_deref(),
        Ok(
            "relocate legacy => :: acme\nkept template <class> int legacy::tf(type-parameter-0-0 *)\n\
            kept template <class> int legacy::tf(type-parameter-0-0)\n"
        )
    );
    assert_eq!(v.run, VERIFIED);
}

#[test]
fn variant_function_template_overloads_one_stayer() {
    // An overload set of function templates with one stayer (pinned by its
    // key): the stayer's line names it alone; the other overload moves.
    let pre = "namespace legacy { template <class T> int tf(T) { return 0; }\n\
               template <class T> int tf(T *) { return 1; } struct Mv {}; }\n";
    let post = "namespace legacy { template <class T> int tf(T *) { return 1; } }\n\
                namespace acme { template <class T> int tf(T) { return 0; } struct Mv {}; }\n";
    let run = Run::new("ft-one-stayer", &[("a.cpp", pre)], &[("a.cpp", post)], &[("a.cpp", &[])]);
    let stays = run.record_key("template <class> int legacy::tf(type-parameter-0-0 *)");
    let out = run.fold_opts("", vec![stays], Vec::new());
    let lines = run.lines(&out, Collisions::NotChecked).unwrap();
    assert_eq!(&run.read_back(lines.checked_text()).unwrap(), lines.declared());
    assert_eq!(
        body(lines.checked_text()),
        "relocate legacy => :: acme\nkept template <class> int legacy::tf(type-parameter-0-0 *)\n"
    );
    assert_eq!(lines.declared().kept(), &[stays]);
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
}

#[test]
fn variant_kept_signature_names_a_mover_reads_back() {
    // SF3 (FR1): a kept function whose parameter type moves. `kept` is
    // resolved in the post-images under the rules, where its name is
    // `legacy::takes(acme::Mv)`, and that is the text.
    let v = one_file(
        "names-kept-signature-mover",
        "namespace legacy { struct Mv {}; int takes(Mv); }\n",
        "namespace acme { struct Mv {}; }\nnamespace legacy { int takes(acme::Mv); }\n",
        "",
        &[],
    );
    assert_eq!(v.back.as_deref(), Ok("relocate legacy => :: acme\nkept legacy::takes(acme::Mv)\n"));
    assert_eq!(v.run, VERIFIED);
}

#[test]
fn variant_extern_c_declared_only_fold_refuses() {
    // An `extern "C"` function declared, not defined, inside `legacy` in an
    // owned file: S2 holds it, and no members fact records it (its parent is
    // `c_linkage`): the fold fails closed (`unit_unknown`, WP-175), before the
    // writer. Pinned here as found.
    let v = one_file(
        "names-extern-c",
        "namespace legacy { extern \"C\" int c_fn(int); struct Mv {}; }\n",
        "namespace legacy { extern \"C\" int c_fn(int); }\nnamespace acme { struct Mv {}; }\n",
        "",
        &[],
    );
    let back = v.back.unwrap_err();
    assert!(back.starts_with("fold: fold: unit_unknown: owned stay-set unit "), "{back}");
}

#[test]
fn variant_alias_and_using_declaration_declared_relocated() {
    let pre = "namespace legacy { namespace in { struct M {}; } using in::M; using MA = in::M; }\n";
    let post = "namespace acme { namespace in { struct M {}; } using in::M; using MA = in::M; }\n";
    let run = Run::new("alias-using", &[("a.cpp", pre)], &[("a.cpp", post)], &[("a.cpp", &[])]);
    let (_, lines) = run.written("", Collisions::NotChecked);
    let names = run.names();
    let mut seen = Vec::new();
    for (k, n) in &names.entities {
        let at = lines.declared_as(EntityRef::Key(*k)).unwrap();
        assert_eq!((at.declaration, at.line), (Declaration::Relocated, 2), "{}", n.name);
        seen.push(format!("{} {}", n.kind.name(), n.name));
    }
    seen.sort();
    assert!(
        seen.iter().any(|s| s.starts_with("type_alias ") || s.starts_with("alias ")),
        "{seen:?}"
    );
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
}

#[test]
fn variant_resident_in_header_included_by_owned_and_readonly() {
    // `to.h` (owned) declares a local resident; `a.cpp` includes it, `b.cpp`
    // only through read-only `dep/d.h`. Kind 5 lists it (local @`to.h`);
    // `slip declare` refuses its `existing` line (a declaration of it is in
    // a read-only file's inclusion): the writer refuses at that line
    // (`text_reads_back_wrong`) rather than write a text that does not
    // read back.
    let to = "#pragma once\nnamespace acme { static int hs() { return 1; } }\n";
    let d = "#include \"../to.h\"\n";
    let a =
        "#include \"to.h\"\nnamespace legacy { struct Mv {}; }\nint ua() { return acme::hs(); }\n";
    let a_post =
        "#include \"to.h\"\nnamespace acme { struct Mv {}; }\nint ua() { return acme::hs(); }\n";
    let b = "#include \"dep/d.h\"\nint ub() { return acme::hs(); }\n";
    let run = Run::new(
        "resident-owned-and-readonly",
        &[("to.h", to), ("dep/d.h", d), ("a.cpp", a), ("b.cpp", b)],
        &[("a.cpp", a_post)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let out = run.fold_with("");
    let hs = run.key("acme::hs()");
    let local: Vec<(Digest, Vec<u8>)> =
        out.residents.existing_local.iter().map(|e| (e.key, e.file.clone())).collect();
    assert_eq!(local, vec![(hs, run.path("to.h"))]);
    let err = run.lines(&out, checked(&[])).unwrap_err();
    let WriteError::TextReadsBackWrong { line, text, detail } = &err else { panic!("{err}") };
    assert_eq!((*line, text.as_str()), (Some(3), "existing acme::hs()"), "{err}");
    assert!(detail.contains("dependency entity"), "{err}");
}

// ---------------------------------------------------------------------------
// MF1 (FR1): every line is read back through `slip declare`'s resolver

/// The review's tree: `legacy::tf` is a function template that stays, and
/// a dependency declares the namespace `legacy::tf`.
fn tf_run(name: &str) -> Run {
    let a = "namespace legacy { template <class T> int tf(T) { return 0; } struct Mv {}; }\n\
             int ua() { return legacy::tf(1); }\n";
    let a_post = "namespace legacy { template <class T> int tf(T) { return 0; } }\n\
                  namespace acme { struct Mv {}; }\nint ua() { return legacy::tf(1); }\n";
    let d = "#pragma once\nnamespace legacy { namespace tf { struct Z {}; } }\n";
    let b = "#include \"dep/d.h\"\nint ub() { return sizeof(legacy::tf::Z); }\n";
    Run::new(
        name,
        &[("a.cpp", a), ("b.cpp", b), ("dep/d.h", d)],
        &[("a.cpp", a_post)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    )
}

#[test]
fn text_naming_a_dependency_namespace_refused() {
    // The review's MF1: `kept legacy::tf` (the fact's display name) reads
    // back to the dependency's namespace. Given that text, the writer
    // refuses at the line, naming both keys.
    let run = tf_run("mf1-tf-display");
    let out = run.fold_with("stay legacy::tf\n");
    let tf = run.key("legacy::tf");
    let instead = BTreeMap::from([(tf, "legacy::tf".to_owned())]);
    let err = run.lines_via(&out, Collisions::NotChecked, &instead).unwrap_err();
    let WriteError::TextReadsBackWrong { line, text, detail } = &err else { panic!("{err}") };
    assert_eq!((*line, text.as_str()), (Some(3), "kept legacy::tf"), "{err}");
    let ns = run.record_key("legacy::tf");
    assert!(detail.contains(&format!("{ns}")) && detail.contains(&format!("{tf}")), "{err}");
    assert!(err.to_string().contains("text_reads_back_wrong"), "{err}");
}

#[test]
fn text_from_the_records_reads_back_and_verifies() {
    // The same tree through the resolver: the records' name, which reads
    // back to the template alone, and the run verifies.
    let run = tf_run("mf1-tf-records");
    let (_, lines) = run.written("stay legacy::tf\n", Collisions::NotChecked);
    assert_eq!(
        body(lines.checked_text()),
        "relocate legacy => :: acme\nkept template <class> int legacy::tf(type-parameter-0-0)\n"
    );
    assert_eq!(lines.declared().kept(), &[run.key("legacy::tf")]);
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
}

#[test]
fn text_naming_no_unit_refused() {
    // A text no unit has: `slip declare` refuses the line, and so does the
    // writer, at that line.
    let run = tf_run("mf1-no-unit");
    let out = run.fold_with("stay legacy::tf\n");
    let instead = BTreeMap::from([(run.key("legacy::tf"), "legacy::no_such".to_owned())]);
    let err = run.lines_via(&out, Collisions::NotChecked, &instead).unwrap_err();
    assert!(
        matches!(&err, WriteError::TextReadsBackWrong { line: Some(3), text, .. } if text == "kept legacy::no_such"),
        "{err}"
    );
}

#[test]
fn text_naming_another_entity_of_the_same_kind_refused_at_its_line() {
    // The kept `legacy::k1(int)` given the text of the mover `m(int)` as the
    // post-images name it (`acme::m(int)`, a function too): the line reads
    // back to the mover. Refused at that line, not only as a whole.
    let a = "namespace legacy { int k1(int); int m(int) { return 1; } }\n";
    let a_post = "namespace legacy { int k1(int); }\nnamespace acme { int m(int) { return 1; } }\n";
    let run = Run::new("mf1-same-kind", &[("a.cpp", a)], &[("a.cpp", a_post)], &[("a.cpp", &[])]);
    let out = run.fold_with("");
    let k1 = run.key("legacy::k1(int)");
    let instead = BTreeMap::from([(k1, "acme::m(int)".to_owned())]);
    let err = run.lines_via(&out, Collisions::NotChecked, &instead).unwrap_err();
    let WriteError::TextReadsBackWrong { line, text, detail } = &err else { panic!("{err}") };
    assert_eq!((*line, text.as_str()), (Some(3), "kept acme::m(int)"), "{err}");
    let m = run.key("legacy::m(int)");
    assert!(detail.contains(&format!("{m}")) && detail.contains(&format!("{k1}")), "{err}");
}

// ---------------------------------------------------------------------------
// SF3 (FR1): names under inline namespaces

#[test]
fn variant_std_inline_namespace_names() {
    // libc++'s shape: every entity under `inline namespace __1`, in both
    // roots. The records name the inline namespace; each line reads back.
    let a = "namespace legacy { inline namespace __1 { struct K {}; int kf(int); struct Mv {};\n\
             template <class T> int kt(T) { return 0; } } }\n\
             int ua() { return sizeof(legacy::K) + legacy::kf(1) + legacy::kt(1); }\n";
    let a_post = "namespace legacy { inline namespace __1 { struct K {}; int kf(int);\n\
                  template <class T> int kt(T) { return 0; } } }\n\
                  namespace acme { inline namespace __1 { struct Mv {}; } }\n\
                  int ua() { return sizeof(legacy::K) + legacy::kf(1) + legacy::kt(1); }\n";
    let r = "namespace acme { inline namespace __1 { struct R {}; int rf(int) { return 1; } } }\n\
             int ur() { return sizeof(acme::R) + acme::rf(1); }\n";
    let run = Run::new(
        "std-inline",
        &[("a.cpp", a), ("r.cpp", r)],
        &[("a.cpp", a_post)],
        &[("a.cpp", &[]), ("r.cpp", &[])],
    );
    let (_, lines) = run.written("stay legacy::K\nstay legacy::kt\n", checked(&[]));
    assert_eq!(
        body(lines.checked_text()),
        "relocate legacy => :: acme\nkept legacy::__1::K\nkept legacy::__1::kf(int)\n\
         kept template <class> int legacy::__1::kt(type-parameter-0-0)\n\
         existing acme::__1::R\nexisting acme::__1::rf(int)\n"
    );
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
}

#[test]
fn variant_inline_namespace_kept_beside_dependency_same_text() {
    // Owned `legacy::v1::k(int)` (declared only: S2) beside a dependency's
    // `legacy::k(int)`: one display text, two records' names.
    let d = "#pragma once\nnamespace legacy { int k(int); }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { inline namespace v1 { int k(int); } struct Mv {}; }\n";
    let a_post = "#include \"dep/d.h\"\nnamespace legacy { inline namespace v1 { int k(int); } }\n\
                  namespace acme { struct Mv {}; }\n";
    let run = Run::new(
        "inline-beside-dep",
        &[("dep/d.h", d), ("a.cpp", a)],
        &[("a.cpp", a_post)],
        &[("a.cpp", &[])],
    );
    let (_, lines) = run.written("", Collisions::NotChecked);
    assert_eq!(body(lines.checked_text()), "relocate legacy => :: acme\nkept legacy::v1::k(int)\n");
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
}

#[test]
fn variant_shared_text_across_tus() {
    // A dependency's namespace, a class, a variable and a function template,
    // one text `legacy::st` across four TUs; the three owned ones stay.
    let run = Run::new(
        "shared-text",
        &[
            ("dep/d.h", "#pragma once\nnamespace legacy { namespace st { struct Z {}; } }\n"),
            ("a.cpp", "#include \"dep/d.h\"\nint ua() { return sizeof(legacy::st::Z); }\n"),
            (
                "b.cpp",
                "namespace legacy { struct st { int b; }; }\nint ub() { return sizeof(legacy::st); }\n",
            ),
            ("c.cpp", "namespace legacy { int st = 1; }\nint uc() { return legacy::st; }\n"),
            (
                "d.cpp",
                "namespace legacy { template <class T> int st(T) { return 0; } }\nint ud() { return legacy::st(1); }\n",
            ),
            ("mv.cpp", "namespace legacy { struct Mv {}; }\nlegacy::Mv mv;\n"),
        ],
        &[("mv.cpp", "namespace acme { struct Mv {}; }\nacme::Mv mv;\n")],
        &[("a.cpp", &[]), ("b.cpp", &[]), ("c.cpp", &[]), ("d.cpp", &[]), ("mv.cpp", &[])],
    );
    let (_, lines) = run.written("stay legacy::st\n", Collisions::NotChecked);
    assert_eq!(
        body(lines.checked_text()),
        "relocate legacy => :: acme\nkept [class] legacy::st\nkept [variable] legacy::st\n\
         kept template <class> int legacy::st(type-parameter-0-0)\n"
    );
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
}

#[test]
fn kept_two_local_stayers_of_one_key() {
    // WP-175's case 5 with both `static int helper()` pinned (moved here from
    // `relocate_fold`'s `writer_refuses_local_kept_beside_mover_case5`, whose
    // refusal half stays there): one `kept` line for the raw key, read back.
    let a = "namespace legacy {\nstatic int helper() { return 1; }\nstruct A {};\n}\n";
    let b = "namespace legacy {\nstatic int helper() { return 2; }\nstruct B {};\n}\n";
    let a_post = "namespace legacy {\nstatic int helper() { return 1; }\n}\nnamespace acme {\nstruct A {};\n}\n";
    let b_post = "namespace legacy {\nstatic int helper() { return 2; }\n}\nnamespace acme {\nstruct B {};\n}\n";
    let run = Run::new(
        "case5-both-pinned",
        &[("a.cpp", a), ("b.cpp", b)],
        &[("a.cpp", a_post), ("b.cpp", b_post)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let raw = run.key("legacy::helper()");
    let mut pins: Vec<Digest> = ["a.cpp", "b.cpp"]
        .iter()
        .map(|f| slip_model::migrate::local_unit_key(&raw, &run.path(f)))
        .collect();
    pins.sort();
    let out = run.fold_opts("", pins, Vec::new());
    let lines = run.lines(&out, Collisions::NotChecked).unwrap();
    assert_eq!(&run.read_back(lines.checked_text()).unwrap(), lines.declared());
    assert_eq!(lines.declared().kept(), &[raw]);
    assert_eq!(body(lines.checked_text()), "relocate legacy => :: acme\nkept legacy::helper()\n");
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
}

// ---------------------------------------------------------------------------
// MF2 and SF6 (FR1): residents

#[test]
fn resident_program_wide_and_local_by_configuration_refused() {
    // The review's r2-q3k: `-DLOCAL` makes `acme::pl` static in one
    // observer. The fold lists it in both classes; the writer refuses
    // (`resident_in_two_classes`).
    let h =
        "#pragma once\nnamespace acme {\n#ifdef LOCAL\nstatic\n#endif\nint pl() { return 1; }\n}\n";
    let run = Run::new(
        "two-classes",
        &[
            ("h.h", h),
            ("a.cpp", "#include \"h.h\"\nint ua() { return acme::pl(); }\n"),
            ("mv.cpp", "namespace legacy { struct Mv {}; }\nlegacy::Mv mv;\n"),
        ],
        &[("mv.cpp", "namespace acme { struct Mv {}; }\nacme::Mv mv;\n")],
        &[("a.cpp", &["-DLOCAL"]), ("a.cpp", &[]), ("mv.cpp", &[])],
    );
    let out = run.fold_with("");
    let pl = run.key("acme::pl()");
    assert_eq!(out.residents.existing, vec![pl]);
    let local: Vec<(Digest, Vec<u8>)> =
        out.residents.existing_local.iter().map(|e| (e.key, e.file.clone())).collect();
    assert_eq!(local, vec![(pl, run.path("h.h"))]);
    let err = run.lines(&out, checked(&[])).unwrap_err();
    assert_eq!(err, WriteError::ResidentInTwoClasses { key: pl });
}

#[test]
fn resident_in_inline_namespace_verifies() {
    // Residents under `acme::v1` (inline): listed, named with `v1`, and the
    // run verifies (without them it is a finding).
    let run = Run::new(
        "inline-resident",
        &[
            (
                "a.cpp",
                "namespace acme { inline namespace v1 { struct X { int x; }; int fx() { return 1; } } }\n\
                 int ua() { return acme::fx() + sizeof(acme::X); }\n",
            ),
            ("mv.cpp", "namespace legacy { struct Mv {}; }\nlegacy::Mv mv;\n"),
        ],
        &[("mv.cpp", "namespace acme { struct Mv {}; }\nacme::Mv mv;\n")],
        &[("a.cpp", &[]), ("mv.cpp", &[])],
    );
    let (_, lines) = run.written("", checked(&[]));
    assert_eq!(
        body(lines.checked_text()),
        "relocate legacy => :: acme\nexisting acme::v1::X\nexisting acme::v1::fx()\n"
    );
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
    let none = lines.declared().clone().with_existing(vec![], vec![]).unwrap();
    let (summary, verdict) = run.verify(&none);
    assert_ne!(verdict, RunVerdict::Verified, "{summary}");
}

// ---------------------------------------------------------------------------
// SF4 (FR1): `declared_as` of what the facts do not list is unknown

#[test]
fn declared_as_unknown_for_what_the_facts_do_not_list() {
    // Under `from`: a nested namespace, a using-declaration (and its
    // shadow), a using-enum, a namespace alias and a using-directive. The
    // `relocate` line relocates them all, but no fact lists them: the
    // answer is `None` (unknown: the consumer refuses), program-wide and
    // local alike. The listed entities are `Relocated`; the run verifies.
    let d = "#pragma once\nnamespace dep { struct DX {}; enum class DE { da }; }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { namespace nest { struct N {}; } using dep::DX;\n\
             using enum dep::DE; namespace NA = nest; using namespace dep; struct Mv {}; }\n\
             int ua() { return sizeof(legacy::DX) + sizeof(legacy::NA::N) + (int)legacy::da; }\n";
    let a_post = "#include \"dep/d.h\"\nnamespace acme { namespace nest { struct N {}; } using dep::DX;\n\
                  using enum dep::DE; namespace NA = nest; using namespace dep; struct Mv {}; }\n\
                  int ua() { return sizeof(acme::DX) + sizeof(acme::NA::N) + (int)acme::da; }\n";
    let run =
        Run::new("sf4", &[("dep/d.h", d), ("a.cpp", a)], &[("a.cpp", a_post)], &[("a.cpp", &[])]);
    let (_, lines) = run.written("", Collisions::NotChecked);
    assert_eq!(body(lines.checked_text()), "relocate legacy => :: acme\n");
    let file = run.path("a.cpp");
    for name in [
        "legacy::nest",
        "legacy::<using dep::DX>",
        "legacy::<shadow dep::DX>",
        "legacy::<using_enum dep::DE>",
        "legacy::NA",
        "legacy::<using_directive dep>",
    ] {
        let k = run.record_key(name);
        assert_eq!(lines.declared_as(EntityRef::Key(k)), None, "{name}");
        assert_eq!(lines.declared_as(EntityRef::Local { key: k, file: &file }), None, "{name}");
    }
    for name in ["legacy::nest::N", "legacy::Mv"] {
        let at = lines.declared_as(EntityRef::Key(run.key(name))).unwrap();
        assert_eq!((at.declaration, at.line), (Declaration::Relocated, 2), "{name}");
    }
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
}

#[test]
fn variant_resident_collides_with_mover_in_one_view() {
    // `a.cpp` has the resident `acme::W`, `b.cpp` the mover `legacy::W`: they
    // collide only in a program that sees both (S5, given by the test). Not
    // pinned, the writer refuses; pinned (S5's consequence), both are listed
    // and the run verifies.
    let src_a = "namespace acme { struct W { int a; }; }\nint ua() { return sizeof(acme::W); }\n";
    let src_b =
        "namespace legacy { struct W { int b; }; }\nint ub() { return sizeof(legacy::W); }\n";
    let b_post_moved =
        "namespace acme { struct W { int b; }; }\nint ub() { return sizeof(acme::W); }\n";
    let run = Run::new(
        "resident-collides-one-view",
        &[("a.cpp", src_a), ("b.cpp", src_b)],
        &[("b.cpp", b_post_moved)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let (m, r) = (run.key("legacy::W"), run.key("acme::W"));
    let col = [Collision { mover: m, resident: r }];
    let out = run.fold_with("");
    let err = run.lines(&out, checked(&col)).unwrap_err();
    assert_eq!(err, WriteError::ResidentCollidesWithMover { mover: m, resident: r });

    let b_post_kept = src_b;
    let run = Run::new(
        "resident-collides-one-view-pinned",
        &[("a.cpp", src_a), ("b.cpp", src_b)],
        &[("b.cpp", b_post_kept)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let out = run.fold_opts("", vec![m], Vec::new());
    let lines = run.lines(&out, checked(&col)).unwrap();
    assert_eq!(lines.declared(), &run.read_back(lines.checked_text()).unwrap());
    assert_eq!(
        body(lines.checked_text()),
        "relocate legacy => :: acme\nkept legacy::W\nexisting acme::W\n"
    );
    let (summary, verdict) = run.verify(lines.declared());
    assert_eq!(verdict, RunVerdict::Verified, "{summary}");
}
