//! Review 272 probes (not for merge). Fixture copied from corpus_migrate.rs.
//! Permanent end-to-end and unit tests for `cargo xtask corpus migrate` and
//! `cargo xtask corpus migrate-plot` (`spec/harness.md` §6.6, `docs/wp/WP-272.md`).
//!
//! Uses a real C++ fixture corpus (`compile_commands.json` + real C++ TUs + real
//! `Store` objects + real `clang++`) driven by a deterministic stand-in `slip`
//! executable so `xtask` tests run in CI's `test` step without depending on the
//! Kiln-linked `slip` binary (the real `slip` binary end-to-end 5-outcome test
//! lives in `crates/slip_cli/tests/migrate_run.rs`).

#![cfg(target_os = "linux")]
#![allow(clippy::too_many_lines, dead_code, unused_imports, reason = "review probes")]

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
    if [ -f "$STAGE/verify-exit" ]; then exit "$(cat "$STAGE/verify-exit")"; fi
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

// ===========================================================================
// Review 272 probes
// ===========================================================================

use xtask::corpus::migrate::{SummaryUnit, append_history_line, parse_verify_verdicts};

fn zz_run(fx: &MigrateFixture) -> (Result<bool, Failure>, String) {
    let mut out = Vec::new();
    let r = migrate::run(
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
    (r, String::from_utf8_lossy(&out).into_owned())
}

fn zz_unit(obs: &str) -> SummaryUnit {
    SummaryUnit {
        observer: obs.to_owned(),
        main_path: "/x/a.cpp".to_owned(),
        round0_status: "ok".to_owned(),
        edited: true,
        refusal_reasons: Vec::new(),
        indeterminate_causes: Vec::new(),
    }
}

/// Q3 / WA-1 (pure): a verify report with no positive evidence for the unit reads `verified`.
#[test]
fn zz_review272_x1_report_without_evidence_reads_verified() {
    let obs = "ab".repeat(32);
    let u = zz_unit(&obs);
    let reports = [
        // nothing parseable that names the unit
        "{}".to_owned(),
        // verify selected nothing, verdict not verified
        r#"{"verdict":"not verified","observers":{"plan":1,"selected":0,"verified":0},"not_verified":[]}"#.to_owned(),
        // run-level failure (spellings / kept / ownership) with no per-observer entry
        r#"{"verdict":"not verified","observers":{"plan":1,"selected":1,"verified":1},"not_verified":[],"spellings":{"failed":1}}"#.to_owned(),
        // verdict incomplete
        r#"{"verdict":"incomplete","observers":{"plan":1,"selected":1,"verified":0},"not_verified":[]}"#.to_owned(),
    ];
    let mut bad = Vec::new();
    for rep in &reports {
        let v = parse_verify_verdicts(&json::parse(rep.as_bytes()).unwrap(), &[&u]).unwrap();
        let (o, _) = classify_unit(&UnitEvidence {
            edited: true,
            round0_status: "ok",
            refusal_reasons: &[],
            indeterminate_causes: &[],
            clang: Some(&ClangVerdict::Accepted),
            verify: v.get(&obs),
        });
        if o == UnitOutcome::Verified {
            bad.push(rep.clone());
        }
    }
    assert!(bad.is_empty(), "WA: reports with no positive evidence classify `verified`: {bad:#?}");
}

/// Q3 / WA-1 (double): `slip verify` exits 0 with an empty report.
#[test]
fn zz_review272_x2_empty_verify_report_end_to_end() {
    let fx = MigrateFixture::new(false);
    fs::write(fx.stage.join("verify-report.json"), "{}").unwrap();
    fs::write(fx.stage.join("verify-exit"), "0").unwrap();
    let (r, t) = zz_run(&fx);
    eprintln!("result={r:?}\n{t}");
    if let Ok(_) = &r {
        let res = json::parse(
            fs::read_to_string(result_path(&fx.repo, "mini", "legacy", "acme")).unwrap().as_bytes(),
        )
        .unwrap();
        let totals = get_field(&res, "totals").unwrap();
        eprintln!("totals={totals:?}");
        panic!(
            "WA: an empty verify report was read as acceptance: verified={:?} wrong={:?}",
            get_u64(totals, "verified"),
            get_u64(totals, "wrong")
        );
    }
}

/// Q3 / SF: a selected unit absent from the summary vanishes from the denominator.
#[test]
fn zz_review272_x3_unit_missing_from_summary_is_not_noticed() {
    let fx = MigrateFixture::new(false);
    let p = fx.stage.join("summary.json");
    let mut v = json::parse(&fs::read(&p).unwrap()).unwrap();
    if let Value::Object(entries) = &mut v {
        for (k, val) in entries.iter_mut() {
            if k == "units"
                && let Value::Array(units) = val
            {
                units.retain(|u| {
                    !matches!(get_field(u, "main_path"), Some(Value::Str(s)) if s.ends_with("unchanged_tu.cpp"))
                });
            }
        }
    }
    fs::write(&p, json::write_pretty(&v).unwrap()).unwrap();
    let (r, t) = zz_run(&fx);
    eprintln!("result={r:?}\n{t}");
    assert!(r.is_err(), "SF: plan selects 6 observers, summary has 5, run still reports: {t}");
}

/// Q5 / SF: a history line without `wrong` plots as wrong = 0.
#[test]
fn zz_review272_x5_history_line_without_wrong_reads_zero() {
    let line = r#"{"date":"2026-12-04T00:00:00Z","commit":"c","kiln_pin":"k","from":"llvm","to":"mason","rounds":1,"totals":{"total":10,"verified":10},"wall_ns":1,"peak_rss":1}"#;
    let r = parse_history_jsonl(line);
    assert!(r.is_err(), "SF: a line with no `wrong` (and partial totals) parsed: {r:?}");
}

/// Q5 / SF: the history line does not record the selection, so points of different
/// selections share one curve.
#[test]
fn zz_review272_x6_history_line_records_selection() {
    let fx = MigrateFixture::new(false);
    let (r, t) = zz_run(&fx);
    assert!(r.is_ok(), "{t}");
    let text = fs::read_to_string(history_path(&fx.repo, "mini")).unwrap();
    let last = json::parse(text.lines().last().unwrap().as_bytes()).unwrap();
    eprintln!("{}", text.lines().last().unwrap());
    assert!(
        get_field(&last, "selection").is_some() || get_field(&last, "only").is_some(),
        "SF: history line has no selection (only/owned/readonly/rebuilt)"
    );
}

/// Q5 / SF: the result JSON copies the summary's rounds verbatim, absolute paths included.
#[test]
fn zz_review272_x7_result_json_leaks_absolute_paths_through_rounds() {
    let fx = MigrateFixture::new(false);
    let p = fx.stage.join("summary.json");
    let text = fs::read_to_string(&p).unwrap();
    let marker = format!("fold: unlisted_declaring_file: {}/x.h", fx.layout.src.display());
    let text = text.replacen(
        "\"stop_reason\": \"continue\"",
        &format!("\"stop_reason\": \"continue\", \"fold_error\": \"{marker}\""),
        1,
    );
    assert!(text.contains(&marker));
    fs::write(&p, text).unwrap();
    let (r, t) = zz_run(&fx);
    assert!(r.is_ok(), "{t}");
    let res = fs::read_to_string(result_path(&fx.repo, "mini", "legacy", "acme")).unwrap();
    let root = fx.corpus_root.display().to_string();
    assert!(!res.contains(&root), "SF: result JSON contains the absolute corpus root {root}");
}

/// Q5 / SF: concurrent appends interleave (line and newline are two writes).
#[test]
fn zz_review272_x8_concurrent_appends_keep_lines_whole() {
    let dir = std::env::var_os("SLIP_TEST_ROOT").map_or_else(std::env::temp_dir, PathBuf::from);
    let path = dir.join(format!("zz-review272-hist-{}.jsonl", std::process::id()));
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
                    append_history_line(path, &v).unwrap();
                }
            });
        }
    });
    let text = fs::read_to_string(&path).unwrap();
    let _ = fs::remove_file(&path);
    let lines: Vec<&str> = text.lines().collect();
    let broken = lines.iter().filter(|l| json::parse(l.as_bytes()).is_err()).count();
    eprintln!("lines={} broken={broken}", lines.len());
    assert!(broken == 0 && lines.len() == 16 * 300, "SF: {broken} broken of {} lines", lines.len());
}
