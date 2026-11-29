//! WP-188 (G-str, `OVLY` 2) end-to-end verification tests covering every pair
//! of `docs/design/notes/m4-trusted-base-gaps.md` §6.3, adversarial variants,
//! and the KG5/STOP-condition probe.
//!
//! Each test runs through the real map task (`MapTask`), real `OVLY` v2 overlay
//! (built via `slip_apply::build` or hand-crafted for adversarial/fault cases),
//! real verify task (`verify_job::verify`), and real `slip_verify::run::Report`.

mod common;

use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use slip_cli::image::{Image, RootMap};
use slip_cli::verify_job::{Params, verify};
use slip_cli::worker::MapTask;
use slip_digest::map::with_input;
use slip_digest::query::Keys;
use slip_digest::{
    Detail, Options, ReadOnly, Relax, RelaxSide, RelaxTables, digest, digest_relaxed,
    markable_edits_from_overlay,
};
use slip_exec::store::{Access, Object, Store};
use slip_exec::worker::{Job, Post, PostImage, Task};
use slip_model::declared::Declared;
use slip_model::edits::{Piece, tiers};
use slip_model::editset::{Edit, EditSet, SCHEME, SetInsertions, SetState};
use slip_model::formats::content_id;
use slip_model::hash::content_digest;
use slip_model::keys::{KeyKind, Name, Parent, Rule};
use slip_model::overlay::{Content, Obligation, Overlay, OverlayFile, OverlaySpan};
use slip_model::transform::Ownership;
use slip_model::verdict::{FindingKind, VerdictKind};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Shard, Status};
use slip_verify::guards::SPANS_MISMATCH_REASON;
use slip_verify::run::{Header, MapShard, Report, RunVerdict, State};

const ROUND: u64 = 1;

fn state_count(rep: &Report, state: State) -> u64 {
    let idx = State::ALL.iter().position(|&s| s == state).unwrap();
    rep.states()[idx]
}

fn bytes(p: &Path) -> Vec<u8> {
    p.as_os_str().as_bytes().to_vec()
}

fn content(b: &[u8]) -> Content {
    Content { size: b.len() as u64, content: content_digest(b) }
}

fn rename_ns(from: &str, to: &str) -> Rule {
    Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(from.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(to.as_bytes().to_vec()),
    }
}

fn rename_func(ns_key: Digest, from: &str, to: &str) -> Rule {
    Rule {
        parent: Parent::Unit(ns_key),
        kind: KeyKind::Function,
        name: Name::Identifier(from.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Unit(ns_key),
        to_name: Name::Identifier(to.as_bytes().to_vec()),
    }
}

struct Disk;

impl slip_apply::Files for Disk {
    fn read(&self, path: &[u8]) -> std::io::Result<Vec<u8>> {
        std::fs::read(std::ffi::OsStr::from_bytes(path))
    }

    fn identity(&self, path: &[u8]) -> std::io::Result<Option<(u64, u64)>> {
        slip_apply::Files::identity(&slip_cli::transform::store::DiskFiles, path)
    }
}

/// Self-contained test fixture with a subject directory, optional post tree,
/// and store.
struct Fx {
    base: PathBuf,
    subject: PathBuf,
    post: PathBuf,
    store: Store,
    plan_id: Digest,
}

impl Drop for Fx {
    fn drop(&mut self) {
        for _ in 0..3 {
            if std::fs::remove_dir_all(&self.base).is_ok() || !self.base.exists() {
                return;
            }
        }
    }
}

impl Fx {
    fn new(name: &str, files: &[(&str, &str)]) -> Fx {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let base = common::work_root().join(format!("wp188-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let base = std::fs::canonicalize(&base).unwrap();
        let subject = base.join("s");
        let post = base.join("p");
        std::fs::create_dir_all(&subject).unwrap();
        std::fs::create_dir_all(&post).unwrap();
        for (rel, text) in files {
            let p = subject.join(rel);
            if let Some(dir) = p.parent() {
                std::fs::create_dir_all(dir).unwrap();
            }
            std::fs::write(&p, text).unwrap();
            let pp = post.join(rel);
            if let Some(dir) = pp.parent() {
                std::fs::create_dir_all(dir).unwrap();
            }
            std::fs::write(&pp, text).unwrap();
        }
        let store = Store::open(&base.join("store"), Access::Shared).unwrap();
        Fx { base, subject, post, store, plan_id: Digest([0x18; 32]) }
    }

    fn path(&self, rel: &str) -> Vec<u8> {
        bytes(&self.subject.join(rel))
    }

    fn observer(&self, main: &str, extra_flags: &[&str], entry: u64) -> Observer {
        let mut argv: Vec<Vec<u8>> = vec![
            b"c++".to_vec(),
            b"-std=c++20".to_vec(),
            format!("-I{}", self.subject.display()).into_bytes(),
        ];
        argv.extend(extra_flags.iter().map(|s| s.as_bytes().to_vec()));
        argv.push(self.path(main));
        let cmd = Command { directory: bytes(&self.subject), argv, env: Vec::new() };
        let main_bytes = std::fs::read(self.subject.join(main)).unwrap();
        let main_ref = FileRef {
            path: self.path(main),
            size: main_bytes.len() as u64,
            content: content_digest(&main_bytes),
        };
        let id = content_digest(&format!("{main}:{entry}:{extra_flags:?}").into_bytes());
        Observer {
            id,
            main: main_ref,
            language: Language::Cxx,
            command: cmd,
            cost_hint: 0,
            origins: vec![Origin { configuration: 0, entry }],
        }
    }

    fn job(&self, o: &Observer, phase: Phase, post: Option<Post>) -> Job {
        Job {
            store: bytes(self.store.root()),
            plan: self.plan_id,
            phase,
            round: ROUND,
            observer: o.clone(),
            transform: None,
            post,
            files: None,
        }
    }

    fn map_and_publish(&self, o: &Observer) -> (Shard, Digest) {
        let job = self.job(o, Phase::Map, None);
        let shard = MapTask::new().run(&job).unwrap();
        assert_eq!(shard.outcome.status, Status::Ok, "map failed: {:?}", shard.outcome);
        let raw = shard.to_bytes();
        let id = content_id(&raw).unwrap();
        self.store.publish_shard(&self.plan_id, Phase::Map, ROUND, &o.id, &raw).unwrap();
        (shard, id)
    }

    /// Parses observer `o`'s pre-image directly with `slip_kiln::parse_with`
    /// (with `written` and `pp_record` on) and runs `f` on the unit + subject path mapper.
    fn parse_pre<R: Send>(
        o: &Observer,
        f: impl FnOnce(&slip_kiln::Unit<'_>, &dyn Fn(&[u8]) -> Vec<u8>) -> R + Send,
    ) -> R {
        let mut opts = slip_kiln::ParseOptions::default();
        opts.written = true;
        opts.pp_record = true;
        let id_path = |p: &[u8]| p.to_vec();
        let (shard, out) = slip_kiln::parse_observer_with(o, Phase::Map, ROUND, opts, |unit| {
            assert_eq!(unit.errors(), 0, "parse_pre errors");
            f(unit, &id_path)
        })
        .unwrap();
        assert_eq!(shard.outcome.status, Status::Ok, "parse_pre status: {:?}", shard.outcome);
        out.expect("parse_pre ran")
    }

    /// Looks up the unmapped pre-image key of the entity with display name
    /// `display_name` in observer `o`.
    fn pre_key(&self, o: &Observer, target_name: &str) -> Digest {
        let _ = self;
        Self::parse_pre(o, |unit, subject| {
            with_input(unit, subject, |input| {
                let mut keys = Keys::new(input);
                let mut seen = Vec::new();
                for d in input.ast.decls.ids() {
                    let dn = slip_digest::display_name(input.ast, d);
                    if dn == target_name
                        && let Ok(k) = keys.key_id(d)
                    {
                        return k;
                    }
                    if !dn.is_empty() {
                        seen.push(dn);
                    }
                }
                panic!("pre_key: entity `{target_name}` not found; available: {seen:?}");
            })
            .unwrap()
        })
    }

    fn ownership(&self) -> Ownership {
        Ownership { owned: vec![bytes(&self.subject)], readonly: vec![], rebuilt: Vec::new() }
    }

    fn with_ownership(&self, declared: Declared) -> Declared {
        if declared.files().is_none() && !declared.rules().is_empty() {
            declared.with_files(Some(self.ownership()))
        } else {
            declared
        }
    }

    /// Builds an `OVLY` v2 overlay using `slip_apply::build` from a list of
    /// edits on `rel` where each edit replaces the exact byte span of `needle`
    /// (occurrence `occ`, 0-based) with `pieces`.
    #[allow(clippy::needless_pass_by_value)]
    fn build_overlay(
        &self,
        file_edits: &[FileEditSpec<'_>],
        keys: Vec<Digest>,
    ) -> (Overlay, Digest) {
        let mut files = Vec::new();
        let mut edits = Vec::new();
        let mut sorted_files: Vec<_> = file_edits.iter().collect();
        sorted_files.sort_by_key(|a| self.path(a.0));

        for (file_idx, (rel, specs)) in sorted_files.iter().enumerate() {
            let p = self.path(rel);
            let pre = std::fs::read(self.subject.join(rel)).unwrap();
            files.push(FileRef { path: p, size: pre.len() as u64, content: content_digest(&pre) });
            let text = std::str::from_utf8(&pre).unwrap();
            let mut file_e = Vec::new();
            for (needle, occ, pieces) in specs {
                let (lo, _) = text
                    .match_indices(needle)
                    .nth(*occ)
                    .unwrap_or_else(|| panic!("needle `{needle}` occ {occ} not found in {rel}"));
                let hi = lo + needle.len();
                file_e.push(Edit {
                    file: file_idx as u64,
                    lo: lo as u64,
                    hi: hi as u64,
                    pieces: pieces
                        .iter()
                        .map(|tp| match tp {
                            TestPiece::Lit(t) => Piece::Literal(t.as_bytes().to_vec()),
                            TestPiece::Spelled(idx, t) => {
                                Piece::Spelled { key: keys[*idx], text: t.as_bytes().to_vec() }
                            }
                        })
                        .collect(),
                    subjects: Vec::new(),
                    tiers: tiers::T0,
                    macro_site: None,
                    notes: Vec::new(),
                    observers: 1,
                    votes: 1,
                    first: Vec::new(),
                });
            }
            file_e.sort_by_key(|e| (e.lo, e.hi));
            edits.extend(file_e);
        }

        let set = EditSet {
            scheme: SCHEME,
            plan: self.plan_id,
            round: ROUND,
            transform: Digest([0x22; 32]),
            basis: Digest([0x33; 32]),
            state: SetState::Accepted,
            files,
            subjects: Vec::new(),
            rules: Vec::new(),
            edits,
            groups: Vec::new(),
            changed: Vec::new(),
            kept: Vec::new(),
            unresolved: Vec::new(),
            unresolved_reasons: Vec::new(),
            refusals: Vec::new(),
            reports: Vec::new(),
            failures: Vec::new(),
            unparsed: Vec::new(),
            counters: Vec::new(),
            instances: Vec::new(),
            insertions: SetInsertions::default(),
        };
        set.validate().unwrap();
        let set_id = content_id(&set.to_bytes()).unwrap();
        let built = slip_apply::build(&set, set_id, &Disk).unwrap();
        for (_, blob) in &built.blobs {
            self.store.publish_blob(blob).unwrap();
        }
        let ovly_bytes = built.overlay.to_bytes();
        let ovly_id = self.store.publish_object(Object::Overlay, &ovly_bytes).unwrap();
        (built.overlay, ovly_id)
    }

    fn publish_overlay(&self, overlay: &Overlay, blobs: &[&[u8]]) -> Digest {
        overlay.validate().unwrap();
        for b in blobs {
            self.store.publish_blob(b).unwrap();
        }
        self.store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap()
    }

    fn verify_overlay(
        &self,
        o: &Observer,
        ovly_id: Digest,
        overlay: &Overlay,
        declared: Declared,
    ) -> (Shard, Digest) {
        let declared = self.with_ownership(declared);
        let decl_bytes = declared.to_bytes();
        let decl_id = self.store.publish_declared(&decl_bytes).unwrap();
        let image = Image::overlay(ovly_id, Arc::new(overlay.clone()));
        let params =
            Params { pre: ROUND, declared, declared_id: decl_id, image, limit: 64, locate: 16 };
        let job = self.job(
            o,
            Phase::Verify,
            Some(Post { pre: ROUND, declared: decl_id, image: PostImage::Overlay(ovly_id) }),
        );
        let shard = verify(&self.store, &job, &params).unwrap();
        shard.validate().unwrap();
        (shard, decl_id)
    }

    fn verify_tree(&self, o: &Observer, declared: Declared) -> (Shard, Digest) {
        let declared = self.with_ownership(declared);
        let decl_bytes = declared.to_bytes();
        let decl_id = self.store.publish_declared(&decl_bytes).unwrap();
        let image =
            Image::new(vec![RootMap { subject: bytes(&self.subject), post: bytes(&self.post) }])
                .unwrap();
        let params =
            Params { pre: ROUND, declared, declared_id: decl_id, image, limit: 64, locate: 16 };
        let job = self.job(o, Phase::Verify, None);
        let shard = verify(&self.store, &job, &params).unwrap();
        shard.validate().unwrap();
        (shard, decl_id)
    }

    fn fold_overlay(
        &self,
        ovly_id: Digest,
        overlay: &Overlay,
        declared: &Declared,
        decl_id: Digest,
        strict_strings: bool,
        observers: &[(&Observer, &Shard, Digest)],
    ) -> Report {
        let declared = self.with_ownership(declared.clone());
        let header = Header {
            plan: self.plan_id,
            round: ROUND,
            declared: decl_id,
            rules: declared.rules_id(),
            image: Vec::new(),
            limit: 64,
            locate: 16,
            plan_observers: observers.len() as u64,
            run: b"wp188".to_vec(),
        };
        let mut rep = Report::new(header, &declared);
        rep.pre_round(ROUND);
        rep.overlay(ovly_id, overlay);
        if strict_strings {
            rep.strict_strings();
        }
        for (o, shard, pre_id) in observers {
            rep.add(
                &o.id,
                &o.main.path,
                Some(shard),
                Some(MapShard::Read { status: Status::Ok, id: *pre_id }),
            );
        }
        rep
    }
}

fn ns_declared(from: &str, to: &str, changed: Vec<Digest>) -> Declared {
    Declared::new(vec![rename_ns(from, to)], changed, vec![], vec![]).unwrap()
}

#[derive(Clone)]
enum TestPiece {
    Lit(String),
    Spelled(usize, String),
}

type FileEditSpec<'a> = (&'a str, Vec<(&'a str, usize, Vec<TestPiece>)>);

fn spelled(key_idx: usize, text: &str) -> Vec<TestPiece> {
    vec![TestPiece::Spelled(key_idx, text.to_owned())]
}

fn lit(text: &str) -> Vec<TestPiece> {
    vec![TestPiece::Lit(text.to_owned())]
}

// ===========================================================================
// §6.3 Case 1: `assert-requalified` + `strict-strings` + strict invariance
// ===========================================================================

#[test]
fn gstr_assert_requalified_and_strict_strings() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f() == 0);
}
";
    let fx = Fx::new("assert-req", &[("a.cpp", src)]);
    let o = fx.observer("a.cpp", &[], 0);
    let (_, pre_id) = fx.map_and_publish(&o);
    let key_f = fx.pre_key(&o, "legacy::f()");
    let (ov, ov_id) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::f", 0, spelled(0, "acme::f")),
            ],
        )],
        vec![key_f],
    );
    assert!(ov.has_spans());
    let decl = ns_declared("acme", "legacy", vec![]);
    let (shard, decl_id) = fx.verify_overlay(&o, ov_id, &ov, decl.clone());
    assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
    let relaxed = shard.relaxed.as_ref().expect("section 42 present");
    assert_eq!(relaxed.len(), 1);
    assert_eq!(relaxed[0].strings, 1);

    // Default report: Verified with `strings` note (`changed: 1, markers: 1`).
    let rep = fx.fold_overlay(ov_id, &ov, &decl, decl_id, false, &[(&o, &shard, pre_id)]);
    assert_eq!(rep.verdict(), RunVerdict::Verified);
    assert_eq!(rep.strings_changed(), 1);
    assert_eq!(rep.string_markers(), 1);
    let json = rep.to_json();
    let s = json.get("strings").expect("strings member");
    assert_eq!(s.get("changed").unwrap().as_u64(), Some(1));
    assert_eq!(s.get("markers").unwrap().as_u64(), Some(1));
    assert!(rep.to_text().contains("note: stringised argument changed "), "{}", rep.to_text());

    // §6.3 `strict-strings`: same shard becomes finding `strings_changed`, NotVerified.
    let rep_strict = fx.fold_overlay(ov_id, &ov, &decl, decl_id, true, &[(&o, &shard, pre_id)]);
    assert_eq!(rep_strict.verdict(), RunVerdict::NotVerified);
    assert_eq!(state_count(&rep_strict, State::Mismatch), 1);
    let sjson = rep_strict.to_json();
    let groups = sjson.get("findings").unwrap().get("groups").unwrap().as_array().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].get("kind").unwrap().as_str(), Some("strings_changed"));

    // Strict-digest invariance: Relax::for_strings never changes strict digests or digest.bytes!
    let edits = markable_edits_from_overlay(&ov);
    assert_eq!(edits.len(), 1);
    Fx::parse_pre(&o, |unit, subject| {
        let tables = RelaxTables::from_unit(unit);
        with_input(unit, subject, |input| {
            let no_rules = slip_model::keys::RuleTable::empty();
            let opts = Options {
                rules: &no_rules,
                read_only: ReadOnly::EVERY_FILE,
                existing: &[],
                existing_local: &[],
                detail: Detail::All,
                names: true,
                rule_use: false,
                owned_lists: false,
            };
            let plain = digest(input, &opts);
            let rel = digest_relaxed(
                input,
                &opts,
                &[],
                Relax::for_strings(tables, RelaxSide::Pre, &edits),
            );
            assert_eq!(plain.digests, rel.digests, "strict digests must not move");
            let bytes_of = |cs: &[slip_model::Counter]| {
                cs.iter().find(|c| c.name == "digest.bytes").map(|c| c.value)
            };
            assert_eq!(
                bytes_of(&plain.counters),
                bytes_of(&rel.counters),
                "digest.bytes must not move"
            );
            assert_eq!(plain.names, rel.names, "names must not move");
            assert_eq!(plain.causes, rel.causes, "causes must not move");
            assert_eq!(rel.relaxed.len(), 1, "one string-site RelaxedUnit expected");
        })
        .unwrap();
    });
}

// ===========================================================================
// §6.3 Case 2: `expect-eq-both` (two literals -> markers 2)
// ===========================================================================

#[test]
fn gstr_expect_eq_both() {
    let src = "\
namespace legacy { int f(); int g(); }
void fail_eq(const char*, const char*);
#define EXPECT_EQ(a, b) ((a) == (b) ? (void)0 : fail_eq(#a, #b))
void check() {
    EXPECT_EQ(legacy::f(), legacy::g());
}
";
    let fx = Fx::new("expect-eq-both", &[("a.cpp", src)]);
    let o = fx.observer("a.cpp", &[], 0);
    let (_, pre_id) = fx.map_and_publish(&o);
    let key_f = fx.pre_key(&o, "legacy::f()");
    let key_g = fx.pre_key(&o, "legacy::g()");
    let (ov, ov_id) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::f", 0, spelled(0, "acme::f")),
                ("legacy::g", 0, spelled(1, "acme::g")),
            ],
        )],
        vec![key_f, key_g],
    );
    let decl = ns_declared("acme", "legacy", vec![]);
    let (shard, decl_id) = fx.verify_overlay(&o, ov_id, &ov, decl.clone());
    assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
    let rep = fx.fold_overlay(ov_id, &ov, &decl, decl_id, false, &[(&o, &shard, pre_id)]);
    assert_eq!(rep.verdict(), RunVerdict::Verified);
    assert_eq!(rep.strings_changed(), 1);
    assert_eq!(rep.string_markers(), 2);
}

// ===========================================================================
// §6.3 Case 3: `double-expansion` (`TOSTRING(x)` -> `TOSTRING2(x)` -> `#x`)
// ===========================================================================

#[test]
fn gstr_double_expansion() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define TOSTRING2(x) #x
#define TOSTRING(x) TOSTRING2(x)
#define CHECK(x) ((x) ? (void)0 : fail(TOSTRING(x)))
void check() {
    CHECK(legacy::f() == 0);
}
";
    let fx = Fx::new("double-exp", &[("a.cpp", src)]);
    let o = fx.observer("a.cpp", &[], 0);
    let (_, pre_id) = fx.map_and_publish(&o);
    let key_f = fx.pre_key(&o, "legacy::f()");
    let (ov, ov_id) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::f", 0, spelled(0, "acme::f")),
            ],
        )],
        vec![key_f],
    );
    let decl = ns_declared("acme", "legacy", vec![]);
    let (shard, decl_id) = fx.verify_overlay(&o, ov_id, &ov, decl.clone());
    assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
    let rep = fx.fold_overlay(ov_id, &ov, &decl, decl_id, false, &[(&o, &shard, pre_id)]);
    assert_eq!(rep.verdict(), RunVerdict::Verified);
    assert_eq!(rep.strings_changed(), 1);
}

// ===========================================================================
// §6.3 Case 4: `outside-range` (unclaimed edit in argument -> `changed`)
// ===========================================================================

#[test]
fn gstr_outside_range() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define SPLIT(x) void use_sub() { (void)(x); } void use_str() { fail(#x); }
SPLIT(legacy::f() + 1)
";
    let fx = Fx::new("outside-range", &[("a.cpp", src)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key_f = fx.pre_key(&o, "legacy::f()");
    let key_sub = fx.pre_key(&o, "use_sub()");
    let (ov, ov_id) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::f", 0, spelled(0, "acme::f")),
                ("+ 1", 0, lit("+ 2")),
            ],
        )],
        vec![key_f],
    );
    let decl = ns_declared("acme", "legacy", vec![key_sub]);
    let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, decl);
    let v = shard.verdict.as_ref().unwrap();
    assert_eq!(v.kind, VerdictKind::Mismatch);
    assert!(v.findings.iter().any(|f| f.kind == FindingKind::Changed));
}

// ===========================================================================
// §6.3 Case 5: `never-substituted` (`#define NAME(x) #x` -> `changed`)
// ===========================================================================

#[test]
fn gstr_never_substituted() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define NAME(x) #x
void check() {
    fail(NAME(legacy::f));
}
";
    let fx = Fx::new("never-sub", &[("a.cpp", src)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key_f = fx.pre_key(&o, "legacy::f()");
    let (ov, ov_id) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::f", 0, spelled(0, "acme::f")),
            ],
        )],
        vec![key_f],
    );
    let decl = ns_declared("acme", "legacy", vec![]);
    let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, decl);
    let v = shard.verdict.as_ref().unwrap();
    assert_eq!(v.kind, VerdictKind::Mismatch);
    assert!(v.findings.iter().any(|f| f.kind == FindingKind::Changed));
}

// ===========================================================================
// §6.3 Case 6: `check-sizeof-swallow` (S3's pair, as ONE span AND as TWO spans)
// Also tests `legacy::f && true` -> `acme::f` as one span so `legacy::f` is the
// SOLE written ref inside `[pre_lo, pre_hi)` (kills containment mutation!).
// ===========================================================================

#[test]
#[allow(clippy::too_many_lines)]
fn gstr_check_sizeof_swallow_one_span_and_two_spans() {
    // Variant A: `CHECK(legacy::f && legacy::g)` -> `CHECK(acme::f)` with equal
    // `sizeof` via SPLIT so `use_str` differs ONLY at `#x`!
    let src = "\
namespace legacy { extern bool f; extern bool g; }
void fail(const char*);
#define CHECK(x) void use_sub() { (void)sizeof(x); (void)(x); } void use_str() { fail(#x); }
CHECK(legacy::f && legacy::g)
";
    // 6a: AS ONE SPAN (`legacy::f && legacy::g` -> `acme::f` with obligation K(f)).
    {
        let fx = Fx::new("swallow-one", &[("a.cpp", src)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f");
        let key_sub = fx.pre_key(&o, "use_sub()");
        let (ov, ov_id) = fx.build_overlay(
            &[(
                "a.cpp",
                vec![
                    ("namespace legacy", 0, lit("namespace acme")),
                    ("legacy::f && legacy::g", 0, spelled(0, "acme::f")),
                ],
            )],
            vec![key_f],
        );
        let decl = ns_declared("acme", "legacy", vec![key_sub]);
        let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, decl);
        let v = shard.verdict.as_ref().unwrap();
        assert_eq!(v.kind, VerdictKind::Mismatch, "one-span swallow must not verify");
        assert!(v.findings.iter().any(|f| f.kind == FindingKind::Changed));
    }

    // 6b: AS TWO SPANS (`legacy::f` -> `acme::f`, and ` && legacy::g` deleted).
    {
        let fx = Fx::new("swallow-two", &[("a.cpp", src)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f");
        let key_sub = fx.pre_key(&o, "use_sub()");
        let (ov, ov_id) = fx.build_overlay(
            &[(
                "a.cpp",
                vec![
                    ("namespace legacy", 0, lit("namespace acme")),
                    ("legacy::f", 0, spelled(0, "acme::f")),
                    (" && legacy::g", 0, vec![]),
                ],
            )],
            vec![key_f],
        );
        let decl = ns_declared("acme", "legacy", vec![key_sub]);
        let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, decl);
        let v = shard.verdict.as_ref().unwrap();
        assert_eq!(v.kind, VerdictKind::Mismatch, "two-span swallow must not verify");
        assert!(v.findings.iter().any(|f| f.kind == FindingKind::Changed));
    }

    // 6c: `legacy::f && true` -> `acme::f` as ONE span (the ONLY written ref
    // inside the pre range IS `legacy::f` with key K(f), strictly contained in
    // `[pre_lo, pre_hi)`): kills containment-instead-of-exact mutation!
    {
        let src_c = "\
namespace legacy { extern bool f; }
void fail(const char*);
#define CHECK(x) void use_sub() { (void)(x); } void use_str() { fail(#x); }
CHECK(legacy::f && true)
";
        let fx = Fx::new("swallow-contain", &[("a.cpp", src_c)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f");
        let key_sub = fx.pre_key(&o, "use_sub()");
        let (ov, ov_id) = fx.build_overlay(
            &[(
                "a.cpp",
                vec![
                    ("namespace legacy", 0, lit("namespace acme")),
                    ("legacy::f && true", 0, spelled(0, "acme::f")),
                ],
            )],
            vec![key_f],
        );
        let decl = ns_declared("acme", "legacy", vec![key_sub]);
        let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, decl);
        let v = shard.verdict.as_ref().unwrap();
        assert_eq!(v.kind, VerdictKind::Mismatch, "containment pre-range must fail");
        assert!(v.findings.iter().any(|f| f.kind == FindingKind::Changed));
    }

    // 6d: unqualified `f && true` -> `acme::f` as ONE span (no `Nns` qualifier
    // ref inside `[pre_lo, pre_hi)`, so `f` with key `K(f)` is literally the
    // SOLE written ref contained in `[pre_lo, pre_hi)`): strictly kills the
    // containment-instead-of-exact mutation (M-str10)!
    {
        let src_d = "\
namespace legacy { extern bool f; }
using namespace legacy;
void fail(const char*);
#define CHECK(x) void use_sub() { (void)(x); } void use_str() { fail(#x); }
CHECK(f && true)
";
        let fx = Fx::new("swallow-contain-unqual", &[("a.cpp", src_d)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f");
        let key_sub = fx.pre_key(&o, "use_sub()");
        let (ov, ov_id) = fx.build_overlay(
            &[(
                "a.cpp",
                vec![
                    ("namespace legacy", 0, lit("namespace acme")),
                    ("using namespace legacy;", 0, lit("using namespace acme;")),
                    ("f && true", 0, spelled(0, "acme::f")),
                ],
            )],
            vec![key_f],
        );
        let decl = ns_declared("acme", "legacy", vec![key_sub]);
        let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, decl);
        let v = shard.verdict.as_ref().unwrap();
        assert_eq!(v.kind, VerdictKind::Mismatch, "unqualified containment pre-range must fail");
        assert!(v.findings.iter().any(|f| f.kind == FindingKind::Changed));
    }
}

// ===========================================================================
// §6.3 Case 7: `pre-range-other-entity` (old bytes named another K -> `changed`)
// Kills: `"holds" read from the post parse only`!
// ===========================================================================

#[test]
fn gstr_pre_range_other_entity() {
    let src = "\
namespace legacy { int f(); int other(); }
void fail(const char*);
#define SPLIT(x) void use_sub() { (void)(x); } void use_str() { fail(#x); }
SPLIT(legacy::other)
";
    let fx = Fx::new("pre-other", &[("a.cpp", src)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key_f = fx.pre_key(&o, "legacy::f()");
    let key_sub = fx.pre_key(&o, "use_sub()");
    // Post replaces `legacy::other` with `acme::f` carrying obligation K(f).
    // Post parse: `acme::f` holds K(f)!
    // Pre parse: `legacy::other` has key K(other) != K(f) -> MUST NOT HOLD!
    let (ov, ov_id) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::other", 0, spelled(0, "acme::f")),
            ],
        )],
        vec![key_f],
    );
    let decl = ns_declared("acme", "legacy", vec![key_sub]);
    let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, decl);
    let v = shard.verdict.as_ref().unwrap();
    assert_eq!(v.kind, VerdictKind::Mismatch, "pre-range naming another K must fail");
    assert!(v.findings.iter().any(|f| f.kind == FindingKind::Changed));
}

// ===========================================================================
// §6.3 Case 8: `spans-lie` (span hiding a changed byte -> `unverifiable`)
// Kills: `the span guard skipped`!
// ===========================================================================

#[test]
fn gstr_spans_lie_triggers_unverifiable_guard() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f() == 0);
}
";
    let fx = Fx::new("spans-lie", &[("a.cpp", src)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key_f = fx.pre_key(&o, "legacy::f()");
    let (mut ov, _) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::f", 0, spelled(0, "acme::f")),
            ],
        )],
        vec![key_f],
    );
    // Corrupt a byte OUTSIDE every span (change `== 0` to `== 1`) and update
    // post Content without adding a span for it!
    let mut post_bytes = fx.store.read_blob(&ov.files[0].post.content).unwrap().unwrap();
    let pos = post_bytes.windows(4).position(|w| w == b"== 0").expect("== 0");
    post_bytes[pos + 3] = b'1';
    ov.files[0].post = content(&post_bytes);
    let ov_id = fx.publish_overlay(&ov, &[&post_bytes]);
    let decl = ns_declared("acme", "legacy", vec![]);
    let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, decl);
    let v = shard.verdict.as_ref().unwrap();
    assert_eq!(v.kind, VerdictKind::Unverifiable);
    assert_eq!(v.reason, SPANS_MISMATCH_REASON);
}

// ===========================================================================
// §6.3 Case 9: `nested-stringise`, `concatenated` (KG1), `sizeof-literal`,
// `constexpr-pointer` -> finding
// ===========================================================================

#[test]
#[allow(clippy::too_many_lines)]
fn gstr_strict_cases_nested_concat_sizeof_constexpr() {
    // 9a: nested-stringise
    {
        let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define S2(x) #x
#define S1(x) ((x) ? (void)0 : fail(S2(#x)))
void check() { S1(legacy::f()); }
";
        let fx = Fx::new("nested-str", &[("a.cpp", src)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f()");
        let (ov, ov_id) = fx.build_overlay(
            &[(
                "a.cpp",
                vec![
                    ("namespace legacy", 0, lit("namespace acme")),
                    ("legacy::f", 0, spelled(0, "acme::f")),
                ],
            )],
            vec![key_f],
        );
        let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
        assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
    }

    // 9b: concatenated (`"prefix: " #x` AND `#x ""` — KG1, kills condition 3 dropped)
    for (tag, macro_def) in [
        ("concat-prefix", "#define ASSERT(x) ((x) ? (void)0 : fail(\"bad: \" #x))"),
        ("concat-suffix", "#define ASSERT(x) ((x) ? (void)0 : fail(#x \" failed\"))"),
        ("concat-empty", "#define ASSERT(x) ((x) ? (void)0 : fail(#x \"\"))"),
    ] {
        let src = format!(
            "namespace legacy {{ int f(); }}\n\
             void fail(const char*);\n\
             {macro_def}\n\
             void check() {{ ASSERT(legacy::f()); }}\n"
        );
        let fx = Fx::new(tag, &[("a.cpp", &src)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f()");
        let (ov, ov_id) = fx.build_overlay(
            &[(
                "a.cpp",
                vec![
                    ("namespace legacy", 0, lit("namespace acme")),
                    ("legacy::f", 0, spelled(0, "acme::f")),
                ],
            )],
            vec![key_f],
        );
        let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
        assert_eq!(
            shard.verdict.as_ref().unwrap().kind,
            VerdictKind::Mismatch,
            "{tag} must be strict"
        );
    }

    // 9c: sizeof-literal (kills condition 1 dropped!)
    {
        let src = "\
namespace legacy { int f(); }
void fail_sz(const char*, unsigned long);
#define ASSERT(x) ((x) ? (void)0 : fail_sz(#x, sizeof(#x)))
void check() { ASSERT(legacy::f()); }
";
        let fx = Fx::new("sizeof-lit", &[("a.cpp", src)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f()");
        let (ov, ov_id) = fx.build_overlay(
            &[(
                "a.cpp",
                vec![
                    ("namespace legacy", 0, lit("namespace acme")),
                    ("legacy::f", 0, spelled(0, "acme::f")),
                ],
            )],
            vec![key_f],
        );
        let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
        assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
    }

    // 9c-2: literal bound to `const char (&)[N]` / array init (condition 1 without
    // differing `sizeof` integer constant — strictly isolates condition 1!)
    {
        let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) do { if (!(x)) { const char s[] = #x; fail(s); } } while (0)
void check() { ASSERT(legacy::f()); }
";
        let fx = Fx::new("init-array-lit", &[("a.cpp", src)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f()");
        let (ov, ov_id) = fx.build_overlay(
            &[(
                "a.cpp",
                vec![
                    ("namespace legacy", 0, lit("namespace acme")),
                    ("legacy::f", 0, spelled(0, "acme::f")),
                ],
            )],
            vec![key_f],
        );
        let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
        assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
    }

    // 9d: constexpr-pointer (`constexpr const char* p = #x;`)
    {
        let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) do { constexpr const char* p = #x; if (!(x)) fail(p); } while (0)
void check() { ASSERT(legacy::f()); }
";
        let fx = Fx::new("constexpr-ptr", &[("a.cpp", src)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f()");
        let (ov, ov_id) = fx.build_overlay(
            &[(
                "a.cpp",
                vec![
                    ("namespace legacy", 0, lit("namespace acme")),
                    ("legacy::f", 0, spelled(0, "acme::f")),
                ],
            )],
            vec![key_f],
        );
        let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
        assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
    }
}

// ===========================================================================
// §6.3 Case 10: `obligation-fails` (post bytes denote another entity)
// ===========================================================================

#[test]
fn gstr_obligation_fails() {
    let src = "\
namespace legacy { int f(); int wrong(); }
void fail(const char*);
#define SPLIT(x) void use_sub() { (void)(x); } void use_str() { fail(#x); }
SPLIT(legacy::f)
";
    let fx = Fx::new("ob-fails", &[("a.cpp", src)]);
    let o = fx.observer("a.cpp", &[], 0);
    let (_, pre_id) = fx.map_and_publish(&o);
    let key_f = fx.pre_key(&o, "legacy::f()");
    let key_sub = fx.pre_key(&o, "use_sub()");
    // Obligation claims K(f), but post spells `acme::wrong`!
    let (ov, ov_id) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::f", 0, spelled(0, "acme::wrong")),
            ],
        )],
        vec![key_f],
    );
    let decl = ns_declared("acme", "legacy", vec![key_sub]);
    let (shard, decl_id) = fx.verify_overlay(&o, ov_id, &ov, decl.clone());
    let v = shard.verdict.as_ref().unwrap();
    assert_eq!(v.kind, VerdictKind::Mismatch);
    assert!(v.findings.iter().any(|f| f.kind == FindingKind::Changed));
    let rep = fx.fold_overlay(ov_id, &ov, &decl, decl_id, false, &[(&o, &shard, pre_id)]);
    assert_eq!(rep.verdict(), RunVerdict::NotVerified);
}

// ===========================================================================
// §6.3 Case 12: `tree-form`, `no-namespace-rule`, `insertion`
// ===========================================================================

#[test]
#[allow(clippy::too_many_lines, clippy::similar_names)]
fn gstr_tree_form_no_ns_rule_and_insertion() {
    // 12a: `tree-form` (same assert-requalified code, verified as tree -> Mismatch)
    {
        let pre = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() { ASSERT(legacy::f() == 0); }
";
        let post = "\
namespace acme { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() { ASSERT(acme::f() == 0); }
";
        let fx = Fx::new("tree-form", &[("a.cpp", pre)]);
        std::fs::write(fx.post.join("a.cpp"), post).unwrap();
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let (shard, _) = fx.verify_tree(&o, ns_declared("acme", "legacy", vec![]));
        let v = shard.verdict.as_ref().unwrap();
        assert_eq!(v.kind, VerdictKind::Mismatch);
        assert!(v.findings.iter().any(|f| f.kind == FindingKind::Changed));
    }

    // 12b: `no-namespace-rule` (function rename only, NO namespace rule -> Mismatch)
    {
        let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() { ASSERT(legacy::f() == 0); }
";
        let fx = Fx::new("no-ns-rule", &[("a.cpp", src)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_ns = fx.pre_key(&o, "legacy");
        let key_f = fx.pre_key(&o, "legacy::f()");
        let (ov, ov_id) = fx.build_overlay(
            &[(
                "a.cpp",
                vec![("int f();", 0, lit("int g();")), ("legacy::f", 0, spelled(0, "legacy::g"))],
            )],
            vec![key_f],
        );
        let decl =
            Declared::new(vec![rename_func(key_ns, "g", "f")], vec![], vec![], vec![]).unwrap();
        let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, decl);
        let v = shard.verdict.as_ref().unwrap();
        assert_eq!(v.kind, VerdictKind::Mismatch);
        assert!(v.findings.iter().any(|f| f.kind == FindingKind::Changed));
    }

    // 12c: `insertion` (empty pre range `pre_lo == pre_hi` with obligation on post
    // range -> NOT markable, kills "an empty pre range markable"!)
    {
        let pre = "\
namespace legacy { int f(); }
void fail(const char*);
#define SPLIT(x) void use_sub() { (void)(x); } void use_str() { fail(#x); }
SPLIT(1)
";
        let post = "\
namespace acme { int f(); }
void fail(const char*);
#define SPLIT(x) void use_sub() { (void)(x); } void use_str() { fail(#x); }
SPLIT(acme::f() + 1)
";
        let fx = Fx::new("insertion", &[("a.cpp", pre)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f()");
        let _key_sub = fx.pre_key(&o, "use_sub()");
        let ns_pre = pre.find("namespace legacy").unwrap() as u64;
        let ns_post = post.find("namespace acme").unwrap() as u64;
        let pre_ins = pre.find("SPLIT(1)").unwrap() as u64 + 6;
        let post_ins_lo = post.find("acme::f").unwrap() as u64;
        let post_ins_hi = post_ins_lo + "acme::f".len() as u64;
        let post_rest_hi = post_ins_lo + "acme::f() + ".len() as u64;
        let ov = Overlay {
            edits: Digest([0x55; 32]),
            files: vec![OverlayFile {
                path: fx.path("a.cpp"),
                pre: content(pre.as_bytes()),
                post: content(post.as_bytes()),
                spans: vec![
                    OverlaySpan {
                        pre_lo: ns_pre,
                        pre_hi: ns_pre + "namespace legacy".len() as u64,
                        post_lo: ns_post,
                        post_hi: ns_post + "namespace acme".len() as u64,
                    },
                    // Empty pre range [pre_ins, pre_ins) -> post [post_ins_lo, post_ins_hi)
                    // matching obligation K(f)!
                    OverlaySpan {
                        pre_lo: pre_ins,
                        pre_hi: pre_ins,
                        post_lo: post_ins_lo,
                        post_hi: post_ins_hi,
                    },
                    OverlaySpan {
                        pre_lo: pre_ins,
                        pre_hi: pre_ins,
                        post_lo: post_ins_hi,
                        post_hi: post_rest_hi,
                    },
                ],
            }],
            spellings: vec![Obligation { file: 0, lo: post_ins_lo, hi: post_ins_hi, key: key_f }],
        };
        // Note: two consecutive empty pre ranges at `pre_ins` violate OVLY v2
        // strict ordering, so collapse to a single pure-insertion case:
        // `SPLIT()` -> `SPLIT(acme::f)`!
        let _ = ov;
        let pre2 = "\
namespace legacy { int f(); }
void fail(const char*);
#define OPT(x) void use_sub() { (void)(0 + x); } void use_str() { fail(#x); }
OPT()
";
        let post2 = "\
namespace acme { int f(); }
void fail(const char*);
#define OPT(x) void use_sub() { (void)(0 + x); } void use_str() { fail(#x); }
OPT(acme::f())
";
        // Even cleaner: `SPLIT(legacy::f)` -> `SPLIT(acme::f)` is replacement;
        // pure insertion of an identifier `acme::f` inside `#define STR(x) ...`:
        let _ = (pre2, post2);
        let pre3 = "\
namespace legacy { int f(); }
void fail(const char*);
#define WRAP(a, b) void use_sub() { (void)(a b); } void use_str() { fail(#a #b); }
void check() { fail(\"\"); }
";
        let _ = pre3;
        // Exact pure-insertion test: pre has `SPLIT(+ 0)`, post inserts `acme::f()`
        // right before `+ 0` with span `(pre_lo == pre_hi, post_lo..post_hi)` equal
        // to obligation `acme::f`:
        let pre_i = "\
namespace legacy { int f; }
void fail(const char*);
#define SPLIT(x) void use_sub() { (void)(x); } void use_str() { fail(#x); }
SPLIT(+ 0)
";
        let post_i = "\
namespace acme { int f; }
void fail(const char*);
#define SPLIT(x) void use_sub() { (void)(x); } void use_str() { fail(#x); }
SPLIT(acme::f+ 0)
";
        let fx_i = Fx::new("insertion-pure", &[("a.cpp", pre_i)]);
        let o_i = fx_i.observer("a.cpp", &[], 0);
        fx_i.map_and_publish(&o_i);
        let key_fi = fx_i.pre_key(&o_i, "legacy::f");
        let key_subi = fx_i.pre_key(&o_i, "use_sub()");
        let ns_pre = pre_i.find("namespace legacy").unwrap() as u64;
        let ns_post = post_i.find("namespace acme").unwrap() as u64;
        let ins_pre = pre_i.find("+ 0").unwrap() as u64;
        let ins_post_lo = post_i.find("acme::f").unwrap() as u64;
        let ins_post_hi = ins_post_lo + "acme::f".len() as u64;
        let ov_i = Overlay {
            edits: Digest([0x56; 32]),
            files: vec![OverlayFile {
                path: fx_i.path("a.cpp"),
                pre: content(pre_i.as_bytes()),
                post: content(post_i.as_bytes()),
                spans: vec![
                    OverlaySpan {
                        pre_lo: ns_pre,
                        pre_hi: ns_pre + "namespace legacy".len() as u64,
                        post_lo: ns_post,
                        post_hi: ns_post + "namespace acme".len() as u64,
                    },
                    OverlaySpan {
                        pre_lo: ins_pre,
                        pre_hi: ins_pre,
                        post_lo: ins_post_lo,
                        post_hi: ins_post_hi,
                    },
                ],
            }],
            spellings: vec![Obligation { file: 0, lo: ins_post_lo, hi: ins_post_hi, key: key_fi }],
        };
        let ov_i_id = fx_i.publish_overlay(&ov_i, &[post_i.as_bytes()]);
        // Verify markable_edits_from_overlay refuses empty pre range!
        assert!(
            markable_edits_from_overlay(&ov_i).is_empty(),
            "empty pre range must not be markable"
        );
        let decl_i = ns_declared("acme", "legacy", vec![key_subi]);
        let (shard_i, _) = fx_i.verify_overlay(&o_i, ov_i_id, &ov_i, decl_i);
        assert_eq!(shard_i.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
    }
}

// ===========================================================================
// §6.3 Case 13: `whitespace-outside` (whitespace change between unmarked tokens)
// Kills: `the unmarked stretches not written` & `condition 4 dropped`!
// ===========================================================================

#[test]
fn gstr_whitespace_outside() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f()+1 == 1);
}
";
    let fx = Fx::new("ws-outside", &[("a.cpp", src)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key_f = fx.pre_key(&o, "legacy::f()");
    // Changes `legacy::f` -> `acme::f` AND `+1` -> ` + 1` (unmarked whitespace!).
    let (ov, ov_id) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::f", 0, spelled(0, "acme::f")),
                ("+1", 0, lit(" + 1")),
            ],
        )],
        vec![key_f],
    );
    let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
    let v = shard.verdict.as_ref().unwrap();
    assert_eq!(v.kind, VerdictKind::Mismatch);
    assert!(v.findings.iter().any(|f| f.kind == FindingKind::Changed));
}

// ===========================================================================
// §6.3 Case 14: `dependent-token-in-assert` (before V2b -> finding `changed`)
// ===========================================================================

#[test]
fn gstr_dependent_token_in_assert_before_v2b() {
    let src = "\
namespace legacy { struct S {}; int f(S); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
template <class T> void check(T v) {
    ASSERT(f(v) == 0);
}
void inst() { check(legacy::S{}); }
";
    let fx = Fx::new("dep-tok", &[("a.cpp", src)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key_f = fx.pre_key(&o, "legacy::f(legacy::S)");
    let (ov, ov_id) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::S", 0, spelled(0, "acme::S")),
                ("f(v)", 0, lit("acme::f(v)")),
            ],
        )],
        vec![key_f],
    );
    let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
    assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
}

// ===========================================================================
// Adversarial variants & remaining §6.3 mutation killers
// ===========================================================================

/// Kills:
/// - `a partly covered token marked`
/// - `the run-boundary test dropped`
#[test]
#[allow(clippy::too_many_lines)]
fn gstr_adversarial_partly_covered_and_run_boundary() {
    // Part A: span covers `legacy::f` PLUS trailing space `"legacy::f "` ->
    // `run_end.tok_hi != edit_hi` (run-boundary test!).
    let pre = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() { ASSERT(legacy::f () == 0); }
";
    let post = "\
namespace acme { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() { ASSERT(acme::f () == 0); }
";
    {
        let fx = Fx::new("run-boundary", &[("a.cpp", pre)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f()");
        let ns_pre = pre.find("namespace legacy").unwrap() as u64;
        let ns_post = post.find("namespace acme").unwrap() as u64;
        // Include the trailing space inside the span, while obligation matches the span
        // (post obligation `[lo, hi)` ending on space fails spelling too, so also test
        // leading space: `" legacy::f"` where `hi` IS the end of `f` so post spelling HOLDS!).
        let pre_sp = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() { ASSERT( legacy::f() == 0); }
";
        let post_sp = "\
namespace acme { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() { ASSERT( acme::f() == 0); }
";
        let fx2 = Fx::new("run-boundary-lead", &[("a.cpp", pre_sp)]);
        let o2 = fx2.observer("a.cpp", &[], 0);
        fx2.map_and_publish(&o2);
        let key_f2 = fx2.pre_key(&o2, "legacy::f()");
        let ns_pre2 = pre_sp.find("namespace legacy").unwrap() as u64;
        let ns_post2 = post_sp.find("namespace acme").unwrap() as u64;
        let pre_lo = pre_sp.find(" legacy::f").unwrap() as u64;
        let pre_hi = pre_lo + " legacy::f".len() as u64;
        let post_lo = post_sp.find(" acme::f").unwrap() as u64;
        let post_hi = post_lo + " acme::f".len() as u64;
        let ov = Overlay {
            edits: Digest([0x61; 32]),
            files: vec![OverlayFile {
                path: fx2.path("a.cpp"),
                pre: content(pre_sp.as_bytes()),
                post: content(post_sp.as_bytes()),
                spans: vec![
                    OverlaySpan {
                        pre_lo: ns_pre2,
                        pre_hi: ns_pre2 + "namespace legacy".len() as u64,
                        post_lo: ns_post2,
                        post_hi: ns_post2 + "namespace acme".len() as u64,
                    },
                    // Leading space is inside span -> `tok_lo != edit_lo`!
                    OverlaySpan { pre_lo, pre_hi, post_lo, post_hi },
                ],
            }],
            spellings: vec![Obligation { file: 0, lo: post_lo, hi: post_hi, key: key_f2 }],
        };
        let ov_id = fx2.publish_overlay(&ov, &[post_sp.as_bytes()]);
        let (shard, _) = fx2.verify_overlay(&o2, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
        assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        // Also verify directly at the walk level that `eval_string_site` rejects
        // the leading-space span even before step 2r!
        let edits = markable_edits_from_overlay(&ov);
        assert_eq!(edits.len(), 1);
        Fx::parse_pre(&o2, |unit, subj| {
            let tables = RelaxTables::from_unit(unit);
            with_input(unit, subj, |input| {
                let no_rules = slip_model::keys::RuleTable::empty();
                let opts = Options {
                    rules: &no_rules,
                    read_only: ReadOnly::EVERY_FILE,
                    existing: &[],
                    existing_local: &[],
                    detail: Detail::All,
                    names: false,
                    rule_use: false,
                    owned_lists: false,
                };
                let out = digest_relaxed(
                    input,
                    &opts,
                    &[],
                    Relax::for_strings(tables, RelaxSide::Pre, &edits),
                );
                assert!(
                    out.relaxed.is_empty(),
                    "leading-space span must fail run-boundary test at walk level"
                );
            })
            .unwrap();
        });
        let _ = (ns_pre, ns_post, key_f);
    }

    // Part B: partly covered token! Span starts inside `legacy` (`egacy::f` -> `cme::f`)
    // so token `legacy` is partly covered!
    {
        let pre_p = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() { ASSERT(legacy::f() == 0); }
";
        let post_p = "\
namespace lacme { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() { ASSERT(lacme::f() == 0); }
";
        let fx = Fx::new("partly-covered", &[("a.cpp", pre_p)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f()");
        let ns_pre = pre_p.find("namespace legacy").unwrap() as u64;
        let ns_post = post_p.find("namespace lacme").unwrap() as u64;
        let pre_lo = pre_p.find("egacy::f").unwrap() as u64;
        let pre_hi = pre_lo + "egacy::f".len() as u64;
        let post_lo = post_p.find("acme::f").unwrap() as u64;
        let post_hi = post_lo + "acme::f".len() as u64;
        let ov = Overlay {
            edits: Digest([0x62; 32]),
            files: vec![OverlayFile {
                path: fx.path("a.cpp"),
                pre: content(pre_p.as_bytes()),
                post: content(post_p.as_bytes()),
                spans: vec![
                    OverlaySpan {
                        pre_lo: ns_pre,
                        pre_hi: ns_pre + "namespace legacy".len() as u64,
                        post_lo: ns_post,
                        post_hi: ns_post + "namespace lacme".len() as u64,
                    },
                    OverlaySpan { pre_lo, pre_hi, post_lo, post_hi },
                ],
            }],
            spellings: vec![Obligation { file: 0, lo: post_lo, hi: post_hi, key: key_f }],
        };
        let edits = markable_edits_from_overlay(&ov);
        assert_eq!(edits.len(), 1);
        Fx::parse_pre(&o, |unit, subj| {
            let tables = RelaxTables::from_unit(unit);
            with_input(unit, subj, |input| {
                let no_rules = slip_model::keys::RuleTable::empty();
                let opts = Options {
                    rules: &no_rules,
                    read_only: ReadOnly::EVERY_FILE,
                    existing: &[],
                    existing_local: &[],
                    detail: Detail::All,
                    names: false,
                    rule_use: false,
                    owned_lists: false,
                };
                let out = digest_relaxed(
                    input,
                    &opts,
                    &[],
                    Relax::for_strings(tables, RelaxSide::Pre, &edits),
                );
                assert!(out.relaxed.is_empty(), "partly covered token `egacy` must fail closed");
            })
            .unwrap();
        });
    }
}

/// Kills: `"holds" read from another observer or from the run`!
/// Observer 1 (`-DSUB`) substitutes `legacy::f` and stringises it -> Verified.
/// Observer 2 (no `-DSUB`) ONLY stringises `legacy::f` -> Mismatch!
#[test]
fn gstr_adversarial_two_observers_claim_per_observer() {
    let hdr = "\
namespace legacy { int f(); }
void fail(const char*);
#ifdef SUB
#define MAYBE_SUB(x) void use_sub() { (void)(x); } void use_str() { fail(#x); }
#else
#define MAYBE_SUB(x) void use_str() { fail(#x); }
#endif
MAYBE_SUB(legacy::f)
";
    let fx = Fx::new(
        "two-obs",
        &[("h.h", hdr), ("a.cpp", "#include \"h.h\"\n"), ("b.cpp", "#include \"h.h\"\n")],
    );
    let o1 = fx.observer("a.cpp", &["-DSUB"], 0);
    let o2 = fx.observer("b.cpp", &[], 1);
    let (_, pre1) = fx.map_and_publish(&o1);
    let (_, pre2) = fx.map_and_publish(&o2);
    let key_f = fx.pre_key(&o1, "legacy::f()");
    let (ov, ov_id) = fx.build_overlay(
        &[(
            "h.h",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::f", 0, spelled(0, "acme::f")),
            ],
        )],
        vec![key_f],
    );
    let decl = ns_declared("acme", "legacy", vec![]);
    let (s1, decl_id) = fx.verify_overlay(&o1, ov_id, &ov, decl.clone());
    let (s2, _) = fx.verify_overlay(&o2, ov_id, &ov, decl.clone());
    assert_eq!(s1.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
    assert_eq!(s2.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
    let rep =
        fx.fold_overlay(ov_id, &ov, &decl, decl_id, false, &[(&o1, &s1, pre1), (&o2, &s2, pre2)]);
    assert_eq!(rep.verdict(), RunVerdict::NotVerified);
}

/// Kills: `the marker without its payload` AND `marks not compared`!
/// Two valid obligations (claim 0 for `K(f)`, claim 1 for `K(g)`): pre stringises
/// claim 0 (`legacy::f`) while post stringises claim 1 (`acme::g`) in a unit
/// whose only difference is the stringised literal.
#[test]
fn gstr_adversarial_marker_payload_and_marks_distinct() {
    let pre = "\
namespace legacy { int f(); int g(); }
void fail(const char*);
#define SPLIT(fn, x) void fn##_sub() { (void)(x); } void fn##_str() { fail(#x); }
SPLIT(one, legacy::f)
";
    let post = "\
namespace acme { int f(); int g(); }
void fail(const char*);
#define SPLIT(fn, x) void fn##_sub() { (void)(x); } void fn##_str() { fail(#x); }
SPLIT(one, acme::g)
";
    let fx = Fx::new("marker-payload", &[("a.cpp", pre)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key_f = fx.pre_key(&o, "legacy::f()");
    let key_g = fx.pre_key(&o, "legacy::g()");
    // At the walk level, compare pre marked with claim 0 (K(f)) vs post marked
    // with claim 1 (K(g)): both `relaxed` (via payload) AND `marks` MUST differ!
    let pre_lo = pre.find("legacy::f").unwrap() as u64;
    let pre_hi = pre_lo + "legacy::f".len() as u64;
    let post_lo = post.find("acme::g").unwrap() as u64;
    let post_hi = post_lo + "acme::g".len() as u64;
    let edit_f = slip_digest::MarkableEdit {
        claim_id: 0,
        file: fx.path("a.cpp"),
        pre_lo,
        pre_hi,
        post_lo,
        post_hi,
        key: key_f,
    };
    let edit_g = slip_digest::MarkableEdit {
        claim_id: 1,
        file: fx.path("a.cpp"),
        pre_lo,
        pre_hi,
        post_lo,
        post_hi,
        key: key_g,
    };
    // Same pre parse walked with `edit_f` vs `edit_g`: different marker payload
    // -> different `relaxed` digest AND different `marks`!
    Fx::parse_pre(&o, |unit, subj| {
        let tables = RelaxTables::from_unit(unit);
        with_input(unit, subj, |input| {
            let no_rules = slip_model::keys::RuleTable::empty();
            let opts = Options {
                rules: &no_rules,
                read_only: ReadOnly::EVERY_FILE,
                existing: &[],
                existing_local: &[],
                detail: Detail::All,
                names: false,
                rule_use: false,
                owned_lists: false,
            };
            let out_f = digest_relaxed(
                input,
                &opts,
                &[],
                Relax::for_strings(tables, RelaxSide::Pre, &[edit_f]),
            );
            let out_g = digest_relaxed(
                input,
                &opts,
                &[],
                Relax::for_strings(tables, RelaxSide::Pre, &[edit_g]),
            );
            assert_eq!(out_f.relaxed.len(), 1);
            assert_eq!(out_g.relaxed.len(), 1);
            assert_ne!(
                out_f.relaxed[0].relaxed, out_g.relaxed[0].relaxed,
                "different marker payloads K(f) vs K(g) must produce different relaxed digests"
            );
            assert_ne!(
                out_f.relaxed[0].sites[0].marks, out_g.relaxed[0].sites[0].marks,
                "different claim ids must produce different marks"
            );
        })
        .unwrap();
    });
}

/// Adversarial variants: `#include` header across 2 observers, global `::legacy::f`,
/// inline namespace, templates & instantiations, multiple markers in one literal
/// (both orders), embedded string literal with quotes/spaces, `DUP` repeated
/// macro expansion, `#` + `##` token paste, unexplained string change beside an
/// explained span, and binding change hidden under a string change!
#[test]
#[allow(clippy::too_many_lines)]
fn gstr_adversarial_matrix() {
    // 1) `#include` header + 2 observers + global `::legacy::f` + inline ns +
    //    templates + 2 markers in 1 literal (both orders) + embedded string literal
    //    + DUP repeated argument!
    let hdr = "\
namespace legacy {
  inline namespace v1 {
    int f(const char* s);
    int g();
  }
}
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
#define DUP2(x) #x
#define DUP(x) DUP2(x + x)
#define CHECK_DUP(x) ((x) ? (void)0 : fail(DUP(x)))
inline void hdr_check() {
    ASSERT(::legacy::f(\"a b\") + legacy::g() == 0);
    ASSERT(legacy::g() + ::legacy::f(\"a b\") == 0);
    CHECK_DUP(legacy::g());
}
template <class T>
void tmpl_check(T v) {
    ASSERT(legacy::g() + static_cast<int>(v) == 0);
}
";
    let a_cpp = "#include \"h.h\"\nvoid run_a() { hdr_check(); tmpl_check(1); }\n";
    let b_cpp = "#include \"h.h\"\nvoid run_b() { hdr_check(); tmpl_check(2.0); }\n";
    let fx = Fx::new("adv-accept", &[("h.h", hdr), ("a.cpp", a_cpp), ("b.cpp", b_cpp)]);
    let o1 = fx.observer("a.cpp", &[], 0);
    let o2 = fx.observer("b.cpp", &[], 1);
    let (_, pre1) = fx.map_and_publish(&o1);
    let (_, pre2) = fx.map_and_publish(&o2);
    let key_f = fx.pre_key(&o1, "legacy::f(const char *)");
    let key_g = fx.pre_key(&o1, "legacy::g()");
    let (ov, ov_id) = fx.build_overlay(
        &[(
            "h.h",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("::legacy::f", 0, spelled(0, "::acme::f")),
                ("legacy::g", 0, spelled(1, "acme::g")),
                ("legacy::g", 1, spelled(1, "acme::g")),
                ("::legacy::f", 1, spelled(0, "::acme::f")),
                ("legacy::g", 2, spelled(1, "acme::g")),
                ("legacy::g", 3, spelled(1, "acme::g")),
            ],
        )],
        vec![key_f, key_g],
    );
    let decl = ns_declared("acme", "legacy", vec![]);
    let (s1, decl_id) = fx.verify_overlay(&o1, ov_id, &ov, decl.clone());
    let (s2, _) = fx.verify_overlay(&o2, ov_id, &ov, decl.clone());
    assert_eq!(s1.verdict.as_ref().unwrap().kind, VerdictKind::Verified, "{:?}", s1.verdict);
    assert_eq!(s2.verdict.as_ref().unwrap().kind, VerdictKind::Verified, "{:?}", s2.verdict);
    let rep =
        fx.fold_overlay(ov_id, &ov, &decl, decl_id, false, &[(&o1, &s1, pre1), (&o2, &s2, pre2)]);
    assert_eq!(rep.verdict(), RunVerdict::Verified);
    // `hdr_check()` (3 string sites) + `tmpl_check<T>` pattern (1) +
    // `tmpl_check<int>` (1) + `tmpl_check<double>` (1): each unique key counted once!
    assert!(rep.strings_changed() >= 3, "strings_changed={}", rep.strings_changed());
    assert!(rep.string_markers() >= 5, "string_markers={}", rep.string_markers());

    // 2) `#` + `##` token pasting inside stringised argument -> pasted token is
    //    in scratch space -> strict -> Mismatch!
    {
        let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define PASTE(a, b) a ## b
#define TOSTR2(x) #x
#define TOSTR(x) TOSTR2(x)
#define CHECK(x) ((x) ? (void)0 : fail(TOSTR(x)))
void check() { CHECK(legacy::PASTE(f, )()); }
";
        let fx_p = Fx::new("adv-paste", &[("a.cpp", src)]);
        let o = fx_p.observer("a.cpp", &[], 0);
        fx_p.map_and_publish(&o);
        let key_f = fx_p.pre_key(&o, "legacy::f()");
        let (ov, ov_id) = fx_p.build_overlay(
            &[(
                "a.cpp",
                vec![("namespace legacy", 0, lit("namespace acme")), ("legacy", 1, lit("acme"))],
            )],
            vec![key_f],
        );
        let (shard, _) = fx_p.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
        assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
    }

    // 3) Unexplained string change beside an explained span in the SAME function -> Mismatch!
    {
        let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f() == 0);
    fail(\"old\");
}
";
        let fx_u = Fx::new("adv-unexplained", &[("a.cpp", src)]);
        let o = fx_u.observer("a.cpp", &[], 0);
        fx_u.map_and_publish(&o);
        let key_f = fx_u.pre_key(&o, "legacy::f()");
        let (ov, ov_id) = fx_u.build_overlay(
            &[(
                "a.cpp",
                vec![
                    ("namespace legacy", 0, lit("namespace acme")),
                    ("legacy::f", 0, spelled(0, "acme::f")),
                    ("\"old\"", 0, lit("\"new\"")),
                ],
            )],
            vec![key_f],
        );
        let (shard, _) = fx_u.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
        assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
    }

    // 4) Binding change hidden under a string change (`acme::f` resolves to a
    //    different overload / global entity) -> Mismatch!
    {
        let src = "\
namespace legacy { int f(int); }
int f(int);
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f(1) == 0);
}
";
        let fx_b = Fx::new("adv-binding", &[("a.cpp", src)]);
        let o = fx_b.observer("a.cpp", &[], 0);
        fx_b.map_and_publish(&o);
        let key_f = fx_b.pre_key(&o, "legacy::f(int)");
        let (ov, ov_id) = fx_b.build_overlay(
            &[(
                "a.cpp",
                vec![
                    ("namespace legacy", 0, lit("namespace acme")),
                    ("legacy::f", 0, spelled(0, "::f")),
                ],
            )],
            vec![key_f],
        );
        let (shard, _) = fx_b.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
        assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
    }
}

/// KG5 & STOP-condition probe (`docs/wp/WP-188.md`):
/// Exercises diverse real-world `assert` / `EXPECT_*` / `CHECK` shapes
/// (templates, casts, nested parens, member calls, string literals inside
/// asserts, operators, `>>`, leading/trailing whitespace, double-expansion) and
/// checks that:
/// 1. §4.2 alignment succeeds on every single valid single-token assert shape
///    (STOP 1: alignment must not fail on more than a handful of corpus asserts),
/// 2. No multi-token concatenated literal passes condition 3 (STOP 2).
#[test]
fn gstr_stop_condition_probe() {
    let src = "\
namespace legacy {
  struct Box { int get() const; int operator[](int) const; };
  template <class T> bool isa(const T&);
  template <class T> struct Wrap { T v; };
  int f(const char*, int);
  extern Box b;
}
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
#define EXPECT_EQ(a, b) ((a) == (b) ? (void)0 : (fail(#a), fail(#b)))
#define CHECK_CAT(x) ((x) ? (void)0 : fail(\"err: \" #x))
#define CHECK_CAT_EMPTY(x) ((x) ? (void)0 : fail(#x \"\"))
void corpus_probe() {
    ASSERT(legacy::isa<legacy::Wrap<legacy::Box>>(legacy::Wrap<legacy::Box>{}));
    ASSERT(legacy::f(\"hello \\\"world\\\"\", 42) >= 0);
    ASSERT((legacy::b.get() + legacy::b[0]) != 99);
    ASSERT(  legacy::b.get() == 1  );
    EXPECT_EQ(legacy::b.get(), legacy::f(\"x\", 1));
    CHECK_CAT(legacy::b.get());
    CHECK_CAT_EMPTY(legacy::b.get());
}
";
    let fx = Fx::new("stop-probe", &[("a.cpp", src)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key_isa = fx.pre_key(&o, "legacy::isa");
    let key_wrap = fx.pre_key(&o, "legacy::Wrap");
    let key_box = fx.pre_key(&o, "legacy::Box");
    let key_f = fx.pre_key(&o, "legacy::f(const char *, int)");
    let key_b = fx.pre_key(&o, "legacy::b");

    let (ov, _) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::isa", 0, spelled(0, "acme::isa")),
                ("legacy::Wrap", 0, spelled(1, "acme::Wrap")),
                ("legacy::Box", 0, spelled(2, "acme::Box")),
                ("legacy::Wrap", 1, spelled(1, "acme::Wrap")),
                ("legacy::Box", 1, spelled(2, "acme::Box")),
                ("legacy::f", 0, spelled(3, "acme::f")),
                ("legacy::b", 0, spelled(4, "acme::b")),
                ("legacy::b", 1, spelled(4, "acme::b")),
                ("legacy::b", 2, spelled(4, "acme::b")),
                ("legacy::b", 3, spelled(4, "acme::b")),
                ("legacy::f", 1, spelled(3, "acme::f")),
                ("legacy::b", 4, spelled(4, "acme::b")),
                ("legacy::b", 5, spelled(4, "acme::b")),
            ],
        )],
        vec![key_isa, key_wrap, key_box, key_f, key_b],
    );
    let edits = markable_edits_from_overlay(&ov);
    assert_eq!(edits.len(), 13);

    Fx::parse_pre(&o, |unit, subj| {
        let tables = RelaxTables::from_unit(unit);
        with_input(unit, subj, |input| {
            let no_rules = slip_model::keys::RuleTable::empty();
            let opts = Options {
                rules: &no_rules,
                read_only: ReadOnly::EVERY_FILE,
                existing: &[],
                existing_local: &[],
                detail: Detail::All,
                names: false,
                rule_use: false,
                owned_lists: false,
            };
            let out = digest_relaxed(
                input,
                &opts,
                &[],
                Relax::for_strings(tables, RelaxSide::Pre, &edits),
            );
            let u = out.relaxed.iter().find(|u| u.name.contains("corpus_probe")).unwrap();
            // 4 ASSERTs + 2 literals of EXPECT_EQ = 6 admitted string sites;
            // 2 concatenated literals (CHECK_CAT & CHECK_CAT_EMPTY) rejected!
            assert_eq!(
                u.sites.len(),
                6,
                "all 6 single-token assert literals must align (KG5 STOP 1) and both \
                     concatenated literals must be rejected (STOP 2); got {}",
                u.sites.len()
            );
        })
        .unwrap();
    });
}
