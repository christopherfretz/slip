//! WP-174 package I0: guard G1 (`spec/edits.md` §4.2, §6, §10.2;
//! `docs/design/10-insertion-lexical-obligations.md` §3).
//!
//! - `g1_arguments_table`: every form of G1's arguments refuses, and the
//!   near misses do not.
//! - `g1_refuses_wa_n1_end_to_end`: re-check n's WA-n1, its five variants
//!   and the two macro forms (`tests/g1/*.cc`), with an observer whose
//!   command has `-std=c++20 -fmodule-file=…`: `slip reduce` refuses the
//!   set with `header_units` and `slip check` concludes `refused`. Without
//!   the module argument the set is accepted, and clang rejects the source
//!   (the premise; `g1_clang_probes`).
//! - `g1_check_refuses_a_set_given_whole`: an accepted set with an
//!   insertion given to `slip check --edits <file>` under a plan G1 names
//!   is an input error before apply builds anything.
//! - `g1_clang_probes`: the three probes of design 10 §3, one per error
//!   case, on every variant (rc ≠ 0 without a module argument); and with
//!   a built header unit the source compiles, the case G1 refuses. They
//!   are G1's evidence. Requires `clang++-19` on `PATH` (checked by
//!   `cargo xtask ci` preflight); panics if absent.
//! - `g1_insertions_alone`: an observer G1 names does not refuse a set of
//!   replacements only.
//! - Review o's probes (fix round 1): `g1_names_every_observer_in_plan_order`,
//!   `config_dirs_refused`, `implicit_pch_is_not_g1_but_rejected` (a pinned
//!   premise: it fails the day Kiln accepts an implicit PCH, and G1 must
//!   then be revisited) and `check_side_refuses_a_mixed_set`.

#![forbid(unsafe_code)]

mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use slip_cli::transform::guard::{self, Hit};
use slip_exec::store::{Access, Object, Store};
use slip_model::edits::{
    Claim, Edits, InsertClaim, InsertStance, Piece, Reason, Role, SCHEME as EDITS_SCHEME, Side,
    Stance, Subject, TokenRange, tiers,
};
use slip_model::editset::{Cause, EditSet, SetState};
use slip_model::formats::content_id;
use slip_model::hash::content_digest;
use slip_model::result::{State, TransformResult};
use slip_model::transform::{Ownership, Script, Transform, TransformKind};
use slip_model::transform_run::TransformRun;
use slip_model::{
    Command as Cmd, Configuration, Digest, End, FileRef, Job, Language, Observer, Origin, Outcome,
    Phase, Plan, Run, RunRecord, Shard, Status,
};
use slip_reduce::{Options, Shards, reduce};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

/// WA-n1 and its variants (re-check n): the source of each is
/// `tests/g1/<name>.cc`; `<name>.nosemi.cc` is the same without the `;`
/// after the header name (the third probe).
const VARIANTS: &[&str] = &["mid", "nl", "cnl", "brace", "sq", "semi-ls", "mac", "mac2"];

/// What WA-n1 inserts, before `int ins_t` (bound to its `int`).
const INSERTED: &[u8] = b"int INSM = 7;";

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/g1").join(name)
}

fn source(name: &str) -> Vec<u8> {
    fs::read(data(&format!("{name}.cc"))).unwrap()
}

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn scratch(name: &str) -> case_scratch::Scratch {
    case_scratch::Scratch::from_root(common::work_root, &format!("wp174-g1-{name}")).unwrap()
}

fn text(o: &Output) -> String {
    format!(
        "status {:?}\nstdout:\n{}\nstderr:\n{}",
        o.status.code(),
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

// ---------------------------------------------------------------------------
// The table

fn argv(args: &[&str]) -> Vec<Vec<u8>> {
    std::iter::once("clang++").chain(args.iter().copied()).map(|a| a.as_bytes().to_vec()).collect()
}

/// Every form of G1's arguments refuses (each alone with an ordinary
/// command), and the near misses do not.
#[test]
#[allow(clippy::too_many_lines, reason = "a table of every G1 form and near miss")]
fn g1_arguments_table() {
    const MAIN: &str = "/src/a.cpp";
    let refused: &[&[&str]] = &[
        // `-fmodule` and the families of the box.
        &["-fmodules"],
        &["-fmodules-ts"],
        &["-fmodule-file=a.pcm"],
        &["-fmodule-file=x=a.pcm"],
        &["-fmodule-map-file=m.modulemap"],
        &["-fmodule-header"],
        &["-fmodule-header=user"],
        &["-fmodule-name=m"],
        &["-fmodules-cache-path=/c"],
        &["-fmodule"],
        &["-fimplicit-module-maps"],
        &["-fimplicit-modules"],
        &["-fprebuilt-module-path=/p"],
        &["-fprebuilt-implicit-modules"],
        &["-fbuiltin-module-map"],
        &["-fcxx-modules"],
        // Exactly these.
        &["-Xclang", "-ast-dump"],
        &["-Xclang=-fmodule-file=a.pcm"],
        &["-cc1"],
        &["-include-pch", "p.pch"],
        // Files of arguments.
        &["@args.rsp"],
        &["@"],
        &["--config", "x.cfg"],
        &["--config=x.cfg"],
        // A directory clang reads `clang++.cfg` from (review o, SF-o2).
        &["--config-user-dir=d"],
        &["--config-system-dir=/etc"],
        // `-x` and `--language`, joined and separate.
        &["-x", "c++-module"],
        &["-xc++-module"],
        &["-x", "c++-module-cpp-output"],
        &["-x", "c++-header-unit-header"],
        &["-xc++-header-unit-header"],
        &["-x", "c++-user-header"],
        &["-xc++-user-header"],
        &["-x", "c++-system-header"],
        &["-xc++-system-header"],
        &["--language", "c++-module"],
        &["--language=c++-user-header"],
        // MSVC forms, `/` or `-`, any case.
        &["/headerUnit", "a.h=a.ifc"],
        &["/headerUnit:quote", "a.h=a.ifc"],
        &["/headerUnit:angle", "a.h=a.ifc"],
        &["-headerUnit", "a.h=a.ifc"],
        &["/HEADERUNIT", "a.h=a.ifc"],
        &["-headerunit:Quote", "a.h=a.ifc"],
        &["/translateInclude"],
        &["-translateInclude"],
        &["/TRANSLATEINCLUDE"],
        &["-TranslateInclude"],
        // Passed through.
        &["-Wp,-fmodule-file=a.pcm"],
        &["-Wp,-DX,-fmodules"],
        &["-Wp,-x,c++-module"],
        &["/clang:-fmodules"],
        &["-clang:-fmodule-file=a.pcm"],
        &["/clang:-x", "/clang:c++-module"],
        &["-Xpreprocessor", "-fmodule-file=a.pcm"],
        // An input spelled with a G1 extension.
        &["a.cppm"],
        &["dir/b.IXX"],
    ];
    for args in refused {
        let mut a = argv(&["-std=c++20", "-c"]);
        a.extend(args.iter().map(|x| x.as_bytes().to_vec()));
        let hit = guard::observer(&a, MAIN.as_bytes());
        assert!(hit.is_some(), "{args:?} is not refused");
        // And at the front of the command, before the ordinary arguments.
        let mut b = argv(args);
        b.extend(argv(&["-std=c++20", "-c"]).into_iter().skip(1));
        assert!(guard::observer(&b, MAIN.as_bytes()).is_some(), "{args:?} first: not refused");
    }
    // `@file` anywhere, `argv[0]` included.
    assert!(guard::observer(&[b"@cc.rsp".to_vec(), b"-c".to_vec()], MAIN.as_bytes()).is_some());
    // The main file, by its real path, in any case.
    for main in
        ["/src/m.cppm", "/src/m.ccm", "/src/m.cxxm", "/src/m.c++m", "/src/m.ixx", "/s/M.CPPM"]
    {
        assert_eq!(
            guard::observer(&argv(&["-std=c++20", "-c"]), main.as_bytes()),
            Some(Hit::MainFile(main.as_bytes().to_vec())),
            "{main}"
        );
    }
    let near: &[&[&str]] = &[
        &["-fmacro-backtrace-limit=0"],
        &["-fms-extensions"],
        &["-fno-modules"],
        &["-fno-implicit-modules"],
        &["-fmudflap"],
        &["-xc++"],
        &["-x", "c++"],
        &["-x", "c++-header"],
        &["--language=c"],
        &["-I/fmodule"],
        &["-I/src/fmodules"],
        &["-I", "/fmodules"],
        &["-DX=-fmodules"],
        &["-I/src/m.cppm/include"],
        &["-include", "/src/a.cppm.h"],
        &["-o", "a.cppm.o"],
        &["-MF", "a.cppm.d"],
        &["-Xclangx"],
        &["-cc1x"],
        &["--no-default-config"],
        &["-Wp,-MD,a.d"],
        &["/clang:-O2"],
    ];
    for args in near {
        let mut a = argv(&["-std=c++20", "-c"]);
        a.extend(args.iter().map(|x| x.as_bytes().to_vec()));
        a.push(MAIN.as_bytes().to_vec());
        assert_eq!(guard::observer(&a, MAIN.as_bytes()), None, "{args:?} is refused");
    }
}

// ---------------------------------------------------------------------------
// End to end

fn script_request(owned: &[u8]) -> (Transform, Digest) {
    let t = Transform {
        kind: TransformKind::Script,
        ownership: Ownership { owned: vec![owned.to_vec()], readonly: vec![], rebuilt: vec![] },
        indivisible: true,
        rename: None,
        batch: Vec::new(),
        script: Some(Script {
            id: d(0x44),
            file: b"/t/ins.cc".to_vec(),
            options: vec![],
            steps: 1000,
            bytes: 1000,
            depth: 64,
        }),
    };
    let id = content_id(&t.to_bytes()).unwrap();
    (t, id)
}

fn map_shard(
    obs: Digest,
    req_id: Digest,
    file: FileRef,
    claims: Vec<Claim>,
    insertions: Vec<InsertClaim>,
) -> Shard {
    let subjects = if insertions.is_empty() {
        vec![]
    } else {
        vec![Subject {
            id: d(0x10),
            rule: None,
            role: Role::Seed,
            of: vec![],
            flags: 0,
            display: "n::s".into(),
        }]
    };
    let mut edits = Edits {
        scheme: EDITS_SCHEME,
        transform: req_id,
        failure: None,
        files: vec![file.clone()],
        subjects,
        links: vec![],
        claims,
        groups: vec![],
        reports: vec![],
        changed: vec![],
        renamed: vec![],
        instances: vec![],
        insertions,
        insert_groups: vec![],
        free_in: None,
    };
    edits.normalise();
    let shard = Shard {
        observer: obs,
        phase: Phase::Map,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(vec![file]),
        counters: vec![],
        digests: None,
        verdict: None,
        edits: Some(edits),
        binding: None,
        rule_use: None,
        spellings: None,
        names: None,
        negatives: None,
        found: None,
        rebuilt_use: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        pins: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        differing_rows: None,
        outcome_digest: None,
        spelling_answers: None,
        symbols: None,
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
    shard.validate().unwrap();
    shard
}

/// WA-n1's insertion in `src`: before `int ins_t`, bound to its `int`.
fn wa_n1_insertion(src: &[u8]) -> InsertClaim {
    let at = src.windows(9).position(|w| w == b"int ins_t").unwrap() as u64;
    InsertClaim {
        file: 0,
        at,
        side: Side::Before,
        rank: 0,
        stance: InsertStance::Insert,
        token: Some(TokenRange { lo: at, hi: at + 3 }),
        pieces: vec![Piece::Literal(INSERTED.to_vec())],
        subjects: vec![d(0x10)],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    }
}

/// A store with a one-observer plan for `src` (main file `a.cc` in a
/// fresh directory), the observer's command `clang++ -std=c++20 <extra>
/// -c a.cc`, and round 1's map shard claiming `claims` and `insertions`;
/// returns the store, the plan id, the request id and the shard's bytes.
struct Round {
    root: case_scratch::Scratch,
    store: PathBuf,
    plan_id: Digest,
    req: (Transform, Digest),
    shard: Vec<u8>,
    obs: Digest,
}

fn round(
    name: &str,
    src: &[u8],
    extra: &[&str],
    claims: Vec<Claim>,
    insertions: Vec<InsertClaim>,
) -> Round {
    let root = scratch(name);
    let dir = root.join("src");
    let store_dir = root.join("store");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.cc");
    fs::write(&file, src).unwrap();
    let real_dir = fs::canonicalize(&dir).unwrap();
    let real_file = fs::canonicalize(&file).unwrap().as_os_str().as_encoded_bytes().to_vec();
    let real_dir_b = real_dir.as_os_str().as_encoded_bytes().to_vec();
    let fref =
        FileRef { path: real_file.clone(), size: src.len() as u64, content: content_digest(src) };
    let mut argv = vec![b"clang++".to_vec(), b"-std=c++20".to_vec()];
    argv.extend(extra.iter().map(|a| a.as_bytes().to_vec()));
    argv.extend([b"-c".to_vec(), real_file]);
    let cmd = Cmd { directory: real_dir_b.clone(), argv, env: vec![] };
    let obs = cmd.observer_id();
    let plan = Plan {
        closed_world: false,
        tool_slip: "slip test".into(),
        tool_kiln: slip_kiln::kiln_version().into(),
        configurations: vec![Configuration {
            name: "default".into(),
            database: FileRef {
                path: real_dir
                    .join("compile_commands.json")
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec(),
                size: 0,
                content: content_digest(b""),
            },
        }],
        observers: vec![Observer {
            id: obs,
            command: cmd,
            main: fref.clone(),
            language: Language::Cxx,
            cost_hint: 0,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        }],
        excluded: vec![],
    };
    let (req, req_id) = script_request(&real_dir_b);
    let shard = map_shard(obs, req_id, fref, claims, insertions).to_bytes();
    let store = Store::open(&store_dir, Access::Shared).unwrap();
    let plan_id = store.publish_plan(&plan.to_bytes()).unwrap();
    assert_eq!(store.publish_object(Object::Transform, &req.to_bytes()).unwrap(), req_id);
    store.publish_shard(&plan_id, Phase::Map, 1, &obs, &shard).unwrap();
    let started = 1_001u64;
    let run = RunRecord {
        run: Run {
            tool_slip: "slip test".into(),
            tool_kiln: slip_kiln::kiln_version().into(),
            plan: plan_id,
            phase: Phase::Map,
            round: 1,
            started_unix_ns: started,
            wall_ns: 1,
            cores: 1,
            workers_max: 1,
            memory_budget: 0,
            peak_rss_sum: 0,
        },
        jobs: vec![Job {
            observer: obs,
            attempt: 1,
            end: End::Completed,
            shard: None,
            queued_ns: 0,
            wall_ns: 1,
            cpu_ns: 1,
            peak_rss: 0,
            estimate: 0,
            verify: None,
        }],
    };
    store.publish_run(&plan_id, Phase::Map, 1, started, &run.to_bytes()).unwrap();
    let record = TransformRun {
        tool_slip: "slip test".into(),
        tool_kiln: slip_kiln::kiln_version().into(),
        plan: plan_id,
        round: 1,
        transform: req_id,
        edits: None,
        declared: None,
        overlay: None,
        result: None,
        started_unix_ns: started,
        wall_ns: 1,
        steps: vec![],
    };
    store.publish_transform_run(&plan_id, 1, started, &record.to_bytes()).unwrap();
    Round { root, store: store_dir, plan_id, req: (req, req_id), shard, obs }
}

fn slip(args: &[&str]) -> Output {
    proc::program(SLIP).args(args).output().unwrap()
}

fn reduce_cmd(r: &Round) -> Output {
    let plan = r.plan_id.to_string();
    slip(&["reduce", "--store", r.store.to_str().unwrap(), "--plan", &plan, "--round", "1"])
}

fn check_cmd(r: &Round, edits: &str) -> Output {
    let plan = r.plan_id.to_string();
    let store = r.store.to_str().unwrap();
    slip(&["check", "--store", store, "--plan", &plan, "--round", "1", "--edits", edits, "-j", "1"])
}

fn line<'a>(o: &'a str, prefix: &str) -> Option<&'a str> {
    o.lines().find_map(|l| l.strip_prefix(prefix)).map(str::trim)
}

fn edit_set(r: &Round, id: &str) -> EditSet {
    let store = Store::open(&r.store, Access::Shared).unwrap();
    let id = Digest::from_hex(id).unwrap();
    EditSet::from_bytes(&store.read_object(Object::EditSet, &id).unwrap().unwrap()).unwrap()
}

/// WA-n1, its five variants and the two macro forms, with an observer
/// whose command has `-fmodule-file=…`: `reduce` refuses with
/// `header_units` (status 1), naming the observer, and `check` concludes
/// `refused` (status 1) without building anything. Without the module
/// argument, the same round's set is accepted: G1 does not fire, and the
/// premise is that clang rejects the source (`g1_clang_probes`).
#[test]
fn g1_refuses_wa_n1_end_to_end() {
    for name in VARIANTS {
        let src = source(name);
        let ins = wa_n1_insertion(&src);
        let pcm = if *name == "sq" { "-fmodule-file=sq.pcm" } else { "-fmodule-file=dq.pcm" };

        let r = round(&format!("e2e-{name}"), &src, &[pcm], vec![], vec![ins.clone()]);
        let out = reduce_cmd(&r);
        assert_eq!(out.status.code(), Some(1), "{name}: {}", text(&out));
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(line(&stdout, "state "), Some("refused"), "{name}: {}", text(&out));
        assert_eq!(line(&stdout, "refused header_units "), Some("1"), "{name}: {}", text(&out));
        assert!(
            stdout.contains("refusal header_units (1 observer(s), first "),
            "{name}: {}",
            text(&out)
        );
        let set_id = line(&stdout, "edits ").expect("edits line").to_owned();
        let set = edit_set(&r, &set_id);
        assert_eq!(set.state, SetState::Refused);
        assert!(set.insertions.edits.is_empty());
        let g1: Vec<_> = set.refusals.iter().filter(|x| x.cause == Cause::HeaderUnits).collect();
        assert_eq!(g1.len(), 1, "{name}: {:?}", set.refusals);
        assert_eq!((g1[0].observers, g1[0].first.as_slice()), (1, [r.obs].as_slice()));

        let out = check_cmd(&r, &set_id);
        assert_eq!(out.status.code(), Some(1), "{name}: {}", text(&out));
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(!stdout.contains("overlay "), "{name}: apply built: {}", text(&out));
        let result = line(&stdout, "result ").expect("result line");
        let result_id = Digest::from_hex(result.split(':').next().unwrap().trim()).unwrap();
        let store = Store::open(&r.store, Access::Shared).unwrap();
        let result = TransformResult::from_bytes(
            &store.read_object(Object::Result, &result_id).unwrap().unwrap(),
        )
        .unwrap();
        assert_eq!(result.state, State::Refused, "{name}");
        assert_eq!(result.overlay, None, "{name}");
        drop(store);
        let _ = fs::remove_dir_all(&r.root);

        // No module argument: G1 does not fire (round 13's scanner reads
        // the `import` as code; clang rejects the source).
        let r = round(&format!("e2e-plain-{name}"), &src, &[], vec![], vec![ins]);
        let out = reduce_cmd(&r);
        assert_eq!(out.status.code(), Some(0), "{name}: {}", text(&out));
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(line(&stdout, "state "), Some("accepted"), "{name}: {}", text(&out));
        let _ = fs::remove_dir_all(&r.root);
    }
}

/// A set given whole (`check --edits <file>`) that G1 would refuse: an
/// accepted set with an insertion edit, reduced without the guard, under a
/// plan whose observer has `-fmodule-file=…`, is an input error (status 3)
/// that names guard G1, and no overlay is built.
#[test]
fn g1_check_refuses_a_set_given_whole() {
    let src = source("mid");
    let ins = wa_n1_insertion(&src);
    let r = round("whole", &src, &["-fmodule-file=dq.pcm"], vec![], vec![ins]);
    let shards = OneShard(r.obs, r.shard.clone());
    let scratch_dir = r.root.join("reduce-tmp");
    fs::create_dir_all(&scratch_dir).unwrap();
    let reduced =
        reduce(&r.req.0, r.req.1, r.plan_id, 1, &shards, &Options::new(scratch_dir)).unwrap();
    assert_eq!(reduced.edits.state, SetState::Accepted);
    assert_eq!(reduced.edits.insertions.edits.len(), 1);
    let file = r.root.join("set.edts");
    fs::write(&file, reduced.edits.to_bytes()).unwrap();
    let out = check_cmd(&r, file.to_str().unwrap());
    assert_eq!(out.status.code(), Some(3), "{}", text(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("refused by guard G1"), "{}", text(&out));
    assert!(stderr.contains("the argument `-fmodule-file=dq.pcm`"), "{}", text(&out));
    assert!(!String::from_utf8_lossy(&out.stdout).contains("overlay "), "{}", text(&out));
    let overlays = fs::read_dir(r.store.join("overlays")).map_or(0, Iterator::count);
    assert_eq!(overlays, 0, "an overlay was published");
    let _ = fs::remove_dir_all(&r.root);
}

/// G1 refuses a set only when it has an insertion edit: an observer G1
/// names leaves a set of replacements alone (`slip reduce` accepts it).
#[test]
fn g1_insertions_alone() {
    let src = b"int a;\nint b;\n";
    let rep = Claim {
        file: 0,
        lo: 4,
        hi: 5,
        stance: Stance::Replace,
        pieces: vec![Piece::Literal(b"c".to_vec())],
        subjects: vec![],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let r = round("alone", src, &["-fmodules"], vec![rep], vec![]);
    let out = reduce_cmd(&r);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(line(&String::from_utf8_lossy(&out.stdout), "state "), Some("accepted"));
    let _ = fs::remove_dir_all(&r.root);
}

struct OneShard(Digest, Vec<u8>);

impl Shards for OneShard {
    fn open(&self, _: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.1.clone()))
    }
    fn len(&self) -> usize {
        1
    }
    fn observer(&self, _: usize) -> Digest {
        self.0
    }
}

// ---------------------------------------------------------------------------
// The clang probes

const CLANG: &str = "clang++-19";

fn clang(dir: &Path, args: &[&str]) -> Output {
    oracle::oracle().compile().current_dir(dir).args(args).output().unwrap()
}

/// Design 10 §3's three error cases, on every variant, without a module
/// argument: (1) the header is not found ("file not found"); (2) it is
/// found and no module is known for it (`err_header_import_not_header_unit`);
/// (3) no `;` ends the import (an error whatever is known: "expected ';'
/// after module name"). Each is rc ≠ 0. And the converse: with the header
/// unit built and `-fmodule-file=…`, the source compiles (rc 0), the case
/// G1 refuses. `clang++-19` is a gate prerequisite checked by `cargo xtask ci` preflight.
#[test]
fn g1_clang_probes() {
    assert!(
        oracle::oracle().compile().arg("--version").output().is_ok_and(|o| o.status.success()),
        "`{CLANG}` is required (checked by `cargo xtask ci` preflight)"
    );
    let root = scratch("clang");
    let none = root.join("none");
    let hdr = root.join("hdr");
    fs::create_dir_all(&none).unwrap();
    fs::create_dir_all(&hdr).unwrap();
    for h in ["a\".h", "a'.h"] {
        fs::write(hdr.join(h), "int hdr;\n").unwrap();
    }
    for (h, pcm) in [("a\".h", "dq.pcm"), ("a'.h", "sq.pcm")] {
        let o =
            clang(&hdr, &["-std=c++20", "-fmodule-header=user", "-xc++-user-header", h, "-o", pcm]);
        assert!(o.status.success(), "building {pcm}: {}", text(&o));
    }
    let syntax = |dir: &Path, file: &str, extra: &[&str]| {
        let mut a = vec!["-std=c++20", "-fsyntax-only", "-I."];
        a.extend_from_slice(extra);
        a.push(file);
        clang(dir, &a)
    };
    for name in VARIANTS {
        for dir in [&none, &hdr] {
            for f in [format!("{name}.cc"), format!("{name}.nosemi.cc")] {
                fs::copy(data(&f), dir.join(&f)).unwrap();
            }
        }
        let src = format!("{name}.cc");
        let nosemi = format!("{name}.nosemi.cc");
        let cases = [
            ("1: not found", syntax(&none, &src, &[]), "file not found"),
            ("2: no module", syntax(&hdr, &src, &[]), "not known to be a header unit"),
            ("3: no `;`", syntax(&hdr, &nosemi, &[]), "expected ';' after module name"),
        ];
        for (case, o, diagnostic) in cases {
            assert_ne!(o.status.code(), Some(0), "{name} case {case}: {}", text(&o));
            assert!(
                String::from_utf8_lossy(&o.stderr).contains(diagnostic),
                "{name} case {case}: no `{diagnostic}`: {}",
                text(&o)
            );
        }
        let pcm = if *name == "sq" { "-fmodule-file=sq.pcm" } else { "-fmodule-file=dq.pcm" };
        let o = syntax(&hdr, &src, &[pcm]);
        assert_eq!(o.status.code(), Some(0), "{name} with {pcm}: {}", text(&o));
    }
    let _ = fs::remove_dir_all(&root);
}

/// Design 10 §3 acceptance 4: how many observers of the LLVM corpus plan
/// G1 names (expected 0). Ignored (it needs the corpus): run with
/// `SLIP_CORPUS_DIR=/build/slip-helper/corpus cargo test -p slip_cli --test
/// g1 -- --ignored g1_corpus_count --nocapture`. It plans the corpus's
/// compilation database as `cargo xtask census` does (`slip plan --db`)
/// into a scratch store and prints `g1 <named> of <observers> observers`
/// with each named observer's main file and hit.
#[test]
#[ignore = "needs the corpus ($SLIP_CORPUS_DIR)"]
fn g1_corpus_count() {
    let corpus = PathBuf::from(std::env::var_os("SLIP_CORPUS_DIR").expect("SLIP_CORPUS_DIR"));
    let db = corpus.join("llvm/build/compile_commands.json");
    assert!(db.is_file(), "{} is not a file", db.display());
    let root = scratch("corpus");
    let store_dir = root.join("store");
    let out = slip(&["plan", "--db", db.to_str().unwrap(), "--store", store_dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let plan_id = Digest::from_hex(line(&stdout, "plan ").expect("plan line")).unwrap();
    let store = Store::open(&store_dir, Access::Shared).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
    let hits = guard::hits(&plan);
    for (i, hit) in &hits {
        let main = String::from_utf8_lossy(&plan.observers[*i].main.path);
        println!("g1 names {main}: {}", hit.describe());
    }
    println!("g1 {} of {} observers (plan {plan_id})", hits.len(), plan.observers.len());
    drop(store);
    let _ = fs::remove_dir_all(&root);
    assert!(hits.is_empty(), "G1 names {} observer(s) of the corpus plan", hits.len());
}

// ---------------------------------------------------------------------------
// Review o of I0 (fix round 1): its four probes, as permanent tests

/// An observer of `/src` with command `argv` and main file `main`, for a
/// plan held in memory (G1 reads the plan alone).
fn plain_observer(argv: &[&str], main: &str) -> Observer {
    let cmd = Cmd {
        directory: b"/src".to_vec(),
        argv: argv.iter().map(|a| a.as_bytes().to_vec()).collect(),
        env: vec![],
    };
    Observer {
        id: cmd.observer_id(),
        command: cmd,
        language: Language::Cxx,
        main: FileRef { path: main.as_bytes().to_vec(), size: 1, content: content_digest(b"x") },
        cost_hint: 0,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    }
}

fn plain_plan(observers: Vec<Observer>) -> Plan {
    Plan {
        closed_world: false,
        tool_slip: "slip test".into(),
        tool_kiln: "kiln test".into(),
        configurations: vec![Configuration {
            name: "default".into(),
            database: FileRef {
                path: b"/src/compile_commands.json".to_vec(),
                size: 0,
                content: content_digest(b""),
            },
        }],
        observers,
        excluded: vec![],
    }
}

/// SF-o3 (kills O1, O2, O4): G1 names every observer of the plan, not the
/// first only, in plan order, and counts them. The plan: plain,
/// `-fmodules`, plain, a `.cppm` main file.
#[test]
fn g1_names_every_observer_in_plan_order() {
    let p = plain_plan(vec![
        plain_observer(&["clang++", "-std=c++20", "-c", "/src/a.cpp"], "/src/a.cpp"),
        plain_observer(&["clang++", "-std=c++20", "-fmodules", "-c", "/src/b.cpp"], "/src/b.cpp"),
        plain_observer(&["clang++", "-std=c++20", "-c", "/src/c.cpp"], "/src/c.cpp"),
        plain_observer(&["clang++", "-std=c++20", "-c", "/src/m.cppm"], "/src/m.cppm"),
    ]);
    let hits = guard::hits(&p);
    assert_eq!(
        hits,
        [(1, Hit::Argument(b"-fmodules".to_vec())), (3, Hit::MainFile(b"/src/m.cppm".to_vec())),]
    );
    let g = guard::header_units(&p).expect("G1 names two observers");
    assert_eq!(g.observers, 2);
    assert_eq!(g.first, [p.observers[1].id, p.observers[3].id]);
}

/// SF-o2: `--config-user-dir=<d>` and `--config-system-dir=<d>` make clang
/// 19 read `<d>/clang++.cfg`, a file of arguments, as `--config` does, so
/// G1 refuses every argument that starts with `--config`. The clang half
/// is the evidence: with a `clang++.cfg` holding `-fmodule-file=…`, WA-n1's
/// source compiles (rc 0) through either flag, the case G1 exists to
/// refuse. Requires `clang++-19` on `PATH` (checked by `cargo xtask ci`
/// preflight); panics if absent.
#[test]
fn config_dirs_refused() {
    let mut passed = Vec::new();
    for a in ["--config-user-dir=d", "--config-system-dir=/etc"] {
        let argv: Vec<Vec<u8>> = ["clang++", "-std=c++20", a, "-c", "/src/a.cpp"]
            .iter()
            .map(|x| x.as_bytes().to_vec())
            .collect();
        if guard::observer(&argv, b"/src/a.cpp") != Some(Hit::Argument(a.as_bytes().to_vec())) {
            passed.push(a);
        }
    }
    assert!(passed.is_empty(), "G1 lets pass: {passed:?}");
    assert!(
        oracle::oracle().compile().arg("--version").output().is_ok_and(|o| o.status.success()),
        "`{CLANG}` is required (checked by `cargo xtask ci` preflight)"
    );
    let root = scratch("cfg").canonicalized().unwrap();
    fs::write(root.join("a\".h"), "int hdr;\n").unwrap();
    fs::copy(data("mid.cc"), root.join("mid.cc")).unwrap();
    let o = clang(
        &root,
        &["-std=c++20", "-fmodule-header=user", "-xc++-user-header", "a\".h", "-o", "dq.pcm"],
    );
    assert!(o.status.success(), "{}", text(&o));
    fs::create_dir_all(root.join("d")).unwrap();
    fs::write(root.join("d/clang++.cfg"), format!("-fmodule-file={}/dq.pcm\n", root.display()))
        .unwrap();
    // The premise is clang reading `d/clang++.cfg`, so this run is the one
    // that may read configuration files (`oracle::user_config_premise`).
    let syntax = |extra: &[&str]| {
        let mut a = vec!["-std=c++20", "-fsyntax-only", "-I."];
        a.extend_from_slice(extra);
        a.push("mid.cc");
        oracle::oracle().user_config_premise().current_dir(&root).args(&a).output().unwrap()
    };
    let base = syntax(&[]);
    assert_ne!(base.status.code(), Some(0), "premise: {}", text(&base));
    for a in ["--config-user-dir=d".to_owned(), format!("--config-system-dir={}/d", root.display())]
    {
        let o = syntax(&[&a]);
        assert_eq!(o.status.code(), Some(0), "{a}: {}", text(&o));
    }
    let _ = fs::remove_dir_all(&root);
}

/// SF-o1: a pinned premise. `-include p.h` with `p.h.pch` (or a `p.h.gch`
/// holding a PCH) next to it, the PCH built with `-fmodule-file=…`, makes
/// clang know the header unit: WA-n1's source compiles (rc 0). G1 does
/// not name the command (it reads arguments, not the file system), and
/// `slip plan` keeps it as an observer. It is safe today only because
/// Kiln's driver makes clang's probe and rejects the observer
/// (`drv_front_end_unsupported`, `-include-pch`): `slip units` reports the
/// pre-image rejected, so the observer is unparsed and the run
/// `incomplete` unless `--allow-unparsed` (`spec/edits.md` §4.2).
///
/// THE DAY KILN ACCEPTS THIS OBSERVER, THIS TEST FAILS, AND G1 MUST BE
/// REVISITED: G1 would then have to refuse an implicit PCH (read the file
/// system beside `-include`), or the redesign (design 10) must have
/// landed. Do not "fix" this test by changing its expectation.
///
/// The same command without `-include` is not parsed cleanly by Kiln
/// either (`diagnosed`): no module is known, so the `import` does not
/// compile. That is the premise for the routes no plan records (default
/// configuration files, the environment), which Kiln does not read.
#[test]
fn implicit_pch_is_not_g1_but_rejected() {
    assert!(
        oracle::oracle().compile().arg("--version").output().is_ok_and(|o| o.status.success()),
        "`{CLANG}` is required (checked by `cargo xtask ci` preflight)"
    );
    for suffix in ["pch", "gch"] {
        let root = scratch(&format!("pch-{suffix}")).canonicalized().unwrap();
        fs::write(root.join("a\".h"), "int hdr;\n").unwrap();
        fs::write(root.join("p.h"), "import <a\".h>;\nint p;\n").unwrap();
        fs::copy(data("mid.cc"), root.join("mid.cc")).unwrap();
        let o = clang(
            &root,
            &["-std=c++20", "-fmodule-header=user", "-xc++-user-header", "a\".h", "-o", "dq.pcm"],
        );
        assert!(o.status.success(), "{}", text(&o));
        let pch = format!("p.h.{suffix}");
        let o = clang(
            &root,
            &["-std=c++20", "-I.", "-fmodule-file=dq.pcm", "-xc++-header", "p.h", "-o", &pch],
        );
        assert!(o.status.success(), "{}", text(&o));
        let o = clang(&root, &["-std=c++20", "-I.", "-include", "p.h", "-fsyntax-only", "mid.cc"]);
        assert_eq!(o.status.code(), Some(0), "{suffix}: clang compiles WA-n1: {}", text(&o));
        let with: &[&str] = &["clang++", "-std=c++20", "-I.", "-include", "p.h", "-c", "mid.cc"];
        let without: &[&str] = &["clang++", "-std=c++20", "-I.", "-c", "mid.cc"];
        for (n, (case, args)) in
            [("with -include", with), ("without -include", without)].into_iter().enumerate()
        {
            let argv: Vec<Vec<u8>> = args.iter().map(|x| x.as_bytes().to_vec()).collect();
            let main = root.join("mid.cc");
            assert_eq!(
                guard::observer(&argv, main.as_os_str().as_encoded_bytes()),
                None,
                "{suffix} {case}: G1 names it"
            );
            let db = format!(
                "[{{\"directory\": \"{}\", \"file\": \"mid.cc\", \"arguments\": [{}]}}]",
                root.display(),
                args.iter().map(|a| format!("\"{a}\"")).collect::<Vec<_>>().join(", ")
            );
            fs::write(root.join("cc.json"), db).unwrap();
            let store = root.join(format!("store-{n}"));
            let db = root.join("cc.json");
            let out =
                slip(&["plan", "--db", db.to_str().unwrap(), "--store", store.to_str().unwrap()]);
            assert_eq!(out.status.code(), Some(0), "{suffix} {case}: {}", text(&out));
            let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
            assert_eq!(line(&stdout, "observers "), Some("1"), "{suffix} {case}: {}", text(&out));
            let plan_id = line(&stdout, "plan ").expect("plan line").to_owned();
            let out = slip(&["units", "--plan", &plan_id, "--store", store.to_str().unwrap()]);
            let stderr = String::from_utf8_lossy(&out.stderr);
            // With the `-include`: Kiln's PCH probe, then the refusal of
            // `-include-pch`. Without it: Kiln parses the source, the
            // `import` has no module, and the shard is `diagnosed`. Both are
            // unparsed observers (`check`: any shard that is not `ok`).
            let unparsed = if n == 0 {
                stderr.contains("the pre-image is rejected")
            } else {
                stderr.contains("the pre-image is diagnosed")
                    || stderr.contains("the pre-image is rejected")
            };
            assert!(
                unparsed,
                "{suffix} {case}: Kiln parses the observer; revisit G1 (spec/edits.md §4.2): {}",
                text(&out)
            );
        }
        let _ = fs::remove_dir_all(&root);
    }
}

/// SF-o4 (kills O3): `check`'s side of G1 refuses a whole set that has a
/// replacement as well as an insertion edit.
#[test]
fn check_side_refuses_a_mixed_set() {
    let src = source("mid");
    let ins = wa_n1_insertion(&src);
    let rep = Claim {
        file: 0,
        lo: 4,
        hi: 5,
        stance: Stance::Replace,
        pieces: vec![Piece::Literal(b"y".to_vec())],
        subjects: vec![],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let (req, req_id) = script_request(b"/src");
    let fref = FileRef {
        path: b"/src/a.cc".to_vec(),
        size: src.len() as u64,
        content: content_digest(&src),
    };
    let p = plain_plan(vec![plain_observer(
        &["clang++", "-std=c++20", "-fmodule-file=dq.pcm", "-c", "/src/a.cc"],
        "/src/a.cc",
    )]);
    let obs = p.observers[0].id;
    let shard = map_shard(obs, req_id, fref, vec![rep], vec![ins]).to_bytes();
    let dir = scratch("mixed");
    let reduced =
        reduce(&req, req_id, d(9), 1, &OneShard(obs, shard), &Options::new(dir.to_path_buf()))
            .unwrap();
    assert_eq!(reduced.edits.state, SetState::Accepted);
    assert_eq!((reduced.edits.edits.len(), reduced.edits.insertions.edits.len()), (1, 1));
    let why = guard::refuses_set(&p, &reduced.edits).expect("check lets a mixed set pass");
    assert!(why.contains("the argument `-fmodule-file=dq.pcm`"), "{why}");
    let _ = fs::remove_dir_all(&dir);
}

/// Re-check p, SF-p1 (kills P2): `check`'s side of G1 refuses a set when
/// the plan's only G1 hit is a module-unit main file (no argument).
#[test]
fn check_side_refuses_a_main_file_hit() {
    let src = source("mid");
    let ins = wa_n1_insertion(&src);
    let (req, req_id) = script_request(b"/src");
    let fref = FileRef {
        path: b"/src/a.cc".to_vec(),
        size: src.len() as u64,
        content: content_digest(&src),
    };
    let p = plain_plan(vec![
        plain_observer(&["clang++", "-std=c++20", "-c", "/src/a.cc"], "/src/a.cc"),
        plain_observer(&["clang++", "-std=c++20", "-c", "/src/m.cppm"], "/src/m.cppm"),
    ]);
    let obs = p.observers[0].id;
    let shard = map_shard(obs, req_id, fref, vec![], vec![ins]).to_bytes();
    let dir = scratch("p-main");
    let reduced =
        reduce(&req, req_id, d(9), 1, &OneShard(obs, shard), &Options::new(dir.to_path_buf()))
            .unwrap();
    assert_eq!(reduced.edits.state, SetState::Accepted);
    let why = guard::refuses_set(&p, &reduced.edits).expect("check lets a main-file hit pass");
    assert!(why.contains("the main file `/src/m.cppm`"), "{why}");
    let _ = fs::remove_dir_all(&dir);
}

// Re-check q (I0 fix round 3): the check side leaves replacements alone, and
// names the first hit and counts every hit for each route.

/// Re-check q (kills Q8): `check`'s side of G1 leaves a set of replacements
/// alone, under a plan G1 names (`spec/edits.md` §4.2: "at least one
/// `insert` edit"); `g1_insertions_alone` covers the reduce side only.
#[test]
fn check_side_leaves_replacements_alone() {
    let src = source("mid");
    let rep = Claim {
        file: 0,
        lo: 4,
        hi: 5,
        stance: Stance::Replace,
        pieces: vec![Piece::Literal(b"y".to_vec())],
        subjects: vec![],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let (req, req_id) = script_request(b"/src");
    let fref = FileRef {
        path: b"/src/a.cc".to_vec(),
        size: src.len() as u64,
        content: content_digest(&src),
    };
    let p = plain_plan(vec![
        plain_observer(&["clang++", "-std=c++20", "-fmodules", "-c", "/src/a.cc"], "/src/a.cc"),
        plain_observer(&["clang++", "-std=c++20", "-c", "/src/m.cppm"], "/src/m.cppm"),
    ]);
    let obs = p.observers[0].id;
    let shard = map_shard(obs, req_id, fref, vec![rep], vec![]).to_bytes();
    let dir = scratch("q-reps");
    let reduced =
        reduce(&req, req_id, d(9), 1, &OneShard(obs, shard), &Options::new(dir.to_path_buf()))
            .unwrap();
    assert_eq!(reduced.edits.state, SetState::Accepted);
    assert_eq!((reduced.edits.edits.len(), reduced.edits.insertions.edits.len()), (1, 0));
    assert_eq!(guard::refuses_set(&p, &reduced.edits), None);
    let _ = fs::remove_dir_all(&dir);
}

/// Re-check q (kills Q3, Q4, Q5, Q6, Q7): `check`'s side of G1 for every
/// route of `observer`, each the only hit after a plain observer, and with
/// several hits it names the first in plan order and counts them all.
#[test]
fn check_side_every_route_first_and_count() {
    let src = source("mid");
    let ins = wa_n1_insertion(&src);
    let (req, req_id) = script_request(b"/src");
    let fref = FileRef {
        path: b"/src/a.cc".to_vec(),
        size: src.len() as u64,
        content: content_digest(&src),
    };
    let plain = plain_observer(&["clang++", "-std=c++20", "-c", "/src/a.cc"], "/src/a.cc");
    let obs = plain.id;
    let shard = map_shard(obs, req_id, fref, vec![], vec![ins]).to_bytes();
    let dir = scratch("q-routes");
    let reduced =
        reduce(&req, req_id, d(9), 1, &OneShard(obs, shard), &Options::new(dir.to_path_buf()))
            .unwrap();
    assert_eq!(reduced.edits.state, SetState::Accepted);
    let routes: &[(&[&str], &str, &str)] = &[
        (
            &["clang++", "-x", "c++-module", "-c", "/src/b.cc"],
            "/src/b.cc",
            "the argument `-x c++-module`",
        ),
        (&["@cc.rsp", "-c", "/src/b.cc"], "/src/b.cc", "the argument `@cc.rsp`"),
        (&["clang++", "-c", "/src/l.cppm"], "/src/b.cc", "the main file `/src/l.cppm`"),
        (&["clang++", "-c", "/src/m.ixx"], "/src/m.ixx", "the main file `/src/m.ixx`"),
    ];
    for (argv, main, want) in routes {
        let p = plain_plan(vec![plain.clone(), plain_observer(argv, main)]);
        let why =
            guard::refuses_set(&p, &reduced.edits).unwrap_or_else(|| panic!("{argv:?} passes"));
        assert!(why.contains(want), "{argv:?}: {why}");
        assert!(why.contains("1 observer(s)"), "{argv:?}: {why}");
    }
    // Three hits: the first in plan order is named, all three are counted.
    let p = plain_plan(vec![
        plain.clone(),
        plain_observer(&["clang++", "-c", "/src/m.cppm"], "/src/m.cppm"),
        plain_observer(&["clang++", "-fmodules", "-c", "/src/b.cc"], "/src/b.cc"),
        plain_observer(&["clang++", "-x", "c++-module", "-c", "/src/c.cc"], "/src/c.cc"),
    ]);
    let why = guard::refuses_set(&p, &reduced.edits).expect("three hits pass");
    assert!(why.contains("3 observer(s)"), "{why}");
    assert!(why.contains("the main file `/src/m.cppm`"), "{why}");
    assert!(why.contains(&format!("first {} (/src/m.cppm:", p.observers[1].id)), "{why}");
    let _ = fs::remove_dir_all(&dir);
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
