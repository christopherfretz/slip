//! End-to-end multi-pass M4 integration tests (`spec/edits.md` §8, M4; WP-464):
//! - Map job on a base image (`Job::base_image`, `IMAG`, `SHRD` §51): pass 2
//!   observer sees pass 1's bytes, emits claims carrying the image's overlay
//!   blob ids, and never chains overlays through `ImageObject::base`.
//! - `VerifyTask` rejects jobs carrying `base_image: Some(_)`.
//! - §4.2 downstream stringized-argument (G-str) verification on a two-pass
//!   flat edit set `F(2)`.
//! - Condition 4 readers (`guard::refuses_set`, `count_edit_set_refusals`) on
//!   flat edit sets with settled insertions.
//! - Condition 1 one-pass byte-identical `SHRD` / `EDTS` (no section 51 / no
//!   section 5) and `--assert-flatten-i4` corpus check.

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
mod common;

use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use slip_apply::flatten::{assert_i4, build_flat, flatten, settle_to_flat};
use slip_cli::transform::guard;
use slip_cli::transform::reduce::reduce_round;
use slip_cli::worker::{MapTask, VerifyTask};
use slip_exec::store::{Access, Object, Store};
use slip_exec::worker::{Job, Post, PostImage, Task};
use slip_model::container::Reader;
use slip_model::declared::Declared;
use slip_model::edits::{Piece, Side, TokenRange, tiers};
use slip_model::editset::{
    Edit, EditProvenance, EditSet, FlatSet, InsertEdit, SetInsertions, SetState,
};
use slip_model::image::ImageObject;
use slip_model::overlay::Overlay;
use slip_model::transform::{Ownership, Rename, TargetKind, Transform, TransformKind};
use slip_model::verdict::VerdictKind;
use slip_model::{
    Command, Configuration, Digest, FileRef, Language, Observer, Origin, Phase, Plan, Shard, Status,
};
use slip_refactor::relocate::harness::count_edit_set_refusals;

fn bytes(p: &Path) -> Vec<u8> {
    p.as_os_str().as_bytes().to_vec()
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

struct MiniTree {
    _base: case_scratch::Scratch,
    subject: PathBuf,
    store: Store,
    plan: Plan,
    plan_id: Digest,
}

impl MiniTree {
    fn new(tag: &str, files: &[(&str, &str)], mains: &[&str]) -> Self {
        let scratch =
            case_scratch::Scratch::from_root(common::work_root, &format!("wp464-{tag}")).unwrap();
        let base = scratch.canonicalized().unwrap();
        let subject = base.join("s");
        std::fs::create_dir_all(&subject).unwrap();
        for (rel, text) in files {
            std::fs::write(subject.join(rel), text).unwrap();
        }
        let store = Store::open(&base.join("store"), Access::Shared).unwrap();
        let mut observers: Vec<Observer> =
            mains.iter().enumerate().map(|(i, m)| observer_of(&subject, m, i as u64)).collect();
        observers.sort_by_key(|o| o.id);
        let plan = Plan {
            closed_world: false,
            tool_slip: "s".into(),
            tool_kiln: "k".into(),
            configurations: vec![Configuration {
                name: "default".into(),
                database: FileRef {
                    path: b"/cdb.json".to_vec(),
                    size: 1,
                    content: Digest([1; 32]),
                },
            }],
            observers,
            excluded: Vec::new(),
        };
        let plan_id = store.publish_plan(&plan.to_bytes()).unwrap();
        Self { _base: base, subject, store, plan, plan_id }
    }

    fn path(&self, rel: &str) -> Vec<u8> {
        bytes(&self.subject.join(rel))
    }

    fn ownership(&self) -> Ownership {
        Ownership { owned: vec![bytes(&self.subject)], readonly: Vec::new(), rebuilt: Vec::new() }
    }

    fn publish_rename(&self, from: &str, to: &str) -> (Transform, Digest) {
        let t = Transform {
            kind: TransformKind::Rename,
            ownership: self.ownership(),
            indivisible: true,
            rename: Some(Rename {
                target: vec![from.as_bytes().to_vec()],
                kind: TargetKind::Any,
                new_name: to.as_bytes().to_vec(),
                dependent: slip_model::transform::Dependent::default(),
            }),
            script: None,
        };
        let id = self.store.publish_object(Object::Transform, &t.to_bytes()).unwrap();
        (t, id)
    }

    fn map_job(
        &self,
        o: &Observer,
        round: u64,
        transform: Option<Digest>,
        base_image: Option<Digest>,
    ) -> Result<Shard, String> {
        let job = Job {
            store: bytes(self.store.root()),
            plan: self.plan_id,
            phase: Phase::Map,
            round,
            observer: o.clone(),
            transform,
            post: None,
            files: None,
            base_image,
            execution: 0,
        };
        let shard = MapTask::new().run(&job)?;
        shard.validate().unwrap();
        Ok(shard)
    }

    fn map_and_reduce(
        &self,
        round: u64,
        from: &str,
        to: &str,
        base_image: Option<Digest>,
    ) -> (EditSet, Digest, Declared, Digest) {
        let (t, t_id) = self.publish_rename(from, to);
        for o in &self.plan.observers {
            let shard = self.map_job(o, round, Some(t_id), base_image).unwrap();
            assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
            assert_eq!(shard.base_image, base_image);
            self.store
                .publish_shard(&self.plan_id, Phase::Map, round, &o.id, &shard.to_bytes())
                .unwrap();
        }
        let selected: Vec<usize> = (0..self.plan.observers.len()).collect();
        let (set_id, set, declared) =
            reduce_round(&self.store, self.plan_id, &self.plan, round, &selected, (t_id, &t), 1)
                .unwrap();
        assert_eq!(set.state, SetState::Accepted, "{set:?}");
        let (decl_id, decl) = declared.expect("accepted set has declared changes");
        (set, set_id, decl, decl_id)
    }

    fn publish_flat_image(
        &self,
        pass: u64,
        flat: &EditSet,
        declared_id: Digest,
        base: Option<Digest>,
    ) -> (Digest, Digest, Overlay) {
        let flat_id = self.store.publish_object(Object::EditSet, &flat.to_bytes()).unwrap();
        let built = slip_apply::build(flat, flat_id, &Disk).unwrap();
        for (_, blob) in &built.blobs {
            self.store.publish_blob(blob).unwrap();
        }
        let ovly_id =
            self.store.publish_object(Object::Overlay, &built.overlay.to_bytes()).unwrap();
        let img = ImageObject {
            plan: self.plan_id,
            pass,
            flat: flat_id,
            overlay: ovly_id,
            base,
            declared: declared_id,
            residue: Vec::new(),
        };
        let img_id = self.store.publish_object(Object::Image, &img.to_bytes()).unwrap();
        (img_id, ovly_id, built.overlay)
    }
}

fn observer_of(subject: &Path, main: &str, entry: u64) -> Observer {
    let path = bytes(&subject.join(main));
    let command = Command {
        directory: bytes(subject),
        argv: vec![b"c++".to_vec(), b"-std=c++20".to_vec(), path.clone()],
        env: Vec::new(),
    };
    Observer {
        id: command.observer_id(),
        command,
        language: Language::Cxx,
        main: FileRef { path, size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry }],
    }
}

/// Built-in rename requests each describe just one name. Keep the
/// independent requests as a negative control. For the downstream test
/// model one two-step transformation with exactly those physical writes.
/// Verify I4 against the original inputs, including their spelling tags.
fn compose_rename_writes(first: &EditSet, second: &EditSet) -> EditSet {
    let base = settle_to_flat(first, 1, &Disk).unwrap();
    assert_ne!(first.transform, second.transform);
    assert!(matches!(flatten(&base, second, 2, &Disk), Err(slip_apply::ApplyError::Invalid(_))));
    let mut steps = first.transform.0.to_vec();
    steps.extend_from_slice(&second.transform.0);
    let transform = slip_model::hash::tagged_digest("slip.test.two-renames", &steps);
    let writes = |step: &EditSet| {
        let mut input = EditSet::original_image(step.plan, transform);
        input.flat = None;
        input.round = step.round;
        input.basis = step.basis;
        input.files.clone_from(&step.files);
        input.edits.clone_from(&step.edits);
        input.insertions.edits.clone_from(&step.insertions.edits);
        input.validate().unwrap();
        input
    };
    let composed = flatten(&writes(first), &writes(second), 2, &Disk).unwrap();
    assert_i4(&base, second, &composed, &Disk).unwrap();
    composed
}

// ---------------------------------------------------------------------------
// 1. Map job on base image + no overlay chaining + VerifyTask refuses base_image

#[test]
fn m4_map_job_on_base_image_sees_pass1_bytes_without_chaining() {
    let tree = MiniTree::new(
        "map-base-image",
        &[("h.h", "int f();\n"), ("a.cpp", "#include \"h.h\"\nint run() { return f(); }\n")],
        &["a.cpp"],
    );

    // Pass 1: rename `f` -> `mid_fn` against T(0) (base_image = None).
    let (es1, _, _, decl1_id) = tree.map_and_reduce(1, "f", "mid_fn", None);
    assert!(es1.flat.is_none(), "reduce never emits a flat EditSet");
    let f1 = settle_to_flat(&es1, 1, &Disk).unwrap();
    let (img1_id, _, ovly1) = tree.publish_flat_image(1, &f1, decl1_id, None);

    // Pass 2: map observer on `base_image: Some(img1_id)` renaming `mid_fn` -> `final_fn`.
    // Disk STILL has `f` — only the overlay in `img1` has `mid_fn`!
    let (t2, t2_id) = tree.publish_rename("mid_fn", "final_fn");
    let obs = &tree.plan.observers[0];
    let shard2 = tree.map_job(obs, 2, Some(t2_id), Some(img1_id)).unwrap();
    assert_eq!(shard2.outcome.status, Status::Ok, "{:?}", shard2.outcome);
    assert_eq!(shard2.base_image, Some(img1_id));
    // Verify shard2's edit files carry img1's overlay post-image blob ids (NOT T(0) disk ids!).
    let edits2 = shard2.edits.as_ref().expect("map shard has edits");
    assert!(!edits2.claims.is_empty(), "pass 2 observer must see mid_fn and emit claims");
    for ov_f in &ovly1.files {
        let claimed_file = edits2
            .files
            .iter()
            .find(|f| f.path == ov_f.path)
            .expect("overlaid file present in pass 2 shard");
        assert_eq!(
            (claimed_file.size, claimed_file.content),
            (ov_f.post.size, ov_f.post.content),
            "pass 2 claims must carry img1's overlay blob ids, not T(0)"
        );
    }

    // Reduce pass 2, flatten F(2) = flatten(F(1), ES(2)), and verify I4!
    tree.store.publish_shard(&tree.plan_id, Phase::Map, 2, &obs.id, &shard2.to_bytes()).unwrap();
    let (_, es2, decl2) =
        reduce_round(&tree.store, tree.plan_id, &tree.plan, 2, &[0], (t2_id, &t2), 1).unwrap();
    let (decl2_id, _) = decl2.unwrap();
    let f2 = compose_rename_writes(&es1, &es2);

    // Pass 3 NO-CHAINING PROOF: publish IMAG(2) whose `base` points to a
    // non-existent digest (`Digest([0xde; 32])` NOT in the store!). A pass-3
    // map job on `img2_id` MUST succeed by reading ONLY `img2.overlay`, never
    // consulting `img2.base`.
    let missing_base = Digest([0xde; 32]);
    let (img2_id, _, _) = tree.publish_flat_image(2, &f2, decl2_id, Some(missing_base));
    let (_, t3_id) = tree.publish_rename("final_fn", "done_fn");
    let shard3 = tree.map_job(obs, 3, Some(t3_id), Some(img2_id)).unwrap();
    assert_eq!(shard3.outcome.status, Status::Ok, "{:?}", shard3.outcome);
    assert_eq!(shard3.base_image, Some(img2_id));
    assert!(
        !shard3.edits.as_ref().unwrap().claims.is_empty(),
        "pass 3 must see final_fn from img2's single overlay without ever reading img2.base"
    );

    // VerifyTask refuses any job carrying `base_image: Some(_)`.
    let bad_verify_job = Job {
        store: bytes(tree.store.root()),
        plan: tree.plan_id,
        phase: Phase::Verify,
        round: 2,
        observer: obs.clone(),
        transform: None,
        post: Some(Post { pre: 1, declared: decl1_id, image: PostImage::Overlay(img1_id) }),
        files: None,
        base_image: Some(img1_id),
        execution: 0,
    };
    let err = VerifyTask::new(64, 16).run(&bad_verify_job).unwrap_err();
    assert!(err.contains("base image"), "expected base_image refusal, got: {err}");
}

// ---------------------------------------------------------------------------
// 2. §4.2 downstream: stringized-argument (G-str) acceptance on two-pass F(2)

#[test]
fn m4_downstream_stringized_argument_acceptance_on_two_pass_flat_set() {
    let tree = MiniTree::new(
        "gstr-two-pass",
        &[(
            "m.cpp",
            "void check(bool, const char *);\n\
             #define CHECK(e) check((e), #e)\n\
             const int k = 2;\n\
             int f(int x) { return x + 1; }\n\
             void t() { CHECK(f(k)==3); }\n",
        )],
        &["m.cpp"],
    );
    let obs = &tree.plan.observers[0];

    // Pass 1: rename `f` -> `renamed_f` (and publish pre-map shard at round 1).
    let (es1, _, decl1, decl1_id) = tree.map_and_reduce(1, "f", "renamed_f", None);
    let f1 = settle_to_flat(&es1, 1, &Disk).unwrap();
    let (img1_id, _, _) = tree.publish_flat_image(1, &f1, decl1_id, None);

    // Pass 2: rename `k` -> `renamed_k` on `base_image: Some(img1_id)` — BOTH
    // pass 1 and pass 2 edit tokens inside the stringized `CHECK(f(k)==3)` arg!
    let (es2, _, decl2, _) = tree.map_and_reduce(2, "k", "renamed_k", Some(img1_id));
    let f2 = compose_rename_writes(&es1, &es2);

    // Combine Declared rules from pass 1 and pass 2 (both are renames in T(0) -> T(2)).
    let mut rules = decl1.rules().rules().to_vec();
    for r in decl2.rules().rules() {
        if !rules.contains(r) {
            rules.push(r.clone());
        }
    }
    rules.sort();
    let combined_decl = Declared::new(rules, Vec::new(), Vec::new(), Vec::new())
        .unwrap()
        .with_files(decl1.files().cloned());
    let combined_decl_id = tree.store.publish_declared(&combined_decl.to_bytes()).unwrap();

    // Build OVLY directly from F(2) over T(0), publish, and run VerifyTask!
    let (_, ovly2_id, _) = tree.publish_flat_image(2, &f2, combined_decl_id, Some(img1_id));
    let verify_job = Job {
        store: bytes(tree.store.root()),
        plan: tree.plan_id,
        phase: Phase::Verify,
        round: 2,
        observer: obs.clone(),
        transform: None,
        post: Some(Post {
            pre: 1,
            declared: combined_decl_id,
            image: PostImage::Overlay(ovly2_id),
        }),
        files: None,
        base_image: None,
        execution: 0,
    };
    let v_shard = VerifyTask::new(64, 16).run(&verify_job).unwrap();
    v_shard.validate().unwrap();
    assert_eq!(v_shard.outcome.status, Status::Ok, "{:?}", v_shard.outcome);
    let verdict = v_shard.verdict.as_ref().expect("verify shard carries verdict");
    assert_eq!(
        verdict.kind,
        VerdictKind::Verified,
        "G-str must accept two-pass flat overlay spans unchanged; verdict={verdict:?}"
    );
    assert!(
        v_shard.counters.iter().any(|c| c.name == "verify.relaxed.strings" && c.value == 1),
        "expected G-str strings relaxation; counters={:?}",
        v_shard.counters
    );
    assert!(
        v_shard.counters.iter().any(|c| c.name == "verify.relaxed.accepted" && c.value == 1),
        "expected G-str relaxed acceptance; counters={:?}",
        v_shard.counters
    );
    assert!(
        v_shard.counters.iter().any(|c| c.name == "verify.spelling.holds" && c.value == 2),
        "expected both pass-1 and pass-2 spelling obligations to hold; counters={:?}",
        v_shard.counters
    );
}

// ---------------------------------------------------------------------------
// 3. Condition 4: flat insertion readers (`guard::refuses_set`, refusal counts)

fn check_carried_count(set: &EditSet) {
    // A second destination carries the very same insertion.
    let mut carried = set.clone();
    let mut destination = carried.edits[0].clone();
    destination.lo = 4;
    destination.hi = 5;
    carried.edits.push(destination);
    let provenance = &mut carried.flat.as_mut().unwrap().provenance;
    provenance.push(provenance[0].clone());
    assert_eq!(carried.insertion_count(), 1);
    assert_eq!(count_edit_set_refusals(&carried).wraps, 1);
}

#[test]
fn m4_cond4_flat_insertions_readers_guard_and_counts() {
    let tree = MiniTree::new("cond4-readers", &[("a.cpp", "int f() { return 0; }\n")], &["a.cpp"]);
    // Give the plan a `-fmodules` flag so guard G1 triggers iff the set has insertions.
    let mut mod_plan = tree.plan.clone();
    mod_plan.observers[0].command.argv.push(b"-fmodules".to_vec());

    let path = tree.path("a.cpp");
    let raw = std::fs::read(tree.subject.join("a.cpp")).unwrap();
    let fref =
        FileRef { path, size: raw.len() as u64, content: slip_model::hash::content_digest(&raw) };

    // Build a flat set with a settled insertion (insertions.edits is EMPTY,
    // provenance records the insertion!).
    let ie = InsertEdit {
        file: 0,
        at: 0,
        side: Side::Before,
        rank: 0,
        token: TokenRange { lo: 0, hi: 3 },
        pieces: vec![Piece::Literal(b"using t = int;".to_vec())],
        subjects: vec![Digest([0x10; 32])],
        tiers: tiers::T0,
        macro_site: None,
        notes: Vec::new(),
        observers: 1,
        votes: 1,
        first: vec![tree.plan.observers[0].id],
    };
    let prov = EditProvenance::from_insert_edit(1, 0, &ie, true);
    let flat_with_ins = EditSet {
        scheme: slip_model::edits::SCHEME,
        plan: tree.plan_id,
        round: 1,
        transform: Digest([2; 32]),
        basis: Digest([3; 32]),
        state: SetState::Accepted,
        files: vec![fref.clone()],
        subjects: Vec::new(),
        rules: Vec::new(),
        edits: vec![Edit {
            file: 0,
            lo: 0,
            hi: 0,
            pieces: vec![Piece::Literal(b"using t = int; ".to_vec())],
            subjects: prov.subjects.clone(),
            tiers: prov.tiers,
            macro_site: None,
            notes: Vec::new(),
            observers: 1,
            votes: 1,
            first: vec![tree.plan.observers[0].id],
        }],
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
        flat: Some(FlatSet { cancelled: Vec::new(), provenance: vec![prov] }),
    };
    assert!(flat_with_ins.insertions.edits.is_empty());
    assert!(flat_with_ins.has_insertions());
    assert_eq!(flat_with_ins.insertion_count(), 1);
    assert!(
        guard::refuses_set(&mod_plan, &flat_with_ins).is_some(),
        "guard G1 must see settled insertions in flat provenance"
    );
    let counts = count_edit_set_refusals(&flat_with_ins);
    assert_eq!(counts.wraps, 1);
    check_carried_count(&flat_with_ins);

    // Control: flat set with ONLY a replace edit -> guard G1 does NOT refuse,
    // wraps count is 0.
    let rep = Edit {
        file: 0,
        lo: 4,
        hi: 5,
        pieces: vec![Piece::Literal(b"g".to_vec())],
        subjects: vec![Digest([0x10; 32])],
        tiers: tiers::T0,
        macro_site: None,
        notes: Vec::new(),
        observers: 1,
        votes: 1,
        first: vec![tree.plan.observers[0].id],
    };
    let mut flat_no_ins = flat_with_ins;
    flat_no_ins.flat = Some(FlatSet {
        cancelled: Vec::new(),
        provenance: vec![EditProvenance::from_edit(1, 0, &rep)],
    });
    flat_no_ins.edits = vec![rep];
    assert!(!flat_no_ins.has_insertions());
    assert!(guard::refuses_set(&mod_plan, &flat_no_ins).is_none());
    assert_eq!(count_edit_set_refusals(&flat_no_ins).wraps, 0);
}

// ---------------------------------------------------------------------------
// 4. Condition 1: one-pass SHRD/EDTS omit M4 sections & I4 holds on real run

#[test]
fn m4_cond1_one_pass_run_omits_m4_sections_and_matches_flat_build() {
    let tree = MiniTree::new(
        "cond1-one-pass",
        &[("a.cpp", "int foo() { return 1; }\nint bar() { return foo(); }\n")],
        &["a.cpp"],
    );
    let (es1, es1_id, _, _) = tree.map_and_reduce(1, "foo", "baz", None);
    let obs = &tree.plan.observers[0];
    let shard_bytes =
        tree.store.read_shard(&tree.plan_id, Phase::Map, 1, &obs.id).unwrap().unwrap();
    assert!(
        Reader::open(&shard_bytes, *b"SHRD", 2).unwrap().section(51).is_none(),
        "one-pass map shard must omit SHRD section 51"
    );
    let edts_bytes = es1.to_bytes();
    assert!(
        Reader::open(&edts_bytes, *b"EDTS", 6).unwrap().section(5).is_none(),
        "one-pass edit set must omit EDTS section 5"
    );
    // Settling es1 into a flat set produces byte-identical overlay blobs.
    let built_raw = slip_apply::build(&es1, es1_id, &Disk).unwrap();
    let flat = settle_to_flat(&es1, 1, &Disk).unwrap();
    let built_flat = build_flat(&flat, &Disk).unwrap();
    assert_eq!(built_raw.blobs, built_flat.blobs);
}

#[test]
fn m4_map_refuses_image_stored_under_wrong_id() {
    let tree = MiniTree::new("wrong-id", &[("a.cpp", "int f() { return 0; }\n")], &["a.cpp"]);
    let (set, _, _, declared) = tree.map_and_reduce(1, "f", "mid_fn", None);
    let flat = settle_to_flat(&set, 1, &Disk).unwrap();
    let (actual, _, _) = tree.publish_flat_image(1, &flat, declared, None);
    let wrong = Digest([0x73; 32]);
    let path = tree.store.object_path(Object::Image, &wrong);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::copy(tree.store.object_path(Object::Image, &actual), path).unwrap();
    let err = tree.map_job(&tree.plan.observers[0], 2, None, Some(wrong)).unwrap_err();
    assert!(err.contains(&format!("has the content id {actual}, not {wrong}")), "{err}");
}
