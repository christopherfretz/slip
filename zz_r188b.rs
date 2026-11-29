#![allow(dead_code, unused_imports, clippy::all)]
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
/// Runs a single-file `slip_apply::build` overlay pair and returns its verify
/// shard.
fn run_apply_pair(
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
    let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
    shard
}

fn assert_verified_with_strings(tag: &str, shard: &Shard) {
    let v = shard
        .verdict
        .as_ref()
        .unwrap_or_else(|| panic!("{tag}: missing verdict; outcome={:?}", shard.outcome));
    assert_eq!(v.kind, VerdictKind::Verified, "{tag}: expected Verified, got {v:?}");
    let strings: u64 = shard.relaxed.as_ref().map_or(0, |r| r.iter().map(|a| a.strings).sum());
    assert!(strings >= 1, "{tag}: expected strings >= 1, got {strings}");
}

fn assert_mismatch_changed(tag: &str, shard: &Shard) {
    let v = shard
        .verdict
        .as_ref()
        .unwrap_or_else(|| panic!("{tag}: missing verdict; outcome={:?}", shard.outcome));
    assert_eq!(v.kind, VerdictKind::Mismatch, "{tag}: expected Mismatch, got {v:?}");
    assert!(
        v.findings.iter().any(|f| f.kind == FindingKind::Changed),
        "{tag}: expected FindingKind::Changed, got {:?}",
        v.findings
    );
}

/// WP-188 FR1 (WA1 / MF1): every separator `s_j` outside a marked run (before a
/// marked run, after a marked run, between two adjacent marked runs, at the
/// start/end of the stringised argument, or next to a forged insertion span) is
/// written into unmarked content and checked byte-for-byte.

// ======================= review-188 round b probes =========================

const PAIRS: &str = "/Volumes/AgentWork/slip-helper/.build/review-188/b/pairs";

fn find_occ(src: &str, needle: &str, occ: usize) -> usize {
    src.match_indices(needle)
        .nth(occ)
        .unwrap_or_else(|| panic!("needle `{needle}` occ {occ} not found"))
        .0
}

fn piece_text(p: &[TestPiece]) -> String {
    p.iter()
        .map(|tp| match tp {
            TestPiece::Lit(t) | TestPiece::Spelled(_, t) => t.clone(),
        })
        .collect()
}

fn apply_text(src: &str, edits: &[(&str, usize, Vec<TestPiece>)]) -> String {
    let mut v: Vec<(usize, usize, String)> = edits
        .iter()
        .map(|(n, o, p)| {
            let lo = find_occ(src, n, *o);
            (lo, lo + n.len(), piece_text(p))
        })
        .collect();
    v.sort();
    let mut out = src.to_owned();
    for (lo, hi, t) in v.into_iter().rev() {
        out.replace_range(lo..hi, &t);
    }
    out
}

fn dump(tag: &str, pre: &str, post: &str) {
    std::fs::create_dir_all(PAIRS).unwrap();
    std::fs::write(format!("{PAIRS}/{tag}_pre.cpp"), pre).unwrap();
    std::fs::write(format!("{PAIRS}/{tag}_post.cpp"), post).unwrap();
}

fn zz_line(tag: &str, expect: &str, s: &Shard) {
    let v = s.verdict.as_ref();
    let kind = v.map(|v| format!("{:?}", v.kind)).unwrap_or_else(|| format!("NONE {:?}", s.outcome));
    let f: Vec<FindingKind> = v.map(|v| v.findings.iter().map(|f| f.kind).collect()).unwrap_or_default();
    let reason = v.map(|v| v.reason.clone()).unwrap_or_default();
    let strings: u64 = s.relaxed.as_ref().map_or(0, |r| r.iter().map(|a| a.strings).sum());
    eprintln!("ZZB {tag}: expect={expect} verdict={kind} strings={strings} findings={f:?} reason={reason:?}");
}

fn case(tag: &str, expect: &str, src: &str, keys: &[&str], edits: Vec<(&str, usize, Vec<TestPiece>)>) {
    let post = apply_text(src, &edits);
    dump(tag, src, &post);
    let s = run_apply_pair(tag, src, keys, edits);
    zz_line(tag, expect, &s);
}

const HDR: &str = "\
namespace legacy { int f(); int g(); struct T {}; struct C { T m; }; }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
#define F(y) y
#define S(x) #x
#define ASSERT2(x) ((x) ? (void)0 : fail(S(x)))
";

fn src_with(body: &str) -> String {
    format!("{HDR}void check() {{\n    {body}\n}}\n")
}

fn ns() -> (&'static str, usize, Vec<TestPiece>) {
    ("namespace legacy", 0, lit("namespace acme"))
}


fn sp(k: usize, t: &str) -> Vec<TestPiece> {
    spelled(k, t)
}

// ---- Q1a: run at very start/end, with space/comment outside the argument ----
#[test]
fn zz_q1a_start_end_outside() {
    let f = &["legacy::f()"];
    let s = src_with("ASSERT(legacy::f());");
    case("q1a-start-add-space", "Verified(string exact)", &s, f,
        vec![ns(), ("    ASSERT(", 0, lit("    ASSERT( ")), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q1a-start-add-comment", "Verified(string exact)", &s, f,
        vec![ns(), ("    ASSERT(", 0, lit("    ASSERT(/*c*/")), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q1a-start-add-newline-comment", "Verified(string exact)", &s, f,
        vec![ns(), ("    ASSERT(", 0, lit("    ASSERT(/*\n*/")), ("legacy::f", 0, sp(0, "acme::f"))]);
    let s2 = src_with("ASSERT( legacy::f());");
    case("q1a-start-remove-space", "Verified(string exact)", &s2, f,
        vec![ns(), ("    ASSERT( ", 0, lit("    ASSERT(")), ("legacy::f", 0, sp(0, "acme::f"))]);
    let e = src_with("ASSERT(&legacy::f);");
    case("q1a-end-add-space", "Verified(string exact)", &e, f,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), (");\n}", 0, lit(" );\n}"))]);
    case("q1a-end-add-comment", "Verified(string exact)", &e, f,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), (");\n}", 0, lit("/*c*/);\n}"))]);
    let e2 = src_with("ASSERT(&legacy::f \\\n );");
    case("q1a-end-remove-splice", "Verified(string exact)", &e2, f,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), (" \\\n );", 0, lit(");"))]);
    // whole argument is the run
    let w = src_with("ASSERT2(legacy::f);");
    let _ = w;
    // EXPECT_EQ-like two-arg macro: run beside the `,`
    let q = format!("{HDR}#define EQ(a, b) (((a) == (b)) ? (void)0 : (fail(#a), fail(#b)))\nvoid check() {{\n    int (*p)() = nullptr;\n    EQ(p,&legacy::f);\n    EQ(legacy::f,p);\n}}\n");
    case("q1a-comma-after-add-space", "Verified(string exact)", &q, f,
        vec![ns(), ("    EQ(p,", 0, lit("    EQ(p, ")), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::f", 1, sp(0, "acme::f"))]);
    case("q1a-comma-before-add-space", "Verified(string exact)", &q, f,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::f", 1, sp(0, "acme::f")), (",p);\n}", 0, lit(" , p);\n}"))]);
    // inside the argument, beside the run: must be Mismatch
    case("q1a-start-plus-inner-space", "Mismatch", &src_with("ASSERT(legacy::f()==0);"), f,
        vec![ns(), ("    ASSERT(", 0, lit("    ASSERT( ")), ("legacy::f", 0, sp(0, "acme::f")), ("()==0", 0, lit(" ()==0"))]);
}

// ---- Q1b: two marked runs separated by splice / comment with newline / `/**/` ----
#[test]
fn zz_q1b_two_runs() {
    let k = &["legacy::T", "legacy::C"];
    let s = src_with("ASSERT(static_cast<legacy::T legacy::C::*>(nullptr) == nullptr);");
    // Build manually with exact offsets via a helper source that puts the
    // separator on its own: use a forged literal spanning only the separator.
    for (tag, sep) in [
        ("q1b-sep-splice", " \\\n"),
        ("q1b-sep-newline-comment", "/*\n*/"),
        ("q1b-sep-empty-comment", "/**/"),
        ("q1b-sep-two-spaces-tab", " \t "),
    ] {
        run_sep_case(tag, &s, sep);
    }
    // pre has `/**/`, post has a space
    let s2 = src_with("ASSERT(static_cast<legacy::T/**/legacy::C::*>(nullptr) == nullptr);");
    case("q1b-pre-comment-post-plain", "Verified", &s2, k,
        vec![ns(), ("legacy::T", 0, sp(0, "acme::T")), ("/**/", 0, lit(" ")), ("legacy::C", 0, sp(1, "acme::C"))]);
    // two runs separated by an unmarked token, separator next to both changed
    let s3 = src_with("ASSERT(legacy::f()+legacy::g());");
    case("q1b-plus-honest", "Verified", &s3, &["legacy::f()", "legacy::g()"],
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::g", 0, sp(1, "acme::g"))]);
    case("q1b-plus-space-before-second", "Mismatch", &s3, &["legacy::f()", "legacy::g()"],
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("()+", 0, lit("()+ ")), ("legacy::g", 0, sp(1, "acme::g"))]);
}

/// Replaces the single space between `legacy::T` and `legacy::C` with `sep`
/// (a literal span covering exactly that space), the two names by Spelled.
fn run_sep_case(tag: &str, src: &str, sep: &str) {
    // Space is at find("legacy::T") + 9.
    let t_at = src.find("legacy::T legacy::C").unwrap();
    let space_at = t_at + 9;
    let occ = src.match_indices(' ').position(|(i, _)| i == space_at).unwrap();
    let edits: Vec<(&str, usize, Vec<TestPiece>)> = vec![
        ns(),
        ("legacy::T", 0, sp(0, "acme::T")),
        (" ", occ, lit(sep)),
        ("legacy::C", 0, sp(1, "acme::C")),
    ];
    case(tag, "Verified(string same)", src, &["legacy::T", "legacy::C"], edits);
}

// ---- Q1c: run inside a nested macro argument, stringised at the outer level only ----
#[test]
fn zz_q1c_nested() {
    let f = &["legacy::f()"];
    let s = src_with("ASSERT(F(legacy::f)());");
    case("q1c-honest", "Verified", &s, f, vec![ns(), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q1c-space-before-in-F", "Mismatch", &s, f,
        vec![ns(), ("    ASSERT(F(", 0, lit("    ASSERT(F( ")), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q1c-space-after-in-F", "Mismatch", &s, f,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), (")());", 0, lit(" )());"))]);
    // S(x) inside the body: argument is macro-expanded first
    let s2 = src_with("ASSERT2(F(legacy::f)());");
    case("q1c2-honest", "Verified", &s2, f, vec![ns(), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q1c2-space-before-in-F", "Verified-or-fail-closed(string same per clang)", &s2, f,
        vec![ns(), ("    ASSERT2(F(", 0, lit("    ASSERT2(F( ")), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q1c2-space-after-F-call", "Mismatch", &s2, f,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), (")());", 0, lit(") ());"))]);
    let s3 = src_with("ASSERT(S(legacy::f)[0] == 'l' || legacy::f());");
    let _ = s3;
}

// ---- Q1d: edit span ending where the markable span starts; span with separator + part of a token ----
#[test]
fn zz_q1d_edges() {
    let f = &["legacy::f()"];
    let s = src_with("ASSERT(0 ==legacy::f());");
    case("q1d-abut-remove-inner-sep", "Mismatch", &s, f,
        vec![ns(), ("0 ==", 0, lit("0==")), ("legacy::f", 0, sp(0, "acme::f"))]);
    let s2 = src_with("ASSERT(legacy::f() ==0);");
    case("q1d-sep-plus-part-token", "Mismatch", &s2, f,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), (" =", 0, lit("="))]);
    let s3 = src_with("ASSERT(&legacy::f ==nullptr);");
    case("q1d-sep-after-run-plus-part-token", "Mismatch", &s3, f,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), (" =", 0, lit("="))]);
}

// ---- Q2: honest requalifications in real macro shapes ----
#[test]
fn zz_q2_honest() {
    let f = &["legacy::f()"];
    let fg = &["legacy::f()", "legacy::g()"];
    let ca = |body: &str| format!("#include <cassert>\nnamespace legacy {{ int f(); int g(); }}\nvoid check() {{\n    {body}\n}}\n");
    case("q2-assert", "Verified", &ca("assert(legacy::f());"), f, vec![ns(), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q2-assert-spaces", "Verified", &ca("assert( legacy::f () == 1 );"), f, vec![ns(), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q2-assert-nospace-two", "Verified", &ca("assert(legacy::f()==1&&legacy::g());"), fg,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::g", 0, sp(1, "acme::g"))]);
    case("q2-assert-global-qual", "Verified", &ca("assert(::legacy::f());"), f, vec![ns(), ("::legacy::f", 0, sp(0, "::acme::f"))]);
    case("q2-assert-add-global", "Verified", &ca("assert(1==legacy::f());"), f, vec![ns(), ("legacy::f", 0, sp(0, "::acme::f"))]);
    case("q2-assert-multiline", "Verified", &ca("assert(legacy::f()\n           == 1);"), f, vec![ns(), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q2-assert-spaced-name", "Verified", &ca("assert(legacy :: f() == 1);"), f, vec![ns(), ("legacy :: f", 0, sp(0, "acme::f"))]);

    let gt = GT;
    let g = |body: &str| format!("{gt}void check() {{\n    {body}\n}}\n");
    case("q2-eq", "Verified", &g("EXPECT_EQ(legacy::f(), 1);"), f, vec![ns(), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q2-eq-nospace", "Verified", &g("EXPECT_EQ(legacy::f(),1);"), f, vec![ns(), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q2-eq-spaces", "Verified", &g("EXPECT_EQ( 1 , legacy::f () );"), f, vec![ns(), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q2-eq-both", "Verified", &g("EXPECT_EQ(legacy::f(), legacy::g());"), fg,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::g", 0, sp(1, "acme::g"))]);
    case("q2-true-msg", "Verified", &g("EXPECT_TRUE(legacy::f()) << \"msg\";"), f, vec![ns(), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q2-true-msg-spaces", "Verified", &g("EXPECT_TRUE( legacy::f ( ) ) << \"msg\";"), f, vec![ns(), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q2-true-unexplained", "Mismatch", &g("EXPECT_TRUE(legacy::f()) << \"msg\";"), f,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), (")) <<", 0, lit(" )) <<"))]);
    let a = |body: &str| src_with(body);
    case("q2-mimic-spaces", "Verified", &a("ASSERT(legacy::f ( ) == 0);"), f, vec![ns(), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("q2-mimic-add-global-nospace", "Verified", &a("ASSERT(0==legacy::f());"), f, vec![ns(), ("legacy::f", 0, sp(0, "::acme::f"))]);
}

const GT: &str = "\
namespace legacy { int f(); int g(); }
namespace testing {
struct AssertionResult { bool ok; explicit AssertionResult(bool b) : ok(b) {} explicit operator bool() const { return ok; } };
struct Message { Message& operator<<(const char*) { return *this; } };
namespace internal {
struct AssertHelper { AssertHelper(const char*); void operator=(const Message&) const; };
const char* GetBoolAssertionFailureMessage(const AssertionResult&, const char*, const char*, const char*);
struct EqHelper { template <class A, class B> static AssertionResult Compare(const char*, const char*, const A& a, const B& b) { return AssertionResult(a == b); } };
}
}
#define GTEST_AMBIGUOUS_ELSE_BLOCKER_ switch (0) case 0: default:
#define GTEST_MESSAGE_(message) ::testing::internal::AssertHelper(message) = ::testing::Message()
#define GTEST_NONFATAL_FAILURE_(message) GTEST_MESSAGE_(message)
#define GTEST_TEST_BOOLEAN_(expression, text, actual, expected, fail) \\
  GTEST_AMBIGUOUS_ELSE_BLOCKER_ \\
  if (const ::testing::AssertionResult gtest_ar_ = ::testing::AssertionResult(expression)) \\
    ; \\
  else \\
    fail(::testing::internal::GetBoolAssertionFailureMessage(gtest_ar_, text, #actual, #expected))
#define EXPECT_TRUE(condition) GTEST_TEST_BOOLEAN_(condition, #condition, false, true, GTEST_NONFATAL_FAILURE_)
#define GTEST_ASSERT_(expression, on_failure) GTEST_AMBIGUOUS_ELSE_BLOCKER_ if (const ::testing::AssertionResult gtest_ar = (expression)) ; else on_failure(\"x\")
#define GTEST_PRED_FORMAT2_(pred_format, v1, v2, on_failure) GTEST_ASSERT_(pred_format(#v1, #v2, v1, v2), on_failure)
#define EXPECT_PRED_FORMAT2(pred_format, v1, v2) GTEST_PRED_FORMAT2_(pred_format, v1, v2, GTEST_NONFATAL_FAILURE_)
#define EXPECT_EQ(val1, val2) EXPECT_PRED_FORMAT2(::testing::internal::EqHelper::Compare, val1, val2)
";

type Sp = (u64, u64, u64, u64);

fn forged(tag: &str, expect: &str, pre: &str, post: &str, spans: Vec<Sp>, obs: Vec<(u64, u64, usize)>, keys: &[&str]) {
    dump(tag, pre, post);
    let fx = Fx::new(tag, &[("a.cpp", pre)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let ks: Vec<Digest> = keys.iter().map(|k| fx.pre_key(&o, k)).collect();
    let ov = Overlay {
        edits: Digest([0x7a; 32]),
        files: vec![OverlayFile {
            path: fx.path("a.cpp"),
            pre: content(pre.as_bytes()),
            post: content(post.as_bytes()),
            spans: spans
                .iter()
                .map(|&(a, b, c, d)| OverlaySpan { pre_lo: a, pre_hi: b, post_lo: c, post_hi: d })
                .collect(),
        }],
        spellings: obs.iter().map(|&(lo, hi, k)| Obligation { file: 0, lo, hi, key: ks[k] }).collect(),
    };
    if let Err(e) = ov.validate() {
        eprintln!("ZZB {tag}: expect={expect} overlay invalid: {e:?}");
        return;
    }
    let ov_id = fx.publish_overlay(&ov, &[post.as_bytes()]);
    let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
    zz_line(tag, expect, &shard);
}

fn ns_span(pre: &str) -> Sp {
    let n = pre.find("legacy").unwrap() as u64;
    (n, n + 6, n, n + 4)
}

#[test]
fn zz_q1e_forged() {
    let pre = src_with("ASSERT(0==legacy::f());");
    let lo = pre.find("legacy::f").unwrap() as u64;
    let hi = lo + 9;
    // F1: zero-width insertions on both sides of the markable span.
    let post = pre.replace("namespace legacy", "namespace acme").replace("0==legacy::f()", "0== acme::f ()");
    let plo = post.find("acme::f").unwrap() as u64;
    let phi = plo + 7;
    forged("f1-ins-both-sides", "Mismatch", &pre, &post,
        vec![ns_span(&pre), (lo, lo, plo - 1, plo), (lo, hi, plo, phi), (hi, hi, phi, phi + 1)],
        vec![(plo, phi, 0)], &["legacy::f()"]);
    // F2: deletion of `==` adjacent before, markable post range widened to `== acme::f`.
    let post2 = pre.replace("namespace legacy", "namespace acme").replace("0==legacy::f()", "0== acme::f()");
    let peq = post2.find("== acme::f").unwrap() as u64;
    let phi2 = post2.find("acme::f").unwrap() as u64 + 7;
    forged("f2-del-and-widened-post", "Mismatch", &pre, &post2,
        vec![ns_span(&pre), (lo - 2, lo, peq, peq), (lo, hi, peq, phi2)],
        vec![(peq, phi2, 0)], &["legacy::f()"]);
    // F2b: same, obligation at the honest range only (post range not an obligation).
    forged("f2b-del-and-widened-post-honest-ob", "Mismatch", &pre, &post2,
        vec![ns_span(&pre), (lo - 2, lo, peq, peq), (lo, hi, peq, phi2)],
        vec![(phi2 - 7, phi2, 0)], &["legacy::f()"]);
    // F3: literal spans touching both ends (replace `==` -> `== ` and `()` -> ` ()`).
    let post3 = post.clone();
    forged("f3-literal-both-sides", "Mismatch", &pre, &post3,
        vec![ns_span(&pre), (lo - 2, lo, plo - 3, plo), (lo, hi, plo, phi), (hi, hi + 2, phi, phi + 3)],
        vec![(plo, phi, 0)], &["legacy::f()"]);
    // F4 (Q3): one token covered at its start by span A and at its end by span B.
    let pre4 = src_with("ASSERT(legacy::f());");
    let lo4 = pre4.find("legacy::f").unwrap() as u64;
    let post4 = pre4.replace("namespace legacy", "namespace acme").replace("legacy::f()", "acme::f()");
    let plo4 = post4.find("acme::f").unwrap() as u64;
    forged("f4-straddle-two-spans", "Mismatch", &pre4, &post4,
        vec![ns_span(&pre4), (lo4, lo4 + 3, plo4, plo4 + 2), (lo4 + 3, lo4 + 9, plo4 + 2, plo4 + 7)],
        vec![(plo4, plo4 + 2, 0), (plo4 + 2, plo4 + 7, 0)], &["legacy::f()"]);
    // F4b: token `f` straddled: A = `legacy::` + nothing, B covers `f` partially? use A=[legacy::f minus last byte], B=[last byte, + `(`]
    let pre5 = src_with("ASSERT(legacy::ff());");
    let pre5 = pre5.replace("int f();", "int ff();");
    let lo5 = pre5.find("legacy::ff").unwrap() as u64;
    let post5 = pre5.replace("namespace legacy", "namespace acme").replace("legacy::ff()", "acme::ff()");
    let plo5 = post5.find("acme::ff").unwrap() as u64;
    forged("f4b-straddle-last-token", "Mismatch", &pre5, &post5,
        vec![ns_span(&pre5), (lo5, lo5 + 9, plo5, plo5 + 7), (lo5 + 9, lo5 + 10, plo5 + 7, plo5 + 8)],
        vec![(plo5, plo5 + 7, 0), (plo5 + 7, plo5 + 8, 0)], &["legacy::ff()"]);
}

#[test]
fn zz_ctrl_nostring() {
    let f = &["legacy::f()"];
    let c = format!("{HDR}#define CALL(x) ((x) ? (void)0 : fail(\"\"))\nvoid check() {{\n    CALL(F(legacy::f)());\n}}\n");
    case("ctrl-nested-F-nostring", "Verified", &c, f, vec![ns(), ("legacy::f", 0, sp(0, "acme::f"))]);
    let g = GT.replace("#v1, #v2", "\"a\", \"b\"").replace("#condition", "\"c\"");
    let gs = format!("{g}void check() {{\n    EXPECT_EQ(legacy::f(), 1);\n    EXPECT_TRUE(legacy::f()) << \"msg\";\n}}\n");
    case("ctrl-gtest-nostring", "Verified", &gs, f, vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::f", 1, sp(0, "acme::f"))]);
}

#[test]
fn zz_dbg_splice_spans() {
    let src = src_with("ASSERT(static_cast<legacy::T legacy::C::*>(nullptr) == nullptr);");
    let t_at = src.find("legacy::T legacy::C").unwrap();
    let space_at = t_at + 9;
    let occ = src.match_indices(' ').position(|(i, _)| i == space_at).unwrap();
    for sep in [" \\\n", "/**/", " \t "] {
        let fx = Fx::new("dbg", &[("a.cpp", &src)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let ks: Vec<Digest> = ["legacy::T", "legacy::C"].iter().map(|k| fx.pre_key(&o, k)).collect();
        let edits = vec![ns(), ("legacy::T", 0, sp(0, "acme::T")), (" ", occ, lit(sep)), ("legacy::C", 0, sp(1, "acme::C"))];
        let (ov, _) = fx.build_overlay(&[("a.cpp", edits.clone())], ks);
        let post = apply_text(&src, &edits);
        eprintln!("ZZS sep={sep:?} pre_space_at={space_at}");
        for s in &ov.files[0].spans {
            eprintln!("ZZS span pre[{},{})={:?} post[{},{})={:?}", s.pre_lo, s.pre_hi, &src[s.pre_lo as usize..s.pre_hi as usize], s.post_lo, s.post_hi, &post[s.post_lo as usize..s.post_hi as usize]);
        }
        for ob in &ov.spellings {
            eprintln!("ZZS ob [{},{})={:?}", ob.lo, ob.hi, &post[ob.lo as usize..ob.hi as usize]);
        }
    }
}

// ---- M4 / M5 survivors ----
#[test]
fn zz_m45() {
    // M5: the stringised argument holds only a prefix of the edited name.
    let s = format!("{HDR}#define S1(a, b) (((a b)()) ? (void)0 : fail(#a))\nvoid check() {{\n    S1(legacy::, f);\n}}\n");
    case("m5-prefix-honest", "?", &s, &["legacy::f()"], vec![ns(), ("legacy::, f", 0, sp(0, "acme::, f"))]);
    case("m5-prefix-qual-only", "?", &s, &["legacy::f()"], vec![ns(), ("legacy::", 0, sp(0, "acme::"))]);
    // M4: one name substituted twice, the copies adjacent.
    let d = format!("{HDR}#define D(x) ASSERT(static_cast<x x::*>(nullptr) == nullptr)\nvoid check() {{\n    D(legacy::C);\n}}\n");
    case("m4-dup-adjacent-honest", "Verified", &d, &["legacy::C"], vec![ns(), ("legacy::C", 0, sp(0, "acme::C"))]);
    case("m4-dup-adjacent-body-comment", "Verified(string same)", &d, &["legacy::C"],
        vec![ns(), ("x x::*", 0, lit("x/**/x::*")), ("legacy::C", 0, sp(0, "acme::C"))]);
    case("m4-dup-adjacent-body-sep", "Mismatch", &d, &["legacy::C"],
        vec![ns(), ("<x x::*>", 0, lit("< x x::*>")), ("legacy::C", 0, sp(0, "acme::C"))]);
}
