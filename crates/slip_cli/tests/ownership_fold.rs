//! WP-150 stage 3 integration tests (`spec/verify.md` §9.6):
//!
//! 1. F1 rename-as-you-move beside a dependency's entity of the old target name
//!    stays `Verified` (kills M-joined-on-`key` mutation).
//! 2. Broad-rule `fixed > 0` end-to-end fixture with deduplicated dependency
//!    blobs across observers (both conflict-free and with split + merge).
//! 3. Item 9: class member's `post` keeps its class's mapped key, tested in
//!    both observer orders across all three cases (class moved, member moved,
//!    class + member moved with dependency member inside owned class).
//! 4. Item 9: unkeyable `made` (`post: None`) and unkeyable `fixed`
//!    (`FixedAs::Unkeyable`) forbid `Verified`, emit `verify.ownership.unkeyable`,
//!    and appear in JSON and text reports.
//! 5. Fail-closed on missing, hash-mismatched, undecodable, and v1 blobs:
//!    marks every naming observer `Failed` and excludes all its lists from fold.
//! 6. Non-`ok` shards and foreign shards are never folded; `Unverifiable`
//!    shards have blobs checked (fail closed if bad) without folding entries.
//! 7. Bounded-memory spillover (`with_parts(&store, 4)`), `Peak` counts, order
//!    independence, and `<store>/tmp/` cleanup.
//! 8. End-to-end CLI `slip verify`, `slip verify --only`, `slip rename`, and
//!    `slip apply --write` refusal on an ownership conflict.

mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use slip_cli::image::{Image, RootMap};
use slip_cli::ownership_fold::{OwnershipFolder, Peak};
use slip_cli::verify_job::{Params, verify};
use slip_cli::worker::MapTask;
use slip_exec::store::{Access, Store};
use slip_exec::worker::{Job, Task};
use slip_model::agreement::{Binding, RuleUse};
use slip_model::declared::Declared;
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::formats::content_id;
use slip_model::json::{self, Value};
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::names::Names;
use slip_model::ownership::{FixedAs, FixedEntry, MadeEntry, OwnershipList};
use slip_model::transform::Ownership;
use slip_model::verdict::{Verdict, VerdictKind};
use slip_model::{
    Command, Counter, Digest, FileRef, Language, Observer, Origin, Outcome, Phase, Shard, Status,
};
use slip_verify::ownership::{ConflictKind, UnkeyableKind};
use slip_verify::run::{Header, MapShard, Report, RunVerdict, State};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");
const BOUND: Duration = Duration::from_mins(2);
const RO: &[&str] = &["dep"];

struct Tree {
    base: case_scratch::Scratch,
    subject: PathBuf,
    post: PathBuf,
    store: Store,
}

fn bytes(p: &Path) -> Vec<u8> {
    p.to_str().unwrap().as_bytes().to_vec()
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

impl Tree {
    fn new(name: &str, pre: &[(&str, &str)], post: &[(&str, &str)]) -> Tree {
        let base = case_scratch::Scratch::from_root(common::work_root, &format!("wp150-s3-{name}"))
            .unwrap()
            .canonicalized()
            .unwrap();
        let subject = base.join("s");
        let post_dir = base.join("post-tree");
        std::fs::create_dir_all(&subject).unwrap();
        std::fs::create_dir_all(&post_dir).unwrap();
        for (rel, text) in pre {
            write(&subject.join(rel), text);
            write(&post_dir.join(rel), text);
        }
        for (rel, text) in post {
            write(&post_dir.join(rel), text);
        }
        let store = Store::open(&base.join("store"), Access::Shared).unwrap();
        Tree { base, subject, post: post_dir, store }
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
            base_image: None,
        }
    }

    fn map(&self, observer: &Observer) -> Shard {
        let job = self.job(observer, Phase::Map, 0);
        let shard = MapTask::new().run(&job).unwrap();
        self.store
            .publish_shard(&job.plan, Phase::Map, 0, &observer.id, &shard.to_bytes())
            .unwrap();
        shard
    }

    fn image(&self) -> Image {
        Image::new(vec![RootMap { subject: bytes(&self.subject), post: bytes(&self.post) }])
            .unwrap()
    }

    fn files(&self, readonly: &[&str]) -> Ownership {
        let readonly = readonly.iter().map(|r| bytes(&self.subject.join(r))).collect();
        Ownership { owned: vec![bytes(&self.subject)], readonly, rebuilt: Vec::new() }
    }

    fn params(&self, declared: Declared) -> Params {
        let declared_id = content_id(&declared.to_bytes()).unwrap();
        Params {
            closed_world: false,
            skipped_includes: slip_cli::skipped_includes::SkippedIncludes::default(),
            pre: 0,
            declared,
            declared_id,
            image: self.image(),
            moved: None,
            rename_request: false,
            outcome_digest: false,
            spelling_query: slip_cli::args::SpellingQuery::Off,
            symbols: None,
            limit: 64,
            locate: 16,
        }
    }

    fn verify_with(&self, observer: &Observer, params: &Params) -> Shard {
        let job = self.job(observer, Phase::Verify, 1);
        let shard = verify(&self.store, &job, params).unwrap();
        shard.validate().unwrap();
        shard
    }

    fn stored_map(&self, observer: &Observer) -> MapShard {
        let bytes =
            self.store.read_shard(&Digest([7; 32]), Phase::Map, 0, &observer.id).unwrap().unwrap();
        let shard = Shard::from_bytes(&bytes).unwrap();
        MapShard::Read { status: shard.outcome.status, id: content_id(&bytes).unwrap() }
    }

    fn fold_report(
        &self,
        params: &Params,
        observers: &[(Observer, Shard)],
        feed_order: &[usize],
        parts: usize,
    ) -> (Report, Peak) {
        let header = Header {
            plan: Digest([7; 32]),
            round: 1,
            declared: params.declared_id,
            rules: params.declared.rules_id(),
            image: vec![(bytes(&self.subject), bytes(&self.post))],
            limit: params.limit as u64,
            locate: params.locate as u64,
            plan_observers: observers.len() as u64,
            run: b"runs/0001.run".to_vec(),
        };
        let mut report = Report::new(header, &params.declared);
        let mut folder = OwnershipFolder::with_parts(&self.store, parts);
        for &pos in feed_order {
            let (o, v) = &observers[pos];
            let map = self.stored_map(o);
            folder
                .add_observer(&mut report, pos as u64, &o.id, &o.main.path, Some(v), Some(map))
                .expect("add_observer");
        }
        let peak = folder
            .finish(&mut report, params.limit, &|pos| {
                observers.get(pos as usize).map_or_else(Vec::new, |(o, _)| o.main.path.clone())
            })
            .expect("finish");
        (report, peak)
    }
}

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}

fn old_to_fresh() -> Rule {
    Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: ident("fresh"),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident("old"),
    }
}

fn declared_text(text: &str, pre: &str, post: &str) -> Declared {
    use slip_cli::declare::{finish, read, resolve};
    let lines = read(text).unwrap();
    let empty = RuleTable::empty();
    let resolved = resolve(&lines, &records_of(pre, &empty), &records_of(post, &empty))
        .unwrap_or_else(|e| panic!("{text}: {e}"));
    let mapped = records_of(post, &resolved.rules);
    finish(&lines, resolved, &mapped).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn records_of(source: &str, rules: &RuleTable) -> Vec<slip_digest::records::Record> {
    let files = [("main.cpp", source)];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
    let (r, errors) = slip_kiln::snippet::parse_with(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let (ast, sm, inclusions) = (p.ast, p.sm, p.inclusions());
        let r = std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn_scoped(scope, || {
                    let input = slip_digest::Input {
                        ast,
                        sm,
                        subject_path: &|file| paths.get(file.index()).cloned().unwrap_or_default(),
                        inclusions: Some(inclusions),
                    };
                    slip_digest::records::records(
                        &input,
                        rules,
                        slip_digest::ReadOnly::NO_FILE,
                        &[],
                        &[],
                        &[],
                    )
                })
                .expect("walk thread")
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
        });
        (r, p.errors)
    })
    .expect("snippet parses");
    assert_eq!(errors, 0, "{source}");
    r.expect("records")
}

fn counter_value(shard: &Shard, name: &str) -> Option<u64> {
    shard.counters.iter().find(|c| c.name == name).map(|c| c.value)
}

// ---------------------------------------------------------------------------
// 1. F1: rename-as-you-move beside a dependency's entity of the old target
//    name stays Verified (kills M-joined-on-key mutation).

#[test]
#[expect(clippy::too_many_lines, reason = "tests F1 class, function, and synthetic M-join cases")]
fn f1_rename_as_you_move_beside_dependency_verified() {
    // Variant A: broad namespace move `old => :: fresh` plus rename-as-you-move
    // `old::D => fresh :: D2` beside dependency `fresh::D`.
    let dep = "namespace fresh { struct D { int a; }; }\n";
    let u0 = "#include \"dep/e.h\"\nint r = sizeof(fresh::D);\n";
    let u1_pre = "namespace old { struct D { int b; }; int helper() { return 1; } }\n\
                  int a = sizeof(old::D) + old::helper();\n";
    let u1_post = "namespace fresh { struct D2 { int b; }; int helper() { return 1; } }\n\
                   int a = sizeof(fresh::D2) + fresh::helper();\n";
    let decl = declared_text(
        "relocate old => :: fresh\nrelocate [class] old::D => fresh :: D2\n",
        u1_pre,
        u1_post,
    );
    let tree = Tree::new(
        "f1-class",
        &[("dep/e.h", dep), ("u0.cpp", u0), ("u1.cpp", u1_pre)],
        &[("u1.cpp", u1_post)],
    );
    let params = tree.params(decl.with_files(Some(tree.files(RO))));
    let o0 = tree.observer_of("u0.cpp", &[]);
    let o1 = tree.observer_of("u1.cpp", &[]);
    tree.map(&o0);
    tree.map(&o1);
    let s0 = tree.verify_with(&o0, &params);
    let s1 = tree.verify_with(&o1, &params);
    // u0 has fixed M for fresh::D (because `old => fresh` would move it);
    // u1 has made for old::D with post = fresh::D2 (NOT fresh::D!).
    assert!(counter_value(&s0, "verify.ownership.fixed").unwrap_or(0) >= 1);
    assert!(counter_value(&s1, "verify.ownership.made").unwrap_or(0) >= 1);
    let (report, _) = tree.fold_report(&params, &[(o0, s0), (o1, s1)], &[0, 1], 64);
    assert_eq!(report.verdict(), RunVerdict::Verified, "\n{}", report.to_text());
    let own = report.ownership().expect("ownership section");
    assert_eq!(own.folded_observers, 2);
    assert_eq!(own.total_conflicts, 0);
    assert_eq!(own.total_unkeyable, 0);

    // Variant B: function renamed in-place (`relocate old::g(int) => fresh :: g2`)
    // where `old::g` is moved to `fresh::g2` beside dependency `fresh::g(int)`,
    // AND ALSO a variant where `old::D` is moved to `:: D` (same name in root,
    // while `dep` declares `old::D` in `fresh::D`).
    let dep_fn = "namespace fresh { int g(int); }\n";
    let u0_fn = "#include \"dep/e.h\"\nint r = fresh::g(1);\n";
    let u1_fn_pre = "namespace old { int g(int x) { return x; } int o; }\n\
                     namespace fresh { int m; }\n";
    let u1_fn_post = "namespace old { int o; }\n\
                      namespace fresh { int m; int g2(int x) { return x; } }\n";
    let decl_fn = declared_text("relocate old::g(int) => fresh :: g2\n", u1_fn_pre, u1_fn_post);
    let tree_fn = Tree::new(
        "f1-fn",
        &[("dep/e.h", dep_fn), ("u0.cpp", u0_fn), ("u1.cpp", u1_fn_pre)],
        &[("u1.cpp", u1_fn_post)],
    );
    let params_fn = tree_fn.params(decl_fn.with_files(Some(tree_fn.files(RO))));
    let o0_fn = tree_fn.observer_of("u0.cpp", &[]);
    let o1_fn = tree_fn.observer_of("u1.cpp", &[]);
    tree_fn.map(&o0_fn);
    tree_fn.map(&o1_fn);
    let s0_fn = tree_fn.verify_with(&o0_fn, &params_fn);
    let s1_fn = tree_fn.verify_with(&o1_fn, &params_fn);
    let (report_fn, _) =
        tree_fn.fold_report(&params_fn, &[(o0_fn, s0_fn), (o1_fn, s1_fn)], &[0, 1], 64);
    assert_eq!(report_fn.verdict(), RunVerdict::Verified, "\n{}", report_fn.to_text());

    // Variant C: `relocate old => :: fresh` + `relocate fresh::x(int) => old :: x`?
    // Even sharper for M-joined-on-key: dependency declares `old::g(int)` AND
    // `fresh::g(int)`? No, `old::g` would trigger T. What triggers M-joined-on-key
    // specifically is when `fixed M` has `key == made.key` while `made.post != made.key`:
    // e.g. `relocate fresh::g(int) => fresh :: g2` where `dep/e.h` declares
    // `namespace fresh { int g(int); }`? Wait: if dep declares `fresh::g` and
    // rule is `fresh::g => fresh::g2`, then `fresh::g` has `fixed T` (rule produces
    // `fresh::g`). To have `fixed M` with `fixed_M.key == made.key` AND NO `fixed T`:
    // rule `relocate old::g(int) => fresh :: g2` + `relocate fresh::g(int) => :: h`!
    // Wait: in `u0.cpp`, `dep/e.h` declares `namespace fresh { int g(int); }` ->
    // under rule `relocate fresh => :: target`, `dep/e.h`'s `fresh::g` is `fixed T`
    // (rule produces `fresh`), while under `relocate old => :: fresh` `dep/e.h`'s
    // `fresh::g` is `fixed M` (key = `fresh::g`). If owned code has `relocate
    // old => :: fresh` AND `relocate fresh::g(int) => fresh :: g2`, wait: owned
    // code's `old::g` -> `fresh::g2` has `made.key = old::g`, `made.post = fresh::g2`.
    // What if owned code moves `fresh::g` -> `other::g` (`relocate fresh::g(int) =>
    // other :: g`)? No, then `dep`'s `fresh::g` is `fixed T`!
    // What if a chain `old => mid` and `mid => fresh` exists:
    //   Rule 0: `relocate old => :: mid`  (mid -> old)
    //   Rule 1: `relocate mid => :: fresh` (fresh -> mid) -- wait, rules can't chain on same name.
    // What DOES have `made.key == fixed_M.key` and NO `fixed T`?
    //   Rule 0: `relocate mid => :: fresh` (fresh -> mid)
    //   Rule 1: `relocate old::g(int) => mid :: g` (mid::g -> old::g)
    //   In `dep/e.h`: `namespace fresh { int g(int); }` -> `fixed M` with key `fresh::g`!
    //   In `u1.cpp`: `old::g` -> `mid::g` has `made.key = old::g`, `made.post = mid::g`.
    //   Now flip it so `made.key` IS `fresh::g` while `made.post` is `other::g`:
    //   Rule 0: `relocate old => :: fresh` (fresh -> old)
    //   Rule 1: `relocate fresh::g(int) => other :: g` (other::g -> fresh::g)
    //   WAIT: if dep declares `namespace fresh { int g(int); }`:
    //   - Is `fresh::g` `fixed M`? Under owned view, `fresh` maps to `old`, so `fresh::g`
    //     becomes `old::g != fresh::g` -> YES, `fixed M` with `key = fresh::g`!
    //   - Is `fresh::g` `fixed T`? `Rule 1` produces `fresh::g` -> YES, also `fixed T`.
    //   What if we test BOTH: Variant A above kills any mutation that treats `fixed M`
    //   as matching `made.key` if `made.key == fixed_M.key`, AND let's add a direct
    //   in-memory/store test below where `made.key == fixed_M.key` and `made.post != fixed_M.key`!
    let store = &tree.store;
    let mut kb = [0xAAu8; 32];
    kb[31] = 0xBB;
    let k_a = Digest([0xAA; 32]);
    let k_b = Digest(kb);
    let list_made = OwnershipList {
        file: b"/s/u1.cpp".to_vec(),
        through: Vec::new(),
        made: vec![MadeEntry { key: k_a, post: Some(k_b), rule: 0, line: 1, column: 1 }],
        fixed: Vec::new(),
    };
    let list_fixed = OwnershipList {
        file: b"/s/dep/e.h".to_vec(),
        through: Vec::new(),
        made: Vec::new(),
        fixed: vec![FixedEntry {
            key: k_a,
            as_: FixedAs::M,
            line: 1,
            column: 1,
            name: "fresh::g(int)".to_owned(),
        }],
    };
    let id_m = store.publish_blob(&list_made.to_bytes()).unwrap();
    let id_f = store.publish_blob(&list_fixed.to_bytes()).unwrap();
    let decl_empty_files = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(&[])));
    let decl_id = content_id(&decl_empty_files.to_bytes()).unwrap();
    let header = Header {
        plan: Digest([9; 32]),
        round: 1,
        declared: decl_id,
        rules: decl_empty_files.rules_id(),
        image: Vec::new(),
        limit: 64,
        locate: 16,
        plan_observers: 2,
        run: b"runs/0001.run".to_vec(),
    };
    let mut report = Report::new(header, &decl_empty_files);
    let mut folder = OwnershipFolder::new(store);
    let s0 = synthetic_ok_shard(Digest([1; 32]), decl_id, decl_empty_files.rules_id(), vec![id_f]);
    let s1 = synthetic_ok_shard(Digest([2; 32]), decl_id, decl_empty_files.rules_id(), vec![id_m]);
    let map = MapShard::Read { status: Status::Ok, id: Digest([0x11; 32]) };
    folder.add_observer(&mut report, 0, &s0.observer, b"/s/u0.cpp", Some(&s0), Some(map)).unwrap();
    folder.add_observer(&mut report, 1, &s1.observer, b"/s/u1.cpp", Some(&s1), Some(map)).unwrap();
    let peak = folder.finish(&mut report, 64, &|p| format!("/s/u{p}.cpp").into_bytes()).unwrap();
    report.set_ownership_counters(peak.counters());
    assert_eq!(
        report.verdict(),
        RunVerdict::Verified,
        "M must join on made.post (k_b), never made.key (k_a):\n{}",
        report.to_text()
    );
    assert_eq!(report.ownership().unwrap().total_conflicts, 0);
}

// ---------------------------------------------------------------------------
// 2. Broad-rule `fixed > 0` end-to-end fixture (Coordinator request):
//    broad namespace relocation where dependencies declare entities in both
//    pre-image (`old`) and target (`fresh`) namespaces, shared across multiple
//    observers so blobs deduplicate.

#[test]
fn broad_rule_fixed_gt_zero_end_to_end() {
    let dep_legacy = "namespace old { int dep_a(int); int dep_b(int); }\n";
    let dep_target = "namespace fresh { int dep_x(int); int dep_y(int); }\n";
    let u0 = "#include \"dep/legacy.h\"\n#include \"dep/target.h\"\n\
              int u0() { return old::dep_a(1) + old::dep_b(2) + fresh::dep_x(3) + fresh::dep_y(4); }\n";
    let u1 = "#include \"dep/legacy.h\"\n#include \"dep/target.h\"\n\
              int u1() { return old::dep_a(5) + fresh::dep_x(6); }\n";

    // Part A: clean edit (owned code moves unrelated `old::mine` -> `fresh::mine`).
    let u2_clean_pre = "namespace old { int mine(int v) { return v + 1; } }\n\
                        int u2() { return old::mine(7); }\n";
    let u2_clean_post = "namespace fresh { int mine(int v) { return v + 1; } }\n\
                         int u2() { return fresh::mine(7); }\n";
    let clean = Tree::new(
        "broad-clean",
        &[
            ("dep/legacy.h", dep_legacy),
            ("dep/target.h", dep_target),
            ("u0.cpp", u0),
            ("u1.cpp", u1),
            ("u2.cpp", u2_clean_pre),
        ],
        &[("u2.cpp", u2_clean_post)],
    );
    let decl = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![]).unwrap();
    let params = clean.params(decl.clone().with_files(Some(clean.files(RO))));
    let obs: Vec<(Observer, Shard)> = ["u0.cpp", "u1.cpp", "u2.cpp"]
        .into_iter()
        .map(|m| {
            let o = clean.observer_of(m, &[]);
            clean.map(&o);
            let s = clean.verify_with(&o, &params);
            (o, s)
        })
        .collect();
    // Both u0 and u1 have fixed = 4 (2 T from legacy.h + 2 M from target.h),
    // and they share the exact same two dependency OwnershipList blob ids!
    assert_eq!(counter_value(&obs[0].1, "verify.ownership.fixed"), Some(4));
    assert_eq!(counter_value(&obs[1].1, "verify.ownership.fixed"), Some(4));
    assert_eq!(
        obs[0].1.ownership, obs[1].1.ownership,
        "shared dep headers deduplicate to same blobs"
    );
    assert_eq!(counter_value(&obs[2].1, "verify.ownership.made"), Some(1));
    let (report, peak) = clean.fold_report(&params, &obs, &[0, 1, 2], 64);
    assert_eq!(report.verdict(), RunVerdict::Verified, "\n{}", report.to_text());
    assert_eq!(peak.distinct_lists, 3, "2 shared dep lists + 1 owned list");
    assert_eq!(report.ownership().unwrap().folded_observers, 3);
    assert_eq!(report.ownership().unwrap().total_conflicts, 0);

    // Part B: conflicting edit (`u2.cpp` splits `old::dep_a` AND merges into `fresh::dep_x`).
    let u2_bad_pre =
        "namespace old { int dep_a(int v) { return v; } int dep_x(int v) { return v; } }\n";
    let u2_bad_post =
        "namespace fresh { int dep_a(int v) { return v; } int dep_x(int v) { return v; } }\n";
    let bad = Tree::new(
        "broad-conflict",
        &[
            ("dep/legacy.h", dep_legacy),
            ("dep/target.h", dep_target),
            ("u0.cpp", u0),
            ("u1.cpp", u1),
            ("u2.cpp", u2_bad_pre),
        ],
        &[("u2.cpp", u2_bad_post)],
    );
    let params_bad = bad.params(decl.with_files(Some(bad.files(RO))));
    let obs_bad: Vec<(Observer, Shard)> = ["u0.cpp", "u1.cpp", "u2.cpp"]
        .into_iter()
        .map(|m| {
            let o = bad.observer_of(m, &[]);
            bad.map(&o);
            let s = bad.verify_with(&o, &params_bad);
            (o, s)
        })
        .collect();
    // Forward vs reversed arrival order must produce identical JSON/text & first positions!
    let (r_fwd, _) = bad.fold_report(&params_bad, &obs_bad, &[0, 1, 2], 64);
    let (r_rev, _) = bad.fold_report(&params_bad, &obs_bad, &[2, 1, 0], 64);
    assert_eq!(r_fwd.verdict(), RunVerdict::NotVerified);
    assert_eq!(r_fwd.to_text(), r_rev.to_text(), "order independence");
    assert_eq!(r_fwd.to_json(), r_rev.to_json(), "JSON order independence");
    let own = r_fwd.ownership().unwrap();
    assert_eq!(own.folded_observers, 3);
    assert_eq!(own.total_conflicts, 2);
    let split = own.conflicts.iter().find(|c| c.kind == ConflictKind::Split).expect("split");
    assert_eq!(split.name, "old::dep_a(int)");
    assert_eq!(split.made_observers, 1);
    assert_eq!(split.made_first, 2);
    assert_eq!(split.fixed_observers, 2, "both u0 and u1 include dep/legacy.h");
    assert_eq!(split.fixed_first, 0, "least plan position is u0, not arrival order");
    let merge = own.conflicts.iter().find(|c| c.kind == ConflictKind::Merge).expect("merge");
    assert_eq!(merge.name, "fresh::dep_x(int)");
    assert_eq!(merge.made_observers, 1);
    assert_eq!(merge.made_first, 2);
    assert_eq!(merge.fixed_observers, 2, "both u0 and u1 include dep/target.h");
    assert_eq!(merge.fixed_first, 0);
}

// ---------------------------------------------------------------------------
// 3. Item 9: class member's `post` keeps its class's mapped key, tested in
//    both observer orders across all three cases.

#[test]
#[expect(clippy::too_many_lines, reason = "tests all three class-member cases in both orders")]
fn item9_class_member_post_both_orders() {
    // Case A: class `old::C` moved to `fresh::C` (`relocate old => :: fresh`);
    // `dep/d.h` forward-declares `old::C`; `u1.cpp` defines `old::C` with member `m`.
    // Split on `old::C` in both observer orders.
    let tree_a = Tree::new(
        "item9-class-a",
        &[
            ("dep/d.h", "namespace old { struct C; void use(C*); }\n"),
            ("u0.cpp", "#include \"dep/d.h\"\nvoid f(old::C* p) { old::use(p); }\n"),
            ("u1.cpp", "namespace old { struct C { int m(int x) { return x; } }; }\n"),
        ],
        &[("u1.cpp", "namespace fresh { struct C { int m(int x) { return x; } }; }\n")],
    );
    let params_a = tree_a.params(
        Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(tree_a.files(RO))),
    );
    let obs_a: Vec<(Observer, Shard)> = ["u0.cpp", "u1.cpp"]
        .into_iter()
        .map(|m| {
            let o = tree_a.observer_of(m, &[]);
            tree_a.map(&o);
            let s = tree_a.verify_with(&o, &params_a);
            (o, s)
        })
        .collect();
    for order in [&[0, 1][..], &[1, 0][..]] {
        let (r, _) = tree_a.fold_report(&params_a, &obs_a, order, 64);
        assert_eq!(r.verdict(), RunVerdict::NotVerified, "\n{}", r.to_text());
        let own = r.ownership().unwrap();
        assert!(
            own.conflicts.iter().any(|c| c.kind == ConflictKind::Split && c.name == "old::C"),
            "\n{}",
            r.to_text()
        );
    }

    // Case B: class `C` not moved; member `C::m` renamed to `C::n`; `u0.cpp`
    // sees `C` and `C::n` from `dep/c.h`, while `u1.cpp` owns `C` and renames
    // `C::m` -> `C::n`. Merge on `C::n(int)` in both observer orders.
    let pre_b = "struct C { int m(int x) { return x; } };\n";
    let post_b = "struct C { int n(int x) { return x; } };\n";
    let decl_b = declared_text("relocate C::m(int) => C :: n\n", pre_b, post_b);
    let tree_b = Tree::new(
        "item9-class-b",
        &[
            ("dep/c.h", "struct C { int n(int); };\n"),
            ("u0.cpp", "#include \"dep/c.h\"\nint f(C& c) { return c.n(1); }\n"),
            ("u1.cpp", pre_b),
        ],
        &[("u1.cpp", post_b)],
    );
    let params_b = tree_b.params(decl_b.with_files(Some(tree_b.files(RO))));
    let obs_b: Vec<(Observer, Shard)> = ["u0.cpp", "u1.cpp"]
        .into_iter()
        .map(|m| {
            let o = tree_b.observer_of(m, &[]);
            tree_b.map(&o);
            let s = tree_b.verify_with(&o, &params_b);
            (o, s)
        })
        .collect();
    for order in [&[0, 1][..], &[1, 0][..]] {
        let (r, _) = tree_b.fold_report(&params_b, &obs_b, order, 64);
        assert_eq!(r.verdict(), RunVerdict::NotVerified, "\n{}", r.to_text());
        let own = r.ownership().unwrap();
        assert!(
            own.conflicts.iter().any(|c| c.kind == ConflictKind::Merge && c.name == "C::n(int)"),
            "\n{}",
            r.to_text()
        );
    }

    // Case C: class `old::C` moved to `fresh::C` AND member `old::C::m(int)`
    // renamed to `fresh::C::n(int)`. `struct C` is owned in BOTH observers,
    // while `u0.cpp` includes `dep/mem.h` inside `struct C` declaring `int n(int);`.
    // In `u0.cpp`: `C` is owned (keyed `old::C`), `C::n` is a dependency's (`fixed M`,
    // key `(old::C)::n(int)`). In `u1.cpp`: `C::m` -> `C::n` has `made.post`
    // `(old::C)::n(int)` — which joins `u0.cpp`'s `fixed M` specifically because
    // `post` keeps `C`'s mapped key! Tested in BOTH observer orders.
    let pre_c = "namespace old { struct C { int m(int x) { return x; } }; }\n";
    let post_c = "namespace fresh { struct C { int n(int x) { return x; } }; }\n";
    let decl_c = declared_text(
        "relocate old => :: fresh\nrelocate old::C::m(int) => fresh::C :: n\n",
        pre_c,
        post_c,
    );
    let u0_c_pre = "namespace old { struct C {\n#include \"dep/mem.h\"\n}; }\n\
                    int g(old::C& c) { return c.n(1); }\n";
    let u0_c_post = "namespace fresh { struct C {\n#include \"dep/mem.h\"\n}; }\n\
                     int g(fresh::C& c) { return c.n(1); }\n";
    let tree_c = Tree::new(
        "item9-class-c",
        &[("dep/mem.h", "int n(int);\n"), ("u0.cpp", u0_c_pre), ("u1.cpp", pre_c)],
        &[("u0.cpp", u0_c_post), ("u1.cpp", post_c)],
    );
    let params_c = tree_c.params(decl_c.with_files(Some(tree_c.files(RO))));
    let obs_c: Vec<(Observer, Shard)> = ["u0.cpp", "u1.cpp"]
        .into_iter()
        .map(|m| {
            let o = tree_c.observer_of(m, &[]);
            tree_c.map(&o);
            let s = tree_c.verify_with(&o, &params_c);
            (o, s)
        })
        .collect();
    for order in [&[0, 1][..], &[1, 0][..]] {
        let (r, _) = tree_c.fold_report(&params_c, &obs_c, order, 64);
        assert_eq!(r.verdict(), RunVerdict::NotVerified, "\n{}", r.to_text());
        let own = r.ownership().unwrap();
        assert!(
            own.conflicts
                .iter()
                .any(|c| c.kind == ConflictKind::Merge && c.name == "fresh::C::n(int)"),
            "expected merge on fresh::C::n(int):\n{}",
            r.to_text()
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Item 9: unkeyable `made` (`post: None`) and unkeyable `fixed`
//    (`FixedAs::Unkeyable`) forbid `Verified`.

fn state_count(report: &Report, want: State) -> u64 {
    let idx = State::ALL.iter().position(|&s| s == want).expect("state in ALL");
    report.states()[idx]
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "tests both unkeyable made and unkeyable fixed end-to-end"
)]
fn item9_unkeyable_made_and_fixed_forbid_verified() {
    // Part A (owned `u1.cpp`): a shard carrying `MadeEntry { post: None }`
    // forbids `Verified` in the ownership folder and reports it in text/JSON.
    // Part B (read-only `dep/d.h`): a shard carrying `FixedAs::Unkeyable`
    // forbids `Verified` in the ownership folder and reports it in text/JSON.
    // (Under WP-208's height-checked memos, 205-deep owned and read-only
    // fixtures both fail closed at digest time with `walk/depth` rather than
    // forming a memo-warmed key; `own_lists::lists`'s defensive
    // `Made { post: None }` and `FixedAs::Unkeyable` emission at `DEPTH_LIMIT`
    // is pinned directly by
    // `slip_digest::own_lists::tests::made_without_post_and_fixed_unkeyable_on_depth_abort`.)
    {
        let tree_m = Tree::new("unkeyable-made", &[], &[]);
        let decl_m = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(tree_m.files(RO)));
        let decl_m_id = content_id(&decl_m.to_bytes()).unwrap();
        let rules_m_id = decl_m.rules_id();
        let made_list = OwnershipList {
            file: b"/s/u1.cpp".to_vec(),
            through: Vec::new(),
            made: vec![MadeEntry {
                key: Digest([0x44; 32]),
                rule: 0,
                post: None,
                line: 1,
                column: 1,
            }],
            fixed: Vec::new(),
        };
        let blob_m_id = tree_m.store.publish_blob(&made_list.to_bytes()).unwrap();
        let obs_m_id = Digest([0x21; 32]);
        let shard_m = synthetic_ok_shard(obs_m_id, decl_m_id, rules_m_id, vec![blob_m_id]);
        let map_m = MapShard::Read { status: Status::Ok, id: Digest([0x11; 32]) };
        let header_m = Header {
            plan: Digest([6; 32]),
            round: 1,
            declared: decl_m_id,
            rules: rules_m_id,
            image: vec![(bytes(&tree_m.subject), bytes(&tree_m.post))],
            limit: 16,
            locate: 16,
            plan_observers: 1,
            run: b"runs/0001.run".to_vec(),
        };
        let mut r_m = Report::new(header_m, &decl_m);
        let mut folder_m = OwnershipFolder::with_parts(&tree_m.store, 64);
        folder_m
            .add_observer(&mut r_m, 0, &obs_m_id, b"/s/u1.cpp", Some(&shard_m), Some(map_m))
            .expect("add_observer");
        let _ = folder_m.finish(&mut r_m, 16, &|_| b"/s/u1.cpp".to_vec()).expect("finish");
        assert_eq!(r_m.verdict(), RunVerdict::NotVerified, "\n{}", r_m.to_text());
        let own_m = r_m.ownership().unwrap();
        assert!(own_m.total_unkeyable >= 1);
        assert!(own_m.unkeyable.iter().any(|u| u.kind == UnkeyableKind::Made));
        assert!(r_m.to_text().contains("ownership unkeyable made"), "\n{}", r_m.to_text());
        let j_m = r_m.to_json();
        assert!(
            j_m.get("ownership")
                .and_then(|o| o.get("unkeyable"))
                .and_then(|u| u.get("total"))
                .and_then(Value::as_u64)
                .unwrap_or(0)
                >= 1
        );
    }

    // Part B: unkeyable `fixed` (`FixedAs::Unkeyable`) forbids `Verified` in
    // the ownership folder and appears in text/JSON reports. (Under WP-208's
    // height-checked memos, the 205-deep read-only fixture fails closed at
    // digest time with `walk/depth` rather than forming a memo-warmed key; the
    // `own_lists::lists` `FixedAs::Unkeyable` emission itself is pinned by
    // `slip_digest::own_lists::tests::made_without_post_and_fixed_unkeyable_on_depth_abort`.)
    let tree_f = Tree::new("unkeyable-fixed", &[], &[]);
    let decl_f = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree_f.files(RO)));
    let decl_f_id = content_id(&decl_f.to_bytes()).unwrap();
    let rules_f_id = decl_f.rules_id();
    let fixed_list = OwnershipList {
        file: b"/s/dep/d.h".to_vec(),
        through: Vec::new(),
        made: Vec::new(),
        fixed: vec![FixedEntry {
            key: Digest([0x55; 32]),
            as_: FixedAs::Unkeyable,
            line: 1,
            column: 1,
            name: "fresh::X".to_owned(),
        }],
    };
    let blob_id = tree_f.store.publish_blob(&fixed_list.to_bytes()).unwrap();
    let obs_id = Digest([0x22; 32]);
    let shard_f = synthetic_ok_shard(obs_id, decl_f_id, rules_f_id, vec![blob_id]);
    let map_f = MapShard::Read { status: Status::Ok, id: Digest([0x11; 32]) };
    let header_f = Header {
        plan: Digest([7; 32]),
        round: 1,
        declared: decl_f_id,
        rules: rules_f_id,
        image: vec![(bytes(&tree_f.subject), bytes(&tree_f.post))],
        limit: 16,
        locate: 16,
        plan_observers: 1,
        run: b"runs/0001.run".to_vec(),
    };
    let mut r_f = Report::new(header_f, &decl_f);
    let mut folder_f = OwnershipFolder::with_parts(&tree_f.store, 64);
    folder_f
        .add_observer(&mut r_f, 0, &obs_id, b"/s/u0.cpp", Some(&shard_f), Some(map_f))
        .expect("add_observer");
    let _ = folder_f.finish(&mut r_f, 16, &|_| b"/s/u0.cpp".to_vec()).expect("finish");
    assert_eq!(r_f.verdict(), RunVerdict::NotVerified, "\n{}", r_f.to_text());
    let own_f = r_f.ownership().unwrap();
    assert!(own_f.total_unkeyable >= 1);
    assert!(own_f.unkeyable.iter().any(|u| u.kind == UnkeyableKind::Fixed));
    assert!(r_f.to_text().contains("ownership unkeyable fixed"), "\n{}", r_f.to_text());
    let j_f = r_f.to_json();
    assert!(
        j_f.get("ownership")
            .and_then(|o| o.get("unkeyable"))
            .and_then(|u| u.get("total"))
            .and_then(Value::as_u64)
            .unwrap_or(0)
            >= 1
    );
}

// ---------------------------------------------------------------------------
// 5 & 6. Fail-closed on bad blobs; non-ok / foreign shards excluded;
//        unverifiable shards checked without folding entries.

fn synthetic_ok_shard(
    observer: Digest,
    declared: Digest,
    rules: Digest,
    ownership: Vec<Digest>,
) -> Shard {
    synthetic_shard_with(observer, Status::Ok, VerdictKind::Verified, declared, rules, ownership)
}

fn synthetic_shard_with(
    observer: Digest,
    status: Status,
    verdict_kind: VerdictKind,
    declared: Digest,
    rules: Digest,
    ownership: Vec<Digest>,
) -> Shard {
    let reason = if verdict_kind == VerdictKind::Unverifiable {
        "guard tripped".to_owned()
    } else {
        String::new()
    };
    let mut counters: Vec<Counter> = [
        "verify.findings",
        "verify.findings.added",
        "verify.findings.changed",
        "verify.findings.derived_changed",
        "verify.findings.derived_indeterminate",
        "verify.findings.derived_only_post",
        "verify.findings.side_effect_unplaced",
        "verify.findings.derived_only_pre",
        "verify.findings.indeterminate",
        "verify.findings.removed",
    ]
    .into_iter()
    .map(|name| Counter { name: name.to_owned(), value: 0 })
    .collect();
    counters.sort();
    let digests = Digests { scheme: SCHEME, tu: tu_digest(&[]), groups: Vec::new(), alt: None };
    let shard = Shard {
        observer,
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome {
            status,
            errors: u64::from(status != Status::Ok),
            warnings: 0,
            message: if status == Status::Ok { String::new() } else { "err".to_owned() },
        },
        counters,
        inputs: Some(vec![FileRef {
            path: b"/s/x.cpp".to_vec(),
            size: 1,
            content: Digest([0x99; 32]),
        }]),
        negatives: None,
        found: None,
        digests: Some(digests),
        surplus: None,
        verdict: Some(Verdict {
            kind: verdict_kind,
            pre: Digest([0x11; 32]),
            rules,
            reason,
            total: 0,
            only_pre: 0,
            only_post: 0,
            findings: Vec::new(),
            used: Vec::new(),
        }),
        binding: Some(Binding { overlay: None, declared, pre: 0 }),
        names: Some(Names { units: Vec::new(), notes: Vec::new() }),
        rule_use: Some(RuleUse {
            created: Vec::new(),
            rules,
            uses: Vec::new(),
            kept: Vec::new(),
            named: Vec::new(),
            named_more: [0; 3],
        }),
        spellings: None,
        edits: None,
        rebuilt_use: None,
        existing_use: None,
        ownership: Some(ownership),
        token_use: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        differing_rows: None,
        outcome_digest: None,
        spelling_answers: None,
        symbols: None,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        token_homes: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        uncovered: None,
        fresh_name: None,
        fresh_names: None,
        line_edits: None,
        base_image: None,
    };
    if status == Status::Ok {
        shard.validate().expect("synthetic ok shard must be valid");
    }
    shard
}

fn encode_v1_ownership_list(list: &OwnershipList) -> Vec<u8> {
    // Version 1 wire format: identical byte stream to v2 except version uv = 1.
    let mut bytes = list.to_bytes();
    assert_eq!(bytes[0], OwnershipList::VERSION as u8);
    bytes[0] = 1;
    bytes
}

#[test]
fn fail_closed_bad_blobs() {
    let tree = Tree::new("bad-blobs", &[], &[]);
    let decl = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(&[])));
    let decl_id = content_id(&decl.to_bytes()).unwrap();
    let rules_id = decl.rules_id();
    let map = MapShard::Read { status: Status::Ok, id: Digest([0x11; 32]) };

    let key = Digest([0x33; 32]);
    let valid_made = OwnershipList {
        file: b"/s/u1.cpp".to_vec(),
        through: Vec::new(),
        made: vec![MadeEntry { key, post: Some(Digest([0x44; 32])), rule: 0, line: 1, column: 1 }],
        fixed: Vec::new(),
    };
    let valid_fixed = OwnershipList {
        file: b"/s/dep/d.h".to_vec(),
        through: Vec::new(),
        made: Vec::new(),
        fixed: vec![FixedEntry {
            key,
            as_: FixedAs::T,
            line: 1,
            column: 1,
            name: "old::hook(int)".to_owned(),
        }],
    };
    let id_made = tree.store.publish_blob(&valid_made.to_bytes()).unwrap();
    let id_fixed = tree.store.publish_blob(&valid_fixed.to_bytes()).unwrap();
    let id_missing = Digest([0xEE; 32]);
    let id_corrupt = tree.store.publish_blob(b"not an ownership list").unwrap();
    let id_v1 = tree.store.publish_blob(&encode_v1_ownership_list(&valid_fixed)).unwrap();
    let id_tampered = tree.store.publish_blob(&valid_fixed.to_bytes()).unwrap();
    // Write a second blob and overwrite its file on disk to break its content hash!
    let mut other_fixed = valid_fixed.clone();
    other_fixed.file = b"/s/dep/tamper.h".to_vec();
    let id_hash_bad = tree.store.publish_blob(&other_fixed.to_bytes()).unwrap();
    let bad_path = tree.store.blob_path(&id_hash_bad);
    let mut perms = std::fs::metadata(&bad_path).unwrap().permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        perms.set_mode(0o644);
        std::fs::set_permissions(&bad_path, perms).unwrap();
    }
    std::fs::write(&bad_path, b"tampered bytes").unwrap();
    let _ = id_tampered;

    let make_report = |n: u64| {
        let header = Header {
            plan: Digest([9; 32]),
            round: 1,
            declared: decl_id,
            rules: rules_id,
            image: Vec::new(),
            limit: 64,
            locate: 16,
            plan_observers: n,
            run: b"runs/0001.run".to_vec(),
        };
        Report::new(header, &decl)
    };

    // Case 1: missing blob on observer 0 (which also holds `id_fixed`!) AND on
    // observer 2 -> BOTH observers marked Failed, AND observer 0's `id_fixed`
    // is NOT folded against observer 1's `id_made`!
    let mut r = make_report(3);
    let mut f = OwnershipFolder::new(&tree.store);
    let mut obs0_lists = vec![id_fixed, id_missing];
    obs0_lists.sort();
    let s0 = synthetic_ok_shard(Digest([1; 32]), decl_id, rules_id, obs0_lists);
    let s1 = synthetic_ok_shard(Digest([2; 32]), decl_id, rules_id, vec![id_made]);
    let s2 = synthetic_ok_shard(Digest([3; 32]), decl_id, rules_id, vec![id_missing]);
    f.add_observer(&mut r, 0, &s0.observer, b"/s/u0.cpp", Some(&s0), Some(map)).unwrap();
    f.add_observer(&mut r, 1, &s1.observer, b"/s/u1.cpp", Some(&s1), Some(map)).unwrap();
    f.add_observer(&mut r, 2, &s2.observer, b"/s/u2.cpp", Some(&s2), Some(map)).unwrap();
    let peak = f.finish(&mut r, 64, &|p| format!("/s/u{p}.cpp").into_bytes()).unwrap();
    assert_eq!(r.verdict(), RunVerdict::Incomplete, "missing blobs fail observers");
    assert_eq!(state_count(&r, State::Failed), 2, "both obs 0 and obs 2 failed");
    assert_eq!(state_count(&r, State::Verified), 1, "obs 1 stays verified");
    assert_eq!(peak.bad_lists, 1);
    let own = r.ownership().unwrap();
    assert_eq!(own.folded_observers, 1, "only obs 1 was folded");
    assert_eq!(own.total_conflicts, 0, "failed obs 0's valid list was NOT folded");

    // Case 2: hash mismatch, corrupt decode, and v1 blob each fail closed!
    for (label, bad_id) in [("hash-bad", id_hash_bad), ("corrupt", id_corrupt), ("v1", id_v1)] {
        let mut r = make_report(1);
        let mut f = OwnershipFolder::new(&tree.store);
        let s = synthetic_ok_shard(Digest([9; 32]), decl_id, rules_id, vec![bad_id]);
        f.add_observer(&mut r, 0, &s.observer, b"/s/u0.cpp", Some(&s), Some(map)).unwrap();
        let peak = f.finish(&mut r, 64, &|_| b"/s/u0.cpp".to_vec()).unwrap();
        assert_eq!(peak.bad_lists, 1, "{label}");
        assert!(peak.meta_bytes > 0, "{label}: bad blob tracked in meta_bytes");
        assert_eq!(r.verdict(), RunVerdict::Incomplete, "{label}");
        assert_eq!(state_count(&r, State::Failed), 1, "{label}: {}", r.to_text());
        assert_eq!(r.ownership().unwrap().folded_observers, 0, "{label}");
    }
}

/// WP-242: a blob of what the walk said of the skipped includes that cannot be
/// read fails its reader: nobody knows what they name.
#[test]
fn an_unreadable_blob_of_the_skipped_includes_fails_its_reader() {
    let tree = Tree::new("bad-pending", &[], &[]);
    let decl = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(&[])));
    let decl_id = content_id(&decl.to_bytes()).unwrap();
    let map = MapShard::Read { status: Status::Ok, id: Digest([0x11; 32]) };
    let corrupt = tree.store.publish_blob(b"no record").unwrap();
    let make_report = |n: u64| {
        let header = Header {
            plan: Digest([9; 32]),
            round: 1,
            declared: decl_id,
            rules: decl.rules_id(),
            image: Vec::new(),
            limit: 64,
            locate: 16,
            plan_observers: n,
            run: b"runs/0001.run".to_vec(),
        };
        Report::new(header, &decl)
    };
    for (label, bad, failed) in
        [("none", None, 0), ("missing", Some(Digest([0xEE; 32])), 1), ("corrupt", Some(corrupt), 1)]
    {
        let mut r = make_report(1);
        let mut f = OwnershipFolder::new(&tree.store);
        let mut s = synthetic_ok_shard(Digest([9; 32]), decl_id, decl.rules_id(), vec![]);
        s.pending_sites = bad;
        f.add_observer(&mut r, 0, &s.observer, b"/s/u0.cpp", Some(&s), Some(map)).unwrap();
        let peak = f.finish(&mut r, 64, &|_| b"/s/u0.cpp".to_vec()).unwrap();
        assert_eq!(peak.bad_lists, 0, "{label}");
        assert_eq!(r.verdict() == RunVerdict::Incomplete, failed == 1, "{label}");
        assert_eq!(state_count(&r, State::Failed), failed, "{label}: {}", r.to_text());
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "tests non-ok, foreign, and unverifiable shard gates")]
fn non_ok_and_foreign_shards_not_folded_and_unverifiable_checked_not_folded() {
    let tree = Tree::new("shard-gates", &[], &[]);
    let decl = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(&[])));
    let decl_id = content_id(&decl.to_bytes()).unwrap();
    let rules_id = decl.rules_id();
    let map = MapShard::Read { status: Status::Ok, id: Digest([0x11; 32]) };

    let key = Digest([0x77; 32]);
    let list_made = OwnershipList {
        file: b"/s/u1.cpp".to_vec(),
        through: Vec::new(),
        made: vec![MadeEntry { key, post: Some(Digest([0x88; 32])), rule: 0, line: 1, column: 1 }],
        fixed: Vec::new(),
    };
    let list_fixed = OwnershipList {
        file: b"/s/dep/d.h".to_vec(),
        through: Vec::new(),
        made: Vec::new(),
        fixed: vec![FixedEntry {
            key,
            as_: FixedAs::T,
            line: 1,
            column: 1,
            name: "old::hook(int)".to_owned(),
        }],
    };
    let id_made = tree.store.publish_blob(&list_made.to_bytes()).unwrap();
    let id_fixed = tree.store.publish_blob(&list_fixed.to_bytes()).unwrap();

    let make_report = |n: u64| {
        let header = Header {
            plan: Digest([9; 32]),
            round: 1,
            declared: decl_id,
            rules: rules_id,
            image: Vec::new(),
            limit: 64,
            locate: 16,
            plan_observers: n,
            run: b"runs/0001.run".to_vec(),
        };
        Report::new(header, &decl)
    };

    // Non-ok shard (Diagnosed) carrying `id_fixed` must NOT be folded against `id_made`.
    {
        let mut r = make_report(2);
        let mut f = OwnershipFolder::new(&tree.store);
        let s0 = synthetic_shard_with(
            Digest([1; 32]),
            Status::Diagnosed,
            VerdictKind::Verified,
            decl_id,
            rules_id,
            vec![id_fixed],
        );
        let s1 = synthetic_ok_shard(Digest([2; 32]), decl_id, rules_id, vec![id_made]);
        f.add_observer(&mut r, 0, &s0.observer, b"/s/u0.cpp", Some(&s0), Some(map)).unwrap();
        f.add_observer(&mut r, 1, &s1.observer, b"/s/u1.cpp", Some(&s1), Some(map)).unwrap();
        let _peak = f.finish(&mut r, 64, &|p| format!("/s/u{p}.cpp").into_bytes()).unwrap();
        assert_eq!(r.ownership().unwrap().folded_observers, 1);
        assert_eq!(r.ownership().unwrap().total_conflicts, 0, "non-ok shard must not be folded");
    }

    // Foreign shard (wrong round / wrong declared / wrong observer) carrying
    // `id_fixed` must NOT be folded against `id_made`.
    for mode in ["round", "declared", "observer"] {
        let mut r = make_report(2);
        let mut f = OwnershipFolder::new(&tree.store);
        let mut s0 = synthetic_ok_shard(Digest([1; 32]), decl_id, rules_id, vec![id_fixed]);
        match mode {
            "round" => s0.round = 99,
            "declared" => s0.binding.as_mut().unwrap().declared = Digest([0xFA; 32]),
            "observer" => s0.observer = Digest([0xFB; 32]),
            _ => unreachable!(),
        }
        let s1 = synthetic_ok_shard(Digest([2; 32]), decl_id, rules_id, vec![id_made]);
        f.add_observer(&mut r, 0, &Digest([1; 32]), b"/s/u0.cpp", Some(&s0), Some(map)).unwrap();
        f.add_observer(&mut r, 1, &s1.observer, b"/s/u1.cpp", Some(&s1), Some(map)).unwrap();
        let _peak = f.finish(&mut r, 64, &|p| format!("/s/u{p}.cpp").into_bytes()).unwrap();
        assert_eq!(state_count(&r, State::Failed), 1, "{mode}");
        assert_eq!(r.ownership().unwrap().folded_observers, 1, "{mode}");
        assert_eq!(r.ownership().unwrap().total_conflicts, 0, "foreign shard ({mode}) not folded");
    }

    // Unverifiable shard: valid conflicting blob is NOT folded, but missing blob
    // fails closed and marks the observer `Failed`!
    {
        let mut r = make_report(2);
        let mut f = OwnershipFolder::new(&tree.store);
        let s0 = synthetic_shard_with(
            Digest([1; 32]),
            Status::Ok,
            VerdictKind::Unverifiable,
            decl_id,
            rules_id,
            vec![id_fixed],
        );
        let s1 = synthetic_ok_shard(Digest([2; 32]), decl_id, rules_id, vec![id_made]);
        f.add_observer(&mut r, 0, &s0.observer, b"/s/u0.cpp", Some(&s0), Some(map)).unwrap();
        f.add_observer(&mut r, 1, &s1.observer, b"/s/u1.cpp", Some(&s1), Some(map)).unwrap();
        let _peak = f.finish(&mut r, 64, &|p| format!("/s/u{p}.cpp").into_bytes()).unwrap();
        assert_eq!(state_count(&r, State::Unverifiable), 1);
        assert_eq!(r.ownership().unwrap().folded_observers, 1);
        assert_eq!(r.ownership().unwrap().total_conflicts, 0);
    }
    {
        let mut r = make_report(1);
        let mut f = OwnershipFolder::new(&tree.store);
        let s0 = synthetic_shard_with(
            Digest([1; 32]),
            Status::Ok,
            VerdictKind::Unverifiable,
            decl_id,
            rules_id,
            vec![Digest([0xDD; 32])],
        );
        f.add_observer(&mut r, 0, &s0.observer, b"/s/u0.cpp", Some(&s0), Some(map)).unwrap();
        let _peak = f.finish(&mut r, 64, &|_| b"/s/u0.cpp".to_vec()).unwrap();
        assert_eq!(state_count(&r, State::Failed), 1, "unverifiable with missing blob fails");
    }
}

// ---------------------------------------------------------------------------
// 7. Bounded-memory spillover (`with_parts(&store, 4)`), `Peak` counts, and
//    `<store>/tmp/` cleanup.

#[test]
#[expect(clippy::too_many_lines, reason = "tests 4-part spillover, Peak counts, and cleanup")]
fn bounded_memory_spillover_and_cleanup() {
    let tree = Tree::new("spillover", &[], &[]);
    let decl = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(&[])));
    let decl_id = content_id(&decl.to_bytes()).unwrap();
    let rules_id = decl.rules_id();
    let map = MapShard::Read { status: Status::Ok, id: Digest([0x11; 32]) };

    // 20 made lists + 20 fixed lists = 40 distinct lists across keys spanning
    // all 4 top-2-bit buckets (0x00.., 0x40.., 0x80.., 0xC0..).
    let mut made_ids = Vec::new();
    let mut fixed_ids = Vec::new();
    for g in 0u8..20 {
        let mut made = Vec::new();
        let mut fixed = Vec::new();
        for j in 0u8..5 {
            let lead = ((g * 5 + j) % 4) << 6;
            let mut k = [0u8; 32];
            k[0] = lead;
            k[1] = g;
            k[2] = j;
            let mut post = [0u8; 32];
            post[0] = lead;
            post[1] = g;
            post[2] = j;
            post[3] = 0xFF;
            made.push(MadeEntry {
                key: Digest(k),
                post: Some(Digest(post)),
                rule: 0,
                line: u64::from(j) + 1,
                column: 1,
            });
            // Match every 2nd key with T and every 5th post with M.
            if j % 2 == 0 {
                fixed.push(FixedEntry {
                    key: Digest(k),
                    as_: FixedAs::T,
                    line: u64::from(j) + 10,
                    column: 1,
                    name: format!("old::e_{g}_{j}"),
                });
            }
            if j == 0 {
                fixed.push(FixedEntry {
                    key: Digest(post),
                    as_: FixedAs::M,
                    line: u64::from(j) + 20,
                    column: 1,
                    name: format!("fresh::e_{g}_{j}"),
                });
            }
        }
        made.sort_by_key(|m| (m.key, m.post));
        fixed.sort_by_key(|f| (f.key, f.as_));
        let ml = OwnershipList {
            file: format!("/s/own_{g}.cpp").into_bytes(),
            through: Vec::new(),
            made,
            fixed: Vec::new(),
        };
        let fl = OwnershipList {
            file: format!("/s/dep_{g}.h").into_bytes(),
            through: Vec::new(),
            made: Vec::new(),
            fixed,
        };
        made_ids.push(tree.store.publish_blob(&ml.to_bytes()).unwrap());
        fixed_ids.push(tree.store.publish_blob(&fl.to_bytes()).unwrap());
    }

    let mut shards = Vec::new();
    for (i, &fid) in fixed_ids.iter().enumerate() {
        shards.push((
            format!("/s/f_{i}.cpp").into_bytes(),
            synthetic_ok_shard(Digest([i as u8; 32]), decl_id, rules_id, vec![fid]),
        ));
    }
    for (i, &mid) in made_ids.iter().enumerate() {
        shards.push((
            format!("/s/m_{i}.cpp").into_bytes(),
            synthetic_ok_shard(Digest([(i + 100) as u8; 32]), decl_id, rules_id, vec![mid]),
        ));
    }

    let run_with = |parts: usize, reverse: bool| -> (Report, Peak) {
        let header = Header {
            plan: Digest([9; 32]),
            round: 1,
            declared: decl_id,
            rules: rules_id,
            image: Vec::new(),
            limit: 1000,
            locate: 16,
            plan_observers: shards.len() as u64,
            run: b"runs/0001.run".to_vec(),
        };
        let mut r = Report::new(header, &decl);
        let mut f = OwnershipFolder::with_parts(&tree.store, parts);
        let order: Vec<usize> =
            if reverse { (0..shards.len()).rev().collect() } else { (0..shards.len()).collect() };
        for pos in order {
            let (main, s) = &shards[pos];
            f.add_observer(&mut r, pos as u64, &s.observer, main, Some(s), Some(map)).unwrap();
        }
        let peak = f.finish(&mut r, 1000, &|p| shards[p as usize].0.clone()).unwrap();
        r.set_ownership_counters(peak.counters());
        (r, peak)
    };

    let (r4, peak4) = run_with(4, false);
    let (r4_rev, peak4_rev) = run_with(4, true);
    let (r1, peak1) = run_with(1, false);
    assert_eq!(r4.ownership(), r1.ownership(), "4-part spillover matches 1-part");
    assert_eq!(r4.to_json(), r4_rev.to_json(), "4-part matches reversed arrival (incl. counters)");
    assert_eq!(peak4, peak4_rev, "Peak byte counters are deterministic across arrival orders");
    assert_eq!(r4.ownership().unwrap().total_conflicts, 20 * 3 + 20, "60 splits + 20 merges");
    assert_eq!(peak4.distinct_lists, 40);
    assert!(peak4.open_files <= 4 && peak4.open_files >= 1, "{peak4:?}");
    assert_eq!(peak4.parts_used, 4, "{peak4:?}");
    assert!(peak4.meta_bytes > 0 && peak4.part_bytes > 0 && peak4.spill_bytes > 0, "{peak4:?}");
    assert!(
        peak4.part_bytes < peak1.part_bytes,
        "4-part peak bytes ({}) < 1-part peak bytes ({})",
        peak4.part_bytes,
        peak1.part_bytes
    );

    // Temp directories under `<store>/tmp/` must be cleaned up.
    let tmp = tree.store.root().join("tmp");
    if tmp.exists() {
        let mut leftover = Vec::new();
        for e in std::fs::read_dir(&tmp).unwrap().flatten() {
            if e.path().is_dir() {
                for sub in std::fs::read_dir(e.path()).unwrap().flatten() {
                    if sub.file_name().to_string_lossy().starts_with("ownership-fold-") {
                        leftover.push(sub.path());
                    }
                }
            }
        }
        assert!(leftover.is_empty(), "leftover ownership-fold temp dirs: {leftover:?}");
    }
}

// ---------------------------------------------------------------------------
// 8. End-to-end CLI: `slip verify`, `slip verify --only`, `slip rename`,
//    and `slip apply --write` refusal on an ownership conflict.

#[derive(Debug)]
struct Out {
    status: ExitStatus,
    stdout: String,
    #[expect(dead_code, reason = "printed by Debug on assertion failure")]
    stderr: String,
}

impl Out {
    fn code(&self) -> Option<i32> {
        self.status.code()
    }

    fn value(&self, key: &str) -> Option<&str> {
        self.stdout.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
    }
}

fn run_slip(dir: &Path, args: &[&str]) -> Out {
    let mut cmd = proc::program(SLIP);
    cmd.args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn slip");
    let stdout = reader(child.stdout.take().unwrap());
    let stderr = reader(child.stderr.take().unwrap());
    let status = wait_bounded(&mut child);
    Out { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }
}

fn reader(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = r.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn wait_bounded(child: &mut Child) -> ExitStatus {
    let deadline = Instant::now() + BOUND;
    let mut pause = Duration::from_millis(1);
    loop {
        if let Some(s) = child.try_wait().unwrap() {
            return s;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("slip did not finish within {BOUND:?}");
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(25));
    }
}

fn write_cdb(dir: &Path, subject: &Path, units: &[&str]) {
    let d = subject.to_str().unwrap();
    let entries: Vec<String> = units
        .iter()
        .map(|u| {
            format!(
                "{{\"directory\": \"{d}\", \"file\": \"{u}\", \"command\": \"clang++ -std=c++20 -c {u}\"}}"
            )
        })
        .collect();
    write(&dir.join("cdb.json"), &format!("[\n{}\n]\n", entries.join(",\n")));
}

#[test]
#[expect(clippy::too_many_lines, reason = "end-to-end CLI verify, --only, rename, apply --write")]
fn cli_verify_only_selection_and_apply_write_refusal() {
    // Part A: `slip verify` and `slip verify --only` on S1 hook pair.
    let tree = Tree::new(
        "cli-verify",
        &[
            ("dep/d.h", "namespace old { int hook(int); }\n"),
            ("u0.cpp", "#include \"dep/d.h\"\nint r = old::hook(1);\n"),
            ("u1.cpp", "namespace old { int hook(int x) { return x; } }\n"),
        ],
        &[("u1.cpp", "namespace fresh { int hook(int x) { return x; } }\n")],
    );
    write_cdb(&tree.base, &tree.subject, &["u0.cpp", "u1.cpp"]);
    write(&tree.base.join("declared.txt"), "relocate old => :: fresh\n");
    let subject_s = tree.subject.to_str().unwrap();
    let post_s = tree.post.to_str().unwrap();
    let dep_s = tree.subject.join("dep").to_str().unwrap().to_owned();

    let out = run_slip(&tree.base, &["parse", "--db", "cdb.json", "--store", "store", "-j", "1"]);
    assert_eq!(out.code(), Some(0), "{out:#?}");
    let plan = out.value("plan").expect("plan").to_owned();

    let out = run_slip(
        &tree.base,
        &[
            "declare",
            "--plan",
            &plan,
            "--store",
            "store",
            "--from",
            "declared.txt",
            "--out",
            "decl.bin",
            "--owned",
            subject_s,
            "--readonly",
            &dep_s,
            "--root",
            subject_s,
            "--post",
            post_s,
        ],
    );
    assert_eq!(out.code(), Some(0), "{out:#?}");

    // Full verify: 2 observers folded, 1 split conflict -> exit 1 (`not verified`).
    let out = run_slip(
        &tree.base,
        &[
            "verify",
            "--plan",
            &plan,
            "--store",
            "store",
            "-j",
            "1",
            "--round",
            "1",
            "--declared",
            "decl.bin",
            "--root",
            subject_s,
            "--post",
            post_s,
            "--report",
            "report-all.json",
        ],
    );
    assert_eq!(out.code(), Some(1), "{out:#?}");
    assert!(out.stdout.contains("ownership observers 2 of 2 conflicts 1"), "{out:#?}");
    assert!(out.stdout.contains("ownership split"), "{out:#?}");
    assert!(out.stdout.contains("verdict not verified"), "{out:#?}");
    let rep_all = json::parse(&std::fs::read(tree.base.join("report-all.json")).unwrap()).unwrap();
    assert_eq!(rep_all.get("verdict").and_then(Value::as_str), Some("not_verified"));
    let own_all = rep_all.get("ownership").expect("ownership in report JSON");
    assert_eq!(own_all.get("observers").and_then(Value::as_u64), Some(2));
    assert_eq!(
        own_all.get("conflicts").and_then(|c| c.get("total")).and_then(Value::as_u64),
        Some(1)
    );
    let counters_all = own_all.get("counters").expect("ownership.counters in verify report JSON");
    for name in [
        "verify.ownership.peak.bad_lists",
        "verify.ownership.peak.distinct_lists",
        "verify.ownership.peak.meta_bytes",
        "verify.ownership.peak.open_files",
        "verify.ownership.peak.part_bytes",
        "verify.ownership.peak.parts_used",
        "verify.ownership.peak.spill_bytes",
    ] {
        assert!(
            counters_all.get(name).and_then(Value::as_u64).is_some(),
            "missing counter {name}: {counters_all:?}"
        );
    }
    assert!(
        counters_all.get("verify.ownership.peak.meta_bytes").and_then(Value::as_u64).unwrap() > 0
    );
    assert!(
        counters_all.get("verify.ownership.peak.part_bytes").and_then(Value::as_u64).unwrap() > 0
    );
    assert!(
        counters_all.get("verify.ownership.peak.spill_bytes").and_then(Value::as_u64).unwrap() > 0
    );
    assert_eq!(
        counters_all.get("verify.ownership.peak.parts_used").and_then(Value::as_u64),
        Some(1),
        "small run sizes dynamically to 1 part, not 64"
    );

    // Selection `--only`: folding over only u0.cpp reports 1 observer and 0 conflicts -> exit 0.
    let u0_path = tree.subject.join("u0.cpp");
    let u0_s = u0_path.to_str().unwrap();
    let out = run_slip(
        &tree.base,
        &[
            "verify",
            "--plan",
            &plan,
            "--store",
            "store",
            "-j",
            "1",
            "--round",
            "2",
            "--declared",
            "decl.bin",
            "--root",
            subject_s,
            "--post",
            post_s,
            "--only",
            u0_s,
            "--report",
            "report-only.json",
        ],
    );
    assert_eq!(out.code(), Some(0), "{out:#?}");
    assert!(out.stdout.contains("ownership observers 1 of 1 conflicts 0"), "{out:#?}");
    assert!(out.stdout.contains("verdict verified"), "{out:#?}");
    let rep_only =
        json::parse(&std::fs::read(tree.base.join("report-only.json")).unwrap()).unwrap();
    assert_eq!(
        rep_only.get("ownership").and_then(|o| o.get("observers")).and_then(Value::as_u64),
        Some(1)
    );

    // Part B: `slip rename` + `slip apply --write` refusal on an ownership conflict!
    // `dep/e.h` declares `int g(int);`, `u0.cpp` calls `g(1)`, `u1.cpp` defines
    // `int f(int x) { return x; }` (no `dep/e.h`). Renaming `f` -> `g` merges
    // `f` onto the dependency's `g(int)`!
    let rtree = Tree::new(
        "cli-apply-refuse",
        &[
            ("dep/e.h", "int g(int);\n"),
            ("u0.cpp", "#include \"dep/e.h\"\nint r = g(1);\n"),
            ("u1.cpp", "int f(int x) { return x; }\n"),
        ],
        &[],
    );
    write_cdb(&rtree.base, &rtree.subject, &["u0.cpp", "u1.cpp"]);
    let rsub = rtree.subject.to_str().unwrap();
    let rdep = rtree.subject.join("dep").to_str().unwrap().to_owned();
    let u1_before = std::fs::read_to_string(rtree.subject.join("u1.cpp")).unwrap();

    // `slip rename --write` must refuse to write because the ownership fold
    // flags a Merge conflict on `g(int)`.
    let out = run_slip(
        &rtree.base,
        &[
            "rename",
            "--db",
            "cdb.json",
            "--store",
            "store",
            "-j",
            "1",
            "--owned",
            rsub,
            "--readonly",
            &rdep,
            "--from",
            "f",
            "--kind",
            "function",
            "--to",
            "g",
            "--report",
            "rename-report.json",
            "--write",
        ],
    );
    assert_eq!(out.code(), Some(1), "rename --write must refuse on ownership conflict:\n{out:#?}");
    let rep_ren =
        json::parse(&std::fs::read(rtree.base.join("rename-report.json")).unwrap()).unwrap();
    let ren_counters = rep_ren
        .get("ownership")
        .and_then(|o| o.get("counters"))
        .expect("ownership.counters in check/rename report JSON");
    assert!(
        ren_counters.get("verify.ownership.peak.meta_bytes").and_then(Value::as_u64).unwrap_or(0)
            > 0,
        "{ren_counters:?}"
    );
    assert!(
        ren_counters.get("verify.ownership.peak.part_bytes").and_then(Value::as_u64).unwrap_or(0)
            > 0,
        "{ren_counters:?}"
    );
    assert!(
        ren_counters.get("verify.ownership.peak.spill_bytes").and_then(Value::as_u64).unwrap_or(0)
            > 0,
        "{ren_counters:?}"
    );
    assert!(
        out.stdout.contains("ownership: conflicts 1, unkeyable 0"),
        "expected ownership summary line:\n{out:#?}"
    );
    assert!(out.stdout.contains("state not_verified"), "{out:#?}");
    assert_eq!(
        std::fs::read_to_string(rtree.subject.join("u1.cpp")).unwrap(),
        u1_before,
        "u1.cpp must be untouched on disk"
    );

    // Explicitly invoking `slip apply --write` on that result must ALSO refuse!
    let res_r = out.value("result").expect("result from rename").to_owned();
    let apply_out =
        run_slip(&rtree.base, &["apply", "--store", "store", "--result", &res_r, "--write"]);
    assert_eq!(
        apply_out.code(),
        Some(1),
        "slip apply --write must refuse on ownership conflict:\n{apply_out:#?}"
    );
    assert_eq!(
        std::fs::read_to_string(rtree.subject.join("u1.cpp")).unwrap(),
        u1_before,
        "u1.cpp must still be untouched after refused slip apply --write"
    );
}

// ---------------------------------------------------------------------------
// 9. Item 9: anonymous-namespace alias (`typedef` / `using`) has Linkage::None
//    at Kiln pin 040bc36bf, so `!ast.in_anonymous_namespace(rep)` in
//    `is_program_wide` is NOT equivalent and MUST stay. Two observers with
//    private unnamed-namespace typedefs of the same name must verify cleanly.

#[test]
fn item9_anonymous_namespace_alias_not_program_wide() {
    let dep = "namespace old { namespace { typedef int local_t; } }\n";
    let u0 = "#include \"dep/d.h\"\nold::local_t r0 = 1;\n";
    let u1_pre = "namespace old { namespace { typedef int local_t; } int ok() { return 1; } }\n\
                  old::local_t r1 = old::ok();\n";
    let u1_post = "namespace fresh { namespace { typedef int local_t; } int ok() { return 1; } }\n\
                   fresh::local_t r1 = fresh::ok();\n";
    let tree = Tree::new(
        "item9-anon-alias",
        &[("dep/d.h", dep), ("u0.cpp", u0), ("u1.cpp", u1_pre)],
        &[("u1.cpp", u1_post)],
    );
    let decl = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![]).unwrap();
    let params = tree.params(decl.with_files(Some(tree.files(RO))));
    let o0 = tree.observer_of("u0.cpp", &[]);
    let o1 = tree.observer_of("u1.cpp", &[]);
    tree.map(&o0);
    tree.map(&o1);
    let s0 = tree.verify_with(&o0, &params);
    let s1 = tree.verify_with(&o1, &params);
    assert_eq!(counter_value(&s0, "verify.ownership.fixed"), Some(0), "anon-ns typedef not fixed");
    assert_eq!(
        counter_value(&s1, "verify.ownership.made"),
        Some(1),
        "only ok() is made, not local_t"
    );
    let (report, _) = tree.fold_report(&params, &[(o0, s0), (o1, s1)], &[0, 1], 64);
    assert_eq!(report.verdict(), RunVerdict::Verified, "\n{}", report.to_text());
    assert_eq!(report.ownership().unwrap().total_conflicts, 0);
}

// ---------------------------------------------------------------------------
// 10. WP-150 Stage 3 follow-up: limit/total across multiple parts (kills R9 & R10).

#[test]
#[expect(clippy::too_many_lines, reason = "tests multi-part global totals, truncation, and order")]
fn limit_and_totals_across_multiple_parts() {
    let tree = Tree::new("limit-multipart", &[], &[]);
    let decl = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(&[])));
    let decl_id = content_id(&decl.to_bytes()).unwrap();
    let rules_id = decl.rules_id();
    let map = MapShard::Read { status: Status::Ok, id: Digest([0x11; 32]) };

    // Populate all 4 top-2-bit partitions (0x00.., 0x40.., 0x80.., 0xC0..),
    // each with 3 conflicts (2 splits + 1 merge) AND 3 unkeyable entries
    // (2 unkeyable made + 1 unkeyable fixed) = 12 conflicts, 12 unkeyable total.
    let mut made = Vec::new();
    let mut fixed = Vec::new();
    for part in 0u8..4 {
        let lead = part << 6;
        for j in 0u8..2 {
            let mut k = [0u8; 32];
            k[0] = lead;
            k[1] = 0x10 + j;
            let mut p = [0u8; 32];
            p[0] = lead;
            p[1] = 0x90 + j;
            made.push(MadeEntry {
                key: Digest(k),
                post: Some(Digest(p)),
                rule: 0,
                line: u64::from(part) * 10 + u64::from(j) + 1,
                column: 1,
            });
            fixed.push(FixedEntry {
                key: Digest(k),
                as_: FixedAs::T,
                line: u64::from(part) * 10 + u64::from(j) + 1,
                column: 1,
                name: format!("old::split_{part}_{j}"),
            });
        }
        // 1 merge in this partition (post lands in `lead`, key in same bucket).
        let mut mk = [0u8; 32];
        mk[0] = lead;
        mk[1] = 0x20;
        let mut mp = [0u8; 32];
        mp[0] = lead;
        mp[1] = 0x30;
        made.push(MadeEntry {
            key: Digest(mk),
            post: Some(Digest(mp)),
            rule: 0,
            line: u64::from(part) * 10 + 5,
            column: 1,
        });
        fixed.push(FixedEntry {
            key: Digest(mp),
            as_: FixedAs::M,
            line: u64::from(part) * 10 + 5,
            column: 1,
            name: format!("fresh::merge_{part}"),
        });
        // 2 unkeyable made + 1 unkeyable fixed in this partition.
        for j in 0u8..2 {
            let mut uk = [0u8; 32];
            uk[0] = lead;
            uk[1] = 0x40 + j;
            made.push(MadeEntry {
                key: Digest(uk),
                post: None,
                rule: 0,
                line: u64::from(part) * 10 + 7 + u64::from(j),
                column: 1,
            });
        }
        let mut ufk = [0u8; 32];
        ufk[0] = lead;
        ufk[1] = 0x50;
        fixed.push(FixedEntry {
            key: Digest(ufk),
            as_: FixedAs::Unkeyable,
            line: u64::from(part) * 10 + 9,
            column: 1,
            name: format!("fresh::unkeyable_{part}"),
        });
    }
    made.sort_by_key(|m| (m.key, m.post));
    fixed.sort_by_key(|f| (f.key, f.as_));

    let id_made = tree
        .store
        .publish_blob(
            &OwnershipList {
                file: b"/s/own.cpp".to_vec(),
                through: Vec::new(),
                made,
                fixed: Vec::new(),
            }
            .to_bytes(),
        )
        .unwrap();
    let id_fixed = tree
        .store
        .publish_blob(
            &OwnershipList {
                file: b"/s/dep.h".to_vec(),
                through: Vec::new(),
                made: Vec::new(),
                fixed,
            }
            .to_bytes(),
        )
        .unwrap();

    let s0 = synthetic_ok_shard(Digest([1; 32]), decl_id, rules_id, vec![id_fixed]);
    let s1 = synthetic_ok_shard(Digest([2; 32]), decl_id, rules_id, vec![id_made]);
    let shards = [(b"/s/u0.cpp".to_vec(), s0), (b"/s/u1.cpp".to_vec(), s1)];

    let run = |folder: OwnershipFolder<'_>, limit: usize, reverse: bool| -> (Report, Peak) {
        let header = Header {
            plan: Digest([9; 32]),
            round: 1,
            declared: decl_id,
            rules: rules_id,
            image: Vec::new(),
            limit: limit as u64,
            locate: 16,
            plan_observers: 2,
            run: b"runs/0001.run".to_vec(),
        };
        let mut r = Report::new(header, &decl);
        let mut f = folder;
        let order: &[usize] = if reverse { &[1, 0] } else { &[0, 1] };
        for &pos in order {
            let (main, s) = &shards[pos];
            f.add_observer(&mut r, pos as u64, &s.observer, main, Some(s), Some(map)).unwrap();
        }
        let peak = f.finish(&mut r, limit, &|p| shards[p as usize].0.clone()).unwrap();
        r.set_ownership_counters(peak.counters());
        (r, peak)
    };

    // Ground truth with limit = 100 across 1 part.
    let (r_full, _) = run(OwnershipFolder::with_parts(&tree.store, 1), 100, false);
    let own_full = r_full.ownership().unwrap();
    assert_eq!(own_full.total_conflicts, 12);
    assert_eq!(own_full.conflicts.len(), 12);
    assert_eq!(own_full.total_unkeyable, 12);
    assert_eq!(own_full.unkeyable.len(), 12);

    // Multi-part (4 parts) with limit = 5 (spans part 0 [3 items] + first 2 of part 1;
    // drops 3rd of part 1 and all of parts 2 & 3).
    let (r4, peak4) = run(OwnershipFolder::with_parts(&tree.store, 4), 5, false);
    let (r4_rev, _) = run(OwnershipFolder::with_parts(&tree.store, 4), 5, true);
    let (r1, _) = run(OwnershipFolder::with_parts(&tree.store, 1), 5, false);
    let (r_adapt, peak_adapt) =
        run(OwnershipFolder::with_target_part_bytes(&tree.store, 512), 5, false);

    assert_eq!(peak4.parts_used, 4);
    assert!(peak_adapt.parts_used >= 2, "adaptive sizing must split: {peak_adapt:?}");

    for (label, rep) in [("4-part", &r4), ("4-part-rev", &r4_rev), ("adaptive", &r_adapt)] {
        let own = rep.ownership().unwrap();
        assert_eq!(own.total_conflicts, 12, "{label}: exact global total_conflicts (kills R9)");
        assert_eq!(own.conflicts.len(), 5, "{label}: global limit=5 conflicts (kills R10)");
        assert_eq!(
            own.conflicts,
            own_full.conflicts[..5],
            "{label}: exact global-sorted prefix of conflicts (kills R10)"
        );
        assert_eq!(own.total_unkeyable, 12, "{label}: exact global total_unkeyable (kills R9)");
        assert_eq!(own.unkeyable.len(), 5, "{label}: global limit=5 unkeyable (kills R10)");
        assert_eq!(
            own.unkeyable,
            own_full.unkeyable[..5],
            "{label}: exact global-sorted prefix of unkeyable (kills R10)"
        );
        assert_eq!(own, r1.ownership().unwrap(), "{label} matches 1-part");
    }
    assert_eq!(r4.to_json(), r4_rev.to_json());

    // Limit = 0 across 4 parts: exact totals preserved, listed empty, verdict still NotVerified.
    let (r_zero, _) = run(OwnershipFolder::with_parts(&tree.store, 4), 0, false);
    assert_eq!(r_zero.verdict(), RunVerdict::NotVerified);
    let own_zero = r_zero.ownership().unwrap();
    assert_eq!(own_zero.total_conflicts, 12);
    assert!(own_zero.conflicts.is_empty());
    assert_eq!(own_zero.total_unkeyable, 12);
    assert!(own_zero.unkeyable.is_empty());
}

// ---------------------------------------------------------------------------
// 11. WP-150 Stage 3 follow-up: unkeyable `made` (`post: None`) meeting a
//     `fixed T` entry on the same key must report BOTH the Split conflict AND
//     the unkeyable made entry (kills mutant R15).

#[test]
fn unkeyable_made_meets_fixed_t_reports_both() {
    let tree = Tree::new("r15-unkeyable-made-t", &[], &[]);
    let decl = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(&[])));
    let decl_id = content_id(&decl.to_bytes()).unwrap();
    let rules_id = decl.rules_id();
    let map = MapShard::Read { status: Status::Ok, id: Digest([0x11; 32]) };

    let shared_key = Digest([0x84; 32]);
    let id_made = tree
        .store
        .publish_blob(
            &OwnershipList {
                file: b"/s/deep_own.cpp".to_vec(),
                through: Vec::new(),
                made: vec![MadeEntry { key: shared_key, post: None, rule: 0, line: 14, column: 7 }],
                fixed: Vec::new(),
            }
            .to_bytes(),
        )
        .unwrap();
    let id_fixed = tree
        .store
        .publish_blob(
            &OwnershipList {
                file: b"/s/dep/deep_dep.h".to_vec(),
                through: Vec::new(),
                made: Vec::new(),
                fixed: vec![FixedEntry {
                    key: shared_key,
                    as_: FixedAs::T,
                    line: 9,
                    column: 3,
                    name: "old::deep::X".to_owned(),
                }],
            }
            .to_bytes(),
        )
        .unwrap();

    let s0 = synthetic_ok_shard(Digest([1; 32]), decl_id, rules_id, vec![id_fixed]);
    let s1 = synthetic_ok_shard(Digest([2; 32]), decl_id, rules_id, vec![id_made]);
    let shards = [(b"/s/u0.cpp".to_vec(), s0), (b"/s/u1.cpp".to_vec(), s1)];

    for (label, parts) in [("adaptive", None), ("4-part", Some(4))] {
        for order in [&[0usize, 1][..], &[1, 0][..]] {
            let header = Header {
                plan: Digest([9; 32]),
                round: 1,
                declared: decl_id,
                rules: rules_id,
                image: Vec::new(),
                limit: 64,
                locate: 16,
                plan_observers: 2,
                run: b"runs/0001.run".to_vec(),
            };
            let mut r = Report::new(header, &decl);
            let mut f = match parts {
                Some(p) => OwnershipFolder::with_parts(&tree.store, p),
                None => OwnershipFolder::new(&tree.store),
            };
            for &pos in order {
                let (main, s) = &shards[pos];
                f.add_observer(&mut r, pos as u64, &s.observer, main, Some(s), Some(map)).unwrap();
            }
            let peak = f.finish(&mut r, 64, &|p| shards[p as usize].0.clone()).unwrap();
            r.set_ownership_counters(peak.counters());

            assert_eq!(r.verdict(), RunVerdict::NotVerified, "{label} {order:?}");
            let own = r.ownership().expect("ownership section");
            assert_eq!(
                own.total_conflicts, 1,
                "{label} {order:?}: unkeyable made must still join fixed T (kills R15)"
            );
            assert_eq!(own.conflicts[0].kind, ConflictKind::Split);
            assert_eq!(own.conflicts[0].key, shared_key);
            assert_eq!(own.conflicts[0].name, "old::deep::X");
            assert_eq!(own.conflicts[0].made_file, b"/s/deep_own.cpp");
            assert_eq!(own.conflicts[0].fixed_file, b"/s/dep/deep_dep.h");

            assert_eq!(
                own.total_unkeyable, 1,
                "{label} {order:?}: unkeyable made must also be reported as unkeyable"
            );
            assert_eq!(own.unkeyable[0].kind, UnkeyableKind::Made);
            assert_eq!(own.unkeyable[0].key, shared_key);
            assert_eq!(own.unkeyable[0].name, "");
            assert_eq!(own.unkeyable[0].file, b"/s/deep_own.cpp");
            assert_eq!(own.unkeyable[0].rule, Some(0));

            let txt = r.to_text();
            assert!(txt.contains("ownership split 8484848484848484 old::deep::X"), "{txt}");
            assert!(
                txt.contains(
                    "ownership unkeyable made 8484848484848484 /s/deep_own.cpp:14:7 rule 0"
                ),
                "{txt}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 12. WP-150 Stage 3 follow-up: adaptive part count sizing from bytes written
//     (small run uses 1 part; oversized run splits dynamically and bounds
//     per-part memory; pathological all-identical-key input terminates cleanly).

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "tests small, oversized, and all-same-key adaptive sizing"
)]
fn adaptive_part_sizing_from_bytes_written() {
    let tree = Tree::new("adaptive-parts", &[], &[]);
    let decl = Declared::new(vec![old_to_fresh()], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(&[])));
    let decl_id = content_id(&decl.to_bytes()).unwrap();
    let rules_id = decl.rules_id();
    let map = MapShard::Read { status: Status::Ok, id: Digest([0x11; 32]) };

    // Build 32 keys distributed across the digest space with both T and M matches.
    let mut made = Vec::new();
    let mut fixed = Vec::new();
    for i in 0u8..32 {
        let mut k = [0u8; 32];
        k[0] = i.wrapping_mul(8);
        k[1] = i;
        let mut p = [0u8; 32];
        p[0] = i.wrapping_mul(8).wrapping_add(3);
        p[1] = i;
        made.push(MadeEntry {
            key: Digest(k),
            post: Some(Digest(p)),
            rule: 0,
            line: u64::from(i) + 1,
            column: 1,
        });
        fixed.push(FixedEntry {
            key: Digest(k),
            as_: FixedAs::T,
            line: u64::from(i) + 1,
            column: 1,
            name: format!("old::entity_{i:02}_with_a_moderately_long_name"),
        });
    }
    made.sort_by_key(|m| (m.key, m.post));
    fixed.sort_by_key(|f| (f.key, f.as_));

    let id_made = tree
        .store
        .publish_blob(
            &OwnershipList {
                file: b"/s/own_long_path_for_sizing.cpp".to_vec(),
                through: Vec::new(),
                made,
                fixed: Vec::new(),
            }
            .to_bytes(),
        )
        .unwrap();
    let id_fixed = tree
        .store
        .publish_blob(
            &OwnershipList {
                file: b"/s/dep/dep_long_path_for_sizing.h".to_vec(),
                through: Vec::new(),
                made: Vec::new(),
                fixed,
            }
            .to_bytes(),
        )
        .unwrap();
    let s0 = synthetic_ok_shard(Digest([1; 32]), decl_id, rules_id, vec![id_fixed]);
    let s1 = synthetic_ok_shard(Digest([2; 32]), decl_id, rules_id, vec![id_made]);
    let shards = [(b"/s/u0.cpp".to_vec(), s0), (b"/s/u1.cpp".to_vec(), s1)];

    let run = |mut f: OwnershipFolder<'_>, reverse: bool| -> (Report, Peak) {
        let header = Header {
            plan: Digest([9; 32]),
            round: 1,
            declared: decl_id,
            rules: rules_id,
            image: Vec::new(),
            limit: 64,
            locate: 16,
            plan_observers: 2,
            run: b"runs/0001.run".to_vec(),
        };
        let mut r = Report::new(header, &decl);
        let order: &[usize] = if reverse { &[1, 0] } else { &[0, 1] };
        for &pos in order {
            let (main, s) = &shards[pos];
            f.add_observer(&mut r, pos as u64, &s.observer, main, Some(s), Some(map)).unwrap();
        }
        let peak = f.finish(&mut r, 64, &|p| shards[p as usize].0.clone()).unwrap();
        r.set_ownership_counters(peak.counters());
        (r, peak)
    };

    // 1. Default `OwnershipFolder::new` (4 MiB target): small run stays at 1 part (not 64!).
    let (r_def, peak_def) = run(OwnershipFolder::new(&tree.store), false);
    assert_eq!(peak_def.parts_used, 1, "small input uses 1 part: {peak_def:?}");
    assert_eq!(peak_def.open_files, 1, "small input opens 1 file: {peak_def:?}");
    assert_eq!(r_def.ownership().unwrap().total_conflicts, 32);

    // 2. Small target_part_bytes (1024 B): dynamically splits based on bytes written,
    //    reducing peak per-part memory while producing identical conflicts & deterministic Peak!
    let (r_split, peak_split) =
        run(OwnershipFolder::with_target_part_bytes(&tree.store, 1024), false);
    let (r_split_rev, peak_split_rev) =
        run(OwnershipFolder::with_target_part_bytes(&tree.store, 1024), true);
    assert_eq!(r_split.ownership(), r_def.ownership());
    assert_eq!(r_split.to_json(), r_split_rev.to_json());
    assert_eq!(peak_split, peak_split_rev);
    assert!(peak_split.parts_used >= 4, "expected dynamic split >= 4 parts: {peak_split:?}");
    assert!(
        peak_split.part_bytes < peak_def.part_bytes,
        "split part_bytes ({}) must be < single-part ({})",
        peak_split.part_bytes,
        peak_def.part_bytes
    );

    // 3. Pathological all-identical-key input exceeding target_part_bytes terminates
    //    cleanly without infinite splitting!
    let same_k = Digest([0x77; 32]);
    let mut same_shards = Vec::new();
    for i in 0u8..12 {
        let id = tree
            .store
            .publish_blob(
                &OwnershipList {
                    file: format!("/s/same_key_file_{i:02}_padding_to_exceed_target.h")
                        .into_bytes(),
                    through: Vec::new(),
                    made: Vec::new(),
                    fixed: vec![FixedEntry {
                        key: same_k,
                        as_: FixedAs::T,
                        line: u64::from(i) + 1,
                        column: 1,
                        name: format!("old::same_key_entity_with_long_display_name_{i:02}"),
                    }],
                }
                .to_bytes(),
            )
            .unwrap();
        same_shards.push((
            format!("/s/same_{i}.cpp").into_bytes(),
            synthetic_ok_shard(Digest([0x50 + i; 32]), decl_id, rules_id, vec![id]),
        ));
    }
    let id_same_made = tree
        .store
        .publish_blob(
            &OwnershipList {
                file: b"/s/same_made.cpp".to_vec(),
                through: Vec::new(),
                made: vec![MadeEntry {
                    key: same_k,
                    post: Some(same_k),
                    rule: 0,
                    line: 1,
                    column: 1,
                }],
                fixed: Vec::new(),
            }
            .to_bytes(),
        )
        .unwrap();
    same_shards.push((
        b"/s/same_m.cpp".to_vec(),
        synthetic_ok_shard(Digest([0x60; 32]), decl_id, rules_id, vec![id_same_made]),
    ));

    let header = Header {
        plan: Digest([9; 32]),
        round: 1,
        declared: decl_id,
        rules: rules_id,
        image: Vec::new(),
        limit: 64,
        locate: 16,
        plan_observers: same_shards.len() as u64,
        run: b"runs/0001.run".to_vec(),
    };
    let mut r_same = Report::new(header, &decl);
    let mut f_same = OwnershipFolder::with_target_part_bytes(&tree.store, 128);
    for (pos, (main, s)) in same_shards.iter().enumerate() {
        f_same
            .add_observer(&mut r_same, pos as u64, &s.observer, main, Some(s), Some(map))
            .unwrap();
    }
    let peak_same = f_same.finish(&mut r_same, 64, &|p| same_shards[p as usize].0.clone()).unwrap();
    assert_eq!(peak_same.parts_used, 1, "all-same-key part short-circuits without splitting");
    assert_eq!(r_same.ownership().unwrap().total_conflicts, 1);
    assert_eq!(r_same.ownership().unwrap().conflicts[0].fixed_observers, 12);
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
