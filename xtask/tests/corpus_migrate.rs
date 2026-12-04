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
    Command as Cmd, Configuration, Digest, FileRef, Language, Observer, Origin, Plan,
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

        let unparsed_tu = layout.src.join("unparsed_tu.cpp");
        fs::write(&unparsed_tu, "this is not valid c++ ;\n").unwrap();

        let tu_list = [
            ("ok_tu.cpp", &ok_tu),
            ("unchanged_tu.cpp", &unchanged_tu),
            ("refused_tu.cpp", &refused_tu),
            ("clang_rejected_tu.cpp", &clang_rej_tu),
            ("verify_rejected_tu.cpp", &verify_rej_tu),
            ("unparsed_tu.cpp", &unparsed_tu),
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
            let edited_specs: [(&Path, &[u8]); 3] = [
                (&ok_tu, &ok_post),
                (&clang_rej_tu, &clang_rej_post),
                (&verify_rej_tu, &verify_rej_post),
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
        let make_unit =
            |name: &str, path: &Path, r0: &str, edited: bool, refusals: &[&str]| -> Value {
                let real_p = fs::canonicalize(path).unwrap().to_string_lossy().into_owned();
                Value::Object(vec![
                    ("observer".to_owned(), Value::Str(obs_ids[name].to_string())),
                    ("main_path".to_owned(), Value::Str(real_p)),
                    ("round0_status".to_owned(), Value::Str(r0.to_owned())),
                    ("edited".to_owned(), Value::Bool(edited)),
                    (
                        "refusal_reasons".to_owned(),
                        Value::Array(
                            refusals.iter().map(|s| Value::Str((*s).to_owned())).collect(),
                        ),
                    ),
                    ("indeterminate_causes".to_owned(), Value::Array(Vec::new())),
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
                    [&ok_tu, &clang_rej_tu, &verify_rej_tu]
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
                            ("peak_rss".to_owned(), Value::Int(16 * 1024 * 1024)),
                        ]),
                    ),
                    (
                        "plan".to_owned(),
                        Value::Object(vec![
                            ("wall_ns".to_owned(), Value::Int(200_000_000)),
                            ("peak_rss".to_owned(), Value::Int(24 * 1024 * 1024)),
                        ]),
                    ),
                    (
                        "apply".to_owned(),
                        Value::Object(vec![
                            ("wall_ns".to_owned(), Value::Int(50_000_000)),
                            ("peak_rss".to_owned(), Value::Int(16 * 1024 * 1024)),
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
                    make_unit("unparsed_tu.cpp", &unparsed_tu, "diagnosed", false, &[]),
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
        let report_doc = Value::Object(vec![
            ("verdict".to_owned(), Value::Str("not_verified".to_owned())),
            ("not_verified".to_owned(), Value::Array(not_verified)),
        ]);
        fs::write(stage.join("verify-report.json"), json::write_pretty(&report_doc).unwrap())
            .unwrap();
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
    echo "migrate run: 2 round(s) (refusal_free), 3 changed file(s)"
    exit 0
    ;;
  parse)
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
    exit 0
    ;;
  verify)
    report=""
    while [ $# -gt 0 ]; do
      case "$1" in
        --report) report="$2"; shift 2 ;;
        *) shift ;;
      esac
    done
    cp "$STAGE/verify-report.json" "$report"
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
            unparsed_tu,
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
    // Match reported toolchain identity so the test exercises the clang crash-text gate.
    fx.set_reported_clangxx(&crashing_cc);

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
        Failure::Error(msg) => assert!(msg.contains("clang crashed"), "msg={msg}"),
        other @ Failure::Usage(_) => {
            panic!("expected Failure::Error for crashing clang, got {other:?}")
        }
    }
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
            round0_status: "ok",
            refusal_reasons: &[],
            indeterminate_causes: &[],
            clang: Some(&ok_c),
            verify: Some(&ok_v),
        })
        .0,
        UnitOutcome::Verified
    );
    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: true,
            round0_status: "ok",
            refusal_reasons: &[],
            indeterminate_causes: &[],
            clang: Some(&rej_c),
            verify: Some(&ok_v),
        })
        .0,
        UnitOutcome::Wrong
    );
    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: true,
            round0_status: "ok",
            refusal_reasons: &[],
            indeterminate_causes: &[],
            clang: Some(&ok_c),
            verify: Some(&rej_v),
        })
        .0,
        UnitOutcome::VerifyRejected
    );
    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: true,
            round0_status: "ok",
            refusal_reasons: &[],
            indeterminate_causes: &[],
            clang: Some(&rej_c),
            verify: Some(&rej_v),
        })
        .0,
        UnitOutcome::ClangRejected
    );
    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: true,
            round0_status: "ok",
            refusal_reasons: &[],
            indeterminate_causes: &[],
            clang: Some(&ok_c),
            verify: Some(&indet_v),
        })
        .0,
        UnitOutcome::Indeterminate
    );
    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: false,
            round0_status: "ok",
            refusal_reasons: &["stay_not_honoured".into()],
            indeterminate_causes: &[],
            clang: None,
            verify: None,
        })
        .0,
        UnitOutcome::Refused
    );
    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: false,
            round0_status: "ok",
            refusal_reasons: &[],
            indeterminate_causes: &[],
            clang: None,
            verify: None,
        })
        .0,
        UnitOutcome::Unchanged
    );
    assert_eq!(
        classify_unit(&UnitEvidence {
            edited: false,
            round0_status: "diagnosed",
            refusal_reasons: &[],
            indeterminate_causes: &[],
            clang: None,
            verify: None,
        })
        .0,
        UnitOutcome::Indeterminate
    );
}

#[test]
fn llvm_defaults_and_parse_args_validation() {
    let fx = Fixture::new("llvm-defaults");
    let layout = Layout::new(&fx.root, "llvm");
    fs::create_dir_all(&layout.build).unwrap();

    let (corpus, opts) = parse_args(&strs(&["llvm", "--from", "llvm", "--to", "acme"])).unwrap();
    assert_eq!(corpus, "llvm");
    assert_eq!(opts.max_rounds, DEFAULT_MAX_ROUNDS);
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
