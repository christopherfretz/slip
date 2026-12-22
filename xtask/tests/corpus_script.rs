//! Integration tests for `cargo xtask corpus script`: target-dir
//! handling, and the exit status and residue of a whole run with a
//! stand-in `slip`.

#![cfg(target_os = "linux")]

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::Fixture;
use slip_exec::store::{Access, Object, Store};
use slip_model::Digest;
use slip_model::edits::Reason;
use slip_model::editset::{Cause, EditSet, Refusal, SetState};
use slip_model::hash::content_digest;
use slip_model::json;
use slip_model::overlay::{Content, Overlay, OverlayFile};
use slip_model::result::{self, Category, Residue, RunVerdict, State, Tally, TransformResult};
use xtask::corpus::migrate::{Env, Failure};
use xtask::corpus::script::{self, Options};

#[test]
fn corpus_script_builds_slip_into_env_target_dir_not_checkout_target() {
    let f = Fixture::empty("script-target-dir");

    // Minimal Cargo workspace with a `slip_cli` crate (`bin = "slip"`) whose
    // binary records its own executable path and exits non-zero so `stages`
    // stops right after invoking `slip plan`.
    f.write("ws/Cargo.toml", "[workspace]\nmembers = [\"crates/slip_cli\"]\nresolver = \"2\"\n");
    f.write(
        "ws/crates/slip_cli/Cargo.toml",
        "[package]\nname = \"slip_cli\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
         [[bin]]\nname = \"slip\"\npath = \"src/main.rs\"\n",
    );
    f.write(
        "ws/crates/slip_cli/src/main.rs",
        "fn main() {\n\
             let exe = std::env::current_exe().unwrap();\n\
             eprintln!(\"SCRIPT_SLIP_EXE={}\", exe.display());\n\
             std::process::exit(42);\n\
         }\n",
    );

    // Minimal corpus & target metadata.
    f.write(
        "ws/kiln/scripts/oss/projects.toml",
        "[mini]\nurl = \"https://example.org/mini.git\"\ntag = \"v1.0\"\n",
    );
    f.write(
        "ws/bench/corpora.toml",
        "[mini]\n\
         kiln = \"mini\"\n\
         cxx_std = 20\n\
         build_type = \"Release\"\n\
         c_compiler = \"sh\"\n\
         cxx_compiler = \"sh\"\n\
         configure = []\n\
         generate = [\"gen\"]\n",
    );
    f.write(
        "ws/bench/targets.toml",
        "[mini-script]\n\
         corpus = \"mini\"\n\
         from = \"a\"\n\
         to = \"b\"\n\
         owned = [\"src\"]\n\
         tier = \"manual\"\n\
         state = \"planned\"\n",
    );

    // Minimal configured corpus directory (`src/` + `build/compile_commands.json`).
    let corpus_root = f.path("corpus");
    let src_dir = corpus_root.join("mini/src");
    let build_dir = corpus_root.join("mini/build");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&build_dir).unwrap();
    let unit = src_dir.join("a.cpp");
    fs::write(&unit, "int a = 1;\n").unwrap();
    let db = format!(
        "[{{\"directory\":\"{}\",\"file\":\"{}\",\"arguments\":[\"c++\",\"-c\",\"{}\"]}}]\n",
        build_dir.display(),
        unit.display(),
        unit.display(),
    );
    fs::write(build_dir.join("compile_commands.json"), db).unwrap();

    // Minimal transform file.
    let transform = f.path("transform.cpp");
    fs::write(&transform, "// transform\n").unwrap();

    // Separate custom CARGO_TARGET_DIR outside the checkout.
    let custom_td = f.path("custom-target");
    fs::create_dir_all(&custom_td).unwrap();

    let ws = f.path("ws").canonicalize().unwrap();
    let custom_td_canon = custom_td.canonicalize().unwrap();
    let work = f.path("work");

    let opts = Options {
        target: "mini-script".to_owned(),
        transform,
        work: Some(work),
        slip: None,
        ..Options::default()
    };
    let env = Env {
        corpus_dir: Some(corpus_root.into_os_string()),
        target_dir: Some(custom_td.clone().into_os_string()),
        path: std::env::var_os("PATH"),
        probe_cache: None,
    };

    let mut out = Vec::new();
    let err =
        script::run(&ws, &opts, &env, &mut out).expect_err("stub slip exits 42 on `slip plan`");
    let msg = match err {
        Failure::Error(m) => m,
        Failure::Usage(m) => panic!("unexpected usage error: {m}"),
    };
    assert!(msg.contains("42"), "expected stub slip exit 42, got: {msg}");

    // `corpus script` must NEVER build into `<checkout>/target` when
    // `CARGO_TARGET_DIR` (`env.target_dir`) is set.
    let checkout_target = ws.join("target");
    assert!(
        !checkout_target.exists(),
        "corpus script built into checkout target directory {}",
        checkout_target.display()
    );

    // Instead, it must build and invoke `slip` under `custom_td`.
    let expected_slip: PathBuf = custom_td_canon.join("release").join("slip");
    assert!(
        expected_slip.is_file(),
        "expected slip built at {}, but it does not exist",
        expected_slip.display()
    );
    let plan_log = fs::read_to_string(f.path("work/plan.log")).unwrap();
    let expected_marker = format!("SCRIPT_SLIP_EXE={}", expected_slip.display());
    assert!(
        plan_log.contains(&expected_marker),
        "expected plan.log to show `{expected_marker}`, got:\n{plan_log}"
    );
}

/// The minimal workspace and configured corpus of a target with no
/// tests (`mini-script`): returns the workspace and the corpus root.
fn mini(f: &Fixture) -> (PathBuf, PathBuf) {
    f.write(
        "ws/kiln/scripts/oss/projects.toml",
        "[mini]\nurl = \"https://example.org/mini.git\"\ntag = \"v1.0\"\n",
    );
    f.write(
        "ws/bench/corpora.toml",
        "[mini]\nkiln = \"mini\"\ncxx_std = 20\nbuild_type = \"Release\"\n\
         c_compiler = \"sh\"\ncxx_compiler = \"sh\"\nconfigure = []\ngenerate = [\"gen\"]\n",
    );
    f.write(
        "ws/bench/targets.toml",
        "[mini-script]\ncorpus = \"mini\"\nfrom = \"a\"\nto = \"b\"\nowned = [\"src\"]\n\
         tier = \"manual\"\nstate = \"planned\"\n",
    );
    let root = f.path("corpus");
    let src = root.join("mini/src");
    let build = root.join("mini/build");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&build).unwrap();
    let unit = src.join("a.cpp");
    fs::write(&unit, "int a = 1;\n").unwrap();
    let db = format!(
        "[{{\"directory\":\"{}\",\"file\":\"{}\",\"arguments\":[\"c++\",\"-c\",\"{}\"]}}]\n",
        build.display(),
        unit.display(),
        unit.display(),
    );
    fs::write(build.join("compile_commands.json"), db).unwrap();
    (f.path("ws").canonicalize().unwrap(), root)
}

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

/// A store holding the records of one `check`: an edit set with one
/// refusal and a `verified_with_residue` result with one `mention`
/// residue and one failed run. Returns the edit set and result ids.
fn records(store: &Path) -> (Digest, Digest) {
    let st = Store::open(store, Access::Exclusive).unwrap();
    let set = EditSet {
        scheme: 1,
        plan: d(1),
        round: 1,
        transform: d(0x22),
        basis: d(3),
        state: SetState::Refused,
        files: Vec::new(),
        subjects: Vec::new(),
        rules: Vec::new(),
        edits: Vec::new(),
        groups: Vec::new(),
        changed: Vec::new(),
        kept: Vec::new(),
        unresolved: Vec::new(),
        refusals: vec![Refusal {
            cause: Cause::NoEdit,
            file: None,
            lo: 0,
            hi: 0,
            reason: Reason::None,
            subject: None,
            display: None,
            macro_site: None,
            other: None,
            observers: 0,
            first: Vec::new(),
        }],
        reports: Vec::new(),
        failures: Vec::new(),
        unparsed: Vec::new(),
        counters: Vec::new(),
        instances: Vec::new(),
        unresolved_reasons: Vec::new(),
        insertions: slip_model::editset::SetInsertions::default(),
        pins: Vec::new(),
        residue: Vec::new(),
        flat: None,
    };
    let set_id = st.publish_object(Object::EditSet, &set.to_bytes()).unwrap();
    let (pre, post) = ("int a = 1;\n", "int b = 1;\n");
    st.publish_blob(post.as_bytes()).unwrap();
    let o = Overlay {
        edits: set_id,
        files: vec![OverlayFile {
            path: b"/s/a.cpp".to_vec(),
            pre: Content { size: pre.len() as u64, content: content_digest(pre.as_bytes()) },
            post: Content { size: post.len() as u64, content: content_digest(post.as_bytes()) },
            spans: Vec::new(),
        }],
        spellings: Vec::new(),
        heads: Vec::new(),
        spelling_roles: Vec::new(),
        residue: Vec::new(),
    };
    let overlay = st.publish_object(Object::Overlay, &o.to_bytes()).unwrap();
    let res = TransformResult {
        unparsed_observers: Vec::new(),
        allowance_unused: Vec::new(),
        unverified_by_unparsed: Vec::new(),
        scheme: 1,
        plan: d(1),
        round: 1,
        transform: d(0x22),
        edits: set_id,
        declared: Some(d(0x44)),
        overlay: Some(overlay),
        state: State::VerifiedWithResidue,
        partial: false,
        allow_unparsed: false,
        verdict: Some(RunVerdict::Verified),
        tally: Tally { selected: 1, verified: 1, failed_runs: 1, ..Tally::default() },
        agreement: Vec::new(),
        unused: Vec::new(),
        spellings: result::Spellings { obligations: 0, passed: 0, failed: Vec::new() },
        residue: vec![Residue {
            category: Category::Mention,
            file: b"/s/a.cpp".to_vec(),
            lo: 0,
            hi: 1,
            line: 1,
            column: 1,
            reasons: 0,
        }],
        exempt: Vec::new(),
        tokens: result::Tokens::default(),
        unwitnessed_patterns: Vec::new(),
        run_reasons: Vec::new(),
        limits: Vec::new(),
    };
    let res_id = st.publish_object(Object::Result, &res.to_bytes()).unwrap();
    (set_id, res_id)
}

/// `spec/landed/edits/WP-092.md` §5 through `script::run` itself: an
/// accepted (`verified_with_residue`) run exits 0 without `--build` and
/// prints and writes its residue by category; with `--build` the target
/// has no test, so the candidate is not built, and the run exits 1 (an
/// accepted candidate is judged right only when it built and its tests
/// passed).
#[test]
fn wp288_an_accepted_run_exits_by_its_candidate_and_names_its_residue() {
    let f = Fixture::empty("script-exit");
    let (ws, corpus_root) = mini(&f);
    let (set_id, res_id) = records(&f.path("records"));
    let slip = f.path("bin/slip");
    common::make_script(
        &slip,
        &format!(
            "cmd=$1\nshift\nstore=\nwhile [ $# -gt 0 ]; do\n  case \"$1\" in --store) \
             store=$2; shift ;; esac\n  shift\ndone\ncase \"$cmd\" in\n  plan) mkdir -p \
             \"$store\" && cp -r {records}/. \"$store/\" && echo \"plan {plan}\" ;;\n  map) echo \
             \"round 1\" ;;\n  reduce) echo \"edits {set_id}\" ;;\n  check) echo \"state \
             verified_with_residue\"; echo \"result {res_id}\" ;;\n  *) exit 99 ;;\nesac\n",
            records = f.path("records").display(),
            plan = d(1),
        ),
    );
    fs::write(f.path("transform.cpp"), "// transform\n").unwrap();
    let env = Env {
        corpus_dir: Some(corpus_root.into_os_string()),
        target_dir: Some(f.path("target").into_os_string()),
        path: std::env::var_os("PATH"),
        probe_cache: None,
    };
    let run = |build: bool| {
        let work = f.path(if build { "work-build" } else { "work" });
        let opts = Options {
            target: "mini-script".to_owned(),
            transform: f.path("transform.cpp"),
            work: Some(work.clone()),
            slip: Some(slip.clone()),
            build,
            ..Options::default()
        };
        let mut out = Vec::new();
        let passed = script::run(&ws, &opts, &env, &mut out)
            .unwrap_or_else(|e| panic!("{e:?}\n{}", String::from_utf8_lossy(&out)));
        let doc = json::parse(&fs::read(work.join("script.json")).unwrap()).unwrap();
        (passed, String::from_utf8(out).unwrap(), doc)
    };
    let residue = "residue: dependent 0, not_compiled 0, not_planned 0, mention 1, refusals 1, \
                   failed_runs 1, error_reports 0";

    let (passed, out, doc) = run(false);
    assert!(passed, "{out}");
    assert!(out.lines().any(|l| l == residue), "{out}");
    let r = doc.get("residue").unwrap();
    for (k, v) in [("mention", 1), ("refusals", 1), ("failed_runs", 1), ("not_planned", 0)] {
        assert_eq!(r.get(k).and_then(json::Value::as_u64), Some(v), "{k}: {doc:?}");
    }
    assert_eq!(doc.get("accepted"), Some(&json::Value::Bool(true)));
    assert!(doc.get("candidate").is_none(), "{doc:?}");

    let (passed, out, doc) = run(true);
    assert!(!passed, "an accepted candidate not built exits 1:\n{out}");
    assert!(out.lines().any(|l| l == "build: the target has no tests: nothing to build"), "{out}");
    assert!(out.lines().any(|l| l == residue), "{out}");
    let c = doc.get("candidate").unwrap();
    assert_eq!(c.get("build").and_then(json::Value::as_str), Some("not_run"), "{doc:?}");
    assert_eq!(c.get("tests").and_then(json::Value::as_str), Some("not_run"), "{doc:?}");
}

/// WP-481 F2 (M12): `script::run`'s closure selection logs left-out `.S`
/// entries on both the baseline-built closure path (`build=true`, M12) and the
/// scratch-closure path (`build=false`), as well as the `only` slice path, and
/// omits them from the database passed to `slip`.
#[test]
fn wp481_corpus_script_closure_and_slice_log_left_out_assembly() {
    let f = Fixture::empty("script-left-out");
    let (ws, corpus_root) = mini(&f);
    let src = corpus_root.join("mini/src");
    let build = corpus_root.join("mini/build");
    let asm = src.join("fast_asm.S");
    fs::write(&asm, ".text\n.globl f\nf:\n  ret\n").unwrap();
    let unit = src.join("a.cpp");
    let db = format!(
        "[\n  {{\"directory\":\"{}\",\"file\":\"{}\",\"arguments\":[\"c++\",\"-c\",\"{}\"]}},\n  \
         {{\"directory\":\"{}\",\"file\":\"{}\",\"arguments\":[\"cc\",\"-c\",\"{}\"]}}\n]\n",
        build.display(),
        unit.display(),
        unit.display(),
        build.display(),
        asm.display(),
        asm.display(),
    );
    fs::write(build.join("compile_commands.json"), db).unwrap();
    fs::write(corpus_root.join("mini/fetch.stamp"), "step fetch\ncommit c1\n").unwrap();
    fs::write(corpus_root.join("mini/configure.stamp"), "step configure\n").unwrap();

    // Write CMake file-api reply listing a.cpp and fast_asm.S under test target T1.
    let reply = f.path("file-api-reply");
    fs::create_dir_all(&reply).unwrap();
    fs::write(reply.join("index-1.json"), r#"{"reply":{"codemodel-v2":{"jsonFile":"cm.json"}}}"#)
        .unwrap();
    fs::write(
        reply.join("cm.json"),
        r#"{"configurations":[{"targets":[{"id":"t1#","name":"T1","jsonFile":"t1.json"}]}]}"#,
    )
    .unwrap();
    fs::write(
        reply.join("t1.json"),
        r#"{"id":"t1#","name":"T1","dependencies":[],"artifacts":[{"path":"bin/T1"}],"sources":[{"path":"a.cpp","compileGroupIndex":0},{"path":"fast_asm.S","compileGroupIndex":0}]}"#,
    )
    .unwrap();

    // Minimal fake cmake, make, time, and test binary for baseline build.
    let tools = f.path("tools");
    fs::create_dir_all(&tools).unwrap();
    common::write_executable(
        &tools.join("cmake"),
        format!(
            "#!/bin/sh\nset -eu\nmkdir -p .cmake/api/v1/reply\ncp {}/* .cmake/api/v1/reply/\n\
             printf '[]\\n' > compile_commands.json\n",
            reply.display()
        ),
    )
    .unwrap();
    let tbin = f.path("test-bin");
    common::write_executable(
        &tbin,
        "#!/bin/sh\nout=\"\"\nfor a; do case \"$a\" in --gtest_output=json:*) out=\"${a#--gtest_output=json:}\" ;; esac; done\n\
         printf '{\"tests\":1,\"testsuites\":[{\"name\":\"S\",\"testsuite\":[{\"name\":\"a\",\"status\":\"RUN\",\"result\":\"COMPLETED\"}]}]}\\n' > \"$out\"\n",
    )
    .unwrap();
    common::write_executable(
        &tools.join("make"),
        format!("#!/bin/sh\nset -eu\nmkdir -p bin\ncp {} bin/T1\n", tbin.display()),
    )
    .unwrap();
    common::write_executable(&tools.join("time"), "#!/bin/sh\nshift 3\nexec \"$@\"\n").unwrap();

    // Targets: one with `tests = ["T1"]` (closure paths), one with `only = ["src/"]` (slice path).
    f.write(
        "ws/bench/targets.toml",
        "[mini-tests]\ncorpus = \"mini\"\nfrom = \"a\"\nto = \"b\"\nowned = [\"src\"]\n\
         tests = [\"T1\"]\ntier = \"manual\"\nstate = \"planned\"\n\n\
         [mini-slice]\ncorpus = \"mini\"\nfrom = \"a\"\nto = \"b\"\nowned = [\"src\"]\n\
         only = [\"src/\"]\ntier = \"manual\"\nstate = \"planned\"\n",
    );

    let (set_id, res_id) = records(&f.path("records"));
    let filter_plan_id = {
        let st = Store::open(&f.path("records"), Access::Exclusive).unwrap();
        let plan = slip_model::Plan {
            tool_slip: "0.1.0".into(),
            tool_kiln: "kiln-test".into(),
            closed_world: false,
            configurations: vec![slip_model::Configuration {
                name: "default".into(),
                database: slip_model::FileRef {
                    path: b"/db".to_vec(),
                    size: 2,
                    content: content_digest(b"[]"),
                },
            }],
            observers: Vec::new(),
            excluded: vec![slip_model::Excluded {
                configuration: 0,
                entry: 1,
                file: asm.display().to_string().into_bytes(),
                reason: slip_model::Reason::NotACompile,
                detail: "input `fast_asm.S` is not a source file".into(),
            }],
        };
        st.publish_plan(&plan.to_bytes()).unwrap()
    };
    let slip = f.path("bin/slip");
    common::make_script(
        &slip,
        &format!(
            "cmd=$1\nshift\nstore=\nwhile [ $# -gt 0 ]; do\n  case \"$1\" in --store) \
             store=$2; shift ;; esac\n  shift\ndone\ncase \"$cmd\" in\n  plan) mkdir -p \
             \"$store\" && cp -r {records}/. \"$store/\" && echo \"plan {plan}\" ;;\n  map) echo \
             \"round 1\" ;;\n  reduce) echo \"edits {set_id}\" ;;\n  check) echo \"state \
             verified_with_residue\"; echo \"result {res_id}\" ;;\n  *) exit 99 ;;\nesac\n",
            records = f.path("records").display(),
            plan = filter_plan_id,
        ),
    );
    fs::write(f.path("transform.cpp"), "// transform\n").unwrap();

    let mut path = std::ffi::OsString::from(&tools);
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap_or_default());
    let env = Env {
        corpus_dir: Some(corpus_root.into_os_string()),
        target_dir: Some(f.path("target").into_os_string()),
        path: Some(path),
        probe_cache: None,
    };

    for (label, target, build_flag) in [
        ("baseline-closure", "mini-tests", true),
        ("scratch-closure", "mini-tests", false),
        ("slice", "mini-slice", false),
    ] {
        let work = f.path(&format!("work-{label}"));
        let opts = Options {
            target: target.to_owned(),
            transform: f.path("transform.cpp"),
            work: Some(work.clone()),
            slip: Some(slip.clone()),
            build: build_flag,
            ..Options::default()
        };
        let mut out = Vec::new();
        let _ = script::run(&ws, &opts, &env, &mut out)
            .unwrap_or_else(|e| panic!("{label}: {e:?}\n{}", String::from_utf8_lossy(&out)));
        let text = String::from_utf8(out).unwrap();
        assert!(
            text.contains("database filter: db_entries_left_out=1(not_a_compile)")
                && text.contains("fast_asm.S"),
            "{label}: expected left-out log for fast_asm.S:\n{text}"
        );
        let filtered_db = fs::read_to_string(work.join("compile_commands.json")).unwrap();
        assert!(
            !filtered_db.contains("fast_asm.S"),
            "{label}: filtered db must omit fast_asm.S:\n{filtered_db}"
        );
    }
}
