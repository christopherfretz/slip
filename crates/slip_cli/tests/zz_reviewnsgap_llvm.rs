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

thread_local! {
    static REBUILT: std::cell::RefCell<Vec<Vec<u8>>> = const { std::cell::RefCell::new(Vec::new()) };
}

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
        let base = common::work_root().join(format!("r188fu-{name}-{}-{n}", std::process::id()));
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
        let rebuilt = REBUILT.with(|r| r.borrow().clone());
        Ownership { owned: vec![bytes(&self.subject)], readonly: vec![], rebuilt }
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
    flags: &[&str],
    src: &str,
    keys: &[&str],
    edits: Vec<(&str, usize, Vec<TestPiece>)>,
) -> Shard {
    let fx = Fx::new(tag, &[("a.cpp", src)]);
    let o = fx.observer("a.cpp", flags, 0);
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

const PAIRS: &str = "/Volumes/AgentWork/slip-helper/.build/review-188/fu/pairs";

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
    eprintln!("ZZF {tag}: expect={expect} verdict={kind} strings={strings} findings={f:?} reason={reason:?}");
}

fn case(tag: &str, expect: &str, src: &str, keys: &[&str], edits: Vec<(&str, usize, Vec<TestPiece>)>) {
    case_f(tag, expect, &[], src, keys, edits);
}

fn case_f(tag: &str, expect: &str, flags: &[&str], src: &str, keys: &[&str], edits: Vec<(&str, usize, Vec<TestPiece>)>) -> Shard {
    let post = apply_text(src, &edits);
    dump(tag, src, &post);
    std::fs::write(format!("{PAIRS}/{tag}.flags"), flags.join("\n")).unwrap();
    let s = run_apply_pair(tag, flags, src, keys, edits);
    zz_line(tag, expect, &s);
    s
}


// ======================= review-188 follow-up probes =======================

const HDR: &str = "\
namespace legacy { int f(); int g(); const char* s(); }
void fail(const char*);
#define S(x) #x
#define S2(x) #x
#define XS(x) S2(x)
#define PASS(s) (s)
#define W(a) a
";

fn ns() -> (&'static str, usize, Vec<TestPiece>) {
    ("namespace legacy", 0, lit("namespace acme"))
}

fn sp(k: usize, t: &str) -> Vec<TestPiece> {
    spelled(k, t)
}

fn with_defs(defs: &str, body: &str) -> String {
    format!("{HDR}{defs}\nvoid check() {{\n    {body}\n}}\n")
}

fn f1() -> Vec<(&'static str, usize, Vec<TestPiece>)> {
    vec![ns(), ("legacy::f", 0, sp(0, "acme::f"))]
}

const F: &[&str] = &["legacy::f()"];
const FG: &[&str] = &["legacy::f()", "legacy::g()"];

// ---- Q1: attack each hop ----
#[test]
fn zz_q1_hops() {
    // twice
    let d = "#define MID(s) (fail(s), fail(s))\n#define CHK(x) ((x) ? (void)0 : MID(#x))";
    let s = with_defs(d, "CHK(legacy::f());");
    case("a1-twice-honest", "Verified", &s, F, f1());
    case("a1-twice-unexplained", "Mismatch", &s, F,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("());", 0, lit(" ());"))]);
    // different order
    let d = "#define SW(a, b) (fail(b), fail(a))\n#define CHK2(x, y) (((x)&&(y)) ? (void)0 : SW(#x, #y))";
    let s = with_defs(d, "CHK2(legacy::f(), legacy::g());");
    case("a3-order-honest", "Verified", &s, FG,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::g", 0, sp(1, "acme::g"))]);
    case("a3-order-def-swapped", "Mismatch", &s, FG,
        vec![ns(), ("(fail(b), fail(a))", 0, lit("(fail(a), fail(b))")), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::g", 0, sp(1, "acme::g"))]);
    // same name twice, swapped order: string identical text, marks differ
    let s = with_defs(d, "CHK2(legacy::f(), legacy::f());");
    case("a3-order-same-name-def-swapped", "Mismatch(fail-closed ok)", &s, F,
        vec![ns(), ("(fail(b), fail(a))", 0, lit("(fail(a), fail(b))")), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::f", 1, sp(0, "acme::f"))]);
    // PICK discards
    let d = "#define PICK(a, b) b\n#define CHK(x) ((x) ? (void)0 : fail(PICK(\"k\", #x)))";
    let s = with_defs(d, "CHK(legacy::f());");
    case("a4-pick-honest", "Verified", &s, F, f1());
    case("a4-pick-def-a", "Mismatch", &s, F,
        vec![ns(), ("PICK(a, b) b", 0, lit("PICK(a, b) a")), ("legacy::f", 0, sp(0, "acme::f"))]);
    let d = "#define PICK(a, b) b\n#define CHK(x) ((x) ? (void)0 : fail(PICK(#x, \"k\")))";
    let s = with_defs(d, "CHK(legacy::f());");
    case("a4-pick-discarded-honest", "Verified", &s, F, f1());
    case("a4-pick-discarded-def-a", "Mismatch", &s, F,
        vec![ns(), ("PICK(a, b) b", 0, lit("PICK(a, b) a")), ("legacy::f", 0, sp(0, "acme::f"))]);
    // __VA_OPT__ / __VA_ARGS__
    let d = "#define VO(...) fail(__VA_OPT__(__VA_ARGS__))\n#define CHK(x) ((x) ? (void)0 : VO(#x))";
    let s = with_defs(d, "CHK(legacy::f());");
    case("a5-vaopt-honest", "Verified", &s, F, f1());
    case("a5-vaopt-unexplained", "Mismatch", &s, F,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("());", 0, lit("( ));"))]);
    let d = "#define V3(a, b) fail(b)\n#define V2(...) V3(__VA_ARGS__)\n#define CHK(x) ((x) ? (void)0 : V2(\"k\", #x))";
    let s = with_defs(d, "CHK(legacy::f());");
    case("a6-va-regroup-honest", "Mismatch(policy)", &s, F, f1());
    // function-like macro whose name comes from an argument
    let d = "#define APPLY(m, s) m(s)\n#define CHK(x) ((x) ? (void)0 : APPLY(fail, #x))\n#define CHKP(x) ((x) ? (void)0 : fail(APPLY(PASS, #x)))";
    let s = with_defs(d, "CHK(legacy::f());\n    CHKP(legacy::g());");
    case("a7-name-from-arg-honest", "Verified", &s, FG,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::g", 0, sp(1, "acme::g"))]);
    case("a7-name-from-arg-unexplained", "Mismatch", &s, FG,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::g", 0, sp(1, "acme::g")), ("());", 1, lit("( ));"))]);
    // the edit changes a middle macro definition / the hop chain differs
    let d = "#define MID(s) fail(s)\n#define CHK(x) ((x) ? (void)0 : MID(#x))";
    let s = with_defs(d, "CHK(legacy::f());");
    case("a8-chain-adds-W", "Verified(correct: same string)", &s, F,
        vec![ns(), ("MID(s) fail(s)", 0, lit("MID(s) fail(W(W(s)))")), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("a8-def-concat", "Mismatch", &s, F,
        vec![ns(), ("MID(s) fail(s)", 0, lit("MID(s) fail(s \"\")")), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("a8-def-restringise", "Mismatch", &s, F,
        vec![ns(), ("MID(s) fail(s)", 0, lit("MID(s) fail(S(s))")), ("legacy::f", 0, sp(0, "acme::f"))]);
    case("a8-def-xs", "Mismatch", &s, F,
        vec![ns(), ("MID(s) fail(s)", 0, lit("MID(s) fail(XS(s))")), ("legacy::f", 0, sp(0, "acme::f"))]);
    // indirect re-stringise
    let d = "#define CHK(x) ((x) ? (void)0 : fail(XS(x)))\n#define CHKX(x) ((x) ? (void)0 : fail(XS(#x)))\n#define CHKW(x) ((x) ? (void)0 : fail(W(XS(W(x)))))";
    let s = with_defs(d, "CHK(legacy::f());\n    CHKX(legacy::g());\n    CHKW(legacy::f());");
    case("a9-xs-only-honest-parts", "Mismatch(CHKX strict)", &s, FG,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::g", 0, sp(1, "acme::g")), ("legacy::f", 1, sp(0, "acme::f"))]);
    let s = with_defs(d, "CHK(legacy::f());\n    CHKW(legacy::f());");
    case("a9-xs-honest", "Verified", &s, F,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::f", 1, sp(0, "acme::f"))]);
    // REGROUPED: commas produced by an argument
    let d = "#define COMMA ,\n#define TWO(a, b) fail(b)\n#define MID(s) TWO(s)\n#define CHK(x) ((x) ? (void)0 : MID(0 COMMA #x))";
    let s = with_defs(d, "CHK(legacy::f());");
    case("a10-regrouped-hop-honest", "Mismatch(policy)", &s, F, f1());
    let d = "#define COMMA ,\n#define TWO(a, b) fail(#b)\n#define MID(s) TWO(s)";
    let s = with_defs(d, "if (legacy::f()) MID(0 COMMA legacy::f());");
    case("a10-regrouped-made-honest", "Mismatch(policy)", &s, F,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::f", 1, sp(0, "acme::f"))]);
    // `#` from an object-like macro inside the argument
    let d = "#define HASH #\n#define CHK(x) ((x) ? (void)0 : fail(XS(HASH x)))";
    let s = with_defs(d, "CHK(legacy::f());");
    case("a11-hash-obj-honest", "Verified", &s, F, f1());
    case("a11-hash-digraph", "Mismatch", &s, F,
        vec![ns(), ("#define HASH #", 0, lit("#define HASH %:")), ("legacy::f", 0, sp(0, "acme::f"))]);
    // depth: N nested W( ) around the made token
    for n in [3usize, 255, 256, 257, 300] {
        let open = "W(".repeat(n);
        let close = ")".repeat(n);
        let d = format!("#define CHK(x) ((x) ? (void)0 : fail({open}#x{close}))");
        let s = with_defs(&d, "CHK(legacy::f());");
        let tag = format!("a12-depth-{n}");
        let exp = if n <= 256 { "Verified" } else { "Mismatch(bound)" };
        case(&tag, exp, &s, F, f1());
    }
    // nested chain through distinct macros
    let mut d = String::new();
    for i in 0..260 {
        d.push_str(&format!("#define H{i}(a) H{}(a)\n", i + 1));
    }
    d.push_str("#define H260(a) a\n");
    d.push_str("#define CHK(x) ((x) ? (void)0 : fail(H0(#x)))");
    let s = with_defs(&d, "CHK(legacy::f());");
    case("a12-chain-261-distinct", "?", &s, F, f1());
}

// ---- Q1: forged overlays faking or disturbing a hop chain ----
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
        eprintln!("ZZF {tag}: expect={expect} overlay invalid: {e:?}");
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
fn zz_q1_forged() {
    // F1: a span on the middle macro's `#define` line, identical bytes, carrying
    // an obligation of K, plus the honest span.
    let d = "#define MID(s) fail(s)\n#define CHK(x) ((x) ? (void)0 : MID(#x))";
    let pre = with_defs(d, "CHK(legacy::f());");
    let post = pre.replace("namespace legacy", "namespace acme").replace("CHK(legacy::f())", "CHK(acme::f())");
    let lo = pre.find("legacy::f()").unwrap() as u64;
    let plo = post.find("acme::f()").unwrap() as u64;
    let mlo = pre.find("fail(s)").unwrap() as u64;
    let pmlo = post.find("fail(s)").unwrap() as u64;
    forged("fa-define-span-identical", "Verified-or-Mismatch(no wrong)", &pre, &post,
        vec![ns_span(&pre), (mlo + 5, mlo + 6, pmlo + 5, pmlo + 6), (lo, lo + 9, plo, plo + 7)],
        vec![(pmlo + 5, pmlo + 6, 0), (plo, plo + 7, 0)], F);
    // F2: the define changed under a forged obligation span (`fail(s)` -> `fail(W(s))`).
    let post2 = post.replace("MID(s) fail(s)", "MID(s) fail(W(s))");
    let pmlo2 = post2.find("fail(W(s))").unwrap() as u64;
    let plo2 = post2.find("acme::f()").unwrap() as u64;
    forged("fb-define-span-changed-chain", "Verified-ok(same string)", &pre, &post2,
        vec![ns_span(&pre), (mlo + 5, mlo + 6, pmlo2 + 5, pmlo2 + 9), (lo, lo + 9, plo2, plo2 + 7)],
        vec![(pmlo2 + 5, pmlo2 + 9, 0), (plo2, plo2 + 7, 0)], F);
    // F3: the define changed so the string gains a space, span covering the define change.
    let post3 = post.replace("MID(s) fail(s)", "MID(s) fail(XS(s ))");
    let pmlo3 = post3.find("fail(XS(s ))").unwrap() as u64;
    let plo3 = post3.find("acme::f()").unwrap() as u64;
    forged("fc-define-span-restringise", "Mismatch", &pre, &post3,
        vec![ns_span(&pre), (mlo + 5, mlo + 6, pmlo3 + 5, pmlo3 + 11), (lo, lo + 9, plo3, plo3 + 7)],
        vec![(pmlo3 + 5, pmlo3 + 11, 0), (plo3, plo3 + 7, 0)], F);
    // F4: GT-like 3 hops, zero-width insertions on both sides of the marked run.
    let d = "#define M1(m) fail(m)\n#define M2(t, fn) fn(t)\n#define CHK(x) ((x) ? (void)0 : M2(#x, M1))";
    let pre4 = with_defs(d, "CHK(0==legacy::f());");
    let lo4 = pre4.find("legacy::f").unwrap() as u64;
    let post4 = pre4.replace("namespace legacy", "namespace acme").replace("0==legacy::f()", "0== acme::f ()");
    let plo4 = post4.find("acme::f").unwrap() as u64;
    forged("fd-ins-both-sides-3hop", "Mismatch", &pre4, &post4,
        vec![ns_span(&pre4), (lo4, lo4, plo4 - 1, plo4), (lo4, lo4 + 9, plo4, plo4 + 7), (lo4 + 9, lo4 + 9, plo4 + 7, plo4 + 8)],
        vec![(plo4, plo4 + 7, 0)], F);
}

// ---- Q2: real gtest ----
// The LLVM 19.1.7 corpus (`cargo xtask corpus`): $SLIP_CORPUS_DIR/llvm.
fn corp() -> String { format!("{}/llvm", std::env::var("SLIP_CORPUS_DIR").expect("SLIP_CORPUS_DIR")) }

fn gflags() -> Vec<String> {
    vec![
        "-DGTEST_HAS_RTTI=0".into(),
        "-D_GNU_SOURCE".into(),
        "-D__STDC_CONSTANT_MACROS".into(),
        "-D__STDC_FORMAT_MACROS".into(),
        "-D__STDC_LIMIT_MACROS".into(),
        format!("-I{}/build/include", corp()),
        format!("-I{}/src/llvm/include", corp()),
        format!("-I{}/src/third-party/unittest/googletest/include", corp()),
        format!("-I{}/src/third-party/unittest/googlemock/include", corp()),
        "-fno-exceptions".into(),
        "-fno-rtti".into(),
    ]
}

fn gsrc(inc: &str, body: &str) -> String {
    format!("#include \"{inc}\"\nnamespace legacy {{ int f(); int g(); const char* s(); }}\nvoid check() {{\n    {body}\n}}\n")
}

fn gcase(tag: &str, expect: &str, src: &str, keys: &[&str], edits: Vec<(&str, usize, Vec<TestPiece>)>) {
    let fl = gflags();
    let flr: Vec<&str> = fl.iter().map(String::as_str).collect();
    case_f(tag, expect, &flr, src, keys, edits);
}

#[test]
fn zz_q2_real_gtest_b_pairs() {
    let g = |b: &str| gsrc("gtest/gtest.h", b);
    gcase("g-eq", "Verified", &g("EXPECT_EQ(legacy::f(), 1);"), F, f1());
    gcase("g-eq-nospace", "Verified", &g("EXPECT_EQ(legacy::f(),1);"), F, f1());
    gcase("g-eq-spaces", "Verified", &g("EXPECT_EQ( 1 , legacy::f () );"), F, f1());
    gcase("g-eq-both", "Verified", &g("EXPECT_EQ(legacy::f(), legacy::g());"), FG,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::g", 0, sp(1, "acme::g"))]);
    gcase("g-true-msg", "Verified", &g("EXPECT_TRUE(legacy::f()) << \"msg\";"), F, f1());
    gcase("g-true-msg-spaces", "Verified", &g("EXPECT_TRUE( legacy::f ( ) ) << \"msg\";"), F, f1());
    gcase("g-true-unexplained", "Mismatch", &g("EXPECT_TRUE(legacy::f()) << \"msg\";"), F,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), (")) <<", 0, lit(" )) <<"))]);
}

#[test]
fn zz_q2_real_gtest_more() {
    let g = |b: &str| gsrc("gtest/gtest.h", b);
    gcase("g-assert-eq", "Verified", &g("ASSERT_EQ(legacy::f(), 1);"), F, f1());
    gcase("g-assert-true", "Verified", &g("ASSERT_TRUE(legacy::f());"), F, f1());
    gcase("g-assert-false-msg", "Verified", &g("ASSERT_FALSE(legacy::f()) << \"m\";"), F, f1());
    gcase("g-ne", "Verified", &g("EXPECT_NE(legacy::f(), 1);"), F, f1());
    gcase("g-lt", "Verified", &g("EXPECT_LT(legacy::f(), legacy::g());"), FG,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("legacy::g", 0, sp(1, "acme::g"))]);
    gcase("g-streq", "Verified", &g("EXPECT_STREQ(legacy::s(), \"x\");"), &["legacy::s()"],
        vec![ns(), ("legacy::s", 0, sp(0, "acme::s"))]);
    gcase("g-eq-msg-name", "Verified", &g("EXPECT_EQ(legacy::f(), 1) << \"while calling\";"), F, f1());
    gcase("g-eq-msg-changed", "Mismatch", &g("EXPECT_EQ(legacy::f(), 1) << \"legacy::f\";"), F,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("\"legacy::f\"", 0, lit("\"acme::f\""))]);
    gcase("g-eq-unexplained-space", "Mismatch", &g("EXPECT_EQ(legacy::f(), 1);"), F,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("(), 1", 0, lit(" (), 1"))]);
    gcase("g-eq-binding", "Mismatch", &g("EXPECT_EQ(legacy::f(), 1);"), F,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::g"))]);
    gcase("g-scoped-trace-string", "Mismatch", &g("SCOPED_TRACE(\"legacy::f\"); EXPECT_EQ(legacy::f(), 1);"), F,
        vec![ns(), ("\"legacy::f\"", 0, lit("\"acme::f\"")), ("legacy::f", 1, sp(0, "acme::f"))]);
    gcase("g-scoped-trace-code", "Verified", &g("SCOPED_TRACE(legacy::s());"), &["legacy::s()"],
        vec![ns(), ("legacy::s", 0, sp(0, "acme::s"))]);
    let gm = |b: &str| gsrc("gmock/gmock.h", b);
    gcase("g-that", "Verified", &gm("EXPECT_THAT(legacy::f(), ::testing::Eq(1));"), F, f1());
    gcase("g-death", "Verified", &g("EXPECT_DEATH(legacy::f(), \"\");"), F, f1());
    gcase("g-death-unexplained", "Mismatch", &g("EXPECT_DEATH(legacy::f(), \"\");"), F,
        vec![ns(), ("legacy::f", 0, sp(0, "acme::f")), ("(), \"\"", 0, lit("( ), \"\""))]);
}

#[test]
fn zz_q2_real_gtest_names() {
    let base = |tests: &str| format!("#include \"gtest/gtest.h\"\nnamespace legacy {{ int f(); }}\n{tests}\n");
    let tp = base("struct Fx : ::testing::TestWithParam<int> {};\nTEST_P(Fx, Name) { EXPECT_EQ(legacy::f(), GetParam()); }\nINSTANTIATE_TEST_SUITE_P(Inst, Fx, ::testing::Values(1));");
    gcase("g-test-p-honest", "Verified", &tp, F, f1());
    gcase("g-test-p-name-changed", "Mismatch", &tp, F,
        vec![ns(), ("Fx, Name", 0, lit("Fx, Name2")), ("legacy::f", 0, sp(0, "acme::f"))]);
    let ty = base("template <class T> struct Ty : ::testing::Test {};\nusing Types_ = ::testing::Types<int>;\nTYPED_TEST_SUITE(Ty, Types_);\nTYPED_TEST(Ty, Name) { EXPECT_EQ(legacy::f(), 1); }");
    gcase("g-typed-test-honest", "Verified(or strict: template)", &ty, F, f1());
    gcase("g-typed-test-name-changed", "Mismatch", &ty, F,
        vec![ns(), ("Ty, Name", 0, lit("Ty, Name2")), ("legacy::f", 0, sp(0, "acme::f"))]);
    let tf = base("TEST(Suite, Name) { EXPECT_EQ(legacy::f(), 1); }");
    gcase("g-test-honest", "Verified", &tf, F, f1());
    gcase("g-test-name-changed", "Mismatch", &tf, F,
        vec![ns(), ("Suite, Name", 0, lit("Suite, Name2")), ("legacy::f", 0, sp(0, "acme::f"))]);
}

// ---- Q3: neon's SF-b pairs, dumped for clang and run under mutants ----
#[test]
fn zz_q3_sfb_pairs() {
    let m4 = "\
namespace legacy { int v = 1; }
void fail(const char*);
#define LOG(a, b) ((a) ? (void)0 : fail(#b))
#define WRAP(x) LOG(x, x)
void check() {
    WRAP(legacy::v);
}
";
    case("sfb-m4-kill-doubled", "Mismatch", m4, &["legacy::v"],
        vec![("legacy", 0, lit("acme")), ("LOG(x, x)", 0, lit("LOG(x, x x)")), ("legacy::v", 0, sp(0, "acme::v"))]);
    let m4h = m4.replace("LOG(x, x)", "LOG(x, x x)");
    case("sfb-m4-honest-doubled", "Verified", &m4h, &["legacy::v"],
        vec![("legacy", 0, lit("acme")), ("legacy::v", 0, sp(0, "acme::v"))]);
    let m5 = "\
namespace legacy { int v = 1; }
void fail(const char*);
#define v(z)
#define STR(y) #y
#define XSTR(z) STR(z)
#define M(x) ((x) ? (void)0 : fail(XSTR(x)))
void check() {
    M(legacy::v);
}
";
    case("sfb-m5-kill-truncated", "Mismatch", m5, &["legacy::v"],
        vec![("legacy", 0, lit("acme")), ("XSTR(x)", 0, lit("XSTR(x(1))")), ("legacy::v", 0, sp(0, "acme::v"))]);
    let m5s = m5.replace("fail(XSTR(x))", "fail(XSTR(x(1)))");
    case("sfb-m5-symmetric-prefix", "Mismatch", &m5s, &["legacy::v"],
        vec![("legacy", 0, lit("acme")), ("legacy::v", 0, sp(0, "acme::v"))]);
}

// ---- Q2: a real LLVM unit test, textual `llvm` -> `acme` over its owned closure ----
impl Fx {
    fn keys_by_name(&self, o: &Observer, names: &[String]) -> (Vec<Digest>, Vec<String>) {
        let _ = self;
        Self::parse_pre(o, |unit, subject| {
            with_input(unit, subject, |input| {
                let mut keys = Keys::new(input);
                let mut found: Vec<Vec<Digest>> = vec![Vec::new(); names.len()];
                for d in input.ast.decls.ids() {
                    let dn = slip_digest::display_name(input.ast, d);
                    if let Some(i) = names.iter().position(|n| *n == dn)
                        && let Ok(k) = keys.key_id(d)
                        && !found[i].contains(&k)
                    {
                        found[i].push(k);
                    }
                }
                let mut notes = Vec::new();
                let ks = found
                    .iter()
                    .zip(names)
                    .map(|(f, n)| {
                        if f.len() != 1 {
                            notes.push(format!("{n}: {} keys", f.len()));
                        }
                        f.first().copied().unwrap_or(Digest([0; 32]))
                    })
                    .collect();
                (ks, notes)
            })
            .unwrap()
        })
    }

    fn build_overlay_offsets(
        &self,
        file_edits: &[(String, Vec<(u64, u64, Vec<TestPiece>)>)],
        keys: Vec<Digest>,
    ) -> (Overlay, Digest) {
        let mut files = Vec::new();
        let mut edits = Vec::new();
        let mut sorted: Vec<_> = file_edits.iter().collect();
        sorted.sort_by_key(|a| self.path(&a.0));
        for (file_idx, (rel, specs)) in sorted.iter().enumerate() {
            let pre = std::fs::read(self.subject.join(rel)).unwrap();
            files.push(FileRef { path: self.path(rel), size: pre.len() as u64, content: content_digest(&pre) });
            let mut fe = Vec::new();
            for (lo, hi, pieces) in specs {
                fe.push(Edit {
                    file: file_idx as u64,
                    lo: *lo,
                    hi: *hi,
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
            fe.sort_by_key(|e| (e.lo, e.hi));
            edits.extend(fe);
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
        let id = self.store.publish_object(Object::Overlay, &built.overlay.to_bytes()).unwrap();
        (built.overlay, id)
    }
}

fn llvm_case(name: &str, all_spelled_literal: bool) {
    let fu = format!("{}/tests/zz_reviewnsgap_llvm/{name}", env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(format!("{fu}/files.list")).unwrap();
    let texts: Vec<(String, String)> = manifest
        .lines()
        .map(|rel| (rel.to_owned(), std::fs::read_to_string(format!("{fu}/{rel}")).unwrap()))
        .collect();
    let refs: Vec<(&str, &str)> = texts.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let tag = format!("llvm-{name}{}", if all_spelled_literal { "-literal" } else { "" });
    let fx = Fx::new(&tag, &refs);
    let main = format!("{name}.cpp");
    let fl = gflags();
    let flr: Vec<&str> = fl.iter().map(String::as_str).collect();
    let o = fx.observer(&main, &flr, 0);
    let (_, _pre_id) = fx.map_and_publish(&o);
    let edits_txt = std::fs::read_to_string(format!("{fu}/edits.tsv")).unwrap();
    let mut names: Vec<String> = Vec::new();
    let mut per_file: Vec<(String, Vec<(u64, u64, Vec<TestPiece>)>)> = Vec::new();
    let mut spelled_n = 0usize;
    for l in edits_txt.lines() {
        let c: Vec<&str> = l.split('\t').collect();
        let (rel, lo, hi, kind, key, text) = (c[0], c[1].parse::<u64>().unwrap(), c[2].parse::<u64>().unwrap(), c[3], c[4], c[5]);
        let piece = if kind == "S" && !all_spelled_literal {
            spelled_n += 1;
            let i = names.iter().position(|n| n == key).unwrap_or_else(|| {
                names.push(key.to_owned());
                names.len() - 1
            });
            spelled(i, text)
        } else {
            lit(text)
        };
        match per_file.iter_mut().find(|(r, _)| r == rel) {
            Some((_, v)) => v.push((lo, hi, piece)),
            None => per_file.push((rel.to_owned(), vec![(lo, hi, piece)])),
        }
    }
    let (keys, notes) = fx.keys_by_name(&o, &names);
    eprintln!("ZZL {tag}: spelled edits={spelled_n} key notes={notes:?}");
    let (ov, ov_id) = fx.build_overlay_offsets(&per_file, keys);
    let decl = ns_declared("acme", "llvm", vec![]);
    let (s, decl_id) = fx.verify_overlay(&o, ov_id, &ov, decl.clone());
    let pre_id = _pre_id;
    let rep = fx.fold_overlay(ov_id, &ov, &decl, decl_id, false, &[(&o, &s, pre_id)]);
    for l in rep.to_text().lines().filter(|l| l.starts_with("note: read-only includer") || l.starts_with("hint:")) {
        eprintln!("ZZL {tag}: TEXT {l}");
    }
    if let Some(c) = &s.read_only_cuts {
        for x in c {
            eprintln!("ZZL {tag}: CUT {} entered={:?} tainted={:?}", String::from_utf8_lossy(&x.file),
                x.entered.iter().map(|f| String::from_utf8_lossy(f).into_owned()).collect::<Vec<_>>(),
                x.tainted.iter().map(|f| String::from_utf8_lossy(f).into_owned()).collect::<Vec<_>>());
        }
    }
    let v = s.verdict.as_ref();
    let strings: u64 = s.relaxed.as_ref().map_or(0, |r| r.iter().map(|a| a.strings).sum());
    let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
    for f in v.map(|v| v.findings.as_slice()).unwrap_or(&[]) {
        *counts.entry(format!("{:?}", f.kind)).or_default() += 1;
        if f.kind == FindingKind::Indeterminate {
            eprintln!("ZZL {tag}: IND {} file={} reason={:?}", f.name, String::from_utf8_lossy(&f.file), f);
        }
        if f.kind != FindingKind::Indeterminate {
            eprintln!(
                "ZZL {tag}: finding {:?} {} file={} loc={:?} pre={} post={}",
                f.kind,
                f.name,
                String::from_utf8_lossy(&f.file),
                f.location.as_ref().map(|w| format!(
                    "pre[{}:{}:{} {} {}] post[{}:{}:{} {} {}]",
                    String::from_utf8_lossy(&w.pre.file),
                    w.pre.line,
                    w.pre.column,
                    w.pre.node,
                    w.pre.what,
                    String::from_utf8_lossy(&w.post.file),
                    w.post.line,
                    w.post.column,
                    w.post.node,
                    w.post.what
                )),
                f.pre.is_some(),
                f.post.is_some()
            );
        }
    }
    for c in &s.counters {
        if c.name.contains("relax") || c.name.contains("string") || c.name.contains("only") {
            eprintln!("ZZL {tag}: counter {}={}", c.name, c.value);
        }
    }
    eprintln!(
        "ZZL {tag}: verdict={:?} strings_accepted={strings} findings={counts:?} outcome={:?}",
        v.map(|v| v.kind),
        s.outcome.status
    );
}

#[test]
#[ignore = "run with --ignored; slow"]
fn zz_q2_llvm_bittest() {
    llvm_case("BitTest", false);
}

#[test]
#[ignore = "run with --ignored; slow"]
fn zz_review_bittest_rebuilt() {
    REBUILT.with(|r| *r.borrow_mut() = vec![format!("{}/src/third-party/unittest", corp()).into_bytes()]);
    llvm_case("BitTest", false);
}

#[test]
#[ignore = "run with --ignored; slow"]
fn zz_q2_llvm_bittest_literal_control() {
    llvm_case("BitTest", true);
}

#[test]
#[ignore = "run with --ignored; slow"]
fn zz_q2_llvm_anytest() {
    llvm_case("AnyTest", false);
}

#[test]
#[ignore = "run with --ignored; slow"]
fn zz_q2_llvm_anytest_literal_control() {
    llvm_case("AnyTest", true);
}

// ---- Q6: X3 (use_tok ignored) discriminator: a parameter used both plainly
// and as a placemarker paste operand. Head keeps the paste-operand literal
// strict (policy); X3 would accept it. Both answers agree with clang.
#[test]
fn zz_q6_x3_mixed_use() {
    let d = "#define M(a, b) (fail(a), fail(a ## b))\n#define CHK(x) ((x) ? (void)0 : M(#x, ))";
    let s = with_defs(d, "CHK(legacy::f());");
    case("q6-x3-mixed-use", "Mismatch(policy: paste-operand use strict)", &s, F, f1());
    let d = "#define M(a, b) (fail(a ## b))\n#define CHK(x) ((x) ? (void)0 : M(#x, ))";
    let s = with_defs(d, "CHK(legacy::f());");
    case("q6-x3-paste-only", "Mismatch(policy)", &s, F, f1());
}

// ---- Q2 follow-up: minimal shapes behind the LLVM refusals (no strings) ----
#[test]
fn zz_q2_llvm_shapes() {
    let nsl = || ("namespace legacy", 0, lit("namespace acme"));
    let s = "namespace legacy { template <class T> bool f(T) { return true; } }\nvoid check() { legacy::f(1u); }\n";
    case("s1-fn-template-spec-call", "Verified", s, &[], vec![nsl(), ("legacy::f", 0, lit("acme::f"))]);
    let s = "namespace legacy { bool h(unsigned) { return true; } }\nvoid check() { legacy::h(1u); }\n";
    case("s2-plain-fn-call", "Verified", s, &[], vec![nsl(), ("legacy::h", 0, lit("acme::h"))]);
    let s = "namespace other { int b(); }\nnamespace legacy { namespace d { using other::b; } inline int k() { return d::b(); } }\nint check() { return legacy::k(); }\n";
    case("s3-using-decl-in-renamed", "Verified", s, &[], vec![nsl(), ("legacy::k", 0, lit("acme::k"))]);
    let s = "namespace legacy { template <class T> struct Box { T v; }; }\nint check() { legacy::Box<int> b{1}; return b.v; }\n";
    case("s4-class-template-spec", "Verified", s, &[], vec![nsl(), ("legacy::Box", 0, lit("acme::Box"))]);
}

#[test]
fn zz_q2_llvm_shapes2() {
    let nsl = || ("namespace legacy", 0, lit("namespace acme"));
    let ei = "template <bool B, class T = void> struct ei {};\ntemplate <class T> struct ei<true, T> { using type = T; };\n";
    let s = format!("{ei}namespace legacy {{ template <class T, class = typename ei<(T(0) < T(-1))>::type> constexpr bool f(T) {{ return true; }} }}\nvoid check() {{ legacy::f(1u); }}\n");
    case("s5-default-sfinae-arg", "Verified", &s, &[], vec![nsl(), ("legacy::f", 0, lit("acme::f"))]);
    let s = "namespace legacy { template <class T> constexpr bool f(T) { return true; } }\nusing namespace legacy;\nnamespace {\nvoid check() { legacy::f(1u); }\n}\n";
    case("s6-using-directive-anon", "Verified", s, &[], vec![nsl(), ("namespace legacy;", 0, lit("namespace acme;")), ("legacy::f", 0, lit("acme::f"))]);
    let s = "namespace legacy { template <class T> constexpr bool f(T) { return true; } }\nnamespace {\nvoid check() { bool b = legacy::f<unsigned>(1u); (void)b; }\n}\n";
    case("s7-explicit-targ", "Verified", s, &[], vec![nsl(), ("legacy::f", 0, lit("acme::f"))]);
    let s = "namespace legacy { template <class T> constexpr bool f(T) { return true; } }\nnamespace {\nstruct T_ { void TestBody(); };\nvoid T_::TestBody() { if (const bool r = legacy::f(1u)) ; else (void)0; }\n}\n";
    case("s8-member-body", "Verified", s, &[], vec![nsl(), ("legacy::f", 0, lit("acme::f"))]);
}
