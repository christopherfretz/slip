//! Permanent end-to-end and unit tests for `cargo xtask corpus migrate` and
//! `cargo xtask corpus migrate-plot` (`spec/harness.md` §6.6, `docs/wp/WP-272.md`).
//!
//! Uses a real C++ fixture corpus (`compile_commands.json` + real C++ TUs + real
//! `Store` objects + real `clang++`) driven by a deterministic stand-in `slip`
//! executable so `xtask` tests run in CI's `test` step without depending on the
//! Kiln-linked `slip` binary (the real `slip` binary end-to-end 5-outcome test
//! lives in `crates/slip_cli/tests/migrate_run.rs`).

#![cfg(target_os = "linux")]
#![allow(clippy::too_many_lines, reason = "end-to-end corpus fixture setup and assertions")]

mod common;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use common::Fixture;
use slip_exec::store::{Access, Object, Store};
use slip_model::hash::content_digest;
use slip_model::json::{self, Value};
use slip_model::overlay::{Content, Overlay, OverlayFile};
use slip_model::{
    Command as Cmd, Configuration, Digest, End, FileRef, Job, Language, Observer, Origin, Phase,
    Plan, Run, RunRecord,
};
use xtask::corpus::Layout;
use xtask::corpus::migrate::{
    self, ClangVerdict, DEFAULT_MAX_ROUNDS, Env, Failure, LLVM_DEFAULT_OWNED, OutcomeTotals,
    UnitEvidence, UnitOutcome, UnitResult, VerifyVerdict, classify_unit, history_path, parse_args,
    resolve_ownership, result_path, tally_outcomes,
};
use xtask::corpus::migrate_plot::{self, parse_history_jsonl, svg_path};

const KILN_ROWS: &str = "[mini_project]\nurl = \"https://example.org/mini.git\"\ntag = \"v1.0\"\n";

fn find_clangxx() -> (PathBuf, String) {
    for candidate in ["clang++-19", "clang++"] {
        if let Some(paths) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&paths) {
                let p = dir.join(candidate);
                if p.is_file() {
                    return (p, candidate.to_owned());
                }
            }
        }
    }
    panic!("clang++-19 or clang++ not found on PATH");
}

fn strs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn get_field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    let Value::Object(entries) = v else { return None };
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn get_u64(v: &Value, key: &str) -> Option<u64> {
    match get_field(v, key) {
        Some(Value::Int(n)) => u64::try_from(*n).ok(),
        _ => None,
    }
}

/// Real 6-TU C++ fixture corpus under `xtask/tests/`, exercising all six non-`wrong`
/// outcomes (`verified`, `refused`, `verify_rejected`, `clang_rejected`, `unchanged`,
/// `indeterminate`) and supporting a planted `wrong` mode where `verify` accepts a
/// clang-rejected image.
struct MigrateFixture {
    _fx: Fixture,
    repo: PathBuf,
    corpus_root: PathBuf,
    layout: Layout,
    stage: PathBuf,
    slip: PathBuf,
    clangxx: PathBuf,
    clangxx_name: String,
    src_files: Vec<PathBuf>,
}

fn write_toolchain_json(stage: &Path, clangxx: &Path) {
    let doc = Value::Object(vec![
        ("target".to_owned(), Value::Str("aarch64-unknown-linux-gnu".to_owned())),
        ("kiln_pin".to_owned(), Value::Str("89a60edbe".to_owned())),
        ("clang_compat".to_owned(), Value::Int(19)),
        ("llvm_dir".to_owned(), Value::Str("/usr/lib/llvm-19".to_owned())),
        ("llvm_major".to_owned(), Value::Int(19)),
        ("clangxx".to_owned(), Value::Str(clangxx.display().to_string())),
        ("libcxx_include_base".to_owned(), Value::Null),
        ("libcxx_include_dirs".to_owned(), Value::Array(Vec::new())),
        ("gcc".to_owned(), Value::Null),
        ("libstdcxx_include_dirs".to_owned(), Value::Array(Vec::new())),
        ("resource_dir".to_owned(), Value::Str("/usr/lib/llvm-19/lib/clang/19".to_owned())),
        ("search".to_owned(), Value::Array(Vec::new())),
    ]);
    fs::write(stage.join("toolchain.json"), json::write_pretty(&doc).unwrap()).unwrap();
}

impl MigrateFixture {
    fn new(planted_wrong: bool) -> Self {
        let fx = Fixture::new("corpus-migrate");
        let root = fx.root.clone();
        let repo = root.join("repo");
        let corpus_root = root.join("corpora");
        let layout = Layout::new(&corpus_root, "mini");
        let dep = layout.src.join("dep");
        fs::create_dir_all(&dep).unwrap();
        fs::create_dir_all(&layout.build).unwrap();
        fs::create_dir_all(repo.join("bench")).unwrap();
        fs::create_dir_all(repo.join("kiln/scripts/oss")).unwrap();

        let (clangxx, clangxx_name) = find_clangxx();
        let corpora_toml = format!(
            "[mini]\nkiln = \"mini_project\"\ncxx_std = 20\nbuild_type = \"Release\"\n\
             c_compiler = \"{clangxx_name}\"\ncxx_compiler = \"{clangxx_name}\"\n\
             configure = []\ngenerate = [\"gen\"]\n"
        );
        fs::write(repo.join("kiln/scripts/oss/projects.toml"), KILN_ROWS).unwrap();
        fs::write(repo.join("bench/corpora.toml"), corpora_toml).unwrap();

        // Write 6 real C++ TUs + read-only dep header.
        let dep_keep = dep.join("keep.h");
        fs::write(&dep_keep, "#pragma once\nnamespace legacy { int dep_anchor(); }\n").unwrap();

        let ok_tu = layout.src.join("ok_tu.cpp");
        fs::write(&ok_tu, "namespace legacy { int ok_fn() { return 1; } }\n").unwrap();
        let ok_post = b"namespace acme { int ok_fn() { return 1; } }\n".to_vec();

        let unchanged_tu = layout.src.join("unchanged_tu.cpp");
        fs::write(&unchanged_tu, "namespace other { int untouched() { return 2; } }\n").unwrap();

        let refused_tu = layout.src.join("refused_tu.cpp");
        fs::write(
            &refused_tu,
            "#include \"dep/keep.h\"\nnamespace legacy { int dep_anchor(); int mover() { return 3; } }\n",
        )
        .unwrap();

        let clang_rej_tu = layout.src.join("clang_rejected_tu.cpp");
        fs::write(
            &clang_rej_tu,
            "namespace legacy { int cr_fn() { return 4; } }\nint cr_call() { return legacy::cr_fn(); }\n",
        )
        .unwrap();
        // Renamed block without requalifying `legacy::cr_fn()` -> real clang++ exits 1!
        let clang_rej_post =
            b"namespace acme { int cr_fn() { return 4; } }\nint cr_call() { return legacy::cr_fn(); }\n"
                .to_vec();

        let verify_rej_tu = layout.src.join("verify_rejected_tu.cpp");
        fs::write(
            &verify_rej_tu,
            "#include \"dep/keep.h\"\nint pick(long) { return 10; }\nnamespace legacy { int pick(int) { return 20; } }\nint vr_call() { using namespace legacy; return pick(0); }\n",
        )
        .unwrap();
        // Compiles cleanly with real clang++ (exit 0), but changes resolution -> verify rejects!
        let verify_rej_post =
            b"#include \"dep/keep.h\"\nint pick(long) { return 10; }\nnamespace acme { int pick(int) { return 20; } }\nint vr_call() { using namespace legacy; return pick(0); }\n"
                .to_vec();

        let indeterminate_tu = layout.src.join("indeterminate_tu.cpp");
        fs::write(&indeterminate_tu, "namespace legacy { int uncertain() { return 7; } }\n")
            .unwrap();
        let indeterminate_post = b"namespace acme { int uncertain() { return 7; } }\n";

        let tu_list = [
            ("ok_tu.cpp", &ok_tu),
            ("unchanged_tu.cpp", &unchanged_tu),
            ("refused_tu.cpp", &refused_tu),
            ("clang_rejected_tu.cpp", &clang_rej_tu),
            ("verify_rejected_tu.cpp", &verify_rej_tu),
            ("indeterminate_tu.cpp", &indeterminate_tu),
        ];

        // Write real compile_commands.json.
        let src_s = layout.src.to_string_lossy();
        let cc_s = clangxx.to_string_lossy();
        let cdb_entries: Vec<String> = tu_list
            .iter()
            .map(|(name, _)| {
                let abs = format!("{src_s}/{name}");
                format!(
                    "  {{\"directory\": \"{src_s}\", \"file\": \"{abs}\", \"arguments\": [\"{cc_s}\", \"-std=c++20\", \"-I{src_s}\", \"-c\", \"{abs}\"]}}"
                )
            })
            .collect();
        fs::write(layout.database(), format!("[\n{}\n]\n", cdb_entries.join(",\n"))).unwrap();

        // Pre-build the real `Plan`, `Overlay`, blobs, `summary.json`, `vfs.json`,
        // `verify-report.json` in a staging directory that our stand-in `slip` copies
        // into the caller's `--store` / `--summary` / `--vfs` / `--report` paths.
        let stage = root.join("stage");
        let stage_store_dir = stage.join("store");
        fs::create_dir_all(&stage).unwrap();

        let mut observers: Vec<Observer> = Vec::new();
        let mut obs_ids: BTreeMap<&str, Digest> = BTreeMap::new();
        for (idx, (name, path)) in tu_list.iter().enumerate() {
            let p_bytes = fs::canonicalize(path).unwrap().into_os_string().into_encoded_bytes();
            let raw = fs::read(path).unwrap();
            let command = Cmd {
                directory: fs::canonicalize(&layout.src)
                    .unwrap()
                    .into_os_string()
                    .into_encoded_bytes(),
                argv: vec![
                    cc_s.as_bytes().to_vec(),
                    b"-std=c++20".to_vec(),
                    format!("-I{src_s}").into_bytes(),
                    b"-c".to_vec(),
                    p_bytes.clone(),
                ],
                env: Vec::new(),
            };
            let id = command.observer_id();
            obs_ids.insert(name, id);
            observers.push(Observer {
                id,
                main: FileRef {
                    path: p_bytes,
                    content: content_digest(&raw),
                    size: raw.len() as u64,
                },
                language: Language::Cxx,
                command,
                cost_hint: 100,
                origins: vec![Origin { configuration: 0, entry: idx as u64 }],
            });
        }
        observers.sort_by(|a, b| b.cost_hint.cmp(&a.cost_hint).then_with(|| a.id.cmp(&b.id)));
        let db_bytes = fs::read(layout.database()).unwrap();
        let db_path =
            fs::canonicalize(layout.database()).unwrap().into_os_string().into_encoded_bytes();
        let plan = Plan {
            tool_slip: "0.0.0".to_owned(),
            tool_kiln: "1.4.0".to_owned(),
            configurations: vec![Configuration {
                name: "default".to_owned(),
                database: FileRef {
                    path: db_path,
                    content: content_digest(&db_bytes),
                    size: db_bytes.len() as u64,
                },
            }],
            observers,
            excluded: Vec::new(),
        };
        let plan_bytes = plan.to_bytes();

        // Build real Store with Plan, Overlay, and changed post-image blobs.
        let (plan_id, ov_id, vfs_entries) = {
            let store = Store::open(&stage_store_dir, Access::Exclusive).unwrap();
            let pid = store.publish_plan(&plan_bytes).unwrap();
            let edited_specs: [(&Path, &[u8]); 4] = [
                (&ok_tu, &ok_post),
                (&clang_rej_tu, &clang_rej_post),
                (&verify_rej_tu, &verify_rej_post),
                (&indeterminate_tu, indeterminate_post),
            ];
            let mut ov_files = Vec::new();
            let mut vfs_pairs = Vec::new();
            for (p, post_bytes) in edited_specs {
                let real_p = fs::canonicalize(p).unwrap();
                let pre_bytes = fs::read(&real_p).unwrap();
                let pre_id = content_digest(&pre_bytes);
                let post_id = store.publish_blob(post_bytes).unwrap();
                let blob_path = fs::canonicalize(store.blob_path(&post_id)).unwrap();
                let p_vec = real_p.into_os_string().into_encoded_bytes();
                vfs_pairs.push((p_vec.clone(), blob_path));
                ov_files.push(OverlayFile {
                    path: p_vec,
                    pre: Content { content: pre_id, size: pre_bytes.len() as u64 },
                    post: Content { content: post_id, size: post_bytes.len() as u64 },
                    spans: Vec::new(),
                });
            }
            ov_files.sort_by(|a, b| a.path.cmp(&b.path));
            let ov = Overlay {
                edits: content_digest(b"stage-edits"),
                files: ov_files,
                spellings: Vec::new(),
            };
            let oid = store.publish_object(Object::Overlay, &ov.to_bytes()).unwrap();
            (pid, oid, vfs_pairs)
        };

        let vfs_text = xtask::corpus::rename::vfs_overlay(&vfs_entries).unwrap();
        fs::write(stage.join("vfs.json"), &vfs_text).unwrap();
        fs::write(stage.join("final.patch"), "--- a/ok_tu.cpp\n+++ b/ok_tu.cpp\n").unwrap();
        fs::write(stage.join("declared.decl"), b"DECL_STUB").unwrap();

        // Build migrate-run summary.json.
        let make_unit = |name: &str,
                         path: &Path,
                         r0: &str,
                         edited: bool,
                         refusals: &[&str]|
         -> Value {
            let real_p = fs::canonicalize(path).unwrap().to_string_lossy().into_owned();
            Value::Object(vec![
                ("observer".to_owned(), Value::Str(obs_ids[name].to_string())),
                ("main_path".to_owned(), Value::Str(real_p)),
                ("round0_status".to_owned(), Value::Str(r0.to_owned())),
                ("edited".to_owned(), Value::Bool(edited)),
                ("final_map_failed".to_owned(), Value::Bool(false)),
                ("round_evidence".to_owned(), Value::Array(Vec::new())),
                ("survey_digest_indeterminate".to_owned(), Value::Object(Vec::new())),
                (
                    "refusal_reasons".to_owned(),
                    Value::Array(refusals.iter().map(|s| Value::Str((*s).to_owned())).collect()),
                ),
                (
                    "final_refusal_reasons".to_owned(),
                    Value::Array(refusals.iter().map(|s| Value::Str((*s).to_owned())).collect()),
                ),
            ])
        };
        let summary_doc = Value::Object(vec![
            ("plan".to_owned(), Value::Str(plan_id.to_string())),
            ("tool_slip".to_owned(), Value::Str("0.0.0".to_owned())),
            ("tool_kiln".to_owned(), Value::Str("1.4.0".to_owned())),
            ("from".to_owned(), Value::Str("legacy".to_owned())),
            ("to".to_owned(), Value::Str("acme".to_owned())),
            ("max_rounds".to_owned(), Value::Int(4)),
            ("rounds_run".to_owned(), Value::Int(2)),
            ("stop_reason".to_owned(), Value::Str("refusal_free".to_owned())),
            ("overlay".to_owned(), Value::Str(ov_id.to_string())),
            (
                "changed_files".to_owned(),
                Value::Array(
                    [&ok_tu, &clang_rej_tu, &verify_rej_tu, &indeterminate_tu]
                        .iter()
                        .map(|p| {
                            Value::Str(fs::canonicalize(p).unwrap().to_string_lossy().into_owned())
                        })
                        .collect(),
                ),
            ),
            (
                "phases".to_owned(),
                Value::Object(vec![
                    (
                        "survey".to_owned(),
                        Value::Object(vec![
                            ("wall_ns".to_owned(), Value::Int(100_000_000)),
                            ("peak_rss_max".to_owned(), Value::Int(16 * 1024 * 1024)),
                            ("peak_rss_sum".to_owned(), Value::Int(28 * 1024 * 1024)),
                        ]),
                    ),
                    (
                        "plan".to_owned(),
                        Value::Object(vec![
                            ("wall_ns".to_owned(), Value::Int(200_000_000)),
                            ("peak_rss_max".to_owned(), Value::Int(24 * 1024 * 1024)),
                            ("peak_rss_sum".to_owned(), Value::Int(40 * 1024 * 1024)),
                        ]),
                    ),
                    (
                        "apply".to_owned(),
                        Value::Object(vec![
                            ("wall_ns".to_owned(), Value::Int(50_000_000)),
                            ("peak_rss_max".to_owned(), Value::Int(0)),
                            ("peak_rss_sum".to_owned(), Value::Int(0)),
                        ]),
                    ),
                    (
                        "coordinator".to_owned(),
                        Value::Object(vec![
                            ("wall_ns".to_owned(), Value::Int(400_000_000)),
                            ("peak_rss_max".to_owned(), Value::Int(32 * 1024 * 1024)),
                            ("peak_rss_sum".to_owned(), Value::Int(32 * 1024 * 1024)),
                        ]),
                    ),
                ]),
            ),
            (
                "rounds".to_owned(),
                Value::Array(vec![
                    Value::Object(vec![
                        ("round".to_owned(), Value::Int(1)),
                        ("stop_reason".to_owned(), Value::Str("continue".to_owned())),
                        ("stay_not_honoured".to_owned(), Value::Int(1)),
                    ]),
                    Value::Object(vec![
                        ("round".to_owned(), Value::Int(2)),
                        ("stop_reason".to_owned(), Value::Str("refusal_free".to_owned())),
                        ("stay_not_honoured".to_owned(), Value::Int(0)),
                    ]),
                ]),
            ),
            (
                "units".to_owned(),
                Value::Array(vec![
                    make_unit("ok_tu.cpp", &ok_tu, "ok", true, &[]),
                    make_unit("unchanged_tu.cpp", &unchanged_tu, "ok", false, &[]),
                    make_unit("refused_tu.cpp", &refused_tu, "ok", false, &["stay_not_honoured"]),
                    make_unit("clang_rejected_tu.cpp", &clang_rej_tu, "ok", true, &[]),
                    make_unit("verify_rejected_tu.cpp", &verify_rej_tu, "ok", true, &[]),
                    make_unit("indeterminate_tu.cpp", &indeterminate_tu, "ok", true, &[]),
                ]),
            ),
        ]);
        fs::write(stage.join("summary.json"), json::write_pretty(&summary_doc).unwrap()).unwrap();

        // Build verify-report.json:
        // - In normal mode: `verify_rejected_tu.cpp` is `mismatch`, `clang_rejected_tu.cpp` is `not_parsed`, `ok_tu.cpp` is verified.
        // - In planted-wrong mode: `clang_rejected_tu.cpp` is OMITTED from `not_verified` (so verify accepts it while real clang++ rejects it -> `wrong == 1`!).
        let mut not_verified = vec![Value::Object(vec![
            ("observer".to_owned(), Value::Str(obs_ids["verify_rejected_tu.cpp"].to_string())),
            (
                "main".to_owned(),
                Value::Str(
                    fs::canonicalize(&verify_rej_tu).unwrap().to_string_lossy().into_owned(),
                ),
            ),
            ("state".to_owned(), Value::Str("mismatch".to_owned())),
            ("message".to_owned(), Value::Str("changed vr_call".to_owned())),
            ("findings".to_owned(), Value::Int(1)),
            ("indeterminate".to_owned(), Value::Int(0)),
            ("listed".to_owned(), Value::Int(1)),
        ])];
        if !planted_wrong {
            not_verified.push(Value::Object(vec![
                ("observer".to_owned(), Value::Str(obs_ids["clang_rejected_tu.cpp"].to_string())),
                (
                    "main".to_owned(),
                    Value::Str(
                        fs::canonicalize(&clang_rej_tu).unwrap().to_string_lossy().into_owned(),
                    ),
                ),
                ("state".to_owned(), Value::Str("not_parsed".to_owned())),
                ("message".to_owned(), Value::Str("post-image errors".to_owned())),
                ("findings".to_owned(), Value::Int(0)),
                ("indeterminate".to_owned(), Value::Int(0)),
                ("listed".to_owned(), Value::Int(0)),
            ]));
        }
        not_verified.push(object(&[
            ("observer", Value::Str(obs_ids["indeterminate_tu.cpp"].to_string())),
            ("state", Value::Str("unverifiable".to_owned())),
            ("message", Value::Str("incomplete verify evidence".to_owned())),
            ("findings", Value::Int(0)),
            ("indeterminate", Value::Int(0)),
        ]));
        let ids = [
            "ok_tu.cpp",
            "clang_rejected_tu.cpp",
            "verify_rejected_tu.cpp",
            "indeterminate_tu.cpp",
        ]
        .map(|name| obs_ids[name].to_string());
        let report_doc = verify_report(
            &ids.iter().map(String::as_str).collect::<Vec<_>>(),
            4,
            if planted_wrong { 2 } else { 1 },
            "not_verified",
            false,
            not_verified,
        );
        fs::write(stage.join("verify-report.json"), json::write_pretty(&report_doc).unwrap())
            .unwrap();
        // review 282: the head's fixture default (one record per judged child).
        for (name, phase, round) in [("parse", Phase::Map, 0), ("verify", Phase::Verify, 1)] {
            let record = RunRecord {
                run: Run {
                    tool_slip: "0.0.0".to_owned(),
                    tool_kiln: "1.4.0".to_owned(),
                    plan: plan_id,
                    phase,
                    round,
                    started_unix_ns: 0,
                    wall_ns: 1,
                    cores: 1,
                    workers_max: 0,
                    memory_budget: 0,
                    peak_rss_sum: 0,
                },
                jobs: Vec::new(),
            };
            fs::write(stage.join(format!("{name}-run-record")), record.to_bytes()).unwrap();
        }
        write_toolchain_json(&stage, &clangxx);

        // Write stand-in `slip` shell script that checks `SLIP_HARNESS=1` for `migrate run`,
        // copies staged store & outputs, and serves `parse`, `verify`, and `toolchain --json`.
        let slip_path = root.join("fake-slip");
        let script = format!(
            r#"#!/bin/sh
set -eu
STAGE="{stage}"
cmd="$1"
shift
case "$cmd" in
  toolchain)
    cat "$STAGE/toolchain.json"
    exit 0
    ;;
  migrate)
    sub="$1"
    shift
    if [ "$sub" != "run" ]; then
      echo "unexpected migrate subcommand $sub" >&2
      exit 2
    fi
    if [ "${{SLIP_HARNESS:-}}" != "1" ]; then
      echo "slip: migrate run: refused without SLIP_HARNESS=1 (N-D2)" >&2
      exit 3
    fi
    if [ -f "$STAGE/migrate-input-error" ]; then
      echo "slip: migrate run: fold: unlisted_declaring_file: outside.h" >&2
      exit 2
    fi
    store=""
    patch=""
    vfs=""
    decl=""
    summary=""
    while [ $# -gt 0 ]; do
      case "$1" in
        --store) store="$2"; shift 2 ;;
        --patch) patch="$2"; shift 2 ;;
        --vfs) vfs="$2"; shift 2 ;;
        --declared) decl="$2"; shift 2 ;;
        --summary) summary="$2"; shift 2 ;;
        *) shift ;;
      esac
    done
    mkdir -p "$store"
    cp -R "$STAGE/store/." "$store/"
    [ -n "$patch" ] && cp "$STAGE/final.patch" "$patch"
    [ -n "$vfs" ] && cp "$STAGE/vfs.json" "$vfs"
    [ -n "$decl" ] && cp "$STAGE/declared.decl" "$decl"
    [ -n "$summary" ] && cp "$STAGE/summary.json" "$summary"
    if [ -f "$STAGE/migrate-exit" ]; then
      exit "$(cat "$STAGE/migrate-exit")"
    fi
    exit 0
    ;;
  parse)
    if [ -f "$STAGE/parse-delay" ]; then
      sleep "$(cat "$STAGE/parse-delay")"
    fi
    store=""
    while [ $# -gt 0 ]; do
      case "$1" in
        --store) store="$2"; shift 2 ;;
        *) shift ;;
      esac
    done
    mkdir -p "$store"
    cp -R "$STAGE/store/." "$store/"
    echo "plan {plan_id}"
    if [ -f "$STAGE/parse-run-record" ]; then
      echo "run $STAGE/parse-run-record"
    fi
    exit 0
    ;;
  verify)
    test "${{SLIP_HARNESS:-}}" = 1
    if [ -f "$STAGE/verify-delay" ]; then
      sleep "$(cat "$STAGE/verify-delay")"
    fi
    report=""
    selected=""
    while [ $# -gt 0 ]; do
      case "$1" in
        --report) report="$2"; shift 2 ;;
        --harness-selection) selected="$2"; shift 2 ;;
        *) shift ;;
      esac
    done
    cp "$selected" "$STAGE/verify-selection"
    if [ -f "$STAGE/verify-report.json" ]; then
      cp "$STAGE/verify-report.json" "$report"
    fi
    if [ -f "$STAGE/verify-run-record" ]; then
      echo "run $STAGE/verify-run-record"
    fi
    if [ -f "$STAGE/verify-signal" ]; then
      kill -TERM "$$"
    fi
    if [ -f "$STAGE/verify-exit" ]; then
      exit "$(cat "$STAGE/verify-exit")"
    fi
    exit 1
    ;;
  *)
    echo "unexpected slip command $cmd" >&2
    exit 2
    ;;
esac
"#,
            stage = stage.display(),
            plan_id = plan_id
        );
        fs::write(&slip_path, script).unwrap();
        let mut perms = fs::metadata(&slip_path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&slip_path, perms).unwrap();

        let src_files = vec![
            dep_keep,
            ok_tu,
            unchanged_tu,
            refused_tu,
            clang_rej_tu,
            verify_rej_tu,
            indeterminate_tu,
        ];
        Self {
            _fx: fx,
            repo,
            corpus_root,
            layout,
            stage,
            slip: slip_path,
            clangxx,
            clangxx_name,
            src_files,
        }
    }

    fn set_reported_clangxx(&self, path: &Path) {
        write_toolchain_json(&self.stage, path);
    }

    fn env(&self) -> Env {
        Env {
            corpus_dir: Some(OsString::from(&self.corpus_root)),
            target_dir: Some(OsString::from(self.repo.join("target"))),
            path: std::env::var_os("PATH"),
        }
    }
}

#[test]
fn corpus_migrate_all_six_outcomes_readonly_source_and_append_only_history() {
    let fx = MigrateFixture::new(false);
    let pre_hashes: Vec<Digest> =
        fx.src_files.iter().map(|p| content_digest(&fs::read(p).unwrap())).collect();

    let mut out = Vec::new();
    let ok = migrate::run(
        &fx.repo,
        &strs(&[
            "mini",
            "--from",
            "legacy",
            "--to",
            "acme",
            "--owned",
            "src",
            "--readonly",
            "src/dep",
            "--slip",
            &fx.slip.display().to_string(),
            "-j",
            "1",
        ]),
        &fx.env(),
        &mut out,
    )
    .unwrap();
    let transcript = String::from_utf8_lossy(&out);
    assert!(ok, "expected ok=true when wrong==0:\n{transcript}");
    assert!(!transcript.contains("WRONG:"), "must not print WRONG when wrong==0:\n{transcript}");

    // Source tree is strictly untouched.
    for (p, pre) in fx.src_files.iter().zip(&pre_hashes) {
        assert_eq!(*pre, content_digest(&fs::read(p).unwrap()), "{} was mutated", p.display());
    }

    // Check last-run result JSON: every single outcome pinned and mutually exclusive.
    let res_file = result_path(&fx.repo, "mini", "legacy", "acme");
    let res_text = fs::read_to_string(&res_file).unwrap();
    let res = json::parse(res_text.as_bytes()).unwrap();
    let totals = get_field(&res, "totals").unwrap();
    assert_eq!(get_u64(totals, "total"), Some(6));
    assert_eq!(get_u64(totals, "wrong"), Some(0));
    assert_eq!(get_u64(totals, "verified"), Some(1));
    assert_eq!(get_u64(totals, "refused"), Some(1));
    assert_eq!(get_u64(totals, "verify_rejected"), Some(1));
    assert_eq!(get_u64(totals, "clang_rejected"), Some(1));
    assert_eq!(get_u64(totals, "unchanged"), Some(1));
    assert_eq!(get_u64(totals, "indeterminate"), Some(1));

    // Verify no absolute corpus path leaks into result JSON `selection` or `units`.
    assert!(
        !res_text.contains(&fx.corpus_root.display().to_string()),
        "result JSON must not leak absolute corpus root:\n{res_text}"
    );

    // Check history JSONL line 1 exists.
    let hist_file = history_path(&fx.repo, "mini");
    let line1 = fs::read_to_string(&hist_file).unwrap();
    assert_eq!(line1.lines().count(), 1, "expected 1 history line:\n{line1}");

    // Second run must APPEND to history JSONL, preserving line 1 verbatim!
    let mut out2 = Vec::new();
    let ok2 = migrate::run(
        &fx.repo,
        &strs(&[
            "mini",
            "--from",
            "legacy",
            "--to",
            "acme2",
            "--owned",
            "src",
            "--readonly",
            "src/dep",
            "--slip",
            &fx.slip.display().to_string(),
            "-j",
            "1",
        ]),
        &fx.env(),
        &mut out2,
    )
    .unwrap();
    assert!(ok2);
    let hist_after = fs::read_to_string(&hist_file).unwrap();
    let entries: Vec<&str> = hist_after.lines().collect();
    assert_eq!(entries.len(), 2, "history must be appended, not rewritten:\n{hist_after}");
    assert_eq!(
        format!("{}\n", entries[0]),
        line1,
        "line 1 of history JSONL was modified instead of preserved verbatim"
    );

    // Plot the 2-point history to SVG + plain-text table.
    let mut plot_out = Vec::new();
    migrate_plot::run(&fx.repo, &strs(&["mini"]), &mut plot_out).unwrap();
    let plot_table = String::from_utf8_lossy(&plot_out);
    assert!(plot_table.contains("corpus: mini (2 run(s))"), "table:\n{plot_table}");
    let svg_file = svg_path(&fx.repo, "mini");
    let svg = fs::read_to_string(&svg_file).unwrap();
    assert!(svg.starts_with("<svg "), "svg header missing");
    assert!(svg.trim_end().ends_with("</svg>"), "svg footer missing");
    assert!(svg.contains("<polyline"), "multi-point SVG should draw polylines");
    assert!(svg.contains("verified%"));
    assert!(svg.contains("wrong=0"));
    assert!(svg.contains("Wall time (s)"));
    assert!(svg.contains("Peak RSS (MiB)"));
}

#[test]
fn corpus_migrate_planted_wrong_prints_first_and_fails_command() {
    let fx = MigrateFixture::new(true);
    let mut out = Vec::new();
    let ok = migrate::run(
        &fx.repo,
        &strs(&[
            "mini",
            "--from",
            "legacy",
            "--to",
            "acme",
            "--owned",
            "src",
            "--readonly",
            "src/dep",
            "--slip",
            &fx.slip.display().to_string(),
            "-j",
            "1",
        ]),
        &fx.env(),
        &mut out,
    )
    .unwrap();
    let transcript = String::from_utf8_lossy(&out);
    assert!(!ok, "wrong > 0 MUST fail the command (Ok(false)):\n{transcript}");

    let wrong_pos =
        transcript.find("WRONG:").expect("output must contain WRONG: banner when wrong > 0");
    let outcomes_pos =
        transcript.find("outcomes (total=").expect("output must contain outcomes line");
    assert!(
        wrong_pos < outcomes_pos,
        "WRONG must be printed FIRST before the outcomes summary:\n{transcript}"
    );
    assert!(
        transcript.contains("clang_rejected_tu.cpp"),
        "WRONG output must name offending unit:\n{transcript}"
    );

    let res =
        json::parse(&fs::read(result_path(&fx.repo, "mini", "legacy", "acme")).unwrap()).unwrap();
    let totals = get_field(&res, "totals").unwrap();
    assert_eq!(get_u64(totals, "wrong"), Some(1));
    assert_eq!(get_u64(totals, "total"), Some(6));
    // Sum of the 7 mutually exclusive buckets still equals 6!
    assert_eq!(get_u64(totals, "clang_rejected"), Some(0));

    // Single-point plot renders cleanly and highlights `wrong=1`.
    let mut plot_out = Vec::new();
    migrate_plot::run(&fx.repo, &strs(&["mini"]), &mut plot_out).unwrap();
    let svg = fs::read_to_string(svg_path(&fx.repo, "mini")).unwrap();
    assert!(svg.contains("wrong=1"), "SVG must show wrong=1");
    assert!(svg.contains("#b91c1c"), "SVG should highlight non-zero wrong in red");
}

#[test]
fn corpus_migrate_works_on_readonly_corpus_directory() {
    let fx = MigrateFixture::new(false);
    // Make the entire `<corpus>` directory read-only (`0555`), simulating a shared
    // read-only host corpus copy (`/build/slip-helper/corpus`).
    let mut perms = fs::metadata(&fx.layout.dir).unwrap().permissions();
    perms.set_mode(0o555);
    fs::set_permissions(&fx.layout.dir, perms).unwrap();

    let mut out = Vec::new();
    let res = migrate::run(
        &fx.repo,
        &strs(&[
            "mini",
            "--from",
            "legacy",
            "--to",
            "acme",
            "--owned",
            "src",
            "--readonly",
            "src/dep",
            "--slip",
            &fx.slip.display().to_string(),
            "-j",
            "1",
        ]),
        &fx.env(),
        &mut out,
    );

    // Restore permissions before drop so Fixture cleans up cleanly.
    let mut rw = fs::metadata(&fx.layout.dir).unwrap().permissions();
    rw.set_mode(0o755);
    fs::set_permissions(&fx.layout.dir, rw).unwrap();

    let ok = res.expect("corpus migrate must succeed on read-only corpus directory");
    assert!(ok, "transcript:\n{}", String::from_utf8_lossy(&out));
}

#[test]
fn corpus_migrate_fails_on_abnormal_clang_exit_or_crash_text() {
    let fx = MigrateFixture::new(false);
    // Install a fake compiler in a temp bin dir that prints clang crash text and exits 1.
    let fake_bin = fx.repo.join("fake-bin");
    fs::create_dir_all(&fake_bin).unwrap();
    let crashing_cc = fake_bin.join(&fx.clangxx_name);
    fs::write(
        &crashing_cc,
        "#!/bin/sh\necho 'PLEASE submit a bug report to https://llvm.org' >&2\nexit 1\n",
    )
    .unwrap();
    let mut p = fs::metadata(&crashing_cc).unwrap().permissions();
    p.set_mode(0o755);
    fs::set_permissions(&crashing_cc, p).unwrap();
    let env = compiler_env(&fx, &fake_bin, &crashing_cc);
    let err = run_fixture(&fx, &env).unwrap_err();
    assert!(matches!(err, Failure::Error(msg) if msg.contains("clang crashed")));
}

fn compiler_env(fx: &MigrateFixture, dir: &Path, compiler: &Path) -> Env {
    fx.set_reported_clangxx(compiler);
    let mut env = fx.env();
    let mut path = OsString::from(dir);
    path.push(":");
    if let Some(old) = &env.path {
        path.push(old);
    }
    env.path = Some(path);
    env
}

#[test]
fn corpus_migrate_clang_judge_identity_refuses_wrapper_or_mismatch() {
    let fx = MigrateFixture::new(false);
    // Put a wrapper script first on PATH while `slip toolchain --json` still reports
    // the host's real clang++. The identity check must refuse the wrapper before
    // spawning it.
    let fake_bin = fx.repo.join("wrapper-bin");
    fs::create_dir_all(&fake_bin).unwrap();
    let marker = fx.repo.join("wrapper-was-invoked");
    let wrapper = fake_bin.join(&fx.clangxx_name);
    fs::write(&wrapper, format!("#!/bin/sh\ntouch \"{}\"\nexit 0\n", marker.display())).unwrap();
    let mut p = fs::metadata(&wrapper).unwrap().permissions();
    p.set_mode(0o755);
    fs::set_permissions(&wrapper, p).unwrap();

    let mut env = fx.env();
    let mut new_path = OsString::from(&fake_bin);
    new_path.push(":");
    if let Some(old) = env.path.as_ref() {
        new_path.push(old);
    }
    env.path = Some(new_path);

    let mut out = Vec::new();
    let err = migrate::run(
        &fx.repo,
        &strs(&[
            "mini",
            "--from",
            "legacy",
            "--to",
            "acme",
            "--owned",
            "src",
            "--readonly",
            "src/dep",
            "--slip",
            &fx.slip.display().to_string(),
            "-j",
            "1",
        ]),
        &env,
        &mut out,
    )
    .unwrap_err();
    match err {
        Failure::Error(msg) => assert!(
            msg.contains("is not the clang++ of Kiln's selected LLVM"),
            "identity mismatch must be named, got: {msg}"
        ),
        other @ Failure::Usage(_) => {
            panic!("expected Failure::Error for mismatched clang oracle, got {other:?}")
        }
    }
    assert!(!marker.exists(), "wrapper compiler must never be spawned once identity check fails");
}

#[test]
fn corpus_migrate_clang_judge_uses_d1_env_clear_and_no_default_config() {
    // (a) Compiled stand-in judge (matching reported toolchain identity) sees ONLY
    //     `TMPDIR` in its environment and `--no-default-config` as its first argument.
    {
        let fx = MigrateFixture::new(false);
        let fake_bin = fx.repo.join("standin-bin");
        let dumps = fx.repo.join("standin-dumps");
        fs::create_dir_all(&fake_bin).unwrap();
        fs::create_dir_all(&dumps).unwrap();
        let standin = fake_bin.join(&fx.clangxx_name);
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_fake-cargo"), &standin).unwrap();
        let mut cfg_path = standin.as_os_str().to_os_string();
        cfg_path.push(".cfg");
        fs::write(PathBuf::from(cfg_path), format!("dump_env_seq={}|judge\n", dumps.display()))
            .unwrap();
        fx.set_reported_clangxx(&standin);

        let mut env = fx.env();
        let mut new_path = OsString::from(&fake_bin);
        new_path.push(":");
        if let Some(old) = env.path.as_ref() {
            new_path.push(old);
        }
        env.path = Some(new_path);

        let mut out = Vec::new();
        let ok = migrate::run(
            &fx.repo,
            &strs(&[
                "mini",
                "--from",
                "legacy",
                "--to",
                "acme",
                "--owned",
                "src",
                "--readonly",
                "src/dep",
                "--slip",
                &fx.slip.display().to_string(),
                "-j",
                "1",
            ]),
            &env,
            &mut out,
        )
        .unwrap();
        assert!(ok, "stand-in run failed:\n{}", String::from_utf8_lossy(&out));

        let seen_env =
            xtask::ci::parse_nul_env(&fs::read(dumps.join("judge-0.env")).unwrap()).unwrap();
        assert_eq!(
            seen_env.len(),
            1,
            "judge clang must see ONLY TMPDIR (D1 env_clear), got: {seen_env:?}"
        );
        assert!(
            seen_env.contains_key(std::ffi::OsStr::new("TMPDIR")),
            "judge clang env must contain TMPDIR: {seen_env:?}"
        );
        let raw_args = fs::read(dumps.join("judge-0.args")).unwrap();
        let argv: Vec<String> = raw_args
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();
        assert_eq!(
            argv.first().map(String::as_str),
            Some("--no-default-config"),
            "first arg of judge clang must be --no-default-config (D1): {argv:?}"
        );
    }

    // (b) End-to-end subprocess with real `clang++` and poisoned caller environment
    //     (`CPATH`, `CPLUS_INCLUDE_PATH`, `C_INCLUDE_PATH`, `CCC_OVERRIDE_OPTIONS="# +-E"`):
    //     none of these leak into the clang judge.
    {
        let fx = MigrateFixture::new(false);
        let poison_inc = fx.repo.join("poison-inc");
        fs::create_dir_all(poison_inc.join("dep")).unwrap();
        fs::write(poison_inc.join("dep/keep.h"), "#error POISONED_INCLUDE_ENV_LEAKED\n").unwrap();

        // Control: raw clang++ with CCC_OVERRIDE_OPTIONS="# +-E" accepts the broken post-image
        // (turning syntax/sema checking off).
        let ctrl = std::process::Command::new(&fx.clangxx)
            .args(["-std=c++20", "-fsyntax-only", "-ivfsoverlay"])
            .arg(fx.stage.join("vfs.json"))
            .arg(fx.layout.src.join("clang_rejected_tu.cpp"))
            .env("CCC_OVERRIDE_OPTIONS", "# +-E")
            .output()
            .unwrap();
        assert!(
            ctrl.status.success(),
            "control: raw clang++ with CCC_OVERRIDE_OPTIONS=\"# +-E\" should exit 0"
        );

        // Real `xtask corpus migrate` with all four poisoned vars exported MUST still reject
        // `clang_rejected_tu.cpp` and verify `ok_tu.cpp` cleanly (wrong=0).
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args([
                "corpus",
                "migrate",
                "mini",
                "--from",
                "legacy",
                "--to",
                "acme",
                "--owned",
                "src",
                "--readonly",
                "src/dep",
                "--slip",
                &fx.slip.display().to_string(),
                "-j",
                "1",
            ])
            .env("CARGO_MANIFEST_DIR", fx.repo.join("xtask"))
            .env("SLIP_CORPUS_DIR", &fx.corpus_root)
            .env("CPATH", &poison_inc)
            .env("CPLUS_INCLUDE_PATH", &poison_inc)
            .env("C_INCLUDE_PATH", &poison_inc)
            .env("CCC_OVERRIDE_OPTIONS", "# +-E")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "corpus migrate with poisoned env failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let res = json::parse(&fs::read(result_path(&fx.repo, "mini", "legacy", "acme")).unwrap())
            .unwrap();
        let totals = get_field(&res, "totals").unwrap();
        assert_eq!(get_u64(totals, "wrong"), Some(0));
        assert_eq!(get_u64(totals, "verified"), Some(1));
        assert_eq!(get_u64(totals, "clang_rejected"), Some(1));
    }
}

#[test]
fn tally_outcomes_enforces_mutually_exclusive_partition_and_rejects_double_counting() {
    let single = vec![
        UnitResult {
            observer: "a".into(),
            main: "a.cpp".into(),
            outcome: UnitOutcome::Verified,
            cause: None,
        },
        UnitResult {
            observer: "b".into(),
            main: "b.cpp".into(),
            outcome: UnitOutcome::Refused,
            cause: Some("stay_not_honoured".into()),
        },
        UnitResult {
            observer: "c".into(),
            main: "c.cpp".into(),
            outcome: UnitOutcome::Wrong,
            cause: Some("err".into()),
        },
    ];
    let t = tally_outcomes(&single).unwrap();
    assert_eq!(t.total, 3);
    assert_eq!(t.sum(), 3);
    assert_eq!(t.verified, 1);
    assert_eq!(t.refused, 1);
    assert_eq!(t.wrong, 1);

    // Duplicate observer must be rejected cleanly (never double-counted).
    let dup = vec![
        UnitResult {
            observer: "a".into(),
            main: "a.cpp".into(),
            outcome: UnitOutcome::Verified,
            cause: None,
        },
        UnitResult {
            observer: "a".into(),
            main: "a.cpp".into(),
            outcome: UnitOutcome::Refused,
            cause: Some("x".into()),
        },
    ];
    let err = tally_outcomes(&dup).unwrap_err();
    assert!(err.contains("classified more than once"), "err={err}");
}

#[test]
fn classify_unit_covers_all_seven_mutually_exclusive_outcomes() {
    let ok_c = ClangVerdict::Accepted;
    let rej_c = ClangVerdict::Rejected { detail: "undeclared identifier".into() };
    let ok_v = VerifyVerdict::Accepted;
    let rej_v = VerifyVerdict::Rejected { cause: "mismatch:changed f".into() };
    let indet_v = VerifyVerdict::Indeterminate { cause: "indeterminate:macro".into() };

    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: true,
            final_map_failed: false,
            round0_status: "ok",
            refusal_reasons: &[],
            clang: Some(&ok_c),
            verify: Some(&ok_v),
        })
        .0,
        UnitOutcome::Verified
    );
    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: true,
            final_map_failed: false,
            round0_status: "ok",
            refusal_reasons: &[],
            clang: Some(&rej_c),
            verify: Some(&ok_v),
        })
        .0,
        UnitOutcome::Wrong
    );
    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: true,
            final_map_failed: false,
            round0_status: "ok",
            refusal_reasons: &[],
            clang: Some(&ok_c),
            verify: Some(&rej_v),
        })
        .0,
        UnitOutcome::VerifyRejected
    );
    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: true,
            final_map_failed: false,
            round0_status: "ok",
            refusal_reasons: &[],
            clang: Some(&rej_c),
            verify: Some(&rej_v),
        })
        .0,
        UnitOutcome::ClangRejected
    );
    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: true,
            final_map_failed: false,
            round0_status: "ok",
            refusal_reasons: &[],
            clang: Some(&ok_c),
            verify: Some(&indet_v),
        })
        .0,
        UnitOutcome::Indeterminate
    );
    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: false,
            final_map_failed: false,
            round0_status: "ok",
            refusal_reasons: &["stay_not_honoured".into()],
            clang: None,
            verify: None,
        })
        .0,
        UnitOutcome::Refused
    );
    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: false,
            final_map_failed: false,
            round0_status: "ok",
            refusal_reasons: &[],
            clang: None,
            verify: None,
        })
        .0,
        UnitOutcome::Unchanged
    );
    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: false,
            final_map_failed: false,
            round0_status: "diagnosed",
            refusal_reasons: &[],
            clang: None,
            verify: None,
        })
        .0,
        UnitOutcome::Refused
    );

    let gap = ["rq_unemitted".to_owned()];
    for (clang, verify, expected) in [
        (&rej_c, &ok_v, UnitOutcome::Wrong),
        (&ok_c, &rej_v, UnitOutcome::Refused),
        (&ok_c, &ok_v, UnitOutcome::Verified),
    ] {
        let evidence = UnitEvidence {
            edited: true,
            final_map_failed: false,
            round0_status: "ok",
            refusal_reasons: &gap,
            clang: Some(clang),
            verify: Some(verify),
        };
        assert_eq!(classify_unit(&evidence).0, expected);
    }
}

#[test]
fn llvm_defaults_and_parse_args_validation() {
    let fx = Fixture::new("llvm-defaults");
    let layout = Layout::new(&fx.root, "llvm");
    fs::create_dir_all(&layout.build).unwrap();

    let (corpus, opts) = parse_args(&strs(&["llvm", "--from", "llvm", "--to", "acme"])).unwrap();
    assert_eq!(corpus, "llvm");
    assert_eq!(opts.max_rounds, DEFAULT_MAX_ROUNDS);
    assert_eq!(opts.verify_timeout.as_secs(), 900);
    assert_eq!(opts.only, ["llvm/lib/Support/"]);
    let (_, explicit) =
        parse_args(&strs(&["llvm", "--from", "llvm", "--to", "acme", "--only", "llvm/lib/IR/"]))
            .unwrap();
    assert_eq!(explicit.only, ["llvm/lib/IR/"]);
    let (owned, readonly, rebuilt) = resolve_ownership(&corpus, &layout, &opts).unwrap();
    assert_eq!(owned, vec![layout.dir.join(LLVM_DEFAULT_OWNED[0])]);
    assert!(readonly.is_empty());
    assert_eq!(rebuilt, vec![layout.build.clone()]);

    // Errors: missing --from, missing --to, equal --from/--to, zero --max-rounds.
    assert!(parse_args(&strs(&["llvm", "--to", "acme"])).is_err());
    assert!(parse_args(&strs(&["llvm", "--from", "llvm"])).is_err());
    assert!(parse_args(&strs(&["llvm", "--from", "llvm", "--to", "llvm"])).is_err());
    assert!(parse_args(&strs(&["llvm", "--from", "a", "--to", "b", "--max-rounds", "0"])).is_err());
    assert!(parse_args(&strs(&["llvm", "--from", "a", "--to", "b", "--write"])).is_err());
}

#[test]
fn verify_timeout_argument_requires_a_positive_second_count() {
    let prefix = strs(&["mini", "--from", "a", "--to", "b", "--verify-timeout"]);
    let explicit = [prefix.clone(), strs(&["60"])].concat();
    assert_eq!(parse_args(&explicit).unwrap().1.verify_timeout.as_secs(), 60);
    assert!(parse_args(&prefix).unwrap_err().contains("needs a value"));
    for arg in ["0", "-1", "1.5", "4294967296"] {
        let with_value = [prefix.clone(), strs(&[arg])].concat();
        assert!(parse_args(&with_value).unwrap_err().contains("positive"), "value {arg}");
    }
    let duplicate = [explicit, strs(&["--verify-timeout", "3"])].concat();
    assert!(parse_args(&duplicate).unwrap_err().contains("given twice"));
}

#[test]
fn history_parser_handles_blank_lines_and_rejects_corrupt_jsonl() {
    let line = r#"{"date":"2026-12-03T18:00:00Z","commit":"abc1234","kiln_pin":"def5678","from":"llvm","to":"acme","rounds":2,"totals":{"total":10,"wrong":0,"verified":7,"refused":2,"verify_rejected":0,"clang_rejected":1,"unchanged":0,"indeterminate":0},"top_causes":[],"wall_ns":1500000000,"peak_rss":104857600}"#;
    let pts = parse_history_jsonl(&format!("\n{line}\n\n")).unwrap();
    assert_eq!(pts.len(), 1);
    assert_eq!(
        pts[0].totals,
        OutcomeTotals {
            total: 10,
            wrong: 0,
            verified: 7,
            refused: 2,
            verify_rejected: 0,
            clang_rejected: 1,
            unchanged: 0,
            indeterminate: 0,
        }
    );
    assert!(parse_history_jsonl("{not valid json").is_err());
}

fn run_fixture(fx: &MigrateFixture, env: &Env) -> Result<bool, Failure> {
    let mut out = Vec::new();
    let result = migrate::run(&fx.repo, &fixture_args(fx, "1"), env, &mut out);
    eprintln!("{}", String::from_utf8_lossy(&out));
    result
}

fn fixture_args(fx: &MigrateFixture, jobs: &str) -> Vec<String> {
    strs(&[
        "mini",
        "--from",
        "legacy",
        "--to",
        "acme",
        "--owned",
        "src",
        "--readonly",
        "src/dep",
        "--slip",
        &fx.slip.display().to_string(),
        "-j",
        jobs,
    ])
}

fn object(items: &[(&str, Value)]) -> Value {
    Value::Object(items.iter().map(|(name, value)| ((*name).to_owned(), value.clone())).collect())
}

fn read_json(path: &Path) -> Value {
    json::parse(&fs::read(path).unwrap()).unwrap()
}

fn write_json(path: &Path, value: &Value) {
    fs::write(path, json::write_compact(value).unwrap()).unwrap();
}

fn edit_field<'a>(value: &'a mut Value, name: &str) -> &'a mut Value {
    let Value::Object(fields) = value else { panic!("expected an object") };
    if let Some(index) = fields.iter().position(|(key, _)| key == name) {
        return &mut fields[index].1;
    }
    fields.push((name.to_owned(), Value::Null));
    &mut fields.last_mut().unwrap().1
}

fn verify_report(
    selection: &[&str],
    selected: i64,
    verified: i64,
    verdict: &str,
    run_wide_failure: bool,
    failures: Vec<Value>,
) -> Value {
    let accepting = selection
        .iter()
        .filter(|id| {
            !failures
                .iter()
                .any(|failure| get_field(failure, "observer").and_then(Value::as_str) == Some(**id))
        })
        .map(|id| Value::Str((*id).to_owned()))
        .collect();
    object(&[
        ("verdict", Value::Str(verdict.to_owned())),
        (
            "selected_observers",
            Value::Array(selection.iter().map(|s| Value::Str((*s).to_owned())).collect()),
        ),
        ("accepting_observers", Value::Array(accepting)),
        ("run_wide_failure", Value::Bool(run_wide_failure)),
        (
            "observers",
            object(&[
                ("selected", Value::Int(i128::from(selected))),
                ("verified", Value::Int(i128::from(verified))),
                ("unchanged", Value::Int(0)),
            ]),
        ),
        ("not_verified", Value::Array(failures)),
    ])
}

fn summary_unit(observer: &str) -> migrate::SummaryUnit {
    migrate::SummaryUnit {
        observer: observer.to_owned(),
        main_path: "a.cpp".to_owned(),
        round0_status: "ok".to_owned(),
        edited: true,
        final_map_failed: false,
        refusal_reasons: Vec::new(),
        final_refusal_reasons: Vec::new(),
        round_evidence: Value::Array(Vec::new()),
        survey_digest_indeterminate: Value::Object(Vec::new()),
    }
}

/// §6.6, WA-1 x1 and R1. Exact membership, positive states, and a
/// consistent run verdict are all needed.
#[test]
fn verify_requires_positive_evidence_for_the_edited_set() {
    let a = summary_unit("a");
    let selected = [&a];
    let good = verify_report(&["a"], 1, 1, "verified", false, vec![]);
    assert_eq!(
        migrate::parse_verify_verdicts(&good, &selected).unwrap().get("a"),
        Some(&VerifyVerdict::Accepted)
    );
    let mut missing_verdict = good;
    let Value::Object(fields) = &mut missing_verdict else { unreachable!() };
    fields.retain(|(name, _)| name != "verdict");
    let mut spelling_failure = verify_report(&["a"], 1, 1, "not_verified", true, vec![]);
    *edit_field(&mut spelling_failure, "spellings") =
        object(&[("failed", Value::Array(vec![Value::Str("unseen".into())]))]);
    let reports = [
        json::parse(b"{}").unwrap(),
        missing_verdict,
        verify_report(&["a"], 0, 1, "verified", false, vec![]),
        verify_report(&["b"], 1, 1, "verified", false, vec![]),
        verify_report(&["a", "a"], 1, 1, "verified", false, vec![]),
        verify_report(&[], 0, 0, "not_verified", false, vec![]),
        verify_report(&["a"], 1, 0, "verified", false, vec![]),
        verify_report(&["a"], 1, 1, "not_verified", false, vec![]),
        verify_report(&["a"], 1, 1, "incomplete", false, vec![]),
        spelling_failure,
    ];
    for report in reports {
        let verdicts = migrate::parse_verify_verdicts(&report, &selected).unwrap_or_default();
        let evidence = UnitEvidence {
            edited: true,
            final_map_failed: false,
            round0_status: "ok",
            refusal_reasons: &[],
            clang: Some(&ClangVerdict::Accepted),
            verify: verdicts.get("a"),
        };
        assert_eq!(
            classify_unit(&evidence),
            (UnitOutcome::Indeterminate, Some("verify_report".to_owned())),
            "accepted report {report:?}",
        );
    }
}

#[test]
fn verify_acceptance_ids_must_be_unique_members_of_the_edited_set() {
    let a = summary_unit("a");
    let b = summary_unit("b");
    let edited = [&a, &b];
    let mut report = verify_report(&["a", "b"], 2, 2, "verified", false, vec![]);
    let accepted = migrate::parse_verify_verdicts(&report, &edited).unwrap();
    assert_eq!(
        accepted,
        BTreeMap::from([
            ("a".into(), VerifyVerdict::Accepted),
            ("b".into(), VerifyVerdict::Accepted)
        ])
    );
    for ids in [["a", "a"], ["a", "unselected"]] {
        *edit_field(&mut report, "accepting_observers") =
            Value::Array(ids.map(|id| Value::Str(id.to_owned())).to_vec());
        assert!(migrate::parse_verify_verdicts(&report, &edited).is_none(), "IDs {ids:?}");
    }
}

/// An empty object or malformed report on exit 0 certifies no image.
#[test]
fn empty_verify_report_cannot_certify_or_create_a_wrong_unit() {
    let fx = MigrateFixture::new(false);
    fs::write(fx.stage.join("verify-exit"), "0").unwrap();
    let report = fx.stage.join("verify-report.json");
    for contents in ["{}", "{"] {
        fs::write(&report, contents).unwrap();
        assert!(run_fixture(&fx, &fx.env()).unwrap());
        let res = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
        let totals = get_field(&res, "totals").unwrap();
        assert_eq!(get_u64(totals, "verified"), Some(0));
        assert_eq!(get_u64(totals, "wrong"), Some(0));
        assert_eq!(get_u64(totals, "indeterminate"), Some(4));
        let Value::Array(units) = get_field(&res, "units").unwrap() else { unreachable!() };
        assert_eq!(
            units
                .iter()
                .filter(|unit| get_field(unit, "cause").and_then(Value::as_str)
                    == Some("verify_report"))
                .count(),
            4
        );
        let selected = fs::read_to_string(fx.stage.join("verify-selection")).unwrap();
        assert_eq!(selected.lines().count(), 4);
    }
}

/// §6.6, WA-2 x3. A missing plan observer cannot shrink the denominator.
#[test]
fn migration_summary_must_cover_the_plan_selection() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    let Value::Array(units) = edit_field(&mut summary, "units") else { unreachable!() };
    units.pop();
    write_json(&path, &summary);
    assert!(
        matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg)) if msg.contains("selected observers"))
    );
    let history = read_json(&history_path(&fx.repo, "mini"));
    assert_eq!(get_field(&history, "status").and_then(Value::as_str), Some("error"));
}

/// §6.6, SF x5. Missing totals do not default to a zero count.
#[test]
fn migration_history_rejects_each_missing_total() {
    let good = br#"{"totals":{"total":3,"wrong":0,"verified":3,"refused":0,"verify_rejected":0,"clang_rejected":0,"unchanged":0,"indeterminate":0}}"#;
    let entry = json::parse(good).unwrap();
    assert!(parse_history_jsonl(&json::write_compact(&entry).unwrap()).is_ok());
    for missing in [
        "total",
        "wrong",
        "verified",
        "refused",
        "verify_rejected",
        "clang_rejected",
        "unchanged",
        "indeterminate",
    ] {
        let mut entry = entry.clone();
        let Value::Object(totals) = edit_field(&mut entry, "totals") else { unreachable!() };
        totals.retain(|(key, _)| key != missing);
        let line = json::write_compact(&entry).unwrap();
        assert!(parse_history_jsonl(&line).unwrap_err().contains(missing));
    }
}

/// §6.6, MF-2 x6 and SF x7. Keep the selection and round evidence portable,
/// and attribute a rejected image with a known gap to that gap.
#[test]
fn migration_records_relative_rounds_and_known_gaps() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    let detail = Value::Str(format!("map stalled at {}/dep/keep.h", fx.layout.src.display()));
    let Value::Array(rounds) = edit_field(&mut summary, "rounds") else { unreachable!() };
    *edit_field(&mut rounds[0], "fold_error") = detail.clone();
    let Value::Array(units) = edit_field(&mut summary, "units") else { unreachable!() };
    let accepted = units
        .iter_mut()
        .find(|unit| {
            get_field(unit, "main_path")
                .and_then(Value::as_str)
                .is_some_and(|path| path.ends_with("/ok_tu.cpp"))
        })
        .unwrap();
    *edit_field(accepted, "survey_digest_indeterminate") =
        object(&[("unaccounted", Value::Int(1)), ("unsupported", Value::Int(2))]);
    let unit = units
        .iter_mut()
        .find(|unit| {
            get_field(unit, "main_path")
                .and_then(Value::as_str)
                .is_some_and(|path| path.ends_with("/clang_rejected_tu.cpp"))
        })
        .unwrap();
    *edit_field(unit, "refusal_reasons") = Value::Array(vec![Value::Str("rq_unemitted".into())]);
    *edit_field(unit, "final_refusal_reasons") =
        Value::Array(vec![Value::Str("rq_unemitted".into())]);
    *edit_field(unit, "round_evidence") = Value::Array(vec![object(&[
        ("round", Value::Int(2)),
        ("rq_dropped", object(&[("reroot", Value::Int(1))])),
        ("map_failure", detail),
        ("h_violation", Value::Int(0)),
    ])]);
    write_json(&path, &summary);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let path = result_path(&fx.repo, "mini", "legacy", "acme");
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains(fx.corpus_root.to_str().unwrap()), "{text}");
    assert!(text.contains("map stalled at dep/keep.h"));
    assert!(text.contains("unsupported"));
    assert!(text.contains("reroot"));
    let res = read_json(&path);
    let totals = get_field(&res, "totals").unwrap();
    assert_eq!(get_u64(totals, "verified"), Some(1));
    assert_eq!(get_u64(totals, "verify_rejected"), Some(1));
    assert_eq!(get_u64(totals, "refused"), Some(2));
    assert_eq!(get_u64(totals, "clang_rejected"), Some(0));
    let history = history_path(&fx.repo, "mini");
    assert!(history.starts_with(fx.repo.join("bench/history")));
    let point = read_json(&history);
    for field in ["selection", "slip_digest", "stop_reason", "status"] {
        assert_eq!(get_field(&point, field).unwrap(), get_field(&res, field).unwrap());
    }
}

/// §6.6, MF-2 x8. `O_APPEND` with a single locked record write preserves
/// every line under concurrent writers.
#[test]
fn concurrent_migration_history_appends_preserve_each_record() {
    let fixture = Fixture::empty("concurrent-history");
    let path = history_path(&fixture.root, "mini");
    let pad = Value::Str("x".repeat(2000));
    std::thread::scope(|pool| {
        for writer in 0..16 {
            let (path, pad) = (&path, &pad);
            pool.spawn(move || {
                for sequence in 0..300 {
                    let row = object(&[
                        ("writer", Value::Int(writer)),
                        ("sequence", Value::Int(sequence)),
                        ("pad", pad.clone()),
                    ]);
                    migrate::append_history_line(path, &row).unwrap();
                }
            });
        }
    });
    let text = fs::read_to_string(path).unwrap();
    let rows: std::collections::BTreeSet<_> = text
        .lines()
        .map(|line| {
            let row = json::parse(line.as_bytes()).unwrap();
            (get_u64(&row, "writer").unwrap(), get_u64(&row, "sequence").unwrap())
        })
        .collect();
    assert_eq!(rows.len(), 16 * 300);
    assert_eq!(text.lines().count(), rows.len());
}

/// §6.6, SF R2. A crash, signal, or unexpected status fails the oracle
/// before the fixture can count the image as accepted.
#[test]
fn abnormal_clang_status_cannot_accept_an_image() {
    let fx = MigrateFixture::new(false);
    let dir = fx.repo.join("fake-bin");
    fs::create_dir_all(&dir).unwrap();
    for (name, script, expected) in [
        ("exit", "#!/bin/sh\nexit 7\n", "abnormal exit 7"),
        ("signal", "#!/bin/sh\nkill -TERM $$\n", "killed by signal"),
    ] {
        let case = dir.join(name);
        fs::create_dir(&case).unwrap();
        let compiler = case.join(&fx.clangxx_name);
        fs::write(&compiler, script).unwrap();
        fs::set_permissions(&compiler, fs::Permissions::from_mode(0o755)).unwrap();
        let env = compiler_env(&fx, &case, &compiler);
        assert!(
            matches!(run_fixture(&fx, &env), Err(Failure::Error(msg)) if msg.contains(expected))
        );
    }
    let text = fs::read_to_string(history_path(&fx.repo, "mini")).unwrap();
    assert_eq!(text.lines().count(), 2);
    assert!(parse_history_jsonl(&text).unwrap().is_empty());
}

/// §6.6, MF-3. Touch enough pages in a direct child to distinguish its
/// sampled peak from the test runner's resident size.
#[test]
fn measured_migration_child_reports_its_allocation() {
    const CHILD: &str = "SLIP_MIGRATE_RSS_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let pages = vec![42u8; 64 * 1024 * 1024];
        std::hint::black_box(&pages);
        std::thread::sleep(std::time::Duration::from_millis(100));
        return;
    }
    let mut child = std::process::Command::new(std::env::current_exe().unwrap());
    child.env(CHILD, "1").args(["--exact", "measured_migration_child_reports_its_allocation"]);
    let result =
        xtask::transform::run::run_measured(child, Some(std::time::Duration::from_secs(10)))
            .unwrap();
    assert!(result.status.success());
    assert!(result.peak_rss >= 64 * 1024 * 1024, "sampled peak: {}", result.peak_rss);
}

/// §6.6 and OWN-G2. An unlisted declaring file is exit 2 with no history;
/// other fold failures retain their denominator and a path-free cause.
#[test]
fn fold_errors_record_blocked_observers_except_unlisted_files() {
    let fx = MigrateFixture::new(false);
    fs::write(fx.stage.join("migrate-input-error"), "").unwrap();
    assert!(
        matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg)) if msg.contains("unlisted_declaring_file"))
    );
    let history = history_path(&fx.repo, "mini");
    assert!(!history.exists());
    fs::remove_file(fx.stage.join("migrate-input-error")).unwrap();

    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    *edit_field(&mut summary, "stop_reason") = Value::Str("fold_error".into());
    *edit_field(&mut summary, "overlay") = Value::Null;
    let Value::Array(units) = edit_field(&mut summary, "units") else { unreachable!() };
    for unit in units {
        *edit_field(unit, "edited") = Value::Bool(false);
        let reasons = Value::Array(vec![Value::Str("to_not_namespace".into())]);
        *edit_field(unit, "refusal_reasons") = reasons.clone();
        *edit_field(unit, "final_refusal_reasons") = reasons;
    }
    write_json(&path, &summary);
    fs::write(fx.stage.join("migrate-exit"), "1").unwrap();
    assert!(!run_fixture(&fx, &fx.env()).unwrap());
    let point = read_json(&history);
    assert_eq!(get_field(&point, "stop_reason").and_then(Value::as_str), Some("fold_error"));
    assert_eq!(get_field(&point, "status").and_then(Value::as_str), Some("error"));
    assert_eq!(get_u64(&point, "blocked_by_fold"), Some(6));
}

fn row_named<'a>(value: &'a Value, field: &str, file: &str) -> &'a Value {
    get_field(value, "units")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .find(|row| {
            get_field(row, field).and_then(Value::as_str).is_some_and(|p| p.ends_with(file))
        })
        .unwrap()
}

fn edit_summary_unit<'a>(summary: &'a mut Value, file: &str) -> &'a mut Value {
    let Value::Array(units) = edit_field(summary, "units") else { unreachable!() };
    units
        .iter_mut()
        .find(|row| {
            get_field(row, "main_path").and_then(Value::as_str).is_some_and(|p| p.ends_with(file))
        })
        .unwrap()
}

fn fixture_result(fx: &MigrateFixture) -> Value {
    read_json(&result_path(&fx.repo, "mini", "legacy", "acme"))
}

fn assert_error_point(fx: &MigrateFixture) {
    let history = fs::read_to_string(history_path(&fx.repo, "mini")).unwrap();
    let point = json::parse(history.lines().last().unwrap().as_bytes()).unwrap();
    assert_eq!(get_field(&point, "status").and_then(Value::as_str), Some("error"));
}

#[test]
fn malformed_migration_summary_cannot_default_to_evidence() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("summary.json");
    let original = read_json(&path);
    for (file, key, value) in [
        (Some("clang_rejected_tu.cpp"), "edited", None),
        (Some("clang_rejected_tu.cpp"), "edited", Some(Value::Str("true".into()))),
        (Some("refused_tu.cpp"), "refusal_reasons", Some(Value::Array(vec![Value::Int(1)]))),
        (Some("refused_tu.cpp"), "refusal_reasons", Some(Value::Str("refusal".into()))),
        (Some("clang_rejected_tu.cpp"), "final_refusal_reasons", None),
        (Some("clang_rejected_tu.cpp"), "final_refusal_reasons", Some(Value::Str("gap".into()))),
        (
            Some("clang_rejected_tu.cpp"),
            "final_refusal_reasons",
            Some(Value::Array(vec![Value::Int(1)])),
        ),
        (Some("clang_rejected_tu.cpp"), "final_map_failed", Some(Value::Int(1))),
        (Some("clang_rejected_tu.cpp"), "round0_status", None),
        (
            Some("clang_rejected_tu.cpp"),
            "round_evidence",
            Some(Value::Array(vec![Value::Bool(true)])),
        ),
        (
            Some("clang_rejected_tu.cpp"),
            "survey_digest_indeterminate",
            Some(Value::Array(Vec::new())),
        ),
        (None, "stop_reason", None),
        (None, "rounds_run", Some(Value::Str("2".into()))),
        (None, "rounds_run", Some(Value::Int(1))),
        (None, "overlay", Some(Value::Bool(false))),
        (None, "changed_files", Some(Value::Array(vec![Value::Int(2)]))),
        (None, "phases", Some(Value::Array(Vec::new()))),
    ] {
        let mut summary = original.clone();
        let at = match file {
            Some(file) => edit_summary_unit(&mut summary, file),
            None => &mut summary,
        };
        if let Some(value) = value {
            *edit_field(at, key) = value;
        } else if let Value::Object(fields) = at {
            fields.retain(|(name, _)| name != key);
        }
        write_json(&path, &summary);
        assert!(
            matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg)) if msg.contains(key)),
            "accepted bad summary field {key}"
        );
        assert_error_point(&fx);
    }
    write_json(&path, &original);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
}

#[test]
fn final_map_failure_requires_a_final_reason() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("summary.json");
    let original = read_json(&path);
    for (file, history) in [("unchanged_tu.cpp", &[][..]), ("ok_tu.cpp", &["map_missing"][..])] {
        let mut summary = original.clone();
        let unit = edit_summary_unit(&mut summary, file);
        *edit_field(unit, "final_map_failed") = Value::Bool(true);
        *edit_field(unit, "refusal_reasons") =
            Value::Array(history.iter().map(|reason| Value::Str((*reason).to_owned())).collect());
        write_json(&path, &summary);
        assert!(matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg))
            if msg.contains("`final_map_failed` with empty `final_refusal_reasons`")));
        assert_error_point(&fx);
    }
}

#[test]
fn final_refusals_must_appear_in_cumulative_reasons() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("summary.json");
    let original = read_json(&path);
    for (file, map_failed) in [("unchanged_tu.cpp", false), ("ok_tu.cpp", true)] {
        let mut summary = original.clone();
        let unit = edit_summary_unit(&mut summary, file);
        *edit_field(unit, "final_map_failed") = Value::Bool(map_failed);
        *edit_field(unit, "final_refusal_reasons") =
            Value::Array(vec![Value::Str("unplanned_refusal".into())]);
        if map_failed {
            *edit_field(unit, "refusal_reasons") =
                Value::Array(vec![Value::Str("stay_not_honoured".into())]);
        }
        write_json(&path, &summary);
        assert!(matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg))
            if msg.contains("`final_refusal_reasons` outside `refusal_reasons`")));
        assert_error_point(&fx);
    }
}

fn assert_verify_agreement_rejection(reason: &str) {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("verify-report.json");
    let original = read_json(&path);
    let summary = read_json(&fx.stage.join("summary.json"));
    let observer =
        |file| get_field(row_named(&summary, "main_path", file), "observer").unwrap().clone();
    let target = observer("ok_tu.cpp");
    let already_rejected = observer("verify_rejected_tu.cpp");
    for (named, expected) in [(&target, "verify_rejected"), (&already_rejected, "verified")] {
        let mut report = original.clone();
        *edit_field(&mut report, "agreement") =
            object(&[(reason, Value::Array(vec![object(&[("observer", named.clone())])]))]);
        write_json(&path, &report);
        assert!(run_fixture(&fx, &fx.env()).unwrap());
        let result = fixture_result(&fx);
        let row = row_named(&result, "main", "ok_tu.cpp");
        assert_eq!(get_field(row, "outcome").and_then(Value::as_str), Some(expected));
        if named == &target {
            assert_eq!(get_field(row, "cause").and_then(Value::as_str), Some(reason));
        }
    }
}

#[test]
fn verify_stale_agreement_rejects_the_named_observer() {
    assert_verify_agreement_rejection("stale");
}

#[test]
fn verify_pending_ownership_rejects_the_named_observer() {
    assert_verify_agreement_rejection("ownership_pending");
}

#[test]
fn invalid_verify_agreement_cannot_grant_acceptance() {
    let fixture = MigrateFixture::new(false);
    let path = fixture.stage.join("verify-report.json");
    let mut report = read_json(&path);
    *edit_field(&mut report, "agreement") = Value::Array(Vec::new());
    write_json(&path, &report);
    assert!(run_fixture(&fixture, &fixture.env()).unwrap());
    let result = fixture_result(&fixture);
    let row = row_named(&result, "main", "ok_tu.cpp");
    assert_eq!(get_field(row, "outcome").and_then(Value::as_str), Some("indeterminate"));
    assert_eq!(get_field(row, "cause").and_then(Value::as_str), Some("verify_report"));
}

#[test]
fn verify_process_status_must_match_a_coherent_report() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("verify-report.json");
    let report = read_json(&path);
    let ids: Vec<&str> = get_field(&report, "selected_observers")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(|id| id.as_str().unwrap())
        .collect();
    let accepting = verify_report(&ids, 4, 4, "verified", false, Vec::new());
    write_json(&path, &accepting);
    // A real disagreement from the clang-rejected unit is visible when exit 0
    // agrees with the report. Exit 1 with exactly the same report grants nothing.
    fs::write(fx.stage.join("verify-exit"), "0").unwrap();
    assert!(!run_fixture(&fx, &fx.env()).unwrap());
    fs::write(fx.stage.join("verify-exit"), "1").unwrap();
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let res = fixture_result(&fx);
    let totals = get_field(&res, "totals").unwrap();
    assert_eq!(get_u64(totals, "verified"), Some(0));
    assert_eq!(get_u64(totals, "wrong"), Some(0));
    assert_eq!(get_u64(totals, "indeterminate"), Some(4));
}

#[test]
fn verify_infrastructure_failure_records_an_error() {
    let fx = MigrateFixture::new(false);
    let exit = fx.stage.join("verify-exit");
    let signal = fx.stage.join("verify-signal");
    fs::write(&exit, "2").unwrap();
    assert!(
        matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg)) if msg.contains("exit status: 2"))
    );
    assert_error_point(&fx);
    fs::remove_file(&exit).unwrap();
    fs::write(&signal, "").unwrap();
    assert!(
        matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg)) if msg.contains("signal"))
    );
    assert_error_point(&fx);
    fs::remove_file(signal).unwrap();
    fs::write(exit, "0").unwrap();
    fs::remove_file(fx.stage.join("verify-report.json")).unwrap();
    assert!(
        matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg)) if msg.contains("cannot read slip verify report"))
    );
    assert_error_point(&fx);
}

#[test]
fn verify_incomplete_exit_preserves_a_matching_report() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("verify-report.json");
    let original = read_json(&path);
    let ids: Vec<_> = get_field(&original, "selected_observers")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    let failures = ids
        .iter()
        .map(|id| {
            object(&[
                ("observer", Value::Str((*id).to_owned())),
                ("state", Value::Str("unverifiable".to_owned())),
                ("message", Value::Str("worker evidence incomplete".to_owned())),
                ("findings", Value::Int(0)),
                ("indeterminate", Value::Int(0)),
            ])
        })
        .collect();
    write_json(&path, &verify_report(&ids, 4, 0, "incomplete", false, failures));
    fs::write(fx.stage.join("verify-exit"), "4").unwrap();
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let result = fixture_result(&fx);
    let row = row_named(&result, "main", "ok_tu.cpp");
    assert_eq!(get_field(row, "outcome").and_then(Value::as_str), Some("indeterminate"));
    assert_eq!(
        get_field(row, "cause").and_then(Value::as_str),
        Some("unverifiable:worker evidence incomplete")
    );
}

#[test]
fn an_earlier_kept_report_cannot_certify_a_later_run() {
    let fx = MigrateFixture::new(false);
    let mut args = fixture_args(&fx, "1");
    args.push("--keep".to_owned());
    assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()).unwrap());

    let parent = fx.layout.dir.join("migrate");
    let kept = fs::read_dir(&parent).unwrap().next().unwrap().unwrap().path();
    let report = kept.join("verify-report.json");
    let original = fs::read(&report).unwrap();
    fs::remove_file(fx.stage.join("verify-report.json")).unwrap();
    assert!(matches!(migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()),
                 Err(Failure::Error(msg)) if msg.contains("cannot read slip verify report")));
    assert_error_point(&fx);
    assert_eq!(fs::read_dir(parent).unwrap().count(), 2);
    assert_eq!(fs::read(report).unwrap(), original);
}

#[test]
fn verify_child_has_a_bounded_wait() {
    use std::process::Command;
    use std::time::Duration;
    let mut quick = Command::new("sh");
    quick.args(["-c", "exit 0"]);
    assert!(
        migrate::run_verify_child(quick, "verify", Duration::from_secs(2))
            .unwrap()
            .status
            .success()
    );
    let mut hung = Command::new("sleep");
    hung.arg("30");
    assert!(
        migrate::run_verify_child(hung, "verify", Duration::from_millis(50))
            .unwrap_err()
            .contains("slip verify timed out")
    );
}

#[test]
fn verify_timeout_bounds_both_judge_subprocesses() {
    let fx = MigrateFixture::new(false);
    let mut args = fixture_args(&fx, "1");
    args.extend(strs(&["--verify-timeout", "1"]));
    for phase in ["parse", "verify"] {
        let delay = fx.stage.join(format!("{phase}-delay"));
        fs::write(&delay, "3").unwrap();
        let result = migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new());
        assert!(
            matches!(result, Err(Failure::Error(ref msg))
            if msg.contains(&format!("slip {phase} timed out after 1s"))),
            "{result:?}"
        );
        assert_error_point(&fx);
        fs::remove_file(delay).unwrap();
    }
    assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()).unwrap());
}

#[test]
fn unedited_final_map_failure_is_refused_as_incomplete() {
    let evidence = UnitEvidence {
        edited: false,
        final_map_failed: true,
        round0_status: "ok",
        refusal_reasons: &[],
        clang: None,
        verify: None,
    };
    assert_eq!(classify_unit(&evidence), (UnitOutcome::Refused, Some("map_incomplete".into())));

    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    let file = "unchanged_tu.cpp";
    let unit = edit_summary_unit(&mut summary, file);
    let map_reason = Value::Str("map_missing".into());
    *edit_field(unit, "final_map_failed") = Value::Bool(true);
    *edit_field(unit, "refusal_reasons") =
        Value::Array(vec![Value::Str("stay_not_honoured".into()), map_reason.clone()]);
    *edit_field(unit, "final_refusal_reasons") = Value::Array(vec![map_reason]);
    write_json(&path, &summary);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let result = fixture_result(&fx);
    let row = row_named(&result, "main", file);
    assert_eq!(get_field(row, "outcome").and_then(Value::as_str), Some("refused"));
    assert_eq!(get_field(row, "cause").and_then(Value::as_str), Some("map_incomplete"));
}

#[test]
fn unedited_pin_preserves_the_resolved_refusal_cause() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    let pinned = edit_summary_unit(&mut summary, "refused_tu.cpp");
    *edit_field(pinned, "final_refusal_reasons") = Value::Array(Vec::new());
    write_json(&path, &summary);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let result = fixture_result(&fx);
    let held = row_named(&result, "main", "refused_tu.cpp");
    assert_eq!(get_field(held, "outcome").and_then(Value::as_str), Some("refused"));
    assert_eq!(get_field(held, "cause").and_then(Value::as_str), Some("stay_not_honoured"));
    let untouched = row_named(&result, "main", "unchanged_tu.cpp");
    assert_eq!(get_field(untouched, "outcome").and_then(Value::as_str), Some("unchanged"));
}

#[test]
fn edited_final_map_failures_refuse_even_with_two_accepting_judges() {
    for planted_wrong in [false, true] {
        let fx = MigrateFixture::new(planted_wrong);
        let path = fx.stage.join("summary.json");
        let mut summary = read_json(&path);
        for file in ["ok_tu.cpp", "clang_rejected_tu.cpp"] {
            let unit = edit_summary_unit(&mut summary, file);
            let failures = Value::Array(vec![Value::Str("unplanned_refusal".to_owned())]);
            *edit_field(unit, "final_map_failed") = Value::Bool(true);
            *edit_field(unit, "refusal_reasons") = failures.clone();
            *edit_field(unit, "final_refusal_reasons") = failures;
        }
        // This rejected image's final plan recovered from its historical stay refusal.
        let earlier = edit_summary_unit(&mut summary, "verify_rejected_tu.cpp");
        *edit_field(earlier, "refusal_reasons") =
            Value::Array(vec![Value::Str("stay_not_honoured".to_owned())]);
        write_json(&path, &summary);
        assert_eq!(run_fixture(&fx, &fx.env()).unwrap(), !planted_wrong);
        let res = fixture_result(&fx);
        let passed = row_named(&res, "main", "ok_tu.cpp");
        assert_eq!(get_field(passed, "outcome").and_then(Value::as_str), Some("refused"));
        assert_eq!(get_field(passed, "cause").and_then(Value::as_str), Some("map_incomplete"));
        let broken = row_named(&res, "main", "clang_rejected_tu.cpp");
        let want = if planted_wrong { "wrong" } else { "refused" };
        assert_eq!(get_field(broken, "outcome").and_then(Value::as_str), Some(want));
        let recovered = row_named(&res, "main", "verify_rejected_tu.cpp");
        assert_eq!(
            get_field(recovered, "outcome").and_then(Value::as_str),
            Some("verify_rejected")
        );
    }
}

#[test]
fn migration_plot_rejects_inconsistent_or_overflowed_totals() {
    let normal = "{\"totals\":{\"total\":3,\"wrong\":0,\"verified\":3,\"refused\":0,\"verify_rejected\":0,\"clang_rejected\":0,\"unchanged\":0,\"indeterminate\":0}}";
    assert_eq!(parse_history_jsonl(normal).unwrap().len(), 1);
    let invalid = normal.replace("\"total\":3", "\"total\":10");
    assert!(parse_history_jsonl(&invalid).unwrap_err().contains("sum to total"));
    let overflow = normal.replace("\"wrong\":0", "\"wrong\":18446744073709551615");
    assert!(parse_history_jsonl(&overflow).unwrap_err().contains("sum to total"));
}

#[test]
fn migration_records_judge_worker_and_coordinator_peaks() {
    use std::process::Command;

    const MIB: u64 = 1024 * 1024;
    let fx = MigrateFixture::new(false);
    let bin = fx.repo.join("memory-judge");
    fs::create_dir(&bin).unwrap();
    let clang = bin.join(&fx.clangxx_name);
    let input = fx.stage.join("judge.c");
    fs::write(
        &input,
        r#"
#include <dirent.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
int main(void) {
    size_t bytes = 16 * 1024 * 1024;
    volatile char *memory = malloc(bytes);
    if (!memory) return 9;
    for (size_t i = 0; i < bytes; i += 4096) memory[i] = 42;
    const char *tmp = getenv("TMPDIR");
    char path[4096];
    snprintf(path, sizeof(path), "%s/rss-ready-%ld", tmp, (long)getpid());
    FILE *ready = fopen(path, "w");
    if (!ready) return 8;
    fclose(ready);
    for (int attempt = 0; attempt < 600; ++attempt) {
        DIR *dir = opendir(tmp);
        if (!dir) return 7;
        int started = 0;
        struct dirent *entry;
        while ((entry = readdir(dir))) {
            if (strncmp(entry->d_name, "rss-ready-", 10) == 0) ++started;
        }
        closedir(dir);
        if (started >= 2) {
            usleep(150000);
            return memory[0] == 42 ? 0 : 6;
        }
        usleep(10000);
    }
    return 5;
}
"#,
    )
    .unwrap();
    let compile = Command::new(&fx.clangxx)
        .args(["-x", "c"])
        .arg(input)
        .arg("-o")
        .arg(&clang)
        .output()
        .unwrap();
    assert!(compile.status.success(), "{}", String::from_utf8_lossy(&compile.stderr));
    let env = compiler_env(&fx, &bin, &clang);

    let report = read_json(&fx.stage.join("verify-report.json"));
    let ids = get_field(&report, "selected_observers").unwrap().as_array().unwrap();
    let jobs: Vec<_> = ids
        .iter()
        .take(2)
        .enumerate()
        .map(|(i, id)| Job {
            observer: Digest::from_hex(id.as_str().unwrap()).unwrap(),
            attempt: 1,
            end: End::Completed,
            shard: Some(content_digest(b"verify fixture shard")),
            queued_ns: 0,
            wall_ns: 1,
            cpu_ns: 1,
            peak_rss: if i == 0 { 64 * MIB } else { 42 * MIB },
            estimate: 0,
        })
        .collect();
    let summary = read_json(&fx.stage.join("summary.json"));
    let run = RunRecord {
        run: Run {
            tool_slip: "0.0.0".to_owned(),
            tool_kiln: "1.4.0".to_owned(),
            plan: Digest::from_hex(get_field(&summary, "plan").unwrap().as_str().unwrap()).unwrap(),
            phase: Phase::Verify,
            round: 1,
            started_unix_ns: 0,
            wall_ns: 1,
            cores: 2,
            workers_max: 2,
            memory_budget: 0,
            peak_rss_sum: 100 * MIB,
        },
        jobs,
    };
    fs::write(fx.stage.join("verify-run-record"), run.to_bytes()).unwrap();
    let parse_path = fx.stage.join("parse-run-record");
    let mut parse_run = run.clone();
    parse_run.run.phase = Phase::Map;
    parse_run.run.round = 0;
    parse_run.jobs[0].peak_rss = 80 * MIB;
    parse_run.run.peak_rss_sum = 94 * MIB;
    fs::write(&parse_path, parse_run.to_bytes()).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["corpus", "migrate"])
        .args(fixture_args(&fx, "2"))
        .env("CARGO_MANIFEST_DIR", fx.repo.join("xtask"))
        .env("SLIP_CORPUS_DIR", &fx.corpus_root)
        .env("PATH", env.path.unwrap())
        .env_remove("MAKEFLAGS")
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
    let result = fixture_result(&fx);
    let phases = get_field(&result, "phases").unwrap();
    let peaks = |phase| {
        let phase = get_field(phases, phase).unwrap();
        (get_u64(phase, "peak_rss_max").unwrap(), get_u64(phase, "peak_rss_sum").unwrap())
    };
    assert_eq!(peaks("survey"), (16 * MIB, 28 * MIB));
    assert_eq!(peaks("plan"), (24 * MIB, 40 * MIB));
    assert_eq!(peaks("apply"), (0, 0));
    assert_eq!(peaks("coordinator"), (32 * MIB, 32 * MIB));
    // The largest individual peak is from parse, and the largest sum is from verify.
    assert_eq!(peaks("verify"), (80 * MIB, 100 * MIB));
    let (max, sum) = peaks("clang");
    assert!(max >= 16 * MIB, "clang maximum was {max}");
    assert!(sum >= 32 * MIB && sum > max, "clang sum {sum}, maximum {max}");

    // A worker high-water mark can exceed the sampled sum between samples.
    parse_run.jobs[0].peak_rss = 192 * MIB;
    parse_run.run.peak_rss_sum = 96 * MIB;
    fs::write(&parse_path, parse_run.to_bytes()).unwrap();
    write_toolchain_json(&fx.stage, &fx.clangxx);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let result = fixture_result(&fx);
    let verify = get_field(get_field(&result, "phases").unwrap(), "verify").unwrap();
    assert_eq!(get_u64(verify, "peak_rss_max"), Some(192 * MIB));
    assert_eq!(get_u64(verify, "peak_rss_sum"), Some(192 * MIB));
}
fn zz_unit_mut<'a>(summary: &'a mut Value, suffix: &str) -> &'a mut Value {
    let Value::Array(units) = edit_field(summary, "units") else { panic!("units") };
    units
        .iter_mut()
        .find(|u| {
            get_field(u, "main_path").and_then(Value::as_str).is_some_and(|p| p.ends_with(suffix))
        })
        .unwrap()
}

fn zz_outcome(res: &Value, suffix: &str) -> (String, Option<String>) {
    let Value::Array(units) = get_field(res, "units").unwrap() else { panic!() };
    let u = units
        .iter()
        .find(|u| {
            get_field(u, "main")
                .and_then(Value::as_str)
                .is_some_and(|p| p.ends_with(suffix.trim_start_matches('/')))
        })
        .unwrap();
    (
        get_field(u, "outcome").and_then(Value::as_str).unwrap().to_owned(),
        get_field(u, "cause").and_then(Value::as_str).map(str::to_owned),
    )
}

fn zz_edit_summary(fx: &MigrateFixture, f: impl FnOnce(&mut Value)) {
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    f(&mut summary);
    write_json(&path, &summary);
}

/// Old x1, re-run against the new parser.
#[test]
fn zz_review272r3_r2_r1_x1_reports_without_evidence() {
    let u = summary_unit("a");
    let reports = [
        "{}",
        r#"{"verdict":"not verified","observers":{"plan":1,"selected":0,"verified":0},"not_verified":[]}"#,
        r#"{"verdict":"not_verified","observers":{"plan":1,"selected":1,"verified":1},"not_verified":[],"spellings":{"failed":1}}"#,
        r#"{"verdict":"incomplete","observers":{"plan":1,"selected":1,"verified":0},"not_verified":[]}"#,
        // new variants: complete harness fields
        r#"{"verdict":"incomplete","selected_observers":["a"],"accepting_observers":["a"],"run_wide_failure":false,"observers":{"selected":1,"verified":1,"unchanged":0},"not_verified":[]}"#,
        r#"{"verdict":"not_verified","selected_observers":["a"],"accepting_observers":["a"],"run_wide_failure":true,"observers":{"selected":1,"verified":1,"unchanged":0},"not_verified":[]}"#,
        r#"{"verdict":"verified","selected_observers":["a"],"accepting_observers":["a"],"run_wide_failure":false,"observers":{"selected":1,"verified":1,"unchanged":0},"not_verified":[{"observer":"a","state":"mismatch","message":"","findings":1,"indeterminate":0}]}"#,
        r#"{"verdict":"verified","selected_observers":["a"],"accepting_observers":["a"],"run_wide_failure":false,"observers":{"selected":1,"verified":1,"unchanged":0},"not_verified":[],"agreement":{"stale":[{"observer":"a"}]}}"#,
        r#"{"verdict":"verified","selected_observers":["a"],"accepting_observers":["a"],"run_wide_failure":false,"observers":{"selected":1,"verified":1,"unchanged":0},"not_verified":[],"agreement":{"stale":"x"}}"#,
        r#"{"verdict":"verified","selected_observers":["a"],"accepting_observers":[],"run_wide_failure":false,"observers":{"selected":1,"verified":1,"unchanged":0},"not_verified":[]}"#,
        r#"{"verdict":"verified","selected_observers":["a"],"accepting_observers":["a","a"],"run_wide_failure":false,"observers":{"selected":1,"verified":1,"unchanged":0},"not_verified":[]}"#,
        r#"{"verdict":"verified","selected_observers":["a"],"accepting_observers":["a"],"run_wide_failure":"false","observers":{"selected":1,"verified":1,"unchanged":0},"not_verified":[]}"#,
        r#"{"verdict":"verified","selected_observers":["a"],"accepting_observers":["a"],"run_wide_failure":false,"observers":{"selected":1,"verified":1},"not_verified":[]}"#,
        r#"{"verdict":"verified","selected_observers":["a"],"accepting_observers":["a"],"run_wide_failure":false,"observers":{"selected":1,"verified":1,"unchanged":0}}"#,
    ];
    let mut bad = Vec::new();
    for rep in reports {
        let v = migrate::parse_verify_verdicts(&json::parse(rep.as_bytes()).unwrap(), &[&u])
            .unwrap_or_default();
        let (o, _) = classify_unit(&UnitEvidence {
            edited: true,
            final_map_failed: false,
            round0_status: "ok",
            refusal_reasons: &[],
            clang: Some(&ClangVerdict::Accepted),
            verify: v.get("a"),
        });
        if o == UnitOutcome::Verified {
            bad.push(rep);
        }
    }
    // Positive control: a complete good report verifies.
    let good = r#"{"verdict":"verified","selected_observers":["a"],"accepting_observers":["a"],"run_wide_failure":false,"observers":{"selected":1,"verified":1,"unchanged":0},"not_verified":[]}"#;
    let v = migrate::parse_verify_verdicts(&json::parse(good.as_bytes()).unwrap(), &[&u]).unwrap();
    assert_eq!(v.get("a"), Some(&VerifyVerdict::Accepted));
    assert!(bad.is_empty(), "WA: reports classify verified: {bad:#?}");
}

/// Old x2, re-run: verify exit 0 with an empty report.
#[test]
fn zz_review272r3_r2_r1_x2_empty_report_exit0() {
    let fx = MigrateFixture::new(false);
    fs::write(fx.stage.join("verify-report.json"), "{}").unwrap();
    fs::write(fx.stage.join("verify-exit"), "0").unwrap();
    let r = run_fixture(&fx, &fx.env());
    let res = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
    let totals = get_field(&res, "totals").unwrap();
    eprintln!("r={r:?} totals={totals:?}");
    assert_eq!(get_u64(totals, "verified"), Some(0));
    assert_eq!(get_u64(totals, "wrong"), Some(0));
}

/// Old x3, re-run.
#[test]
fn zz_review272r3_r2_r1_x3_missing_unit_is_error() {
    let fx = MigrateFixture::new(false);
    zz_edit_summary(&fx, |s| {
        let Value::Array(units) = edit_field(s, "units") else { panic!() };
        units.retain(|u| {
            !get_field(u, "main_path")
                .and_then(Value::as_str)
                .unwrap()
                .ends_with("unchanged_tu.cpp")
        });
    });
    assert!(run_fixture(&fx, &fx.env()).is_err());
}

/// x3 variant: a duplicated unit (same observer twice) is an error.
#[test]
fn zz_review272r3_r2_r1_x3b_duplicate_unit_is_error() {
    let fx = MigrateFixture::new(false);
    zz_edit_summary(&fx, |s| {
        let Value::Array(units) = edit_field(s, "units") else { panic!() };
        let dup = units[0].clone();
        units.push(dup);
    });
    assert!(run_fixture(&fx, &fx.env()).is_err());
}

/// x3 variant: an extra unit not in the plan selection is an error.
#[test]
fn zz_review272r3_r2_r1_x3c_extra_unit_is_error() {
    let fx = MigrateFixture::new(false);
    zz_edit_summary(&fx, |s| {
        let Value::Array(units) = edit_field(s, "units") else { panic!() };
        let mut extra = units[0].clone();
        *edit_field(&mut extra, "observer") = Value::Str("ab".repeat(32));
        units.push(extra);
    });
    assert!(run_fixture(&fx, &fx.env()).is_err());
}

/// Old x5, re-run.
#[test]
fn zz_review272r3_r2_r1_x5_missing_wrong_rejected() {
    let line =
        r#"{"date":"d","rounds":1,"totals":{"total":10,"verified":10},"wall_ns":1,"peak_rss":1}"#;
    assert!(parse_history_jsonl(line).is_err());
}

/// x5 variant: totals that do not sum to `total` are accepted by the plot. (N)
#[test]
fn zz_review272r3_r2_r1_x5b_inconsistent_totals_accepted() {
    let line = r#"{"date":"d","rounds":1,"totals":{"total":10,"wrong":0,"verified":3,"refused":0,"verify_rejected":0,"clang_rejected":0,"unchanged":0,"indeterminate":0},"wall_ns":1,"peak_rss":1}"#;
    assert!(parse_history_jsonl(line).is_err(), "plot accepts totals summing to 3 of 10");
}

/// Old x6, re-run (also stop_reason, slip digest, status).
#[test]
fn zz_review272r3_r2_r1_x6_history_line_fields() {
    let fx = MigrateFixture::new(false);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let text = fs::read_to_string(history_path(&fx.repo, "mini")).unwrap();
    let last = json::parse(text.lines().last().unwrap().as_bytes()).unwrap();
    eprintln!("{}", text.lines().last().unwrap());
    for f in ["selection", "stop_reason", "slip_digest", "status", "commit", "kiln_pin", "date"] {
        assert!(get_field(&last, f).is_some(), "missing {f}");
    }
    assert!(!text.contains(fx.corpus_root.to_str().unwrap()), "history leaks the corpus root");
}

/// Old x7, re-run: an absolute path in a round's fold_error and in a unit cause.
#[test]
fn zz_review272r3_r2_r1_x7_no_absolute_paths() {
    let fx = MigrateFixture::new(false);
    let marker = format!("fold: unlisted_declaring_file: {}/x.h", fx.layout.src.display());
    let canon = format!("{}/y.h", fs::canonicalize(&fx.layout.src).unwrap().display());
    zz_edit_summary(&fx, |s| {
        let Value::Array(rounds) = edit_field(s, "rounds") else { panic!() };
        *edit_field(&mut rounds[0], "fold_error") = Value::Str(marker.clone());
        *edit_field(&mut rounds[0], "note") = Value::Str(canon.clone());
        let refused = zz_unit_mut(s, "/refused_tu.cpp");
        *edit_field(refused, "refusal_reasons") = Value::Array(vec![Value::Str(format!(
            "map_failed at {}",
            fx.layout.src.join("dep/keep.h").display()
        ))]);
    });
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let res = fs::read_to_string(result_path(&fx.repo, "mini", "legacy", "acme")).unwrap();
    let hist = fs::read_to_string(history_path(&fx.repo, "mini")).unwrap();
    let root = fx.corpus_root.display().to_string();
    let croot = fs::canonicalize(&fx.corpus_root).unwrap().display().to_string();
    assert!(!res.contains(&root) && !res.contains(&croot), "result leaks:\n{res}");
    assert!(!hist.contains(&root) && !hist.contains(&croot), "history leaks:\n{hist}");
}

/// Old x8, re-run, plus a check that the file never holds a partial line.
#[test]
fn zz_review272r3_r2_r1_x8_concurrent_appends() {
    let dir = std::env::var_os("SLIP_TEST_ROOT").map_or_else(std::env::temp_dir, PathBuf::from);
    let path = dir.join(format!("zz-review272r3-hist-{}.jsonl", std::process::id()));
    let _ = fs::remove_file(&path);
    let pad = "x".repeat(2000);
    std::thread::scope(|s| {
        for t in 0..16 {
            let (path, pad) = (&path, &pad);
            s.spawn(move || {
                for i in 0..300 {
                    let v = Value::Object(vec![
                        ("t".to_owned(), Value::Int(t)),
                        ("i".to_owned(), Value::Int(i)),
                        ("pad".to_owned(), Value::Str(pad.clone())),
                    ]);
                    migrate::append_history_line(path, &v).unwrap();
                }
            });
        }
    });
    let text = fs::read_to_string(&path).unwrap();
    let _ = fs::remove_file(&path);
    let lines: Vec<&str> = text.lines().collect();
    let broken = lines.iter().filter(|l| json::parse(l.as_bytes()).is_err()).count();
    eprintln!("lines={} broken={broken}", lines.len());
    assert!(broken == 0 && lines.len() == 16 * 300 && text.ends_with('\n'));
}

/// WA hunt N1: a summary unit with no `edited` field (its main file IS in
/// changed_files) reads `unchanged`.
#[test]
fn zz_review272r3_r2_r1_n1_missing_edited_field() {
    let fx = MigrateFixture::new(false);
    zz_edit_summary(&fx, |s| {
        let u = zz_unit_mut(s, "/clang_rejected_tu.cpp");
        let Value::Object(fields) = u else { panic!() };
        fields.retain(|(k, _)| k != "edited");
    });
    let r = run_fixture(&fx, &fx.env());
    eprintln!("r={r:?}");
    if r.is_ok() {
        let res = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
        let o = zz_outcome(&res, "/clang_rejected_tu.cpp");
        eprintln!("outcome={o:?}");
        assert_ne!(
            o.0, "unchanged",
            "an edited unit whose `edited` field is missing reads unchanged"
        );
    }
}

/// WA hunt N2: `edited` of the wrong type ("true" string) reads `unchanged`.
#[test]
fn zz_review272r3_r2_r1_n2_edited_wrong_type() {
    let fx = MigrateFixture::new(false);
    zz_edit_summary(&fx, |s| {
        let u = zz_unit_mut(s, "/clang_rejected_tu.cpp");
        *edit_field(u, "edited") = Value::Str("true".into());
    });
    let r = run_fixture(&fx, &fx.env());
    eprintln!("r={r:?}");
    if r.is_ok() {
        let res = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
        let o = zz_outcome(&res, "/clang_rejected_tu.cpp");
        eprintln!("outcome={o:?}");
        assert_ne!(o.0, "unchanged");
    }
}

/// WA hunt N3: a refusal list of the wrong shape (non-string member, or not an
/// array) on an unedited unit drops the refusal and reads `unchanged`.
#[test]
fn zz_review272r3_r2_r1_n3_malformed_refusals() {
    for bad in [Value::Array(vec![Value::Int(1)]), Value::Str("stay_not_honoured".into())] {
        let fx = MigrateFixture::new(false);
        zz_edit_summary(&fx, |s| {
            let u = zz_unit_mut(s, "/refused_tu.cpp");
            *edit_field(u, "refusal_reasons") = bad.clone();
        });
        let r = run_fixture(&fx, &fx.env());
        eprintln!("r={r:?}");
        if r.is_ok() {
            let res = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
            let o = zz_outcome(&res, "/refused_tu.cpp");
            eprintln!("bad={bad:?} outcome={o:?}");
            assert_ne!(o.0, "unchanged", "malformed refusal list read as unchanged");
        }
    }
}

/// WA hunt N3b: an edited unit's `final_refusal_reasons` of the wrong type falls
/// back to nothing (the gap is lost: clang_rejected instead of refused).
#[test]
fn zz_review272r3_r2_r1_n3b_malformed_final_refusals() {
    let fx = MigrateFixture::new(false);
    zz_edit_summary(&fx, |s| {
        let u = zz_unit_mut(s, "/clang_rejected_tu.cpp");
        *edit_field(u, "final_refusal_reasons") = Value::Str("rq_unemitted".into());
    });
    let r = run_fixture(&fx, &fx.env());
    eprintln!("r={r:?}");
    assert!(r.is_err(), "malformed final_refusal_reasons accepted");
}

/// WA hunt N4: `slip verify` exits 2 (input error) with no report: the run is
/// recorded `status: ok`, all edited units indeterminate.
#[test]
fn zz_review272r3_r2_r1_n4_verify_input_error() {
    let fx = MigrateFixture::new(false);
    fs::remove_file(fx.stage.join("verify-report.json")).unwrap();
    fs::write(fx.stage.join("verify-exit"), "2").unwrap();
    let r = run_fixture(&fx, &fx.env());
    eprintln!("r={r:?}");
    let text = fs::read_to_string(history_path(&fx.repo, "mini")).unwrap();
    let last = json::parse(text.lines().last().unwrap().as_bytes()).unwrap();
    eprintln!(
        "history status={:?} totals={:?}",
        get_field(&last, "status"),
        get_field(&last, "totals")
    );
    assert!(r.is_err());
    assert_ne!(
        get_field(&last, "status").and_then(Value::as_str),
        Some("ok"),
        "verify failed to run, run recorded ok"
    );
}

/// WA hunt N5: planted wrong + a known gap on the same unit stays `wrong`.
#[test]
fn zz_review272r3_r2_r1_n5_gap_cannot_hide_wrong() {
    let fx = MigrateFixture::new(true);
    zz_edit_summary(&fx, |s| {
        let u = zz_unit_mut(s, "/clang_rejected_tu.cpp");
        *edit_field(u, "refusal_reasons") = Value::Array(vec![Value::Str("rq_unemitted".into())]);
        *edit_field(u, "final_refusal_reasons") =
            Value::Array(vec![Value::Str("rq_unemitted".into())]);
    });
    let r = run_fixture(&fx, &fx.env());
    assert!(matches!(r, Ok(false)), "r={r:?}");
    let res = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
    assert_eq!(zz_outcome(&res, "/clang_rejected_tu.cpp").0, "wrong");
    assert_eq!(get_u64(get_field(&res, "totals").unwrap(), "wrong"), Some(1));
}

/// WA hunt N6: verify's agreement.stale on an otherwise accepting unit rejects it.
#[test]
fn zz_review272r3_r2_r1_n6_stale_agreement_rejects() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("verify-report.json");
    let mut rep = read_json(&path);
    let ok_id = {
        let s = read_json(&fx.stage.join("summary.json"));
        let Value::Array(units) = get_field(&s, "units").unwrap() else { panic!() };
        let u = units
            .iter()
            .find(|u| {
                get_field(u, "main_path").and_then(Value::as_str).unwrap().ends_with("/ok_tu.cpp")
            })
            .unwrap();
        get_field(u, "observer").and_then(Value::as_str).unwrap().to_owned()
    };
    *edit_field(&mut rep, "agreement") =
        object(&[("stale", Value::Array(vec![object(&[("observer", Value::Str(ok_id))])]))]);
    write_json(&path, &rep);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let res = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
    assert_eq!(zz_outcome(&res, "/ok_tu.cpp").0, "verify_rejected");
    assert_eq!(get_u64(get_field(&res, "totals").unwrap(), "verified"), Some(0));
}

/// WA hunt N7: verify exits 1 but the report says "verified": mismatch -> indeterminate.
#[test]
fn zz_review272r3_r2_r1_n7_status_report_disagree() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("verify-report.json");
    let mut rep = read_json(&path);
    *edit_field(&mut rep, "verdict") = Value::Str("verified".into());
    write_json(&path, &rep);
    let _ = run_fixture(&fx, &fx.env());
    let res = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
    assert_eq!(get_u64(get_field(&res, "totals").unwrap(), "verified"), Some(0));
}

/// WA hunt N8: an edited unit whose final round carried a map failure (refusal)
/// but both oracles accept: what is it classified? (observational; ruling check)
#[test]
fn zz_review272r3_r2_r1_n8_edited_with_refusal_both_accept() {
    let fx = MigrateFixture::new(false);
    zz_edit_summary(&fx, |s| {
        let u = zz_unit_mut(s, "/ok_tu.cpp");
        *edit_field(u, "final_refusal_reasons") =
            Value::Array(vec![Value::Str("unplanned_refusal".into())]);
    });
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let res = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
    eprintln!("ok_tu with final map failure: {:?}", zz_outcome(&res, "/ok_tu.cpp"));
}

// ---------------------------------------------------------------------------
// Review 272 r2 probes (not for merge).
// ---------------------------------------------------------------------------

/// SF-5 named case end to end: an UNEDITED unit whose earlier round refused
/// `stay_not_honoured`, resolved by the pin (final list empty, as real slip
/// writes for S1's a.cpp). What does the xtask report?
#[test]
fn zz_review272r3_r2_sf5_unedited_resolved_stay_cause() {
    let fx = MigrateFixture::new(false);
    zz_edit_summary(&fx, |s| {
        let u = zz_unit_mut(s, "/unchanged_tu.cpp");
        *edit_field(u, "refusal_reasons") =
            Value::Array(vec![Value::Str("stay_not_honoured".into())]);
        *edit_field(u, "final_refusal_reasons") = Value::Array(vec![]);
        *edit_field(u, "final_map_failed") = Value::Bool(false);
    });
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let res = fixture_result(&fx);
    let o = zz_outcome(&res, "/unchanged_tu.cpp");
    eprintln!("SF5-unedited outcome={o:?}");
    assert_ne!(o.1.as_deref(), Some("stay_not_honoured"), "resolved round-1 cause reported");
}

/// Neighbouring guard of ruling n8: an unedited unit whose final map failed but
/// whose refusal lists are empty (producer regression): read as `unchanged`?
#[test]
fn zz_review272r3_r2_n9_unedited_final_map_failed_no_reasons() {
    let fx = MigrateFixture::new(false);
    zz_edit_summary(&fx, |s| {
        let u = zz_unit_mut(s, "/unchanged_tu.cpp");
        *edit_field(u, "final_map_failed") = Value::Bool(true);
    });
    let r = run_fixture(&fx, &fx.env());
    eprintln!("n9 r={r:?}");
    if r.is_ok() {
        let o = zz_outcome(&fixture_result(&fx), "/unchanged_tu.cpp");
        eprintln!("n9 outcome={o:?}");
        assert_ne!(o.0, "unchanged", "failed final map read as unchanged");
    }
}

/// Cross-field: final reasons not a subset of cumulative on an unedited unit.
#[test]
fn zz_review272r3_r2_n10_final_not_subset_of_cumulative() {
    let fx = MigrateFixture::new(false);
    zz_edit_summary(&fx, |s| {
        let u = zz_unit_mut(s, "/unchanged_tu.cpp");
        *edit_field(u, "final_refusal_reasons") =
            Value::Array(vec![Value::Str("unplanned_refusal".into())]);
    });
    let r = run_fixture(&fx, &fx.env());
    eprintln!("n10 r={r:?}");
    if r.is_ok() {
        let o = zz_outcome(&fixture_result(&fx), "/unchanged_tu.cpp");
        eprintln!("n10 outcome={o:?}");
        assert_ne!(o.0, "unchanged", "final refusal ignored on unedited unit");
    }
}

/// Edited units but `overlay: null` and empty changed_files (inconsistent summary).
#[test]
fn zz_review272r3_r2_n11_edited_without_overlay() {
    let fx = MigrateFixture::new(false);
    zz_edit_summary(&fx, |s| {
        *edit_field(s, "overlay") = Value::Null;
    });
    let r = run_fixture(&fx, &fx.env());
    eprintln!("n11 r={r:?}");
    if r.is_ok() {
        let res = fixture_result(&fx);
        let totals = get_field(&res, "totals").unwrap();
        eprintln!("n11 totals={totals:?}");
        assert_eq!(get_u64(totals, "verified"), Some(0));
        assert_eq!(get_u64(totals, "unchanged").unwrap_or(0) <= 1, true);
    }
}

/// Verify exit 0 with unparseable JSON: per-unit indeterminate, run ok (observational).
#[test]
fn zz_review272r3_r2_n12_verify_report_not_json() {
    let fx = MigrateFixture::new(false);
    fs::write(fx.stage.join("verify-report.json"), "{not json").unwrap();
    fs::write(fx.stage.join("verify-exit"), "0").unwrap();
    let r = run_fixture(&fx, &fx.env());
    eprintln!("n12 r={r:?}");
    let res = fixture_result(&fx);
    let totals = get_field(&res, "totals").unwrap();
    eprintln!("n12 totals={totals:?}");
    assert_eq!(get_u64(totals, "verified"), Some(0));
    assert_eq!(get_u64(totals, "wrong"), Some(0));
}

/// Ruling n8 re-run in the new shape: edited, final_map_failed true, both accept.
#[test]
fn zz_review272r3_r2_n8_ruling() {
    let fx = MigrateFixture::new(false);
    zz_edit_summary(&fx, |s| {
        let u = zz_unit_mut(s, "/ok_tu.cpp");
        *edit_field(u, "final_map_failed") = Value::Bool(true);
    });
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let o = zz_outcome(&fixture_result(&fx), "/ok_tu.cpp");
    assert_eq!(o, ("refused".to_owned(), Some("map_incomplete".to_owned())));
}

/// Extra unknown fields and a wrong-typed `round_evidence` member contents.
#[test]
fn zz_review272r3_r2_n13_extra_fields_tolerated() {
    let fx = MigrateFixture::new(false);
    zz_edit_summary(&fx, |s| {
        *edit_field(s, "extra_top") = Value::Int(7);
        let u = zz_unit_mut(s, "/ok_tu.cpp");
        *edit_field(u, "extra_unit") = Value::Str("x".into());
    });
    let r = run_fixture(&fx, &fx.env());
    eprintln!("n13 r={r:?}");
    assert!(r.unwrap());
}

/// Edited unit with an unparsed round 0 status and no refusal: does it verify?
#[test]
fn zz_review272r3_r2_n14_edited_round0_failed() {
    let fx = MigrateFixture::new(false);
    zz_edit_summary(&fx, |s| {
        let u = zz_unit_mut(s, "/ok_tu.cpp");
        *edit_field(u, "round0_status") = Value::Str("failed".into());
    });
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let o = zz_outcome(&fixture_result(&fx), "/ok_tu.cpp");
    eprintln!("n14 outcome={o:?}");
}

// ---------------------------------------------------------------------------
// Review 272 r3 probes (not for merge).
// ---------------------------------------------------------------------------

fn zz_r3_set(fx: &MigrateFixture, file: &str, f: impl FnOnce(&mut Value)) {
    zz_edit_summary(fx, |s| f(zz_unit_mut(s, file)));
}

fn zz_strs(items: &[&str]) -> Value {
    Value::Array(items.iter().map(|s| Value::Str((*s).to_owned())).collect())
}

/// p1: final list with one known and one unknown reason (the `.any` neighbour).
#[test]
fn zz_review272r3_p1_final_mixed_known_unknown() {
    let fx = MigrateFixture::new(false);
    zz_r3_set(&fx, "/unchanged_tu.cpp", |u| {
        *edit_field(u, "refusal_reasons") = zz_strs(&["stay_not_honoured"]);
        *edit_field(u, "final_refusal_reasons") =
            zz_strs(&["stay_not_honoured", "unplanned_refusal"]);
    });
    let r = run_fixture(&fx, &fx.env());
    eprintln!("p1 r={r:?}");
    assert!(r.is_err(), "mixed final list accepted");
}

/// p2: final_map_failed false but last round_evidence carries a map_failure (observational).
#[test]
fn zz_review272r3_p2_round_evidence_map_failure_disagrees() {
    for file in ["/unchanged_tu.cpp", "/ok_tu.cpp"] {
        let fx = MigrateFixture::new(false);
        zz_r3_set(&fx, file, |u| {
            *edit_field(u, "round_evidence") = Value::Array(vec![object(&[
                ("round", Value::Int(1)),
                ("refusal_reasons", zz_strs(&["map_missing"])),
                ("map_failure", Value::Str("missing map shard".into())),
            ])]);
        });
        let r = run_fixture(&fx, &fx.env());
        eprintln!("p2 {file} r={r:?}");
        if r.is_ok() {
            eprintln!("p2 {file} outcome={:?}", zz_outcome(&fixture_result(&fx), file));
        }
    }
}

/// p3: unedited unit, final map failed with a final reason, AND a historical
/// stay first: map_incomplete wins (spec). Also round0 failed + final map failed.
#[test]
fn zz_review272r3_p3_unedited_map_failed_precedence() {
    let fx = MigrateFixture::new(false);
    zz_r3_set(&fx, "/unchanged_tu.cpp", |u| {
        *edit_field(u, "round0_status") = Value::Str("failed".into());
        *edit_field(u, "final_map_failed") = Value::Bool(true);
        *edit_field(u, "refusal_reasons") = zz_strs(&["map_failed"]);
        *edit_field(u, "final_refusal_reasons") = zz_strs(&["map_failed"]);
    });
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let o = zz_outcome(&fixture_result(&fx), "/unchanged_tu.cpp");
    eprintln!("p3 outcome={o:?}");
    assert_eq!(o, ("refused".to_owned(), Some("map_incomplete".to_owned())));
}

/// p4: planted wrong on an edited unit whose final map failed AND whose final
/// reasons carry a gap: must be `wrong`.
#[test]
fn zz_review272r3_p4_wrong_beats_map_and_gap() {
    let fx = MigrateFixture::new(true);
    zz_r3_set(&fx, "/clang_rejected_tu.cpp", |u| {
        *edit_field(u, "final_map_failed") = Value::Bool(true);
        *edit_field(u, "refusal_reasons") = zz_strs(&["stay_not_honoured", "rq_unemitted"]);
        *edit_field(u, "final_refusal_reasons") = zz_strs(&["rq_unemitted"]);
    });
    let r = run_fixture(&fx, &fx.env());
    assert!(matches!(r, Ok(false)), "r={r:?}");
    let res = fixture_result(&fx);
    assert_eq!(zz_outcome(&res, "/clang_rejected_tu.cpp").0, "wrong");
    assert_eq!(get_u64(get_field(&res, "totals").unwrap(), "wrong"), Some(1));
}

/// p5: final_refusal_reasons with a wrong-typed member or null.
#[test]
fn zz_review272r3_p5_final_reasons_wrong_type() {
    for bad in [Value::Null, Value::Array(vec![Value::Int(3)]), Value::Bool(false)] {
        let fx = MigrateFixture::new(false);
        zz_r3_set(&fx, "/refused_tu.cpp", |u| {
            *edit_field(u, "final_refusal_reasons") = bad.clone()
        });
        let r = run_fixture(&fx, &fx.env());
        eprintln!("p5 {bad:?} r={r:?}");
        assert!(r.is_err());
    }
}

/// p6: final_map_failed of wrong type / missing.
#[test]
fn zz_review272r3_p6_final_map_failed_wrong_type() {
    for bad in [Some(Value::Str("true".into())), Some(Value::Int(1)), Some(Value::Null), None] {
        let fx = MigrateFixture::new(false);
        zz_r3_set(&fx, "/ok_tu.cpp", |u| match &bad {
            Some(v) => *edit_field(u, "final_map_failed") = v.clone(),
            None => {
                let Value::Object(fields) = u else { panic!() };
                fields.retain(|(k, _)| k != "final_map_failed");
            }
        });
        let r = run_fixture(&fx, &fx.env());
        eprintln!("p6 {bad:?} r={r:?}");
        assert!(r.is_err());
    }
}

/// p7: --verify-timeout odd spellings.
#[test]
fn zz_review272r3_p7_verify_timeout_spellings() {
    let prefix = strs(&["mini", "--from", "a", "--to", "b", "--verify-timeout"]);
    for (arg, ok) in [
        ("+5", false),
        (" 5", false),
        ("5s", false),
        ("", false),
        ("05", true),
        ("4294967295", true),
    ] {
        let r = parse_args(&[prefix.clone(), strs(&[arg])].concat());
        eprintln!("p7 {arg:?} -> {:?}", r.as_ref().map(|(_, o)| o.verify_timeout));
        assert_eq!(r.is_ok(), ok, "{arg:?}");
    }
}

/// p8: the deadline kills a parse that never ends (the kill reaches a stuck child; observational wall).
#[test]
fn zz_review272r3_p8_parse_deadline_wall() {
    let fx = MigrateFixture::new(false);
    let mut args = fixture_args(&fx, "1");
    args.extend(strs(&["--verify-timeout", "2"]));
    fs::write(fx.stage.join("parse-delay"), "30").unwrap();
    let t = std::time::Instant::now();
    let result = migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new());
    let secs = t.elapsed().as_secs_f64();
    eprintln!("p8 wall={secs:.1}s result={result:?}");
    assert!(matches!(result, Err(Failure::Error(_))));
    assert!(secs < 20.0, "deadline did not bound the run: {secs}");
    let text = fs::read_to_string(history_path(&fx.repo, "mini")).unwrap();
    let last = json::parse(text.lines().last().unwrap().as_bytes()).unwrap();
    assert_ne!(get_field(&last, "status").and_then(Value::as_str), Some("ok"));
}

/// p9: parse run record that is unreadable / corrupt: an error, never a smaller peak.
#[test]
fn zz_review272r3_p9_parse_run_record_corrupt() {
    for bytes in [&b"garbage"[..], &b""[..]] {
        let fx = MigrateFixture::new(false);
        fs::write(fx.stage.join("parse-run-record"), bytes).unwrap();
        let r = run_fixture(&fx, &fx.env());
        eprintln!("p9 {:?} r={r:?}", String::from_utf8_lossy(bytes));
        assert!(r.is_err(), "corrupt parse run record accepted");
    }
}

/// p10: r2 n8_ruling adapted to the consistency rule (final reason present).
#[test]
fn zz_review272r3_p10_n8_ruling_consistent() {
    for planted in [false, true] {
        let fx = MigrateFixture::new(planted);
        let file = if planted { "/clang_rejected_tu.cpp" } else { "/ok_tu.cpp" };
        zz_r3_set(&fx, file, |u| {
            *edit_field(u, "final_map_failed") = Value::Bool(true);
            *edit_field(u, "refusal_reasons") = zz_strs(&["map_missing"]);
            *edit_field(u, "final_refusal_reasons") = zz_strs(&["map_missing"]);
        });
        let r = run_fixture(&fx, &fx.env());
        let o = zz_outcome(&fixture_result(&fx), file);
        eprintln!("p10 planted={planted} r={r:?} outcome={o:?}");
        if planted {
            assert_eq!(o.0, "wrong");
        } else {
            assert_eq!(o, ("refused".to_owned(), Some("map_incomplete".to_owned())));
        }
    }
}

/// p11: r1 n8 adapted: edited, non-map final refusal, both judges accept (observational).
#[test]
fn zz_review272r3_p11_r1_n8_consistent() {
    let fx = MigrateFixture::new(false);
    zz_r3_set(&fx, "/ok_tu.cpp", |u| {
        *edit_field(u, "refusal_reasons") = zz_strs(&["unplanned_refusal"]);
        *edit_field(u, "final_refusal_reasons") = zz_strs(&["unplanned_refusal"]);
    });
    let r = run_fixture(&fx, &fx.env());
    eprintln!("p11 r={r:?} outcome={:?}", zz_outcome(&fixture_result(&fx), "/ok_tu.cpp"));
}

/// p12: x7 adapted: absolute path in a refusal cause (cumulative and final).
#[test]
fn zz_review272r3_p12_x7_consistent() {
    let fx = MigrateFixture::new(false);
    let marker = format!("fold: unlisted_declaring_file: {}/x.h", fx.layout.src.display());
    let cause = format!("map_failed at {}", fx.layout.src.join("dep/keep.h").display());
    zz_edit_summary(&fx, |s| {
        let Value::Array(rounds) = edit_field(s, "rounds") else { panic!() };
        *edit_field(&mut rounds[0], "fold_error") = Value::Str(marker.clone());
        let refused = zz_unit_mut(s, "/refused_tu.cpp");
        *edit_field(refused, "refusal_reasons") = zz_strs(&[&cause]);
        *edit_field(refused, "final_refusal_reasons") = zz_strs(&[&cause]);
    });
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let res = fs::read_to_string(result_path(&fx.repo, "mini", "legacy", "acme")).unwrap();
    let hist = fs::read_to_string(history_path(&fx.repo, "mini")).unwrap();
    let root = fx.corpus_root.display().to_string();
    let croot = fs::canonicalize(&fx.corpus_root).unwrap().display().to_string();
    assert!(!res.contains(&root) && !res.contains(&croot), "result leaks:\n{res}");
    assert!(!hist.contains(&root) && !hist.contains(&croot), "history leaks:\n{hist}");
}

/// p13: a judged child that exits 0 with no `run` line: its worker peaks are
/// silently replaced by the child's own peak (a corrupt record is an error, p9).
#[test]
fn zz_review272r3_p13_missing_run_line_falls_back() {
    let fx = MigrateFixture::new(false);
    let _ = fs::remove_file(fx.stage.join("parse-run-record"));
    let _ = fs::remove_file(fx.stage.join("verify-run-record"));
    let r = run_fixture(&fx, &fx.env());
    let res = fixture_result(&fx);
    let verify = get_field(get_field(&res, "phases").unwrap(), "verify").unwrap();
    eprintln!(
        "p13 r={r:?} verify max={:?} sum={:?}",
        get_u64(verify, "peak_rss_max"),
        get_u64(verify, "peak_rss_sum")
    );
    assert!(
        r.is_err(),
        "no run record from a judged child accepted; phase peak is the child alone"
    );
}
