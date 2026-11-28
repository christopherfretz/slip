//! Multi-observer stance tests (`spec/api.md` §7.8, `spec/edits.md` §4.2, §4.8,
//! §5.4, §5.5; WP-183): runs real C++26 transforms over two real observers
//! (`slip_kiln::tree::Tree` + `KilnSubject`), converts each `RunOutput` via
//! [`RunOutput::to_edits`] into a map shard, and reduces them with
//! `slip_reduce::reduce`.
//!
//! These cases will move to `tests/transform/stance/` once WP-092 lands.

#![forbid(unsafe_code)]

mod common;

use std::path::{Path, PathBuf};

use slip_kiln::ParseOptions;
use slip_kiln::session::Cancel;
use slip_kiln::tree::Tree;
use slip_model::edits::Reason;
use slip_model::editset::{Cause, EditSet, SetState};
use slip_model::transform::{Ownership, Script, Transform, TransformKind};
use slip_model::{Digest, FileRef, Shard};
use slip_reduce::{Options as ReduceOptions, Shards, reduce};
use slip_script::driver::{self, Budgets, Outcome};
use slip_script::kiln_subject::KilnSubject;
use slip_script::output::RunOutput;

fn resource_dir() -> PathBuf {
    std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resource"))
        .expect("resource directory")
}

struct VecShards(Vec<(Digest, Vec<u8>)>);

impl Shards for VecShards {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.0[index].1.clone()))
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.0[index].0
    }
}

fn run_one_observer(
    tree: &Tree,
    resource: &Path,
    transform_path: &Path,
    main: &str,
    args: &[&str],
) -> (Digest, Shard, RunOutput) {
    let owned = |_: &[u8]| true;
    let obs = tree.observer(main, "c++20", args);
    let mut opts = ParseOptions::default();
    opts.written = true;
    let (shard, out) = tree
        .parse(&obs, &opts, |unit| {
            let subject = KilnSubject::new(unit, &owned).expect("KilnSubject");
            subject
                .with_keys(|sub| {
                    std::thread::scope(|s| {
                        std::thread::Builder::new()
                            .name("stance-run".to_owned())
                            .stack_size(driver::STACK + (1 << 20))
                            .spawn_scoped(s, || {
                                driver::with_transform(
                                    resource,
                                    &[],
                                    transform_path,
                                    driver::STACK,
                                    |loaded| {
                                        let mut loaded = loaded.expect("compile transform");
                                        let tid = loaded.id();
                                        let (outcome, _) = loaded
                                            .run(sub, Budgets::default(), &Cancel::new())
                                            .expect("run succeeded");
                                        (tid, outcome)
                                    },
                                )
                            })
                            .expect("spawn thread")
                            .join()
                            .expect("join thread")
                    })
                })
                .value
        })
        .expect("parse observer");
    let (tid, outcome) = out.expect("observer ok");
    let run_out = match outcome {
        Outcome::Completed(ro) => ro,
        Outcome::Failed(f) => {
            panic!("transform failed on {main} ({args:?}): {} — {}", f.kind, f.message)
        }
    };
    (tid, shard, run_out)
}

/// Runs `transform_src` over each `(main_file, extra_args)` observer of
/// `files`, turns every `RunOutput` into a validated map shard via
/// `RunOutput::to_edits`, and runs `slip_reduce`.
fn run_and_reduce(
    name: &str,
    transform_src: &str,
    files: &[(&str, &[u8])],
    observers: &[(&str, &[&str])],
) -> (PathBuf, EditSet) {
    let base = common::work_root();
    let mut tree_files: Vec<(&str, &[u8])> = files.to_vec();
    tree_files.push(("transform.cpp", transform_src.as_bytes()));
    let tree = Tree::new(&base, name, &tree_files).expect("create tree");
    let root = tree.root().to_path_buf();
    let transform_path = root.join("transform.cpp");
    let resource = resource_dir();

    let mut transform_id: Option<Digest> = None;
    let mut outputs: Vec<(Shard, RunOutput)> = Vec::new();
    for &(main, args) in observers {
        let (tid, shard, run_out) = run_one_observer(&tree, &resource, &transform_path, main, args);
        if let Some(prev) = transform_id {
            assert_eq!(prev, tid, "same transform id across observers");
        } else {
            transform_id = Some(tid);
        }
        outputs.push((shard, run_out));
    }
    let transform_id = transform_id.expect("at least one observer");

    let request = Transform {
        kind: TransformKind::Script,
        ownership: Ownership {
            owned: vec![root.to_string_lossy().as_bytes().to_vec()],
            readonly: Vec::new(),
            rebuilt: Vec::new(),
        },
        indivisible: false,
        rename: None,
        script: Some(Script {
            id: transform_id,
            file: transform_path.to_string_lossy().as_bytes().to_vec(),
            options: Vec::new(),
            steps: Budgets::default().steps,
            bytes: Budgets::default().bytes,
            depth: u64::from(Budgets::default().depth),
        }),
    };
    let request_bytes = request.to_bytes();
    let request_id =
        slip_model::container::Reader::open(&request_bytes, *b"TRFM", Transform::VERSION)
            .expect("open request")
            .content_id();

    let mut encoded_shards = Vec::new();
    for (mut shard, run_out) in outputs {
        let edits = run_out.to_edits(request_id);
        shard.edits = Some(edits);
        shard.validate().expect("shard with edits is valid");
        let bytes = shard.to_bytes();
        encoded_shards.push((shard.observer, bytes));
    }

    let scratch = base.join(format!("reduce-scratch-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).expect("scratch dir");
    let reduced = reduce(
        &request,
        request_id,
        Digest([42; 32]),
        1,
        &VecShards(encoded_shards),
        &ReduceOptions::new(scratch.clone()),
    )
    .expect("reduce succeeded");
    let _ = std::fs::remove_dir_all(&scratch);
    (root, reduced.edits)
}

fn file_of(set: &EditSet, idx: u64) -> &FileRef {
    &set.files[idx as usize]
}

/// `stance-keep-objects` (WP-183): Observer A calls `keep` on `arg` of `f(1)`
/// and `keep` on `f(3)`; Observer B puts `replace(f(1))` and `replace(f(2))`
/// in one group and also calls identical `keep` on `f(3)`.
///
/// Expected: `f(1)` is `contested` with `other` naming the kept argument range,
/// `f(2)` is `with_group` with `other` naming `f(1)`, the two identical `keep`s
/// on `f(3)` collapse to one `kept` entry, and the set is `refused` with no
/// edits applied.
#[test]
fn stance_keep_objects() {
    let header = b"void f(int x);\ninline void g() { f(1); f(2); f(3); }\n";
    let a_cpp = b"#define OBS_A 1\n#include \"h.h\"\n";
    let b_cpp = b"#define OBS_B 1\n#include \"h.h\"\n";
    let transform = r#"
#include <slip/meta.h>
using namespace slip;
consteval void transform() {
  auto calls = calls_to(lookup("f")[0]);
  // Both observers keep f(3) -> identical keeps collapse cleanly.
  keep(calls[2], "always keep third");
  if (!lookup("tag_a").empty()) {
    // Observer A keeps the argument inside f(1).
    keep(arguments_as_written(calls[0])[0], "arg must stay");
  }
  if (!lookup("tag_b").empty()) {
    // Observer B replaces f(1) and f(2) in one atomic group.
    group grp = new_group();
    replace(extent_of(calls[0]), text("f(10)"), {.atomic = grp});
    replace(extent_of(calls[1]), text("f(20)"), {.atomic = grp});
  }
}
"#;
    let a_tu = [b"int tag_a;\n".as_slice(), a_cpp].concat();
    let b_tu = [b"int tag_b;\n".as_slice(), b_cpp].concat();
    let (_, set) = run_and_reduce(
        "stance_keep_objects",
        transform,
        &[("h.h", header), ("a.cpp", &a_tu), ("b.cpp", &b_tu)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );

    assert_eq!(set.state, SetState::Refused);
    assert!(set.edits.is_empty());
    // Both `f(1)`'s argument and `f(3)` are kept (identical `keep` on `f(3)` collapsed to 1).
    assert_eq!(set.kept.len(), 2, "kept: {:?}", set.kept);

    let contested = set
        .refusals
        .iter()
        .find(|r| r.cause == Cause::Contested)
        .expect("contested refusal for f(1)");
    assert_eq!(contested.observers, 1, "observer A kept the arg");
    let other = contested.other.expect("contested names the overlapping keep range");
    assert_eq!(
        &header[contested.lo as usize..contested.hi as usize],
        b"f(1)",
        "contested site is f(1)"
    );
    assert_eq!(&header[other.lo as usize..other.hi as usize], b"1", "other range is arg `1`");

    let with_group = set
        .refusals
        .iter()
        .find(|r| r.cause == Cause::WithGroup)
        .expect("with_group refusal for f(2)");
    assert_eq!(&header[with_group.lo as usize..with_group.hi as usize], b"f(2)");
    let wg_other = with_group.other.expect("with_group names f(1)");
    assert_eq!((wg_other.lo, wg_other.hi), (contested.lo, contested.hi));
}

/// `stance-refuse-fails-group` (WP-183, ruling (a)): Observer A puts
/// `replace(x)` and `replace(y)` in one atomic group; Observer B calls
/// `refuse(x)`. Then `x` is `site_refused` (`Reason::Transform`) and `y` is
/// `with_group` in every view, with the `review` report carrying `why`.
#[test]
fn stance_refuse_fails_group() {
    let header = b"void f(int x);\ninline void g() { f(1); f(2); }\n";
    let a_cpp = b"int tag_a;\n#include \"h.h\"\n";
    let b_cpp = b"int tag_b;\n#include \"h.h\"\n";
    let transform = r#"
#include <slip/meta.h>
using namespace slip;
consteval void transform() {
  auto calls = calls_to(lookup("f")[0]);
  if (!lookup("tag_a").empty()) {
    group grp = new_group();
    replace(extent_of(calls[0]), text("f(10)"), {.atomic = grp});
    replace(extent_of(calls[1]), text("f(20)"), {.atomic = grp});
  }
  if (!lookup("tag_b").empty()) {
    refuse(calls[0], "cannot handle x in observer B");
  }
}
"#;
    let (_, set) = run_and_reduce(
        "stance_refuse_fails_group",
        transform,
        &[("h.h", header), ("a.cpp", a_cpp), ("b.cpp", b_cpp)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );

    assert_eq!(set.state, SetState::Refused);
    assert!(set.edits.is_empty());

    let refused =
        set.refusals.iter().find(|r| r.cause == Cause::SiteRefused).expect("site_refused for x");
    assert_eq!(refused.reason, Reason::Transform);
    assert_eq!(&header[refused.lo as usize..refused.hi as usize], b"f(1)");

    let with_group =
        set.refusals.iter().find(|r| r.cause == Cause::WithGroup).expect("with_group for y");
    assert_eq!(&header[with_group.lo as usize..with_group.hi as usize], b"f(2)");
    let wg_other = with_group.other.expect("with_group names refused x");
    assert_eq!((wg_other.lo, wg_other.hi), (refused.lo, refused.hi));

    assert_eq!(set.reports.len(), 1);
    assert_eq!(set.reports[0].report.severity, slip_model::edits::Severity::Review);
    assert_eq!(set.reports[0].report.message, b"cannot handle x in observer B");
    assert!(!set.reports[0].report.attached);
}

/// Ruling (a) + §5.4: `keep` + `refuse` at one site makes that site
/// `site_refused`, while the `keep` range still contests overlapping edits of
/// other ranges!
#[test]
fn stance_keep_and_refuse_same_site() {
    let header = b"void f(int x);\ninline void g() { f(1); }\n";
    let a_cpp = b"int tag_a;\n#include \"h.h\"\n";
    let b_cpp = b"int tag_b;\n#include \"h.h\"\n";
    let transform = r#"
#include <slip/meta.h>
using namespace slip;
consteval void transform() {
  auto call = calls_to(lookup("f")[0])[0];
  if (!lookup("tag_a").empty()) {
    keep(call, "keep whole call");
    refuse(call, "refuse whole call");
  }
  if (!lookup("tag_b").empty()) {
    replace(extent_of(call), text("f(2)"));
    replace(extent_of(arguments_as_written(call)[0]), text("9"));
  }
}
"#;
    let (_, set) = run_and_reduce(
        "stance_keep_and_refuse_same_site",
        transform,
        &[("h.h", header), ("a.cpp", a_cpp), ("b.cpp", b_cpp)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );

    assert_eq!(set.state, SetState::Refused);
    assert!(set.edits.is_empty());

    let site_ref =
        set.refusals.iter().find(|r| r.cause == Cause::SiteRefused).expect("call is site_refused");
    assert_eq!(site_ref.reason, Reason::Transform);
    assert_eq!(&header[site_ref.lo as usize..site_ref.hi as usize], b"f(1)");

    let contested = set
        .refusals
        .iter()
        .find(|r| r.cause == Cause::Contested)
        .expect("overlapping arg is contested by keep");
    assert_eq!(&header[contested.lo as usize..contested.hi as usize], b"1");
    let other = contested.other.expect("contested names the kept call");
    assert_eq!((other.lo, other.hi), (site_ref.lo, site_ref.hi));
}

/// Ruling (c) + §5.5: a `refuse` on a node with null extent and no clean
/// invocation falls back to `[0, 0)` of the main file, which is a refusal of
/// no site and refuses the edit set as a whole (fail-closed), even when
/// another observer has a live edit and `indivisible == false`.
#[test]
fn stance_refuse_macro_body_zero_range_fails_set() {
    let header = b"void f(int x);\ninline void g() { f(1); }\n";
    let a_cpp = b"int tag_a;\n#include \"h.h\"\n";
    let b_cpp = b"int tag_b;\n#include \"h.h\"\nvoid h() {\n  f(2\n#ifdef UNSET\n    + 3\n#endif\n  );\n}\n";
    let transform = r#"
#include <slip/meta.h>
using namespace slip;
consteval void transform() {
  auto calls = calls_to(lookup("f")[0]);
  if (!lookup("tag_a").empty()) {
    replace(extent_of(calls[0]), text("f(10)"));
  }
  if (!lookup("tag_b").empty()) {
    // calls[1] is the directive-spanning call in b.cpp: null extent, no macro invocation.
    refuse(calls[1], "directive call cannot be located");
  }
}
"#;
    let (_, set) = run_and_reduce(
        "stance_refuse_zero_range",
        transform,
        &[("h.h", header), ("a.cpp", a_cpp), ("b.cpp", b_cpp)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );

    assert_eq!(set.state, SetState::Refused, "zero-range refusal must fail the whole set");
    assert!(set.edits.is_empty(), "no edit may survive a [0, 0) refusal");

    let zero = set
        .refusals
        .iter()
        .find(|r| r.cause == Cause::SiteRefused && r.lo == 0 && r.hi == 0)
        .expect("zero-range site_refused");
    assert_eq!(zero.reason, Reason::Transform);
    assert!(
        file_of(&set, zero.file.unwrap()).path.ends_with(b"/b.cpp"),
        "fallback is main file b.cpp"
    );
    assert!(zero.macro_site.is_none());

    assert_eq!(set.reports.len(), 1);
    assert!(set.reports[0].report.attached);
    assert_eq!(set.reports[0].report.message, b"directive call cannot be located");
}

/// Ruling (c): `keep` on a node inside a macro body lands on the outermost
/// invocation's whole file range (`WRAP(a)`, tier 1, `macro = WRAP`), which
/// conservatively blocks an edit of an argument (`a`) inside `WRAP(a)` from
/// another observer!
#[test]
fn stance_keep_macro_invocation_blocks_arg_edit() {
    let header =
        b"#define WRAP(x) (1 + f(x))\nint f(int x);\ninline int g(int a) { return WRAP(a); }\n";
    let a_cpp = b"int tag_a;\n#include \"h.h\"\n";
    let b_cpp = b"int tag_b;\n#include \"h.h\"\n";
    let transform = r#"
#include <slip/meta.h>
using namespace slip;
consteval void transform() {
  auto call = calls_to(lookup("f")[0])[0];
  if (!lookup("tag_a").empty()) {
    // Macro body call has null extent -> keep lands on whole invocation WRAP(a).
    keep(call, "protect call inside WRAP");
  }
  if (!lookup("tag_b").empty()) {
    // Argument `a` has tier-1 range inside WRAP(a).
    auto arg = arguments_as_written(call)[0];
    replace(extent_of(arg), text("a + 1"));
  }
}
"#;
    let (_, set) = run_and_reduce(
        "stance_keep_macro_blocks_arg",
        transform,
        &[("h.h", header), ("a.cpp", a_cpp), ("b.cpp", b_cpp)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );

    assert_eq!(set.state, SetState::Refused);
    assert!(set.edits.is_empty());

    let contested = set
        .refusals
        .iter()
        .find(|r| r.cause == Cause::Contested)
        .expect("arg edit is contested by keep on WRAP(a)");
    assert_eq!(&header[contested.lo as usize..contested.hi as usize], b"a");
    let other = contested.other.expect("other names WRAP(a)");
    assert_eq!(&header[other.lo as usize..other.hi as usize], b"WRAP(a)");
}
