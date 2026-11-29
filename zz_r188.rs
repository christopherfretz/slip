#![allow(dead_code, unused_imports, clippy::all)]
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



fn verdict_of(s: &Shard) -> (VerdictKind, Vec<FindingKind>, Option<String>) {
    let v = s.verdict.as_ref().unwrap();
    (v.kind, v.findings.iter().map(|f| f.kind).collect(), Some(v.reason.clone()))
}

fn report(tag: &str, s: &Shard) {
    let (k, f, r) = verdict_of(s);
    let strings = s.relaxed.as_ref().map(|r| r.iter().map(|a| a.strings).collect::<Vec<_>>());
    eprintln!("ZZ {tag}: verdict={k:?} findings={f:?} reason={r:?} relaxed_strings={strings:?}");
}

fn occ_at(src: &str, needle: &str, at: usize) -> usize {
    src.match_indices(needle).position(|(i, _)| i == at).expect("occ_at")
}

/// Runs a one-file pair through `build_overlay` (slip_apply) and verify.
fn run_pair(
    tag: &str,
    src: &str,
    keys: &[&str],
    edits: Vec<(&str, usize, Vec<TestPiece>)>,
) -> Shard {
    let fx = Fx::new(tag, &[("a.cpp", src)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let ks: Vec<Digest> = keys.iter().map(|k| fx.pre_key(&o, k)).collect();
    let (ov, ov_id) = fx.build_overlay(&[("a.cpp", edits)], ks);
    let post = std::fs::read(fx.subject.join("a.cpp")).unwrap();
    let _ = post;
    let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
    report(tag, &shard);
    shard
}

// A1: separator beside a marked run changed by an adjacent, non-markable span.
#[test]
fn zz_a1_ws_before_marked_run_apply() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(0==legacy::f());
}
";
    let s = run_pair(
        "a1",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("0==", 0, lit("0== ")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    let _ = s;
}

#[test]
fn zz_a2_ws_after_marked_run_apply() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f()==0);
}
";
    run_pair(
        "a2",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("()==0", 0, lit(" ()==0")),
        ],
    );
}

// A3: same as A1 with an insertion piece (empty pre range) adjacent to the edit.
#[test]
fn zz_a3_ws_insert_before_marked_run_apply() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(0==legacy::f());
}
";
    let at = src.find("legacy::f").unwrap();
    run_pair(
        "a3",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("", at, lit(" ")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
}

// A4: control: same pair without the whitespace edit (must be Verified).
#[test]
fn zz_a4_control() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(0==legacy::f());
}
";
    run_pair(
        "a4",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
}

// A5: whitespace change between two unmarked tokens via a span (control: must be Mismatch).
#[test]
fn zz_a5_ws_between_unmarked() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f()==0);
}
";
    run_pair(
        "a5",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("==0", 0, lit("== 0")),
        ],
    );
}

// B1: post range wider than one reference (Spelled text holds extra tokens);
// the code copy is invisible: parentheses.
#[test]
fn zz_b1_post_range_parens() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f() == 0);
}
";
    run_pair(
        "b1",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "(acme::f)")),
        ],
    );
}

// B2: post range wider: extra tokens that change the code (must be Mismatch).
#[test]
fn zz_b2_post_range_extra_code() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f() == 0);
}
";
    run_pair(
        "b2",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "0 + acme::f")),
        ],
    );
}

// C1: #__VA_ARGS__ with a comma.
#[test]
fn zz_c1_va_args() {
    let src = "\
namespace legacy { int f(int, int); }
void fail(const char*);
#define ASSERT(...) ((__VA_ARGS__) ? (void)0 : fail(#__VA_ARGS__))
void check() {
    ASSERT(legacy::f(1, 2) == 0);
    ASSERT(0, legacy::f(1, 2) == 0);
}
";
    run_pair(
        "c1",
        src,
        &["legacy::f(int, int)"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("legacy::f", 1, spelled(0, "acme::f")),
        ],
    );
}

// C2: `#x #x` (one argument stringised twice, concatenated).
#[test]
fn zz_c2_twice_concat() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x #x))
void check() {
    ASSERT(legacy::f() == 0);
}
";
    run_pair(
        "c2",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
}

// C3: EXPECT_EQ(a, a): only the first requalified; second argument untouched.
#[test]
fn zz_c3_expect_eq_same() {
    let src = "\
namespace legacy { int a(); }
void fail_eq(const char*, const char*);
#define EXPECT_EQ(a, b) ((a) == (b) ? (void)0 : fail_eq(#a, #b))
void check() {
    EXPECT_EQ(legacy::a(), legacy::a());
}
";
    run_pair(
        "c3",
        src,
        &["legacy::a()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::a", 0, spelled(0, "acme::a")),
        ],
    );
}

// C4: stringised from one argument, substituted from another (b stringised only).
#[test]
fn zz_c4_other_arg() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define M(a, b) ((a) ? (void)0 : fail(#b))
void check() {
    M(legacy::f() == 0, legacy::f() == 0);
}
";
    run_pair(
        "c4",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("legacy::f", 1, spelled(0, "acme::f")),
        ],
    );
}

// C5: second-level stringising of a macro name argument: XSTR(NSF) with NSF -> legacy::f.
#[test]
fn zz_c5_xstr_macro_name() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define STR(x) #x
#define XSTR(x) STR(x)
#define NSF legacy::f
#define ASSERT(x) ((x) ? (void)0 : fail(XSTR(x)))
void check() {
    ASSERT(NSF() == 0);
}
";
    run_pair(
        "c5",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
}

// C6: `#` and `##` on the same parameter.
#[test]
fn zz_c6_hash_and_paste() {
    let src = "\
namespace legacy { int f(); int f_v(); }
void fail(const char*);
#define M(x) ((x() + x##_v()) ? (void)0 : fail(#x))
void check() {
    using namespace legacy;
    M(f);
}
";
    run_pair(
        "c6",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("namespace legacy;", 0, lit("namespace acme;")),
            ("f", occ_at(src, "f", src.find("M(f)").unwrap() + 2), spelled(0, "acme::f")),
        ],
    );
}

// C7: argument holding a raw string and an escaped string.
#[test]
fn zz_c7_raw_string_arg() {
    let src = "\
namespace legacy { int f(const char*); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f(R\"(a\\b\"c)\") == 0);
    ASSERT(legacy::f(\"q\\\"x\\\\y\") == 0);
}
";
    run_pair(
        "c7",
        src,
        &["legacy::f(const char *)"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("legacy::f", 1, spelled(0, "acme::f")),
        ],
    );
}

// C8: line splice inside the edited token (fail closed expected).
#[test]
fn zz_c8_splice_in_token() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(leg\\\nacy::f() == 0);
}
";
    run_pair(
        "c8",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("leg\\\nacy::f", 0, spelled(0, "acme::f")),
        ],
    );
}

// D1: binding: argument substituted twice, the second copy under a block-scope
// using-declaration; post drops the qualifier.
#[test]
fn zz_d1_binding_two_copies() {
    let src = "\
namespace legacy { int f(); }
namespace other { int f(); }
using legacy::f;
void fail(const char*);
#define M(x) (((x) + [] { using other::f; return (x); }()) ? (void)0 : fail(#x))
void check() {
    M(legacy::f());
}
";
    run_pair(
        "d1",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("using legacy::f", 0, lit("using acme::f")),
            ("legacy::f", 1, spelled(0, "f")),
        ],
    );
}

// D2: ADL: unqualified call found by ADL, requalified.
#[test]
fn zz_d2_adl() {
    let src = "\
namespace legacy { struct X {}; int f(X); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    legacy::X v;
    ASSERT(f(v) == 0);
}
";
    run_pair(
        "d2",
        src,
        &["legacy::f(legacy::X)"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("f", occ_at(src, "f", src.find("f(v)").unwrap()), spelled(0, "acme::f")),
            ("legacy::X v", 0, lit("acme::X v")),
        ],
    );
}

const Q3_SRC: &str = include_str!("/Volumes/AgentWork/slip-helper/.build/review-188/pairs/q3.cpp");

#[test]
fn zz_q3_dump_stringised() {
    use slip_kiln::kiln::ast::expr::ExprKind;
    use slip_kiln::kiln::ast::{ExprId, StringLitId};
    use slip_kiln::kiln::pp::{MadeKind, Origin};
    let fx = Fx::new("q3", &[("a.cpp", Q3_SRC)]);
    let o = fx.observer("a.cpp", &[], 0);
    let mut opts = slip_kiln::ParseOptions::default();
    opts.written = true;
    opts.pp_record = true;
    let (_shard, out) = slip_kiln::parse_observer_with(&o, Phase::Map, ROUND, opts, |unit| {
        let ast = unit.ast();
        let sm = unit.sm();
        let pp = unit.pp_record().unwrap();
        let mut lines = Vec::new();
        for i in 1..=ast.exprs.len() {
            let Some(e) = ExprId::try_new(i as u32) else { continue };
            let n = ast.exprs.get(e);
            if n.kind() != ExprKind::StringLiteral {
                continue;
            }
            let loc = n.loc();
            let Origin::Made { kind: MadeKind::Stringize, .. } = pp.origin(sm, loc) else { continue };
            let mt = pp.made_text(sm, loc).unwrap_or("<none>").to_owned();
            let lb = StringLitId::try_new(n.a()).map(|id| String::from_utf8_lossy(ast.strings.get(id).1).into_owned());
            lines.push(format!("KILN {mt}\tAST={lb:?}"));
        }
        (unit.errors(), lines)
    })
    .unwrap();
    let (errs, lines) = out.unwrap();
    eprintln!("ZZ q3 errors={errs}");
    for l in lines {
        eprintln!("{l}");
    }
}

// Q4: forged overlays (hand-made spans) through verify.
#[test]
fn zz_q4_forged() {
    let pre = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(0==legacy::f());
}
";
    let post = "\
namespace acme { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(0==acme::f());
}
";
    let fx = Fx::new("q4", &[("a.cpp", pre)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key = fx.pre_key(&o, "legacy::f()");
    let path = fx.path("a.cpp");
    let ns_pre = pre.find("legacy").unwrap() as u64;
    let lo = pre.find("legacy::f").unwrap() as u64;
    let plo = post.find("acme::f").unwrap() as u64;
    let honest = vec![
        OverlaySpan { pre_lo: ns_pre, pre_hi: ns_pre + 6, post_lo: ns_pre, post_hi: ns_pre + 4 },
        OverlaySpan { pre_lo: lo, pre_hi: lo + 9, post_lo: plo, post_hi: plo + 7 },
    ];
    let mk = |spans: Vec<OverlaySpan>, ob: (u64, u64)| Overlay {
        edits: Digest([7; 32]),
        files: vec![OverlayFile {
            path: path.clone(),
            pre: content(pre.as_bytes()),
            post: content(post.as_bytes()),
            spans,
        }],
        spellings: vec![Obligation { file: 0, lo: ob.0, hi: ob.1, key }],
    };
    let decl = || ns_declared("acme", "legacy", vec![]);
    let cases: Vec<(&str, Vec<OverlaySpan>, (u64, u64))> = vec![
        ("honest", honest.clone(), (plo, plo + 7)),
        // span list missing the namespace span (hides a changed byte)
        ("missing-span", vec![honest[1]], (plo, plo + 7)),
        // markable span shifted by one byte in pre
        ("shifted", vec![honest[0], OverlaySpan { pre_lo: lo - 1, pre_hi: lo + 9, post_lo: plo - 1, post_hi: plo + 7 }], (plo - 1, plo + 7)),
        // a span covering everything (one big span, not markable)
        ("whole", vec![OverlaySpan { pre_lo: 0, pre_hi: pre.len() as u64, post_lo: 0, post_hi: post.len() as u64 }], (plo, plo + 7)),
    ];
    for (tag, spans, ob) in cases {
        let ov = mk(spans, ob);
        if let Err(e) = ov.validate() {
            eprintln!("ZZ q4 {tag}: validate refused: {e:?}");
            continue;
        }
        let id = fx.publish_overlay(&ov, &[post.as_bytes()]);
        let (s, _) = fx.verify_overlay(&o, id, &ov, decl());
        report(&format!("q4 {tag}"), &s);
    }
    // decode-level: truncation, overlap, out-of-range, v2 with no spans.
    let good = mk(honest.clone(), (plo, plo + 7)).to_bytes();
    for cut in [1usize, 8, 40, good.len() / 2, good.len() - 1] {
        let r = Overlay::from_bytes(&good[..good.len() - cut]);
        eprintln!("ZZ q4 trunc {cut}: {:?}", r.as_ref().map(|_| ()).map_err(|e| e.to_string()));
    }
    let overlap = mk(vec![honest[1], honest[1]], (plo, plo + 7));
    eprintln!("ZZ q4 overlap validate: {:?}", overlap.validate().map_err(|e| e.to_string()));
    let oob = mk(vec![OverlaySpan { pre_lo: 0, pre_hi: pre.len() as u64 + 1, post_lo: 0, post_hi: 1 }], (plo, plo + 7));
    eprintln!("ZZ q4 oob validate: {:?}", oob.validate().map_err(|e| e.to_string()));
}

// Q3c: template-id span, template name span, operator name, own `::` prefix.
#[test]
fn zz_q3c_spans() {
    let src = "\
namespace legacy { template <class T> int f(); struct X { bool operator==(const X&) const; }; bool operator!=(X, X); int g(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void a1() { ASSERT(legacy::f<int>() == 0); }
";
    // T1: span over the template-id (pre range wider than the reference)
    run_pair("q3c-tid", src, &["legacy::f"], vec![
        ("namespace legacy", 0, lit("namespace acme")),
        ("legacy::f<int>", 0, spelled(0, "acme::f<int>")),
    ]);
    // T2: span over the template name only
    run_pair("q3c-tname", src, &["legacy::f"], vec![
        ("namespace legacy", 0, lit("namespace acme")),
        ("legacy::f", 0, spelled(0, "acme::f")),
    ]);
    let src2 = "\
namespace legacy { struct X { }; bool operator!=(X, X); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void a2() { legacy::X a, b; ASSERT(legacy::operator!=(a, b)); }
";
    run_pair("q3c-op", src2, &["legacy::operator!=(legacy::X, legacy::X)"], vec![
        ("namespace legacy", 0, lit("namespace acme")),
        ("legacy::X a", 0, lit("acme::X a")),
        ("legacy::operator!=", 0, spelled(0, "acme::operator!=")),
    ]);
    let src3 = "\
namespace legacy { int g(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void a3() { ASSERT(::legacy::g() == 0); }
";
    // own `::` prefix: span without the `::`
    run_pair("q3c-glob-inner", src3, &["legacy::g()"], vec![
        ("namespace legacy", 0, lit("namespace acme")),
        ("legacy::g", 0, spelled(0, "acme::g")),
    ]);
    // own `::` prefix: span with it
    run_pair("q3c-glob-whole", src3, &["legacy::g()"], vec![
        ("namespace legacy", 0, lit("namespace acme")),
        ("::legacy::g", 0, spelled(0, "::acme::g")),
    ]);
}

// G4 probe: an unmarked token that does not align (line splice inside it),
// plus a whitespace change between unmarked tokens after it.
#[test]
fn zz_g4_misaligned_unmarked() {
    let src = "\
namespace legacy { int f(); }
int cafe;
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f() + ca\\\nfe+1 == 1);
}
";
    run_pair("g4", src, &["legacy::f()"], vec![
        ("namespace legacy", 0, lit("namespace acme")),
        ("legacy::f", 0, spelled(0, "acme::f")),
        ("+1", 0, lit(" + 1")),
    ]);
}
