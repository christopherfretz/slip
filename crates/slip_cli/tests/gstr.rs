//! WP-188 (G-str, `OVLY` 2) end-to-end verification tests covering every pair
//! of `docs/design/notes/m4-trusted-base-gaps.md` §6.3, adversarial variants,
//! and the KG5/STOP-condition probe.
//!
//! Each test runs through the real map task (`MapTask`), real `OVLY` v2 overlay
//! (built via `slip_apply::build` or hand-crafted for adversarial/fault cases),
//! real verify task (`verify_job::verify`), and real `slip_verify::run::Report`.

mod common;
#[path = "gstr/wp549.rs"]
mod wp549;
#[path = "gstr/wp891.rs"]
mod wp891;
#[path = "gstr/wp929.rs"]
mod wp929;

use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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
use slip_model::overlay::{Content, HeadMember, Obligation, Overlay, OverlayFile, OverlaySpan};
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
    _scratch: case_scratch::Scratch,
    subject: PathBuf,
    post: PathBuf,
    store: Store,
    plan_id: Digest,
}

impl Fx {
    fn new(name: &str, files: &[(&str, &str)]) -> Fx {
        let base = case_scratch::Scratch::from_root(common::work_root, &format!("wp188-{name}"))
            .unwrap()
            .canonicalized()
            .unwrap();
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
        Fx { _scratch: base, subject, post, store, plan_id: Digest([0x18; 32]) }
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
            base_image: None,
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
        Ownership { owned: vec![bytes(&self.subject)], readonly: vec![] }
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
        self.build_overlay_with_heads(file_edits, keys, &[])
    }

    /// [`Fx::build_overlay`] with head obligations (WP-385): each
    /// `(file, hi, members)` in the pre-image of `file` (one of the edited
    /// files), built with `slip_apply::build_into_with_obligations`.
    #[allow(clippy::needless_pass_by_value)]
    fn build_overlay_with_heads(
        &self,
        file_edits: &[FileEditSpec<'_>],
        keys: Vec<Digest>,
        heads: &[(&str, u64, Vec<HeadMember>)],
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
            pins: Vec::new(),
            residue: Vec::new(),
            flat: None,
        };
        set.validate().unwrap();
        let set_id = content_id(&set.to_bytes()).unwrap();
        let heads: Vec<slip_apply::PreHead> = heads
            .iter()
            .map(|(rel, hi, members)| slip_apply::PreHead {
                file: sorted_files.iter().position(|f| f.0 == *rel).expect("an edited file") as u64,
                hi: *hi,
                members: members.clone(),
            })
            .collect();
        let mut blobs = Vec::new();
        let overlay = slip_apply::build_into_with_obligations(
            &set,
            set_id,
            &Disk,
            &[],
            &heads,
            &mut |_, b| {
                blobs.push(b.to_vec());
                Ok(())
            },
        )
        .unwrap();
        for blob in &blobs {
            self.store.publish_blob(blob).unwrap();
        }
        let ovly_bytes = overlay.to_bytes();
        let ovly_id = self.store.publish_object(Object::Overlay, &ovly_bytes).unwrap();
        (overlay, ovly_id)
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
        let params = Params {
            closed_world: false,
            skipped_includes: slip_cli::skipped_includes::SkippedIncludes::default(),
            pre: ROUND,
            declared,
            declared_id: decl_id,
            moved: None,
            rename_request: false,
            outcome_digest: false,
            spelling_query: slip_cli::args::SpellingQuery::Off,
            evidence: None,
            image,
            symbols: None,
            limit: 64,
            locate: 16,
        };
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
        let params = Params {
            closed_world: false,
            skipped_includes: slip_cli::skipped_includes::SkippedIncludes::default(),
            pre: ROUND,
            declared,
            declared_id: decl_id,
            moved: None,
            rename_request: false,
            outcome_digest: false,
            spelling_query: slip_cli::args::SpellingQuery::Off,
            evidence: None,
            image,
            symbols: None,
            limit: 64,
            locate: 16,
        };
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
    let relaxed = shard.relaxed.as_ref().expect("section 58 present");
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
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use: false,
                reach_net: false,
                tokens: &[],
                owned_lists: false,
                symbols: None,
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
// §6.3 Case 9: nested stringization, literal concatenation, sizeof and constexpr
// ===========================================================================

#[test]
#[allow(clippy::too_many_lines)]
fn gstr_nested_concat_sizeof_constexpr() {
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

    // 9b: one recorded stringized piece and unchanged neighboring pieces.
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
        assert_verified_with_strings(tag, &shard);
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
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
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
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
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
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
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
                    existing_openings: &[],
                    detail: Detail::All,
                    names: false,
                    rule_use: false,
                    reach_net: false,
                    tokens: &[],
                    owned_lists: false,
                    symbols: None,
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
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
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
                    existing_openings: &[],
                    detail: Detail::All,
                    names: false,
                    rule_use: false,
                    reach_net: false,
                    tokens: &[],
                    owned_lists: false,
                    symbols: None,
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
                existing_openings: &[],
                detail: Detail::All,
                names: false,
                rule_use: false,
                reach_net: false,
                tokens: &[],
                owned_lists: false,
                symbols: None,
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
/// 2. A concatenation with one recorded stringized piece also aligns.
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
                existing_openings: &[],
                detail: Detail::All,
                names: false,
                rule_use: false,
                reach_net: false,
                tokens: &[],
                owned_lists: false,
                symbols: None,
            };
            let out = digest_relaxed(
                input,
                &opts,
                &[],
                Relax::for_strings(tables, RelaxSide::Pre, &edits),
            );
            let u = out.relaxed.iter().find(|u| u.name.contains("corpus_probe")).unwrap();
            // Four ASSERTs, two EXPECT_EQ arguments and two concatenations.
            assert_eq!(u.sites.len(), 8);
        })
        .unwrap();
    });
}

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

#[test]
fn gstr_assert_no_error_preserves_the_stream_selection() {
    let src = "\
namespace legacy { int f(); }
struct Stream { Stream &operator<<(const char *); };
#define ASSERT_NO_ERROR(x) do { if (x) { Stream message; message << #x \" failed\"; } } while (false)
void check() { ASSERT_NO_ERROR(legacy::f()); }
";
    let shard = run_apply_pair(
        "assert-no-error",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_verified_with_strings("assert-no-error", &shard);

    let shard = run_apply_pair(
        "changed-adjacent-literal",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("\" failed\"", 0, lit("\" succeeded\"")),
        ],
    );
    assert_mismatch_changed("changed-adjacent-literal", &shard);
}

#[test]
fn gstr_rejects_a_changed_stringized_argument_without_a_corresponding_edit() {
    let src = "\
namespace legacy { int f(); }
void fail(const char *);
#define DIAGNOSTIC(x) #x \" failed\"
#define USE_ALTERNATIVE 0
void check() {
  if (!legacy::f()) return;
#if USE_ALTERNATIVE
  fail(DIAGNOSTIC(after));
#else
  fail(DIAGNOSTIC(before));
#endif
}
";
    let shard = run_apply_pair(
        "unedited-stringized-argument",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("USE_ALTERNATIVE 0", 0, lit("USE_ALTERNATIVE 1")),
        ],
    );
    assert_mismatch_changed("unedited-stringized-argument", &shard);
}

#[test]
fn wp218_stringized_diagnostic_only_change_stays_strict() {
    let src = "\
namespace legacy { int f(); }
int check(int, const char *);
#define EXPECT_IMPL(expr, diagnostic) check((expr), diagnostic)
#define EXPECT(expr) EXPECT_IMPL(expr, #expr \" before\")
int run() { return EXPECT(legacy::f()); }
";
    let shard = run_apply_pair(
        "wp218-stringized-macro-body",
        src,
        &["legacy::f()"],
        vec![("\" before\"", 0, lit("\" after\""))],
    );
    assert_mismatch_changed("wp218-stringized-macro-body", &shard);
}

#[test]
fn gstr_rejects_a_different_selection_from_a_stringized_array_bound() {
    let src = "\
namespace legacy { int f(); }
int select(const char (&)[19]);
int select(const char (&)[17]);
#define ASSERT_NO_ERROR(x) ((x) ? select(#x \" failed\") : 0)
int check() { return ASSERT_NO_ERROR(legacy::f()); }
";
    let shard = run_apply_pair(
        "different-stringized-selection",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_mismatch_changed("different-stringized-selection", &shard);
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
#[test]
#[allow(clippy::too_many_lines)]
fn gstr_wa1_separator_beside_marked_run_variants() {
    // ── 1. Before a marked run (Pair A1 + full separator variant matrix) ────
    let pre_before_nospace = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(0==legacy::f());
}
";
    let pre_before_space = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(0== legacy::f());
}
";

    // Honest before-no-space control -> Verified.
    let s = run_apply_pair(
        "wa1-before-honest-nospace",
        pre_before_nospace,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_verified_with_strings("wa1-before-honest-nospace", &s);

    // Honest before-with-space control -> Verified.
    let s = run_apply_pair(
        "wa1-before-honest-space",
        pre_before_space,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_verified_with_strings("wa1-before-honest-space", &s);

    // Pair A1: added space before marked run (`0==legacy::f()` -> `0== acme::f()`) -> Mismatch.
    let s = run_apply_pair(
        "wa1-a1-before-add-space",
        pre_before_nospace,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("0==", 0, lit("0== ")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_mismatch_changed("wa1-a1-before-add-space", &s);

    // Added comment where no space was (`0==/*c*/acme::f()`, produces space) -> Mismatch.
    let s = run_apply_pair(
        "wa1-before-add-comment",
        pre_before_nospace,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("0==", 0, lit("0==/*c*/")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_mismatch_changed("wa1-before-add-comment", &s);

    // Comment replacing an existing space (`0== legacy::f()` -> `0==/*c*/acme::f()`,
    // stringised literal is identical `"0== acme::f()"`) -> Verified.
    let s = run_apply_pair(
        "wa1-before-comment-keeps-space",
        pre_before_space,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("0== ", 0, lit("0==/*c*/")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_verified_with_strings("wa1-before-comment-keeps-space", &s);

    // Added space + line splice before marked run (`0== \\\nacme::f()`) -> Mismatch.
    let s = run_apply_pair(
        "wa1-before-add-space-splice",
        pre_before_nospace,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("0==", 0, lit("0== \\\n")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_mismatch_changed("wa1-before-add-space-splice", &s);

    // Line splice replacing an existing space (`0== legacy::f()` -> `0==\\\nacme::f()`,
    // removes the space in `[cpp.stringize]`) -> Mismatch.
    let s = run_apply_pair(
        "wa1-before-splice-removes-space",
        pre_before_space,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("0== ", 0, lit("0==\\\n")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_mismatch_changed("wa1-before-splice-removes-space", &s);

    // Pure line splice where no space was (`0==legacy::f()` -> `0==\\\nacme::f()`):
    // fails closed -> Mismatch (line splice touching `==` token boundary).
    let s = run_apply_pair(
        "wa1-before-pure-splice",
        pre_before_nospace,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("0==", 0, lit("0==\\\n")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_mismatch_changed("wa1-before-pure-splice", &s);

    // Plain newline where no space was (`0==\nacme::f()`, produces space) -> Mismatch.
    let s = run_apply_pair(
        "wa1-before-add-newline",
        pre_before_nospace,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("0==", 0, lit("0==\n")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_mismatch_changed("wa1-before-add-newline", &s);

    // Removed space before marked run (`0== legacy::f()` -> `0==acme::f()`) -> Mismatch.
    let s = run_apply_pair(
        "wa1-before-remove-space",
        pre_before_space,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("0== ", 0, lit("0==")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_mismatch_changed("wa1-before-remove-space", &s);

    // ── 2. After a marked run (Pair A2 + full separator variant matrix) ─────
    let pre_after_nospace = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f()==0);
}
";
    let pre_after_space = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f ()==0);
}
";

    // Honest after-no-space control -> Verified.
    let s = run_apply_pair(
        "wa1-after-honest-nospace",
        pre_after_nospace,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_verified_with_strings("wa1-after-honest-nospace", &s);

    // Honest after-with-space control -> Verified.
    let s = run_apply_pair(
        "wa1-after-honest-space",
        pre_after_space,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_verified_with_strings("wa1-after-honest-space", &s);

    // Pair A2: added space after marked run (`legacy::f()==0` -> `acme::f ()==0`) -> Mismatch.
    let s = run_apply_pair(
        "wa1-a2-after-add-space",
        pre_after_nospace,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("()==0", 0, lit(" ()==0")),
        ],
    );
    assert_mismatch_changed("wa1-a2-after-add-space", &s);

    // Added comment after marked run (`acme::f/*c*/()==0`, produces space) -> Mismatch.
    let s = run_apply_pair(
        "wa1-after-add-comment",
        pre_after_nospace,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("()==0", 0, lit("/*c*/()==0")),
        ],
    );
    assert_mismatch_changed("wa1-after-add-comment", &s);

    // Comment replacing an existing space after marked run -> Verified.
    let s = run_apply_pair(
        "wa1-after-comment-keeps-space",
        pre_after_space,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            (" ()==0", 0, lit("/*c*/()==0")),
        ],
    );
    assert_verified_with_strings("wa1-after-comment-keeps-space", &s);

    // Added space + line splice after marked run (`acme::f \\\n()==0`) -> Mismatch.
    let s = run_apply_pair(
        "wa1-after-add-space-splice",
        pre_after_nospace,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("()==0", 0, lit(" \\\n()==0")),
        ],
    );
    assert_mismatch_changed("wa1-after-add-space-splice", &s);

    // Line splice replacing an existing space after marked run (`acme::f\\\n()==0`) -> Mismatch.
    let s = run_apply_pair(
        "wa1-after-splice-removes-space",
        pre_after_space,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            (" ()==0", 0, lit("\\\n()==0")),
        ],
    );
    assert_mismatch_changed("wa1-after-splice-removes-space", &s);

    // Pure line splice where no space was (`acme::f\\\n()==0`):
    // fails closed -> Mismatch.
    let s = run_apply_pair(
        "wa1-after-pure-splice",
        pre_after_nospace,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("()==0", 0, lit("\\\n()==0")),
        ],
    );
    assert_mismatch_changed("wa1-after-pure-splice", &s);

    // Plain newline where no space was after marked run -> Mismatch.
    let s = run_apply_pair(
        "wa1-after-add-newline",
        pre_after_nospace,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("()==0", 0, lit("\n()==0")),
        ],
    );
    assert_mismatch_changed("wa1-after-add-newline", &s);

    // Removed space after marked run (`legacy::f ()==0` -> `acme::f()==0`) -> Mismatch.
    let s = run_apply_pair(
        "wa1-after-remove-space",
        pre_after_space,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            (" ()==0", 0, lit("()==0")),
        ],
    );
    assert_mismatch_changed("wa1-after-remove-space", &s);

    // ── 3. Forged overlays with adjacent insertion spans (before & after) ───
    {
        // Forged insertion span immediately BEFORE the markable span:
        // pre:  ASSERT(0==legacy::f());
        // post: ASSERT(0== acme::f());
        let fx = Fx::new("wa1-forged-ins-before", &[("a.cpp", pre_before_nospace)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f()");
        let post = pre_before_nospace
            .replace("namespace legacy", "namespace acme")
            .replace("0==legacy::f()", "0== acme::f()");
        let ns_pre = pre_before_nospace.find("legacy").unwrap() as u64;
        let pre_lo = pre_before_nospace.find("legacy::f").unwrap() as u64;
        let pre_hi = pre_lo + "legacy::f".len() as u64;
        let post_sp = post.find(" acme::f").unwrap() as u64;
        let post_lo = post_sp + 1;
        let post_hi = post_lo + "acme::f".len() as u64;
        let ov = Overlay {
            edits: Digest([0x71; 32]),
            files: vec![OverlayFile {
                path: fx.path("a.cpp"),
                pre: content(pre_before_nospace.as_bytes()),
                post: content(post.as_bytes()),
                spans: vec![
                    OverlaySpan {
                        pre_lo: ns_pre,
                        pre_hi: ns_pre + 6,
                        post_lo: ns_pre,
                        post_hi: ns_pre + 4,
                    },
                    // Adjacent zero-width pre insertion span right before markable span:
                    OverlaySpan { pre_lo, pre_hi: pre_lo, post_lo: post_sp, post_hi: post_sp + 1 },
                    OverlaySpan { pre_lo, pre_hi, post_lo, post_hi },
                ],
            }],
            spellings: vec![Obligation { file: 0, lo: post_lo, hi: post_hi, key: key_f }],
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
        };
        let ov_id = fx.publish_overlay(&ov, &[post.as_bytes()]);
        let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
        assert_mismatch_changed("wa1-forged-ins-before", &shard);
    }
    {
        // Forged insertion span immediately AFTER the markable span:
        // pre:  ASSERT(legacy::f()==0);
        // post: ASSERT(acme::f ()==0);
        let fx = Fx::new("wa1-forged-ins-after", &[("a.cpp", pre_after_nospace)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f()");
        let post = pre_after_nospace
            .replace("namespace legacy", "namespace acme")
            .replace("legacy::f()==0", "acme::f ()==0");
        let ns_pre = pre_after_nospace.find("legacy").unwrap() as u64;
        let pre_lo = pre_after_nospace.find("legacy::f").unwrap() as u64;
        let pre_hi = pre_lo + "legacy::f".len() as u64;
        let post_lo = post.find("acme::f").unwrap() as u64;
        let post_hi = post_lo + "acme::f".len() as u64;
        let ov = Overlay {
            edits: Digest([0x72; 32]),
            files: vec![OverlayFile {
                path: fx.path("a.cpp"),
                pre: content(pre_after_nospace.as_bytes()),
                post: content(post.as_bytes()),
                spans: vec![
                    OverlaySpan {
                        pre_lo: ns_pre,
                        pre_hi: ns_pre + 6,
                        post_lo: ns_pre,
                        post_hi: ns_pre + 4,
                    },
                    OverlaySpan { pre_lo, pre_hi, post_lo, post_hi },
                    // Adjacent zero-width pre insertion span right after markable span:
                    OverlaySpan { pre_lo: pre_hi, pre_hi, post_lo: post_hi, post_hi: post_hi + 1 },
                ],
            }],
            spellings: vec![Obligation { file: 0, lo: post_lo, hi: post_hi, key: key_f }],
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
        };
        let ov_id = fx.publish_overlay(&ov, &[post.as_bytes()]);
        let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
        assert_mismatch_changed("wa1-forged-ins-after", &shard);
    }

    // ── 4. Two adjacent marked runs (honest & modified separator) ───────────
    // 4a. Pointer-to-member `legacy::T legacy::C::*` (two adjacent marked runs
    //     separated by a single space, zero unmarked tokens between them) -> Verified.
    {
        let src = "\
namespace legacy { struct T {}; struct C { T m; }; }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(static_cast<legacy::T legacy::C::*>(nullptr) == nullptr);
}
";
        let s = run_apply_pair(
            "wa1-adj-ptm-honest",
            src,
            &["legacy::T", "legacy::C"],
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::T", 0, spelled(0, "acme::T")),
                ("legacy::C", 0, spelled(1, "acme::C")),
            ],
        );
        assert_verified_with_strings("wa1-adj-ptm-honest", &s);
    }

    // 4b. Two adjacent marked runs via `XSTR(ID(a)ID(b))` (no space between them)
    //     vs `XSTR(ID(a) ID(b))` (space between them):
    let adj_nospace = "\
namespace legacy { int a(); int b(); }
void fail(const char*);
#define STR(x) #x
#define XSTR(x) STR(x)
#define ID(x) x
#define CHECK(p, q) (((p)() + (q)()) ? (void)0 : fail(XSTR(ID(p)ID(q))))
void check() {
    CHECK(legacy::a, ::legacy::b);
}
";
    let adj_space = "\
namespace legacy { int a(); int b(); }
void fail(const char*);
#define STR(x) #x
#define XSTR(x) STR(x)
#define ID(x) x
#define CHECK(p, q) (((p)() + (q)()) ? (void)0 : fail(XSTR(ID(p) ID(q))))
void check() {
    CHECK(legacy::a, ::legacy::b);
}
";
    // Honest no-space between two adjacent marked runs -> Verified.
    let s = run_apply_pair(
        "wa1-adj-honest-nospace",
        adj_nospace,
        &["legacy::a()", "legacy::b()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::a", 0, spelled(0, "acme::a")),
            ("::legacy::b", 0, spelled(1, "::acme::b")),
        ],
    );
    assert_verified_with_strings("wa1-adj-honest-nospace", &s);

    // Honest space between two adjacent marked runs -> Verified.
    let s = run_apply_pair(
        "wa1-adj-honest-space",
        adj_space,
        &["legacy::a()", "legacy::b()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::a", 0, spelled(0, "acme::a")),
            ("::legacy::b", 0, spelled(1, "::acme::b")),
        ],
    );
    assert_verified_with_strings("wa1-adj-honest-space", &s);

    // Modified separator between two adjacent marked runs: added space -> Mismatch.
    let s = run_apply_pair(
        "wa1-adj-add-space",
        adj_nospace,
        &["legacy::a()", "legacy::b()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("ID(p)ID(q)", 0, lit("ID(p) ID(q)")),
            ("legacy::a", 0, spelled(0, "acme::a")),
            ("::legacy::b", 0, spelled(1, "::acme::b")),
        ],
    );
    assert_mismatch_changed("wa1-adj-add-space", &s);

    // Modified separator between two adjacent marked runs: added comment -> Mismatch.
    let s = run_apply_pair(
        "wa1-adj-add-comment",
        adj_nospace,
        &["legacy::a()", "legacy::b()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("ID(p)ID(q)", 0, lit("ID(p)/*c*/ID(q)")),
            ("legacy::a", 0, spelled(0, "acme::a")),
            ("::legacy::b", 0, spelled(1, "::acme::b")),
        ],
    );
    assert_mismatch_changed("wa1-adj-add-comment", &s);

    // Modified separator between two adjacent marked runs: added space+splice -> Mismatch.
    let s = run_apply_pair(
        "wa1-adj-add-space-splice",
        adj_nospace,
        &["legacy::a()", "legacy::b()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("ID(p)ID(q)", 0, lit("ID(p) \\\nID(q)")),
            ("legacy::a", 0, spelled(0, "acme::a")),
            ("::legacy::b", 0, spelled(1, "::acme::b")),
        ],
    );
    assert_mismatch_changed("wa1-adj-add-space-splice", &s);

    // Modified separator between two adjacent marked runs: removed space -> Mismatch.
    let s = run_apply_pair(
        "wa1-adj-remove-space",
        adj_space,
        &["legacy::a()", "legacy::b()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("ID(p) ID(q)", 0, lit("ID(p)ID(q)")),
            ("legacy::a", 0, spelled(0, "acme::a")),
            ("::legacy::b", 0, spelled(1, "::acme::b")),
        ],
    );
    assert_mismatch_changed("wa1-adj-remove-space", &s);

    // Modified separator between two adjacent marked runs: splice replacing space -> Mismatch.
    let s = run_apply_pair(
        "wa1-adj-splice-removes-space",
        adj_space,
        &["legacy::a()", "legacy::b()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("ID(p) ID(q)", 0, lit("ID(p)\\\nID(q)")),
            ("legacy::a", 0, spelled(0, "acme::a")),
            ("::legacy::b", 0, spelled(1, "::acme::b")),
        ],
    );
    assert_mismatch_changed("wa1-adj-splice-removes-space", &s);

    // ── 5. Marked run at START of stringised argument ───────────────────────
    let start_src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f() == 0);
}
";
    let start_lead_ws = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT( legacy::f() == 0);
}
";
    // Honest start -> Verified.
    let s = run_apply_pair(
        "wa1-start-honest",
        start_src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_verified_with_strings("wa1-start-honest", &s);

    // Honest leading whitespace stripped by `[cpp.stringize]` -> Verified.
    let s = run_apply_pair(
        "wa1-start-leading-ws-stripped",
        start_lead_ws,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("ASSERT( ", 0, lit("ASSERT(")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_verified_with_strings("wa1-start-leading-ws-stripped", &s);

    // Unexplained token added before start marked run (`+acme::f() == 0`) -> Mismatch.
    let s = run_apply_pair(
        "wa1-start-unexplained-before",
        start_src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("ASSERT(", 1, lit("ASSERT(+")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_mismatch_changed("wa1-start-unexplained-before", &s);

    // Unexplained space after start marked run -> Mismatch.
    let s = run_apply_pair(
        "wa1-start-unexplained-space-after",
        start_src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("() == 0", 0, lit(" () == 0")),
        ],
    );
    assert_mismatch_changed("wa1-start-unexplained-space-after", &s);

    // ── 6. Marked run at END of stringised argument ─────────────────────────
    let end_nospace = "\
namespace legacy { extern int v; }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(0==legacy::v);
}
";
    let end_space = "\
namespace legacy { extern int v; }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(0 == legacy::v);
}
";
    let end_trail_ws = "\
namespace legacy { extern int v; }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(0 == legacy::v );
}
";
    // Honest end -> Verified.
    let s = run_apply_pair(
        "wa1-end-honest",
        end_space,
        &["legacy::v"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::v", 0, spelled(0, "acme::v")),
        ],
    );
    assert_verified_with_strings("wa1-end-honest", &s);

    // Honest trailing whitespace stripped by `[cpp.stringize]` -> Verified.
    let s = run_apply_pair(
        "wa1-end-trailing-ws-stripped",
        end_trail_ws,
        &["legacy::v"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::v", 0, spelled(0, "acme::v")),
            (" );", 0, lit(");")),
        ],
    );
    assert_verified_with_strings("wa1-end-trailing-ws-stripped", &s);

    // Unexplained space before end marked run -> Mismatch.
    let s = run_apply_pair(
        "wa1-end-add-space-before",
        end_nospace,
        &["legacy::v"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("0==", 0, lit("0== ")),
            ("legacy::v", 0, spelled(0, "acme::v")),
        ],
    );
    assert_mismatch_changed("wa1-end-add-space-before", &s);

    // Unexplained comment before end marked run -> Mismatch.
    let s = run_apply_pair(
        "wa1-end-add-comment-before",
        end_nospace,
        &["legacy::v"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("0==", 0, lit("0==/*c*/")),
            ("legacy::v", 0, spelled(0, "acme::v")),
        ],
    );
    assert_mismatch_changed("wa1-end-add-comment-before", &s);

    // Unexplained removed space before end marked run -> Mismatch.
    let s = run_apply_pair(
        "wa1-end-remove-space-before",
        end_space,
        &["legacy::v"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("0 == ", 0, lit("0 ==")),
            ("legacy::v", 0, spelled(0, "acme::v")),
        ],
    );
    assert_mismatch_changed("wa1-end-remove-space-before", &s);

    // Unexplained token after end marked run (`+0`) -> Mismatch.
    let s = run_apply_pair(
        "wa1-end-unexplained-after",
        end_space,
        &["legacy::v"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::v", 0, spelled(0, "acme::v")),
            (");", 1, lit("+0);")),
        ],
    );
    assert_mismatch_changed("wa1-end-unexplained-after", &s);
}

/// WP-188 FR1 (MF2): condition 4 alignment fails closed on a line splice or UCN
/// inside an unmarked token (kills mutant G4) and inside an edited token (C8).
#[test]
fn gstr_mf2_alignment_line_splice_and_ucn() {
    // Pair G4: line splice inside unmarked token `ca\\\nfe` + unexplained
    // whitespace change `+1` -> ` + 1` after it. Under mutant G4 (alignment
    // failures ignored and `cursor != lit_bytes.len()` dropped), this comes out
    // Verified; unmutated, condition 4 rejects the literal so it stays strict ->
    // Mismatch.
    let g4_src = "\
namespace legacy { int f(); }
int cafe;
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f() + ca\\\nfe+1 == 1);
}
";
    let s = run_apply_pair(
        "mf2-g4-line-splice",
        g4_src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("+1", 0, lit(" + 1")),
        ],
    );
    assert_mismatch_changed("mf2-g4-line-splice", &s);

    // UCN identifier pair: UCN inside unmarked token `caf\\u00e9` + unexplained
    // whitespace change `+1` -> ` + 1` -> also fails condition 4 -> Mismatch.
    let ucn_src = "\
namespace legacy { int f(); }
int caf\\u00e9;
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f() + caf\\u00e9+1 == 1);
}
";
    let s = run_apply_pair(
        "mf2-g4-ucn",
        ucn_src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("+1", 0, lit(" + 1")),
        ],
    );
    assert_mismatch_changed("mf2-g4-ucn", &s);

    // Pair C8: line splice inside the edited token itself -> fails closed -> Mismatch.
    let c8_src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(leg\\\nacy::f() == 0);
}
";
    let s = run_apply_pair(
        "mf2-c8-splice-in-edited",
        c8_src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("leg\\\nacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_mismatch_changed("mf2-c8-splice-in-edited", &s);
}

/// WP-188 FR1 (SF1): kills surviving mutants R1, R2, R3, and R7 directly in
/// `gstr.rs` (including a re-encoded invalid-UTF-8 file test for R7).
#[test]
#[allow(clippy::too_many_lines)]
fn gstr_sf1_kills_r1_r2_r3_r7() {
    // ── R1: `all_match` vs any-match in `check_pre_string_claims` ───────────
    // `call.inc` (`ASSERT(f() == 0);`) is included inside BOTH `g()` (exempted
    // in `Declared.changed`, where `f` denotes `other::f` in pre) AND `h()`
    // (not exempted, where `f` denotes `legacy::f` in pre). Replacing `f` with
    // `acme::f` makes `post_held` hold (both sites denote `acme::f` in post),
    // while in pre `(call.inc, pre_lo, pre_hi)` has TWO resolved references
    // (`other::f` and `legacy::f`). Unmutated `all_match` rejects the pre
    // claim -> `h()` is Mismatch; mutant R1 (any-match) accepts -> Verified.
    {
        let call_inc = "    ASSERT(f() == 0);\n";
        let a_cpp = "\
namespace legacy { int f(); }
namespace other { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void g() {
    using other::f;
#include \"call.inc\"
}
void h() {
    using legacy::f;
#include \"call.inc\"
}
";
        let fx = Fx::new("sf1-r1", &[("call.inc", call_inc), ("a.cpp", a_cpp)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f()");
        let key_g = fx.pre_key(&o, "g()");
        let (ov, ov_id) = fx.build_overlay(
            &[
                (
                    "a.cpp",
                    vec![
                        ("namespace legacy", 0, lit("namespace acme")),
                        ("using legacy::f", 0, lit("using acme::f")),
                    ],
                ),
                ("call.inc", vec![("f", 0, spelled(0, "acme::f"))]),
            ],
            vec![key_f],
        );
        let (shard, _) =
            fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![key_g]));
        assert_mismatch_changed("sf1-r1", &shard);
    }

    // ── R2: unresolved-name check in `check_pre_string_claims` ──────────────
    // `call.inc` (`ASSERT(f(v) == 0);`) is included inside BOTH
    // `template <class T> void g(T v)` (exempted in `Declared.changed`, where
    // unqualified `f(v)` is dependent/unresolved in pre, while qualified
    // `acme::f(v)` resolves to the single non-template `acme::f(int)` in post!)
    // AND `void h()` (not exempted, where `f(v)` resolves to `legacy::f(int)`).
    // `post_held` holds in post; unmutated `check_pre_string_claims` rejects
    // the pre claim because `unresolved` answers `(call.inc, pre_lo, pre_hi)`
    // -> `h()` is Mismatch; mutant R2 accepts -> Verified.
    {
        let call_inc = "    ASSERT(f(v) == 0);\n";
        let a_cpp = "\
namespace legacy { int f(int); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
template <class T>
void g(T v) {
#include \"call.inc\"
}
void h() {
    using legacy::f;
    int v = 0;
#include \"call.inc\"
}
";
        let fx = Fx::new("sf1-r2", &[("call.inc", call_inc), ("a.cpp", a_cpp)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f(int)");
        let key_g = fx.pre_key(&o, "g");
        let (ov, ov_id) = fx.build_overlay(
            &[
                (
                    "a.cpp",
                    vec![
                        ("namespace legacy", 0, lit("namespace acme")),
                        ("using legacy::f", 0, lit("using acme::f")),
                    ],
                ),
                ("call.inc", vec![("f", 0, spelled(0, "acme::f"))]),
            ],
            vec![key_f],
        );
        let (shard, _) =
            fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![key_g]));
        assert_mismatch_changed("sf1-r2", &shard);
    }

    // ── R3: `count == 1` vs `>= 1` in `markable_edits_from_overlay` ─────────
    // Valid `OVLY` v2 overlay with TWO obligations at the exact same post range
    // `(0, post_lo, post_hi)`: a bogus lower key (`[0; 32]`) and the real key
    // `key_f`. Under `count == 1`, the span is NOT markable, so `check()` gets
    // `FindingKind::Changed` and zero accepted string sites; under mutant R3
    // (`count >= 1`), `matched` picks the second (`key_f`), admitting the site
    // and suppressing `FindingKind::Changed`.
    {
        let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f() == 0);
}
";
        let fx = Fx::new("sf1-r3", &[("a.cpp", src)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f()");
        let bogus_key = Digest([0u8; 32]);
        assert!(bogus_key < key_f);
        let post =
            src.replace("namespace legacy", "namespace acme").replace("legacy::f", "acme::f");
        let ns_pre = src.find("legacy").unwrap() as u64;
        let pre_lo = src.find("legacy::f").unwrap() as u64;
        let pre_hi = pre_lo + "legacy::f".len() as u64;
        let post_lo = post.find("acme::f").unwrap() as u64;
        let post_hi = post_lo + "acme::f".len() as u64;
        let ov = Overlay {
            edits: Digest([0x73; 32]),
            files: vec![OverlayFile {
                path: fx.path("a.cpp"),
                pre: content(src.as_bytes()),
                post: content(post.as_bytes()),
                spans: vec![
                    OverlaySpan {
                        pre_lo: ns_pre,
                        pre_hi: ns_pre + 6,
                        post_lo: ns_pre,
                        post_hi: ns_pre + 4,
                    },
                    OverlaySpan { pre_lo, pre_hi, post_lo, post_hi },
                ],
            }],
            spellings: vec![
                Obligation { file: 0, lo: post_lo, hi: post_hi, key: bogus_key },
                Obligation { file: 0, lo: post_lo, hi: post_hi, key: key_f },
            ],
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
        };
        assert!(
            markable_edits_from_overlay(&ov).is_empty(),
            "span with two obligations at the same post range must not be markable"
        );
        let ov_id = fx.publish_overlay(&ov, &[post.as_bytes()]);
        let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
        assert_mismatch_changed("sf1-r3", &shard);
        let strings: u64 = shard.relaxed.as_ref().map_or(0, |r| r.iter().map(|a| a.strings).sum());
        assert_eq!(
            strings, 0,
            "sf1-r3: no string site may be accepted when two obligations share the span"
        );
    }

    // ── R7: re-encoded file (`!load_report(file).is_clean()`) in `eval_string_site`
    // Invalid UTF-8 byte `0xff` in a trailing comment forces Kiln to recode the
    // file on load (`!is_clean()`), while all byte offsets BEFORE the comment
    // still match raw offsets. Unmutated `eval_string_site` refuses to mark any
    // token in a recoded file (`digest.relax.sites.strings == 0`, no relaxed
    // unit); mutant R7 (`if true`) marks the token and emits a relaxed string
    // site!
    for (tag, prefix, suffix) in [
        ("sf1-r7-recoded-eof", &b""[..], &b"// \xff\n"[..]),
        ("sf1-r7-recoded-head", &b"// \xff\n"[..], &b""[..]),
    ] {
        let body = b"\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f() == 0);
}
";
        let mut pre_bytes = Vec::with_capacity(prefix.len() + body.len() + suffix.len());
        pre_bytes.extend_from_slice(prefix);
        pre_bytes.extend_from_slice(body);
        pre_bytes.extend_from_slice(suffix);

        let body_post = b"\
namespace acme { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(acme::f() == 0);
}
";
        let mut post_bytes = Vec::with_capacity(prefix.len() + body_post.len() + suffix.len());
        post_bytes.extend_from_slice(prefix);
        post_bytes.extend_from_slice(body_post);
        post_bytes.extend_from_slice(suffix);

        let fx = Fx::new(tag, &[("a.cpp", "")]);
        std::fs::write(fx.subject.join("a.cpp"), &pre_bytes).unwrap();
        std::fs::write(fx.post.join("a.cpp"), &post_bytes).unwrap();

        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key_f = fx.pre_key(&o, "legacy::f()");

        let find_bytes = |hay: &[u8], needle: &[u8]| -> u64 {
            hay.windows(needle.len()).position(|w| w == needle).unwrap() as u64
        };
        let ns_pre = find_bytes(&pre_bytes, b"legacy");
        let ns_post = find_bytes(&post_bytes, b"acme");
        let pre_lo = find_bytes(&pre_bytes, b"legacy::f");
        let pre_hi = pre_lo + b"legacy::f".len() as u64;
        let post_lo = find_bytes(&post_bytes, b"acme::f");
        let post_hi = post_lo + b"acme::f".len() as u64;

        let ov = Overlay {
            edits: Digest([0x77; 32]),
            files: vec![OverlayFile {
                path: fx.path("a.cpp"),
                pre: content(&pre_bytes),
                post: content(&post_bytes),
                spans: vec![
                    OverlaySpan {
                        pre_lo: ns_pre,
                        pre_hi: ns_pre + 6,
                        post_lo: ns_post,
                        post_hi: ns_post + 4,
                    },
                    OverlaySpan { pre_lo, pre_hi, post_lo, post_hi },
                ],
            }],
            spellings: vec![Obligation { file: 0, lo: post_lo, hi: post_hi, key: key_f }],
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
        };
        let edits = markable_edits_from_overlay(&ov);
        assert_eq!(edits.len(), 1);

        // Direct walk check: recoded file must never admit a string site.
        Fx::parse_pre(&o, |unit, subj| {
            let tables = RelaxTables::from_unit(unit);
            with_input(unit, subj, |input| {
                let no_rules = slip_model::keys::RuleTable::empty();
                let opts = Options {
                    rules: &no_rules,
                    read_only: ReadOnly::EVERY_FILE,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names: false,
                    rule_use: false,
                    reach_net: false,
                    tokens: &[],
                    owned_lists: false,
                    symbols: None,
                };
                let out = digest_relaxed(
                    input,
                    &opts,
                    &[],
                    Relax::for_strings(tables, RelaxSide::Pre, &edits),
                );
                assert!(
                    out.relaxed.is_empty(),
                    "{tag}: recoded file must admit zero relaxed string sites, got {:?}",
                    out.relaxed
                );
            })
            .unwrap();
        });

        // End-to-end verify check: Mismatch and zero `digest.relax.sites.strings`.
        let ov_id = fx.publish_overlay(&ov, &[&post_bytes]);
        let (shard, _) = fx.verify_overlay(&o, ov_id, &ov, ns_declared("acme", "legacy", vec![]));
        assert_mismatch_changed(tag, &shard);
        let site_count: u64 = shard
            .counters
            .iter()
            .filter(|c| c.name == "digest.relax.sites.strings")
            .map(|c| c.value)
            .sum();
        assert_eq!(site_count, 0, "{tag}: recoded file must emit zero string sites");
    }
}

/// WP-188 FR1 (N4): pins the three documented fail-closed shapes (and their
/// accepted counterparts where applicable).
#[test]
fn gstr_n4_fail_closed_shapes() {
    // 1. Span on `legacy::g` inside `::legacy::g` fails closed; span on the full
    //    `::legacy::g` is accepted.
    let glob_src = "\
namespace legacy { int g(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(::legacy::g() == 0);
}
";
    let s = run_apply_pair(
        "n4-glob-inner",
        glob_src,
        &["legacy::g()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::g", 0, spelled(0, "acme::g")),
        ],
    );
    assert_mismatch_changed("n4-glob-inner", &s);
    let s = run_apply_pair(
        "n4-glob-whole",
        glob_src,
        &["legacy::g()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("::legacy::g", 0, spelled(0, "::acme::g")),
        ],
    );
    assert_verified_with_strings("n4-glob-whole", &s);

    // 2. Span on full template-id `legacy::f<int>` fails closed; span on the
    //    template name `legacy::f` alone is accepted.
    let tid_src = "\
namespace legacy { template <class T> int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f<int>() == 0);
}
";
    let s = run_apply_pair(
        "n4-template-id",
        tid_src,
        &["legacy::f"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f<int>", 0, spelled(0, "acme::f<int>")),
        ],
    );
    assert_mismatch_changed("n4-template-id", &s);
    let s = run_apply_pair(
        "n4-template-name",
        tid_src,
        &["legacy::f"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_verified_with_strings("n4-template-name", &s);

    // 3. Requalified macro body forwarded through `XSTR` (C5). `NSF`'s
    // whole expansion is its replacement list, so the edit's range is the
    // reference's (tier 2, Kiln KM-2, WP-369) and its one expansion's
    // reference, the call, has the key: the string `"legacy::f() == 0"`
    // is a `strings_changed` note. (Before KM-2 the range was the
    // invocation `NSF` and the literal failed closed.)
    let c5_src = "\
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
    let s = run_apply_pair(
        "n4-xstr-macro-body",
        c5_src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ],
    );
    assert_verified_with_strings("n4-xstr-macro-body", &s);
}

/// WP-188 FR1 (SF2): real corpus count for §4.2 KG5 alignment over libstdc++ 14
/// (`-D_GLIBCXX_ASSERTIONS` activating real `__glibcxx_assert(...)` calls across
/// STL headers), Slip's own C++ fixtures, Kiln's stringize conformance tests,
/// and the 42-argument `q3` matrix.
#[test]
#[allow(clippy::too_many_lines)]
fn gstr_kg5_corpus_alignment_count() {
    // 1) libstdc++ 14 real STL headers with `-D_GLIBCXX_ASSERTIONS`
    let libstdcxx_src = "\
#include <cassert>
#include <array>
#include <bitset>
#include <deque>
#include <functional>
#include <iterator>
#include <list>
#include <map>
#include <memory>
#include <numeric>
#include <optional>
#include <queue>
#include <ranges>
#include <set>
#include <span>
#include <stack>
#include <string>
#include <string_view>
#include <tuple>
#include <unordered_map>
#include <unordered_set>
#include <variant>
#include <vector>
#include <algorithm>

void exercise_stl() {
    std::vector<int> v{1, 2, 3};
    assert(!v.empty() && v[0] == 1);
    int x = v[0] + v.front() + v.back();
    std::array<int, 3> a{1, 2, 3};
    x += a[0] + a.front() + a.back();
    std::string s = \"abc\";
    x += s[0] + s.front() + s.back();
    std::string_view sv = s;
    x += sv[0] + sv.front() + sv.back();
    std::span<int> sp(v);
    x += sp[0] + sp.front() + sp.back();
    std::deque<int> d{1, 2};
    x += d[0] + d.front() + d.back();
    std::optional<int> o = x;
    x += *o;
    std::unique_ptr<int> up = std::make_unique<int>(x);
    x += *up;
    std::shared_ptr<int> shp = std::make_shared<int>(x);
    x += *shp;
    std::bitset<8> bs;
    bs.set(0);
    std::sort(v.begin(), v.end());
    (void)std::clamp(x, 0, 100);
    assert(x >= 0);
}
";
    let fx = Fx::new("kg5-libstdcxx", &[("stl.cpp", libstdcxx_src)]);
    let o = fx.observer("stl.cpp", &["-D_GLIBCXX_ASSERTIONS"], 0);
    let c = Fx::parse_pre(&o, |unit, _| slip_digest::relax_str::kg5_alignment_counts(unit));
    assert!(
        c.aligned_ok >= 2,
        "expected >= 2 real STL/assert stringised literals, got {}",
        c.aligned_ok
    );
    assert!(
        c.failures.is_empty(),
        "STOP 1: unexpected KG5 alignment failures on host STL headers: {:?}",
        c.failures
    );

    // 2) Slip's own C++ fixture files containing stringised macros
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir.parent().unwrap().parent().unwrap();
    let fixture_paths = [
        repo_root.join("tests/transform/rename/macro-argument-stringised/pre/a.cpp"),
        repo_root.join("crates/slip_digest/tests/equal/_/name-value-assert/a.cpp"),
    ];
    let mut fx_ok = 0usize;
    let mut fx_fails = Vec::new();
    for (idx, p) in fixture_paths.iter().enumerate() {
        let text = std::fs::read_to_string(p).unwrap();
        let fxi = Fx::new(&format!("kg5-fx-{idx}"), &[("a.cpp", &text)]);
        let oi = fxi.observer("a.cpp", &[], idx as u64);
        let ci = Fx::parse_pre(&oi, |unit, _| slip_digest::relax_str::kg5_alignment_counts(unit));
        fx_ok += ci.aligned_ok;
        fx_fails.extend(ci.failures);
    }
    assert!(fx_ok >= 2);
    assert!(fx_fails.is_empty(), "KG5 failures on slip fixtures: {fx_fails:?}");

    // 3) Kiln's own stringize conformance/codegen test files (read-only)
    let kiln_stringize_paths = [
        repo_root.join("kiln/tests/conformance/cpp.replace/record/stringize.cpp"),
        repo_root.join("kiln/tests/conformance/cpp.replace/record/stringize-check.cpp"),
        repo_root.join("kiln/tests/conformance/cpp.replace/record/va-args-stringize.cpp"),
        repo_root.join("kiln/tests/codegen/coverage_stringize.cpp"),
    ];
    let mut k_ok = 0usize;
    for (idx, p) in kiln_stringize_paths.iter().enumerate() {
        if !p.exists() {
            continue;
        }
        let text = std::fs::read_to_string(p).unwrap();
        let fxk = Fx::new(&format!("kg5-kiln-{idx}"), &[("k.cpp", &text)]);
        let ok_obs = fxk.observer("k.cpp", &[], idx as u64);
        let ck =
            Fx::parse_pre(&ok_obs, |unit, _| slip_digest::relax_str::kg5_alignment_counts(unit));
        k_ok += ck.aligned_ok;
        // Any failure in Kiln's variadic stringize tests must be an empty
        // variadic `""` (`missing_arg`), never a non-empty token mismatch.
        for (reason, lit) in &ck.failures {
            assert_eq!(*reason, "missing_arg");
            assert!(lit.is_empty());
        }
    }
    assert!(k_ok >= 3);

    // 4) Verbatim 42-entry `q3.cpp` edge-case matrix (aligned vs intentionally
    //    fail-closed shapes: spliced token, UCN identifier, empty/variadic arg)
    let q3_src = r#"#define S(x) #x
#define XS(x) S(x)
#define V(...) #__VA_ARGS__
#define OBJ legacy::f
const char* a[] = {
S(a  +   b),
S( a ),
S(a/*c*/b),
S(a/*c*/+b),
S("q\"x\\y"),
S('\''),
S('"'),
S(R"(a\b"c)"),
S(u8"x\n"),
S(L'x'),
S(a
  b),
S(f(1, 2)),
S(a->b),
S(x<y<int>>),
S(::legacy::f),
S(operator==),
S(1.0e+10),
S(0x1p-3),
S(a ## b),
S(a \
b),
S(le\
gacy),
S("a" "b"),
S(),
S(  ),
S(a	b),
S("é"),
S(<:),
S(%:),
S(OBJ),
XS(OBJ),
XS(a  +   b),
V(a,b ,  c),
V(),
S(R"x(q)" )x"),
S(\),
S(a ? b : c),
S("\\"),
S("\u00e9"),
S(caf\u00e9),
S(a		+

  b),
S( "x" /**/ ),
S(a\
  +b),
};
"#;
    let fxq = Fx::new("kg5-q3", &[("q3.cpp", q3_src)]);
    let oq = fxq.observer("q3.cpp", &[], 0);
    let cq = Fx::parse_pre(&oq, |unit, _| slip_digest::relax_str::kg5_alignment_counts(unit));
    assert_eq!(cq.empty_arg, 3);
    assert!(cq.aligned_ok >= 35, "expected >= 35 aligned in q3 matrix, got {}", cq.aligned_ok);
}

// =========================================================================
// WP-188 Follow-ups (SF-a, SF-b, SF-c)
// =========================================================================

/// Self-contained gtest macro header reproducing the exact multi-hop macro
/// expansion chains from `GoogleTest` (`EXPECT_EQ` -> `EXPECT_PRED_FORMAT2` ->
/// `GTEST_PRED_FORMAT2_` -> `GTEST_ASSERT_` and `EXPECT_TRUE` ->
/// `GTEST_TEST_BOOLEAN_` -> `GTEST_NONFATAL_FAILURE_` -> `GTEST_MESSAGE_`),
/// verbatim from `origin/review-probes/wp188b:pairs/q2-*` (container has no
/// `.corpus` or `/usr/include/gtest` mounted).
const GTEST_HEADER: &str = "\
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

/// Helper for single-file SF-a/SF-b pairs renaming `namespace legacy` ->
/// `namespace acme` and replacing specified `(needle, occ, replacement)` edits
/// with spelled obligations (or literal edits when `key_name` is `None`).
fn run_gstr_pair(
    name: &str,
    pre_src: &str,
    edits: &[(&str, usize, &str, Option<&str>)],
) -> (Fx, Shard, Report) {
    let fx = Fx::new(name, &[("a.cpp", pre_src)]);
    let o = fx.observer("a.cpp", &[], 0);
    let (_, pre_id) = fx.map_and_publish(&o);

    let mut keys: Vec<Digest> = Vec::new();
    let mut specs: Vec<(&str, usize, Vec<TestPiece>)> = Vec::new();
    for &(needle, occ, repl, key_name) in edits {
        let piece = if let Some(kn) = key_name {
            let idx = keys.len();
            keys.push(fx.pre_key(&o, kn));
            spelled(idx, repl)
        } else {
            lit(repl)
        };
        specs.push((needle, occ, piece));
    }

    let (overlay, ovly_id) = fx.build_overlay(&[("a.cpp", specs)], keys);
    let declared = ns_declared("acme", "legacy", vec![]);
    let (v, decl_id) = fx.verify_overlay(&o, ovly_id, &overlay, declared.clone());
    let rep = fx.fold_overlay(ovly_id, &overlay, &declared, decl_id, false, &[(&o, &v, pre_id)]);
    (fx, v, rep)
}

/// SF-a + SF-c: all 6 reviewer gtest multi-hop pairs (`q2-eq`, `q2-eq-nospace`,
/// `q2-eq-spaces`, `q2-eq-both`, `q2-true-msg`, `q2-true-msg-spaces`), plus
/// `q2-true-unexplained` (Mismatch) and KG5 shared-path alignment count on
/// multi-hop gtest literals.
#[test]
fn gstr_sfa_gtest_reviewer_pairs() {
    // 1–3, 5–6: single edited call in EXPECT_EQ / EXPECT_TRUE (1 string site).
    for (case, body, expected_markers) in [
        ("q2-eq", "void check() {\n    EXPECT_EQ(legacy::f(), 1);\n}\n", 1u64),
        ("q2-eq-nospace", "void check() {\n    EXPECT_EQ(legacy::f(),1);\n}\n", 1u64),
        ("q2-eq-spaces", "void check() {\n    EXPECT_EQ( 1 , legacy::f () );\n}\n", 1u64),
        ("q2-true-msg", "void check() {\n    EXPECT_TRUE(legacy::f()) << \"msg\";\n}\n", 1u64),
        (
            "q2-true-msg-spaces",
            "void check() {\n    EXPECT_TRUE( legacy::f ( ) ) << \"msg\";\n}\n",
            1u64,
        ),
    ] {
        let pre = format!("{GTEST_HEADER}{body}");
        let (_fx, v, rep) = run_gstr_pair(
            case,
            &pre,
            &[("legacy", 0, "acme", None), ("legacy::f", 0, "acme::f", Some("legacy::f()"))],
        );
        assert_eq!(
            v.verdict.as_ref().unwrap().kind,
            VerdictKind::Verified,
            "{case}: expected Verified, got {:?}",
            v.verdict
        );
        assert_eq!(rep.verdict(), RunVerdict::Verified, "{case}: report verdict");
        assert_eq!(rep.strings_changed(), 1, "{case}: strings.changed");
        assert_eq!(rep.string_markers(), expected_markers, "{case}: strings.markers");
    }

    // 4: q2-eq-both: both arguments edited -> two separate `#v1` / `#v2` string sites.
    {
        let pre = format!(
            "{GTEST_HEADER}void check() {{\n    EXPECT_EQ(legacy::f(), legacy::g());\n}}\n"
        );
        let (_fx, v, rep) = run_gstr_pair(
            "q2-eq-both",
            &pre,
            &[
                ("legacy", 0, "acme", None),
                ("legacy::f", 0, "acme::f", Some("legacy::f()")),
                ("legacy::g", 0, "acme::g", Some("legacy::g()")),
            ],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
        assert_eq!(rep.verdict(), RunVerdict::Verified);
        assert_eq!(rep.strings_changed(), 1);
        assert_eq!(rep.string_markers(), 2);
    }

    // Control: q2-true-unexplained (extra space inside `()` -> Mismatch).
    {
        let pre = format!(
            "{GTEST_HEADER}void check() {{\n    EXPECT_TRUE(legacy::f()) << \"msg\";\n}}\n"
        );
        let (_fx, v, rep) = run_gstr_pair(
            "q2-true-unexplained",
            &pre,
            &[
                ("legacy", 0, "acme", None),
                ("legacy::f", 0, "acme::f", Some("legacy::f()")),
                ("()) <<", 0, "( )) <<", None),
            ],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert!(
            v.verdict.as_ref().unwrap().findings.iter().any(|f| f.kind == FindingKind::Changed)
        );
        assert_eq!(rep.strings_changed(), 0);
    }

    // SF-c verification: `kg5_alignment_counts` uses the shared production path
    // and therefore sees & aligns multi-hop `Origin::Arg` gtest literals.
    {
        let src = format!(
            "{GTEST_HEADER}void check() {{\n    EXPECT_EQ(legacy::f(), legacy::g());\n    EXPECT_TRUE(legacy::f()) << \"msg\";\n}}\n"
        );
        let fx = Fx::new("kg5-gtest-multihop", &[("g.cpp", &src)]);
        let o = fx.observer("g.cpp", &[], 0);
        let c = Fx::parse_pre(&o, |unit, _| slip_digest::relax_str::kg5_alignment_counts(unit));
        assert!(
            c.aligned_ok >= 5,
            "expected >= 5 aligned gtest stringised literals (#v1, #v2, #condition, #actual, #expected), got {c:?}"
        );
        assert!(c.failures.is_empty(), "unexpected KG5 gtest alignment failures: {:?}", c.failures);
    }
}

/// SF-a own variants (bug class: stringised argument reached through any number
/// of macro-argument hops):
/// 1. 3-hop chain (honest Verified + unexplained adjacent space + binding change Mismatch).
/// 2. Hop through `__VA_ARGS__` (honest Verified + unexplained change Mismatch).
/// 3. Middle macro also pastes (`##`): placemarker paste (`ParamUse::PasteOperand`)
///    AND real token paste (`MadeKind::Paste`: UDL `_s` & `u8`) -> strict Mismatch, `strings == 0`.
/// 4. Middle macro stringises again (`#`): direct `S2(#x)` & hopped `PASS(#y)` -> strict Mismatch, `strings == 0`.
/// 5. `EXPECT_EQ(legacy::f(), 0) << "msg"` (honest Verified; unexplained expr or `"msg"` change -> Mismatch).
/// 6. Unexplained space / comment / line-splice beside marked run through 2-hop & 3-hop gtest macros -> Mismatch.
#[test]
#[allow(clippy::too_many_lines)]
fn gstr_sfa_own_variants() {
    // Variant 1: 3 explicit `Origin::Arg` hops (`H3(H2(H1(#x)))`).
    let hop3_pre = "\
namespace legacy { int f(); int g(); }
void fail(const char*);
#define H1(a) (a)
#define H2(b) H1(b)
#define H3(c) H2(c)
#define ASSERT3(x) ((x) ? (void)0 : fail(H3(#x)))
void check() {
    ASSERT3(legacy::f());
}
";
    // 1a: honest 3-hop -> Verified
    {
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-3hop-honest",
            hop3_pre,
            &[("legacy", 0, "acme", None), ("legacy::f", 0, "acme::f", Some("legacy::f()"))],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
        assert_eq!(rep.verdict(), RunVerdict::Verified);
        assert_eq!(rep.strings_changed(), 1);
        assert_eq!(rep.string_markers(), 1);
    }
    // 1b: 3-hop unexplained adjacent space -> Mismatch
    {
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-3hop-space",
            hop3_pre,
            &[
                ("legacy", 0, "acme", None),
                ("legacy::f", 0, "acme::f", Some("legacy::f()")),
                ("());", 0, " ());", None),
            ],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }
    // 1c: 3-hop binding change (`legacy::f` -> `acme::g`) -> Mismatch
    {
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-3hop-binding",
            hop3_pre,
            &[("legacy", 0, "acme", None), ("legacy::f", 0, "acme::g", Some("legacy::f()"))],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }

    // Variant 2: hop through `__VA_ARGS__`.
    let va_pre = "\
namespace legacy { int f(); }
void fail(const char*);
#define VA_PASS(...) (__VA_ARGS__)
#define VA_CALL(fn, ...) fn(VA_PASS(__VA_ARGS__))
#define VA_ASSERT(x) ((x) ? (void)0 : VA_CALL(fail, #x))
void check() {
    VA_ASSERT(legacy::f());
}
";
    // 2a: honest `__VA_ARGS__` hop -> Verified
    {
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-va-args-honest",
            va_pre,
            &[("legacy", 0, "acme", None), ("legacy::f", 0, "acme::f", Some("legacy::f()"))],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
        assert_eq!(rep.verdict(), RunVerdict::Verified);
        assert_eq!(rep.strings_changed(), 1);
        assert_eq!(rep.string_markers(), 1);
    }
    // 2b: `__VA_ARGS__` unexplained space -> Mismatch
    {
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-va-args-space",
            va_pre,
            &[
                ("legacy", 0, "acme", None),
                ("legacy::f", 0, "acme::f", Some("legacy::f()")),
                ("());", 0, " ());", None),
            ],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }

    // Variant 3: middle macro also pastes (`##`) -> MUST STAY STRICT (Mismatch, strings == 0).
    // 3a: placemarker paste `PASTE(#x, )` (produces ordinary string literal via `ParamUse::PasteOperand`).
    {
        let pre = "\
namespace legacy { int f(); }
void fail(const char*);
#define PASTE(a, b) a##b
#define ASSERT_PASTE(x) ((x) ? (void)0 : fail(PASTE(#x, )))
void check() {
    ASSERT_PASTE(legacy::f());
}
";
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-paste-placemarker",
            pre,
            &[("legacy", 0, "acme", None), ("legacy::f", 0, "acme::f", Some("legacy::f()"))],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }
    // 3b: real token paste `PASTE(#x, _s)` (`Origin::Made { kind: MadeKind::Paste }`).
    {
        let pre = "\
namespace legacy { int f(); }
void fail(const char*);
const char* operator\"\"_s(const char* p, unsigned long) { return p; }
#define PASTE(a, b) a##b
#define ASSERT_PASTE_UDL(x) ((x) ? (void)0 : fail(PASTE(#x, _s)))
void check() {
    ASSERT_PASTE_UDL(legacy::f());
}
";
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-paste-udl",
            pre,
            &[("legacy", 0, "acme", None), ("legacy::f", 0, "acme::f", Some("legacy::f()"))],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }
    // 3c: real token paste `PASTE(u8, #x)` (`Origin::Made { kind: MadeKind::Paste }`).
    {
        let pre = "\
namespace legacy { int f(); }
void fail8(const char8_t*);
#define PASTE(a, b) a##b
#define ASSERT_PASTE_U8(x) ((x) ? (void)0 : fail8(PASTE(u8, #x)))
void check() {
    ASSERT_PASTE_U8(legacy::f());
}
";
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-paste-u8",
            pre,
            &[("legacy", 0, "acme", None), ("legacy::f", 0, "acme::f", Some("legacy::f()"))],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }

    // Variant 4: middle macro stringises the argument again (`#`) -> MUST STAY STRICT.
    // 4a: direct `S2(#x)`.
    {
        let pre = "\
namespace legacy { int f(); }
void fail(const char*);
#define S2(y) #y
#define ASSERT_RESTR(x) ((x) ? (void)0 : fail(S2(#x)))
void check() {
    ASSERT_RESTR(legacy::f());
}
";
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-restringize-direct",
            pre,
            &[("legacy", 0, "acme", None), ("legacy::f", 0, "acme::f", Some("legacy::f()"))],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }
    // 4b: re-stringised then passed through another plain `Origin::Arg` hop `PASS(#y)`.
    {
        let pre = "\
namespace legacy { int f(); }
void fail(const char*);
#define PASS(z) (z)
#define S2(y) PASS(#y)
#define ASSERT_RESTR_HOP(x) ((x) ? (void)0 : fail(S2(#x)))
void check() {
    ASSERT_RESTR_HOP(legacy::f());
}
";
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-restringize-hop",
            pre,
            &[("legacy", 0, "acme", None), ("legacy::f", 0, "acme::f", Some("legacy::f()"))],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }

    // Variant 5: `EXPECT_EQ(legacy::f(), 0) << "msg"`.
    let eq_msg_pre =
        format!("{GTEST_HEADER}void check() {{\n    EXPECT_EQ(legacy::f(), 0) << \"msg\";\n}}\n");
    // 5a: honest -> Verified
    {
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-eq-msg-honest",
            &eq_msg_pre,
            &[("legacy", 0, "acme", None), ("legacy::f", 0, "acme::f", Some("legacy::f()"))],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
        assert_eq!(rep.verdict(), RunVerdict::Verified);
        assert_eq!(rep.strings_changed(), 1);
        assert_eq!(rep.string_markers(), 1);
    }
    // 5b: unexplained space in expr -> Mismatch
    {
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-eq-msg-bad-expr",
            &eq_msg_pre,
            &[
                ("legacy", 0, "acme", None),
                ("legacy::f", 0, "acme::f", Some("legacy::f()")),
                ("(), 0", 0, "( ), 0", None),
            ],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }
    // 5c: unexplained change in streamed `"msg"` -> Mismatch
    {
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-eq-msg-bad-msg",
            &eq_msg_pre,
            &[
                ("legacy", 0, "acme", None),
                ("legacy::f", 0, "acme::f", Some("legacy::f()")),
                ("\"msg\"", 0, "\"msg2\"", None),
            ],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }

    // Variant 6: unexplained space / comment / line-splice beside marked run
    // through 2-hop (`EXPECT_EQ`) and 3-hop (`EXPECT_TRUE`) gtest macros -> Mismatch.
    let eq_base = format!("{GTEST_HEADER}void check() {{\n    EXPECT_EQ(legacy::f(), 1);\n}}\n");
    // 6a: space right after marked run in 2-hop EXPECT_EQ
    {
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-gtest-2hop-space-after",
            &eq_base,
            &[
                ("legacy", 0, "acme", None),
                ("legacy::f", 0, "acme::f", Some("legacy::f()")),
                ("(), 1", 0, " (), 1", None),
            ],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }
    // 6b: comment right after marked run in 2-hop EXPECT_EQ
    {
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-gtest-2hop-comment-after",
            &eq_base,
            &[
                ("legacy", 0, "acme", None),
                ("legacy::f", 0, "acme::f", Some("legacy::f()")),
                ("(), 1", 0, "/*c*/(), 1", None),
            ],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }
    // 6c: space + line-splice right after marked run in 2-hop EXPECT_EQ
    {
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-gtest-2hop-splice-after",
            &eq_base,
            &[
                ("legacy", 0, "acme", None),
                ("legacy::f", 0, "acme::f", Some("legacy::f()")),
                ("(), 1", 0, " \\\n(), 1", None),
            ],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }
    // 6d: removed space right before marked run in 3-hop EXPECT_TRUE
    {
        let pre = format!(
            "{GTEST_HEADER}void check() {{\n    EXPECT_TRUE(0 || legacy::f()) << \"msg\";\n}}\n"
        );
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-gtest-3hop-rmspace-before",
            &pre,
            &[
                ("legacy", 0, "acme", None),
                ("|| ", 0, "||", None),
                ("legacy::f", 0, "acme::f", Some("legacy::f()")),
            ],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }
    // 6e: comment right after marked run in 3-hop EXPECT_TRUE
    {
        let pre = format!(
            "{GTEST_HEADER}void check() {{\n    EXPECT_TRUE(legacy::f()) << \"msg\";\n}}\n"
        );
        let (_fx, v, rep) = run_gstr_pair(
            "sfa-gtest-3hop-comment-after",
            &pre,
            &[
                ("legacy", 0, "acme", None),
                ("legacy::f", 0, "acme::f", Some("legacy::f()")),
                ("()) <<", 0, "/*c*/()) <<", None),
            ],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(rep.strings_changed(), 0);
    }
}

/// SF-b: kills surviving mutants M4 (monotonic run-split check dropped at
/// `relax_str.rs`) and M5 (run-boundary end check dropped at `relax_str.rs`)
/// with clang-valid C++20 pairs that would produce genuine wrong answers
/// (`Verified` on unexplained string changes) under each mutant!
#[test]
#[allow(clippy::too_many_lines)]
fn gstr_sfb_kills_m4_and_m5() {
    // --- M4 kill ---
    // Pre produces `"legacy::v"` (`LOG(x, x)`).
    // Post edits `#define WRAP` to `LOG(x, x x)` so the string becomes
    // `"acme::v acme::v"` while the AST outside the string is identical.
    // Production splits the two adjacent runs via `tok_lo >= prev.tok_hi` and
    // preserves the space between them -> Mismatch.
    // Under M4 (monotonic check dropped), both runs merge into one run
    // absorbing the space, matching pre's `[Marked(K)]` -> WRONG ANSWER Verified!
    {
        let pre = "\
namespace legacy { int v = 1; }
void fail(const char*);
#define LOG(a, b) ((a) ? (void)0 : fail(#b))
#define WRAP(x) LOG(x, x)
void check() {
    WRAP(legacy::v);
}
";
        let (_fx, v, rep) = run_gstr_pair(
            "sfb-m4-kill-doubled",
            pre,
            &[
                ("legacy", 0, "acme", None),
                ("LOG(x, x)", 0, "LOG(x, x x)", None),
                ("legacy::v", 0, "acme::v", Some("legacy::v")),
            ],
        );
        assert_eq!(
            v.verdict.as_ref().unwrap().kind,
            VerdictKind::Mismatch,
            "M4 kill: `\"legacy::v\"` -> `\"acme::v acme::v\"` must be Mismatch"
        );
        assert!(
            v.verdict.as_ref().unwrap().findings.iter().any(|f| f.kind == FindingKind::Changed)
        );
        assert_eq!(rep.strings_changed(), 0);
    }
    // Honest M4 counterpart: `LOG(x, x x)` on both sides -> Verified (two runs).
    {
        let pre = "\
namespace legacy { int v = 1; }
void fail(const char*);
#define LOG(a, b) ((a) ? (void)0 : fail(#b))
#define WRAP(x) LOG(x, x x)
void check() {
    WRAP(legacy::v);
}
";
        let (_fx, v, rep) = run_gstr_pair(
            "sfb-m4-honest-doubled",
            pre,
            &[("legacy", 0, "acme", None), ("legacy::v", 0, "acme::v", Some("legacy::v"))],
        );
        assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
        assert_eq!(rep.verdict(), RunVerdict::Verified);
        assert_eq!(rep.strings_changed(), 1);
        assert_eq!(rep.string_markers(), 1);
    }

    // --- M5 kill ---
    // `#define v(z)` expands `v(1)` to empty ONLY when `v` is followed by `(`.
    // In `(x)`, `legacy::v` is followed by `)`, so `legacy::v` / `acme::v` is a
    // full contiguous written reference at `[edit_lo, edit_hi)` and both pre &
    // post claims hold.
    // In post, `XSTR(x(1))` pre-expands `acme::v(1)` -> `acme::`, so `#y` sees
    // only `[acme, ::]` (a proper prefix of `[post_lo, post_hi)`): the string
    // changes from `"legacy::v"` to `"acme::"`.
    // Production rejects post because `aligned[i - 1].tok_hi != edit_hi` -> Mismatch.
    // Under M5 (end-boundary check dropped), `[acme, ::]` is admitted as
    // `[Marked(K)]`, matching pre -> WRONG ANSWER Verified!
    {
        let pre = "\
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
        let (_fx, v, rep) = run_gstr_pair(
            "sfb-m5-kill-truncated",
            pre,
            &[
                ("legacy", 0, "acme", None),
                ("XSTR(x)", 0, "XSTR(x(1))", None),
                ("legacy::v", 0, "acme::v", Some("legacy::v")),
            ],
        );
        assert_eq!(
            v.verdict.as_ref().unwrap().kind,
            VerdictKind::Mismatch,
            "M5 kill: `\"legacy::v\"` -> `\"acme::\"` must be Mismatch"
        );
        assert!(
            v.verdict.as_ref().unwrap().findings.iter().any(|f| f.kind == FindingKind::Changed)
        );
        assert_eq!(rep.strings_changed(), 0);
    }
    // Symmetric M5 prefix pair (`"legacy::"` -> `"acme::"` on both sides):
    // must ALSO stay strict (Mismatch, strings == 0) because neither run covers
    // the full `[edit_lo, edit_hi)` range of `legacy::v` / `acme::v`.
    {
        let pre = "\
namespace legacy { int v = 1; }
void fail(const char*);
#define v(z)
#define STR(y) #y
#define XSTR(z) STR(z)
#define M(x) ((x) ? (void)0 : fail(XSTR(x(1))))
void check() {
    M(legacy::v);
}
";
        let (_fx, v, rep) = run_gstr_pair(
            "sfb-m5-kill-symmetric-prefix",
            pre,
            &[("legacy", 0, "acme", None), ("legacy::v", 0, "acme::v", Some("legacy::v"))],
        );
        assert_eq!(
            v.verdict.as_ref().unwrap().kind,
            VerdictKind::Mismatch,
            "M5 kill: symmetric proper-prefix run `\"legacy::\"` -> `\"acme::\"` must stay strict"
        );
        assert_eq!(rep.strings_changed(), 0);
    }
}

#[path = "gstr/macro_args.rs"]
mod macro_args;

#[path = "gstr/macro_bodies.rs"]
mod macro_bodies;

#[path = "gstr/macro_heads.rs"]
mod macro_heads;

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

// ===========================================================================
// WP-285 C2: without a namespace rule each mark is exactly the name, on both
// sides. A hand-built edit set whose spelled piece (post) or edited range
// (pre) also holds a qualifier or an elaborated-type keyword keeps the claim
// from holding: the holder is `changed`. Each wrong image has its right twin.
// ===========================================================================

/// The rename of the entity `display` of observer `o` to `to`, as the
/// declaration states it (post name to pre name, the key's own parent and
/// discriminator), and no namespace rule.
fn wp285_rename_declared(o: &Observer, display: &str, to: &str) -> Declared {
    let k = Fx::parse_pre(o, |unit, subject| {
        with_input(unit, subject, |input| {
            let mut keys = Keys::new(input);
            input
                .ast
                .decls
                .ids()
                .find(|&d| slip_digest::display_name(input.ast, d) == display)
                .and_then(|d| keys.key(keys.entity(d)).ok())
                .unwrap_or_else(|| panic!("wp285_rename_declared: no key of `{display}`"))
        })
        .unwrap()
    });
    let rule = Rule {
        parent: k.parent,
        kind: k.kind,
        name: Name::Identifier(to.as_bytes().to_vec()),
        disc: k.disc,
        to_parent: k.parent,
        to_name: k.name,
    };
    Declared::new(vec![rule], vec![], vec![], vec![]).unwrap()
}

/// Verifies the overlay of `edits` on `a.cpp` of `fx` under `declared`.
fn wp285_verify(
    fx: &Fx,
    o: &Observer,
    key: Digest,
    edits: Vec<(&str, usize, Vec<TestPiece>)>,
    declared: Declared,
) -> Shard {
    let (ov, ov_id) = fx.build_overlay(&[("a.cpp", edits)], vec![key]);
    assert!(!markable_edits_from_overlay(&ov).is_empty(), "the overlay has a markable span");
    fx.verify_overlay(o, ov_id, &ov, declared).0
}

const WP285_ASSERT: &str = "\
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
";

#[test]
fn wp285_c2_a_qualifier_in_the_post_mark_is_changed() {
    let src = format!("{WP285_ASSERT}int zz();\nvoid check() {{ ASSERT(zz() == 0); }}\n");
    let fx = Fx::new("wp285-c2-post-qualifier", &[("a.cpp", &src)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key = fx.pre_key(&o, "zz()");
    let decl = || wp285_rename_declared(&o, "zz()", "yy");
    let right =
        wp285_verify(&fx, &o, key, vec![("zz", 0, lit("yy")), ("zz", 1, spelled(0, "yy"))], decl());
    assert_verified_with_strings("post-qualifier right", &right);
    let wrong = wp285_verify(
        &fx,
        &o,
        key,
        vec![("zz", 0, lit("yy")), ("zz", 1, spelled(0, "::yy"))],
        decl(),
    );
    assert_mismatch_changed("post-qualifier wrong", &wrong);
}

/// C2 (pre side) and the coordinator's decision on qualified names. The
/// rename's own edit of `::zz` edits the name alone: the pre claim needs
/// the whole written range, so it fails closed, counted apart
/// (`verify.strings.qualified_name`). An edit that takes the qualifier
/// with the name (`::zz` to `yy`) has the whole range, but its pre mark is
/// not exactly the name: the literal loses `::`, and the holder is
/// `changed` (no qualified-name count: the claim's range is not a name).
#[test]
fn wp285_c2_a_qualifier_in_the_pre_mark_is_changed() {
    let src = format!("{WP285_ASSERT}int zz();\nvoid check() {{ ASSERT(::zz() == 0); }}\n");
    let fx = Fx::new("wp285-c2-pre-qualifier", &[("a.cpp", &src)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key = fx.pre_key(&o, "zz()");
    let decl = || wp285_rename_declared(&o, "zz()", "yy");
    let qualified = |s: &Shard| {
        s.counters.iter().find(|c| c.name == "verify.strings.qualified_name").map(|c| c.value)
    };
    let name_only =
        wp285_verify(&fx, &o, key, vec![("zz", 0, lit("yy")), ("zz", 1, spelled(0, "yy"))], decl());
    assert_mismatch_changed("pre-qualifier name only", &name_only);
    assert_eq!(qualified(&name_only), Some(1), "{:?}", name_only.counters);
    let wrong = wp285_verify(
        &fx,
        &o,
        key,
        vec![("zz", 0, lit("yy")), ("::zz", 0, spelled(0, "yy"))],
        decl(),
    );
    assert_mismatch_changed("pre-qualifier wrong", &wrong);
    assert_eq!(qualified(&wrong), None, "{:?}", wrong.counters);
}

/// WP-526: the same two edits in a call that depends on a template
/// parameter, with no namespace rule. The rename of the name is accepted in
/// the pattern and the instantiation; the qualified name is refused in both,
/// and both sites are counted.
#[test]
fn wp526_a_qualifier_in_a_dependent_call_is_changed_and_counted() {
    for (tag, call, accepted, sites) in
        [("plain", "zz()", true, None), ("qualified", "::zz()", false, Some(2))]
    {
        let src = format!(
            "int rep(const char *, int);\n#define ONE(x) rep(#x, x)\nint zz();\n\
             template <class T> int hw(T);\n\
             template <class T> int check() {{ return ONE(hw<T>({call})); }}\n\
             int use() {{ return check<int>(); }}\n"
        );
        let fx = Fx::new(&format!("wp526-{tag}"), &[("a.cpp", &src)]);
        let o = fx.observer("a.cpp", &[], 0);
        fx.map_and_publish(&o);
        let key = fx.pre_key(&o, "zz()");
        let edits = vec![("zz", 0, lit("yy")), ("zz", 1, spelled(0, "yy"))];
        let shard = wp285_verify(&fx, &o, key, edits, wp285_rename_declared(&o, "zz()", "yy"));
        if accepted {
            assert_verified_with_strings(tag, &shard);
        } else {
            assert_mismatch_changed(tag, &shard);
        }
        let count = shard.counters.iter().find(|c| c.name == "verify.strings.qualified_name");
        assert_eq!(count.map(|c| c.value), sites, "{tag}: {:?}", shard.counters);
    }
}

#[test]
fn wp285_c2_an_elaborated_keyword_in_the_post_mark_is_changed() {
    let src = format!(
        "{WP285_ASSERT}struct zz {{ int a; }};\nvoid check() {{ ASSERT(sizeof(zz) == 4); }}\n"
    );
    let fx = Fx::new("wp285-c2-post-struct", &[("a.cpp", &src)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key = fx.pre_key(&o, "zz");
    let decl = || wp285_rename_declared(&o, "zz", "yy");
    let right =
        wp285_verify(&fx, &o, key, vec![("zz", 0, lit("yy")), ("zz", 1, spelled(0, "yy"))], decl());
    assert_verified_with_strings("post-struct right", &right);
    let wrong = wp285_verify(
        &fx,
        &o,
        key,
        vec![("zz", 0, lit("yy")), ("zz", 1, spelled(0, "struct yy"))],
        decl(),
    );
    assert_mismatch_changed("post-struct wrong", &wrong);
}

// ===========================================================================
// WP-289: a holder accepted through a string site discharges a failed attempt
// ===========================================================================

/// The stream kit of the `ASSERT_NO_ERROR` shape: a stream class derived from
/// `raw_ostream`, and the template `operator<<(OS &&, const T &)` that is
/// tried with `T = char[N]` for the stringized argument and fails.
const WP289_STREAM: &str = "\
template <bool B, class T> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class T> struct is_reference { static constexpr bool value = false; };
template <class T> struct is_reference<T &> { static constexpr bool value = true; };
struct StringRef { StringRef(const char *); };
struct raw_ostream { raw_ostream &operator<<(StringRef s); };
struct raw_svector_ostream : raw_ostream {};
template <class OS, class T>
typename enable_if<!is_reference<OS>::value, OS &&>::type operator<<(OS &&os, const T &v);
namespace legacy { int f(); }
#define ASSERT_NO_ERROR(x) if (int ec = x) { raw_svector_ostream Message; Message << #x; }
";

/// Under a namespace rule (the migration), `ASSERT_NO_ERROR(legacy::f())`
/// becomes `ASSERT_NO_ERROR(acme::f())`. The template `operator<<` fails
/// with `T = char[12]` before and `char[10]` after: two one-sided attempt
/// keys, held by `check()`, which step 2r accepts through its string site
/// (the literal decays into `StringRef`). The attempts are discharged and
/// the observer verifies (`spec/verify.md` §4 step 3, WP-289). The refused
/// twin adds a template enabled for `N == 10` only: after the rename it is
/// selected, the literal binds to the reference and is no string site,
/// and `check()` is `changed`.
#[test]
fn wp289_assert_no_error_attempt_discharged_under_a_namespace_rule() {
    let edits = || {
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
        ]
    };
    let src = format!("{WP289_STREAM}void check() {{ ASSERT_NO_ERROR(legacy::f()); }}\n");
    let shard = run_apply_pair("wp289-assert-attempt", &src, &["legacy::f()"], edits());
    assert_verified_with_strings("wp289-assert-attempt", &shard);

    let src = format!(
        "{WP289_STREAM}template <class T, int N>
typename enable_if<N == 10, raw_ostream &>::type operator<<(raw_ostream &os, T (&)[N]);
void check() {{ ASSERT_NO_ERROR(legacy::f()); }}\n"
    );
    let shard = run_apply_pair("wp289-assert-bound-selects", &src, &["legacy::f()"], edits());
    assert_mismatch_changed("wp289-assert-bound-selects", &shard);
}
