//! Permanent end-to-end and unit tests for `cargo xtask corpus migrate` and
//! `cargo xtask corpus migrate-plot` (`spec/harness.md` §6.6, `docs/wp/WP-272.md`).
//!
//! Most tests drive a real C++ fixture corpus with a deterministic Slip
//! stand-in, real store objects, and Clang; the WP-480 end-to-end
//! iteration/reuse-store test exercises the real Kiln-linked `slip` binary on
//! a single 1-TU fixture.

#![cfg(target_os = "linux")]
#![allow(clippy::too_many_lines, reason = "end-to-end corpus fixture setup and assertions")]

#[path = "common/ci_support.rs"]
mod ci_support;
mod common;
#[path = "corpus_migrate/generated.rs"]
mod generated;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use common::Fixture;
use slip_exec::store::{Access, Object, Store};
use slip_model::declared::Declared;
use slip_model::hash::content_digest;
use slip_model::json::{self, Value};
use slip_model::overlay::{Content, Overlay, OverlayFile};
use slip_model::{
    Command as Cmd, Configuration, Digest, End, Excluded, FileRef, Job, Language, Observer, Origin,
    Phase, Plan, Reason, Run, RunRecord,
};
use xtask::ci::ProbeCache;
use xtask::corpus::Layout;
use xtask::corpus::migrate::{
    self, ClangVerdict, DEFAULT_MAX_ROUNDS, Env, Failure, LLVM_DEFAULT_ONLY, LLVM_DEFAULT_OWNED,
    LLVM_DEFAULT_READONLY, LLVM_DEFAULT_UNOBSERVED, OutcomeTotals, UnitEvidence, UnitOutcome,
    UnitResult, VerifyVerdict, classify_unit, history_path, parse_args, resolve_ownership,
    resolve_unobserved, result_path, tally_outcomes,
};
use xtask::corpus::migrate_plot::{self, parse_history_jsonl, svg_path};
use xtask::corpus::targets::{self, RunOptions};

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

/// A stand-in judge script: with `-v` (every judge run has it) reports a
/// version 19 banner and its real directory as `InstalledDir:` (as clang
/// does; WP-283's identity check), answers an identity probe (`empty.cpp`)
/// with [`common::standin_probe_report`]'s lists, else runs `body`.
fn judge_script(body: &str) -> String {
    format!(
        "#!/bin/sh\nverbose=; libcxx=; nobuiltin=; probe=\nfor a in \"$@\"; do\n  case \"$a\" in\n    \
         -v) verbose=1 ;;\n    -stdlib=libc++) libcxx=1 ;;\n    -nobuiltininc) nobuiltin=1 ;;\n    \
         */empty.cpp) probe=1 ;;\n  esac\ndone\nif [ -n \"$verbose\" ]; then\n  \
         echo 'clang version 19.1.7 (stand-in)' >&2\n  \
         printf 'InstalledDir: %s\\n' \"$(dirname \"$(readlink -f \"$0\")\")\" >&2\nfi\n\
         if [ -n \"$probe\" ]; then\n{}  exit 0\nfi\n{body}",
        common::standin_probe_sh()
    )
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

#[derive(Clone, Copy)]
enum FixtureEdits {
    BrokenMapShared,
    SharedMismatch,
    All { planted_wrong: bool },
    OnlyOk,
    ClosedWorldRetry,
    None,
}

fn add_unsupported_compiler_entry(entries: &mut Vec<Value>, dir: &Path) -> Excluded {
    let path = dir.join("cl_tu.cpp");
    fs::write(&path, "namespace other { int cl_only() { return 9; } }\n").unwrap();
    let file = Value::Str(path.display().to_string());
    let entry = entries.len() as u64;
    entries.push(object(&[
        ("directory", Value::Str(dir.display().to_string())),
        ("file", file.clone()),
        ("arguments", Value::Array(vec![Value::Str("cl".into()), Value::Str("/c".into()), file])),
    ]));
    Excluded {
        configuration: 0,
        entry,
        file: path.into_os_string().into_encoded_bytes(),
        reason: Reason::UnsupportedCompiler,
        detail: "cl".to_owned(),
    }
}

/// Writes the stand-in `slip toolchain --json` answer naming `clangxx`, with
/// its search table: the real clang's lists when `clangxx` is the real clang,
/// else the stand-in judges' ([`common::standin_search_json`]).
fn write_toolchain_json(stage: &Path, clangxx: &Path) {
    let real = fs::canonicalize(find_clangxx().0).unwrap();
    let search = if fs::canonicalize(clangxx).is_ok_and(|c| c == real) {
        common::real_search_json(&real)
    } else {
        common::standin_search_json()
    };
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
        ("search".to_owned(), json::parse(search.as_bytes()).unwrap()),
    ]);
    fs::write(stage.join("toolchain.json"), json::write_pretty(&doc).unwrap()).unwrap();
}

impl MigrateFixture {
    fn new(planted_wrong: bool) -> Self {
        Self::with_options(FixtureEdits::All { planted_wrong }, "corpora", false, None)
    }

    /// With `c_name`, the corpus's C driver is that name (else the C++
    /// driver's) and `ok_tu.cpp`, an edited unit, is a C unit, so the clang
    /// judge runs both drivers (WP-283 SF-A).
    fn new_c(planted_wrong: bool, c_name: Option<&str>) -> Self {
        Self::with_options(FixtureEdits::All { planted_wrong }, "corpora", false, c_name)
    }

    fn one_edit() -> Self {
        Self::with_options(FixtureEdits::OnlyOk, "corpora", false, None)
    }

    fn with_options(
        edits: FixtureEdits,
        directory: &str,
        unsupported_compiler: bool,
        c_name: Option<&str>,
    ) -> Self {
        Self::for_corpus("mini", edits, directory, unsupported_compiler, c_name)
    }

    fn for_corpus(
        name: &str,
        edits: FixtureEdits,
        directory: &str,
        unsupported_compiler: bool,
        c_name: Option<&str>,
    ) -> Self {
        let closed_world = matches!(edits, FixtureEdits::ClosedWorldRetry);
        let shared_mismatch = matches!(edits, FixtureEdits::SharedMismatch);
        let broken_map = matches!(edits, FixtureEdits::BrokenMapShared) || shared_mismatch;
        let all_edits = matches!(edits, FixtureEdits::All { .. });
        let planted_wrong = matches!(edits, FixtureEdits::All { planted_wrong: true });
        let edited_count = match edits {
            FixtureEdits::All { .. } => 4,
            FixtureEdits::OnlyOk | FixtureEdits::ClosedWorldRetry => 1,
            FixtureEdits::BrokenMapShared | FixtureEdits::SharedMismatch => 2,
            FixtureEdits::None => 0,
        };
        let fx = Fixture::new("corpus-migrate");
        let root = fx.root.clone();
        let repo = root.join("repo");
        let corpus_root = root.join(directory);
        let layout = Layout::new(&corpus_root, name);
        let dep = layout.src.join("dep");
        fs::create_dir_all(&dep).unwrap();
        fs::create_dir_all(&layout.build).unwrap();
        fs::create_dir_all(repo.join("bench")).unwrap();
        fs::create_dir_all(repo.join("kiln/scripts/oss")).unwrap();

        let (clangxx, clangxx_name) = find_clangxx();
        let c_name = c_name.unwrap_or(&clangxx_name);
        let corpora_toml = format!(
            "[{name}]\nkiln = \"mini_project\"\ncxx_std = 20\nbuild_type = \"Release\"\n\
             c_compiler = \"{c_name}\"\ncxx_compiler = \"{clangxx_name}\"\n\
             configure = []\ngenerate = [\"gen\"]\n"
        );
        fs::write(repo.join("kiln/scripts/oss/projects.toml"), KILN_ROWS).unwrap();
        fs::write(repo.join("bench/corpora.toml"), corpora_toml).unwrap();

        // Write 6 real C++ TUs + read-only dep header.
        let dep_keep = dep.join("keep.h");
        fs::write(&dep_keep, "#pragma once\nnamespace legacy { int dep_anchor(); }\n").unwrap();

        let ok_tu = layout.src.join("ok_tu.cpp");
        let (ok_pre, ok_post) = if broken_map {
            (
                "#include \"shared.h\"\nint ok_fn() { return legacy::cr_fn(); }\n",
                if shared_mismatch {
                    "#include \"shared.h\"\nint ok_fn() { return (legacy::cr_fn()); }\n"
                } else {
                    "#include \"shared.h\"\nint ok_fn() { return acme::cr_fn(); }\n"
                },
            )
        } else {
            (
                "namespace legacy { int ok_fn() { return 1; } }\n",
                "namespace acme { int ok_fn() { return 1; } }\n",
            )
        };
        fs::write(&ok_tu, ok_pre).unwrap();
        let ok_post = ok_post.as_bytes();

        let unchanged_tu = layout.src.join("unchanged_tu.cpp");
        fs::write(&unchanged_tu, "namespace other { int untouched() { return 2; } }\n").unwrap();

        let refused_tu = layout.src.join("refused_tu.cpp");
        fs::write(
            &refused_tu,
            "#include \"dep/keep.h\"\nnamespace legacy { int dep_anchor(); int mover() { return 3; } }\n",
        )
        .unwrap();

        let clang_rej_tu = layout.src.join("clang_rejected_tu.cpp");
        let clang_rej_pre = "namespace legacy { int cr_fn() { return 4; } }\n";
        let clang_rej_shared = layout.src.join("shared.h");
        let clang_rej_call = "int cr_call() { return legacy::cr_fn(); }\n";
        if broken_map {
            fs::write(&clang_rej_shared, clang_rej_pre).unwrap();
            fs::write(&clang_rej_tu, format!("#include \"shared.h\"\n{clang_rej_call}")).unwrap();
        } else {
            fs::write(&clang_rej_tu, format!("{clang_rej_pre}{clang_rej_call}")).unwrap();
        }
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

        let selected_tu =
            |name: &str| !broken_map || matches!(name, "ok_tu.cpp" | "clang_rejected_tu.cpp");

        // Write real compile_commands.json.
        let src_s = layout.src.to_string_lossy();
        let cc_s = clangxx.to_string_lossy();
        let mut cdb_entries: Vec<_> = tu_list
            .iter()
            .filter(|(name, _)| selected_tu(name))
            .map(|(_, file)| {
                object(&[
                    ("directory", Value::Str(src_s.to_string())),
                    ("file", Value::Str(file.display().to_string())),
                    (
                        "arguments",
                        Value::Array(vec![
                            Value::Str(cc_s.to_string()),
                            Value::Str("-std=c++20".into()),
                            Value::Str(format!("-I{src_s}")),
                            Value::Str("-c".into()),
                            Value::Str(file.display().to_string()),
                        ]),
                    ),
                ])
            })
            .collect();
        let excluded = if unsupported_compiler {
            vec![add_unsupported_compiler_entry(&mut cdb_entries, &layout.src)]
        } else {
            Vec::new()
        };
        write_json(&layout.database(), &Value::Array(cdb_entries));

        // Pre-build the real `Plan`, `Overlay`, blobs, `summary.json`, `vfs.json`,
        // `verify-report.json` in a staging directory that our stand-in `slip` copies
        // into the caller's `--store` / `--summary` / `--vfs` / `--report` paths.
        let stage = root.join("stage");
        let stage_store_dir = stage.join("store");
        fs::create_dir_all(&stage).unwrap();

        let mut observers: Vec<Observer> = Vec::new();
        let mut obs_ids: BTreeMap<&str, Digest> = BTreeMap::new();
        for (name, path) in tu_list {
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
            if !selected_tu(name) {
                continue;
            }
            observers.push(Observer {
                id,
                main: FileRef {
                    path: p_bytes,
                    content: content_digest(&raw),
                    size: raw.len() as u64,
                },
                language: if c_name != clangxx_name && name == "ok_tu.cpp" {
                    Language::C
                } else {
                    Language::Cxx
                },
                command,
                cost_hint: 100,
                origins: vec![Origin { configuration: 0, entry: observers.len() as u64 }],
            });
        }
        observers.sort_by(|a, b| b.cost_hint.cmp(&a.cost_hint).then_with(|| a.id.cmp(&b.id)));
        let db_bytes = fs::read(layout.database()).unwrap();
        let db_path =
            fs::canonicalize(layout.database()).unwrap().into_os_string().into_encoded_bytes();
        let plan = Plan {
            closed_world,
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
            excluded,
        };
        let plan_bytes = plan.to_bytes();

        // Build real Store with Plan, Overlay, and changed post-image blobs.
        let (plan_id, ov_id, vfs_entries) = {
            let store = Store::open(&stage_store_dir, Access::Exclusive).unwrap();
            let pid = store.publish_plan(&plan_bytes).unwrap();
            let clang_edit = if broken_map {
                (
                    clang_rej_shared.as_path(),
                    if shared_mismatch {
                        b"namespace legacy { int cr_fn() { return 9; } }\n".as_slice()
                    } else {
                        b"namespace acme { int cr_fn() { return 4; } }\n".as_slice()
                    },
                )
            } else {
                (clang_rej_tu.as_path(), clang_rej_post.as_slice())
            };
            let edited_specs: [(&Path, &[u8]); 4] = [
                (&ok_tu, ok_post),
                clang_edit,
                (&verify_rej_tu, &verify_rej_post),
                (&indeterminate_tu, indeterminate_post),
            ];
            let mut ov_files = Vec::new();
            let mut vfs_pairs = Vec::new();
            for (p, post_bytes) in edited_specs.into_iter().take(edited_count) {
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
                heads: Vec::new(),
                spelling_roles: Vec::new(),
                residue: Vec::new(),
            };
            let oid = (!ov.files.is_empty())
                .then(|| store.publish_object(Object::Overlay, &ov.to_bytes()).unwrap());
            (pid, oid, vfs_pairs)
        };

        let vfs_text = xtask::corpus::rename::vfs_overlay(&vfs_entries).unwrap();
        fs::write(stage.join("vfs.json"), &vfs_text).unwrap();
        fs::write(stage.join("final.patch"), "--- a/ok_tu.cpp\n+++ b/ok_tu.cpp\n").unwrap();
        let declared = Declared::none().to_bytes();
        let (_, declared_id) = Declared::from_bytes_with_id(&declared).unwrap();
        fs::write(stage.join("declared.decl"), declared).unwrap();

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
                ("frozen".to_owned(), Value::Bool(false)),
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
        let mut units = vec![make_unit("ok_tu.cpp", &ok_tu, "ok", edited_count != 0, &[])];
        if broken_map {
            let mut failed =
                make_unit("clang_rejected_tu.cpp", &clang_rej_tu, "ok", true, &["map_failed"]);
            *edit_field(&mut failed, "final_map_failed") = Value::Bool(true);
            units.push(failed);
        } else {
            units.extend([
                make_unit("unchanged_tu.cpp", &unchanged_tu, "ok", false, &[]),
                make_unit("refused_tu.cpp", &refused_tu, "ok", false, &["stay_not_honoured"]),
                make_unit("clang_rejected_tu.cpp", &clang_rej_tu, "ok", all_edits, &[]),
                make_unit("verify_rejected_tu.cpp", &verify_rej_tu, "ok", all_edits, &[]),
                make_unit("indeterminate_tu.cpp", &indeterminate_tu, "ok", all_edits, &[]),
            ]);
        }
        let stop = if broken_map { "map_incomplete" } else { "refusal_free" };
        let plan_state = if broken_map { "incomplete" } else { "complete" };
        let clang_edit_path = if broken_map { &clang_rej_shared } else { &clang_rej_tu };
        let mut summary_doc = Value::Object(vec![
            ("plan".to_owned(), Value::Str(plan_id.to_string())),
            ("tool_slip".to_owned(), Value::Str("0.0.0".to_owned())),
            ("tool_kiln".to_owned(), Value::Str("1.4.0".to_owned())),
            ("from".to_owned(), Value::Str("legacy".to_owned())),
            ("to".to_owned(), Value::Str("acme".to_owned())),
            ("max_rounds".to_owned(), Value::Int(4)),
            ("rounds_run".to_owned(), Value::Int(2)),
            ("stop_reason".to_owned(), Value::Str(stop.to_owned())),
            ("plan_state".to_owned(), Value::Str(plan_state.to_owned())),
            ("ft1_unbound_pattern_fallback".to_owned(), Value::Int(3)),
            ("pins_added".to_owned(), Value::Int(3)),
            ("pin_budget".to_owned(), Value::Int(1)),
            ("pins_over_budget".to_owned(), Value::Bool(true)),
            ("macro_held".to_owned(), Value::Int(2)),
            ("macro_pin_none".to_owned(), Value::Int(1)),
            (
                "macro_pin_none_by_reason".to_owned(),
                Value::Object(vec![("pasted".to_owned(), Value::Int(1))]),
            ),
            ("macro_edited_t1".to_owned(), Value::Int(3)),
            ("macro_edited_t2".to_owned(), Value::Int(4)),
            ("overlay".to_owned(), ov_id.map_or(Value::Null, |id| Value::Str(id.to_string()))),
            (
                "changed_files".to_owned(),
                Value::Array(
                    [&ok_tu, clang_edit_path, &verify_rej_tu, &indeterminate_tu]
                        .iter()
                        .take(edited_count)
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
                "stayer_census".to_owned(),
                Value::Object(vec![
                    ("movers".to_owned(), Value::Int(37)),
                    ("stayers".to_owned(), Value::Int(5)),
                    ("moved_pct".to_owned(), Value::Float(88.1)),
                    (
                        "by_rule".to_owned(),
                        Value::Object(vec![
                            ("S2:declared_only".to_owned(), Value::Int(2)),
                            ("S6:pin".to_owned(), Value::Int(3)),
                        ]),
                    ),
                    (
                        "pinned_by_class".to_owned(),
                        Value::Object(vec![
                            ("macro_body".to_owned(), Value::Int(1)),
                            ("spell_rejected:anchor_unnamed".to_owned(), Value::Int(2)),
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
                        ("movers".to_owned(), Value::Int(40)),
                        ("stayers".to_owned(), Value::Int(2)),
                        (
                            "stay_seeds_by_rule".to_owned(),
                            Value::Object(vec![("S2".to_owned(), Value::Int(2))]),
                        ),
                        (
                            "sites_by_reason".to_owned(),
                            Value::Object(vec![
                                ("macro_body".to_owned(), Value::Int(2)),
                                ("stay_not_honoured".to_owned(), Value::Int(1)),
                            ]),
                        ),
                        (
                            "pin_none_by_reason".to_owned(),
                            Value::Object(vec![("macro_body".to_owned(), Value::Int(1))]),
                        ),
                        ("pin_none_files".to_owned(), Value::Int(1)),
                        ("pins_per_use".to_owned(), Value::Int(1)),
                        ("pins_hf_only".to_owned(), Value::Int(2)),
                        ("hf_roots".to_owned(), Value::Int(1)),
                    ]),
                    Value::Object(vec![
                        ("round".to_owned(), Value::Int(2)),
                        ("stop_reason".to_owned(), Value::Str(stop.to_owned())),
                        ("stay_not_honoured".to_owned(), Value::Int(0)),
                        ("movers".to_owned(), Value::Int(37)),
                        ("stayers".to_owned(), Value::Int(5)),
                        (
                            "stay_seeds_by_rule".to_owned(),
                            Value::Object(vec![
                                ("S2".to_owned(), Value::Int(2)),
                                ("S6".to_owned(), Value::Int(3)),
                            ]),
                        ),
                        ("sites_by_reason".to_owned(), Value::Object(Vec::new())),
                        ("pin_none_by_reason".to_owned(), Value::Object(Vec::new())),
                        ("pin_none_files".to_owned(), Value::Int(0)),
                        ("pins_per_use".to_owned(), Value::Int(0)),
                        ("pins_hf_only".to_owned(), Value::Int(0)),
                        ("hf_roots".to_owned(), Value::Int(0)),
                    ]),
                ]),
            ),
            ("units".to_owned(), Value::Array(units)),
        ]);
        if closed_world {
            let Value::Array(rounds) = edit_field(&mut summary_doc, "rounds") else {
                unreachable!();
            };
            *edit_field(rounds.last_mut().unwrap(), "m4.rq.cert.post") = Value::Int(1);
        }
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
        let mut report_doc = if broken_map {
            not_verified.retain(|row| {
                get_field(row, "observer").and_then(Value::as_str) == Some(ids[1].as_str())
            });
            verify_report(&[&ids[0], &ids[1]], 2, 1, "not_verified", false, not_verified)
        } else if all_edits {
            verify_report(
                &ids.iter().map(String::as_str).collect::<Vec<_>>(),
                4,
                if planted_wrong { 2 } else { 1 },
                "not_verified",
                false,
                not_verified,
            )
        } else {
            verify_report(&[&ids[0]], 1, 1, "verified", false, Vec::new())
        };
        if let Some(ov_id) = ov_id {
            set_verify_report_identity(&mut report_doc, plan_id, ov_id);
        }
        *edit_field(&mut report_doc, "report") = Value::Str("slip.verify.v1".into());
        *edit_field(&mut report_doc, "declared") = Value::Str(declared_id.to_string());
        *edit_field(edit_field(&mut report_doc, "observers"), "plan") =
            Value::Int(plan.observers.len() as i128);
        *edit_field(&mut report_doc, "run") = Value::Str(FIXTURE_RUN_PATH.into());
        fs::write(stage.join("verify-report.json"), json::write_pretty(&report_doc).unwrap())
            .unwrap();
        let mut phases = vec![("parse", Phase::Map, 0), ("verify", Phase::Verify, 1)];
        if closed_world {
            let selection: Vec<_> = plan.observers.iter().map(|obs| obs.id.to_string()).collect();
            let ids: Vec<_> = selection.iter().map(String::as_str).collect();
            let count = i64::try_from(ids.len()).unwrap();
            let failures = ids
                .iter()
                .map(|id| {
                    object(&[
                        ("observer", Value::Str((*id).to_owned())),
                        ("state", Value::Str("mismatch".into())),
                        ("message", Value::Str("pattern evidence unavailable".into())),
                        ("findings", Value::Int(1)),
                        ("indeterminate", Value::Int(1)),
                    ])
                })
                .collect();
            let mut incomplete = verify_report(&ids, count, 0, "not_verified", true, failures);
            copy_verify_report_identity(&report_doc, &mut incomplete);
            *edit_field(&mut incomplete, "migration_verdicts") = Value::Array(
                ids.iter()
                    .map(|id| {
                        object(&[
                            ("observer", Value::Str((*id).to_owned())),
                            ("verdict", Value::Str("unverified".into())),
                            (
                                "reasons",
                                Value::Array(vec![Value::Str(
                                    "open_world_evidence_missing".into(),
                                )]),
                            ),
                            ("sites", Value::Array(vec![])),
                        ])
                    })
                    .collect(),
            );
            write_json(&stage.join("verify-report.json"), &incomplete);

            let mut strict = verify_report(&ids, count, count, "verified", false, vec![]);
            copy_verify_report_identity(&report_doc, &mut strict);
            *edit_field(&mut strict, "round") = Value::Int(2);
            *edit_field(&mut strict, "strict_patterns") = Value::Bool(true);
            write_json(&stage.join("verify-strict-report.json"), &strict);
            phases.push(("verify-strict", Phase::Verify, 2));
        }
        for (name, phase, round) in phases {
            let verify_observers = &ids[..edited_count];
            let jobs = plan
                .observers
                .iter()
                .filter(|observer| {
                    phase == Phase::Map
                        || closed_world
                        || verify_observers.contains(&observer.id.to_string())
                })
                .map(|observer| Job {
                    observer: observer.id,
                    attempt: 1,
                    end: End::Completed,
                    shard: Some(content_digest(b"fixture judge shard")),
                    verify: None,
                    queued_ns: 0,
                    wall_ns: 1,
                    cpu_ns: 1,
                    peak_rss: 0,
                    estimate: 0,
                })
                .collect::<Vec<_>>();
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
                    workers_max: u64::from(!jobs.is_empty()),
                    memory_budget: 0,
                    peak_rss_sum: 0,
                },
                jobs,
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
HELPER="{helper}"
cmd="$1"
shift
if [ -f "$STAGE/record-slip-cwds" ]; then
  printf '%s\t%s\n' "$cmd" "$(pwd -P)" >> "$STAGE/slip-cwds"
fi
if [ -f "$STAGE/record-slip-args" ]; then
  printf '%s %s\n' "$cmd" "$*" >> "$STAGE/slip-args"
fi
emit_run_records() {{
  if [ -f "$STAGE/$cmd-run-record" ]; then
    SLIP_FIXTURE_RUN_RECORD_FROM="$STAGE/$cmd-run-record" \
      SLIP_FIXTURE_RUN_STORE="$store" SLIP_FIXTURE_RUN_PLAN="$plan" \
      SLIP_FIXTURE_REPORT="${{report:-}}" "$HELPER" --exact publish_fixture_judge_run >/dev/null
    if [ -f "$STAGE/$cmd-run-hook" ]; then
      . "$STAGE/$cmd-run-hook"
    else
      cat "$STAGE/$cmd-published-run-line"
    fi
  fi
  if [ -f "$STAGE/$cmd-extra-run-line" ]; then
    cat "$STAGE/$cmd-extra-run-line"
  fi
}}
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
      echo "slip: [fold 1] start: 3 readers" >&2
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
    if [ ! -f "$STAGE/publish-nothing" ]; then
      [ -n "$patch" ] && cp "$STAGE/final.patch" "$patch"
      [ -n "$vfs" ] && cp "$STAGE/vfs.json" "$vfs"
    fi
    [ -n "$decl" ] && cp "$STAGE/declared.decl" "$decl"
    [ -n "$summary" ] && cp "$STAGE/summary.json" "$summary"
    if [ -f "$STAGE/migrate-stderr" ]; then
      cat "$STAGE/migrate-stderr" >&2
    fi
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
    plan="{plan_id}"
    if [ -f "$STAGE/parse-run-plan" ]; then
      plan="$(cat "$STAGE/parse-run-plan")"
    fi
    if [ -f "$STAGE/omit-parse-plan" ]; then
      rm "$store/plans/$plan.plan"
    fi
    if [ -f "$STAGE/parse-plan-lines" ]; then
      cat "$STAGE/parse-plan-lines"
    else
      echo "plan {plan_id}"
    fi
    if [ -f "$STAGE/reference-migrate-run" ]; then
      printf 'run %s/migrate-store/%s\n' "$(dirname "$store")" "$(cat "$STAGE/reference-migrate-run")"
    else
      emit_run_records
    fi
    if [ -f "$STAGE/parse-exit" ]; then
      exit "$(cat "$STAGE/parse-exit")"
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
    plan=""
    store=""
    round=""
    strict=""
    while [ $# -gt 0 ]; do
      case "$1" in
        --plan) plan="$2"; shift 2 ;;
        --store) store="$2"; shift 2 ;;
        --report) report="$2"; shift 2 ;;
        --harness-selection) selected="$2"; shift 2 ;;
        --round) round="$2"; shift 2 ;;
        --strict-patterns) strict=1; shift ;;
        *) shift ;;
      esac
    done
    cp "$selected" "$STAGE/verify-selection"
    if [ -f "$STAGE/record-verify-plan" ]; then
      printf '%s\n' "$plan" > "$STAGE/verify-plan"
    fi
    if [ -f "$STAGE/verify-strict-report.json" ]; then
      case "$round:$strict" in
        1:)
          cp "$selected" "$STAGE/verify-first-selection"
          cp "$STAGE/verify-report.json" "$report"
          emit_run_records
          exit 1
          ;;
        2:1)
          cmp "$selected" "$STAGE/verify-first-selection"
          cp "$STAGE/verify-strict-report.json" "$report"
          cmd=verify-strict
          emit_run_records
          exit 0
          ;;
        *)
          echo "expected an independent strict round after the incomplete closed-world report" >&2
          exit 2
          ;;
      esac
    fi
    if [ -f "$STAGE/verify-report.json" ]; then
      cp "$STAGE/verify-report.json" "$report"
    fi
    emit_run_records
    if [ -f "$STAGE/verify-signal" ]; then
      kill -TERM "$$"
    fi
    if [ -f "$STAGE/verify-exit" ]; then
      exit "$(cat "$STAGE/verify-exit")"
    fi
    exit {verify_exit}
    ;;
  units)
    name=""
    while [ $# -gt 0 ]; do
      case "$1" in
        --name) name="$2"; shift 2 ;;
        *) shift ;;
      esac
    done
    if [ -f "$STAGE/units/$name" ]; then
      cat "$STAGE/units/$name"
    fi
    exit 0
    ;;
  *)
    echo "unexpected slip command $cmd" >&2
    exit 2
    ;;
esac
"#,
            stage = stage.display(),
            helper = std::env::current_exe().unwrap().display(),
            plan_id = plan_id,
            verify_exit = usize::from(all_edits || broken_map)
        );
        common::write_executable(&slip_path, script).unwrap();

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
        static REAL_PROBES: OnceLock<Arc<ProbeCache>> = OnceLock::new();
        Env {
            corpus_dir: Some(OsString::from(&self.corpus_root)),
            target_dir: Some(OsString::from(self.repo.join("target"))),
            path: std::env::var_os("PATH"),
            probe_cache: Some(Arc::clone(
                REAL_PROBES.get_or_init(|| Arc::new(ProbeCache::new(&self.clangxx).unwrap())),
            )),
        }
    }
}

#[test]
fn corpus_migrate_all_six_outcomes_readonly_source_and_append_only_history() {
    let fx = MigrateFixture::new(false);
    fs::write(fx.stage.join("record-slip-cwds"), []).unwrap();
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

    let caller_cwd = std::env::current_dir().unwrap().canonicalize().unwrap();
    assert_ne!(caller_cwd, fx.repo.canonicalize().unwrap());
    let cwds = fs::read_to_string(fx.stage.join("slip-cwds")).unwrap();
    let mut commands = Vec::new();
    for line in cwds.lines() {
        let (command, cwd) = line.split_once('\t').unwrap();
        assert_eq!(Path::new(cwd), caller_cwd, "{command}: {cwds}");
        commands.push(command);
    }
    commands.sort_unstable();
    assert_eq!(commands, ["migrate", "parse", "toolchain", "verify"]);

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
    let mut wrong_block = transcript[wrong_pos..].lines();
    assert!(wrong_block.next().unwrap().starts_with("WRONG: 1 unit(s)"));
    assert!(
        wrong_block.next().unwrap().starts_with("  WRONG clang_rejected_tu.cpp:"),
        "{transcript}"
    );
    assert_eq!(wrong_block.next(), Some("BROKEN: 0 unit(s)"), "{transcript}");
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
    common::write_executable(
        &crashing_cc,
        judge_script("echo 'PLEASE submit a bug report to https://llvm.org' >&2\nexit 1\n"),
    )
    .unwrap();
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
    common::write_executable(
        &wrapper,
        format!("#!/bin/sh\ntouch \"{}\"\nexit 0\n", marker.display()),
    )
    .unwrap();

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
        // It answers `-v` with its real directory, as clang does (WP-283).
        let standin_dir = fs::canonicalize(&standin).unwrap().parent().unwrap().to_owned();
        fs::write(
            PathBuf::from(cfg_path),
            format!(
                "dump_env_seq={}|judge\ninstalled_dir={}\n",
                dumps.display(),
                standin_dir.display()
            ),
        )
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

        // The driver's 4 identity probes (`-v` on `empty.cpp`), then one
        // verdict run per edited unit with the overlay and `-v`; all D1-shaped.
        let mut count = 0usize;
        while dumps.join(format!("judge-{count}.env")).is_file() {
            let idx = count;
            count += 1;
            let seen_env = xtask::ci::parse_nul_env(
                &fs::read(dumps.join(format!("judge-{idx}.env"))).unwrap(),
            )
            .unwrap();
            assert_eq!(
                seen_env.len(),
                1,
                "judge clang {idx} must see ONLY TMPDIR (D1 env_clear), got: {seen_env:?}"
            );
            assert!(
                seen_env.contains_key(std::ffi::OsStr::new("TMPDIR")),
                "judge clang {idx} env must contain TMPDIR: {seen_env:?}"
            );
            let raw_args = fs::read(dumps.join(format!("judge-{idx}.args"))).unwrap();
            let argv: Vec<String> = raw_args
                .split(|&b| b == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect();
            assert_eq!(
                argv.first().map(String::as_str),
                Some("--no-default-config"),
                "first arg of judge clang {idx} must be --no-default-config (D1): {argv:?}"
            );
            let probe = argv.iter().any(|a| a.ends_with("/empty.cpp"));
            assert!(argv.iter().any(|a| a == "-v"), "judge clang {idx} must pass -v: {argv:?}");
            assert_eq!(
                (probe, argv.iter().any(|a| a == "-ivfsoverlay")),
                (idx < 4, idx >= 4),
                "judge clang {idx}: expected 4 probes, then the verdict runs, got {argv:?}"
            );
        }
        assert!(count >= 5, "judge spawns: {count}");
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
fn classify_unit_covers_mapped_observer_outcomes() {
    let ok_c = ClangVerdict::Accepted;
    let rej_c = ClangVerdict::Rejected { detail: "undeclared identifier".into() };
    let ok_v = VerifyVerdict::Accepted;
    let rej_v = VerifyVerdict::Rejected { cause: "mismatch:changed f".into() };
    let indet_v = VerifyVerdict::Indeterminate { cause: "indeterminate:macro".into() };

    assert_eq!(
        classify_unit(&UnitEvidence {
            frozen: false,
            frozen_map_cause: None,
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
            frozen: false,
            frozen_map_cause: None,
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
            frozen: false,
            frozen_map_cause: None,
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
            frozen: false,
            frozen_map_cause: None,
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
            frozen: false,
            frozen_map_cause: None,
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
            frozen: false,
            frozen_map_cause: None,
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
            frozen: false,
            frozen_map_cause: None,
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
            frozen: false,
            frozen_map_cause: None,
            edited: false,
            final_map_failed: false,
            round0_status: "diagnosed",
            refusal_reasons: &[],
            clang: None,
            verify: None,
        }),
        (UnitOutcome::Indeterminate, Some("verify_report".into()))
    );

    let gap = ["rq_unemitted".to_owned()];
    for (clang, verify, expected) in [
        (&rej_c, &ok_v, UnitOutcome::Wrong),
        (&ok_c, &rej_v, UnitOutcome::Refused),
        (&ok_c, &ok_v, UnitOutcome::Verified),
    ] {
        let evidence = UnitEvidence {
            frozen: false,
            frozen_map_cause: None,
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
fn wp474_explicit_zero_reaches_migrate_run() {
    let fx = MigrateFixture::new(false);
    fs::write(fx.stage.join("record-slip-args"), []).unwrap();
    let mut args = fixture_args(&fx, "1");
    args.extend(strs(&["--residue-budget", "0"]));
    migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()).unwrap();
    let log = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    let migrate = log.lines().find(|l| l.starts_with("migrate ")).unwrap();
    assert!(
        migrate
            .split_whitespace()
            .collect::<Vec<_>>()
            .windows(2)
            .any(|w| w == ["--residue-budget", "0"]),
        "{log}"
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
    assert_eq!(opts.residue_budget, None);
    let argv = strs(&["llvm", "--from", "llvm", "--to", "acme", "--residue-budget"]);
    assert_eq!(
        parse_args(&[argv.clone(), strs(&["0"])].concat()).unwrap().1.residue_budget,
        Some(0)
    );
    for suffix in [strs(&["-1"]), strs(&["0", "--residue-budget", "1"]), vec![]] {
        assert!(parse_args(&[argv.clone(), suffix].concat()).is_err());
    }
    // WP-295 (conv-plan-2 §2): the harness runs to a fixed point.
    assert_eq!(DEFAULT_MAX_ROUNDS, 8);
    assert_eq!(opts.verify_timeout.as_secs(), 900);
    assert_eq!(opts.only, LLVM_DEFAULT_ONLY);
    let (_, explicit) =
        parse_args(&strs(&["llvm", "--from", "llvm", "--to", "acme", "--only", "llvm/lib/IR/"]))
            .unwrap();
    assert_eq!(explicit.only, ["llvm/lib/IR/"]);
    let (owned, readonly) = resolve_ownership(&corpus, &layout, &opts).unwrap();
    assert_eq!(owned, LLVM_DEFAULT_OWNED.iter().map(|p| layout.dir.join(p)).collect::<Vec<_>>());
    assert_eq!(
        readonly,
        LLVM_DEFAULT_READONLY
            .iter()
            .map(|p| layout.dir.join(p))
            .chain([layout.build.clone()])
            .collect::<Vec<_>>()
    );
    assert_eq!(
        resolve_unobserved(&corpus, &layout, &opts),
        LLVM_DEFAULT_UNOBSERVED.iter().map(|p| layout.dir.join(p)).collect::<Vec<_>>()
    );
    // Explicit `--owned` without `--readonly`/`--unobserved` does not inject the default slice's entries.
    let (_, explicit_owned) = parse_args(&strs(&[
        "llvm",
        "--from",
        "llvm",
        "--to",
        "acme",
        "--owned",
        "src/llvm/lib/IR",
    ]))
    .unwrap();
    let (exp_owned, exp_readonly) = resolve_ownership(&corpus, &layout, &explicit_owned).unwrap();
    assert_eq!(exp_owned, vec![layout.dir.join("src/llvm/lib/IR")]);
    assert_eq!(exp_readonly, std::slice::from_ref(&layout.build));
    assert!(resolve_unobserved(&corpus, &layout, &explicit_owned).is_empty());
    // Default llvm ownership matches `[lib-support-slice]` in `bench/targets.toml`.
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let reg = targets::load(repo).unwrap();
    let slice = targets::find(&reg, "lib-support-slice").unwrap();
    assert_eq!(slice.only, LLVM_DEFAULT_ONLY);
    assert_eq!(slice.owned, LLVM_DEFAULT_OWNED);
    assert_eq!(slice.readonly, LLVM_DEFAULT_READONLY);
    assert_eq!(slice.unobserved, LLVM_DEFAULT_UNOBSERVED);
    let ir_slice = targets::find(&reg, "lib-ir-slice").unwrap();
    assert!(ir_slice.unobserved.is_empty());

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
    for arg in ["0", "-1", "1.5", "+5", " 5", "5s", "", "4294967296"] {
        let with_value = [prefix.clone(), strs(&[arg])].concat();
        assert!(parse_args(&with_value).unwrap_err().contains("positive"), "value {arg}");
    }
    for (arg, seconds) in [("05", 5), ("4294967295", u64::from(u32::MAX))] {
        let with_value = [prefix.clone(), strs(&[arg])].concat();
        assert_eq!(parse_args(&with_value).unwrap().1.verify_timeout.as_secs(), seconds);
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
            broken: 0,
            frozen: 0,
            total: 10,
            wrong: 0,
            verified: 7,
            verified_by_outcome: 0,
            refused: 2,
            verify_rejected: 0,
            clang_rejected: 1,
            unchanged: 0,
            indeterminate: 0,
            unjudged: 0,
            unverified: 0,
        }
    );
    assert!(parse_history_jsonl("{not valid json").is_err());
}

/// WP-295 review SF-2: a run stopped by `max_rounds` (`status: "unfinished"`) is not
/// a result, so the plot skips it; the `ok` and `error` points around it stay.
#[test]
fn history_plot_skips_unfinished_runs() {
    let point = |status: &str, verified: u64, refused: u64| {
        format!(
            r#"{{"date":"2026-12-05T10:00:00Z","commit":"c{verified}","status":"{status}","rounds":3,"totals":{{"total":10,"wrong":0,"verified":{verified},"refused":{refused},"verify_rejected":0,"clang_rejected":0,"unchanged":0,"indeterminate":0}},"wall_ns":1,"peak_rss":1}}"#
        )
    };
    let text = [point("ok", 7, 3), point("unfinished", 0, 10), point("error", 6, 4)].join("\n");
    let pts = parse_history_jsonl(&text).unwrap();
    let commits: Vec<&str> = pts.iter().map(|p| p.commit.as_str()).collect();
    assert_eq!(commits, ["c7", "c6"]);
}

fn run_fixture(fx: &MigrateFixture, env: &Env) -> Result<bool, Failure> {
    let mut out = Vec::new();
    let result = migrate::run(&fx.repo, &fixture_args(fx, "1"), env, &mut out);
    eprintln!("{}", String::from_utf8_lossy(&out));
    result
}

#[test]
fn an_incomplete_closed_world_judge_retries_the_same_image_strictly() {
    let fx = MigrateFixture::with_options(FixtureEdits::ClosedWorldRetry, "corpora", false, None);
    fs::write(fx.stage.join("record-slip-args"), "").unwrap();
    let (name, mut opts) = parse_args(&fixture_args(&fx, "1")).unwrap();
    opts.closed_world = true;
    let mut out = Vec::new();
    assert_eq!(
        migrate::run_recorded(&fx.repo, &name, &opts, &fx.env(), &migrate::Record::Curve, &mut out)
            .map(|run| run.passed),
        Ok(true),
        "{}",
        String::from_utf8_lossy(&out),
    );
    let calls = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    let verify: Vec<_> = calls.lines().filter(|line| line.starts_with("verify ")).collect();
    let [initial, strict] = verify.as_slice() else { panic!("{calls}") };
    assert_eq!(
        initial.strip_suffix(" --round 1"),
        strict.strip_suffix(" --round 2 --strict-patterns"),
        "{calls}",
    );
    assert!(initial.ends_with(" --round 1"), "{calls}");
    let result = fixture_result(&fx);
    assert_eq!(get_u64(get_field(&result, "totals").unwrap(), "verified"), Some(1));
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
    let mut report = object(&[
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
    ]);
    set_verify_report_identity(&mut report, TEST_VERIFY_PLAN, TEST_VERIFY_OVERLAY);
    report
}

const FIXTURE_RUN_PATH: &str = "<fixture run path>";
const TEST_VERIFY_PLAN: Digest = Digest([0x11; 32]);
const TEST_VERIFY_OVERLAY: Digest = Digest([0x22; 32]);

fn set_verify_report_identity(report: &mut Value, plan: Digest, overlay: Digest) {
    *edit_field(report, "plan") = Value::Str(plan.to_string());
    *edit_field(report, "round") = Value::Int(1);
    *edit_field(report, "overlay") = Value::Str(overlay.to_string());
}

fn copy_verify_report_identity(source: &Value, destination: &mut Value) {
    for field in ["report", "plan", "round", "overlay", "declared", "run"] {
        *edit_field(destination, field) = get_field(source, field).unwrap().clone();
    }
    let full_plan = get_field(get_field(source, "observers").unwrap(), "plan").unwrap().clone();
    *edit_field(edit_field(destination, "observers"), "plan") = full_plan;
}

fn parse_fixture_verdicts(
    report: &Value,
    edited: &[&migrate::SummaryUnit],
) -> Option<BTreeMap<String, VerifyVerdict>> {
    migrate::parse_verify_verdicts(report, edited, TEST_VERIFY_PLAN, 1, TEST_VERIFY_OVERLAY).ok()
}

fn summary_unit(observer: &str) -> migrate::SummaryUnit {
    migrate::SummaryUnit {
        frozen: false,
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

fn incomplete_with_independent_failure(residue_on: bool) -> Value {
    let fx = MigrateFixture::new(true);
    let summary_path = fx.stage.join("summary.json");
    let mut summary = read_json(&summary_path);
    let units = get_field(&summary, "units").unwrap().as_array().unwrap();
    let observer = |name: &str| {
        units
            .iter()
            .find_map(|unit| {
                let path = get_field(unit, "main_path")?.as_str()?;
                path.ends_with(name)
                    .then(|| get_field(unit, "observer").unwrap().as_str().unwrap().to_owned())
            })
            .unwrap()
    };
    let pre = observer("clang_rejected_tu.cpp");
    let post = observer("unchanged_tu.cpp");
    let other = observer("verify_rejected_tu.cpp");
    let ids: Vec<_> = units
        .iter()
        .map(|u| get_field(u, "observer").unwrap().as_str().unwrap().to_owned())
        .collect();
    let verify_path = fx.stage.join("verify-report.json");
    let identity = read_json(&verify_path);
    // Without residue the harness verifies only the edited units: keep the
    // fixture's own selection so the report is accepted as consistent.
    let judged: Vec<String> = get_field(&identity, "selected_observers")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    let selection: Vec<_> = if residue_on {
        ids.iter().map(String::as_str).collect()
    } else {
        judged.iter().map(String::as_str).collect()
    };
    let other = if selection.contains(&other.as_str()) { other } else { judged[0].clone() };
    if residue_on {
        let site = object(&[
            ("path", Value::Str(fx.layout.src.join("dep/shared.h").display().to_string())),
            ("lo", Value::Int(5)),
            ("hi", Value::Int(12)),
            ("expected_entities", Value::Array(vec![])),
            ("reasons", Value::Array(vec![Value::Str("macro_body".into())])),
            ("observers", Value::Array(vec![Value::Str(pre.clone())])),
        ]);
        *edit_field(&mut summary, "stop_reason") = Value::Str("residue".into());
        *edit_field(&mut summary, "plan_state") = Value::Str("residue".into());
        *edit_field(&mut summary, "residue") = Value::Array(vec![site]);
        write_json(&summary_path, &summary);
    }
    let residue = |id: &str| {
        object(&[
            ("observer", Value::Str(id.to_owned())),
            ("state", Value::Str("unverifiable".into())),
            ("message", Value::Str("residue".into())),
            ("findings", Value::Int(0)),
            ("indeterminate", Value::Int(0)),
            (
                "independent",
                object(&[
                    ("state", Value::Str("verified".into())),
                    ("message", Value::Str(String::new())),
                ]),
            ),
        ])
    };
    // The independent cause of incompleteness: one observer whose worker
    // evidence is incomplete (the shape of verify_incomplete_exit_...).
    let failed = object(&[
        ("observer", Value::Str(other.clone())),
        ("state", Value::Str("unverifiable".into())),
        ("message", Value::Str("worker evidence incomplete".into())),
        ("findings", Value::Int(0)),
        ("indeterminate", Value::Int(0)),
    ]);
    let failures =
        if residue_on { vec![residue(&pre), residue(&post), failed] } else { vec![failed] };
    let n = selection.len() as i64;
    let verified = n - failures.len() as i64;
    let mut report = verify_report(&selection, n, verified, "incomplete", false, failures);
    copy_verify_report_identity(&identity, &mut report);
    write_json(&verify_path, &report);
    fs::write(fx.stage.join("verify-exit"), "4").unwrap();
    if residue_on {
        replace_judge_record(&fx, "verify", |record| {
            let template = record.jobs[0].clone();
            record.jobs = ids
                .iter()
                .map(|id| Job { observer: Digest::from_hex(id).unwrap(), ..template.clone() })
                .collect();
            record.jobs.sort_by_key(|j| j.observer);
        });
    }
    let mut args = fixture_args(&fx, "1");
    if residue_on {
        args.extend(strs(&["--residue-budget", "1"]));
    }
    migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()).unwrap();
    fixture_result(&fx)
}

#[test]
fn incomplete_verify_with_independent_failure_accepts_nobody_even_with_residue() {
    for residue in [false, true] {
        let result = incomplete_with_independent_failure(residue);
        let totals = get_field(&result, "totals").unwrap();
        assert_eq!(get_u64(totals, "verified"), Some(0), "{totals:?}");
        assert_eq!(get_u64(totals, "verified_by_outcome"), Some(0), "{totals:?}");
        assert_eq!(get_u64(totals, "unverified"), residue.then_some(2));
        let row = row_named(&result, "main", "ok_tu.cpp");
        assert_eq!(get_field(row, "outcome").and_then(Value::as_str), Some("indeterminate"));
        assert_eq!(get_field(row, "cause").and_then(Value::as_str), Some("verify_report"));
    }
}

#[test]
fn incomplete_residue_does_not_mask_a_failed_underlying_grade() {
    let affected = summary_unit("residue");
    let other = summary_unit("other");
    let selected = [&affected, &other];
    for grade in ["verified", "unchanged", "failed", "unverifiable", "never_parsed"] {
        let row = object(&[
            ("observer", Value::Str("residue".into())),
            ("state", Value::Str("unverifiable".into())),
            ("message", Value::Str("residue".into())),
            ("findings", Value::Int(0)),
            ("indeterminate", Value::Int(0)),
            (
                "independent",
                object(&[
                    ("state", Value::Str(grade.into())),
                    ("message", Value::Str(String::new())),
                ]),
            ),
        ]);
        let report = verify_report(&["residue", "other"], 2, 1, "incomplete", false, vec![row]);
        let verdicts = parse_fixture_verdicts(&report, &selected).unwrap();
        assert_eq!(
            verdicts.get("other"),
            matches!(grade, "verified" | "unchanged").then_some(&VerifyVerdict::Accepted),
            "{grade}: {verdicts:?}"
        );
    }
}

#[test]
fn corpus_residue_excludes_pre_and_post_readers_from_the_judged_tiers() {
    // The pre-image reader is a planted `wrong` in the default run. The
    // post-only reader is outside the ordinary edited-observer selection.
    let fx = MigrateFixture::new(true);
    let summary_path = fx.stage.join("summary.json");
    let mut summary = read_json(&summary_path);
    let units = get_field(&summary, "units").unwrap().as_array().unwrap();
    let observer = |name: &str| {
        units
            .iter()
            .find_map(|unit| {
                let path = get_field(unit, "main_path")?.as_str()?;
                path.ends_with(name)
                    .then(|| get_field(unit, "observer").unwrap().as_str().unwrap().to_owned())
            })
            .unwrap()
    };
    let pre = observer("clang_rejected_tu.cpp");
    let post = observer("unchanged_tu.cpp");
    let ids: Vec<_> = units
        .iter()
        .map(|u| get_field(u, "observer").unwrap().as_str().unwrap().to_owned())
        .collect();
    let selection: Vec<_> = ids.iter().map(String::as_str).collect();

    let site = object(&[
        ("path", Value::Str(fx.layout.src.join("dep/shared.h").display().to_string())),
        ("lo", Value::Int(5)),
        ("hi", Value::Int(12)),
        (
            "expected_entities",
            Value::Array(vec![Value::Str(content_digest(b"expected").to_string())]),
        ),
        ("reasons", Value::Array(vec![Value::Str("macro_body".into())])),
        ("observers", Value::Array(vec![Value::Str(pre.clone())])),
    ]);
    *edit_field(&mut summary, "stop_reason") = Value::Str("residue".into());
    *edit_field(&mut summary, "plan_state") = Value::Str("residue".into());
    *edit_field(&mut summary, "residue") = Value::Array(vec![site.clone()]);
    write_json(&summary_path, &summary);

    let residue = |id: &str| {
        object(&[
            ("observer", Value::Str(id.to_owned())),
            ("state", Value::Str("unverifiable".into())),
            ("message", Value::Str("residue".into())),
            ("findings", Value::Int(0)),
            ("indeterminate", Value::Int(0)),
            (
                "independent",
                object(&[
                    ("state", Value::Str("verified".into())),
                    ("message", Value::Str(String::new())),
                ]),
            ),
        ])
    };
    let verify_path = fx.stage.join("verify-report.json");
    let identity = read_json(&verify_path);
    let mut report =
        verify_report(&selection, 6, 4, "incomplete", false, vec![residue(&pre), residue(&post)]);
    copy_verify_report_identity(&identity, &mut report);
    write_json(&verify_path, &report);
    fs::write(fx.stage.join("verify-exit"), "4").unwrap();
    replace_judge_record(&fx, "verify", |record| {
        let template = record.jobs[0].clone();
        record.jobs = ids
            .iter()
            .map(|id| Job { observer: Digest::from_hex(id).unwrap(), ..template.clone() })
            .collect();
        record.jobs.sort_by_key(|j| j.observer);
    });
    fs::write(fx.stage.join("record-slip-args"), "").unwrap();
    let mut args = fixture_args(&fx, "1");
    args.extend(strs(&["--residue-budget", "1"]));
    let mut out = Vec::new();
    assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut out).unwrap());
    let out = String::from_utf8(out).unwrap();
    assert!(out.contains("residue: 1 site(s) of budget 1, 2 unverified observer(s)"), "{out}");
    assert!(out.contains("dep/shared.h:5..12 (macro_body)"), "{out}");
    let child_calls = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    assert!(
        child_calls
            .lines()
            .any(|line| line.starts_with("migrate ") && line.ends_with(" --residue-budget 1"))
    );

    let doc = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
    assert_eq!(get_u64(&doc, "residue_count"), Some(1));
    assert_eq!(get_field(&doc, "plan_state").and_then(Value::as_str), Some("residue"));
    assert_eq!(get_u64(&doc, "clang_failed"), Some(1));
    let totals = get_field(&doc, "totals").unwrap();
    assert_eq!(get_u64(totals, "unverified"), Some(2));
    assert_eq!(get_u64(totals, "wrong"), Some(0));
    assert_eq!(get_u64(totals, "verified"), Some(3));
    assert_eq!(get_u64(totals, "verified_by_outcome"), Some(0));
    for id in [&pre, &post] {
        let unit = get_field(&doc, "units")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .find(|u| get_field(u, "observer").and_then(Value::as_str) == Some(id))
            .unwrap();
        assert_eq!(get_field(unit, "outcome").and_then(Value::as_str), Some("unverified"));
        assert_eq!(get_field(unit, "cause").and_then(Value::as_str), Some("residue"));
        assert_eq!(get_field(unit, "clang_rejection").is_some(), id == &pre);
    }
    let history = fs::read_to_string(history_path(&fx.repo, "mini")).unwrap();
    assert_eq!(parse_history_jsonl(&history).unwrap()[0].totals.unverified, 2);
    let latest = json::parse(history.lines().last().unwrap().as_bytes()).unwrap();
    assert_eq!(get_field(&latest, "plan_state").and_then(Value::as_str), Some("residue"));
    assert_eq!(get_u64(&latest, "judged"), Some(3));
    assert_eq!(get_u64(&latest, "judged_by_outcome"), Some(0));

    // A mismatch behind the residue marker explains exit 1 but remains
    // independent evidence, with the observer excluded from both tiers.
    let mut mismatch = residue(&pre);
    let independent = edit_field(&mut mismatch, "independent");
    *edit_field(independent, "state") = Value::Str("mismatch".into());
    *edit_field(independent, "message") = Value::Str("different binding".into());
    *edit_field(&mut mismatch, "findings") = Value::Int(1);
    let mut stronger =
        verify_report(&selection, 6, 4, "not_verified", false, vec![mismatch, residue(&post)]);
    copy_verify_report_identity(&identity, &mut stronger);
    write_json(&verify_path, &stronger);
    fs::write(fx.stage.join("verify-exit"), "1").unwrap();
    assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()).unwrap());
    let doc = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
    let row = get_field(&doc, "units")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .find(|unit| get_field(unit, "observer").and_then(Value::as_str) == Some(pre.as_str()))
        .unwrap();
    assert_eq!(get_field(row, "outcome").and_then(Value::as_str), Some("unverified"));
    let independent = get_field(row, "verify_independent").unwrap();
    assert_eq!(get_field(independent, "state").and_then(Value::as_str), Some("mismatch"));
    assert_eq!(get_u64(independent, "findings"), Some(1));

    let (corpus, mut opts) = parse_args(&args).unwrap();
    opts.plan_only = true;
    let path = fx.stage.join("plan-only-result.json");
    let record = migrate::Record::ResultOnly(path.clone());
    fs::write(fx.stage.join("slip-args"), "").unwrap();
    assert!(
        migrate::run_recorded(&fx.repo, &corpus, &opts, &fx.env(), &record, &mut Vec::new())
            .unwrap()
            .passed
    );
    let child_calls = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    assert_eq!(child_calls.lines().count(), 1, "only the migration child runs: {child_calls}");
    let plan_only = read_json(&path);
    assert_eq!(get_field(&plan_only, "plan_state").and_then(Value::as_str), Some("residue"));
    let totals = get_field(&plan_only, "totals").unwrap();
    assert_eq!(get_u64(totals, "unverified"), Some(1));
    assert_eq!(get_u64(totals, "unjudged"), Some(3));

    // A child claiming the known reader is verified cannot pass the harness.
    let mut inconsistent =
        verify_report(&selection, 6, 5, "incomplete", false, vec![residue(&post)]);
    copy_verify_report_identity(&identity, &mut inconsistent);
    write_json(&verify_path, &inconsistent);
    fs::write(fx.stage.join("verify-exit"), "4").unwrap();
    assert!(matches!(migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()),
        Err(Failure::Error(message)) if message.contains("does not account for")));

    *edit_field(&mut summary, "plan_state") = Value::Str("complete".into());
    write_json(&summary_path, &summary);
    assert!(matches!(
        migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()),
        Err(Failure::Error(message)) if message.contains("inconsistent residue stop, state, or sites")
    ));

    *edit_field(&mut summary, "plan_state") = Value::Str("residue".into());
    *edit_field(&mut summary, "residue") = Value::Array(vec![site.clone(), site]);
    write_json(&summary_path, &summary);
    assert!(matches!(migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()),
        Err(Failure::Error(message)) if message.contains("exceeds the requested budget")));
}

/// §6.6, WA-1 x1 and R1. Exact membership, positive states, and a
/// consistent run verdict are all needed.
#[test]
fn verify_requires_positive_evidence_for_the_edited_set() {
    let a = summary_unit("a");
    let selected = [&a];
    let good = verify_report(&["a"], 1, 1, "verified", false, vec![]);
    assert_eq!(
        parse_fixture_verdicts(&good, &selected).unwrap().get("a"),
        Some(&VerifyVerdict::Accepted)
    );
    let mut missing_verdict = good;
    let Value::Object(fields) = &mut missing_verdict else { unreachable!() };
    fields.retain(|(name, _)| name != "verdict");
    let mut spelling_failure = verify_report(&["a"], 1, 1, "not_verified", true, vec![]);
    *edit_field(&mut spelling_failure, "spellings") =
        object(&[("failed", Value::Array(vec![Value::Str("unseen".into())]))]);
    let reports = [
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
        let verdicts = parse_fixture_verdicts(&report, &selected).unwrap_or_default();
        let evidence = UnitEvidence {
            frozen: false,
            frozen_map_cause: None,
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
    let accepted = parse_fixture_verdicts(&report, &edited).unwrap();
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
        assert!(parse_fixture_verdicts(&report, &edited).is_none(), "IDs {ids:?}");
    }
}

#[test]
fn migration_verdicts_grade_independent_observers_on_a_failed_run() {
    let a = summary_unit("a");
    let b = summary_unit("b");
    let c = summary_unit("c");
    let selected = [&a, &b, &c];
    let failure = object(&[
        ("observer", Value::Str("a".into())),
        ("state", Value::Str("not_parsed".into())),
        ("message", Value::Str("post parse failed".into())),
        ("findings", Value::Int(0)),
        ("indeterminate", Value::Int(0)),
    ]);
    let mut report = verify_report(&["a", "b", "c"], 3, 2, "not_verified", true, vec![failure]);
    let row = |id: &str, verdict: &str, reasons: &[&str]| {
        object(&[
            ("observer", Value::Str(id.into())),
            ("verdict", Value::Str(verdict.into())),
            ("reasons", Value::Array(reasons.iter().map(|r| Value::Str((*r).into())).collect())),
            ("sites", Value::Array(vec![])),
        ])
    };
    let failed = row("a", "unverified", &["not_parsed"]);
    let strict = row("b", "verified", &[]);
    let unseen = row("c", "unverified", &["site_unobserved"]);
    *edit_field(&mut report, "migration_verdicts") =
        Value::Array(vec![failed.clone(), strict.clone(), unseen.clone()]);
    let verdicts = parse_fixture_verdicts(&report, &selected).unwrap();
    assert!(matches!(verdicts["a"], VerifyVerdict::Rejected { .. }));
    assert_eq!(verdicts["b"], VerifyVerdict::Accepted);
    assert_eq!(verdicts["c"], VerifyVerdict::Indeterminate { cause: "site_unobserved".into() },);

    for rows in [
        vec![failed.clone(), strict.clone()],
        vec![failed.clone(), strict.clone(), strict.clone()],
        vec![failed.clone(), strict.clone(), row("z", "verified", &[])],
        vec![row("a", "verified", &[]), strict.clone(), unseen.clone()],
        vec![failed.clone(), row("b", "verified_by_outcome", &[]), unseen.clone()],
        vec![failed.clone(), row("b", "unverified", &["residue"]), unseen.clone()],
        vec![failed, unseen, row("b", "verified", &["residue"])],
    ] {
        *edit_field(&mut report, "migration_verdicts") = Value::Array(rows);
        assert!(parse_fixture_verdicts(&report, &selected).is_none());
    }

    let failure = object(&[
        ("observer", Value::Str("a".into())),
        ("state", Value::Str("unverifiable".into())),
        ("message", Value::Str("worker evidence incomplete".into())),
        ("findings", Value::Int(0)),
        ("indeterminate", Value::Int(0)),
    ]);
    let mut incomplete = verify_report(&["a", "b", "c"], 3, 2, "incomplete", false, vec![failure]);
    *edit_field(&mut incomplete, "migration_verdicts") = Value::Array(vec![
        row("a", "unverified", &["coverage"]),
        row("b", "verified", &[]),
        row("c", "unverified", &["coverage"]),
    ]);
    assert!(parse_fixture_verdicts(&incomplete, &selected).is_none());
}

/// Malformed report contents on exit 0 certify no image.
#[test]
fn empty_verify_report_cannot_certify_or_create_a_wrong_unit() {
    let fx = MigrateFixture::new(false);
    fs::write(fx.stage.join("verify-exit"), "0").unwrap();
    let report = fx.stage.join("verify-report.json");
    fs::write(&report, "{").unwrap();
    assert!(
        matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg)) if msg.contains("malformed slip verify report"))
    );
    assert_judge_run_error(&fx);
    let selected = fs::read_to_string(fx.stage.join("verify-selection")).unwrap();
    assert_eq!(selected.lines().count(), 4);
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
    *edit_field(&mut summary, "plan_state") = Value::Str("incomplete".into());
    *edit_field(&mut summary, "stop_reason") = Value::Str("rq_unemitted".into());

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
    for (name, script, expected) in
        [("exit", "exit 7\n", "abnormal exit 7"), ("signal", "kill -TERM $$\n", "killed by signal")]
    {
        let case = dir.join(name);
        fs::create_dir(&case).unwrap();
        let compiler = case.join(&fx.clangxx_name);
        common::write_executable(&compiler, judge_script(script)).unwrap();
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

/// WP-378: a fold error's cause (the round's `fold_error_detail`, the error's own
/// text) reaches the corpus log and the result's rounds, corpus paths relative;
/// without it the log carries `slip`'s diagnostic, relative too. Before, both showed only the
/// kind (`unit_unknown`) and the log dropped `slip`'s stderr.
#[test]
fn wp378_fold_error_detail_reaches_the_log_and_the_result() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    *edit_field(&mut summary, "stop_reason") = Value::Str("fold_error".into());
    *edit_field(&mut summary, "overlay") = Value::Null;
    let detail = format!(
        "fold: unit_unknown: owned stay-set unit legacy (00ab) is not in any members fact \
         (at {}/dep/keep.h)",
        fx.layout.src.display()
    );
    let Value::Array(rounds) = edit_field(&mut summary, "rounds") else { unreachable!() };
    *edit_field(rounds.last_mut().unwrap(), "fold_error") = Value::Str("unit_unknown".into());
    *edit_field(rounds.last_mut().unwrap(), "fold_error_detail") = Value::Str(detail);
    let Value::Array(units) = edit_field(&mut summary, "units") else { unreachable!() };
    for unit in units {
        *edit_field(unit, "edited") = Value::Bool(false);
        let reasons = Value::Array(vec![Value::Str("unit_unknown".into())]);
        *edit_field(unit, "refusal_reasons") = reasons.clone();
        *edit_field(unit, "final_refusal_reasons") = reasons;
    }
    write_json(&path, &summary);
    fs::write(fx.stage.join("migrate-exit"), "1").unwrap();
    let mut out = Vec::new();
    assert!(!migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap());
    let log = String::from_utf8_lossy(&out);
    let relative = "fold: unit_unknown: owned stay-set unit legacy (00ab) is not in any members \
                    fact (at dep/keep.h)";
    assert!(log.contains(&format!("step migrate: fold error: {relative}\n")), "{log}");
    let result = fixture_result(&fx);
    let Some(Value::Array(rounds)) = get_field(&result, "rounds") else { panic!("{result:?}") };
    let last = rounds.last().unwrap();
    assert_eq!(get_field(last, "fold_error_detail").and_then(Value::as_str), Some(relative));
    assert_eq!(migrate::fold_error_detail(get_field(&result, "rounds").unwrap()), Some(relative));
    // A round record without the detail (an older `slip`): the log carries
    // `slip`'s own diagnostic.
    let Value::Array(rounds) = edit_field(&mut summary, "rounds") else { unreachable!() };
    *edit_field(rounds.last_mut().unwrap(), "fold_error_detail") = Value::Null;
    write_json(&path, &summary);
    let stderr =
        format!("slip: migrate run: fold: reading {}/dep/keep.h: gone\n", fx.layout.src.display());
    fs::write(fx.stage.join("migrate-stderr"), stderr).unwrap();
    let mut out = Vec::new();
    assert!(!migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap());
    let log = String::from_utf8_lossy(&out);
    assert!(
        log.contains(
            "step migrate: fold error: slip: migrate run: fold: reading dep/keep.h: gone\n"
        ),
        "{log}"
    );
}

/// WP-404: the history point and the result carry `moved_pct`, the last round's
/// movers over its movers and stayers (37 / 42); the result carries the summary's
/// stayer census; the outcomes line prints `moved` beside `wrong`. A census whose
/// totals disagree with the last round (movers or stayers, `by_rule` against the
/// stayers, `pinned_by_class` against `by_rule["S6:pin"]`) is a bad summary.
#[test]
fn wp404_moved_pct_and_stayer_census() {
    let fx = MigrateFixture::new(false);
    let mut out = Vec::new();
    assert!(migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap());
    let transcript = String::from_utf8_lossy(&out).into_owned();
    assert!(transcript.contains("): moved=88.1%(37/42) wrong=0 "), "{transcript}");
    let point = read_json(&history_path(&fx.repo, "mini"));
    assert_eq!(get_field(&point, "moved_pct"), Some(&Value::Float(88.1)));
    assert!(point.get("written_declarations").is_none());
    assert!(!transcript.contains("moved_written="));
    let result = fixture_result(&fx);
    assert_eq!(get_field(&result, "moved_pct"), Some(&Value::Float(88.1)));
    let path = fx.stage.join("summary.json");
    let original = read_json(&path);
    let census = get_field(&original, "stayer_census").cloned().unwrap();
    assert_eq!(get_field(&result, "stayer_census"), Some(&census));
    // The census's totals agree with rounds[]: movers + stayers, and its counts.
    let rounds = get_field(&original, "rounds").and_then(Value::as_array).unwrap();
    let last = rounds.last().unwrap();
    assert_eq!(get_u64(&census, "movers"), get_u64(last, "movers"));
    assert_eq!(get_u64(&census, "stayers"), get_u64(last, "stayers"));
    for (field, key, n, what) in [
        ("stayer_census", "stayers", 6, "movers and stayers"),
        ("by_rule", "S2:declared_only", 3, "`by_rule`"),
        ("pinned_by_class", "macro_body", 2, "`pinned_by_class`"),
    ] {
        let mut summary = original.clone();
        let census = edit_field(&mut summary, "stayer_census");
        let target = if field == "stayer_census" { census } else { edit_field(census, field) };
        *edit_field(target, key) = Value::Int(n);
        write_json(&path, &summary);
        assert!(
            matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg)) if msg.contains(what)),
            "accepted a census with {field}.{key} = {n}"
        );
    }
}

/// WP-295 (D-C): the history point carries the last round's movers, stayers and stay
/// set by first rule, the pins every round added, the run's pin budget and whether the
/// pins passed it; the harness keeps measuring past the budget (the fixture's run is
/// `ok` with its pins over budget). A last round without the stay-set fields is a bad
/// summary.
#[test]
fn history_records_movers_and_budget() {
    let fx = MigrateFixture::new(false);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let point = read_json(&history_path(&fx.repo, "mini"));
    assert_eq!(get_field(&point, "status").and_then(Value::as_str), Some("ok"));
    assert_eq!(get_u64(&point, "movers"), Some(37));
    assert_eq!(get_u64(&point, "stayers"), Some(5));
    assert_eq!(
        get_field(&point, "stay_seeds_by_rule"),
        Some(&object(&[("S2", Value::Int(2)), ("S6", Value::Int(3))]))
    );
    assert_eq!(get_u64(&point, "pins_added"), Some(3));
    assert_eq!(get_u64(&point, "pin_budget"), Some(1));
    assert_eq!(get_field(&point, "pins_over_budget"), Some(&Value::Bool(true)));
    assert_eq!(get_u64(&point, "ft1_unbound_pattern_fallback"), Some(3));
    assert_eq!(get_u64(&fixture_result(&fx), "ft1_unbound_pattern_fallback"), Some(3));

    let path = fx.stage.join("summary.json");
    let original = read_json(&path);
    let mut older = original.clone();
    let Value::Object(fields) = &mut older else { unreachable!() };
    fields.retain(|(name, _)| name != "ft1_unbound_pattern_fallback");
    write_json(&path, &older);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    assert_eq!(get_field(&fixture_result(&fx), "ft1_unbound_pattern_fallback"), Some(&Value::Null));
    for key in ["movers", "stayers", "stay_seeds_by_rule"] {
        let mut summary = original.clone();
        let Value::Array(rounds) = edit_field(&mut summary, "rounds") else { unreachable!() };
        let Value::Object(fields) = rounds.last_mut().unwrap() else { unreachable!() };
        fields.retain(|(name, _)| name != key);
        write_json(&path, &summary);
        assert!(
            matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg)) if msg.contains(key)),
            "accepted a last round without {key}"
        );
        assert_error_point(&fx);
    }
}

/// WP-295 (conv-plan-2 §2): the history point carries round 1's movers, stay set by
/// first rule and refused sites by class; the movers of the last round and the loss;
/// the floor (the last round's `pin none` sites by class, their sum and files); the pin
/// split per round (per-use, H-F-only, H-F roots); and `judged`, the edited units both
/// judges decided. Of the fixture's four edited units, `indeterminate_tu.cpp` (verify
/// `unverifiable`, so indeterminate) is not judged: `judged` is 3. A run stopped by
/// `max_rounds` is `unfinished`, not a result, and does not fail the command. Each
/// per-round field is required of every round. WP-382 (M-0, macro viability §3.5):
/// the point also carries the summary's macro line, `macro_held`, `macro_pin_none`
/// with `macro_pin_none_by_reason` (its sum), and `macro_edited_t1`/`_t2`, each
/// copied from its own field (no two equal in the fixture, so a swap is seen).
#[test]
fn history_records_floor_sites_and_pin_split() {
    let fx = MigrateFixture::new(false);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let point = read_json(&history_path(&fx.repo, "mini"));
    let counts = |items: &[(&str, i128)]| {
        object(&items.iter().map(|(k, n)| (*k, Value::Int(*n))).collect::<Vec<_>>())
    };
    let per_round = |items: &[i128]| Value::Array(items.iter().map(|n| Value::Int(*n)).collect());
    let expect = [
        ("status", Value::Str("ok".to_owned())),
        ("rounds", Value::Int(2)),
        ("stop_reason", Value::Str("refusal_free".to_owned())),
        ("judged", Value::Int(3)),
        ("movers_round1", Value::Int(40)),
        ("movers_final", Value::Int(37)),
        ("loss", Value::Int(3)),
        ("stay_seeds_round1", counts(&[("S2", 2)])),
        ("sites_round1", counts(&[("macro_body", 2), ("stay_not_honoured", 1)])),
        ("floor", counts(&[])),
        ("floor_sites", Value::Int(0)),
        ("floor_files", Value::Int(0)),
        ("pins_per_use", per_round(&[1, 0])),
        ("pins_hf_only", per_round(&[2, 0])),
        ("hf_roots", per_round(&[1, 0])),
        ("macro_held", Value::Int(2)),
        ("macro_pin_none", Value::Int(1)),
        ("macro_pin_none_by_reason", counts(&[("pasted", 1)])),
        ("macro_edited_t1", Value::Int(3)),
        ("macro_edited_t2", Value::Int(4)),
    ];
    for (key, value) in &expect {
        assert_eq!(get_field(&point, key), Some(value), "{key}: {point:?}");
    }

    // The same summary stopped by `max_rounds` on a floor of three sites in two files.
    let path = fx.stage.join("summary.json");
    let original = read_json(&path);
    let mut summary = original.clone();
    *edit_field(&mut summary, "stop_reason") = Value::Str("max_rounds".to_owned());
    {
        let Value::Array(rounds) = edit_field(&mut summary, "rounds") else { unreachable!() };
        let last = rounds.last_mut().unwrap();
        *edit_field(last, "pin_none_by_reason") = counts(&[("macro_body", 2), ("route_unseen", 1)]);
        *edit_field(last, "pin_none_files") = Value::Int(2);
    }
    write_json(&path, &summary);
    assert!(run_fixture(&fx, &fx.env()).unwrap(), "an unfinished run is not a failure");
    let history = fs::read_to_string(history_path(&fx.repo, "mini")).unwrap();
    let point = json::parse(history.lines().last().unwrap().as_bytes()).unwrap();
    assert_eq!(get_field(&point, "status").and_then(Value::as_str), Some("unfinished"));
    assert_eq!(
        get_field(&fixture_result(&fx), "status").and_then(Value::as_str),
        Some("unfinished")
    );
    assert_eq!(
        get_field(&point, "floor"),
        Some(&counts(&[("macro_body", 2), ("route_unseen", 1)]))
    );
    assert_eq!(get_u64(&point, "floor_sites"), Some(3));
    assert_eq!(get_u64(&point, "floor_files"), Some(2));

    for key in [
        "sites_by_reason",
        "pin_none_by_reason",
        "pin_none_files",
        "pins_per_use",
        "pins_hf_only",
        "hf_roots",
    ] {
        for at in 0..2 {
            let mut summary = original.clone();
            let Value::Array(rounds) = edit_field(&mut summary, "rounds") else { unreachable!() };
            let Value::Object(fields) = &mut rounds[at] else { unreachable!() };
            fields.retain(|(name, _)| name != key);
            write_json(&path, &summary);
            assert!(
                matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg)) if msg.contains(key)),
                "accepted round {} without {key}",
                at + 1
            );
            assert_error_point(&fx);
        }
    }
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
        (None, "plan_state", None),
        (None, "plan_state", Some(Value::Str("accepted".into()))),
        (Some("clang_rejected_tu.cpp"), "frozen", None),
        (Some("clang_rejected_tu.cpp"), "frozen", Some(Value::Str("true".into()))),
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
        (None, "ft1_unbound_pattern_fallback", Some(Value::Int(-1))),
        (None, "overlay", Some(Value::Bool(false))),
        (None, "changed_files", Some(Value::Array(vec![Value::Int(2)]))),
        (None, "phases", Some(Value::Array(Vec::new()))),
        (None, "pins_added", None),
        (None, "pin_budget", Some(Value::Str("1".into()))),
        (None, "pins_over_budget", Some(Value::Int(1))),
        (None, "macro_held", None),
        (None, "macro_pin_none", Some(Value::Int(-1))),
        (None, "macro_edited_t1", None),
        (None, "macro_edited_t2", Some(Value::Str("4".into()))),
        (None, "macro_pin_none_by_reason", None),
        (None, "macro_pin_none_by_reason", Some(Value::Object(vec![]))),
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

#[test]
fn final_refusals_with_a_known_first_reason_still_require_the_rest() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    let reasons = Value::Array(vec![
        Value::Str("stay_not_honoured".into()),
        Value::Str("unplanned_refusal".into()),
    ]);
    let unit = edit_summary_unit(&mut summary, "unchanged_tu.cpp");
    *edit_field(unit, "refusal_reasons") =
        Value::Array(vec![Value::Str("stay_not_honoured".into())]);
    *edit_field(unit, "final_refusal_reasons") = reasons.clone();
    write_json(&path, &summary);
    assert!(matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg))
        if msg.contains("`final_refusal_reasons` outside `refusal_reasons`")));
    assert_error_point(&fx);

    let unit = edit_summary_unit(&mut summary, "unchanged_tu.cpp");
    *edit_field(unit, "refusal_reasons") = reasons;
    write_json(&path, &summary);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
}

#[test]
fn judged_children_must_report_their_run_records() {
    // WP-282 re-check 1 SF-1 (kills MR1-f): verify's other finishing codes,
    // 1 (not verified) and 4 (incomplete), without a record are run errors too.
    for (phase, status) in
        [("parse", "0"), ("parse", "1"), ("verify", "0"), ("verify", "1"), ("verify", "4")]
    {
        let fx = MigrateFixture::one_edit();
        fs::write(fx.stage.join(format!("{phase}-exit")), status).unwrap();
        fs::remove_file(fx.stage.join(format!("{phase}-run-record"))).unwrap();
        let outcome = run_fixture(&fx, &fx.env());
        assert_eq!(outcome, Err(Failure::Error(format!("`slip {phase}` omitted its run record"))));
        assert_error_point(&fx);
    }
}

#[test]
fn judged_children_reject_duplicate_run_lines() {
    for phase in ["parse", "verify"] {
        let fx = MigrateFixture::one_edit();
        let first = fx.stage.join(format!("{phase}-run-record"));
        let second = fx.stage.join(format!("{phase}-second-record"));
        let mut record = RunRecord::from_bytes(&fs::read(&first).unwrap()).unwrap();
        record.run.peak_rss_sum += 1;
        fs::write(&second, record.to_bytes()).unwrap();
        for path in [first, second] {
            let line = format!("run {}\n", path.display());
            fs::write(fx.stage.join(format!("{phase}-extra-run-line")), line).unwrap();
            assert_eq!(
                run_fixture(&fx, &fx.env()),
                Err(Failure::Error(format!("`slip {phase}` reported multiple run records")))
            );
            assert_error_point(&fx);
        }
    }
}

#[test]
fn judged_children_reject_records_from_the_opposite_phase() {
    for (name, expected, wrong) in
        [("parse", Phase::Map, Phase::Verify), ("verify", Phase::Verify, Phase::Map)]
    {
        let fx = MigrateFixture::one_edit();
        let path = fx.stage.join(format!("{name}-run-record"));
        let mut record = RunRecord::from_bytes(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(record.run.phase, expected);
        record.run.phase = wrong;
        fs::write(path, record.to_bytes()).unwrap();
        assert_eq!(
            run_fixture(&fx, &fx.env()),
            Err(Failure::Error(format!(
                "`slip {name}` run record has phase {wrong:?}, expected {expected:?}"
            )))
        );
        assert_error_point(&fx);
    }
}

#[test]
fn judged_children_accept_one_record_of_the_expected_phase() {
    const MIB: u64 = 1024 * 1024;
    let fx = MigrateFixture::with_options(FixtureEdits::OnlyOk, "corpora\nwith\\path", false, None);
    let summary = read_json(&fx.stage.join("summary.json"));
    let unit = row_named(&summary, "main_path", "ok_tu.cpp");
    let id = get_field(unit, "observer").and_then(Value::as_str).unwrap();
    let observer = Digest::from_hex(id).unwrap();
    for (name, sum) in [("parse", 102 * MIB), ("verify", 110 * MIB)] {
        replace_judge_record(&fx, name, |record| {
            record.run.peak_rss_sum = sum;
            if name == "parse" {
                record.run.workers_max = 1;
                record.jobs.iter_mut().find(|job| job.observer == observer).unwrap().peak_rss =
                    100 * MIB;
            }
        });
    }

    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let result = fixture_result(&fx);
    assert_eq!(get_u64(get_field(&result, "totals").unwrap(), "verified"), Some(1));
    for phase in ["parse", "verify"] {
        let line =
            fs::read_to_string(fx.stage.join(format!("{phase}-published-run-line"))).unwrap();
        assert!(line.contains(r"corpora\x0awith\x5cpath"), "{phase}: {line:?}");
    }
    let verify = get_field(get_field(&result, "phases").unwrap(), "verify").unwrap();
    assert_eq!(get_u64(verify, "peak_rss_max"), Some(100 * MIB));
    assert_eq!(get_u64(verify, "peak_rss_sum"), Some(110 * MIB));
}

/// The stand-in invokes just this test in a fresh process to use the real
/// `RunRecord` codec and store layout, with a start time sampled after spawn.
/// The ordinary test pass has no fixture environment and does no work here.
#[test]
fn publish_fixture_judge_run() {
    let Some(source) = std::env::var_os("SLIP_FIXTURE_RUN_RECORD_FROM") else { return };
    let source = PathBuf::from(source);
    let stage = source.parent().unwrap();
    let phase = source.file_name().unwrap().to_str().unwrap().strip_suffix("-run-record").unwrap();
    let store = PathBuf::from(std::env::var_os("SLIP_FIXTURE_RUN_STORE").unwrap());
    let plan = Digest::from_hex(&std::env::var("SLIP_FIXTURE_RUN_PLAN").unwrap()).unwrap();
    let mut record = RunRecord::from_bytes(&fs::read(&source).unwrap()).unwrap();
    if !stage.join(format!("{phase}-keep-run-time")).exists() {
        record.run.started_unix_ns = u64::try_from(
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
        )
        .unwrap();
    }
    let store = Store::open(&store, Access::Exclusive).unwrap();
    let run = &record.run;
    let path = store.run_path(&plan, run.phase, run.round, run.started_unix_ns);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    // Tests can deliberately put the wrong identity in this path.
    fs::write(&path, record.to_bytes()).unwrap();
    let escaped = slip_model::text_escape::escape(path.as_os_str().as_encoded_bytes());
    fs::write(stage.join(format!("{phase}-published-run-line")), format!("run {escaped}\n"))
        .unwrap();
    if let Some(target) =
        std::env::var_os("SLIP_FIXTURE_REPORT").filter(|target| !target.is_empty())
        && let Ok(bytes) = fs::read(&target)
        && let Ok(mut report) = json::parse(&bytes)
        && get_field(&report, "run").and_then(Value::as_str) == Some(FIXTURE_RUN_PATH)
    {
        *edit_field(&mut report, "run") = Value::Str(path.to_str().unwrap().to_owned());
        write_json(Path::new(&target), &report);
    }
}

fn judge_record_path(fx: &MigrateFixture, name: &str) -> PathBuf {
    fx.stage.join(format!("{name}-run-record"))
}

fn replace_judge_record(fx: &MigrateFixture, name: &str, edit: impl FnOnce(&mut RunRecord)) {
    let path = judge_record_path(fx, name);
    let mut record = RunRecord::from_bytes(&fs::read(&path).unwrap()).unwrap();
    edit(&mut record);
    fs::write(path, record.to_bytes()).unwrap();
}

fn assert_judge_run_error(fx: &MigrateFixture) {
    assert_error_point(fx);
    assert!(!result_path(&fx.repo, "mini", "legacy", "acme").exists());
}

#[test]
fn judged_children_refuse_external_and_stale_run_records() {
    for name in ["parse", "verify"] {
        let fx = MigrateFixture::one_edit();
        let external = fx.stage.join(format!("earlier-{name}.run"));
        fs::rename(judge_record_path(&fx, name), &external).unwrap();
        let escaped = slip_model::text_escape::escape(external.as_os_str().as_encoded_bytes());
        fs::write(fx.stage.join(format!("{name}-extra-run-line")), format!("run {escaped}\n"))
            .unwrap();
        assert!(matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg))
                if msg.contains(&format!("`slip {name}` run record is outside"))));
        assert_judge_run_error(&fx);

        let fx = MigrateFixture::one_edit();
        fs::write(fx.stage.join(format!("{name}-keep-run-time")), "").unwrap();
        assert_eq!(
            run_fixture(&fx, &fx.env()),
            Err(Failure::Error(format!(
                "`slip {name}` run record started before its child was spawned"
            )))
        );
        assert_judge_run_error(&fx);
    }
}

#[test]
fn fresh_judge_record_must_resolve_beneath_its_own_plan_directory() {
    // Q1, Q1c and Q1d from review-probes/288. The hook runs only after the
    // fixture child publishes a fresh record with otherwise valid evidence.
    let hooks = [
        (
            "symlink outside",
            r#"mkdir -p "$STAGE/elsewhere"
mv "$rec" "$STAGE/elsewhere/r.run"
ln -s "$STAGE/elsewhere/r.run" "$(dirname "$rec")/link.run"
printf 'run %s\n' "$(dirname "$rec")/link.run""#,
        ),
        (
            "dotdot to migrate store",
            r#"w="$(dirname "$store")"
d="$w/migrate-store/runs/$plan"
mkdir -p "$d"
mv "$rec" "$d/r.run"
printf 'run %s\n' "$store/runs/$plan/../../../migrate-store/runs/$plan/r.run""#,
        ),
        (
            "other plan directory",
            r#"d="$store/runs/1111111111111111111111111111111111111111111111111111111111111111"
mkdir -p "$d"
mv "$rec" "$d/r.run"
printf 'run %s\n' "$d/r.run""#,
        ),
    ];
    for (case, hook) in hooks {
        for phase in ["parse", "verify"] {
            let fx = MigrateFixture::one_edit();
            let script = format!(
                r#"rec="$(sed -e 's/^run //' "$STAGE/{phase}-published-run-line")"
{hook}
"#
            );
            fs::write(fx.stage.join(format!("{phase}-run-hook")), script).unwrap();
            let outcome = run_fixture(&fx, &fx.env());
            assert!(
                matches!(&outcome, Err(Failure::Error(msg))
                    if msg.contains(&format!("`slip {phase}` run record is outside"))),
                "{phase} {case}: {outcome:?}"
            );
            assert_judge_run_error(&fx);
        }
    }
}

#[test]
fn judge_parse_refuses_the_same_plans_migrate_map_record() {
    let fx = MigrateFixture::one_edit();
    let bytes = fs::read(judge_record_path(&fx, "parse")).unwrap();
    let record = RunRecord::from_bytes(&bytes).unwrap();
    let run = record.run;
    let directory = fx.stage.join("store");
    let store = Store::open(&directory, Access::Exclusive).unwrap();
    let path = store.publish_run(&run.plan, Phase::Map, 0, run.started_unix_ns, &bytes).unwrap();
    fs::write(
        fx.stage.join("reference-migrate-run"),
        path.strip_prefix(directory).unwrap().as_os_str().as_encoded_bytes(),
    )
    .unwrap();
    drop(store);
    assert!(matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg))
            if msg.contains("`slip parse` run record is outside")));
    assert_judge_run_error(&fx);
}

#[test]
fn judge_parse_run_jobs_cover_the_selected_plan() {
    for empty in [true, false] {
        let fx = MigrateFixture::one_edit();
        replace_judge_record(&fx, "parse", |record| {
            assert_eq!(record.jobs.len(), 6);
            if empty {
                record.jobs.clear();
                record.run.workers_max = 0;
            } else {
                record.jobs[0].observer = content_digest(b"observer outside the plan");
            }
        });
        assert_eq!(
            run_fixture(&fx, &fx.env()),
            Err(Failure::Error(
                "`slip parse` run record jobs do not cover the plan's selected observers".into()
            ))
        );
        assert_judge_run_error(&fx);
    }

    let fx = MigrateFixture::one_edit();
    replace_judge_record(&fx, "parse", |record| {
        let mut retry = record.jobs[0].clone();
        retry.attempt = 2;
        record.jobs.push(retry);
    });
    assert!(run_fixture(&fx, &fx.env()).unwrap());
}

#[test]
fn judge_parse_run_jobs_cover_only_the_selected_observers() {
    let fx = MigrateFixture::one_edit();
    let summary_path = fx.stage.join("summary.json");
    let mut summary = read_json(&summary_path);
    let selected = row_named(&summary, "main_path", "ok_tu.cpp").clone();
    let id = Digest::from_hex(get_field(&selected, "observer").unwrap().as_str().unwrap()).unwrap();
    *edit_field(&mut summary, "units") = Value::Array(vec![selected]);
    write_json(&summary_path, &summary);
    let mut args = fixture_args(&fx, "1");
    args.extend(strs(&["--only", "ok_tu.cpp"]));
    assert_eq!(
        migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()),
        Err(Failure::Error(
            "`slip parse` run record jobs do not cover the plan's selected observers".into()
        ))
    );
    assert_judge_run_error(&fx);
    replace_judge_record(&fx, "parse", |record| {
        assert_eq!(record.jobs.len(), 6);
        record.jobs.retain(|job| job.observer == id);
    });
    assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()).unwrap());
    let result = fixture_result(&fx);
    assert_eq!(get_u64(get_field(&result, "totals").unwrap(), "verified"), Some(1));
}

#[test]
fn judge_verify_run_jobs_cover_exactly_the_edited_observers() {
    for empty in [true, false] {
        let fx = MigrateFixture::one_edit();
        let parse_bytes = fs::read(judge_record_path(&fx, "parse")).unwrap();
        let parse_run = RunRecord::from_bytes(&parse_bytes).unwrap();
        replace_judge_record(&fx, "verify", |record| {
            assert_eq!(record.jobs.len(), 1);
            if empty {
                // Q2a from review-probes/288.
                record.jobs.clear();
                record.run.workers_max = 0;
            } else {
                let edited = record.jobs[0].observer;
                record.jobs.push(
                    parse_run.jobs.iter().find(|job| job.observer != edited).unwrap().clone(),
                );
            }
        });
        assert_eq!(
            run_fixture(&fx, &fx.env()),
            Err(Failure::Error(
                "`slip verify` run record jobs do not cover the edited observers".into()
            ))
        );
        assert_judge_run_error(&fx);
    }

    let fx = MigrateFixture::one_edit();
    replace_judge_record(&fx, "verify", |record| {
        let mut first = record.jobs[0].clone();
        first.end = End::Crashed;
        first.shard = None;
        record.jobs[0].attempt = 2;
        record.jobs.insert(0, first);
    });
    assert!(run_fixture(&fx, &fx.env()).unwrap());
}

#[test]
fn missing_judge_parse_plan_is_an_error() {
    let fx = MigrateFixture::one_edit();
    fs::write(fx.stage.join("omit-parse-plan"), "").unwrap();
    assert!(matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg))
            if msg.contains("missing from verify store")));
    assert_judge_run_error(&fx);
}

#[test]
fn runs_without_judges_keep_migrate_plan_exclusions() {
    let fx = MigrateFixture::with_options(FixtureEdits::None, "corpora", true, None);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    assert!(!fx.stage.join("parse-published-run-line").exists());
    assert_eq!(
        get_field(&fixture_result(&fx), "excluded_entries"),
        Some(&object(&[("unsupported_compiler", Value::Int(1))]))
    );
}

#[test]
fn verify_report_must_name_the_requested_inputs_and_child_run() {
    let fx = MigrateFixture::one_edit();
    let path = fx.stage.join("verify-report.json");
    let before = read_json(&path);
    for (field, wrong) in [
        ("plan", Value::Str(TEST_VERIFY_PLAN.to_string())),
        ("round", Value::Int(0)),
        ("overlay", Value::Str(TEST_VERIFY_OVERLAY.to_string())),
        ("report", Value::Str("slip.verify.v2".into())),
        ("declared", Value::Str(TEST_VERIFY_PLAN.to_string())),
        ("observers.plan", Value::Int(1)),
        ("run", Value::Str("/a/different/run".into())),
    ] {
        let mut report = before.clone();
        if field == "observers.plan" {
            *edit_field(edit_field(&mut report, "observers"), "plan") = wrong;
        } else {
            *edit_field(&mut report, field) = wrong;
        }
        write_json(&path, &report);
        assert!(
            matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg))
                if msg.contains(&format!("slip verify report has mismatched {field}"))),
            "report field {field}"
        );
        assert_judge_run_error(&fx);
    }
    fs::write(&path, "{}").unwrap();
    assert!(matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg))
            if msg.contains("slip verify report has mismatched plan")));
    assert_judge_run_error(&fx);
    fs::write(&path, "[]").unwrap();
    assert_eq!(
        run_fixture(&fx, &fx.env()),
        Err(Failure::Error("slip verify report is not an object".into()))
    );
    assert_judge_run_error(&fx);
    write_json(&path, &before);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
}

/// Spec §6.6: a mismatched identity field fails the run, whatever the
/// report's verdict says. Kills R1-binding-skipped-unless-status-agrees.
#[test]
fn verify_report_binding_mismatch_fails_when_status_disagrees() {
    for field in ["report", "declared", "run", "observers.plan"] {
        let fx = MigrateFixture::one_edit();
        let path = fx.stage.join("verify-report.json");
        let mut report = read_json(&path);
        let wrong = match field {
            "report" => Value::Str("slip.verify.v2".into()),
            "declared" => Value::Str(TEST_VERIFY_PLAN.to_string()),
            "run" => Value::Str("/a/different/run".into()),
            _ => Value::Int(1),
        };
        if field == "observers.plan" {
            *edit_field(edit_field(&mut report, "observers"), "plan") = wrong;
        } else {
            *edit_field(&mut report, field) = wrong;
        }
        write_json(&path, &report);
        // The report says verified (status 0); the child exits 1.
        fs::write(fx.stage.join("verify-exit"), "1").unwrap();
        let outcome = run_fixture(&fx, &fx.env());
        assert!(
            matches!(&outcome, Err(Failure::Error(msg))
                if msg.contains(&format!("slip verify report has mismatched {field}"))),
            "{field}: {outcome:?}"
        );
        assert_judge_run_error(&fx);
    }
}

/// The report's `run` is compared with the path the child announced, not
/// with its canonical form: a verify store reached through a symlink still
/// verifies. Kills R1-run-compared-to-canonical.
#[test]
fn verify_accepts_a_run_path_announced_through_a_symlink() {
    let fx = MigrateFixture::one_edit();
    let hook = r#"rec="$(sed -e 's/^run //' "$STAGE/verify-published-run-line")"
w="$(dirname "$store")"
ln -s "$w" "$STAGE/work-link"
alias="$STAGE/work-link/$(basename "$store")/runs/$plan/$(basename "$rec")"
if [ -n "${report:-}" ]; then
  sed -i "s|$rec|$alias|" "$report"
fi
printf 'run %s\n' "$alias"
"#;
    fs::write(fx.stage.join("verify-run-hook"), hook).unwrap();
    let outcome = run_fixture(&fx, &fx.env());
    assert!(matches!(outcome, Ok(true)), "{outcome:?}");
    let result = fixture_result(&fx);
    assert_eq!(get_u64(get_field(&result, "totals").unwrap(), "verified"), Some(1));
}

#[test]
fn judged_children_reject_records_from_another_plan() {
    for name in ["parse", "verify"] {
        let fx = MigrateFixture::one_edit();
        let foreign = content_digest(b"some other plan");
        replace_judge_record(&fx, name, |record| {
            record.run.plan = foreign;
            record.run.peak_rss_sum = 7 * 1024 * 1024 * 1024;
        });

        assert!(matches!(
            run_fixture(&fx, &fx.env()),
            Err(Failure::Error(msg))
                if msg.contains(&format!("`slip {name}` run record has plan {foreign}"))
                    && msg.contains("expected")
        ));
        assert_judge_run_error(&fx);
    }
}

#[test]
fn judged_children_reject_records_from_another_round() {
    for (name, round, expected) in [("parse", 3, 0), ("verify", 0, 1)] {
        let fx = MigrateFixture::one_edit();
        replace_judge_record(&fx, name, |record| record.run.round = round);

        assert_eq!(
            run_fixture(&fx, &fx.env()),
            Err(Failure::Error(format!(
                "`slip {name}` run record has round {round}, expected {expected}"
            )))
        );
        assert_judge_run_error(&fx);
    }
}

#[test]
fn parse_must_announce_one_valid_plan_identifier() {
    let valid = content_digest(b"one syntactically valid plan identifier");
    for (lines, expected) in [
        (String::new(), "omitted its plan identifier"),
        (format!("plan {valid}\nplan {valid}\n"), "reported multiple plan identifiers"),
        ("plan invalid\n".to_owned(), "reported an invalid plan identifier"),
    ] {
        let fx = MigrateFixture::one_edit();
        fs::write(fx.stage.join("parse-plan-lines"), lines).unwrap();

        assert_eq!(
            run_fixture(&fx, &fx.env()),
            Err(Failure::Error(format!("`slip parse` {expected}")))
        );
        assert_judge_run_error(&fx);
    }
}

#[test]
fn judged_children_use_the_plan_announced_by_parse() {
    let fx = MigrateFixture::one_edit();
    let stage_path = fx.stage.join("store");
    let migrate_id = RunRecord::from_bytes(&fs::read(judge_record_path(&fx, "parse")).unwrap())
        .unwrap()
        .run
        .plan;
    let store = Store::open(&stage_path, Access::Exclusive).unwrap();
    let mut plan = Plan::from_bytes(&store.read_plan(&migrate_id).unwrap().unwrap()).unwrap();
    let Value::Array(mut entries) = read_json(&fx.layout.database()) else {
        panic!("expected CDB entries")
    };
    let excluded = add_unsupported_compiler_entry(&mut entries, &fx.layout.src);
    let database = fx.stage.join("parse-commands.json");
    write_json(&database, &Value::Array(entries));
    let bytes = fs::read(&database).unwrap();
    plan.configurations[0].database = FileRef {
        path: database.into_os_string().into_encoded_bytes(),
        content: content_digest(&bytes),
        size: bytes.len() as u64,
    };
    plan.excluded.push(excluded);
    let parse_id = store.publish_plan(&plan.to_bytes()).unwrap();
    assert_ne!(parse_id, migrate_id);
    drop(store);
    fs::write(fx.stage.join("parse-plan-lines"), format!("plan {parse_id}\n")).unwrap();
    fs::write(fx.stage.join("parse-run-plan"), parse_id.to_string()).unwrap();
    fs::write(fx.stage.join("parse-exit"), "1").unwrap();
    fs::write(fx.stage.join("record-verify-plan"), "").unwrap();
    for name in ["parse", "verify"] {
        replace_judge_record(&fx, name, |record| record.run.plan = parse_id);
    }
    let report_path = fx.stage.join("verify-report.json");
    let mut report = read_json(&report_path);
    *edit_field(&mut report, "plan") = Value::Str(parse_id.to_string());
    write_json(&report_path, &report);

    assert!(run_fixture(&fx, &fx.env()).unwrap());
    assert_eq!(
        fs::read_to_string(fx.stage.join("verify-plan")).unwrap().trim(),
        parse_id.to_string()
    );
    let result = fixture_result(&fx);
    assert_eq!(get_u64(get_field(&result, "totals").unwrap(), "verified"), Some(1));
    assert_eq!(
        get_field(&result, "excluded_entries"),
        Some(&object(&[("unsupported_compiler", Value::Int(1))]))
    );
}

#[test]
fn parse_accepts_exit_zero_and_one_with_evidence_and_rejects_four() {
    for status in [0, 1, 4] {
        let excluded = status == 1;
        let fx = MigrateFixture::with_options(FixtureEdits::OnlyOk, "corpora", excluded, None);
        fs::write(fx.stage.join("parse-exit"), status.to_string()).unwrap();
        if excluded {
            let summary_path = fx.stage.join("summary.json");
            let mut summary = read_json(&summary_path);
            *edit_field(&mut summary, "stop_reason") = Value::Str("pin_none".into());
            let Value::Array(rounds) = edit_field(&mut summary, "rounds") else {
                panic!("expected rounds")
            };
            let last_round = rounds.last_mut().unwrap();
            *edit_field(last_round, "stop_reason") = Value::Str("pin_none".into());
            *edit_field(last_round, "unparsed") = Value::Int(1);
            let unit = edit_summary_unit(&mut summary, "refused_tu.cpp");
            *edit_field(unit, "final_map_failed") = Value::Bool(true);
            let reasons = Value::Array(vec![Value::Str("map_missing".into())]);
            *edit_field(unit, "refusal_reasons") = reasons.clone();
            *edit_field(unit, "final_refusal_reasons") = reasons;
            write_json(&summary_path, &summary);
        }
        if status == 4 {
            assert!(matches!(
                run_fixture(&fx, &fx.env()),
                Err(Failure::Error(msg)) if msg.contains("`slip parse` failed (exit status: 4)")
            ));
            assert_judge_run_error(&fx);
            assert!(!fx.stage.join("verify-selection").exists());
        } else {
            assert!(run_fixture(&fx, &fx.env()).unwrap(), "parse exit {status}");
            let result = fixture_result(&fx);
            let totals = get_field(&result, "totals").unwrap();
            assert_eq!(get_u64(totals, "verified"), Some(1), "parse exit {status}");
            if excluded {
                assert_eq!(get_u64(totals, "total"), Some(6));
                assert_eq!(get_u64(totals, "refused"), Some(1));
                assert_eq!(
                    get_field(&result, "excluded_entries"),
                    Some(&object(&[("unsupported_compiler", Value::Int(1))]))
                );
                let history = read_json(&history_path(&fx.repo, "mini"));
                assert!(get_field(&history, "excluded_entries").is_none());
                assert_eq!(get_u64(get_field(&history, "totals").unwrap(), "total"), Some(6));
                let row = row_named(&result, "main", "refused_tu.cpp");
                assert_eq!(get_field(row, "outcome").and_then(Value::as_str), Some("refused"));
                assert_eq!(get_field(row, "cause").and_then(Value::as_str), Some("map_incomplete"));
            }
        }
    }
}

#[test]
fn judged_children_reject_invalid_run_path_escapes() {
    for name in ["parse", "verify"] {
        let fx = MigrateFixture::one_edit();
        fs::remove_file(judge_record_path(&fx, name)).unwrap();
        fs::write(fx.stage.join(format!("{name}-extra-run-line")), b"run /bad\\qpath\n").unwrap();

        assert!(matches!(
            run_fixture(&fx, &fx.env()),
            Err(Failure::Error(msg))
                if msg.contains(&format!("invalid `slip {name}` run record path"))
        ));
        assert_judge_run_error(&fx);
    }
}

#[test]
fn survey_rejects_peak_sum_below_maximum() {
    let fx = MigrateFixture::one_edit();
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    let survey = edit_field(edit_field(&mut summary, "phases"), "survey");
    let max = 1_i128 << 40;
    *edit_field(survey, "peak_rss_max") = Value::Int(max);
    *edit_field(survey, "peak_rss_sum") = Value::Int(1);
    write_json(&path, &summary);

    assert_eq!(
        run_fixture(&fx, &fx.env()),
        Err(Failure::Error(format!(
            "migration summary `survey` has peak_rss_sum 1 below peak_rss_max {max}"
        )))
    );
    assert_judge_run_error(&fx);

    let survey = edit_field(edit_field(&mut summary, "phases"), "survey");
    *edit_field(survey, "peak_rss_sum") = Value::Int(max);
    write_json(&path, &summary);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let result = fixture_result(&fx);
    let survey = get_field(get_field(&result, "phases").unwrap(), "survey").unwrap();
    assert_eq!(get_u64(survey, "peak_rss_max"), Some(1_u64 << 40));
    assert_eq!(get_u64(survey, "peak_rss_sum"), Some(1_u64 << 40));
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
    assert!(
        matches!(run_fixture(&fixture, &fixture.env()), Err(Failure::Error(msg)) if msg.contains("inconsistent observer outcomes"))
    );
    assert_judge_run_error(&fixture);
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
    let mut accepting = verify_report(&ids, 4, 4, "verified", false, Vec::new());
    copy_verify_report_identity(&report, &mut accepting);
    write_json(&path, &accepting);
    // A real disagreement from the clang-rejected unit is visible when exit 0
    // agrees with the report. Exit 1 with exactly the same report grants nothing.
    fs::write(fx.stage.join("verify-exit"), "0").unwrap();
    assert!(!run_fixture(&fx, &fx.env()).unwrap());
    fs::write(fx.stage.join("verify-exit"), "1").unwrap();
    assert!(
        matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg)) if msg.contains("disagrees with process status"))
    );
    assert_error_point(&fx);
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
    let mut incomplete = verify_report(&ids, 4, 0, "incomplete", false, failures);
    copy_verify_report_identity(&original, &mut incomplete);
    write_json(&path, &incomplete);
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
fn design_11_classifies_unmapped_observers_before_refusal() {
    let refusal = ["map_failed".to_owned()];
    let clang = ClangVerdict::Rejected { detail: "name missing".into() };
    let verify = VerifyVerdict::Rejected { cause: "mismatch".into() };
    let indeterminate = VerifyVerdict::Indeterminate { cause: "digest".into() };
    let base = UnitEvidence {
        edited: true,
        final_map_failed: true,
        frozen: true,
        frozen_map_cause: Some("qualifier chain forks"),
        round0_status: "ok",
        refusal_reasons: &refusal,
        clang: Some(&ClangVerdict::Accepted),
        verify: Some(&VerifyVerdict::Accepted),
    };
    let cases = [
        (UnitEvidence { clang: Some(&clang), ..base }, UnitOutcome::Wrong, Some("name missing")),
        (
            UnitEvidence { edited: false, round0_status: "diagnosed", clang: Some(&clang), ..base },
            UnitOutcome::Wrong,
            Some("name missing"),
        ),
        (
            UnitEvidence { clang: Some(&clang), verify: Some(&verify), ..base },
            UnitOutcome::Broken,
            Some("clang:name missing"),
        ),
        (
            UnitEvidence { edited: false, verify: Some(&verify), ..base },
            UnitOutcome::Broken,
            Some("verify:mismatch"),
        ),
        (base.clone(), UnitOutcome::Frozen, Some("qualifier chain forks")),
        (
            UnitEvidence { edited: false, clang: None, verify: None, ..base },
            UnitOutcome::Frozen,
            Some("qualifier chain forks"),
        ),
        (UnitEvidence { clang: None, ..base }, UnitOutcome::Indeterminate, Some("clang_report")),
        (
            UnitEvidence { frozen: false, verify: None, ..base },
            UnitOutcome::Indeterminate,
            Some("verify_report"),
        ),
        (
            UnitEvidence { frozen: false, verify: Some(&indeterminate), ..base },
            UnitOutcome::Indeterminate,
            Some("digest"),
        ),
        (
            UnitEvidence {
                edited: false,
                final_map_failed: false,
                frozen: false,
                round0_status: "diagnosed",
                clang: Some(&clang),
                verify: None,
                ..base
            },
            UnitOutcome::Broken,
            Some("clang:name missing"),
        ),
        (UnitEvidence { frozen: false, ..base }, UnitOutcome::Refused, Some("map_incomplete")),
        (
            UnitEvidence { final_map_failed: false, frozen: false, ..base },
            UnitOutcome::Verified,
            None,
        ),
    ];
    for (evidence, outcome, cause) in cases {
        assert_eq!(classify_unit(&evidence), (outcome, cause.map(str::to_owned)), "{evidence:?}");
    }
}

#[test]
fn design_11_corpus_judges_failed_map_that_reads_changed_header() {
    let fx = MigrateFixture::with_options(FixtureEdits::BrokenMapShared, "corpora", false, None);
    let path = fx.stage.join("summary.json");
    let original = read_json(&path);
    let history = history_path(&fx.repo, "mini");
    let legacy_point = r#"{"totals":{"total":1,"wrong":0,"verified":1,"refused":0,"verify_rejected":0,"clang_rejected":0,"unchanged":0,"indeterminate":0}}"#;
    fs::create_dir_all(history.parent().unwrap()).unwrap();
    fs::write(&history, format!("{legacy_point}\n")).unwrap();

    for (state, round0_status, expected_ok) in [
        ("incomplete", "ok", true),
        ("partial", "ok", false),
        ("complete", "ok", false),
        ("incomplete", "diagnosed", true),
    ] {
        let mut summary = original.clone();
        *edit_field(&mut summary, "plan_state") = Value::Str(state.into());
        if state == "partial" {
            *edit_field(&mut summary, "stop_reason") = Value::Str("refusal_free".into());
            let failed = edit_summary_unit(&mut summary, "clang_rejected_tu.cpp");
            *edit_field(failed, "frozen") = Value::Bool(true);
        }
        if round0_status != "ok" {
            let unknown = edit_summary_unit(&mut summary, "clang_rejected_tu.cpp");
            *edit_field(unknown, "round0_status") = Value::Str(round0_status.into());
            *edit_field(unknown, "edited") = Value::Bool(false);
            *edit_field(unknown, "final_map_failed") = Value::Bool(false);
        }
        let changed = get_field(&summary, "changed_files").and_then(Value::as_array).unwrap();
        assert!(changed.iter().any(|p| p.as_str().unwrap().ends_with("shared.h")));
        assert!(!changed.iter().any(|p| p.as_str().unwrap().ends_with("clang_rejected_tu.cpp")));
        write_json(&path, &summary);

        let mut out = Vec::new();
        let args = fixture_args(&fx, "1");
        assert_eq!(migrate::run(&fx.repo, &args, &fx.env(), &mut out).unwrap(), expected_ok);
        let transcript = String::from_utf8(out).unwrap();
        assert!(transcript.contains("BROKEN: 1 unit(s)"), "{transcript}");
        assert!(transcript.contains("wrong=0 broken=1"), "{transcript}");
        assert!(transcript.contains("clang_failed=1"), "{transcript}");

        let result = fixture_result(&fx);
        assert_eq!(get_field(&result, "plan_state").and_then(Value::as_str), Some(state));
        assert_eq!(
            get_field(&result, "status").and_then(Value::as_str),
            Some(if expected_ok { "ok" } else { "error" })
        );
        let broken = row_named(&result, "main", "clang_rejected_tu.cpp");
        assert_eq!(get_field(broken, "outcome").and_then(Value::as_str), Some("broken"));
        let detail = get_field(broken, "cause").and_then(Value::as_str).unwrap();
        assert!(detail.starts_with("clang:") && detail.contains("legacy"), "{detail}");
    }

    let text = fs::read_to_string(&history).unwrap();
    for line in text.lines().skip(1) {
        let point = json::parse(line.as_bytes()).unwrap();
        let totals = get_field(&point, "totals").unwrap();
        for (key, expected) in [("total", 2), ("broken", 1), ("frozen", 0)] {
            assert_eq!(get_u64(totals, key), Some(expected), "{line}");
        }
        assert_eq!(get_u64(&point, "clang_failed"), Some(1));
        assert_eq!(get_u64(&point, "s8_units"), Some(0));
    }
    let points = parse_history_jsonl(&text).unwrap();
    let [old, new @ ..] = points.as_slice() else { panic!("missing old history line") };
    assert_eq!(old.totals.broken, 0);
    assert_eq!(old.totals.frozen, 0);
    assert_eq!(old.plan_state, None);
    assert_eq!(old.clang_failed, 0);
    assert_eq!(old.s8_units, 0);
    assert_eq!(new.len(), 4);
    for point in new {
        assert_eq!(
            point.totals,
            OutcomeTotals { total: 2, broken: 1, verified: 1, ..OutcomeTotals::default() },
        );
        assert_eq!(point.clang_failed, 1);
        assert_eq!(point.s8_units, 0);
    }
    let mut plot_out = Vec::new();
    migrate_plot::run(&fx.repo, &strs(&["mini"]), &mut plot_out).unwrap();
    let svg = fs::read_to_string(svg_path(&fx.repo, "mini")).unwrap();
    assert!(svg.contains("broken%") && svg.contains("frozen%"), "{svg}");
}

#[test]
fn frozen_and_mapped_readers_report_the_same_shared_header_mismatch() {
    let fx = MigrateFixture::with_options(FixtureEdits::SharedMismatch, "corpora", false, None);
    let summary_path = fx.stage.join("summary.json");
    let mut summary = read_json(&summary_path);
    *edit_field(&mut summary, "plan_state") = Value::Str("partial".into());
    *edit_field(&mut summary, "stop_reason") = Value::Str("refusal_free".into());
    let frozen = edit_summary_unit(&mut summary, "clang_rejected_tu.cpp");
    *edit_field(frozen, "frozen") = Value::Bool(true);
    *edit_field(frozen, "round_evidence") = Value::Array(vec![object(&[(
        "map_failure",
        Value::Str("first map: qualifier chain forks".into()),
    )])]);
    write_json(&summary_path, &summary);

    let report_path = fx.stage.join("verify-report.json");
    let original = read_json(&report_path);
    let ids: Vec<_> = get_field(&original, "selected_observers")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    let message = "changed legacy::cr_fn @ shared.h:1";
    let failures = ids
        .iter()
        .map(|id| {
            object(&[
                ("observer", Value::Str((*id).to_owned())),
                ("state", Value::Str("mismatch".into())),
                ("message", Value::Str(message.into())),
                ("findings", Value::Int(1)),
                ("indeterminate", Value::Int(0)),
            ])
        })
        .collect();
    let mut report = verify_report(&ids, 2, 0, "not_verified", false, failures);
    copy_verify_report_identity(&original, &mut report);
    let shared_group = object(&[
        ("kind", Value::Str("changed".into())),
        ("key", Value::Str(content_digest(b"legacy::cr_fn()").to_string())),
        ("file", Value::Str("shared.h".into())),
        ("observers", Value::Int(2)),
    ]);
    let Value::Object(fields) = &mut report else { panic!("expected report object") };
    fields
        .push(("findings".into(), object(&[("groups", Value::Array(vec![shared_group.clone()]))])));
    write_json(&report_path, &report);

    let mut args = fixture_args(&fx, "1");
    args.push("--keep".into());
    let mut out = Vec::new();
    assert!(!migrate::run(&fx.repo, &args, &fx.env(), &mut out).unwrap());
    let transcript = String::from_utf8(out).unwrap();
    assert!(transcript.contains("step clang: done (2 unit(s))"), "{transcript}");
    assert!(transcript.contains("step verify: done (2 unit(s))"), "{transcript}");
    let selection = fs::read_to_string(fx.stage.join("verify-selection")).unwrap();
    assert_eq!(
        selection.lines().collect::<std::collections::BTreeSet<_>>(),
        ids.into_iter().collect()
    );
    let result = fixture_result(&fx);
    assert_eq!(get_u64(&result, "clang_failed"), Some(0));
    for (file, outcome, cause) in [
        ("ok_tu.cpp", "verify_rejected", format!("mismatch:{message}")),
        ("clang_rejected_tu.cpp", "broken", format!("verify:mismatch:{message}")),
    ] {
        let reader = row_named(&result, "main", file);
        assert_eq!(get_field(reader, "outcome").and_then(Value::as_str), Some(outcome));
        assert_eq!(get_field(reader, "cause").and_then(Value::as_str), Some(cause.as_str()));
    }
    let kept = fs::read_dir(fx.layout.dir.join("migrate")).unwrap().next().unwrap().unwrap().path();
    let report = read_json(&kept.join("verify-report.json"));
    let findings = get_field(&report, "findings").unwrap();
    assert_eq!(get_field(findings, "groups"), Some(&Value::Array(vec![shared_group])));
}

#[test]
fn sound_plan_rejects_a_refused_clang_rejection() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("summary.json");
    let original = read_json(&path);
    for state in ["complete", "partial"] {
        let mut summary = original.clone();
        *edit_field(&mut summary, "plan_state") = Value::Str(state.into());
        let unit = edit_summary_unit(&mut summary, "clang_rejected_tu.cpp");
        for field in ["refusal_reasons", "final_refusal_reasons"] {
            *edit_field(unit, field) = Value::Array(vec![Value::Str("rq_unemitted".into())]);
        }
        write_json(&path, &summary);
        let error = run_fixture(&fx, &fx.env())
            .expect_err("a complete or partial plan cannot classify a clang rejection as refused");
        let text = format!("{error:?}");
        assert!(text.contains(&format!("a {state} plan classified clang-rejected")), "{text}");
        assert!(text.contains("clang_rejected_tu.cpp as refused"), "{text}");
    }
}

#[test]
fn clang_failed_counts_mapped_clang_rejections() {
    let fx = MigrateFixture::new(false);
    let mut out = Vec::new();
    assert!(migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap());
    let transcript = String::from_utf8(out).unwrap();
    assert!(transcript.contains("broken=0"), "{transcript}");
    assert!(transcript.contains("clang_rejected=1"), "{transcript}");
    assert!(transcript.contains("clang_failed=1"), "{transcript}");
    let result = fixture_result(&fx);
    assert_eq!(get_u64(&result, "clang_failed"), Some(1));
    let row = row_named(&result, "main", "clang_rejected_tu.cpp");
    assert_eq!(get_field(row, "outcome").and_then(Value::as_str), Some("clang_rejected"));
}

#[test]
fn wp334_corpus_reports_the_first_freeze_and_final_s8_count() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    *edit_field(&mut summary, "plan_state") = Value::Str("partial".into());
    *edit_field(&mut summary, "stop_reason") = Value::Str("refusal_free".into());
    let file = "unchanged_tu.cpp";
    let unit = edit_summary_unit(&mut summary, file);
    *edit_field(unit, "frozen") = Value::Bool(true);
    *edit_field(unit, "round_evidence") = Value::Array(vec![
        object(&[("map_failure", Value::Str("first map failure".into()))]),
        object(&[("map_failure", Value::Str("second map failure".into()))]),
    ]);
    let evidence = Value::Array(vec![object(&[("first_failed_round", Value::Int(1))])]);
    let Value::Object(fields) = &mut summary else { panic!("expected summary object") };
    fields.push(("frozen_observers".into(), evidence.clone()));
    let Value::Array(rounds) = edit_field(&mut summary, "rounds") else {
        panic!("expected rounds")
    };
    let Value::Object(last) = rounds.last_mut().unwrap() else { panic!("expected round object") };
    last.push(("s8_units".into(), Value::Int(3)));
    write_json(&path, &summary);

    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let result = fixture_result(&fx);
    assert_eq!(get_u64(&result, "s8_units"), Some(3));
    assert_eq!(get_field(&result, "frozen_observers"), Some(&evidence));
    let frozen = row_named(&result, "main", file);
    assert_eq!(get_field(frozen, "outcome").and_then(Value::as_str), Some("frozen"));
    assert_eq!(get_field(frozen, "cause").and_then(Value::as_str), Some("first map failure"));
    let history = fs::read_to_string(history_path(&fx.repo, "mini")).unwrap();
    let point = json::parse(history.lines().last().unwrap().as_bytes()).unwrap();
    assert_eq!(get_u64(&point, "s8_units"), Some(3));
}

#[test]
fn design_11_judges_unknown_round_zero_inputs_without_an_overlay() {
    let fx = MigrateFixture::with_options(FixtureEdits::None, "corpora", false, None);
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    *edit_field(&mut summary, "plan_state") = Value::Str("incomplete".into());
    *edit_field(&mut summary, "stop_reason") = Value::Str("map_incomplete".into());
    let unknown = edit_summary_unit(&mut summary, "unchanged_tu.cpp");
    *edit_field(unknown, "round0_status") = Value::Str("diagnosed".into());
    write_json(&path, &summary);

    let mut out = Vec::new();
    assert!(migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap());
    let transcript = String::from_utf8(out).unwrap();
    assert!(transcript.contains("step clang: done (1 unit(s))"), "{transcript}");
    assert!(transcript.contains("BROKEN: 0 unit(s)"), "{transcript}");
    assert!(!fx.stage.join("verify-selection").exists());

    let result = fixture_result(&fx);
    let row = row_named(&result, "main", "unchanged_tu.cpp");
    assert_eq!(get_field(row, "outcome").and_then(Value::as_str), Some("indeterminate"));
    assert_eq!(get_field(row, "cause").and_then(Value::as_str), Some("verify_report"));
}

#[test]
fn unedited_final_map_failure_is_refused_as_incomplete() {
    let evidence = UnitEvidence {
        frozen: false,
        frozen_map_cause: None,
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
fn final_map_failure_refuses_only_when_both_judges_accept() {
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
        assert!(!run_fixture(&fx, &fx.env()).unwrap());
        let res = fixture_result(&fx);
        let passed = row_named(&res, "main", "ok_tu.cpp");
        assert_eq!(get_field(passed, "outcome").and_then(Value::as_str), Some("refused"));
        assert_eq!(get_field(passed, "cause").and_then(Value::as_str), Some("map_incomplete"));
        let broken = row_named(&res, "main", "clang_rejected_tu.cpp");
        let want = if planted_wrong { "wrong" } else { "broken" };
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
int main(int argc, char **argv) {
    int verbose = 0, libcxx = 0, nobuiltin = 0, probe = 0;
    for (int i = 1; i < argc; ++i) {
        size_t n = strlen(argv[i]);
        if (strcmp(argv[i], "-v") == 0) verbose = 1;
        if (strcmp(argv[i], "-stdlib=libc++") == 0) libcxx = 1;
        if (strcmp(argv[i], "-nobuiltininc") == 0) nobuiltin = 1;
        if (n >= 10 && strcmp(argv[i] + n - 10, "/empty.cpp") == 0) probe = 1;
    }
    if (verbose) fprintf(stderr, "clang version 19.1.7 (stand-in)\nInstalledDir: @INSTALLED_DIR@\n");
    if (probe) {
        const char *report[4] = {@REPORTS@};
        fputs(report[libcxx * 2 + nobuiltin], stderr);
        return 0;
    }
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
"#
        .replace("@INSTALLED_DIR@", &fs::canonicalize(&bin).unwrap().display().to_string())
        .replace("@REPORTS@", &{
            let c_literal = |s: String| format!("\"{}\"", s.replace('"', "\\\"").replace('\n', "\\n"));
            [(false, false), (false, true), (true, false), (true, true)]
                .map(|(l, n)| c_literal(common::standin_probe_report(l, n)))
                .join(", ")
        }),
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
        .enumerate()
        .map(|(i, id)| Job {
            observer: Digest::from_hex(id.as_str().unwrap()).unwrap(),
            attempt: 1,
            end: End::Completed,
            shard: Some(content_digest(b"verify fixture shard")),
            verify: None,
            queued_ns: 0,
            wall_ns: 1,
            cpu_ns: 1,
            peak_rss: match i {
                0 => 64 * MIB,
                1 => 42 * MIB,
                _ => 0,
            },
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
    replace_judge_record(&fx, "parse", |parse_run| {
        parse_run.jobs[0].peak_rss = 80 * MIB;
        parse_run.run.peak_rss_sum = 94 * MIB;
    });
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
    replace_judge_record(&fx, "parse", |parse_run| {
        parse_run.jobs[0].peak_rss = 192 * MIB;
        parse_run.run.peak_rss_sum = 96 * MIB;
    });
    write_toolchain_json(&fx.stage, &fx.clangxx);
    assert!(run_fixture(&fx, &fx.env()).unwrap());
    let result = fixture_result(&fx);
    let verify = get_field(get_field(&result, "phases").unwrap(), "verify").unwrap();
    assert_eq!(get_u64(verify, "peak_rss_max"), Some(192 * MIB));
    assert_eq!(get_u64(verify, "peak_rss_sum"), Some(192 * MIB));
}

// ---------------------------------------------------------------------------
// WP-283: the judge's identity (SF-A, FU-3, N-A; review-278 r1 probes made
// permanent). One rule with `corpus rename --accept` (`corpus::judge`).

/// Runs the fixture with `-j 1` and `slip` as the stand-in `slip`.
fn run_with_slip(fx: &MigrateFixture, env: &Env, slip: &Path) -> (Result<bool, Failure>, String) {
    let mut args = fixture_args(fx, "1");
    let i = args.iter().position(|a| a == "--slip").unwrap();
    args[i + 1] = slip.display().to_string();
    let mut out = Vec::new();
    let r = migrate::run(&fx.repo, &args, env, &mut out);
    (r, String::from_utf8_lossy(&out).into_owned())
}

/// A wrapper at `path` that leaves `marker` and runs `real`.
fn marker_wrapper(path: &Path, marker: &Path, real: &Path) {
    common::write_executable(
        path,
        format!("#!/bin/sh\n: > '{}'\nexec '{}' \"$@\"\n", marker.display(), real.display()),
    )
    .unwrap();
}

/// `env` with `dir` first on its `PATH`.
fn with_path_first(fx: &MigrateFixture, dir: &Path) -> Env {
    let mut env = fx.env();
    let mut p = OsString::from(dir);
    p.push(":");
    p.push(env.path.clone().unwrap());
    env.path = Some(p);
    env
}

/// SF-A (kills M-MIG1 and M-MIG-LAST): with distinct C and C++ drivers,
/// each one the judge runs is identified. Both a link to Kiln's `clang++`:
/// accepted. A wrapper on the first-sorted driver (`clang++-19`, C++) or on
/// the last-sorted one (`zzcc`, C): refused, and the wrapper never runs.
#[test]
fn wp283_migrate_each_driver_identified() {
    for case in ["both", "c-wrapper", "cxx-wrapper"] {
        let fx = MigrateFixture::new_c(false, Some("zzcc"));
        assert!(fx.clangxx_name.as_str() < "zzcc", "the C driver sorts last");
        let bin = fx.repo.join(format!("drivers-{case}"));
        fs::create_dir_all(&bin).unwrap();
        let marker = fx.repo.join(format!("wrapper-ran-{case}"));
        let real = fs::canonicalize(&fx.clangxx).unwrap();
        if case == "c-wrapper" {
            marker_wrapper(&bin.join("zzcc"), &marker, &real);
        } else {
            std::os::unix::fs::symlink(&fx.clangxx, bin.join("zzcc")).unwrap();
        }
        if case == "cxx-wrapper" {
            marker_wrapper(&bin.join(&fx.clangxx_name), &marker, &real);
        }
        let env = with_path_first(&fx, &bin);
        let (r, out) = run_with_slip(&fx, &env, &fx.slip);
        if case == "both" {
            assert!(matches!(r, Ok(true)), "{case}: {r:?}\n{out}");
            assert!(out.contains("step clang: done"), "{case}: {out}");
        } else {
            let wrapper =
                if case == "c-wrapper" { bin.join("zzcc") } else { bin.join(&fx.clangxx_name) };
            assert!(
                matches!(&r, Err(Failure::Error(m))
                    if m.contains("is not the clang++ of Kiln's selected LLVM")
                        && m.contains(&wrapper.display().to_string())),
                "{case}: {r:?}\n{out}"
            );
            assert!(!marker.exists(), "{case}: the wrapper ran");
        }
    }
}

/// FU-3: a C driver no edited unit uses decides nothing, even when no such
/// program is on `PATH` (as `corpus rename --accept`).
#[test]
fn wp283_migrate_unused_c_driver_absent() {
    let fx = MigrateFixture::new_c(false, Some("wp283-missing-cc"));
    // Control: the same driver absent, with a C unit edited, refuses.
    let (r, out) = run_with_slip(&fx, &fx.env(), &fx.slip);
    assert!(
        matches!(&r, Err(Failure::Error(m)) if m.contains("wp283-missing-cc")),
        "a used absent driver must refuse: {r:?}\n{out}"
    );
    let fx = MigrateFixture::new(false);
    let toml = fx.repo.join("bench/corpora.toml");
    let text = fs::read_to_string(&toml).unwrap();
    let from = format!("c_compiler = \"{}\"", fx.clangxx_name);
    assert!(text.contains(&from));
    fs::write(&toml, text.replacen(&from, "c_compiler = \"wp283-missing-cc\"", 1)).unwrap();
    let (r, out) = run_with_slip(&fx, &fx.env(), &fx.slip);
    assert!(matches!(r, Ok(true)), "an unused absent C driver must not decide: {r:?}\n{out}");
}

/// A `slip` that answers `toolchain` with `toolchain_body` and runs the
/// fixture's stand-in otherwise.
fn slip_wrapper(fx: &MigrateFixture, tag: &str, toolchain_body: &str) -> PathBuf {
    let p = fx.repo.join(format!("slip-{tag}"));
    common::write_executable(
        &p,
        format!(
            "#!/bin/sh\nif [ \"$1\" = toolchain ]; then\n{toolchain_body}\nfi\nexec '{}' \"$@\"\n",
            fx.slip.display()
        ),
    )
    .unwrap();
    p
}

/// SF-A (kills M-MIG-NOCLANGXX): a failing, killed, malformed, truncated or
/// empty toolchain query, or one with a null or missing `clangxx`, refuses
/// before the judge runs.
#[test]
fn wp283_migrate_toolchain_query_failures_refuse() {
    for (tag, body, needle) in [
        ("exit-3", "echo boom >&2; exit 3", "failed (exit status: 3): boom"),
        ("signal", "kill -KILL $$", "failed (signal: 9"),
        ("malformed", "echo '{not json'; exit 0", "malformed toolchain JSON"),
        ("truncated", "head -c 40 \"$STAGE/toolchain.json\"; exit 0", "malformed toolchain JSON"),
        ("empty", "exit 0", "malformed toolchain JSON"),
        (
            "null-clangxx",
            "sed 's#\"clangxx\": \"[^\"]*\"#\"clangxx\": null#' \"$STAGE/toolchain.json\"; exit 0",
            "reports no `clangxx` binary",
        ),
        ("missing-clangxx", "grep -v '\"clangxx\"' \"$STAGE/toolchain.json\"; exit 0", "clangxx"),
    ] {
        let fx = MigrateFixture::new(false);
        let body = body.replace("$STAGE", &fx.stage.display().to_string());
        let slip = slip_wrapper(&fx, tag, &body);
        let (r, out) = run_with_slip(&fx, &fx.env(), &slip);
        assert!(
            matches!(&r, Err(Failure::Error(m)) if m.starts_with("corpus migrate: ") && m.contains(needle)),
            "{tag}: expected a refusal naming `{needle}`: {r:?}\n{out}"
        );
        assert!(!out.contains("step clang"), "{tag}: the judge ran:\n{out}");
    }
}

/// N-A (kills M-QPATH): Kiln is asked with `PATH` set to the one the
/// judge's drivers are looked up in (`env.path`), not the caller's.
#[test]
fn wp283_migrate_query_sees_the_judge_path() {
    let fx = MigrateFixture::new(false);
    let seen = fx.repo.join("query-path");
    let slip = slip_wrapper(&fx, "path", &format!("printf '%s' \"$PATH\" > '{}'", seen.display()));
    let bin = fx.repo.join("empty-bin");
    fs::create_dir_all(&bin).unwrap();
    let env = with_path_first(&fx, &bin);
    assert_ne!(env.path, std::env::var_os("PATH"));
    let (r, out) = run_with_slip(&fx, &env, &slip);
    assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
    assert_eq!(
        OsString::from(fs::read_to_string(&seen).unwrap()),
        env.path.unwrap(),
        "the toolchain query's PATH"
    );
}

/// D6. The fixture's real-clang identity control exercises the uncached path.
#[test]
fn wp283_probe_cache_uncached_identity_control() {
    let fx = MigrateFixture::one_edit();
    let mut env = fx.env();
    env.probe_cache = None;
    let (r, out) = run_with_slip(&fx, &env, &fx.slip);
    assert!(matches!(r, Ok(true)) && out.contains("step clang: done"), "{r:?}\n{out}");
}

/// D6. Even with a warm real-driver cache, a stand-in that remains unchanged
/// between migrations is probed four times on each run.
#[test]
fn wp283_probe_cache_never_caches_stand_ins() {
    let fx = MigrateFixture::one_edit();
    let (warm, out) = run_with_slip(&fx, &fx.env(), &fx.slip);
    assert!(matches!(warm, Ok(true)), "{warm:?}\n{out}");

    let bin = fx.repo.join("probe-bin");
    fs::create_dir(&bin).unwrap();
    let judge = bin.join(&fx.clangxx_name);
    let calls = fx.repo.join("probe-calls");
    let script = probe_passing_judge("printf 'InstalledDir: %s\n' \"$here\" >&2\nexit 0\n")
        .replacen(
            "if [ -n \"$probe\" ]; then",
            &format!("if [ -n \"$probe\" ]; then\nprintf '%s\\n' probe >> '{}'", calls.display()),
            1,
        );
    common::write_executable(&judge, script).unwrap();
    let env = compiler_env(&fx, &bin, &judge);
    for count in [4, 8] {
        let (r, out) = run_with_slip(&fx, &env, &fx.slip);
        assert!(matches!(r, Ok(true)), "{r:?}\n{out}");
        assert_eq!(fs::read_to_string(&calls).unwrap().lines().count(), count);
    }
}

/// The neighbour of the wrapper cases: a judge reached through a two-link
/// symlink chain ending at Kiln's real `clang++` is the same file and is
/// accepted; a chain ending at a wrapper is refused.
#[test]
fn wp283_migrate_symlink_chain() {
    for (tag, to_wrapper) in [("chain-real", false), ("chain-wrapper", true)] {
        let fx = MigrateFixture::new(false);
        let bin = fx.repo.join("chain-bin");
        let mid = fx.repo.join("chain-mid");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&mid).unwrap();
        let marker = fx.repo.join("chain-ran");
        let real = fs::canonicalize(&fx.clangxx).unwrap();
        let end = if to_wrapper {
            let w = mid.join("wrapper");
            marker_wrapper(&w, &marker, &real);
            w
        } else {
            real.clone()
        };
        std::os::unix::fs::symlink(&end, mid.join("link2")).unwrap();
        std::os::unix::fs::symlink(mid.join("link2"), bin.join(&fx.clangxx_name)).unwrap();
        let env = with_path_first(&fx, &bin);
        let (r, out) = run_with_slip(&fx, &env, &fx.slip);
        if to_wrapper {
            assert!(
                matches!(&r, Err(Failure::Error(m)) if m.contains("is not the clang++")),
                "{tag}: {r:?}\n{out}"
            );
            assert!(!marker.exists(), "{tag}: the wrapper ran");
        } else {
            assert!(matches!(r, Ok(true)), "{tag}: {r:?}\n{out}");
        }
    }
}

/// A relative `clangxx` that does not resolve from xtask's directory refuses.
#[test]
fn wp283_migrate_unresolvable_relative_kiln_clangxx_refuses() {
    let fx = MigrateFixture::new(false);
    fx.set_reported_clangxx(Path::new("wp283-no-such-dir/clang++"));
    let (r, out) = run_with_slip(&fx, &fx.env(), &fx.slip);
    assert!(
        matches!(&r, Err(Failure::Error(m))
            if m.contains("cannot resolve real path of Kiln's selected clang++")),
        "{r:?}\n{out}"
    );
}

/// A stand-in judge that passes the identity probes as Kiln's `clang++`
/// (its real directory as `InstalledDir:`, the stand-in lists) and runs
/// `verdict` for every verdict run (after its `-v` banner).
fn probe_passing_judge(verdict: &str) -> String {
    format!(
        "#!/bin/sh\nlibcxx=; nobuiltin=; probe=\nfor a in \"$@\"; do\n  case \"$a\" in\n    \
         -stdlib=libc++) libcxx=1 ;;\n    -nobuiltininc) nobuiltin=1 ;;\n    \
         */empty.cpp) probe=1 ;;\n  esac\ndone\n\
         echo 'clang version 19.1.7 (stand-in)' >&2\n\
         here=$(dirname \"$(readlink -f \"$0\")\")\n\
         if [ -n \"$probe\" ]; then\n  printf 'InstalledDir: %s\\n' \"$here\" >&2\n{}  exit 0\nfi\n{verdict}",
        common::standin_probe_sh()
    )
}

/// Fix round 1, SF-2 (the review's R-MIG-IGN and R-STATUS): a verdict run
/// counts only when that very run reports the identified `InstalledDir:`,
/// whatever its exit status. A judge that passes identity but whose verdict
/// run reports another directory (exit 0), or none (exit 1), refuses the
/// migration naming the unit; the same judge reporting its own directory
/// gives verdicts.
#[test]
fn wp283_migrate_refuses_a_verdict_run_reporting_another_installation() {
    for (tag, verdict, needle) in [
        (
            "wrong",
            "printf 'InstalledDir: /opt/elsewhere/bin\\n' >&2\nexit 0\n",
            Some("reports InstalledDir /opt/elsewhere/bin"),
        ),
        (
            "none",
            "echo 'clang: error: no installation' >&2\nexit 1\n",
            Some("reported no single `InstalledDir:` line"),
        ),
        ("control", "printf 'InstalledDir: %s\\n' \"$here\" >&2\nexit 0\n", None),
    ] {
        let fx = MigrateFixture::one_edit();
        let bin = fx.repo.join(format!("judge-{tag}"));
        fs::create_dir_all(&bin).unwrap();
        let judge = bin.join(&fx.clangxx_name);
        common::write_executable(&judge, probe_passing_judge(verdict)).unwrap();
        let env = compiler_env(&fx, &bin, &judge);
        let (r, out) = run_with_slip(&fx, &env, &fx.slip);
        match needle {
            Some(needle) => assert!(
                matches!(&r, Err(Failure::Error(m))
                    if m.contains(&format!("corpus migrate: clang oracle ({})", judge.display()))
                        && m.contains("run with the arguments of ")
                        && m.contains("ok_tu.cpp")
                        && m.contains(needle)),
                "{tag}: {r:?}\n{out}"
            ),
            None => assert!(r.is_ok(), "{tag}: {r:?}\n{out}"),
        }
    }
}

/// WP-283 T6: the same run whose status would count as a verdict must
/// report no config file, even when its compiler reports exit 1.
#[test]
fn wp283_migrate_refuses_a_run_reporting_a_configuration_file() {
    for (tag, code, config) in
        [("exit-zero", 0, true), ("exit-one", 1, true), ("control", 0, false)]
    {
        let fx = MigrateFixture::one_edit();
        let bin = fx.repo.join(format!("judge-config-{tag}"));
        fs::create_dir_all(&bin).unwrap();
        let judge = bin.join(&fx.clangxx_name);
        let report =
            if config { "printf 'Configuration file: /x/clang++.cfg\n' >&2\n" } else { "" };
        let verdict = format!("printf 'InstalledDir: %s\n' \"$here\" >&2\n{report}exit {code}\n");
        common::write_executable(&judge, probe_passing_judge(&verdict)).unwrap();
        let env = compiler_env(&fx, &bin, &judge);
        let (result, out) = run_with_slip(&fx, &env, &fx.slip);
        if config {
            assert!(
                matches!(&result, Err(Failure::Error(message))
                    if message.contains(&format!("corpus migrate: clang oracle ({})", judge.display()))
                        && message.contains("ok_tu.cpp")
                        && message.contains("reported `Configuration file:` for /x/clang++.cfg")),
                "{tag}: {result:?}\n{out}"
            );
        } else {
            assert!(result.is_ok(), "{tag}: {result:?}\n{out}");
        }
    }
}

/// Fix round 1, WA-1 (the bug class: a verdict computed by a compiler
/// identified less strictly than the gate does): the judge's identity is the
/// gate's (`ci::oracle_identity_failures`), not the realpath alone. The real
/// clang, the very file Kiln names, is refused when Kiln reports another
/// LLVM major or other search lists than the clang's own; unchanged, it
/// passes.
#[test]
fn wp283_migrate_judge_identity_is_the_gates() {
    let fx = MigrateFixture::one_edit();
    let mut env = fx.env();
    env.probe_cache = Some(Arc::new(ProbeCache::new(&fx.clangxx).unwrap()));
    let (warm, out) = run_with_slip(&fx, &env, &fx.slip);
    assert!(matches!(warm, Ok(true)), "{warm:?}\n{out}");
    let path = fx.stage.join("toolchain.json");
    let correct = fs::read(&path).unwrap();
    for (tag, needle) in
        [("kiln-major-22", "Kiln selected LLVM 22"), ("search-lists", "search list")]
    {
        let mut doc = json::parse(&correct).unwrap();
        let Value::Object(fields) = &mut doc else { panic!("toolchain JSON object") };
        for (k, v) in fields.iter_mut() {
            match (tag, k.as_str()) {
                ("kiln-major-22", "llvm_major") => *v = Value::Int(22),
                ("kiln-major-22", "llvm_dir") => *v = Value::Str("/usr/lib/llvm-22".to_owned()),
                ("search-lists", "search") => {
                    *v = json::parse(common::standin_search_json().as_bytes()).unwrap();
                }
                _ => {}
            }
        }
        fs::write(&path, json::write_pretty(&doc).unwrap()).unwrap();
        let (r, out) = run_with_slip(&fx, &env, &fx.slip);
        assert!(
            matches!(&r, Err(Failure::Error(m))
                if m.starts_with("corpus migrate: ") && m.contains(needle)),
            "{tag}: {r:?}\n{out}"
        );
        assert!(!out.contains("step clang: started"), "{tag}: {out}");
    }
}

/// Turns the report's rows for `files` into `mismatch`es of indeterminate
/// findings only that the report lists as `verified_by_outcome`
/// (`spec/verify.md` §4 step 5, §7.1; WP-342).
fn list_by_outcome(fx: &MigrateFixture, files: &[&str]) {
    let path = fx.stage.join("verify-report.json");
    let mut report = read_json(&path);
    let mut tier = Vec::new();
    let Value::Array(rows) = edit_field(&mut report, "not_verified") else { unreachable!() };
    for row in rows.iter_mut() {
        let main = get_field(row, "main").and_then(Value::as_str).unwrap_or("").to_owned();
        if files.iter().any(|f| main.ends_with(f)) {
            *edit_field(row, "state") = Value::Str("mismatch".into());
            *edit_field(row, "message") = Value::Str("indeterminate substitution".into());
            *edit_field(row, "findings") = Value::Int(2);
            *edit_field(row, "indeterminate") = Value::Int(2);
            tier.push(object(&[
                ("observer", get_field(row, "observer").unwrap().clone()),
                ("keys", Value::Int(2)),
            ]));
        }
    }
    assert_eq!(tier.len(), files.len());
    *edit_field(edit_field(&mut report, "observers"), "verified_by_outcome") =
        Value::Int(tier.len() as i128);
    *edit_field(&mut report, "verified_by_outcome") = Value::Array(tier);
    write_json(&path, &report);
}

fn directive(removed: u8, added: u8, line: i128) -> Value {
    object(&[
        ("removed", Value::Str(Digest([removed; 32]).to_string())),
        ("added", Value::Str(Digest([added; 32]).to_string())),
        ("file", Value::Str("a.cpp".into())),
        ("line", Value::Int(line)),
        ("column", Value::Int(1)),
        ("witnesses", Value::Int(0)),
    ])
}

fn add_pair(report: &mut Value, sites: Vec<Value>) {
    let Value::Array(tier) = edit_field(report, "verified_by_outcome") else { unreachable!() };
    let observer = get_field(&tier[0], "observer").unwrap().clone();
    *edit_field(&mut tier[0], "nominations") = Value::Array(sites);
    let Value::Array(rows) = edit_field(report, "not_verified") else { unreachable!() };
    let row = rows.iter_mut().find(|row| get_field(row, "observer") == Some(&observer)).unwrap();
    *edit_field(row, "nominations") = Value::Int(2);
    *edit_field(row, "nominations_clear") = Value::Int(2);
    let keys = get_field(row, "findings").unwrap().clone();
    let Value::Array(tier) = edit_field(report, "verified_by_outcome") else { unreachable!() };
    *edit_field(&mut tier[0], "keys") = keys;
}

#[test]
fn wp492_tier_row_with_a_cleared_pair_is_counted_by_the_harness() {
    let fx = MigrateFixture::new(false);
    list_by_outcome(&fx, &["verify_rejected_tu.cpp"]);
    // The pair adds two direct findings to the row (as the real slice's
    // Signals.cpp row: findings 411, indeterminate 409).
    let path = fx.stage.join("verify-report.json");
    let mut report = read_json(&path);
    let Value::Array(rows) = edit_field(&mut report, "not_verified") else { unreachable!() };
    for row in rows.iter_mut() {
        let main = get_field(row, "main").and_then(Value::as_str).unwrap_or("").to_owned();
        if main.ends_with("verify_rejected_tu.cpp") {
            *edit_field(row, "findings") = Value::Int(4);
        }
    }
    // The tier's evidence is part of the report. Counts alone cannot clear a pair.
    add_pair(&mut report, vec![directive(1, 2, 17)]);
    write_json(&path, &report);
    let mut out = Vec::new();
    let ok = migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap();
    let transcript = String::from_utf8_lossy(&out);
    assert!(ok, "{transcript}");
    let res = fixture_result(&fx);
    let row = row_named(&res, "main", "verify_rejected_tu.cpp");
    let totals = get_field(&res, "totals").unwrap();
    assert_eq!(
        get_field(row, "outcome").and_then(Value::as_str),
        Some("verified_by_outcome"),
        "{transcript}"
    );
    assert_eq!(get_u64(totals, "verified"), Some(1), "{transcript}");
    assert_eq!(get_u64(totals, "verified_by_outcome"), Some(1));
    assert!(transcript.contains("step verify: done (4 unit(s))"), "{transcript}");
}

#[test]
fn wp492_direct_pair_can_expose_a_wrong_even_with_multiple_written_sites() {
    let fx = MigrateFixture::new(false);
    list_by_outcome(&fx, &["clang_rejected_tu.cpp"]);
    let path = fx.stage.join("verify-report.json");
    let mut report = read_json(&path);
    let Value::Array(rows) = edit_field(&mut report, "not_verified") else { unreachable!() };
    for row in rows {
        if get_field(row, "main")
            .and_then(Value::as_str)
            .unwrap_or("")
            .ends_with("clang_rejected_tu.cpp")
        {
            *edit_field(row, "indeterminate") = Value::Int(0);
        }
    }
    add_pair(&mut report, vec![directive(1, 2, 17), directive(1, 2, 18)]);
    write_json(&path, &report);
    let mut out = Vec::new();
    assert!(!migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap());
    let transcript = String::from_utf8_lossy(&out);
    assert!(
        transcript.contains("WRONG (verified-by-outcome) clang_rejected_tu.cpp:"),
        "{transcript}"
    );
    assert!(transcript.contains("wrong_by_outcome=1"), "{transcript}");
}

#[test]
fn wp492_inconsistent_tier_fails_the_run_instead_of_dropping_the_report() {
    let fx = MigrateFixture::new(false);
    list_by_outcome(&fx, &["verify_rejected_tu.cpp"]);
    let path = fx.stage.join("verify-report.json");
    let mut report = read_json(&path);
    let Value::Array(rows) = edit_field(&mut report, "not_verified") else { unreachable!() };
    for row in rows {
        if get_field(row, "main")
            .and_then(Value::as_str)
            .unwrap_or("")
            .ends_with("verify_rejected_tu.cpp")
        {
            *edit_field(row, "findings") = Value::Int(4);
        }
    }
    // Two extra findings but no corresponding nomination evidence.
    let Value::Array(tier) = edit_field(&mut report, "verified_by_outcome") else { unreachable!() };
    *edit_field(&mut tier[0], "keys") = Value::Int(4);
    write_json(&path, &report);
    assert!(
        matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg)) if msg.contains("inconsistent observer outcomes"))
    );
    assert_judge_run_error(&fx);
}

// harness.md §6.6. Keep the observer counts and the tier's key count
// consistent so the classification depends on the evidence in this row.
fn nomination_report(findings: i128, indeterminate: i128) -> Value {
    let row = object(&[
        ("observer", Value::Str("a".into())),
        ("state", Value::Str("mismatch".into())),
        ("message", Value::Str("nomination".into())),
        ("findings", Value::Int(findings)),
        ("indeterminate", Value::Int(indeterminate)),
    ]);
    let mut report = verify_report(&["a"], 1, 0, "not_verified", false, vec![row]);
    *edit_field(edit_field(&mut report, "observers"), "verified_by_outcome") = Value::Int(1);
    *edit_field(&mut report, "verified_by_outcome") = Value::Array(vec![object(&[
        ("observer", Value::Str("a".into())),
        ("keys", Value::Int(findings)),
    ])]);
    report
}

#[test]
fn wp492_zero_findings_cannot_clear_a_strict_notes_mismatch() {
    let a = summary_unit("a");
    assert!(parse_fixture_verdicts(&nomination_report(1, 1), &[&a]).is_some());
    assert!(parse_fixture_verdicts(&nomination_report(0, 0), &[&a]).is_none());
}

/// The row of a reader with a clear pair and one waived pending default,
/// with the counts `slip verify` reports for it. The default counts as
/// indeterminate, so the pair accounts for every direct finding. A finding
/// accepted at a declared site is direct as well and no pair covers it.
#[test]
fn wp492_pair_beside_a_pending_default_classifies_and_beside_a_site_fails() {
    let a = summary_unit("a");
    let mut report = nomination_report(3, 1);
    add_pair(&mut report, vec![directive(1, 2, 7)]);
    let tier = VerifyVerdict::AcceptedByOutcome { cause: "mismatch:nomination".into() };
    assert_eq!(parse_fixture_verdicts(&report, &[&a]).unwrap()["a"], tier);
    let mut report = nomination_report(4, 1);
    add_pair(&mut report, vec![directive(1, 2, 7)]);
    assert!(parse_fixture_verdicts(&report, &[&a]).is_none());

    // The whole run stops on such a row. It never goes on without the report.
    let fx = MigrateFixture::new(false);
    list_by_outcome(&fx, &["verify_rejected_tu.cpp"]);
    let path = fx.stage.join("verify-report.json");
    let mut report = read_json(&path);
    let Value::Array(rows) = edit_field(&mut report, "not_verified") else { unreachable!() };
    for row in rows {
        let main = get_field(row, "main").and_then(Value::as_str).unwrap_or("");
        if main.ends_with("verify_rejected_tu.cpp") {
            *edit_field(row, "findings") = Value::Int(5);
        }
    }
    add_pair(&mut report, vec![directive(1, 2, 17)]);
    write_json(&path, &report);
    assert!(
        matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg)) if msg.contains("inconsistent observer outcomes"))
    );
    assert_judge_run_error(&fx);
}

#[test]
fn wp492_pairs_cannot_share_their_keys_crosswise() {
    let a = summary_unit("a");
    let mut report = nomination_report(4, 2);
    add_pair(&mut report, vec![directive(1, 2, 3), directive(1, 2, 4)]);
    assert!(parse_fixture_verdicts(&report, &[&a]).is_some());
    add_pair(&mut report, vec![directive(1, 2, 3), directive(2, 1, 4)]);
    assert!(parse_fixture_verdicts(&report, &[&a]).is_none());
}

#[test]
fn wp492_no_direct_findings_require_an_absent_nomination_list() {
    let a = summary_unit("a");
    let mut report = nomination_report(4, 4);
    assert!(parse_fixture_verdicts(&report, &[&a]).is_some());
    add_pair(&mut report, vec![]);
    let Value::Array(rows) = edit_field(&mut report, "not_verified") else { unreachable!() };
    *edit_field(&mut rows[0], "nominations") = Value::Int(0);
    *edit_field(&mut rows[0], "nominations_clear") = Value::Int(0);
    assert!(parse_fixture_verdicts(&report, &[&a]).is_none());
}

#[test]
fn wp492_only_the_exact_clear_pairs_are_eligible_in_both_report_forms() {
    let a = summary_unit("a");
    let edited = [&a];
    let make = |sites| {
        let mut report = nomination_report(4, 2);
        add_pair(&mut report, sites);
        report
    };
    let parse = |report: &Value| parse_fixture_verdicts(report, &edited);
    let mut report = make(vec![directive(1, 2, 3)]);
    let tier = VerifyVerdict::AcceptedByOutcome { cause: "mismatch:nomination".into() };
    assert_eq!(parse(&report).unwrap()["a"], tier);
    *edit_field(&mut report, "migration_verdicts") = Value::Array(vec![object(&[
        ("observer", Value::Str("a".into())),
        ("verdict", Value::Str("verified_by_outcome".into())),
        ("sites", Value::Array(vec![])),
        ("reasons", Value::Array(vec![])),
    ])]);
    assert_eq!(parse(&report).unwrap()["a"], tier);
    for (list, field) in [
        ("verified_by_outcome", "keys"),
        ("not_verified", "nominations"),
        ("not_verified", "nominations_clear"),
        ("not_verified", "indeterminate"),
        ("not_verified", "findings"),
    ] {
        let mut bad = report.clone();
        let Value::Array(rows) = edit_field(&mut bad, list) else { unreachable!() };
        *edit_field(&mut rows[0], field) = Value::Int(1);
        assert!(parse(&bad).is_none(), "{field}");
    }
    let mut two = make(vec![directive(1, 2, 3), directive(3, 4, 4)]);
    let Value::Array(rows) = edit_field(&mut two, "not_verified") else { unreachable!() };
    *edit_field(&mut rows[0], "indeterminate") = Value::Int(0);
    *edit_field(&mut rows[0], "nominations") = Value::Int(4);
    *edit_field(&mut rows[0], "nominations_clear") = Value::Int(4);
    assert_eq!(parse(&two).unwrap()["a"], tier);

    let mut witnessed = directive(1, 2, 3);
    *edit_field(&mut witnessed, "witnesses") = Value::Int(1);
    for sites in [
        vec![],
        vec![witnessed],
        vec![directive(1, 1, 3)],
        vec![directive(1, 2, 3), directive(1, 3, 4)],
        vec![directive(1, 2, 3), directive(3, 4, 4)],
    ] {
        assert!(parse(&make(sites)).is_none());
    }
    let mut stale = make(vec![directive(1, 2, 3)]);
    *edit_field(&mut stale, "agreement") =
        object(&[("stale", Value::Array(vec![object(&[("observer", Value::Str("a".into()))])]))]);
    assert_eq!(parse(&stale).unwrap()["a"], VerifyVerdict::Rejected { cause: "stale".into() });
}

/// `spec/harness.md` §6.6 (WP-342): an observer verify accepts by outcome and
/// clang accepts is `verified_by_outcome`, a bucket of its own. `verified`
/// stays strict, the result, the history line and the transcript count the
/// two apart, and the partition still sums to `total`.
#[test]
fn by_outcome_is_a_bucket_of_its_own_never_summed_with_verified() {
    let fx = MigrateFixture::new(false);
    list_by_outcome(&fx, &["verify_rejected_tu.cpp"]);
    let mut out = Vec::new();
    let ok = migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap();
    let transcript = String::from_utf8_lossy(&out);
    assert!(ok, "{transcript}");
    let res = fixture_result(&fx);
    let row = row_named(&res, "main", "verify_rejected_tu.cpp");
    assert_eq!(get_field(row, "outcome").and_then(Value::as_str), Some("verified_by_outcome"));
    let totals = get_field(&res, "totals").unwrap();
    assert_eq!(get_u64(totals, "verified"), Some(1), "{transcript}");
    assert_eq!(get_u64(totals, "verified_by_outcome"), Some(1));
    assert_eq!(get_u64(totals, "verify_rejected"), Some(0));
    assert_eq!(get_u64(totals, "wrong"), Some(0));
    assert!(
        transcript.contains("wrong_by_outcome=0")
            && transcript.contains("verified=1 verified_by_outcome=1 "),
        "{transcript}"
    );
    let history = fs::read_to_string(history_path(&fx.repo, "mini")).unwrap();
    let point = json::parse(history.lines().last().unwrap().as_bytes()).unwrap();
    let line_totals = get_field(&point, "totals").unwrap();
    assert_eq!(get_u64(line_totals, "verified"), Some(1));
    assert_eq!(get_u64(line_totals, "verified_by_outcome"), Some(1));
    assert_eq!(get_u64(&point, "judged_by_outcome"), Some(1));
    assert_eq!(get_u64(&point, "wrong_by_outcome"), Some(0));
    let points = parse_history_jsonl(&history).unwrap();
    let last = &points.last().unwrap().totals;
    assert_eq!((last.verified, last.verified_by_outcome), (1, 1));
    assert_eq!(last.sum(), last.total);
}

/// `spec/harness.md` §6.6 (WP-342): `wrong` is counted over both tiers. An
/// observer verify accepts by outcome and clang rejects is `wrong`, named as
/// a wrong in the tier, and fails the command like any wrong.
#[test]
fn a_wrong_in_the_outcome_tier_is_wrong_and_says_so() {
    let fx = MigrateFixture::new(false);
    list_by_outcome(&fx, &["clang_rejected_tu.cpp"]);
    let mut out = Vec::new();
    let ok = migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap();
    let transcript = String::from_utf8_lossy(&out);
    assert!(!ok, "a wrong in the tier MUST fail the command:\n{transcript}");
    assert!(transcript.contains("WRONG: 1 unit(s)"), "{transcript}");
    assert!(
        transcript.contains("  WRONG (verified-by-outcome) clang_rejected_tu.cpp:"),
        "{transcript}"
    );
    assert!(transcript.contains("wrong=1 ") && transcript.contains("wrong_by_outcome=1"));
    let res = fixture_result(&fx);
    let row = row_named(&res, "main", "clang_rejected_tu.cpp");
    assert_eq!(get_field(row, "outcome").and_then(Value::as_str), Some("wrong"));
    assert!(
        get_field(row, "cause")
            .and_then(Value::as_str)
            .is_some_and(|c| c.starts_with(migrate::WRONG_BY_OUTCOME)),
        "{row:?}"
    );
    let totals = get_field(&res, "totals").unwrap();
    assert_eq!(get_u64(totals, "wrong"), Some(1));
    assert_eq!(get_u64(totals, "verified_by_outcome"), Some(0));
    assert_eq!(get_u64(&res, "wrong_by_outcome"), Some(1));
    assert_error_point(&fx);
}

/// `spec/harness.md` §6.6 (WP-342): the tier is read only from a consistent
/// report. A listed observer that is not a `mismatch` of indeterminate
/// findings, one listed twice, or a count that disagrees with the list
/// certifies nothing; an agreement rejection wins over the tier.
#[test]
fn the_outcome_tier_needs_a_consistent_report() {
    let a = summary_unit("a");
    let edited = [&a];
    let row = |findings: i64, indeterminate: i64| {
        object(&[
            ("observer", Value::Str("a".into())),
            ("state", Value::Str("mismatch".into())),
            ("message", Value::Str("x".into())),
            ("findings", Value::Int(findings.into())),
            ("indeterminate", Value::Int(indeterminate.into())),
        ])
    };
    let tiered = |findings, indeterminate, listed: &[&str], count: i64| {
        let mut r =
            verify_report(&["a"], 1, 0, "not_verified", false, vec![row(findings, indeterminate)]);
        *edit_field(edit_field(&mut r, "observers"), "verified_by_outcome") =
            Value::Int(count.into());
        *edit_field(&mut r, "verified_by_outcome") = Value::Array(
            listed
                .iter()
                .map(|o| {
                    object(&[
                        ("observer", Value::Str((*o).into())),
                        ("keys", Value::Int(findings.into())),
                    ])
                })
                .collect(),
        );
        r
    };
    let good = parse_fixture_verdicts(&tiered(2, 2, &["a"], 1), &edited).unwrap();
    assert_eq!(
        good.get("a"),
        Some(&VerifyVerdict::AcceptedByOutcome { cause: "mismatch:x".into() })
    );
    // Without the tier the same row is indeterminate, as before WP-342.
    let plain = verify_report(&["a"], 1, 0, "not_verified", false, vec![row(2, 2)]);
    assert_eq!(
        parse_fixture_verdicts(&plain, &edited).unwrap().get("a"),
        Some(&VerifyVerdict::Indeterminate { cause: "mismatch:x".into() })
    );
    for (bad, why) in [
        (tiered(2, 1, &["a"], 1), "a strict finding"),
        (tiered(2, 2, &["a", "a"], 2), "listed twice"),
        (tiered(2, 2, &["a"], 0), "count below the list"),
        (tiered(2, 2, &[], 1), "count above the list"),
        (tiered(2, 2, &["b"], 1), "not selected"),
    ] {
        assert!(parse_fixture_verdicts(&bad, &edited).is_none(), "{why}");
    }
    for keys in [None, Some(1)] {
        let mut malformed = tiered(2, 2, &["a"], 1);
        let Value::Array(rows) = edit_field(&mut malformed, "verified_by_outcome") else {
            unreachable!()
        };
        rows[0] = object(&[("observer", Value::Str("a".into()))]);
        if let Some(count) = keys {
            *edit_field(&mut rows[0], "keys") = Value::Int(count);
        }
        assert!(parse_fixture_verdicts(&malformed, &edited).is_none(), "keys={keys:?}");
    }
    let mut stale = tiered(2, 2, &["a"], 1);
    *edit_field(&mut stale, "agreement") =
        object(&[("stale", Value::Array(vec![object(&[("observer", Value::Str("a".into()))])]))]);
    assert_eq!(
        parse_fixture_verdicts(&stale, &edited).unwrap().get("a"),
        Some(&VerifyVerdict::Rejected { cause: "stale".into() })
    );
}

/// A pattern-only outcome is disjoint from strict acceptance. Withholding
/// the waiver leaves residue, and an inconsistent waiver proves nothing.
#[test]
fn wp420_pattern_outcome_needs_coverage_and_residue() {
    let a = summary_unit("a");
    let edited = [&a];
    let mut report = verify_report(&["a"], 1, 1, "not_verified", false, vec![]);
    *edit_field(&mut report, "closed_world_effective") = Value::Bool(true);
    *edit_field(&mut report, "strict_patterns") = Value::Bool(false);
    *edit_field(&mut report, "patterns") = object(&[(
        "residue_observers",
        Value::Array(vec![object(&[
            ("observer", Value::Str("a".into())),
            ("sites", Value::Int(1)),
        ])]),
    )]);
    let unwaived = parse_fixture_verdicts(&report, &edited).unwrap();
    assert_eq!(
        unwaived.get("a"),
        Some(&VerifyVerdict::Indeterminate { cause: "pattern_unwitnessed".into() })
    );

    *edit_field(edit_field(&mut report, "observers"), "verified_by_outcome") = Value::Int(1);
    *edit_field(&mut report, "verified_by_outcome") = Value::Array(vec![object(&[
        ("observer", Value::Str("a".into())),
        ("keys", Value::Int(0)),
        ("pattern_sites", Value::Int(1)),
    ])]);
    let waived = parse_fixture_verdicts(&report, &edited).unwrap();
    assert_eq!(
        waived.get("a"),
        Some(&VerifyVerdict::AcceptedByOutcome { cause: "pattern_unwitnessed".into() })
    );
    for flag in ["closed_world_effective", "strict_patterns"] {
        let mut invalid = report.clone();
        *edit_field(&mut invalid, flag) = Value::Bool(flag == "strict_patterns");
        assert!(parse_fixture_verdicts(&invalid, &edited).is_none(), "{flag}");
    }

    // WP-492, harness §6.6. A pattern-only waiver has no finding keys
    // with which to account for even one cleared nomination pair.
    let Value::Array(tier) = edit_field(&mut report, "verified_by_outcome") else { unreachable!() };
    *edit_field(&mut tier[0], "nominations") = Value::Array(vec![directive(1, 2, 17)]);
    assert!(parse_fixture_verdicts(&report, &edited).is_none());
}

/// `spec/harness.md` §6.6 (WP-342): the classifier puts an outcome-tier
/// acceptance in its own bucket, `wrong` when clang rejects, and where the
/// tier cannot apply (a frozen or unparsed unit) it stays `indeterminate`
/// with the cause it had before the tier.
#[test]
fn classify_unit_places_the_outcome_tier() {
    let ok_c = ClangVerdict::Accepted;
    let rej_c = ClangVerdict::Rejected { detail: "error: no member".into() };
    let tier = VerifyVerdict::AcceptedByOutcome { cause: "mismatch:x".into() };
    let ev = |clang, frozen, round0_status| UnitEvidence {
        frozen,
        frozen_map_cause: None,
        edited: true,
        final_map_failed: false,
        round0_status,
        refusal_reasons: &[],
        clang,
        verify: Some(&tier),
    };
    assert_eq!(
        classify_unit(&ev(Some(&ok_c), false, "ok")),
        (UnitOutcome::VerifiedByOutcome, None)
    );
    assert_eq!(
        classify_unit(&ev(Some(&rej_c), false, "ok")),
        (UnitOutcome::Wrong, Some("verified_by_outcome:error: no member".into()))
    );
    assert_eq!(
        classify_unit(&ev(Some(&rej_c), true, "ok")).0,
        UnitOutcome::Wrong,
        "a wrong is wrong whatever else holds"
    );
    for (frozen, status) in [(true, "ok"), (false, "diagnosed")] {
        assert_eq!(
            classify_unit(&ev(Some(&ok_c), frozen, status)),
            (UnitOutcome::Indeterminate, Some("mismatch:x".into())),
            "frozen {frozen} status {status}"
        );
    }
    assert_eq!(
        classify_unit(&ev(None, false, "ok")),
        (UnitOutcome::Indeterminate, Some("clang_report".into()))
    );
    assert_eq!(UnitOutcome::VerifiedByOutcome.name(), "verified_by_outcome");
    let units = [
        UnitResult {
            observer: "a".into(),
            main: "a".into(),
            outcome: UnitOutcome::Verified,
            cause: None,
        },
        UnitResult {
            observer: "b".into(),
            main: "b".into(),
            outcome: UnitOutcome::VerifiedByOutcome,
            cause: None,
        },
    ];
    let t = tally_outcomes(&units).unwrap();
    assert_eq!((t.total, t.verified, t.verified_by_outcome, t.sum()), (2, 1, 1, 2));
}

/// The registry rows of the target tests: the fixture's whole corpus, with
/// a policy, and a child that inherits it.
const MINI_TARGETS: &str = "[mini-all]\ncorpus = \"mini\"\nfrom = \"legacy\"\nto = \"acme\"\n\
     owned = [\"src\"]\nreadonly = [\"src/dep\"]\ntier = \"manual\"\nstate = \"planned\"\n\
     policy = \"bench/policies/keep.policy\"\n\
     [mini-all.child]\nbase = \"mini-all\"\ntier = \"manual\"\nstate = \"planned\"\n";

fn target_fixture() -> MigrateFixture {
    setup_target_fixture(MigrateFixture::new(false))
}

fn setup_target_fixture(fx: MigrateFixture) -> MigrateFixture {
    fs::write(fx.stage.join("record-slip-args"), []).unwrap();
    fs::write(fx.stage.join("record-slip-cwds"), []).unwrap();
    fs::create_dir_all(fx.repo.join("bench/policies")).unwrap();
    fs::write(fx.repo.join("bench/policies/keep.policy"), "stay legacy::dep_anchor\n").unwrap();
    fs::write(fx.repo.join("bench/targets.toml"), MINI_TARGETS).unwrap();
    fx
}

fn target_options(fx: &MigrateFixture, target: &str) -> RunOptions {
    RunOptions {
        target: target.to_owned(),
        jobs: Some(1),
        slip: Some(fx.slip.clone()),
        history_dir: Some(PathBuf::from("curves")),
        ..RunOptions::default()
    }
}

/// H-1: `corpus target run` runs `corpus migrate`'s pipeline on a registry
/// row, passes its policy to `slip migrate run`, and records the run in the
/// target's own result file and history file (appended, in `--history-dir`),
/// never in the curve's.
#[test]
fn target_run_records_its_own_result_and_history_and_passes_the_policy() {
    let fx = target_fixture();
    let opts = RunOptions { no_tests: true, ..target_options(&fx, "mini-all.child") };
    let mut out = Vec::new();
    assert!(targets::run(&fx.repo, &opts, &fx.env(), &mut out).unwrap());
    let transcript = String::from_utf8_lossy(&out).into_owned();
    let line = transcript.lines().find(|l| l.starts_with("target=")).unwrap();
    assert!(line.starts_with("target=mini-all.child "), "{transcript}");
    for part in [" units=6 ", " verified=1 ", " wrong=0 ", " movers=40->37 ", " moved=92.5% "] {
        assert!(line.contains(part), "{part}: {line}");
    }

    let args = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    let migrate_args = args.lines().find(|l| l.starts_with("migrate ")).unwrap();
    let policy = fx.repo.join("bench/policies/keep.policy");
    assert!(migrate_args.contains(&format!(" --policy {}", policy.display())), "{args}");
    assert!(!migrate_args.contains("--residue-budget"), "{args}");
    assert!(!migrate_args.contains("--site-ladders") && !migrate_args.contains("--judge-rounds"));
    assert!(!line.contains("site_ladders=") && !line.contains("judge_rounds="));

    let result = targets::result_path(&fx.repo, "mini-all.child");
    let doc = json::parse(&fs::read(&result).unwrap()).unwrap();
    let Value::Object(fields) = &doc else { panic!("result is not an object") };
    assert_eq!(fields[0], ("target".to_owned(), Value::Str("mini-all.child".to_owned())));
    let totals = get_field(&doc, "totals").unwrap();
    assert_eq!(get_u64(totals, "total"), Some(6));
    assert_eq!(get_u64(totals, "verified"), Some(1));
    assert!(get_field(totals, "unjudged").is_none());
    assert!(get_field(totals, "unverified").is_none());
    assert!(get_field(&doc, "residue").is_none());
    let selection = get_field(&doc, "selection").unwrap();
    assert_eq!(
        get_field(selection, "policy").and_then(Value::as_str),
        Some("bench/policies/keep.policy")
    );
    assert!(get_field(selection, "database").is_none());

    let history = fx.repo.join("curves/mini-all.child.jsonl");
    let first = fs::read_to_string(&history).unwrap();
    assert_eq!(first.lines().count(), 1);
    assert!(first.starts_with("{\"target\":\"mini-all.child\","), "{first}");
    assert!(!history_path(&fx.repo, "mini").exists(), "the curve's history is not written");
    assert!(!result_path(&fx.repo, "mini", "legacy", "acme").exists());

    let mut out = Vec::new();
    assert!(targets::run(&fx.repo, &opts, &fx.env(), &mut out).unwrap());
    let both = fs::read_to_string(&history).unwrap();
    assert_eq!(both.lines().count(), 2);
    assert!(both.starts_with(&first), "the first line is kept as written");
    let points = parse_history_jsonl(&both).unwrap();
    assert_eq!(points[1].target.as_deref(), Some("mini-all.child"));
    assert_eq!((points[1].movers_round1, points[1].movers_final), (40, 37));
}

/// H-1: `--plan-only` stops after `slip migrate run`: no judge runs, and every
/// unit a judge would decide is `unjudged`; the others keep their outcome.
#[test]
fn target_run_plan_only_runs_no_judge() {
    let fx = target_fixture();
    let opts = RunOptions { plan_only: true, ..target_options(&fx, "mini-all") };
    let mut out = Vec::new();
    assert!(targets::run(&fx.repo, &opts, &fx.env(), &mut out).unwrap());
    let cwds = fs::read_to_string(fx.stage.join("slip-cwds")).unwrap();
    let commands: Vec<&str> = cwds.lines().map(|l| l.split('\t').next().unwrap()).collect();
    assert_eq!(commands, ["migrate"], "no parse, verify or toolchain probe");
    let doc = json::parse(&fs::read(targets::result_path(&fx.repo, "mini-all")).unwrap()).unwrap();
    let totals = get_field(&doc, "totals").unwrap();
    assert_eq!(get_u64(totals, "total"), Some(6));
    assert_eq!(get_u64(totals, "unjudged"), Some(4));
    assert_eq!(get_u64(totals, "refused"), Some(1));
    assert_eq!(get_u64(totals, "unchanged"), Some(1));
    assert_eq!(get_u64(totals, "verified"), Some(0));
    assert_eq!(get_field(&doc, "plan_only"), Some(&Value::Bool(true)));
    let history = fs::read_to_string(fx.repo.join("curves/mini-all.jsonl")).unwrap();
    let points = parse_history_jsonl(&history).unwrap();
    assert!(points[0].plan_only);
    assert_eq!(points[0].totals.unjudged, 4);
    let line = String::from_utf8_lossy(&out)
        .lines()
        .find(|l| l.starts_with("target="))
        .unwrap()
        .to_owned();
    assert!(
        line.contains(" unjudged=4 ") && line.ends_with(" plan_only=true closed_world=false"),
        "{line}"
    );
}

/// H-1: an unknown target names the list command.
#[test]
fn target_run_refuses_unknown_targets() {
    let fx = target_fixture();
    let mut out = Vec::new();
    let err = targets::run(&fx.repo, &target_options(&fx, "nobody"), &fx.env(), &mut out);
    assert!(matches!(&err, Err(Failure::Usage(m)) if m.contains("target list")), "{err:?}");
    assert!(!fx.stage.join("slip-args").exists(), "nothing ran");
}

/// The witness rows of `mini-all` (§6.6.2): `ok_fn` must move, `dep_anchor`
/// must stay.
const MINI_WITNESSES: &str = "[mini-witness]\nbase = \"mini-all\"\ntier = \"manual\"\nstate = \"planned\"\n\
     moved = [\"legacy::ok_fn\"]\nstayed = [\"legacy::dep_anchor\"]\n";

/// A unit id of 64 digits `c`.
fn unit_id(c: char) -> String {
    std::iter::repeat_n(c, 64).collect()
}

/// Stages `slip units --name <name>` to print `ids` as `--fields` lines, and the
/// summary's `sides` and `policy`, and the report's kept keys.
fn stage_asked(fx: &MigrateFixture, units: &[(&str, &[&str])], movers: &[&str], stayers: &[&str]) {
    let dir = fx.stage.join("units");
    fs::create_dir_all(&dir).unwrap();
    for (name, ids) in units {
        let mut text = String::new();
        for id in *ids {
            writeln!(text, "{id}\t{id}\tfunction\tdeclared\t-\t{name}\t-\t{name}()").unwrap();
        }
        fs::write(dir.join(name), text).unwrap();
    }
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    let strs = |v: &[&str]| Value::Array(v.iter().map(|x| Value::Str((*x).to_owned())).collect());
    *edit_field(&mut summary, "sides") =
        object(&[("movers", strs(movers)), ("stayers", strs(stayers))]);
    *edit_field(&mut summary, "policy") = json::parse(
        br#"[{"entry":"stay legacy::dep_anchor","form":"name","asked":"stay","units":1,"bound":["x"],"achieved":1,"held":[]},
             {"entry":"moves legacy::mover","form":"name","asked":"move","units":1,"bound":["y"],"achieved":0,
              "held":[{"unit":"y","name":"legacy::mover()","rule":"S6","arm":"pin"}]}]"#,
    )
    .unwrap();
    write_json(&path, &summary);
    let path = fx.stage.join("verify-report.json");
    let mut report = read_json(&path);
    *edit_field(&mut report, "agreement") = json::parse(
        br#"{"rules":1,"kept":[{"key":"k1","name":"legacy::dep_anchor()","held":2,"via":0,"unfit":0},
                              {"key":"k2","name":null,"held":0,"via":0,"unfit":0}]}"#,
    )
    .unwrap();
    write_json(&path, &report);
}

fn witness_fixture() -> MigrateFixture {
    let fx = target_fixture();
    fs::write(fx.repo.join("bench/targets.toml"), format!("{MINI_TARGETS}{MINI_WITNESSES}"))
        .unwrap();
    fx
}

fn target_line(out: &[u8]) -> String {
    String::from_utf8_lossy(out).lines().find(|l| l.starts_with("target=")).unwrap().to_owned()
}

/// R-1 (§6.6.2): the harness binds each witness through `slip units --name`
/// over the run's own plan and store, looks its units up in the run's sides,
/// and prints the policy entries asked / honoured, the witnesses ok / failed
/// and verify's kept keys held / via / held by none.
#[test]
fn target_run_checks_witnesses_and_prints_policy_and_kept() {
    let fx = witness_fixture();
    let (a, b) = (unit_id('a'), unit_id('b'));
    let (a, b) = (a.as_str(), b.as_str());
    stage_asked(&fx, &[("legacy::ok_fn", &[a]), ("legacy::dep_anchor", &[b])], &[a], &[b]);
    let mut out = Vec::new();
    let wopts = RunOptions { no_tests: true, ..target_options(&fx, "mini-witness") };
    assert!(targets::run(&fx.repo, &wopts, &fx.env(), &mut out).unwrap());
    let line = target_line(&out);
    for part in [" policy=2/1 ", " witnesses=2/0 ", " kept=1/0/1 ", " status=ok "] {
        assert!(line.contains(part), "{part}: {line}");
    }
    // One `slip units` per witness (the fixture's six observers are one batch), on the
    // run's plan and store, every observer selected.
    let args = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    let units: Vec<&str> = args.lines().filter(|l| l.starts_with("units ")).collect();
    assert_eq!(units.len(), 2, "{args}");
    for l in &units {
        assert!(l.contains(" --fields --name legacy::") && l.contains("/migrate-store "), "{l}");
        assert_eq!(l.matches(" --only ").count(), 6, "{l}");
    }
    let doc =
        json::parse(&fs::read(targets::result_path(&fx.repo, "mini-witness")).unwrap()).unwrap();
    let Some(Value::Array(w)) = get_field(&doc, "witnesses") else { panic!("{doc:?}") };
    assert_eq!(w.len(), 2);
    assert!(w.iter().all(|w| get_field(w, "ok") == Some(&Value::Bool(true))), "{w:?}");
    let kept = get_field(&doc, "kept").unwrap();
    assert_eq!((get_u64(kept, "keys"), get_u64(kept, "held_0")), (Some(2), Some(1)));
    assert!(matches!(get_field(&doc, "policy"), Some(Value::Array(p)) if p.len() == 2));
    let history = fs::read_to_string(fx.repo.join("curves/mini-witness.jsonl")).unwrap();
    for field in [
        "\"witnesses_ok\":2",
        "\"witnesses_failed\":0",
        "\"policy_honoured\":1",
        "\"kept_held_0\":1",
    ] {
        assert!(history.contains(field), "{field}: {history}");
    }
}

/// R-1 (§6.6.2): a witness whose unit ended on the other side fails the run
/// with status `vacuous`, never `wrong`, and names it.
#[test]
fn target_run_failed_witness_is_vacuous_not_wrong() {
    let fx = witness_fixture();
    let (a, b) = (unit_id('a'), unit_id('b'));
    let (a, b) = (a.as_str(), b.as_str());
    // `ok_fn`'s unit stayed.
    stage_asked(&fx, &[("legacy::ok_fn", &[a]), ("legacy::dep_anchor", &[b])], &[], &[a, b]);
    let mut out = Vec::new();
    let wopts = RunOptions { no_tests: true, ..target_options(&fx, "mini-witness") };
    assert!(!targets::run(&fx.repo, &wopts, &fx.env(), &mut out).unwrap());
    let text = String::from_utf8_lossy(&out).into_owned();
    assert!(
        text.contains("WITNESS FAILED: moved `legacy::ok_fn`: aaaaaaaaaaaaaaaa stayer"),
        "{text}"
    );
    let line = target_line(&out);
    for part in [" witnesses=1/1 ", " wrong=0 ", " status=vacuous "] {
        assert!(line.contains(part), "{part}: {line}");
    }
    let doc =
        json::parse(&fs::read(targets::result_path(&fx.repo, "mini-witness")).unwrap()).unwrap();
    assert_eq!(get_field(&doc, "status").and_then(Value::as_str), Some("vacuous"));
    assert_eq!(get_u64(get_field(&doc, "totals").unwrap(), "wrong"), Some(0));
}

/// R-1 (§6.6.2): a witness that binds no unit is an error naming it.
#[test]
fn target_run_witness_binding_nothing_is_an_error_naming_it() {
    let fx = witness_fixture();
    let a = unit_id('a');
    let a = a.as_str();
    stage_asked(&fx, &[("legacy::ok_fn", &[a])], &[a], &[]);
    let mut out = Vec::new();
    let err = targets::run(&fx.repo, &target_options(&fx, "mini-witness"), &fx.env(), &mut out);
    assert!(
        matches!(&err, Err(Failure::Error(m)) if m.contains("stayed `legacy::dep_anchor`") && !m.contains("ok_fn")),
        "{err:?}"
    );
}

/// Writes a codemodel-v2 file API reply into `reply`: `targets` are (id,
/// name, dependency ids, compiled sources).
fn write_file_api_reply(reply: &Path, targets: &[(&str, &str, &[&str], Vec<String>)]) {
    fs::create_dir_all(reply).unwrap();
    let s = |v: &str| Value::Str(v.to_owned());
    let write = |name: &str, v: &Value| write_json(&reply.join(name), v);
    let json_file = |name: &str| object(&[("jsonFile", s(name))]);
    write(
        "index-1.json",
        &object(&[("reply", object(&[("codemodel-v2", json_file("codemodel-v2.json"))]))]),
    );
    let mut listed = Vec::new();
    for (id, name, deps, sources) in targets {
        let file = format!("target-{name}.json");
        listed.push(object(&[("id", s(id)), ("jsonFile", s(&file))]));
        let deps = deps.iter().map(|d| object(&[("id", s(d))])).collect();
        let sources = sources
            .iter()
            .map(|p| object(&[("path", s(p)), ("compileGroupIndex", Value::Int(0))]))
            .collect();
        let artifacts = vec![object(&[("path", s(&format!("bin/{name}")))])];
        write(
            &file,
            &object(&[
                ("name", s(name)),
                ("dependencies", Value::Array(deps)),
                ("sources", Value::Array(sources)),
                ("artifacts", Value::Array(artifacts)),
            ]),
        );
    }
    let configuration = object(&[("targets", Value::Array(listed))]);
    write("codemodel-v2.json", &object(&[("configurations", Value::Array(vec![configuration]))]));
}

/// H-1, review round 1 F1: a target with `tests` runs on a filtered
/// compilation database. A stand-in cmake answers the file API query with
/// two tests' closures; the union, less the excluded unit, selects the
/// fixture's six units and not a seventh database entry outside the
/// closure. `slip migrate run` and `slip parse` both get that database
/// (`<work>/compile_commands.json`) as `--db`, and no `--only`.
#[test]
fn target_run_with_tests_passes_its_filtered_database_to_migrate_and_parse() {
    let fx = target_fixture();
    // A seventh entry the closure does not have.
    let unrelated = fx.layout.src.join("unrelated_tu.cpp");
    fs::write(&unrelated, "int unrelated() { return 0; }\n").unwrap();
    let Value::Array(mut entries) = read_json(&fx.layout.database()) else { panic!() };
    let fixture_entries = entries.clone();
    let mut extra = entries[0].clone();
    let Value::Object(fields) = &mut extra else { panic!() };
    for (k, v) in fields.iter_mut() {
        if k == "file" {
            *v = Value::Str(unrelated.display().to_string());
        }
    }
    entries.insert(1, extra);
    write_json(&fx.layout.database(), &Value::Array(entries));

    let unit = |name: &str| fx.layout.src.join(name).display().to_string();
    let reply = fx.stage.join("file-api-reply");
    write_file_api_reply(
        &reply,
        &[
            ("t1#", "T1", &["a#"], vec![unit("ok_tu.cpp")]),
            ("t2#", "T2", &["a#", "b#"], vec![unit("unchanged_tu.cpp")]),
            ("a#", "A", &[], vec![unit("refused_tu.cpp"), unit("clang_rejected_tu.cpp")]),
            (
                "b#",
                "B",
                &[],
                vec![unit("verify_rejected_tu.cpp"), unit("indeterminate_tu.cpp"), unit("gen.cpp")],
            ),
            ("x#", "Unrelated", &[], vec![unit("unrelated_tu.cpp")]),
        ],
    );
    let bin = fx.stage.join("cmake-bin");
    fs::create_dir_all(&bin).unwrap();
    let cmake = bin.join("cmake");
    common::write_executable(
        &cmake,
        format!(
            "#!/bin/sh\nset -eu\nmkdir -p .cmake/api/v1/reply\ncp {}/* .cmake/api/v1/reply/\n",
            reply.display()
        ),
    )
    .unwrap();
    let mut env = fx.env();
    let mut path = OsString::from(&bin);
    path.push(":");
    path.push(env.path.clone().unwrap_or_default());
    env.path = Some(path);

    fs::write(
        fx.repo.join("bench/targets.toml"),
        format!(
            "{MINI_TARGETS}[mini-tests]\nbase = \"mini-all\"\ntests = [\"T1\", \"T2\"]\n\
             tier = \"manual\"\nstate = \"planned\"\n\
             [[mini-tests.excluded]]\nunit = \"gen.cpp\"\nwhy = \"w\"\nuntil = \"u\"\n"
        ),
    )
    .unwrap();
    let opts = RunOptions { no_tests: true, keep: true, ..target_options(&fx, "mini-tests") };
    let mut out = Vec::new();
    let passed = targets::run(&fx.repo, &opts, &env, &mut out);
    let transcript = String::from_utf8_lossy(&out).into_owned();
    assert!(passed.is_ok(), "{passed:?}\n{transcript}");
    assert!(
        transcript.contains("closure: 4 target(s), 6 unit(s), 1 excluded, 0 without a database"),
        "{transcript}"
    );

    let args = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    let db_of = |command: &str| -> PathBuf {
        let line = args.lines().find(|l| l.starts_with(command)).unwrap();
        assert!(!line.contains("--only"), "{line}");
        let at = line.find(" --db ").unwrap() + " --db ".len();
        PathBuf::from(line[at..].split(' ').next().unwrap())
    };
    let db = db_of("migrate ");
    assert_eq!(db.file_name().unwrap(), "compile_commands.json");
    assert_ne!(db, fx.layout.database(), "{args}");
    assert_eq!(db_of("parse "), db, "{args}");
    assert_eq!(read_json(&db), Value::Array(fixture_entries), "the closure's entries, in order");

    let doc = read_json(&targets::result_path(&fx.repo, "mini-tests"));
    let selection = get_field(&doc, "selection").unwrap();
    assert_eq!(get_field(selection, "database").and_then(Value::as_str), Some("filtered"));
    assert!(
        get_field(selection, "only").and_then(Value::as_array).is_some_and(<[Value]>::is_empty)
    );
    let closure = get_field(&doc, "closure").unwrap();
    assert_eq!(get_field(closure, "missing"), Some(&Value::Array(Vec::new())));
}

/// H-1, review round 1 F1: a filtered database is checked as the corpus's
/// is before `slip` sees it.
#[test]
fn a_filtered_database_that_is_not_a_compilation_database_is_refused() {
    let fx = target_fixture();
    let registry = targets::load(&fx.repo).unwrap();
    let t = targets::find(&registry, "mini-all").unwrap();
    let mut opts = targets::migrate_options(&fx.repo, t, &target_options(&fx, "mini-all"));
    opts.database = migrate::Database::Filtered(b"[{\"file\": \"a.cpp\"}]".to_vec());
    let mut out = Vec::new();
    let err = migrate::run_recorded(
        &fx.repo,
        "mini",
        &opts,
        &fx.env(),
        &migrate::Record::Curve,
        &mut out,
    );
    assert!(
        matches!(&err, Err(Failure::Error(m)) if m.contains("entry 0: missing `directory`")),
        "{err:?}"
    );
    assert!(!fx.stage.join("slip-args").exists(), "slip did not run");
}

/// H-1, review round 1 F3: a parked target does not run; the refusal says
/// why and until what.
#[test]
fn target_run_refuses_a_parked_target() {
    let fx = target_fixture();
    fs::write(
        fx.repo.join("bench/targets.toml"),
        format!(
            "{MINI_TARGETS}[mini-all.parked]\nbase = \"mini-all\"\ntier = \"manual\"\n\
             state = \"parked\"\nwhy = \"no `only` directive\"\nuntil = \"it lands\"\n"
        ),
    )
    .unwrap();
    let mut out = Vec::new();
    let err = targets::run(&fx.repo, &target_options(&fx, "mini-all.parked"), &fx.env(), &mut out);
    assert!(
        matches!(&err, Err(Failure::Usage(m)) if m == "`mini-all.parked` is parked: no `only` directive (until it lands)"),
        "{err:?}"
    );
    assert!(!fx.stage.join("slip-args").exists(), "nothing ran");
}

/// H-2: the stand-ins of a tests run, in `<stage>/tests-bin`, first on the
/// returned environment's `PATH`.
/// - `cmake` answers the file API with T1 (`ok_tu`, `unchanged_tu`: units
///   verify accepts) and T2 (on A and B: refused, rejected and
///   indeterminate units, and the excluded `gen.cpp`);
/// - `make <T>` records its arguments and `MAKEFLAGS`, fails when the
///   sources have `break_<T>`, and otherwise installs the test binary;
/// - the test binary writes a gtest report of the lines of the sources'
///   `tests_<T>.txt` (`<name> passed|failed`), so a patch changes them;
/// - `time -v -o <file>` runs its command.
///
/// The corpus gets a fetch stamp, so the baseline is cached.
fn tests_fixture(fx: &MigrateFixture, final_patch: &str, registry_extra: &str) -> Env {
    let reply = fx.stage.join("file-api-reply");
    let s = |v: &[&str]| v.iter().map(|u| (*u).to_owned()).collect::<Vec<_>>();
    write_file_api_reply(
        &reply,
        &[
            ("t1#", "T1", &[], s(&["ok_tu.cpp", "unchanged_tu.cpp"])),
            ("t2#", "T2", &["a#", "b#"], Vec::new()),
            ("a#", "A", &[], s(&["refused_tu.cpp", "clang_rejected_tu.cpp"])),
            ("b#", "B", &[], s(&["verify_rejected_tu.cpp", "indeterminate_tu.cpp", "gen.cpp"])),
        ],
    );
    let bin = fx.stage.join("tests-bin");
    fs::create_dir_all(&bin).unwrap();
    let stage = fx.stage.display();
    let scripts = [
        (
            "cmake",
            format!(
                "#!/bin/sh\nset -eu\necho \"cmake $*\" >> {stage}/cmake-calls\n\
                 mkdir -p .cmake/api/v1/reply\ncp {}/* .cmake/api/v1/reply/\n\
                 printf '[]\\n' > compile_commands.json\n",
                reply.display()
            ),
        ),
        (
            "make",
            format!(
                "#!/bin/sh\nfor t; do :; done\n\
                 echo \"make $* MAKEFLAGS=${{MAKEFLAGS-}}\" >> {stage}/make-calls\n\
                 if [ -e ../src/break_$t ]; then echo \"make: *** [$t] Error 1\"; exit 2; fi\n\
                 if [ -e ../src/linkbreak_$t ]; then\n\
                   echo \"[ 50%] Linking CXX executable $t\"\n\
                   echo \"ld.lld: error: undefined symbol: moved_fn()\"\n\
                   echo \"make[2]: *** [dir/build.make:10: $t] Error 1\"\n\
                   exit 2\n\
                 fi\n\
                 mkdir -p bin\ncp {stage}/test-binary bin/$t\n"
            ),
        ),
        ("time", "#!/bin/sh\nshift 3\nexec \"$@\"\n".to_owned()),
    ];
    for (name, text) in &scripts {
        common::write_executable(&bin.join(name), text).unwrap();
    }
    common::write_executable(
        &fx.stage.join("test-binary"),
        "#!/bin/sh\nname=$(basename \"$0\")\nout=\"\"\nfor a; do case \"$a\" in \
         --gtest_output=json:*) out=\"${a#--gtest_output=json:}\" ;; esac; done\n\
         { printf '{\"tests\": 1, \"testsuites\": [{\"name\": \"S\", \"testsuite\": ['\n\
         sep=\"\"\nwhile read -r test result; do\n\
         if [ \"$result\" = skipped ]; then\n\
           printf '%s{\"name\": \"%s\", \"status\": \"RUN\", \"result\": \"SKIPPED\"}' \"$sep\" \"$test\"\n\
         else\n\
           extra=\"\"; [ \"$result\" = passed ] || extra=', \"failures\": [{\"failure\": \"x\"}]'\n\
           printf '%s{\"name\": \"%s\", \"status\": \"RUN\", \"result\": \"COMPLETED\"%s}' \"$sep\" \"$test\" \"$extra\"\n\
         fi\nsep=\", \"\n\
         done < \"$(dirname \"$0\")/../../src/tests_$name.txt\"\nprintf ']}]}\\n'; } > \"$out\"\n",
    )
    .unwrap();
    fs::write(fx.layout.src.join("tests_T1.txt"), "a passed\nb passed\n").unwrap();
    fs::write(fx.layout.src.join("tests_T2.txt"), "c passed\nd passed\n").unwrap();
    fs::write(fx.layout.dir.join("fetch.stamp"), "step fetch\ncommit c1\n").unwrap();
    fs::write(fx.stage.join("final.patch"), final_patch).unwrap();
    fs::write(
        fx.repo.join("bench/targets.toml"),
        format!(
            "{MINI_TARGETS}[mini-tests]\nbase = \"mini-all\"\ntests = [\"T1\", \"T2\"]\n\
             tier = \"manual\"\nstate = \"planned\"\n\
             [[mini-tests.excluded]]\nunit = \"gen.cpp\"\nwhy = \"w\"\nuntil = \"u\"\n\
             {registry_extra}"
        ),
    )
    .unwrap();
    let mut env = fx.env();
    let mut path = OsString::from(&bin);
    path.push(":");
    path.push(env.path.clone().unwrap_or_default());
    env.path = Some(path);
    env
}

/// T1's `b` fails and T2's `d` fails and `e` appears.
const TESTS_PATCH: &str = "--- tests_T1.txt\n+++ tests_T1.txt\n@@ -1,2 +1,2 @@\n a passed\n\
                           -b passed\n+b failed\n--- tests_T2.txt\n+++ tests_T2.txt\n\
                           @@ -1,2 +1,3 @@\n c passed\n-d passed\n+d failed\n+e passed\n";

fn tests_run(fx: &MigrateFixture, env: &Env, opts: &RunOptions) -> (Result<bool, Failure>, String) {
    let mut out = Vec::new();
    let r = targets::run(&fx.repo, opts, env, &mut out);
    (r, String::from_utf8_lossy(&out).into_owned())
}

/// §6.6.1 and §6.6.3, WP-420 R1 F1. An explicitly excluded LLVM
/// link-closure member with a valid compile command leaves the run open.
#[test]
fn wp420_llvm_test_target_reports_the_excluded_closure_member() {
    let edits = FixtureEdits::All { planted_wrong: false };
    let fx =
        setup_target_fixture(MigrateFixture::for_corpus("llvm", edits, "corpora", false, None));
    let env = tests_fixture(&fx, TESTS_PATCH, "");
    let registry = fx.repo.join("bench/targets.toml");
    let rows = fs::read_to_string(&registry).unwrap();
    fs::write(registry, rows.replacen("corpus = \"mini\"", "corpus = \"llvm\"", 1)).unwrap();

    let (r, transcript) = tests_run(&fx, &env, &target_options(&fx, "mini-tests"));
    assert!(matches!(r, Ok(false)), "{r:?}\n{transcript}");
    assert!(transcript.contains("6 unit(s), 1 excluded, 0 without a database entry"));
    assert!(
        transcript.lines().any(|line| line.starts_with("target=mini-tests ")
            && line.ends_with("closed_world=false excluded=gen.cpp (w)")),
        "{transcript}"
    );
    let doc = read_json(&targets::result_path(&fx.repo, "mini-tests"));
    let selection = get_field(&doc, "selection").unwrap();
    assert_eq!(get_field(selection, "closed_world"), Some(&Value::Bool(false)));
    let args = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    assert!(!args.contains("--closed-world"), "{args}");
}

fn tests_doc(fx: &MigrateFixture) -> Value {
    read_json(&fx.repo.join("bench/results/targets/mini-tests.tests.json"))
}

fn binary_doc<'a>(doc: &'a Value, name: &str) -> &'a Value {
    get_field(doc, "binaries")
        .and_then(Value::as_array)
        .and_then(|b| b.iter().find(|b| get_field(b, "name").and_then(Value::as_str) == Some(name)))
        .unwrap_or_else(|| panic!("no binary {name}"))
}

fn tests_of(b: &Value, list: &str) -> Vec<String> {
    get_field(b, list)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("no {list}"))
        .iter()
        .map(|d| get_field(d, "test").and_then(Value::as_str).unwrap().to_owned())
        .collect()
}

/// The side directories a run must reap on every way out.
fn assert_reaped(fx: &MigrateFixture) {
    let work = fx.repo.join("target/corpus-targets/mini-tests");
    for side in ["baseline", "migrated"] {
        for part in ["src", "build", "tmp"] {
            let p = work.join(side).join(part);
            assert!(!p.exists(), "{} is not reaped", p.display());
        }
    }
}

/// H-2 (`spec/harness.md` §6.6.3), the review attacks on the comparison:
/// a difference in a binary whose units verify all accepted (T1) is
/// `wrong`; a difference in T2, which has refused and rejected units, is
/// not; a declared one (`T2:S.d`) is `declared`; a test on the migrated
/// side only (`S.e`) differs. The binaries are built one after another with
/// `make -k --output-sync=target <T>` and no `-j` of the harness's own, and
/// both sides are reaped. A second run reuses the cached baseline and says
/// so (no baseline build); a corpus change (the fetched commit) or a tool
/// change (`make`'s bytes) is a new baseline.
#[test]
fn target_tests_compare_per_binary_and_reuse_a_baseline_only_under_its_key() {
    let fx = target_fixture();
    let env = tests_fixture(
        &fx,
        TESTS_PATCH,
        "[[mini-tests.expected_diff]]\ntest = \"T2:S.d\"\nwhy = \"T2\"\nuntil = \"u\"\n",
    );
    let opts = target_options(&fx, "mini-tests");
    let (r, transcript) = tests_run(&fx, &env, &opts);
    assert!(matches!(r, Ok(false)), "{r:?}\n{transcript}");
    assert!(
        transcript.contains("closure: 2 binaries (T1 T2), 4 target(s), 6 unit(s), 1 excluded"),
        "{transcript}"
    );
    assert!(transcript.contains("baseline: cached as"), "{transcript}");
    let doc = tests_doc(&fx);
    assert_eq!(get_field(&doc, "status").and_then(Value::as_str), Some("wrong"), "{transcript}");
    let source = |doc: &Value| {
        get_field(doc, "baseline")
            .and_then(|b| get_field(b, "source"))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    assert_eq!(source(&doc).as_deref(), Some("built"));
    let t1 = binary_doc(&doc, "T1");
    assert_eq!(get_field(t1, "status").and_then(Value::as_str), Some("wrong"));
    assert_eq!(tests_of(t1, "wrong"), ["S.b"]);
    let t2 = binary_doc(&doc, "T2");
    assert_eq!(get_field(t2, "status").and_then(Value::as_str), Some("differ"));
    assert_eq!(tests_of(t2, "declared"), ["S.d"]);
    assert_eq!(tests_of(t2, "differ"), ["S.e"]);
    assert_eq!(tests_of(t2, "wrong"), Vec::<String>::new());
    assert!(transcript.contains("wrong=1"), "the summary line counts the test: {transcript}");
    let calls = fs::read_to_string(fx.stage.join("make-calls")).unwrap();
    let lines: Vec<&str> = calls.lines().collect();
    assert_eq!(lines.len(), 4, "{calls}");
    for (line, t) in lines.iter().zip(["T1", "T2", "T1", "T2"]) {
        let (args, flags) = line.split_once(" MAKEFLAGS=").unwrap();
        assert_eq!(args, format!("make -k --output-sync=target {t}"));
        assert!(
            flags.split_whitespace().all(|f| f.starts_with("--jobserver-auth=")),
            "MAKEFLAGS is the caller's jobserver and nothing else: no -j of the harness's own: \
             {flags}"
        );
    }
    assert_reaped(&fx);
    let history = fs::read_to_string(fx.repo.join("curves/mini-tests.jsonl")).unwrap();
    assert_eq!(history.lines().count(), 1, "one history line per run");
    assert!(history.contains("\"tests\""), "{history}");

    // The same corpus and tools: the baseline is reused, not rebuilt.
    fs::remove_file(fx.stage.join("make-calls")).unwrap();
    let (r, transcript) = tests_run(&fx, &env, &opts);
    assert!(matches!(r, Ok(false)), "{r:?}\n{transcript}");
    assert!(transcript.contains("baseline: reused"), "{transcript}");
    let doc = tests_doc(&fx);
    assert_eq!(source(&doc).as_deref(), Some("cached"));
    assert_eq!(get_field(&doc, "status").and_then(Value::as_str), Some("wrong"));
    let calls = fs::read_to_string(fx.stage.join("make-calls")).unwrap();
    assert_eq!(calls.lines().count(), 2, "only the migrated side builds: {calls}");
    assert_reaped(&fx);

    // A corpus change: not reused.
    fs::write(fx.layout.dir.join("fetch.stamp"), "step fetch\ncommit c2\n").unwrap();
    let (_, transcript) = tests_run(&fx, &env, &opts);
    assert!(!transcript.contains("baseline: reused"), "{transcript}");
    assert!(transcript.contains("baseline: cached as"), "{transcript}");
    // A toolchain change (another `make`): not reused.
    let make = fx.stage.join("tests-bin/make");
    let text = fs::read_to_string(&make).unwrap();
    common::write_executable(&make, format!("{text}# another make\n")).unwrap();
    let (_, transcript) = tests_run(&fx, &env, &opts);
    assert!(!transcript.contains("baseline: reused"), "{transcript}");
    // `--fresh-baseline` rebuilds whatever the cache holds.
    let fresh = RunOptions { fresh_baseline: true, ..opts.clone() };
    let (_, transcript) = tests_run(&fx, &env, &fresh);
    assert!(transcript.contains("baseline: --fresh-baseline: not reused"), "{transcript}");
}

/// H-2, review attacks: a migrated binary that fails to build is never
/// `same` (every test differs) and never `wrong`; a migration that edits a
/// read-only source (`src/dep`) fails the run, though every test kept its
/// outcome.
#[test]
fn target_tests_a_failed_build_differs_and_a_read_only_edit_fails() {
    let fx = target_fixture();
    let patch = "--- break_T1\n+++ break_T1\n@@ -0,0 +1 @@\n+x\n";
    let env = tests_fixture(&fx, patch, "");
    let opts = target_options(&fx, "mini-tests");
    let (r, transcript) = tests_run(&fx, &env, &opts);
    assert!(matches!(r, Ok(false)), "{r:?}\n{transcript}");
    let doc = tests_doc(&fx);
    assert_eq!(get_field(&doc, "status").and_then(Value::as_str), Some("differ"), "{transcript}");
    let t1 = binary_doc(&doc, "T1");
    assert_eq!(get_field(t1, "status").and_then(Value::as_str), Some("build_failed"));
    assert_eq!(tests_of(t1, "differ"), ["S.a", "S.b"]);
    assert_eq!(tests_of(t1, "wrong"), Vec::<String>::new());
    assert_eq!(get_field(binary_doc(&doc, "T2"), "status").and_then(Value::as_str), Some("same"));
    assert_reaped(&fx);

    let patch = "--- dep/keep.h\n+++ dep/keep.h\n@@ -1,2 +1,3 @@\n #pragma once\n \
                 namespace legacy { int dep_anchor(); }\n+// edited\n";
    fs::write(fx.stage.join("final.patch"), patch).unwrap();
    let (r, transcript) = tests_run(&fx, &env, &opts);
    assert!(matches!(r, Ok(false)), "{r:?}\n{transcript}");
    let doc = tests_doc(&fx);
    assert_eq!(
        get_field(&doc, "status").and_then(Value::as_str),
        Some("readonly_edited"),
        "{transcript}"
    );
    assert_eq!(
        get_field(&doc, "readonly").and_then(|r| get_field(r, "changed")),
        Some(&Value::Array(vec![Value::Str("src/dep/keep.h".to_owned())]))
    );
    assert_reaped(&fx);
}

/// H-2, review attack: a run that ends in an error (a companion patch that
/// does not apply) reaps both sides and still appends its history line,
/// with the error.
#[test]
fn target_tests_reap_and_record_on_an_error() {
    let fx = target_fixture();
    fs::create_dir_all(fx.repo.join("bench/patches")).unwrap();
    fs::write(
        fx.repo.join("bench/patches/bad.patch"),
        "--- nothing.txt\n+++ nothing.txt\n@@ -1 +1 @@\n-a\n+b\n",
    )
    .unwrap();
    let env = tests_fixture(
        &fx,
        TESTS_PATCH,
        "[[mini-tests.patch]]\npath = \"bench/patches/bad.patch\"\nwhy = \"w\"\nuntil = \"u\"\n",
    );
    let (r, transcript) = tests_run(&fx, &env, &target_options(&fx, "mini-tests"));
    assert!(matches!(&r, Err(Failure::Error(m)) if m.contains("bad.patch")), "{r:?}\n{transcript}");
    assert_reaped(&fx);
    let history = fs::read_to_string(fx.repo.join("curves/mini-tests.jsonl")).unwrap();
    assert_eq!(history.lines().count(), 1, "{history}");
    assert!(
        history.contains("\"status\":\"error\"") || history.contains("\"status\": \"error\""),
        "{history}"
    );
}

/// H-2: `target sweep` runs every target of a tier that is not parked, in
/// the registry's order, and says how each ended.
#[test]
fn target_sweep_runs_a_tier_but_its_parked_targets() {
    let fx = target_fixture();
    fs::write(
        fx.repo.join("bench/targets.toml"),
        format!(
            "{MINI_TARGETS}[mini-all.parked]\nbase = \"mini-all\"\ntier = \"manual\"\n\
             state = \"parked\"\nwhy = \"w\"\nuntil = \"u\"\n\
             [mini-all.daily]\nbase = \"mini-all\"\ntier = \"daily\"\nstate = \"planned\"\n"
        ),
    )
    .unwrap();
    let opts = RunOptions { target: String::new(), ..target_options(&fx, "") };
    let mut out = Vec::new();
    let r = targets::sweep(&fx.repo, "manual", &opts, &fx.env(), &mut out);
    let transcript = String::from_utf8_lossy(&out).into_owned();
    assert!(r.is_ok(), "{r:?}\n{transcript}");
    assert!(
        transcript.contains("sweep manual: 2 target(s), 1 parked target(s) not run"),
        "{transcript}"
    );
    assert!(transcript.contains("sweep manual: target mini-all\n"), "{transcript}");
    assert!(transcript.contains("sweep manual: target mini-all.child\n"), "{transcript}");
    assert!(!transcript.contains("target mini-all.daily"), "{transcript}");
    assert!(transcript.contains("  mini-all: "), "{transcript}");
    assert!(targets::result_path(&fx.repo, "mini-all.child").is_file());
    assert!(!targets::result_path(&fx.repo, "mini-all.parked").exists());
}

/// H-2: a unit the plan froze that the registry's `frozen` does not name
/// fails the run, though every test kept its outcome; declared, it passes.
#[test]
fn target_tests_an_unlisted_frozen_unit_fails_the_run() {
    let fx = target_fixture();
    let summary_file = fx.stage.join("summary.json");
    let mut summary = read_json(&summary_file);
    let Value::Array(units) = edit_field(&mut summary, "units") else { unreachable!() };
    let refused = units
        .iter_mut()
        .find(|u| {
            get_field(u, "main_path")
                .and_then(Value::as_str)
                .is_some_and(|p| p.ends_with("/refused_tu.cpp"))
        })
        .unwrap();
    *edit_field(refused, "frozen") = Value::Bool(true);
    write_json(&summary_file, &summary);
    // A patch that changes no test's outcome.
    let patch = "--- notes.txt\n+++ notes.txt\n@@ -0,0 +1 @@\n+x\n";
    let env = tests_fixture(&fx, patch, "");
    let opts = target_options(&fx, "mini-tests");
    let (r, transcript) = tests_run(&fx, &env, &opts);
    let doc = tests_doc(&fx);
    let frozen = get_field(&doc, "frozen").and_then(|f| get_field(f, "unlisted")).cloned();
    assert_eq!(
        frozen,
        Some(Value::Array(vec![Value::Str("refused_tu.cpp".to_owned())])),
        "{transcript}"
    );
    assert_eq!(get_field(&doc, "status").and_then(Value::as_str), Some("same"), "{transcript}");
    assert!(matches!(r, Ok(false)), "{r:?}\n{transcript}");

    let registry = fs::read_to_string(fx.repo.join("bench/targets.toml")).unwrap();
    fs::write(
        fx.repo.join("bench/targets.toml"),
        format!("{registry}[[mini-tests.frozen]]\nunit = \"refused_tu.cpp\"\nwhy = \"w\"\nuntil = \"u\"\n"),
    )
    .unwrap();
    let (r, transcript) = tests_run(&fx, &env, &opts);
    let doc = tests_doc(&fx);
    let frozen = get_field(&doc, "frozen").and_then(|f| get_field(f, "unlisted")).cloned();
    assert_eq!(frozen, Some(Value::Array(Vec::new())), "{transcript}");
    assert!(matches!(r, Ok(true)), "{r:?}\n{transcript}");
}

/// R-1 review (§6.6.2): a target whose fold failed checks no witness, and says
/// so: the line prints `witnesses=-` and the history line has no witness
/// counts, never `0/0`.
#[test]
fn target_run_fold_error_checks_no_witness_and_prints_dash() {
    let fx = witness_fixture();
    stage_asked(&fx, &[], &[], &[]);
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    *edit_field(&mut summary, "stop_reason") = Value::Str("fold_error".into());
    *edit_field(&mut summary, "overlay") = Value::Null;
    *edit_field(&mut summary, "sides") = Value::Null;
    *edit_field(&mut summary, "policy") = Value::Null;
    let Value::Array(units) = edit_field(&mut summary, "units") else { unreachable!() };
    for unit in units {
        *edit_field(unit, "edited") = Value::Bool(false);
        let reasons = Value::Array(vec![Value::Str("to_not_namespace".into())]);
        *edit_field(unit, "refusal_reasons") = reasons.clone();
        *edit_field(unit, "final_refusal_reasons") = reasons;
    }
    write_json(&path, &summary);
    fs::write(fx.stage.join("migrate-exit"), "1").unwrap();
    let mut out = Vec::new();
    let wopts = RunOptions { no_tests: true, ..target_options(&fx, "mini-witness") };
    assert!(!targets::run(&fx.repo, &wopts, &fx.env(), &mut out).unwrap());
    let line = target_line(&out);
    for part in [" witnesses=- ", " policy=- ", " status=error "] {
        assert!(line.contains(part), "{part}: {line}");
    }
    let args = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    assert!(!args.lines().any(|l| l.starts_with("units ")), "{args}");
    let history = fs::read_to_string(fx.repo.join("curves/mini-witness.jsonl")).unwrap();
    assert!(!history.contains("witnesses_"), "{history}");
}

/// H-2 review round 1 F1: the baseline side is configured with the corpus
/// row's cmake arguments as they are now (`bench/corpora.toml`), so the cache
/// key holds those arguments, not the corpus's `configure.stamp` (written by
/// the last `corpus configure`): a row change without a reconfigure is a new
/// key, never a cached baseline built with the old arguments.
#[test]
fn target_tests_a_row_configure_change_is_a_new_baseline() {
    let fx = target_fixture();
    let env = tests_fixture(&fx, TESTS_PATCH, "");
    let opts = target_options(&fx, "mini-tests");
    let (_, transcript) = tests_run(&fx, &env, &opts);
    assert!(transcript.contains("baseline: cached as"), "{transcript}");

    let toml = fx.repo.join("bench/corpora.toml");
    let text = fs::read_to_string(&toml).unwrap();
    assert!(text.contains("configure = []"), "{text}");
    fs::write(&toml, text.replacen("configure = []", "configure = [\"-DPROBE_ROW_CHANGE=ON\"]", 1))
        .unwrap();
    fs::remove_file(fx.stage.join("cmake-calls")).unwrap();
    let (_, transcript) = tests_run(&fx, &env, &opts);
    let calls = fs::read_to_string(fx.stage.join("cmake-calls")).unwrap();
    assert!(calls.contains("-DPROBE_ROW_CHANGE=ON"), "the migrated side has the new args: {calls}");
    assert!(
        !transcript.contains("baseline: reused"),
        "a baseline configured without -DPROBE_ROW_CHANGE=ON was reused against a migrated side \
         configured with it:\n{transcript}\ncmake calls:\n{calls}"
    );
}

/// H-2 review round 1 F3, `spec/harness.md` §6.6.3: "the run appends one history line ... also when
/// it ends in an error". An error on the baseline side (here a baseline
/// report that is not JSON) after the migration ran returns before the
/// deferred history line is written.
#[test]
fn target_tests_a_baseline_error_still_appends_the_history_line() {
    let fx = target_fixture();
    let env = tests_fixture(&fx, TESTS_PATCH, "");
    common::write_executable(
        &fx.stage.join("test-binary"),
        "#!/bin/sh\nfor a; do case \"$a\" in --gtest_output=json:*) out=\"${a#--gtest_output=json:}\" ;; \
         esac; done\nprintf 'not json' > \"$out\"\n",
    )
    .unwrap();
    let (r, transcript) = tests_run(&fx, &env, &target_options(&fx, "mini-tests"));
    assert!(matches!(&r, Err(Failure::Error(_))), "{r:?}\n{transcript}");
    assert!(fx.stage.join("slip-args").exists(), "the migration ran:\n{transcript}");
    assert_reaped(&fx);
    let history = fs::read_to_string(fx.repo.join("curves/mini-tests.jsonl")).unwrap_or_default();
    assert_eq!(
        history.lines().count(),
        1,
        "no history line for a run whose migration ran and whose baseline errored: {r:?}\n{transcript}"
    );
}

/// H-2 review round 1 F2: a companion patch that applies: it runs after the read-only check (so it
/// may edit a read-only file, `src/dep/keep.h`), and the migrated binaries
/// are built from the tree it leaves (T1's `b` passes again).
#[test]
fn target_tests_a_companion_patch_applies_after_the_read_only_check() {
    let fx = target_fixture();
    fs::create_dir_all(fx.repo.join("bench/patches")).unwrap();
    fs::write(
        fx.repo.join("bench/patches/fix.patch"),
        "--- tests_T1.txt\n+++ tests_T1.txt\n@@ -1,2 +1,2 @@\n a passed\n-b failed\n+b passed\n\
         --- dep/keep.h\n+++ dep/keep.h\n@@ -1,2 +1,3 @@\n #pragma once\n \
         namespace legacy { int dep_anchor(); }\n+// companion\n",
    )
    .unwrap();
    let env = tests_fixture(
        &fx,
        TESTS_PATCH,
        "[[mini-tests.patch]]\npath = \"bench/patches/fix.patch\"\nwhy = \"w\"\nuntil = \"u\"\n",
    );
    let (r, transcript) = tests_run(&fx, &env, &target_options(&fx, "mini-tests"));
    assert!(r.is_ok(), "{r:?}\n{transcript}");
    let doc = tests_doc(&fx);
    assert_eq!(
        get_field(&doc, "readonly").and_then(|r| get_field(r, "changed")),
        Some(&Value::Array(Vec::new())),
        "{transcript}"
    );
    assert_eq!(
        get_field(binary_doc(&doc, "T1"), "status").and_then(Value::as_str),
        Some("same"),
        "{transcript}"
    );
    assert_reaped(&fx);
}

/// F6: `bench/results/targets/<t>.json` carries `summary.json`'s `assumptions`
/// record with relative paths even when `--keep` is off.
#[test]
fn wp449_corpus_result_carries_assumptions_record() {
    let fx = MigrateFixture::new(false);
    let summary_path = fx.stage.join("summary.json");
    let mut summary = read_json(&summary_path);
    let abs_header = fx.layout.src.join("include/h.h").display().to_string();
    let assumptions = json::parse(
        format!(
            r##"{{
              "a5": {{
                "requested": true,
                "enabled": true,
                "allowed": ["UINT64_MAX"],
                "refused": [{{"name": "BAD", "observer": "{}", "reason": "non-neutral: -DBAD"}}],
                "unknown_dependencies": 0
              }},
              "a6": {{
                "requested": true,
                "enabled": true,
                "macro_neutrality": [],
                "closed": [{{"file": "{}", "condition_text": "#ifdef X", "kind": "explicit"}}],
                "refused": [],
                "waived_arms": 1,
                "closed_cuts": 2,
                "refused_cuts": 0,
                "incomplete_cuts": 0
              }}
            }}"##,
            "0".repeat(64),
            abs_header
        )
        .as_bytes(),
    )
    .unwrap();
    if let Value::Object(fields) = &mut summary {
        fields.retain(|(k, _)| k != "assumptions");
        fields.push(("assumptions".to_owned(), assumptions));
    }
    fs::write(&summary_path, json::write_pretty(&summary).unwrap()).unwrap();

    let mut out = Vec::new();
    assert!(migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap());
    let result = fixture_result(&fx);
    let got = get_field(&result, "assumptions").expect("assumptions in result JSON");
    let a5 = get_field(got, "a5").expect("assumptions.a5");
    assert_eq!(
        get_field(a5, "allowed"),
        Some(&Value::Array(vec![Value::Str("UINT64_MAX".into())]))
    );
    let a6 = get_field(got, "a6").expect("assumptions.a6");
    let closed = get_field(a6, "closed").and_then(Value::as_array).unwrap();
    assert_eq!(get_field(&closed[0], "file").and_then(Value::as_str), Some("include/h.h"));
}

fn set_fixture_moved_above_90(fx: &MigrateFixture) {
    let summary_path = fx.stage.join("summary.json");
    let text = fs::read_to_string(&summary_path).unwrap();
    let updated = text
        .replace("\"movers\": 37", "\"movers\": 95")
        .replace("\"moved_pct\": 88.1", "\"moved_pct\": 95.0");
    assert_ne!(updated, text, "expected movers=37 in fixture summary");
    fs::write(summary_path, updated).unwrap();
}

/// Runs `targets::run` through `target_tests::run_slice` (no `--no-tests`) on
/// a test-less target:
/// - With >90% moved and a clean build/link, `met=true` is recorded in both the
///   real result file and the history line.
/// - With an empty patch (nothing migrated), the judge reports
///   `build=not_built link=not_built met=false` and keeps `migrated.passed`.
#[test]
fn judge_run_slice_reports_met_and_not_built_through_real_result_file() {
    let fx = target_fixture();
    set_fixture_moved_above_90(&fx);
    let benign_patch =
        "--- tests_T1.txt\n+++ tests_T1.txt\n@@ -1,2 +1,2 @@\n a passed\n-b passed\n+b passed\n";
    let env = tests_fixture(&fx, benign_patch, "");
    let opts = target_options(&fx, "mini-all.child");

    let (r, transcript) = tests_run(&fx, &env, &opts);
    assert!(matches!(r, Ok(true)), "{r:?}\n{transcript}");
    let doc = read_json(&targets::result_path(&fx.repo, "mini-all.child"));
    assert_eq!(get_field(&doc, "met"), Some(&Value::Bool(true)), "{doc:?}");
    let judge = get_field(&doc, "judge").unwrap();
    assert_eq!(get_field(judge, "build").and_then(Value::as_str), Some("ok"));
    assert_eq!(get_field(judge, "link").and_then(Value::as_str), Some("ok"));
    assert_eq!(get_field(judge, "met"), Some(&Value::Bool(true)));
    assert!(
        transcript.lines().any(|l| l.starts_with("target=mini-all.child ")
            && l.contains("build=ok link=ok tests=- met=true")),
        "{transcript}"
    );
    let history = fs::read_to_string(fx.repo.join("curves/mini-all.child.jsonl")).unwrap();
    let last: Value = json::parse(history.lines().last().unwrap().as_bytes()).unwrap();
    assert_eq!(get_field(&last, "met"), Some(&Value::Bool(true)));

    // Empty patch: nothing migrated -> nothing built (`not_built`), keeping migrated.passed.
    fs::write(fx.stage.join("final.patch"), "").unwrap();
    let (r, transcript) = tests_run(&fx, &env, &opts);
    assert!(
        matches!(r, Ok(true)),
        "nothing built must preserve migrated.passed: {r:?}\n{transcript}"
    );
    let doc = read_json(&targets::result_path(&fx.repo, "mini-all.child"));
    assert_eq!(get_field(&doc, "met"), Some(&Value::Bool(false)), "{doc:?}");
    let judge = get_field(&doc, "judge").unwrap();
    assert_eq!(get_field(judge, "build").and_then(Value::as_str), Some("not_built"));
    assert_eq!(get_field(judge, "link").and_then(Value::as_str), Some("not_built"));
    assert_eq!(get_field(judge, "build_errors"), Some(&Value::Array(Vec::new())));
    assert!(
        transcript.lines().any(|l| l.starts_with("target=mini-all.child ")
            && l.contains("build=not_built link=not_built tests=- met=false")),
        "{transcript}"
    );
}

/// Runs `targets::run` through `target_tests::run`:
/// - `met=true` from the real history point when >90% moved, build/link ok, and tests clean.
/// - Skipped tests are excluded from `tests=<pass>/<pass+fail>` and printed as `skipped=<n>`.
/// - The baseline cache key includes the pinned `kiln` commit and invalidates when it moves.
#[test]
fn judge_target_tests_reports_met_skipped_format_and_kiln_pin_cache_key() {
    let fx = target_fixture();
    set_fixture_moved_above_90(&fx);
    // Give `fx.repo/kiln` a real git HEAD so `git_kiln_pin` returns a concrete SHA.
    let kiln_dir = fx.repo.join("kiln");
    fs::create_dir_all(&kiln_dir).unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(&kiln_dir)
            .env("GIT_AUTHOR_NAME", "test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    git(&["init"]);
    git(&["commit", "--allow-empty", "-m", "pin1"]);
    let pin1 = git(&["rev-parse", "HEAD"]);

    let benign_patch =
        "--- tests_T1.txt\n+++ tests_T1.txt\n@@ -1,2 +1,2 @@\n a passed\n-b skipped\n+b skipped\n";
    let env = tests_fixture(&fx, benign_patch, "");
    fs::write(fx.layout.src.join("tests_T1.txt"), "a passed\nb skipped\n").unwrap();
    let opts = target_options(&fx, "mini-tests");

    let (r, transcript) = tests_run(&fx, &env, &opts);
    assert!(matches!(r, Ok(true)), "{r:?}\n{transcript}");
    let doc = read_json(&targets::result_path(&fx.repo, "mini-tests"));
    assert_eq!(get_field(&doc, "met"), Some(&Value::Bool(true)), "{doc:?}");
    let judge = get_field(&doc, "judge").unwrap();
    assert_eq!(get_field(judge, "build").and_then(Value::as_str), Some("ok"));
    assert_eq!(get_field(judge, "link").and_then(Value::as_str), Some("ok"));
    assert_eq!(get_field(judge, "tests_passed").and_then(Value::as_u64), Some(3));
    assert_eq!(get_field(judge, "tests_total").and_then(Value::as_u64), Some(3));
    assert_eq!(get_field(judge, "tests_skipped").and_then(Value::as_u64), Some(1));
    assert_eq!(get_field(judge, "met"), Some(&Value::Bool(true)));
    assert!(
        transcript.lines().any(|l| l.starts_with("target=mini-tests ")
            && l.contains("build=ok link=ok tests=3/3 skipped=1 met=true tests_status=same")),
        "{transcript}"
    );
    let tdoc = tests_doc(&fx);
    let cache_key_id = get_field(&tdoc, "baseline")
        .and_then(|b| get_field(b, "cache"))
        .and_then(Value::as_str)
        .unwrap();
    let key_file = fx.repo.join("target/baseline/mini").join(cache_key_id).join("key.txt");
    let key_text = fs::read_to_string(&key_file).unwrap();
    assert!(key_text.contains(&format!("kiln {pin1}\n")), "{key_text}");

    // Second run at same kiln pin reuses baseline; advancing kiln pin invalidates it.
    let (r2, t2) = tests_run(&fx, &env, &opts);
    assert!(matches!(r2, Ok(true)), "{r2:?}\n{t2}");
    assert!(t2.contains("baseline: reused"), "{t2}");

    git(&["commit", "--allow-empty", "-m", "pin2"]);
    let pin2 = git(&["rev-parse", "HEAD"]);
    assert_ne!(pin1, pin2);
    let (r3, t3) = tests_run(&fx, &env, &opts);
    assert!(matches!(r3, Ok(true)), "{r3:?}\n{t3}");
    assert!(!t3.contains("baseline: reused"), "kiln pin change must bust baseline cache:\n{t3}");
}

/// Kills M4: `judge.new_failures` records tests that fail after migration while
/// `judge.lost` records tests missing from the migrated run.
#[test]
fn judge_target_tests_separates_new_failures_from_lost_tests() {
    let fx = target_fixture();
    let diff_patch = "\
--- tests_T1.txt
+++ tests_T1.txt
@@ -1,2 +1,2 @@
 a passed
-b passed
+b failed
--- tests_T2.txt
+++ tests_T2.txt
@@ -1,2 +1,1 @@
 c passed
-d passed
";
    let env = tests_fixture(&fx, diff_patch, "");
    let (r, transcript) = tests_run(&fx, &env, &target_options(&fx, "mini-tests"));
    assert!(matches!(r, Ok(false)), "{r:?}\n{transcript}");
    let doc = read_json(&targets::result_path(&fx.repo, "mini-tests"));
    let judge = get_field(&doc, "judge").unwrap();
    assert_eq!(
        get_field(judge, "new_failures"),
        Some(&Value::Array(vec![Value::Str("T1:S.b".to_owned())])),
        "{judge:?}"
    );
    assert_eq!(
        get_field(judge, "lost"),
        Some(&Value::Array(vec![Value::Str("T2:S.d".to_owned())])),
        "{judge:?}"
    );
    assert_eq!(get_field(judge, "tests_passed").and_then(Value::as_u64), Some(2));
    assert_eq!(get_field(judge, "tests_total").and_then(Value::as_u64), Some(3));
}

/// F8: a test-less slice whose migrated build fails must fail the run
/// (`Ok(false)`), record `build=fail`/`link=fail`/`met=false` in the result
/// file and history line, and never exit passing.
#[test]
fn judge_run_slice_build_failure_fails_the_run() {
    let fx = target_fixture();
    set_fixture_moved_above_90(&fx);
    let breaking_patch = "\
--- /dev/null
+++ break_T1
@@ -0,0 +1 @@
+fail
";
    let env = tests_fixture(&fx, breaking_patch, "");
    let opts = target_options(&fx, "mini-all.child");

    let (r, transcript) = tests_run(&fx, &env, &opts);
    assert!(
        matches!(r, Ok(false)),
        "a slice whose migrated build fails must fail the run: {r:?}\n{transcript}"
    );
    let doc = read_json(&targets::result_path(&fx.repo, "mini-all.child"));
    assert_eq!(get_field(&doc, "met"), Some(&Value::Bool(false)), "{doc:?}");
    let judge = get_field(&doc, "judge").unwrap();
    assert_eq!(get_field(judge, "build").and_then(Value::as_str), Some("fail"), "{judge:?}");
    assert_eq!(get_field(judge, "link").and_then(Value::as_str), Some("fail"), "{judge:?}");
    assert_eq!(get_field(judge, "met"), Some(&Value::Bool(false)), "{judge:?}");
    assert!(
        transcript.lines().any(|l| l.starts_with("target=mini-all.child ")
            && l.contains("build=fail link=fail tests=- met=false")),
        "{transcript}"
    );
}

/// F9: a test-less slice whose migrated build compiles cleanly but fails at
/// link (`build=ok link=fail`) must fail the run (`Ok(false)`), record the
/// undefined symbol, and never exit passing.
#[test]
fn judge_run_slice_link_only_failure_fails_the_run() {
    let fx = target_fixture();
    set_fixture_moved_above_90(&fx);
    let link_breaking_patch = "\
--- /dev/null
+++ linkbreak_T1
@@ -0,0 +1 @@
+linkfail
";
    let env = tests_fixture(&fx, link_breaking_patch, "");
    let opts = target_options(&fx, "mini-all.child");

    let (r, transcript) = tests_run(&fx, &env, &opts);
    assert!(
        matches!(r, Ok(false)),
        "a slice whose migrated link fails must fail the run: {r:?}\n{transcript}"
    );
    let doc = read_json(&targets::result_path(&fx.repo, "mini-all.child"));
    assert_eq!(get_field(&doc, "met"), Some(&Value::Bool(false)), "{doc:?}");
    let judge = get_field(&doc, "judge").unwrap();
    assert_eq!(get_field(judge, "build").and_then(Value::as_str), Some("ok"), "{judge:?}");
    assert_eq!(get_field(judge, "link").and_then(Value::as_str), Some("fail"), "{judge:?}");
    assert_eq!(get_field(judge, "met"), Some(&Value::Bool(false)), "{judge:?}");
    assert_eq!(
        get_field(judge, "undefined_symbols"),
        Some(&Value::Array(vec![Value::Str("moved_fn()".to_owned())])),
        "{judge:?}"
    );
    assert!(
        transcript.lines().any(|l| l.starts_with("target=mini-all.child ")
            && l.contains("build=ok link=fail tests=- met=false")),
        "{transcript}"
    );
}

/// An extra `closure_targets` entry adds its link closure to the migration
/// database, is built in both baseline and migrated sides (without running
/// tests), and survives a cached baseline round-trip.
#[test]
fn target_run_with_closure_targets_migrates_builds_and_caches_extra_target() {
    let fx = target_fixture();
    set_fixture_moved_above_90(&fx);
    let extra_reg = "\n[mini-extra]\nbase = \"mini-all\"\ntests = [\"T1\"]\n\
                     closure_targets = [\"A\", \"B\"]\ntier = \"manual\"\nstate = \"planned\"\n\
                     [[mini-extra.excluded]]\nunit = \"gen.cpp\"\nwhy = \"w\"\nuntil = \"u\"\n";
    let env = tests_fixture(&fx, "--- a.cpp\n+++ a.cpp\n@@ -1 +1 @@\n-old\n+new\n", extra_reg);
    fs::write(fx.layout.src.join("a.cpp"), "old\n").unwrap();
    let opts = target_options(&fx, "mini-extra");

    // Run 1: baseline built and cached, migrated builds T1, A, and B (runs tests only for T1).
    let (r1, t1) = tests_run(&fx, &env, &opts);
    assert!(matches!(r1, Ok(true)), "{r1:?}\n{t1}");
    let doc1 = read_json(&targets::result_path(&fx.repo, "mini-extra"));
    assert_eq!(get_field(&doc1, "met"), Some(&Value::Bool(true)), "{doc1:?}");
    let closure1 = get_field(&doc1, "closure").unwrap();
    let units1: Vec<&str> = get_field(closure1, "units")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(units1.contains(&"ok_tu.cpp"), "{units1:?}");
    assert!(units1.contains(&"refused_tu.cpp"), "extra closure target unit missing: {units1:?}");
    assert!(
        units1.contains(&"verify_rejected_tu.cpp"),
        "extra closure target unit missing: {units1:?}"
    );
    let tdoc1 = read_json(&xtask::corpus::target_tests::result_path(&fx.repo, "mini-extra"));
    let extras1 = get_field(&tdoc1, "closure_targets").unwrap().as_array().unwrap();
    assert_eq!(extras1.len(), 2, "{extras1:?}");
    assert_eq!(get_field(&extras1[0], "name").and_then(Value::as_str), Some("A"));
    assert_eq!(get_field(&extras1[0], "status").and_then(Value::as_str), Some("ok"));
    assert_eq!(get_field(&extras1[0], "closure_units").and_then(Value::as_u64), Some(2));
    assert_eq!(get_field(&extras1[1], "name").and_then(Value::as_str), Some("B"));
    assert_eq!(get_field(&extras1[1], "status").and_then(Value::as_str), Some("ok"));
    assert_eq!(get_field(&extras1[1], "closure_units").and_then(Value::as_u64), Some(3));
    let bins1 = get_field(&tdoc1, "binaries").unwrap().as_array().unwrap();
    assert_eq!(bins1.len(), 1, "only T1 runs as a test binary: {bins1:?}");
    let make_calls1 = fs::read_to_string(fx.stage.join("make-calls")).unwrap();
    assert_eq!(
        make_calls1.lines().filter(|l| l.contains(" A ")).count(),
        2,
        "expected baseline + migrated builds of extra target A:\n{make_calls1}"
    );
    assert_eq!(
        make_calls1.lines().filter(|l| l.contains(" B ")).count(),
        2,
        "expected baseline + migrated builds of extra target B:\n{make_calls1}"
    );

    // Run 2: cached baseline reused, extra closure target units still selected and built.
    fs::write(fx.stage.join("make-calls"), "").unwrap();
    let (r2, t2) = tests_run(&fx, &env, &opts);
    assert!(matches!(r2, Ok(true)), "{r2:?}\n{t2}");
    let tdoc2 = read_json(&xtask::corpus::target_tests::result_path(&fx.repo, "mini-extra"));
    assert_eq!(
        get_field(get_field(&tdoc2, "baseline").unwrap(), "source").and_then(Value::as_str),
        Some("cached"),
        "{tdoc2:?}"
    );
    let doc2 = read_json(&targets::result_path(&fx.repo, "mini-extra"));
    let units2: Vec<&str> = get_field(get_field(&doc2, "closure").unwrap(), "units")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(units2, units1, "cached run must preserve extra closure target units");
    let make_calls2 = fs::read_to_string(fx.stage.join("make-calls")).unwrap();
    assert_eq!(
        make_calls2.lines().filter(|l| l.contains(" A ")).count(),
        1,
        "expected only migrated build of extra target A on cached run:\n{make_calls2}"
    );
    assert_eq!(
        make_calls2.lines().filter(|l| l.contains(" B ")).count(),
        1,
        "expected only migrated build of extra target B on cached run:\n{make_calls2}"
    );
}

/// When a `closure_targets` entry fails to build after migration, the judge
/// fails the run even when every test binary passes.
#[test]
fn target_run_with_failing_closure_target_fails_the_run() {
    let fx = target_fixture();
    set_fixture_moved_above_90(&fx);
    let extra_reg = "\n[mini-extra]\nbase = \"mini-all\"\ntests = [\"T1\"]\n\
                     closure_targets = [\"A\", \"B\"]\ntier = \"manual\"\nstate = \"planned\"\n\
                     [[mini-extra.excluded]]\nunit = \"gen.cpp\"\nwhy = \"w\"\nuntil = \"u\"\n";
    let breaking_patch = "\
--- /dev/null
+++ break_A
@@ -0,0 +1 @@
+fail
";
    let env = tests_fixture(&fx, breaking_patch, extra_reg);
    let opts = target_options(&fx, "mini-extra");

    let (r, transcript) = tests_run(&fx, &env, &opts);
    assert!(
        matches!(r, Ok(false)),
        "failing extra closure target must fail the run: {r:?}\n{transcript}"
    );
    let doc = read_json(&targets::result_path(&fx.repo, "mini-extra"));
    assert_eq!(get_field(&doc, "met"), Some(&Value::Bool(false)), "{doc:?}");
    let judge = get_field(&doc, "judge").unwrap();
    assert_eq!(get_field(judge, "build").and_then(Value::as_str), Some("fail"), "{judge:?}");
    let tdoc = read_json(&xtask::corpus::target_tests::result_path(&fx.repo, "mini-extra"));
    let tests_summary = get_field(&tdoc, "tests").unwrap();
    assert_eq!(
        get_field(tests_summary, "build_failed").and_then(Value::as_u64),
        Some(1),
        "{tests_summary:?}"
    );
    let extras = get_field(&tdoc, "closure_targets").unwrap().as_array().unwrap();
    assert_eq!(get_field(&extras[0], "status").and_then(Value::as_str), Some("build_failed"));
    assert_eq!(get_field(&extras[1], "status").and_then(Value::as_str), Some("ok"));
}

/// A `closure_targets` entry that fails to build on the baseline side makes
/// the baseline unclean: the run ends in an error with `baseline_failed`, the
/// migrated side is not compared, and nothing is cached (a later run must
/// rebuild the baseline rather than reuse a failing one as clean).
#[test]
fn baseline_failing_closure_target_is_not_clean_and_not_cached() {
    let fx = target_fixture();
    set_fixture_moved_above_90(&fx);
    let extra_reg = "\n[mini-extra]\nbase = \"mini-all\"\ntests = [\"T1\"]\n\
                     closure_targets = [\"A\", \"B\"]\ntier = \"manual\"\nstate = \"planned\"\n\
                     [[mini-extra.excluded]]\nunit = \"gen.cpp\"\nwhy = \"w\"\nuntil = \"u\"\n";
    let env = tests_fixture(&fx, "--- a.cpp\n+++ a.cpp\n@@ -1 +1 @@\n-old\n+new\n", extra_reg);
    fs::write(fx.layout.src.join("a.cpp"), "old\n").unwrap();
    // The pristine corpus breaks A: the baseline's build of A fails.
    fs::write(fx.layout.src.join("break_A"), "x\n").unwrap();
    let opts = target_options(&fx, "mini-extra");

    let (r, transcript) = tests_run(&fx, &env, &opts);
    let err = format!("{r:?}");
    assert!(err.contains("the baseline did not build and run cleanly"), "{err}\n{transcript}");
    let tdoc = read_json(&xtask::corpus::target_tests::result_path(&fx.repo, "mini-extra"));
    assert_eq!(
        get_field(&tdoc, "status").and_then(Value::as_str),
        Some("baseline_failed"),
        "{transcript}"
    );
    assert!(!transcript.contains("baseline: cached as"), "{transcript}");

    // A second run with A fixed must rebuild, never reuse a cached baseline.
    fs::remove_file(fx.layout.src.join("break_A")).unwrap();
    fs::write(fx.stage.join("make-calls"), "").unwrap();
    let (r2, t2) = tests_run(&fx, &env, &opts);
    assert!(matches!(r2, Ok(true)), "{r2:?}\n{t2}");
    assert!(!t2.contains("baseline: reused"), "{t2}");
}

/// §6.6.3: the cache key covers `closure_targets` in order, so a baseline
/// built for one set of extra targets is never looked up for another.
#[test]
fn cache_key_covers_closure_targets() {
    use xtask::corpus::target_tests::cache_key_with_closure_targets as key;
    let names = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let k = |extra: &[&str]| {
        key("llvm", "commit a", "kiln-a", &[], "clang 19", &names(&["T"]), &names(extra))
    };
    let (none, a, ab, ba) = (k(&[]), k(&["A"]), k(&["A", "B"]), k(&["B", "A"]));
    for (x, y) in [(&none, &a), (&a, &ab), (&ab, &ba), (&none, &ab)] {
        assert_ne!(x.text, y.text);
        assert_ne!(x.dir, y.dir);
    }
}

/// §6.6.3: a cached entry whose `closure_targets.json` names other targets
/// than the run's is not read back as the run's baseline.
#[test]
fn cache_lookup_refuses_other_closure_targets() {
    use xtask::corpus::target_tests::{
        BaselineExtra, ExtraClosure, cache_key_with_closure_targets, cache_lookup_with_extras,
        cache_store_with_extras,
    };
    let scratch = Fixture::new("cache-lookup-other-closure");
    let root = scratch.path("cache");
    let names = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let key = cache_key_with_closure_targets(
        "llvm",
        "commit a",
        "kiln-a",
        &[],
        "clang 19",
        &[],
        &names(&["A"]),
    );
    let extra = BaselineExtra {
        closure: ExtraClosure {
            name: "A".to_owned(),
            targets: names(&["A"]),
            units: std::collections::BTreeSet::from(["a.cpp".to_owned()]),
        },
        record: Value::Null,
    };
    cache_store_with_extras(&root, &key, &[], &[extra]).unwrap();
    let got = cache_lookup_with_extras(&root, &key, &[], &names(&["A", "B"]));
    assert!(!matches!(got, Ok(Some(_))), "a cache of [A] must not serve a run of [A, B]: {got:?}");
}

/// §6.6.3: `closure.migrated_side_same` becomes `false` when an extra
/// `closure_targets` entry's closure changes on the migrated side, even when
/// every test binary's closure is unchanged.
#[test]
fn migrated_side_same_is_false_when_extra_closure_changes() {
    let fx = target_fixture();
    set_fixture_moved_above_90(&fx);
    let extra_reg = "\n[mini-extra]\nbase = \"mini-all\"\ntests = [\"T1\"]\n\
                     closure_targets = [\"A\", \"B\"]\ntier = \"manual\"\nstate = \"planned\"\n\
                     [[mini-extra.excluded]]\nunit = \"gen.cpp\"\nwhy = \"w\"\nuntil = \"u\"\n";
    let patch = "\
--- /dev/null
+++ changed_extra_reply
@@ -0,0 +1 @@
+1
";
    let env = tests_fixture(&fx, patch, extra_reg);
    let alt_reply = fx.stage.join("file-api-reply-migrated");
    let s = |v: &[&str]| v.iter().map(|u| (*u).to_owned()).collect::<Vec<_>>();
    // T1 is identical to baseline; A gains dependency `b#`.
    write_file_api_reply(
        &alt_reply,
        &[
            ("t1#", "T1", &[], s(&["ok_tu.cpp", "unchanged_tu.cpp"])),
            ("t2#", "T2", &["a#", "b#"], Vec::new()),
            ("a#", "A", &["b#"], s(&["refused_tu.cpp", "clang_rejected_tu.cpp"])),
            ("b#", "B", &[], s(&["verify_rejected_tu.cpp", "indeterminate_tu.cpp", "gen.cpp"])),
        ],
    );
    let orig_reply = fx.stage.join("file-api-reply");
    let stage = fx.stage.display();
    common::write_executable(
        &fx.stage.join("tests-bin/cmake"),
        format!(
            "#!/bin/sh\nset -eu\necho \"cmake $*\" >> {stage}/cmake-calls\n\
             mkdir -p .cmake/api/v1/reply\n\
             if [ -e ../src/changed_extra_reply ]; then\n\
               cp {}/* .cmake/api/v1/reply/\n\
             else\n\
               cp {}/* .cmake/api/v1/reply/\n\
             fi\n\
             printf '[]\\n' > compile_commands.json\n",
            alt_reply.display(),
            orig_reply.display()
        ),
    )
    .unwrap();
    let opts = target_options(&fx, "mini-extra");
    let (r, transcript) = tests_run(&fx, &env, &opts);
    assert!(matches!(r, Ok(true)), "{r:?}\n{transcript}");
    let tdoc = read_json(&xtask::corpus::target_tests::result_path(&fx.repo, "mini-extra"));
    assert_eq!(
        get_field(get_field(&tdoc, "closure").unwrap(), "migrated_side_same"),
        Some(&Value::Bool(false)),
        "changed extra closure must set migrated_side_same = false:\n{tdoc:?}"
    );
}

/// §6.6.3: an extra `STATIC_LIBRARY` closure target is linked for real with
/// `-shared -Wl,--no-undefined -Wl,--whole-archive` against its closure's
/// static libraries. A header/definition namespace mismatch compiles and
/// archives cleanly under `make` yet fails the real link check with
/// `build=ok`, `link=fail`, `met=false`, and `undefined_symbols` populated;
/// a matching migration links cleanly with `link=ok` and `met=true`; and a
/// broken baseline static link marks the baseline unclean and uncached.
#[test]
fn target_run_with_static_closure_target_links_whole_archive_and_catches_undefined_symbol() {
    let write_static_reply = |reply: &Path| {
        fs::create_dir_all(reply).unwrap();
        let s = |v: &str| Value::Str(v.to_owned());
        let write = |name: &str, v: &Value| write_json(&reply.join(name), v);
        write(
            "index-1.json",
            &object(&[(
                "reply",
                object(&[("codemodel-v2", object(&[("jsonFile", s("codemodel-v2.json"))]))]),
            )]),
        );
        let mk_target = |name: &str, ty: &str, deps: &[&str], srcs: &[&str], art: &str| {
            object(&[
                ("name", s(name)),
                ("type", s(ty)),
                (
                    "dependencies",
                    Value::Array(deps.iter().map(|d| object(&[("id", s(d))])).collect()),
                ),
                (
                    "sources",
                    Value::Array(
                        srcs.iter()
                            .map(|p| {
                                object(&[("path", s(p)), ("compileGroupIndex", Value::Int(0))])
                            })
                            .collect(),
                    ),
                ),
                ("artifacts", Value::Array(vec![object(&[("path", s(art))])])),
            ])
        };
        write(
            "target-T1.json",
            &mk_target("T1", "EXECUTABLE", &[], &["ok_tu.cpp", "unchanged_tu.cpp"], "bin/T1"),
        );
        write(
            "target-A.json",
            &mk_target(
                "A",
                "STATIC_LIBRARY",
                &["b#"],
                &["refused_tu.cpp", "clang_rejected_tu.cpp"],
                "lib/libA.a",
            ),
        );
        write(
            "target-B.json",
            &mk_target(
                "B",
                "STATIC_LIBRARY",
                &[],
                &["verify_rejected_tu.cpp", "indeterminate_tu.cpp", "gen.cpp"],
                "lib/libB.a",
            ),
        );
        write(
            "codemodel-v2.json",
            &object(&[(
                "configurations",
                Value::Array(vec![object(&[(
                    "targets",
                    Value::Array(vec![
                        object(&[("id", s("t1#")), ("jsonFile", s("target-T1.json"))]),
                        object(&[("id", s("a#")), ("jsonFile", s("target-A.json"))]),
                        object(&[("id", s("b#")), ("jsonFile", s("target-B.json"))]),
                    ]),
                )])]),
            )]),
        );
    };

    let (cxx, _) = find_clangxx();
    let setup = |patch: &str, lib_a_src: &str, lib_b_src: &str| {
        let fx = target_fixture();
        set_fixture_moved_above_90(&fx);
        let extra_reg = "\n[mini-static]\nbase = \"mini-all\"\ntests = [\"T1\"]\n\
                         closure_targets = [\"A\"]\ntier = \"manual\"\nstate = \"planned\"\n\
                         [[mini-static.excluded]]\nunit = \"gen.cpp\"\nwhy = \"w\"\nuntil = \"u\"\n";
        let env = tests_fixture(&fx, patch, extra_reg);
        write_static_reply(&fx.stage.join("file-api-reply"));
        fs::write(fx.layout.src.join("lib_a.cpp"), lib_a_src).unwrap();
        fs::write(fx.layout.src.join("lib_b.cpp"), lib_b_src).unwrap();
        let stage = fx.stage.display();
        let cxx_str = cxx.display();
        common::write_executable(
            &fx.stage.join("tests-bin/make"),
            format!(
                "#!/bin/sh\nset -eu\nfor t; do :; done\n\
                 echo \"make $*\" >> {stage}/make-calls\n\
                 if [ \"$t\" = \"A\" ]; then\n\
                   mkdir -p lib\n\
                   \"{cxx_str}\" -fPIC -c ../src/lib_a.cpp -o lib/a.o\n\
                   \"{cxx_str}\" -fPIC -c ../src/lib_b.cpp -o lib/b.o\n\
                   ar rcs lib/libA.a lib/a.o\n\
                   ar rcs lib/libB.a lib/b.o\n\
                 else\n\
                   mkdir -p bin\n\
                   cp {stage}/test-binary bin/$t\n\
                 fi\n"
            ),
        )
        .unwrap();
        (fx, env)
    };

    // Case 1: header/definition mismatch — lib_a moves to mason::helper() while
    // lib_b still defines legacy::helper(). `make A` archives cleanly, then the
    // whole-archive link check fails with link=fail, build=ok, met=false.
    let mismatch_patch = "\
--- lib_a.cpp
+++ lib_a.cpp
@@ -1,2 +1,2 @@
-namespace legacy { int helper(); }
-int caller() { return legacy::helper(); }
+namespace mason { int helper(); }
+int caller() { return mason::helper(); }
";
    let (fx1, env1) = setup(
        mismatch_patch,
        "namespace legacy { int helper(); }\nint caller() { return legacy::helper(); }\n",
        "namespace legacy { int helper() { return 42; } }\n",
    );
    let opts1 = target_options(&fx1, "mini-static");
    let (r1, t1) = tests_run(&fx1, &env1, &opts1);
    assert!(matches!(r1, Ok(false)), "link mismatch must fail the run: {r1:?}\n{t1}");
    let doc1 = read_json(&targets::result_path(&fx1.repo, "mini-static"));
    assert_eq!(get_field(&doc1, "met"), Some(&Value::Bool(false)), "{doc1:?}");
    let judge1 = get_field(&doc1, "judge").unwrap();
    assert_eq!(get_field(judge1, "build").and_then(Value::as_str), Some("ok"), "{judge1:?}");
    assert_eq!(get_field(judge1, "link").and_then(Value::as_str), Some("fail"), "{judge1:?}");
    let undef1: Vec<&str> = get_field(judge1, "undefined_symbols")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        undef1.iter().any(|s| s.contains("mason::helper") || s.contains("_ZN5mason6helperEv")),
        "expected undefined symbol for mason::helper(): {undef1:?}\n{t1}"
    );
    let tdoc1 = read_json(&xtask::corpus::target_tests::result_path(&fx1.repo, "mini-static"));
    let extras1 = get_field(&tdoc1, "closure_targets").unwrap().as_array().unwrap();
    assert_eq!(get_field(&extras1[0], "status").and_then(Value::as_str), Some("link_failed"));

    // Case 2: both lib_a and lib_b move together -> whole-archive link passes.
    let matching_patch = "\
--- lib_a.cpp
+++ lib_a.cpp
@@ -1,2 +1,2 @@
-namespace legacy { int helper(); }
-int caller() { return legacy::helper(); }
+namespace mason { int helper(); }
+int caller() { return mason::helper(); }
--- lib_b.cpp
+++ lib_b.cpp
@@ -1 +1 @@
-namespace legacy { int helper() { return 42; } }
+namespace mason { int helper() { return 42; } }
";
    let (fx2, env2) = setup(
        matching_patch,
        "namespace legacy { int helper(); }\nint caller() { return legacy::helper(); }\n",
        "namespace legacy { int helper() { return 42; } }\n",
    );
    let opts2 = target_options(&fx2, "mini-static");
    let (r2, t2) = tests_run(&fx2, &env2, &opts2);
    assert!(matches!(r2, Ok(true)), "matching static link must pass: {r2:?}\n{t2}");
    let doc2 = read_json(&targets::result_path(&fx2.repo, "mini-static"));
    assert_eq!(get_field(&doc2, "met"), Some(&Value::Bool(true)), "{doc2:?}");
    let judge2 = get_field(&doc2, "judge").unwrap();
    assert_eq!(get_field(judge2, "build").and_then(Value::as_str), Some("ok"), "{judge2:?}");
    assert_eq!(get_field(judge2, "link").and_then(Value::as_str), Some("ok"), "{judge2:?}");

    // Case 3: broken baseline static link -> baseline unclean and not cached.
    let (fx3, env3) = setup(
        matching_patch,
        "namespace legacy { int missing_sym(); }\nint caller() { return legacy::missing_sym(); }\n",
        "namespace legacy { int helper() { return 42; } }\n",
    );
    let opts3 = target_options(&fx3, "mini-static");
    let (r3, t3) = tests_run(&fx3, &env3, &opts3);
    let err3 = format!("{r3:?}");
    assert!(err3.contains("the baseline did not build and run cleanly"), "{err3}\n{t3}");
    assert!(!t3.contains("baseline: cached as"), "{t3}");
}

/// WP-279: the corpus line's per-cause totals come from the verify
/// report's `causes` and `not_waived` (`spec/verify.md` §7.1), in the
/// report's order, `-` for groups no shard names a cause for; a report
/// without them prints nothing, and a malformed one is an error.
#[test]
fn wp279_verify_causes_lines_and_json() {
    let report = json::parse(
        br#"{"causes": [
            {"cause": "unaccounted substitution/unaccounted", "groups": 284, "observers": 4, "pre_equals_post": 284},
            {"cause": null, "groups": 2, "observers": 1, "pre_equals_post": 0}
        ], "not_waived": [
            {"rule": "r3", "cause": "unaccounted spelling/decltype", "kind": "alias", "observers": 4, "keys": 4}
        ]}"#,
    )
    .unwrap();
    let c = migrate::verify_causes(&report).unwrap();
    assert_eq!(c.causes.len(), 2);
    assert_eq!(c.causes[1].cause, None);
    assert_eq!(
        migrate::verify_causes_lines(&c),
        [
            "verify causes (groups/observers/pre_equals_post): \
             unaccounted substitution/unaccounted=284/4/284; -=2/1/0",
            "verify not_waived (observers/keys): r3 unaccounted spelling/decltype alias=4/4",
        ]
    );
    let j = migrate::verify_causes_json(&c);
    assert_eq!(migrate::verify_causes(&j).unwrap(), c);
    let none = migrate::verify_causes(&json::parse(b"{}").unwrap()).unwrap();
    assert!(migrate::verify_causes_lines(&none).is_empty());
    for bad in [&br#"{"causes": 1}"#[..], br#"{"not_waived": [{"rule": "r3"}]}"#] {
        assert!(migrate::verify_causes(&json::parse(bad).unwrap()).is_err());
    }
}

/// `spec/harness.md` §6.6.2 "Blame" (WP-287): the verify report's
/// `classes` and `overlay_read` tables become one line each, in the
/// report's order, and the `verify_blame` field reads back; a report
/// without them gives no line; a malformed member is an error.
#[test]
fn wp287_verify_blame_lines_and_json() {
    let report = json::parse(
        br#"{"classes": [
            {"class": "changed CallExpr", "observers": 3, "keys": 7},
            {"class": "derived_changed place/unswept", "observers": 1, "keys": 2}
        ], "overlay_read": [
            {"state": "verified", "read": 5, "not_read": 1},
            {"state": "mismatch", "read": 2, "not_read": 0}
        ]}"#,
    )
    .unwrap();
    let b = migrate::verify_blame(&report).unwrap();
    assert_eq!(b.classes.len(), 2);
    assert_eq!(b.overlay_read[1].state, "mismatch");
    assert_eq!(
        migrate::verify_blame_lines(&b),
        [
            "verify classes (observers/keys): changed CallExpr=3/7; \
             derived_changed place/unswept=1/2",
            "verify overlay_read (read/not_read): verified=5/1; mismatch=2/0",
        ]
    );
    let j = migrate::verify_blame_json(&b);
    assert_eq!(migrate::verify_blame(&j).unwrap(), b);
    let none = migrate::verify_blame(&json::parse(b"{}").unwrap()).unwrap();
    assert!(migrate::verify_blame_lines(&none).is_empty());
    for bad in [
        &br#"{"classes": 1}"#[..],
        br#"{"classes": [{"class": "changed x", "observers": 1}]}"#,
        br#"{"overlay_read": [{"state": "verified", "read": 1}]}"#,
    ] {
        assert!(migrate::verify_blame(&json::parse(bad).unwrap()).is_err());
    }
}

fn closed_world_slice_options(fx: &MigrateFixture) -> migrate::Options {
    // Run as a closed-world slice target selecting `src/`.
    fs::write(
        fx.repo.join(targets::REGISTRY),
        "[mini-slice]\ncorpus = \"mini\"\nfrom = \"legacy\"\nto = \"acme\"\n\
         tier = \"manual\"\nstate = \"bring-up\"\nonly = [\"src/\"]\n\
         owned = [\"src\"]\nreadonly = [\"src/dep\"]\n",
    )
    .unwrap();
    let mut opts = targets::migrate_options(
        &fx.repo,
        &targets::load(&fx.repo).unwrap()[0],
        &RunOptions { no_tests: true, keep: true, ..target_options(fx, "mini-slice") },
    );
    opts.closed_world = true;
    opts
}

/// A legacy worker's final fold says 37/42 even when it returned no
/// overlay. The same guard applies to a non-null overlay with no patch.
#[test]
fn wp496_corpus_and_target_report_only_the_published_moves() {
    for (empty_patch, has_written) in [(false, false), (true, false), (false, true), (true, true)] {
        let fx = if empty_patch {
            target_fixture()
        } else {
            setup_target_fixture(MigrateFixture::with_options(
                FixtureEdits::None,
                "corpora",
                false,
                None,
            ))
        };
        if empty_patch {
            fs::write(fx.stage.join("final.patch"), []).unwrap();
        }
        // Legacy summaries may have no written census. If present its
        // denominator counts declarations independently of owned keys.
        let written = has_written.then(|| {
            let path = fx.stage.join("summary.json");
            let mut summary = read_json(&path);
            *edit_field(edit_field(&mut summary, "stayer_census"), "written_declarations") =
                object(&[
                    ("movers", Value::Int(2)),
                    ("stayers", Value::Int(1)),
                    ("moved_pct", Value::Float(66.7)),
                ]);
            write_json(&path, &summary);
            object(&[
                ("movers", Value::Int(0)),
                ("stayers", Value::Int(3)),
                ("moved_pct", Value::Float(0.0)),
            ])
        });
        let mut out = Vec::new();
        migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap();
        let transcript = String::from_utf8(out).unwrap();
        let suffix = if has_written { " moved_written=0.0%(0/3)" } else { "" };
        assert!(
            transcript.contains(&format!("): moved=0.0%(0/42){suffix} wrong=0 ")),
            "{transcript}"
        );
        let point = read_json(&history_path(&fx.repo, "mini"));
        assert_eq!(get_u64(&point, "movers"), Some(0));
        assert_eq!(get_u64(&point, "movers_final"), Some(0));
        assert_eq!(get_u64(&point, "stayers"), Some(42));
        let result = fixture_result(&fx);
        let census = result.get("stayer_census").unwrap();
        for doc in [&point, &result, census] {
            assert_eq!(doc.get("written_declarations"), written.as_ref());
        }
        assert_eq!(get_u64(census, "movers"), Some(0));
        assert_eq!(get_u64(census.get("by_rule").unwrap(), "stop:refusal_free"), Some(42));
        let last = result.get("rounds").unwrap().as_array().unwrap().last().unwrap();
        assert_eq!(get_u64(last, "movers"), Some(0));
        assert_eq!(get_u64(last.get("attempted").unwrap(), "movers"), Some(37));

        let opts = RunOptions { no_tests: true, ..target_options(&fx, "mini-all.child") };
        let mut out = Vec::new();
        targets::run(&fx.repo, &opts, &fx.env(), &mut out).unwrap();
        let transcript = String::from_utf8(out).unwrap();
        let line = transcript.lines().find(|l| l.starts_with("target=")).unwrap();
        assert!(line.contains(&format!(" moved_owned=0.0%(0/42){suffix} ")), "{line}");
        assert_eq!(line.contains(" moved_written="), has_written, "{line}");
        for doc in [
            read_json(&targets::result_path(&fx.repo, "mini-all.child")),
            read_json(&fx.repo.join("curves/mini-all.child.jsonl")),
        ] {
            assert_eq!(doc.get("written_declarations"), written.as_ref());
        }
        assert!(line.contains(" moved=0.0% "), "{line}");
    }
}

/// Even when a worker already zeroed the owned census, an attempted
/// written count must not survive on a run with no patch.
#[test]
fn wp496_written_counts_are_withheld_independently_of_owned_counts() {
    let fx = MigrateFixture::with_options(FixtureEdits::None, "corpora", false, None);
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    let Value::Array(rounds) = edit_field(&mut summary, "rounds") else { unreachable!() };
    let last = rounds.last_mut().unwrap();
    *edit_field(last, "movers") = Value::Int(0);
    *edit_field(last, "stayers") = Value::Int(42);
    let census = edit_field(&mut summary, "stayer_census");
    *edit_field(census, "movers") = Value::Int(0);
    *edit_field(census, "stayers") = Value::Int(42);
    *edit_field(census, "moved_pct") = Value::Float(0.0);
    *edit_field(edit_field(census, "by_rule"), "S2:declared_only") = Value::Int(39);
    *edit_field(census, "written_declarations") = object(&[
        ("movers", Value::Int(1)),
        ("stayers", Value::Int(3)),
        ("moved_pct", Value::Float(25.0)),
    ]);
    write_json(&path, &summary);
    let mut out = Vec::new();
    assert!(migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap());
    let transcript = String::from_utf8(out).unwrap();
    assert!(transcript.contains("moved=0.0%(0/42) moved_written=0.0%(0/4)"), "{transcript}");
}

/// A legacy summary names `ok_fn` as an attempted mover. With no overlay
/// the same unit must fail a moved witness and satisfy a stayed witness.
#[test]
fn wp496_unpublished_attempted_mover_is_a_stayer_for_witnesses() {
    for (asked, ok) in [("moved", false), ("stayed", true)] {
        let fx = setup_target_fixture(MigrateFixture::with_options(
            FixtureEdits::None,
            "corpora",
            false,
            None,
        ));
        let registry = format!(
            "{MINI_TARGETS}[mini-witness]\nbase = \"mini-all\"\ntier = \"manual\"\nstate = \"planned\"\n\
             {asked} = [\"legacy::ok_fn\"]\n"
        );
        fs::write(fx.repo.join("bench/targets.toml"), registry).unwrap();
        let a = unit_id('a');
        stage_asked(&fx, &[("legacy::ok_fn", &[&a])], &[&a], &[]);

        let mut out = Vec::new();
        let opts = RunOptions { no_tests: true, ..target_options(&fx, "mini-witness") };
        assert_eq!(targets::run(&fx.repo, &opts, &fx.env(), &mut out).unwrap(), ok);
        let line = target_line(&out);
        assert!(line.contains(" moved_owned=0.0%(0/42) "), "{line}");
        if ok {
            assert!(line.contains(" witnesses=1/0 ") && line.contains(" status=ok "), "{line}");
        } else {
            assert!(
                line.contains(" witnesses=0/1 ") && line.contains(" status=vacuous "),
                "{line}"
            );
            assert!(
                String::from_utf8_lossy(&out)
                    .contains("WITNESS FAILED: moved `legacy::ok_fn`: aaaaaaaaaaaaaaaa stayer")
            );
        }

        let result = read_json(&targets::result_path(&fx.repo, "mini-witness"));
        let rows = result.get("witnesses").unwrap().as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get("asked").and_then(Value::as_str), Some(asked));
        assert_eq!(rows[0].get("ok"), Some(&Value::Bool(ok)));
    }
}

#[test]
fn wp499_class_lines_mark_only_complete_records() {
    let fx = MigrateFixture::with_options(FixtureEdits::ClosedWorldRetry, "corpora", false, None);
    let row = |path: &str, class: &str| {
        object(&[("path", Value::Str(path.into())), ("class", Value::Str(class.into()))])
    };
    let mut summary = read_json(&fx.stage.join("summary.json"));
    if let Value::Object(fields) = &mut summary {
        fields.retain(|(k, _)| k != "assumptions");
        fields.push((
            "assumptions".to_owned(),
            object(&[
                ("requested", Value::Bool(true)),
                ("enabled", Value::Bool(true)),
                ("disabled_by", Value::Array(Vec::new())),
                (
                    "excluded",
                    Value::Array(vec![
                        row("src/clear.S", "clear"),
                        row("src/tied.S", "touches_run"),
                        row("src/cut.S", "incomplete"),
                        row("src/refused.S", "not_preprocessable"),
                    ]),
                ),
            ]),
        ));
    }
    write_json(&fx.stage.join("summary.json"), &summary);
    let opts = closed_world_slice_options(&fx);
    let mut buf = Vec::new();
    let env = fx.env();
    let rec = migrate::Record::ResultOnly(result_path(&fx.repo, "mini", "legacy", "acme"));
    let migrated = migrate::run_recorded(&fx.repo, "mini", &opts, &env, &rec, &mut buf).unwrap();
    let out = String::from_utf8(buf).unwrap();
    assert!(migrated.passed, "{out}");
    for line in [
        "  excluded src/clear.S: clear (complete)\n",
        "  excluded src/tied.S: touches_run (complete)\n",
        "  excluded src/cut.S: incomplete\n",
        "  excluded src/refused.S: not_preprocessable\n",
    ] {
        assert!(out.contains(line), "missing {line:?}:\n{out}");
    }
}

#[test]
fn wp499_closed_world_slice_surveys_assembly_and_reports_its_class() {
    let fx = MigrateFixture::with_options(FixtureEdits::ClosedWorldRetry, "corpora", false, None);
    // Append a `.S` assembly entry to the corpus's compile_commands.json.
    let asm_path = fx.layout.src.join("fast_asm.S");
    fs::write(&asm_path, ".text\n.globl f\nf:\n  ret\n").unwrap();
    let db_path = fx.layout.database();
    let mut entries = match read_json(&db_path) {
        Value::Array(arr) => arr,
        other => panic!("expected array: {other:?}"),
    };
    let asm_str = asm_path.display().to_string();
    entries.push(object(&[
        ("directory", Value::Str(fx.layout.build.display().to_string())),
        ("file", Value::Str(asm_str.clone())),
        (
            "arguments",
            Value::Array(vec![
                Value::Str(fx.clangxx.display().to_string()),
                Value::Str("-c".into()),
                Value::Str(asm_str),
            ]),
        ),
    ]));
    write_json(&db_path, &Value::Array(entries));

    let mut summary = read_json(&fx.stage.join("summary.json"));
    if let Value::Object(fields) = &mut summary {
        fields.retain(|(k, _)| k != "assumptions");
        fields.push((
            "assumptions".to_owned(),
            object(&[
                ("requested", Value::Bool(true)),
                ("enabled", Value::Bool(true)),
                ("disabled_by", Value::Array(Vec::new())),
                (
                    "excluded",
                    Value::Array(vec![object(&[
                        ("path", Value::Str("src/fast_asm.S".into())),
                        ("class", Value::Str("clear".into())),
                    ])]),
                ),
            ]),
        ));
    }
    write_json(&fx.stage.join("summary.json"), &summary);

    let opts = closed_world_slice_options(&fx);
    let mut buf = Vec::new();
    let env = fx.env();
    let rec = migrate::Record::ResultOnly(result_path(&fx.repo, "mini", "legacy", "acme"));
    let migrated = migrate::run_recorded(&fx.repo, "mini", &opts, &env, &rec, &mut buf).unwrap();
    let out = String::from_utf8(buf).unwrap();
    assert!(migrated.passed, "{out}");
    let (work_dir, _) = migrated.kept.as_ref().expect("keep=true");
    let handed_db = fs::read_to_string(work_dir.join("compile_commands.json")).unwrap();
    assert!(handed_db.contains("fast_asm.S"), "filtered db must keep .S:\n{handed_db}");
    assert!(handed_db.contains("ok_tu.cpp"), "filtered db must keep C++:\n{handed_db}");
    assert!(out.contains("excluded src/fast_asm.S: clear (complete)"), "{out}");
    assert!(out.contains("assumptions=on"), "expected assumptions=on:\n{out}");
    let target_line = targets::line(&migrated.point, None);
    assert!(target_line.contains("assumptions=on"), "{target_line}");

    // Also verify `assumptions=off(...)` surfaces on result lines when disabled.
    if let Value::Object(fields) = &mut summary {
        fields.retain(|(k, _)| k != "assumptions");
        fields.push((
            "assumptions".to_owned(),
            object(&[
                ("requested", Value::Bool(true)),
                ("enabled", Value::Bool(false)),
                (
                    "disabled_by",
                    Value::Array(vec![object(&[
                        ("kind", Value::Str("excluded".into())),
                        ("path", Value::Str("src/fast_asm.S".into())),
                        ("reason", Value::Str("unsupported_language: .S".into())),
                    ])]),
                ),
            ]),
        ));
    }
    write_json(&fx.stage.join("summary.json"), &summary);
    let mut buf2 = Vec::new();
    let migrated2 = migrate::run_recorded(&fx.repo, "mini", &opts, &env, &rec, &mut buf2).unwrap();
    let out2 = String::from_utf8(buf2).unwrap();
    assert!(out2.contains("assumptions=off(1 excluded, 0 unselected, 0 failed)"), "{out2}");
    let line2 = targets::line(&migrated2.point, None);
    assert!(line2.contains("assumptions=off(1 excluded, 0 unselected, 0 failed)"), "{line2}");
}

// ===========================================================================
// WP-480: --iteration and --reuse-store
// ===========================================================================

fn wp480_empty_shard(observer: Digest, phase: Phase, round: u64) -> slip_model::Shard {
    slip_model::Shard {
        observer,
        phase,
        round,
        outcome: slip_model::Outcome {
            status: slip_model::Status::Ok,
            errors: 0,
            warnings: 0,
            message: String::new(),
        },
        inputs: Some(Vec::new()),
        counters: Vec::new(),
        digests: None,
        verdict: None,
        edits: None,
        binding: None,
        rule_use: None,
        spellings: None,
        spelling_answers: None,
        names: None,
        negatives: None,
        found: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        token_homes: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        differing_rows: None,
        symbols: None,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        outcome_digest: None,
        uncovered: None,
        fresh_name: None,
        fresh_names: None,
        line_edits: None,
        base_image: None,
    }
}

/// Populates a `MigrateFixture`'s staged store with genuine tool-judge
/// `Phase::Map` (`round = TOOL_JUDGE_PRE_ROUND`) and `Phase::Verify` shards
/// plus a `verify.<round>.1.run` `RunRecord`, and attaches either a
/// `publication` gate or a non-preview `judge_passes` entry to the last round
/// of `summary.json`.
fn install_tool_judge_verify_artifacts(
    fx: &MigrateFixture,
    verify_round: u64,
    via_judge_pass: bool,
    reject_first_edited: bool,
) {
    use slip_model::agreement::Binding;
    use slip_model::digests::{Digests, tu_digest};
    use slip_model::names::Names;
    use slip_model::verdict::{Finding, FindingKind, Verdict, VerdictKind};
    use xtask::corpus::iteration::TOOL_JUDGE_PRE_ROUND;

    let mut summary = read_json(&fx.stage.join("summary.json"));
    let plan_hex = get_field(&summary, "plan").unwrap().as_str().unwrap().to_owned();
    let plan_id = Digest::from_hex(&plan_hex).unwrap();
    let ov_hex = get_field(&summary, "overlay").unwrap().as_str().unwrap().to_owned();
    let ov_id = Digest::from_hex(&ov_hex).unwrap();

    let decl_bytes = fs::read(fx.stage.join("declared.decl")).unwrap();
    let (decl, decl_id) = Declared::from_bytes_with_id(&decl_bytes).unwrap();

    let store_dir = fx.stage.join("store");
    let store = Store::open(&store_dir, Access::Exclusive).unwrap();
    let plan_bytes = store.read_plan(&plan_id).unwrap().unwrap();
    let plan = Plan::from_bytes(&plan_bytes).unwrap();

    let edited_first = get_field(&summary, "units")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .find(|u| get_field(u, "edited") == Some(&Value::Bool(true)))
        .and_then(|u| get_field(u, "observer"))
        .and_then(Value::as_str)
        .map(str::to_owned);

    let empty_digests = Digests {
        scheme: slip_model::digests::SCHEME,
        tu: tu_digest(&[]),
        groups: Vec::new(),
        alt: None,
    };
    let overlay_bytes = store.read_object(Object::Overlay, &ov_id).unwrap().unwrap();
    let overlay = Overlay::from_bytes(&overlay_bytes).unwrap();
    let overlay_files: BTreeMap<&[u8], FileRef> = overlay
        .files
        .iter()
        .map(|f| {
            (
                f.path.as_slice(),
                FileRef { path: f.path.clone(), size: f.post.size, content: f.post.content },
            )
        })
        .collect();
    let mut jobs = Vec::new();
    for obs in &plan.observers {
        let mut pre = wp480_empty_shard(obs.id, Phase::Map, TOOL_JUDGE_PRE_ROUND);
        pre.inputs = Some(vec![obs.main.clone()]);
        pre.digests = Some(empty_digests.clone());
        pre.names = Some(Names::default());
        let pre_bytes = pre.to_bytes();
        pre.validate().expect("pre shard valid");
        let pre_id = slip_model::formats::content_id(&pre_bytes).unwrap();
        store
            .publish_shard(&plan_id, Phase::Map, TOOL_JUDGE_PRE_ROUND, &obs.id, &pre_bytes)
            .unwrap();

        let mut ver = wp480_empty_shard(obs.id, Phase::Verify, verify_round);
        let post_ref = overlay_files
            .get(obs.main.path.as_slice())
            .cloned()
            .unwrap_or_else(|| obs.main.clone());
        ver.inputs = Some(vec![post_ref]);
        ver.digests = Some(empty_digests.clone());
        ver.names = Some(Names::default());
        ver.binding =
            Some(Binding { overlay: Some(ov_id), declared: decl_id, pre: TOOL_JUDGE_PRE_ROUND });
        let is_clang_rej = obs.main.path.ends_with(b"clang_rejected_tu.cpp")
            && overlay_files.contains_key(obs.main.path.as_slice());
        let is_rejected = is_clang_rej
            || (reject_first_edited
                && edited_first.as_deref() == Some(obs.id.to_string().as_str()));
        ver.counters = [
            ("verify.findings", u64::from(is_rejected)),
            ("verify.findings.added", 0),
            ("verify.findings.changed", u64::from(is_rejected)),
            ("verify.findings.derived_changed", 0),
            ("verify.findings.derived_indeterminate", 0),
            ("verify.findings.derived_only_post", 0),
            ("verify.findings.derived_only_pre", 0),
            ("verify.findings.indeterminate", 0),
            ("verify.findings.removed", 0),
            ("verify.findings.side_effect_unplaced", 0),
        ]
        .into_iter()
        .map(|(name, value)| slip_model::Counter { name: name.to_owned(), value })
        .collect();
        ver.verdict = Some(if is_rejected {
            Verdict {
                kind: VerdictKind::Mismatch,
                pre: pre_id,
                rules: decl.rules_id(),
                reason: String::new(),
                only_pre: 0,
                only_post: 0,
                used: Vec::new(),
                total: 1,
                findings: vec![Finding {
                    kind: FindingKind::Changed,
                    key: Some(content_digest(b"wp480-changed-unit")),
                    file: obs.main.path.clone(),
                    pre: Some(content_digest(b"pre")),
                    post: Some(content_digest(b"post")),
                    name: "legacy::ok_fn".to_owned(),
                    location: None,
                }],
            }
        } else {
            Verdict {
                kind: VerdictKind::Verified,
                pre: pre_id,
                rules: decl.rules_id(),
                reason: String::new(),
                only_pre: 0,
                only_post: 0,
                used: Vec::new(),
                total: 0,
                findings: Vec::new(),
            }
        });
        ver.validate().expect("ver shard valid");
        let ver_bytes = ver.to_bytes();
        let ver_id = slip_model::formats::content_id(&ver_bytes).unwrap();
        store.publish_shard(&plan_id, Phase::Verify, verify_round, &obs.id, &ver_bytes).unwrap();
        jobs.push(Job {
            observer: obs.id,
            attempt: 1,
            end: End::Completed,
            shard: Some(ver_id),
            verify: None,
            queued_ns: 0,
            wall_ns: 1,
            cpu_ns: 1,
            peak_rss: 0,
            estimate: 0,
        });
    }
    let record = RunRecord {
        run: Run {
            tool_slip: "0.0.0".to_owned(),
            tool_kiln: "1.4.0".to_owned(),
            plan: plan_id,
            phase: Phase::Verify,
            round: verify_round,
            started_unix_ns: 1,
            wall_ns: 1,
            cores: 1,
            workers_max: 1,
            memory_budget: 0,
            peak_rss_sum: 0,
        },
        jobs,
    };
    store.publish_run(&plan_id, Phase::Verify, verify_round, 1, &record.to_bytes()).unwrap();
    drop(store);

    if !reject_first_edited
        && !plan.observers.iter().any(|o| {
            o.main.path.ends_with(b"clang_rejected_tu.cpp")
                && overlay_files.contains_key(o.main.path.as_slice())
        })
    {
        let sel: Vec<&Observer> = plan.observers.iter().collect();
        let rep = xtask::corpus::iteration::read_tool_judge_report(
            &store_dir,
            &plan,
            plan_id,
            ov_id,
            &fx.stage.join("declared.decl"),
            verify_round,
            &sel,
        )
        .unwrap();
        assert_eq!(
            get_field(&rep, "not_verified"),
            Some(&Value::Array(Vec::new())),
            "synthetic tool-judge report should have no failures: {rep:?}"
        );
    }

    let Value::Array(rounds) = edit_field(&mut summary, "rounds") else {
        unreachable!();
    };
    let Value::Object(last_fields) = rounds.last_mut().unwrap() else {
        unreachable!();
    };
    last_fields.retain(|(k, _)| k != "publication" && k != "judge_passes");
    if via_judge_pass {
        last_fields.push((
            "judge_passes".to_owned(),
            Value::Array(vec![object(&[
                ("verify_round", Value::Int(i128::from(verify_round))),
                ("overlay", Value::Str(ov_hex)),
                ("preview", Value::Bool(false)),
            ])]),
        ));
    } else {
        last_fields.push((
            "publication".to_owned(),
            object(&[
                ("checked", Value::Bool(true)),
                ("verify_round", Value::Int(i128::from(verify_round))),
            ]),
        ));
    }
    write_json(&fx.stage.join("summary.json"), &summary);
}

#[test]
fn wp480_iteration_and_reuse_store_argument_parsing() {
    let (_, m_opts) = parse_args(&strs(&[
        "mini",
        "--from",
        "legacy",
        "--to",
        "acme",
        "--iteration",
        "--reuse-store",
        "tmp/store",
    ]))
    .unwrap();
    assert!(m_opts.iteration);
    assert_eq!(m_opts.reuse_store, Some(PathBuf::from("tmp/store")));

    for bad in [
        &["mini", "--from", "a", "--to", "b", "--iteration", "--iteration"][..],
        &["mini", "--from", "a", "--to", "b", "--reuse-store", "x", "--reuse-store", "y"],
        &["mini", "--from", "a", "--to", "b", "--reuse-store"],
        &["mini", "--from", "a", "--to", "b", "--reuse-store", ""],
    ] {
        assert!(parse_args(&strs(bad)).is_err(), "{bad:?}");
    }

    let t_opts = targets::parse_run_args(&strs(&[
        "mini-target",
        "--iteration",
        "--reuse-store",
        "/abs/store",
    ]))
    .unwrap();
    assert!(t_opts.iteration);
    assert_eq!(t_opts.reuse_store, Some(PathBuf::from("/abs/store")));

    for bad in [
        &["mini-target", "--iteration", "--iteration"][..],
        &["mini-target", "--reuse-store", "a", "--reuse-store", "b"],
        &["mini-target", "--reuse-store"],
        &["mini-target", "--reuse-store", ""],
    ] {
        assert!(targets::parse_run_args(&strs(bad)).is_err(), "{bad:?}");
    }
}

#[test]
fn wp480_iteration_skips_step_2b_labels_output_forces_met_false_and_writes_no_record_of_record() {
    use xtask::corpus::iteration::TOOL_JUDGE_PRE_ROUND;

    let fx = MigrateFixture::one_edit();
    install_tool_judge_verify_artifacts(&fx, TOOL_JUDGE_PRE_ROUND + 1, false, false);
    fs::write(fx.stage.join("record-slip-args"), "").unwrap();

    let run_fx = |f: &MigrateFixture, extra: &[&str]| {
        let mut args = vec![
            "mini".to_owned(),
            "--from".to_owned(),
            "legacy".to_owned(),
            "--to".to_owned(),
            "acme".to_owned(),
            "--owned".to_owned(),
            "src".to_owned(),
            "--readonly".to_owned(),
            "src/dep".to_owned(),
            "--slip".to_owned(),
            f.slip.display().to_string(),
        ];
        args.extend(extra.iter().map(|s| (*s).to_owned()));
        let mut buf = Vec::new();
        let env = f.env();
        let ok = migrate::run(&f.repo, &args, &env, &mut buf).unwrap();
        (ok, String::from_utf8(buf).unwrap())
    };

    // 1. Without `--iteration`: default behaviour unchanged (step 2b runs,
    //    no audit=skipped label, normal result & history files written).
    let (ok_norm, out_norm) = run_fx(&fx, &[]);
    assert!(ok_norm, "{out_norm}");
    assert!(!out_norm.contains("audit=skipped"), "{out_norm}");
    assert!(!out_norm.contains("verify_source="), "{out_norm}");
    assert!(!out_norm.contains("survey_reused="), "{out_norm}");
    let args_norm = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    assert!(
        args_norm.contains("\nparse "),
        "step 2b parse must run without --iteration:\n{args_norm}"
    );
    assert!(
        args_norm.contains("\nverify "),
        "step 2b verify must run without --iteration:\n{args_norm}"
    );
    let norm_res_path = result_path(&fx.repo, "mini", "legacy", "acme");
    let norm_hist_path = history_path(&fx.repo, "mini");
    let norm_res_before = fs::read(&norm_res_path).unwrap();
    let norm_hist_before = fs::read(&norm_hist_path).unwrap();
    let norm_res_json = read_json(&norm_res_path);
    assert!(get_field(&norm_res_json, "audit").is_none(), "{norm_res_json:?}");

    // 2. With `--iteration` on `corpus migrate`: step 2b skipped, labels
    //    present, `met=false`, run-of-record result & history untouched.
    fs::write(fx.stage.join("slip-args"), "").unwrap();
    let (ok_iter, out_iter) = run_fx(&fx, &["--iteration"]);
    assert!(ok_iter, "{out_iter}");
    let args_iter = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    assert!(
        !args_iter.contains("\nparse "),
        "step 2b parse must NOT run under --iteration:\n{args_iter}"
    );
    assert!(
        !args_iter.contains("\nverify "),
        "step 2b verify must NOT run under --iteration:\n{args_iter}"
    );
    assert!(
        out_iter.contains("step verify: skipped (audit=skipped; verify_source=tool_judge"),
        "{out_iter}"
    );
    assert!(out_iter.contains("verified=1"), "tool judge count must be reported:\n{out_iter}");
    assert!(out_iter.contains("verify_source=tool_judge audit=skipped met=false"), "{out_iter}");
    assert!(out_iter.contains("history skipped (audit=skipped)"), "{out_iter}");
    assert!(
        out_iter.contains("corpus migrate: ok (audit=skipped verify_source=tool_judge met=false)"),
        "{out_iter}"
    );
    // Records of record are byte-for-byte untouched!
    assert_eq!(fs::read(&norm_res_path).unwrap(), norm_res_before);
    assert_eq!(fs::read(&norm_hist_path).unwrap(), norm_hist_before);
    let iter_res_path = xtask::corpus::iteration::iteration_result_path(&norm_res_path);
    let iter_doc = read_json(&iter_res_path);
    assert_eq!(get_field(&iter_doc, "audit").and_then(Value::as_str), Some("skipped"));
    assert_eq!(get_field(&iter_doc, "verify_source").and_then(Value::as_str), Some("tool_judge"));
    assert_eq!(get_field(&iter_doc, "met"), Some(&Value::Bool(false)));

    // 3. Tool judge rejection is faithfully reported under `--iteration` (also
    //    exercising the `judge_passes` fallback when `publication` is absent).
    let fx_rej = MigrateFixture::one_edit();
    install_tool_judge_verify_artifacts(&fx_rej, TOOL_JUDGE_PRE_ROUND + 2, true, true);
    let (ok_rej, out_rej) = run_fx(&fx_rej, &["--iteration"]);
    assert!(ok_rej, "{out_rej}");
    assert!(out_rej.contains("verify_rejected=1"), "tool judge rejection must show:\n{out_rej}");
    assert!(out_rej.contains("verify_source=tool_judge audit=skipped met=false"), "{out_rej}");
    assert!(!history_path(&fx_rej.repo, "mini").exists());

    // 4. `corpus target run` with `--iteration` (slice target via `--no-tests`
    //    AND defense-in-depth mutant test on `targets::line`): even if `judge`
    //    claims `met=true`, `audit=skipped` forces `met=false` and writes no
    //    bench/history line!
    fs::write(
        fx.repo.join(targets::REGISTRY),
        "[mini-iter]\ncorpus = \"mini\"\nfrom = \"legacy\"\nto = \"acme\"\n\
         tier = \"manual\"\nstate = \"bring-up\"\n\
         owned = [\"src\"]\nreadonly = [\"src/dep\"]\n",
    )
    .unwrap();
    fs::write(fx.stage.join("slip-args"), "").unwrap();
    let t_opts = RunOptions { no_tests: true, iteration: true, ..target_options(&fx, "mini-iter") };
    let mut buf = Vec::new();
    let env = fx.env();
    let t_res = targets::run(&fx.repo, &t_opts, &env, &mut buf);
    let t_out = String::from_utf8(buf).unwrap();
    assert!(matches!(t_res, Ok(true)), "{t_res:?}\n{t_out}");
    let t_args = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    assert!(!t_args.contains("\nparse "), "{t_args}");
    assert!(!t_args.contains("\nverify "), "{t_args}");
    let t_line = t_out.lines().rev().find(|l| l.starts_with("target=mini-iter")).unwrap();
    assert!(t_line.contains("verify_source=tool_judge"), "{t_line}");
    assert!(t_line.contains("audit=skipped"), "{t_line}");
    assert!(t_line.contains("met=false"), "{t_line}");
    assert!(!t_line.contains("met=true"), "{t_line}");
    assert!(!targets::history_file(&targets::history_dir(&fx.repo, None), "mini-iter").exists());
    assert!(!targets::result_path(&fx.repo, "mini-iter").exists());
    let t_iter_res = xtask::corpus::iteration::iteration_result_path(&targets::result_path(
        &fx.repo,
        "mini-iter",
    ));
    assert!(t_iter_res.is_file());

    // Mutant guard: a point with `audit="skipped"` and `judge.met=true` MUST
    // still print `audit=skipped` and `met=false` (never `met=true`).
    let mutant_point = json::parse(
        br#"{"target":"m","commit":"c","kiln_pin":"k","status":"ok","stop_reason":"refusal_free",
             "rounds":1,"audit":"skipped","verify_source":"tool_judge",
             "totals":{"total":1,"verified":1,"verified_by_outcome":0,"unchanged":0,"indeterminate":0,
                       "verify_rejected":0,"refused":0,"frozen":0,"broken":0,"wrong":0},
             "judge":{"build":"ok","link":"ok","met":true,"tests_passed":10,"tests_total":10}}"#,
    )
    .unwrap();
    let mline = targets::line(&mutant_point, None);
    assert!(mline.contains("audit=skipped"), "{mline}");
    assert!(mline.contains("verify_source=tool_judge"), "{mline}");
    assert!(mline.contains("met=false"), "{mline}");
    assert!(!mline.contains("met=true"), "{mline}");
}

#[test]
fn wp480_iteration_refuses_when_driver_produces_no_tool_judge_results() {
    // Default MigrateFixture has no `publication` or `judge_passes` in summary.json.
    let fx = MigrateFixture::one_edit();
    let env = fx.env();
    let mut buf = Vec::new();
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
            "--iteration",
        ]),
        &env,
        &mut buf,
    );
    let err = format!("{res:?}");
    assert!(
        err.contains("--iteration") && err.contains("no tool judge verify results"),
        "expected clear refusal, got {err}"
    );
    // Must write neither a result file nor a history file on refusal.
    let norm_res = result_path(&fx.repo, "mini", "legacy", "acme");
    assert!(!norm_res.exists());
    assert!(!xtask::corpus::iteration::iteration_result_path(&norm_res).exists());
    assert!(!history_path(&fx.repo, "mini").exists());
}

#[test]
fn wp480_reuse_store_reuses_counts_truthfully_keeps_step_2b_clean_and_invalidates() {
    use xtask::corpus::iteration::{SurveyReuse, SurveySnapshot};

    // Part A: Direct truth tests on `SurveySnapshot::measure` (cold, warm,
    // full remap with identical bytes, partial store, foreign plan).
    let fx = Fixture::new("wp480-reuse-snapshot");
    let store_dir = fx.root.join("store");
    let store = Store::open(&store_dir, Access::Exclusive).unwrap();
    let plan_a = content_digest(b"plan-a");
    let plan_b = content_digest(b"plan-b");
    let o1 = content_digest(b"obs-1");
    let o2 = content_digest(b"obs-2");
    let selected: std::collections::BTreeSet<Digest> = [o1, o2].into_iter().collect();

    let s1_bytes = wp480_empty_shard(o1, Phase::Map, 0).to_bytes();
    let s2_bytes = wp480_empty_shard(o2, Phase::Map, 0).to_bytes();
    let s1_id = slip_model::formats::content_id(&s1_bytes).unwrap();
    let s2_id = slip_model::formats::content_id(&s2_bytes).unwrap();
    let run_record = |plan, ts, obs_ids: &[(Digest, Digest)]| {
        RunRecord {
            run: Run {
                tool_slip: "0.0.0".to_owned(),
                tool_kiln: "1.4.0".to_owned(),
                plan,
                phase: Phase::Map,
                round: 0,
                started_unix_ns: ts,
                wall_ns: 1,
                cores: 1,
                workers_max: 1,
                memory_budget: 0,
                peak_rss_sum: 0,
            },
            jobs: obs_ids
                .iter()
                .map(|&(observer, shard)| Job {
                    observer,
                    attempt: 1,
                    end: End::Completed,
                    shard: Some(shard),
                    verify: None,
                    queued_ns: 0,
                    wall_ns: 1,
                    cpu_ns: 1,
                    peak_rss: 0,
                    estimate: 0,
                })
                .collect(),
        }
        .to_bytes()
    };

    // 1. Cold store -> 0 reused, 2 recomputed.
    let snap1 = SurveySnapshot::capture(&store_dir);
    store.publish_shard(&plan_a, Phase::Map, 0, &o1, &s1_bytes).unwrap();
    store.publish_shard(&plan_a, Phase::Map, 0, &o2, &s2_bytes).unwrap();
    store
        .publish_run(
            &plan_a,
            Phase::Map,
            0,
            10,
            &run_record(plan_a, 10, &[(o1, s1_id), (o2, s2_id)]),
        )
        .unwrap();
    assert_eq!(
        snap1.measure(&store_dir, plan_a, &selected).unwrap(),
        SurveyReuse { reused: 0, recomputed: 2 }
    );

    // 2. Warm identical run (no new map.0.*.run) -> 2 reused, 0 recomputed.
    let snap2 = SurveySnapshot::capture(&store_dir);
    assert_eq!(
        snap2.measure(&store_dir, plan_a, &selected).unwrap(),
        SurveyReuse { reused: 2, recomputed: 0 }
    );

    // 3. Recomputed with identical shard bytes (e.g. partial store or rule/tool
    //    change wrote a new map.0.*.run) -> MUST report 0 reused, 2 recomputed!
    let snap3 = SurveySnapshot::capture(&store_dir);
    store
        .publish_run(
            &plan_a,
            Phase::Map,
            0,
            20,
            &run_record(plan_a, 20, &[(o1, s1_id), (o2, s2_id)]),
        )
        .unwrap();
    assert_eq!(
        snap3.measure(&store_dir, plan_a, &selected).unwrap(),
        SurveyReuse { reused: 0, recomputed: 2 }
    );

    // 4. Stale store from another plan (`plan_b` has no shards yet) -> 0 reused, 2 recomputed.
    let snap4 = SurveySnapshot::capture(&store_dir);
    store.publish_shard(&plan_b, Phase::Map, 0, &o1, &s1_bytes).unwrap();
    store.publish_shard(&plan_b, Phase::Map, 0, &o2, &s2_bytes).unwrap();
    assert_eq!(
        snap4.measure(&store_dir, plan_b, &selected).unwrap(),
        SurveyReuse { reused: 0, recomputed: 2 }
    );
    drop(store);
}

/// WP-480 F2/F7: consolidated real-`slip` end-to-end test on ONE shared 1-TU
/// fixture with 4 real-slip runs total:
/// 1. cold `--reuse-store` (normal mode: step 2b runs on its own clean store),
/// 2. warm `--reuse-store --iteration` (real `survey_key` reuses, step 2b
///    skipped, `verify_source=tool_judge` counts match Run 1's audited counts),
/// 3. `--reuse-store --iteration` with a different executable digest
///    (`slip-v2`, 1 extra byte) -> recomputes,
/// 4. `--reuse-store --iteration` with a changed input header (`src/h.h`) ->
///    recomputes.
#[test]
fn wp480_real_slip_iteration_and_reuse_store() {
    let real_slip = ci_support::host_slip_exe();
    let (clangxx, clangxx_name) = find_clangxx();
    let rfx = Fixture::new("wp480-real-1tu");
    let corpus_root = rfx.root.join("corpora");
    let layout = Layout::new(&corpus_root, "mini");
    let src_dir = layout.src.clone();
    let dep_dir = src_dir.join("dep");
    fs::create_dir_all(&dep_dir).unwrap();
    fs::create_dir_all(&layout.build).unwrap();
    fs::create_dir_all(rfx.root.join("bench")).unwrap();
    fs::create_dir_all(rfx.root.join("kiln/scripts/oss")).unwrap();
    fs::write(rfx.root.join("kiln/scripts/oss/projects.toml"), KILN_ROWS).unwrap();
    fs::write(
        rfx.root.join("bench/corpora.toml"),
        format!(
            "[mini]\nkiln = \"mini_project\"\ncxx_std = 20\nbuild_type = \"Release\"\n\
             c_compiler = \"{clangxx_name}\"\ncxx_compiler = \"{clangxx_name}\"\n\
             configure = []\ngenerate = [\"gen\"]\n"
        ),
    )
    .unwrap();
    fs::write(
        dep_dir.join("d.h"),
        "#pragma once\nnamespace legacy { inline int dep_v() { return 3; } }\n",
    )
    .unwrap();
    fs::write(
        src_dir.join("h.h"),
        "#pragma once\n#include \"dep/d.h\"\nnamespace legacy { inline int shared_v() { return 4; } }\n",
    )
    .unwrap();
    let a_cpp = src_dir.join("a.cpp");
    fs::write(
        &a_cpp,
        "#include \"h.h\"\nnamespace legacy { int fa() { return shared_v() + dep_v(); } }\n",
    )
    .unwrap();
    let ps = a_cpp.display().to_string();
    let cdb = Value::Array(vec![object(&[
        ("directory", Value::Str(src_dir.display().to_string())),
        ("file", Value::Str(ps.clone())),
        (
            "arguments",
            Value::Array(vec![
                Value::Str(clangxx.display().to_string()),
                Value::Str("-std=c++20".into()),
                Value::Str("-c".into()),
                Value::Str(ps),
            ]),
        ),
    ])]);
    fs::write(layout.build.join("compile_commands.json"), json::write_pretty(&cdb).unwrap())
        .unwrap();

    let reuse_dir = rfx.root.join("shared-migrate-store");
    let reuse_arg = reuse_dir.display().to_string();

    // Second real `slip` executable with a genuinely different SHA-256 content
    // digest (copied real binary + 1 trailing byte).
    let slip_v2 = rfx.root.join("slip-v2");
    let mut slip_bytes = fs::read(real_slip).unwrap();
    slip_bytes.push(0u8);
    common::write_executable(&slip_v2, &slip_bytes).unwrap();

    let real_env = Env {
        corpus_dir: Some(corpus_root.clone().into()),
        target_dir: None,
        path: std::env::var_os("PATH"),
        probe_cache: None,
    };
    let run_real = |slip: &Path, iter: bool| {
        let mut argv = vec![
            "mini".to_owned(),
            "--from".to_owned(),
            "legacy".to_owned(),
            "--to".to_owned(),
            "acme".to_owned(),
            "-j".to_owned(),
            "1".to_owned(),
            "--owned".to_owned(),
            "src".to_owned(),
            "--readonly".to_owned(),
            "src/dep".to_owned(),
            "--slip".to_owned(),
            slip.display().to_string(),
            "--reuse-store".to_owned(),
            reuse_arg.clone(),
        ];
        if iter {
            argv.push("--iteration".to_owned());
        }
        let mut buf = Vec::new();
        let ok = migrate::run(&rfx.root, &argv, &real_env, &mut buf).unwrap();
        (ok, String::from_utf8(buf).unwrap())
    };
    let count_step2b_verify_runs = |store_root: &Path| -> usize {
        let mut n = 0usize;
        if let Ok(plans) = fs::read_dir(store_root.join("runs")) {
            for pe in plans.flatten() {
                if let Ok(files) = fs::read_dir(pe.path()) {
                    for fe in files.flatten() {
                        if fe.file_name().to_string_lossy().starts_with("verify.1.") {
                            n += 1;
                        }
                    }
                }
            }
        }
        n
    };
    let outcomes_prefix = |s: &str| {
        s.lines()
            .find(|l| l.starts_with("outcomes "))
            .unwrap()
            .split(" survey_reused=")
            .next()
            .unwrap()
            .to_owned()
    };

    // Run 1: cold reuse store, normal mode (step 2b runs on its own clean store).
    let (ok1, out1) = run_real(real_slip, false);
    assert!(ok1, "{out1}");
    assert!(out1.contains("step survey reuse: reused=0 recomputed=1"), "{out1}");
    assert!(out1.contains("step verify: started (1 unit(s))"), "{out1}");
    assert_eq!(
        count_step2b_verify_runs(&reuse_dir),
        0,
        "step 2b must use its own clean store, never writing verify.1.* into --reuse-store"
    );

    // Run 2: warm reuse store + `--iteration` (skips step 2b, reuses round-0
    // shard via real `survey_key`, counts match Run 1's audited counts).
    let (ok2, out2) = run_real(real_slip, true);
    assert!(ok2, "{out2}");
    assert!(out2.contains("step survey reuse: reused=1 recomputed=0"), "{out2}");
    assert!(!out2.contains("step verify: started"), "{out2}");
    assert!(out2.contains("verify_source=tool_judge audit=skipped met=false"), "{out2}");
    assert_eq!(outcomes_prefix(&out1), outcomes_prefix(&out2));
    assert_eq!(count_step2b_verify_runs(&reuse_dir), 0);

    // Run 3: different executable digest -> real `survey_key` recomputes.
    let (ok3, out3) = run_real(&slip_v2, true);
    assert!(ok3, "{out3}");
    assert!(out3.contains("step survey reuse: reused=0 recomputed=1"), "{out3}");

    // Run 4: changed input header (`src/h.h`) -> real `survey_key` recomputes.
    let orig_h = fs::read_to_string(src_dir.join("h.h")).unwrap();
    fs::write(src_dir.join("h.h"), format!("{orig_h}namespace legacy {{ int touched(); }}\n"))
        .unwrap();
    let (ok4, out4) = run_real(&slip_v2, true);
    assert!(ok4, "{out4}");
    assert!(out4.contains("step survey reuse: reused=0 recomputed=1"), "{out4}");
}

/// WP-480 F5: `--iteration` refuses with a clear error when any selected verify
/// shard of the tool's last judge pass is `Diagnosed` with `errors > 0`, because
/// migration diagnostic sidecars are not kept in the store after `slip migrate
/// run` exits (so rebuilding without them could flip `Refuted` to `Blinded`).
#[test]
fn wp480_iteration_refuses_diagnosed_tool_judge_verify_shard() {
    use xtask::corpus::iteration::TOOL_JUDGE_PRE_ROUND;

    let fx = MigrateFixture::new(false);
    let verify_round = TOOL_JUDGE_PRE_ROUND + 1;
    install_tool_judge_verify_artifacts(&fx, verify_round, false, false);

    // Overwrite one selected verify shard with `Status::Diagnosed` and
    // `errors: 1`, and update the verify run record to point at its new id.
    let summary = read_json(&fx.stage.join("summary.json"));
    let plan_id = Digest::from_hex(get_field(&summary, "plan").unwrap().as_str().unwrap()).unwrap();
    let store_dir = fx.stage.join("store");
    let store = Store::open(&store_dir, Access::Exclusive).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
    let obs = plan.observers[0].id;
    let raw = store.read_shard(&plan_id, Phase::Verify, verify_round, &obs).unwrap().unwrap();
    let mut shard = slip_model::Shard::from_bytes(&raw).unwrap();
    shard.outcome.status = slip_model::Status::Diagnosed;
    shard.outcome.errors = 1;
    shard.digests = None;
    shard.names = None;
    shard.verdict = None;
    shard.ownership = None;
    shard.validate().expect("diagnosed verify shard valid");
    let new_bytes = shard.to_bytes();
    let new_id = slip_model::formats::content_id(&new_bytes).unwrap();
    store.publish_shard(&plan_id, Phase::Verify, verify_round, &obs, &new_bytes).unwrap();
    drop(store);

    let runs_dir = store_dir.join("runs").join(plan_id.to_string());
    let run_path = fs::read_dir(&runs_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&format!("verify.{verify_round}.")))
        })
        .unwrap();
    let mut rec = RunRecord::from_bytes(&fs::read(&run_path).unwrap()).unwrap();
    for job in &mut rec.jobs {
        if job.observer == obs {
            job.shard = Some(new_id);
        }
    }
    fs::write(&run_path, rec.to_bytes()).unwrap();

    let (name, mut opts) = parse_args(&fixture_args(&fx, "1")).unwrap();
    opts.iteration = true;
    let mut out = Vec::new();
    let err =
        migrate::run_recorded(&fx.repo, &name, &opts, &fx.env(), &migrate::Record::Curve, &mut out)
            .unwrap_err();
    let msg = format!("{err:?}");
    assert!(
        msg.contains("Diagnosed") && msg.contains("sidecars"),
        "expected Diagnosed refusal, got {msg}"
    );
    let transcript = String::from_utf8(out).unwrap();
    assert!(
        !transcript.contains("verify_source=tool_judge"),
        "must not print tool_judge counts on Diagnosed shard:\n{transcript}"
    );
}

#[test]
fn wp480_iteration_forces_met_false_on_passing_target_judge_and_slice() {
    use xtask::corpus::iteration::{TOOL_JUDGE_PRE_ROUND, iteration_result_path};

    let fx = target_fixture();
    set_fixture_moved_above_90(&fx);
    install_tool_judge_verify_artifacts(&fx, TOOL_JUDGE_PRE_ROUND + 1, false, false);
    let benign_patch =
        "--- tests_T1.txt\n+++ tests_T1.txt\n@@ -1,2 +1,2 @@\n a passed\n-b passed\n+b passed\n";
    let env = tests_fixture(&fx, benign_patch, "");

    // Both a test-less slice target (`mini-all.child`, `run_slice`) and a
    // tested target (`mini-tests`, which writes `mini-tests.tests.json`)
    // reach `met=true` normally, and MUST report `met=false`, `audit=skipped`,
    // `verify_source=tool_judge`, and write no run-of-record result, tests
    // result, or history under `--iteration` (kills mutant M7 on
    // `target_tests.rs`).
    for (target, has_tests_json) in [("mini-all.child", false), ("mini-tests", true)] {
        let base_opts = target_options(&fx, target);
        let (r_norm, out_norm) = tests_run(&fx, &env, &base_opts);
        assert!(matches!(r_norm, Ok(true)), "{target} normal: {r_norm:?}\n{out_norm}");
        let res_path = targets::result_path(&fx.repo, target);
        let tests_res_path = xtask::corpus::target_tests::result_path(&fx.repo, target);
        let hist_path = fx.repo.join(format!("curves/{target}.jsonl"));
        let res_before = fs::read(&res_path).unwrap();
        let tests_before = if has_tests_json {
            assert!(
                tests_res_path.is_file(),
                "{target} normal run must write {}",
                tests_res_path.display()
            );
            Some(fs::read(&tests_res_path).unwrap())
        } else {
            None
        };
        let hist_before = fs::read(&hist_path).unwrap();
        assert_eq!(get_field(&read_json(&res_path), "met"), Some(&Value::Bool(true)));

        let iter_opts = RunOptions { iteration: true, ..base_opts };
        let (r_iter, out_iter) = tests_run(&fx, &env, &iter_opts);
        assert!(matches!(r_iter, Ok(true)), "{target} iter: {r_iter:?}\n{out_iter}");
        let line =
            out_iter.lines().rev().find(|l| l.starts_with(&format!("target={target} "))).unwrap();
        assert!(line.contains("verify_source=tool_judge"), "{line}");
        assert!(line.contains("audit=skipped"), "{line}");
        assert!(line.contains("met=false"), "{line}");
        assert!(!line.contains("met=true"), "{line}");

        // Run-of-record files & history are byte-for-byte untouched.
        assert_eq!(fs::read(&res_path).unwrap(), res_before);
        if let Some(tb) = &tests_before {
            assert_eq!(fs::read(&tests_res_path).unwrap(), *tb);
        }
        assert_eq!(fs::read(&hist_path).unwrap(), hist_before);

        // Iteration files exist and record `audit=skipped`, `verify_source=tool_judge`, `met=false`.
        let iter_doc = read_json(&iteration_result_path(&res_path));
        assert_eq!(get_field(&iter_doc, "audit").and_then(Value::as_str), Some("skipped"));
        assert_eq!(
            get_field(&iter_doc, "verify_source").and_then(Value::as_str),
            Some("tool_judge")
        );
        assert_eq!(get_field(&iter_doc, "met"), Some(&Value::Bool(false)));
        if has_tests_json {
            let iter_tests_path = iteration_result_path(&tests_res_path);
            assert!(
                iter_tests_path.is_file(),
                "{target} --iteration must write {}",
                iter_tests_path.display()
            );
            let iter_tests = read_json(&iter_tests_path);
            assert_eq!(get_field(&iter_tests, "audit").and_then(Value::as_str), Some("skipped"));
            assert_eq!(
                get_field(&iter_tests, "verify_source").and_then(Value::as_str),
                Some("tool_judge")
            );
            assert_eq!(get_field(&iter_tests, "met"), Some(&Value::Bool(false)));
        }
    }
}

/// WP-480 F1 & F4: a closed-world plan with nothing excluded and full selection
/// (the hub slice shape) must not panic under `--iteration` or in
/// `read_tool_judge_report`, and the rebuilt report matches the tool's own
/// `strict_patterns = true`, `requested = false`, `limit = 64`, `locate = 16`.
#[test]
fn wp480_closed_world_iteration_and_report_variants() {
    use xtask::corpus::iteration::{TOOL_JUDGE_PRE_ROUND, read_tool_judge_report};

    let fx = MigrateFixture::with_options(FixtureEdits::ClosedWorldRetry, "corpora", false, None);
    install_tool_judge_verify_artifacts(&fx, TOOL_JUDGE_PRE_ROUND + 1, false, false);

    // 1. Direct `read_tool_judge_report` on the closed-world, nothing-excluded,
    //    full-selection plan: must succeed with the tool's own premise & limits.
    let summary = read_json(&fx.stage.join("summary.json"));
    let plan_id = Digest::from_hex(get_field(&summary, "plan").unwrap().as_str().unwrap()).unwrap();
    let ov_id =
        Digest::from_hex(get_field(&summary, "overlay").unwrap().as_str().unwrap()).unwrap();
    let store_dir = fx.stage.join("store");
    let store = Store::open(&store_dir, Access::Shared).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
    drop(store);
    assert!(plan.closed_world && plan.excluded.is_empty());
    let sel: Vec<&Observer> = plan.observers.iter().collect();
    let report = read_tool_judge_report(
        &store_dir,
        &plan,
        plan_id,
        ov_id,
        &fx.stage.join("declared.decl"),
        TOOL_JUDGE_PRE_ROUND + 1,
        &sel,
    )
    .expect("closed-world full-selection tool-judge report must not fail or panic");
    assert_eq!(get_u64(&report, "limit"), Some(64), "limit must match DEFAULT_FINDINGS = 64");
    assert_eq!(get_u64(&report, "locate"), Some(16), "locate must match DEFAULT_LOCATE = 16");
    assert!(
        get_field(&report, "outcome_verdict").is_some(),
        "closed-world plan must keep declared=true outcome_verdict: {report:?}"
    );

    // 2. End-to-end `migrate::run_recorded` with `closed_world = true` and
    //    `iteration = true` (both publication-gate and judge-pass variants).
    for via_judge_pass in [false, true] {
        let fx_v =
            MigrateFixture::with_options(FixtureEdits::ClosedWorldRetry, "corpora", false, None);
        install_tool_judge_verify_artifacts(&fx_v, TOOL_JUDGE_PRE_ROUND + 1, via_judge_pass, false);
        let (name, mut opts) = parse_args(&fixture_args(&fx_v, "1")).unwrap();
        opts.closed_world = true;
        opts.iteration = true;
        let mut out = Vec::new();
        let ran = migrate::run_recorded(
            &fx_v.repo,
            &name,
            &opts,
            &fx_v.env(),
            &migrate::Record::Curve,
            &mut out,
        );
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(ran.is_ok(), "via_judge_pass={via_judge_pass}: {ran:?}\n{text}");
        assert!(text.contains("verify_source=tool_judge audit=skipped met=false"), "{text}");
    }

    // 3. Empty `judge_passes` with no `publication`: `--iteration` refuses cleanly.
    let fx_empty =
        MigrateFixture::with_options(FixtureEdits::ClosedWorldRetry, "corpora", false, None);
    let mut sum_empty = read_json(&fx_empty.stage.join("summary.json"));
    if let Value::Array(rounds) = edit_field(&mut sum_empty, "rounds")
        && let Some(Value::Object(fields)) = rounds.last_mut()
    {
        fields.retain(|(k, _)| k != "publication" && k != "judge_passes");
        fields.push(("judge_passes".to_owned(), Value::Array(Vec::new())));
    }
    write_json(&fx_empty.stage.join("summary.json"), &sum_empty);
    let (name, mut opts) = parse_args(&fixture_args(&fx_empty, "1")).unwrap();
    opts.closed_world = true;
    opts.iteration = true;
    let mut out = Vec::new();
    let err = migrate::run_recorded(
        &fx_empty.repo,
        &name,
        &opts,
        &fx_empty.env(),
        &migrate::Record::Curve,
        &mut out,
    )
    .unwrap_err();
    assert!(format!("{err:?}").contains("no tool judge verify results"), "{err:?}");
}

/// WP-480 F3 (kills M12, M13, M15): `tool_judge_verify_round` rejects a
/// judge pass with another overlay (M12), a preview judge pass (M13), and a
/// publication gate with `checked == false` (M15).
#[test]
fn wp480_tool_judge_verify_round_guards_m12_m13_m15() {
    use xtask::corpus::iteration::tool_judge_verify_round;

    let ov = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let other_ov = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    // M12: non-preview judge pass for a DIFFERENT overlay is ignored.
    let rounds_m12 = Value::Array(vec![object(&[(
        "judge_passes",
        Value::Array(vec![object(&[
            ("verify_round", Value::Int(101)),
            ("overlay", Value::Str(other_ov.to_owned())),
            ("preview", Value::Bool(false)),
        ])]),
    )])]);
    assert_eq!(tool_judge_verify_round(&rounds_m12, ov), None, "M12: wrong overlay must not match");

    // M13: preview judge pass for the published overlay is ignored.
    let rounds_m13 = Value::Array(vec![object(&[(
        "judge_passes",
        Value::Array(vec![object(&[
            ("verify_round", Value::Int(102)),
            ("overlay", Value::Str(ov.to_owned())),
            ("preview", Value::Bool(true)),
        ])]),
    )])]);
    assert_eq!(tool_judge_verify_round(&rounds_m13, ov), None, "M13: preview pass must not match");

    // M15: publication gate with `checked == false` is ignored, even when
    // `verify_round` is present (and falls back to matching non-preview pass
    // if one exists, or None if not).
    let rounds_m15_none = Value::Array(vec![object(&[(
        "publication",
        object(&[("checked", Value::Bool(false)), ("verify_round", Value::Int(103))]),
    )])]);
    assert_eq!(
        tool_judge_verify_round(&rounds_m15_none, ov),
        None,
        "M15: unchecked publication gate must not match"
    );
    let rounds_m15_fallback = Value::Array(vec![object(&[
        (
            "publication",
            object(&[("checked", Value::Bool(false)), ("verify_round", Value::Int(103))]),
        ),
        (
            "judge_passes",
            Value::Array(vec![object(&[
                ("verify_round", Value::Int(77)),
                ("overlay", Value::Str(ov.to_owned())),
                ("preview", Value::Bool(false)),
            ])]),
        ),
    ])]);
    assert_eq!(
        tool_judge_verify_round(&rounds_m15_fallback, ov),
        Some(77),
        "M15: unchecked publication must fall back to matching judge pass"
    );
}

/// WP-480 F3 (kills M11): `read_tool_judge_report` refuses a stale verify shard
/// sitting at the shard path whose content id does not match the run record's
/// expected shard digest (e.g., from an earlier run in `--reuse-store`).
#[test]
fn wp480_read_tool_judge_report_rejects_stale_verify_shard_m11() {
    use xtask::corpus::iteration::{TOOL_JUDGE_PRE_ROUND, read_tool_judge_report};

    let fx = MigrateFixture::one_edit();
    let vround = TOOL_JUDGE_PRE_ROUND + 1;
    install_tool_judge_verify_artifacts(&fx, vround, false, false);

    let summary = read_json(&fx.stage.join("summary.json"));
    let plan_id = Digest::from_hex(get_field(&summary, "plan").unwrap().as_str().unwrap()).unwrap();
    let ov_id =
        Digest::from_hex(get_field(&summary, "overlay").unwrap().as_str().unwrap()).unwrap();
    let store_dir = fx.stage.join("store");
    let store = Store::open(&store_dir, Access::Exclusive).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
    let victim = plan.observers[0].id;

    // Replace observer 0's verify shard on disk with a valid verify shard for
    // the SAME (observer, Phase::Verify, vround) whose content id differs from
    // the run record's `job.shard` digest (bump `outcome.warnings` from 0 to 1).
    let orig_bytes = store.read_shard(&plan_id, Phase::Verify, vround, &victim).unwrap().unwrap();
    let mut stale = slip_model::Shard::from_bytes(&orig_bytes).unwrap();
    stale.outcome.warnings += 1;
    stale.validate().unwrap();
    let stale_bytes = stale.to_bytes();
    assert_ne!(
        slip_model::formats::content_id(&stale_bytes).unwrap(),
        slip_model::formats::content_id(&orig_bytes).unwrap()
    );
    store.publish_shard(&plan_id, Phase::Verify, vround, &victim, &stale_bytes).unwrap();
    drop(store);

    let sel: Vec<&Observer> = plan.observers.iter().collect();
    let report = read_tool_judge_report(
        &store_dir,
        &plan,
        plan_id,
        ov_id,
        &fx.stage.join("declared.decl"),
        vround,
        &sel,
    )
    .unwrap();
    let accepted = get_field(&report, "accepting_observers").unwrap().as_array().unwrap();
    assert!(
        !accepted.iter().any(|v| v.as_str() == Some(victim.to_string().as_str())),
        "M11: stale verify shard with mismatched content id must not be accepted: {report:?}"
    );
}

/// WP-480 F3 (kills M14): `read_tool_judge_report` refuses a verify run record
/// whose internal `(plan, phase, round)` does not match the requested
/// `(plan_id, Phase::Verify, verify_round)`.
#[test]
fn wp480_read_tool_judge_report_rejects_mismatched_run_record_m14() {
    use xtask::corpus::iteration::{TOOL_JUDGE_PRE_ROUND, read_tool_judge_report};

    let vround = TOOL_JUDGE_PRE_ROUND + 1;
    for kind in ["wrong_plan", "wrong_phase", "wrong_round"] {
        let fx = MigrateFixture::one_edit();
        install_tool_judge_verify_artifacts(&fx, vround, false, false);
        let summary = read_json(&fx.stage.join("summary.json"));
        let plan_id =
            Digest::from_hex(get_field(&summary, "plan").unwrap().as_str().unwrap()).unwrap();
        let ov_id =
            Digest::from_hex(get_field(&summary, "overlay").unwrap().as_str().unwrap()).unwrap();
        let store_dir = fx.stage.join("store");
        let store = Store::open(&store_dir, Access::Shared).unwrap();
        let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
        drop(store);

        let run_path =
            store_dir.join("runs").join(plan_id.to_string()).join(format!("verify.{vround}.1.run"));
        let mut rec = RunRecord::from_bytes(&fs::read(&run_path).unwrap()).unwrap();
        match kind {
            "wrong_plan" => rec.run.plan = content_digest(b"other-plan"),
            "wrong_phase" => rec.run.phase = Phase::Map,
            "wrong_round" => rec.run.round = vround + 9,
            _ => unreachable!(),
        }
        fs::write(&run_path, rec.to_bytes()).unwrap();

        let sel: Vec<&Observer> = plan.observers.iter().collect();
        let err = read_tool_judge_report(
            &store_dir,
            &plan,
            plan_id,
            ov_id,
            &fx.stage.join("declared.decl"),
            vround,
            &sel,
        )
        .unwrap_err();
        assert!(
            err.contains("does not match plan"),
            "M14 ({kind}): expected identity mismatch error, got {err}"
        );
    }
}

/// WP-480 F3 (kills M9): `--iteration` refuses when `summary.json` admits
/// residue observers that the tool judge verify report does not account for.
#[test]
fn wp480_iteration_refuses_unaccounted_residue_m9() {
    use xtask::corpus::iteration::TOOL_JUDGE_PRE_ROUND;

    let fx = MigrateFixture::one_edit();
    install_tool_judge_verify_artifacts(&fx, TOOL_JUDGE_PRE_ROUND + 1, false, false);

    // Mark summary.json as stopping with one admitted residue observer while
    // the overlay carries NO residue paths (so tool judge verify reports
    // Accepted, NOT UnverifiedResidue, for that observer).
    let mut summary = read_json(&fx.stage.join("summary.json"));
    let obs0 = get_field(&summary, "units").unwrap().as_array().unwrap()[0]
        .get("observer")
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    let main0 = get_field(&summary, "units").unwrap().as_array().unwrap()[0]
        .get("main_path")
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    *edit_field(&mut summary, "stop_reason") = Value::Str("residue".to_owned());
    *edit_field(&mut summary, "plan_state") = Value::Str("residue".to_owned());
    if let Value::Object(fields) = &mut summary {
        fields.retain(|(k, _)| k != "residue");
        fields.push((
            "residue".to_owned(),
            Value::Array(vec![object(&[
                ("path", Value::Str(main0)),
                ("lo", Value::Int(0)),
                ("hi", Value::Int(4)),
                ("expected_entities", Value::Array(Vec::new())),
                ("reasons", Value::Array(vec![Value::Str("macro_body".to_owned())])),
                ("observers", Value::Array(vec![Value::Str(obs0)])),
            ])]),
        ));
    }
    write_json(&fx.stage.join("summary.json"), &summary);

    let (name, mut opts) = parse_args(&fixture_args(&fx, "1")).unwrap();
    opts.residue_budget = Some(1);
    opts.iteration = true;
    let mut out = Vec::new();
    let err =
        migrate::run_recorded(&fx.repo, &name, &opts, &fx.env(), &migrate::Record::Curve, &mut out)
            .unwrap_err();
    assert!(
        format!("{err:?}").contains("does not account for the migration's residue observers"),
        "M9: expected unaccounted-residue refusal, got {err:?}"
    );
}

/// WP-480 F3 (kills M10): `--iteration` refuses when `summary.json` has no
/// admitted residue (`has_residue == false`) yet the tool judge verify report
/// flags an observer as residue.
#[test]
fn wp480_iteration_refuses_spurious_residue_m10() {
    use xtask::corpus::iteration::TOOL_JUDGE_PRE_ROUND;

    let fx = MigrateFixture::one_edit();
    let vround = TOOL_JUDGE_PRE_ROUND + 1;
    install_tool_judge_verify_artifacts(&fx, vround, false, false);

    // Republish the overlay WITH a residue entry matching observer 0's main
    // file (which is recorded in observer 0's pre-image map shard inputs),
    // update summary.json's `overlay` to the new id WITHOUT adding any
    // `residue` array to summary.json (`has_residue == false`), and point the
    // publication gate to `vround`.
    let mut summary = read_json(&fx.stage.join("summary.json"));
    let plan_id = Digest::from_hex(get_field(&summary, "plan").unwrap().as_str().unwrap()).unwrap();
    let old_ov_id =
        Digest::from_hex(get_field(&summary, "overlay").unwrap().as_str().unwrap()).unwrap();
    let store_dir = fx.stage.join("store");
    let store = Store::open(&store_dir, Access::Exclusive).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
    let mut ov =
        Overlay::from_bytes(&store.read_object(Object::Overlay, &old_ov_id).unwrap().unwrap())
            .unwrap();
    let res_path = ov.files[0].path.clone();
    let res_obs =
        plan.observers.iter().find(|o| o.main.path == res_path).unwrap_or(&plan.observers[0]).id;
    ov.residue.push(slip_model::overlay::ResidueSite {
        path: res_path.clone(),
        lo: 0,
        hi: 1,
        expected_entities: Vec::new(),
        reasons: vec!["macro_body".to_owned()],
        observers: vec![res_obs],
    });
    let new_ov_id = store.publish_object(Object::Overlay, &ov.to_bytes()).unwrap();
    // Ensure pre-image map shard for `res_obs` lists `res_path` in `inputs`
    // so `Report::record_residue_inputs` flags `res_obs` as `UnverifiedResidue`.
    let pre_bytes =
        store.read_shard(&plan_id, Phase::Map, TOOL_JUDGE_PRE_ROUND, &res_obs).unwrap().unwrap();
    let mut pre = slip_model::Shard::from_bytes(&pre_bytes).unwrap();
    let mut inputs = pre.inputs.unwrap_or_default();
    if !inputs.iter().any(|i| i.path == res_path) {
        inputs.push(FileRef { path: res_path, size: 1, content: content_digest(b"obs0") });
    }
    pre.inputs = Some(inputs);
    pre.validate().unwrap();
    store
        .publish_shard(&plan_id, Phase::Map, TOOL_JUDGE_PRE_ROUND, &res_obs, &pre.to_bytes())
        .unwrap();
    // Keep verify shard's `verdict.pre` pointing at the updated pre-image shard id!
    let new_pre_id = slip_model::formats::content_id(&pre.to_bytes()).unwrap();
    let ver_bytes = store.read_shard(&plan_id, Phase::Verify, vround, &res_obs).unwrap().unwrap();
    let mut ver = slip_model::Shard::from_bytes(&ver_bytes).unwrap();
    ver.verdict.as_mut().unwrap().pre = new_pre_id;
    ver.validate().unwrap();
    let new_ver_bytes = ver.to_bytes();
    let new_ver_id = slip_model::formats::content_id(&new_ver_bytes).unwrap();
    store.publish_shard(&plan_id, Phase::Verify, vround, &res_obs, &new_ver_bytes).unwrap();
    let run_path =
        store_dir.join("runs").join(plan_id.to_string()).join(format!("verify.{vround}.1.run"));
    let mut rec = RunRecord::from_bytes(&fs::read(&run_path).unwrap()).unwrap();
    for job in &mut rec.jobs {
        if job.observer == res_obs {
            job.shard = Some(new_ver_id);
        }
    }
    fs::write(&run_path, rec.to_bytes()).unwrap();
    drop(store);

    *edit_field(&mut summary, "overlay") = Value::Str(new_ov_id.to_string());
    write_json(&fx.stage.join("summary.json"), &summary);

    let (name, mut opts) = parse_args(&fixture_args(&fx, "1")).unwrap();
    opts.iteration = true;
    let mut out = Vec::new();
    let err =
        migrate::run_recorded(&fx.repo, &name, &opts, &fx.env(), &migrate::Record::Curve, &mut out)
            .unwrap_err();
    assert!(
        format!("{err:?}").contains("reported residue without any admitted migration site"),
        "M10: expected spurious-residue refusal, got {err:?}"
    );
}

/// WP-463, §6.6 and §6.6.1. Seven is the requested limit, two is what
/// the child spent. Neither is the number of plan rounds (one).
#[test]
fn wp463_harness_forwards_and_records_one_sweep_on_both_paths() {
    for target in [true, false] {
        let fx = target_fixture();
        let path = fx.stage.join("summary.json");
        let mut summary = read_json(&path);
        // WP-466. Distinct denominators catch a mixed ratio in either direction.
        let written = object(&[
            ("movers", Value::Int(2)),
            ("stayers", Value::Int(1)),
            ("moved_pct", Value::Float(66.7)),
        ]);
        *edit_field(edit_field(&mut summary, "stayer_census"), "written_declarations") =
            written.clone();
        *edit_field(&mut summary, "site_ladders") = Value::Bool(true);
        *edit_field(&mut summary, "old_spelling_aliases") = Value::Bool(target);
        *edit_field(&mut summary, "alias_count") = Value::Int(if target { 3 } else { 0 });
        *edit_field(&mut summary, "judge_rounds") = Value::Int(2);
        *edit_field(&mut summary, "rounds_run") = Value::Int(1);
        let Value::Array(rounds) = edit_field(&mut summary, "rounds") else { unreachable!() };
        rounds.remove(0);
        *edit_field(&mut rounds[0], "round") = Value::Int(1);
        *edit_field(&mut rounds[0], "site_ladders") = object(&[("judge_rounds", Value::Int(2))]);
        write_json(&path, &summary);
        let mut flags = strs(&["--site-ladders", "--judge-rounds", "7"]);
        if !target {
            flags.push("--no-old-spelling-aliases".into());
        }
        let mut out = Vec::new();
        let (result, history, prefix) = if target {
            let mut args = strs(&[
                "mini-all",
                "--no-tests",
                "--slip",
                &fx.slip.display().to_string(),
                "-j",
                "1",
                "--history-dir",
                "curves",
            ]);
            args.extend(flags);
            let opts = targets::parse_run_args(&args).unwrap();
            assert!(targets::run(&fx.repo, &opts, &fx.env(), &mut out).unwrap());
            (
                targets::result_path(&fx.repo, "mini-all"),
                fx.repo.join("curves/mini-all.jsonl"),
                "target=",
            )
        } else {
            let mut args = fixture_args(&fx, "1");
            args.extend(flags);
            assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut out).unwrap());
            (
                result_path(&fx.repo, "mini", "legacy", "acme"),
                history_path(&fx.repo, "mini"),
                "outcomes ",
            )
        };
        let transcript = String::from_utf8(out).unwrap();
        let line = transcript.lines().find(|l| l.starts_with(prefix)).unwrap();
        assert!(line.contains("site_ladders=true judge_rounds=2"), "{line}");
        assert!(line.contains("88.1%(37/42) moved_written=66.7%(2/3)"), "{line}");
        let args = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
        let cmd = args.lines().find(|l| l.starts_with("migrate run ")).unwrap();
        assert_eq!(cmd.contains(" --no-old-spelling-aliases"), !target, "{cmd}");
        assert!(cmd.contains(" --site-ladders") && cmd.contains(" --judge-rounds 7"), "{cmd}");
        let aliases =
            format!("old_spelling_aliases={target} alias_count={}", if target { 3 } else { 0 });
        assert!(line.contains(&aliases), "{line}");
        let points = parse_history_jsonl(&fs::read_to_string(&history).unwrap()).unwrap();
        let table = if target {
            let histories = BTreeMap::from([("mini-all".into(), points)]);
            let svg = targets::render_svg(&histories);
            assert!(
                svg.contains("moved % (owned entities)")
                    && svg.contains("moved % (written declarations)")
            );
            targets::render_table(&histories)
        } else {
            migrate_plot::render_table("mini", &points)
        };
        assert!(table.contains("site_ladders=true judge_rounds=2"), "{table}");
        assert!(table.contains(&aliases), "{table}");
        assert!(table.contains("moved_owned=88.1%(37/42) moved_written=66.7%(2/3)"), "{table}");
        for doc in [read_json(&result), read_json(&history)] {
            assert_eq!(doc.get("written_declarations"), Some(&written));
            assert_eq!(doc.get("moved_pct"), Some(&Value::Float(88.1)));
            assert_eq!(doc.get("site_ladders"), Some(&Value::Bool(true)));
            assert_eq!(get_u64(&doc, "judge_rounds"), Some(2));
            assert_eq!(get_u64(&doc, "judge_rounds_limit"), Some(7));
        }
    }
}

#[test]
fn wp463_judge_budget_and_switch_are_checked_in_either_order() {
    for flags in [
        "--judge-rounds",
        "--judge-rounds -2",
        "--judge-rounds 1 --judge-rounds 2",
        "--site-ladders --site-ladders",
        "--no-old-spelling-aliases",
        "--site-ladders --no-old-spelling-aliases --no-old-spelling-aliases",
        "--site-ladders --judge-rounds 0",
        "--judge-rounds 0 --site-ladders",
    ] {
        let flags: Vec<_> = flags.split_whitespace().map(str::to_owned).collect();
        let args = |base: &[&str]| [strs(base), flags.clone()].concat();
        assert!(targets::parse_run_args(&args(&["mini"])).is_err(), "{flags:?}");
        assert!(parse_args(&args(&["mini", "--from", "a", "--to", "b"])).is_err(), "{flags:?}");
    }
    let default = targets::parse_run_args(&strs(&["mini"])).unwrap();
    assert!(!default.site_ladders && default.judge_rounds.is_none());
    assert_eq!(
        targets::parse_run_args(&strs(&["mini", "--judge-rounds", "0"])).unwrap().judge_rounds,
        Some(0)
    );
}

#[test]
fn wp499_target_run_closure_includes_assembly() {
    let fx = target_fixture();
    let asm = fx.layout.src.join("fast_asm.S");
    fs::write(&asm, ".text\n.globl fast_fn\nfast_fn:\n  ret\n").unwrap();
    let Value::Array(mut entries) = read_json(&fx.layout.database()) else { panic!() };
    entries.push(Value::Object(vec![
        ("directory".to_owned(), Value::Str(fx.layout.build.display().to_string())),
        (
            "arguments".to_owned(),
            Value::Array(vec![
                Value::Str("cc".to_owned()),
                Value::Str("-c".to_owned()),
                Value::Str(asm.display().to_string()),
            ]),
        ),
        ("file".to_owned(), Value::Str(asm.display().to_string())),
    ]));
    write_json(&fx.layout.database(), &Value::Array(entries));

    let unit = |name: &str| fx.layout.src.join(name).display().to_string();
    let reply = fx.stage.join("file-api-reply");
    write_file_api_reply(
        &reply,
        &[
            ("t1#", "T1", &["a#"], vec![unit("ok_tu.cpp")]),
            ("t2#", "T2", &["a#", "b#"], vec![unit("unchanged_tu.cpp")]),
            (
                "a#",
                "A",
                &[],
                vec![unit("refused_tu.cpp"), unit("clang_rejected_tu.cpp"), unit("fast_asm.S")],
            ),
            (
                "b#",
                "B",
                &[],
                vec![unit("verify_rejected_tu.cpp"), unit("indeterminate_tu.cpp"), unit("gen.cpp")],
            ),
        ],
    );
    let bin = fx.stage.join("cmake-bin");
    fs::create_dir_all(&bin).unwrap();
    let cmake = bin.join("cmake");
    common::write_executable(
        &cmake,
        format!(
            "#!/bin/sh\nset -eu\nmkdir -p .cmake/api/v1/reply\ncp {}/* .cmake/api/v1/reply/\n",
            reply.display()
        ),
    )
    .unwrap();
    let mut env = fx.env();
    let mut path = OsString::from(&bin);
    path.push(":");
    path.push(env.path.clone().unwrap_or_default());
    env.path = Some(path);

    fs::write(
        fx.repo.join("bench/targets.toml"),
        format!(
            "{MINI_TARGETS}[mini-tests]\nbase = \"mini-all\"\ntests = [\"T1\", \"T2\"]\n\
             tier = \"manual\"\nstate = \"planned\"\n\
             [[mini-tests.excluded]]\nunit = \"gen.cpp\"\nwhy = \"w\"\nuntil = \"u\"\n"
        ),
    )
    .unwrap();
    let opts = RunOptions { no_tests: true, keep: true, ..target_options(&fx, "mini-tests") };
    let mut out = Vec::new();
    let passed = targets::run(&fx.repo, &opts, &env, &mut out);
    let transcript = String::from_utf8_lossy(&out).into_owned();
    assert!(passed.is_ok(), "{passed:?}\n{transcript}");
    assert_assembly_selected(&fx);
}

fn assert_assembly_selected(fx: &MigrateFixture) {
    let args = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    let migrate_line = args.lines().find(|l| l.starts_with("migrate ")).unwrap();
    let at = migrate_line.find(" --db ").unwrap() + " --db ".len();
    let filtered_db = fs::read_to_string(migrate_line[at..].split(' ').next().unwrap()).unwrap();
    assert!(filtered_db.contains("fast_asm.S"), "filtered db must keep .S:\n{filtered_db}");
}

#[test]
fn wp499_target_tests_closure_includes_assembly() {
    let fx = target_fixture();
    let env = tests_fixture(
        &fx,
        TESTS_PATCH,
        "[[mini-tests.expected_diff]]\ntest = \"T2:S.d\"\nwhy = \"T2\"\nuntil = \"u\"\n",
    );
    let asm = fx.layout.src.join("fast_asm.S");
    fs::write(&asm, ".text\n.globl fast_fn\nfast_fn:\n  ret\n").unwrap();
    let Value::Array(mut entries) = read_json(&fx.layout.database()) else { panic!() };
    entries.push(Value::Object(vec![
        ("directory".to_owned(), Value::Str(fx.layout.build.display().to_string())),
        (
            "arguments".to_owned(),
            Value::Array(vec![
                Value::Str("cc".to_owned()),
                Value::Str("-c".to_owned()),
                Value::Str(asm.display().to_string()),
            ]),
        ),
        ("file".to_owned(), Value::Str(asm.display().to_string())),
    ]));
    write_json(&fx.layout.database(), &Value::Array(entries));
    let s = |v: &[&str]| v.iter().map(|u| (*u).to_owned()).collect::<Vec<_>>();
    write_file_api_reply(
        &fx.stage.join("file-api-reply"),
        &[
            ("t1#", "T1", &[], s(&["ok_tu.cpp", "unchanged_tu.cpp"])),
            ("t2#", "T2", &["a#", "b#"], Vec::new()),
            ("a#", "A", &[], s(&["refused_tu.cpp", "clang_rejected_tu.cpp", "fast_asm.S"])),
            ("b#", "B", &[], s(&["verify_rejected_tu.cpp", "indeterminate_tu.cpp", "gen.cpp"])),
        ],
    );

    let opts = RunOptions { keep: true, ..target_options(&fx, "mini-tests") };
    let (r, transcript) = tests_run(&fx, &env, &opts);
    assert!(matches!(r, Ok(false)), "{r:?}\n{transcript}");
    assert_assembly_selected(&fx);
}

/// WP-466. A written census cannot borrow the entity share, even when
/// all entity counts and the pin inventory still balance.
#[test]
fn wp466_written_share_uses_only_written_counts() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    *edit_field(edit_field(&mut summary, "stayer_census"), "written_declarations") = object(&[
        ("movers", Value::Int(2)),
        ("stayers", Value::Int(1)),
        ("moved_pct", Value::Float(88.1)),
    ]);
    write_json(&path, &summary);
    assert!(
        matches!(run_fixture(&fx, &fx.env()), Err(Failure::Error(msg)) if msg.contains("written_declarations.moved_pct"))
    );
    *edit_field(edit_field(&mut summary, "stayer_census"), "written_declarations") = object(&[
        ("movers", Value::Int(0)),
        ("stayers", Value::Int(0)),
        ("moved_pct", Value::Null),
    ]);
    write_json(&path, &summary);
    let mut out = Vec::new();
    assert!(migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap());
    assert!(String::from_utf8(out).unwrap().contains("moved=88.1%(37/42) moved_written=- "));
}

#[test]
fn wp476_harness_checks_and_forwards_the_pass_limit() {
    for flags in ["--passes 2", "--site-ladders --passes 0", "--passes 2 --passes 2 --site-ladders"]
    {
        let flags: Vec<_> = flags.split_whitespace().map(str::to_owned).collect();
        let args = |base: &[&str]| [strs(base), flags.clone()].concat();
        assert!(targets::parse_run_args(&args(&["mini"])).is_err());
        assert!(parse_args(&args(&["mini", "--from", "a", "--to", "b"])).is_err());
    }
    let bare = strs(&["--site-ladders", "--passes", "-j", "1"]);
    assert_eq!(
        targets::parse_run_args(&[strs(&["mini"]), bare.clone()].concat()).unwrap().passes,
        Some(2)
    );
    assert_eq!(
        parse_args(&[strs(&["mini", "--from", "a", "--to", "b"]), bare].concat()).unwrap().1.passes,
        Some(2)
    );
    let fx = target_fixture();
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    *edit_field(&mut summary, "site_ladders") = Value::Bool(true);
    *edit_field(&mut summary, "judge_rounds") = Value::Int(5);
    write_json(&path, &summary);
    let mut args = fixture_args(&fx, "1");
    args.extend(strs(&["--passes", "2", "--site-ladders"]));
    assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()).unwrap());
    let calls = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    assert!(calls.lines().any(|l| l.starts_with("migrate run ") && l.contains(" --passes 2")));
}

/// Both corpus commands pass the switch on, and only when it is given. The
/// harness has the same default budget as the command that it runs.
#[test]
fn wp584_harness_forwards_the_judged_control_and_its_budget() {
    let run = |target: bool, flags: &[&str], judged: i128| {
        let fx = target_fixture();
        let path = fx.stage.join("summary.json");
        let mut summary = read_json(&path);
        *edit_field(&mut summary, "site_ladders") = Value::Bool(true);
        *edit_field(&mut summary, "judge_rounds") = Value::Int(judged);
        write_json(&path, &summary);
        let mut out = Vec::new();
        let result = if target {
            let slip = fx.slip.display().to_string();
            let args = strs(&["mini-all", "--no-tests", "--slip", &slip, "-j", "1"]);
            let opts = targets::parse_run_args(&[args, strs(flags)].concat()).unwrap();
            targets::run(&fx.repo, &opts, &fx.env(), &mut out).map_err(|e| format!("{e:?}"))
        } else {
            let args = [fixture_args(&fx, "1"), strs(flags)].concat();
            migrate::run(&fx.repo, &args, &fx.env(), &mut out).map_err(|e| format!("{e:?}"))
        };
        let calls = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
        let call = calls.lines().find(|l| l.starts_with("migrate run ")).unwrap().to_owned();
        (result.map(|ok| assert!(ok)), call.contains(" --judged-control"))
    };
    let over = |r: Result<(), String>| r.unwrap_err().contains("exceeded its judge round budget");
    for target in [true, false] {
        assert_eq!(run(target, &["--judged-control"], 40), (Ok(()), true));
        assert_eq!(run(target, &["--site-ladders"], 3), (Ok(()), false));
        let (result, passed) = run(target, &["--judged-control"], 41);
        assert!(passed && over(result));
        let (result, passed) = run(target, &["--site-ladders"], 4);
        assert!(!passed && over(result));
    }
}

/// WP-942: a judged control that publishes nothing ends with status 1 and writes
/// no patch. That is a result. With `--back-out`, which is passed on, the same
/// status is a failure, and so it is if there is an overlay.
#[test]
fn wp942_a_run_that_publishes_nothing_is_a_result() {
    let run = |target: bool, flags: &[&str], overlay: bool| {
        let fx = target_fixture();
        let path = fx.stage.join("summary.json");
        let mut summary = read_json(&path);
        *edit_field(&mut summary, "site_ladders") = Value::Bool(true);
        *edit_field(&mut summary, "judge_rounds") = Value::Int(3);
        *edit_field(&mut summary, "stop_reason") = Value::Str("conflicts".into());
        *edit_field(&mut summary, "plan_state") = Value::Str("conflicts".into());
        if !overlay {
            *edit_field(&mut summary, "overlay") = Value::Null;
            *edit_field(&mut summary, "changed_files") = Value::Array(Vec::new());
            let Value::Array(units) = edit_field(&mut summary, "units") else { unreachable!() };
            for unit in units {
                *edit_field(unit, "edited") = Value::Bool(false);
            }
            fs::write(fx.stage.join("publish-nothing"), "").unwrap();
        }
        write_json(&path, &summary);
        fs::write(fx.stage.join("migrate-exit"), "1").unwrap();
        let mut out = Vec::new();
        let ran = if target {
            let slip = fx.slip.display().to_string();
            let args = strs(&["mini-all", "--no-tests", "--slip", &slip, "-j", "1"]);
            let opts = targets::parse_run_args(&[args, strs(flags)].concat()).unwrap();
            targets::run(&fx.repo, &opts, &fx.env(), &mut out).map_err(|e| format!("{e:?}"))
        } else {
            let args = [fixture_args(&fx, "1"), strs(flags)].concat();
            migrate::run(&fx.repo, &args, &fx.env(), &mut out).map_err(|e| format!("{e:?}"))
        };
        let calls = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
        let call = calls.lines().find(|l| l.starts_with("migrate run ")).unwrap().to_owned();
        (ran, call.contains(" --judged-control --back-out"))
    };
    let failed = |ran: Result<bool, String>| ran.unwrap_err().contains("`slip migrate run` failed");
    for target in [true, false] {
        assert_eq!(run(target, &["--judged-control"], false), (Ok(true), false));
        let (ran, passed) = run(target, &["--judged-control", "--back-out"], false);
        assert!(failed(ran) && passed);
        assert!(failed(run(target, &["--judged-control"], true).0));
    }
    let alone = strs(&["mini-all", "--back-out"]);
    assert!(targets::parse_run_args(&alone).unwrap_err().contains("requires --judged-control"));
}

/// Both corpus commands print how many units stay for how many rejected
/// readers, and the history point has the searches that the numbers are from.
/// What stays before the first judgment (WP-726) is not in the counts.
#[test]
fn wp636_harness_prints_what_stays_after_a_rejection() {
    let trace = br#"{"judge_rounds":4,
        "unwritten_openings":[{"units":[{"key":"d"}],"followers":[{"key":"e"}]}],
        "judged_control":{"stop":"published","stays":[
        {"units":[{"key":"a"}],"unpublished":{"readers":[{"observer":"m"},{"observer":"n"}]}},
        {"units":[{"key":"b"},{"key":"c"}],"unpublished":{"readers":[{"observer":"m"}]}}]}}"#;
    let trace = json::parse(trace).unwrap();
    for target in [true, false] {
        let fx = target_fixture();
        let path = fx.stage.join("summary.json");
        let mut summary = read_json(&path);
        *edit_field(&mut summary, "site_ladders") = Value::Bool(true);
        *edit_field(&mut summary, "judge_rounds") = Value::Int(4);
        let Value::Array(rounds) = edit_field(&mut summary, "rounds") else { unreachable!() };
        *edit_field(rounds.last_mut().unwrap(), "site_ladders") = trace.clone();
        write_json(&path, &summary);
        let mut out = Vec::new();
        let (history, prefix) = if target {
            let slip = fx.slip.display().to_string();
            let flags = ["mini-all", "--no-tests", "--slip", &slip, "-j", "1"];
            let more = ["--history-dir", "curves", "--judged-control"];
            let opts = targets::parse_run_args(&strs(&[&flags[..], &more].concat())).unwrap();
            assert!(targets::run(&fx.repo, &opts, &fx.env(), &mut out).unwrap());
            (fx.repo.join("curves/mini-all.jsonl"), "target=")
        } else {
            let args = [fixture_args(&fx, "1"), strs(&["--judged-control"])].concat();
            assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut out).unwrap());
            (history_path(&fx.repo, "mini"), "outcomes ")
        };
        let text = String::from_utf8(out).unwrap();
        let line = text.lines().find(|l| l.starts_with(prefix)).unwrap();
        assert!(line.contains(" stay_after_reject=3/2"), "{line}");
        let judged = trace.get("judged_control").unwrap().clone();
        let point = read_json(&history);
        assert_eq!(point.get("judged_control"), Some(&Value::Array(vec![judged])));
    }
}

/// WP-480 r4 (F8): the F5 refusal is scoped strictly to `Status::Diagnosed`
/// verify shards (the only status with migration diagnostic sidecars). A
/// `Status::Rejected` verify shard with `errors > 0` (driver error) has no
/// sidecar and must NOT be refused by `--iteration`. Kills the mutant that
/// drops `shard.outcome.status == Status::Diagnosed` from
/// `reject_diagnosed_shard`.
#[test]
fn wp480_iteration_rejected_verify_shard_with_errors_is_not_refused() {
    use xtask::corpus::iteration::TOOL_JUDGE_PRE_ROUND;

    let fx = MigrateFixture::new(false);
    let verify_round = TOOL_JUDGE_PRE_ROUND + 1;
    install_tool_judge_verify_artifacts(&fx, verify_round, false, false);

    let summary = read_json(&fx.stage.join("summary.json"));
    let plan_id = Digest::from_hex(get_field(&summary, "plan").unwrap().as_str().unwrap()).unwrap();
    let store_dir = fx.stage.join("store");
    let store = Store::open(&store_dir, Access::Exclusive).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
    let obs = plan.observers[0].id;
    let raw = store.read_shard(&plan_id, Phase::Verify, verify_round, &obs).unwrap().unwrap();
    let mut shard = slip_model::Shard::from_bytes(&raw).unwrap();
    shard.outcome.status = slip_model::Status::Rejected;
    shard.outcome.errors = 1;
    shard.outcome.message = "drv: unsupported option".to_owned();
    shard.digests = None;
    shard.names = None;
    shard.verdict = None;
    shard.ownership = None;
    shard.validate().expect("rejected verify shard valid");
    let new_bytes = shard.to_bytes();
    let new_id = slip_model::formats::content_id(&new_bytes).unwrap();
    store.publish_shard(&plan_id, Phase::Verify, verify_round, &obs, &new_bytes).unwrap();
    drop(store);

    let runs_dir = store_dir.join("runs").join(plan_id.to_string());
    let run_path = fs::read_dir(&runs_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&format!("verify.{verify_round}.")))
        })
        .unwrap();
    let mut rec = RunRecord::from_bytes(&fs::read(&run_path).unwrap()).unwrap();
    for job in &mut rec.jobs {
        if job.observer == obs {
            job.shard = Some(new_id);
        }
    }
    fs::write(&run_path, rec.to_bytes()).unwrap();

    let (name, mut opts) = parse_args(&fixture_args(&fx, "1")).unwrap();
    opts.iteration = true;
    let mut out = Vec::new();
    let res =
        migrate::run_recorded(&fx.repo, &name, &opts, &fx.env(), &migrate::Record::Curve, &mut out);
    let msg = format!("{res:?}");
    assert!(
        !msg.contains("Diagnosed"),
        "a Rejected verify shard must not hit the Diagnosed refusal: {msg}"
    );
}

/// WP-713, `spec/landed/migrate/WP-713.md` §8: the options reach the run, and
/// a result with commands that were not compiled, or with a reader that is not
/// confirmed, says so.
#[test]
fn wp713_a_run_with_an_exception_is_recorded_as_such() {
    let fx = target_fixture();
    let path = fx.stage.join("summary.json");
    let mut args = fixture_args(&fx, "1");
    fs::write(fx.stage.join("migrate-exit"), "4").unwrap();
    let mut out = Vec::new();
    assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut out).is_err());
    args.extend(strs(&["--compiler", "g++=/opt/g++", "--allow-not-compiled", "icc"]));
    assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut out).is_err(), "nothing is named");
    let lines = Value::Array(vec![Value::Str("NOT COMPILED: 2 commands, icc".into())]);
    let mut summary = read_json(&path);
    let Value::Object(fields) = &mut summary else { unreachable!() };
    fields.push(("not_compiled".into(), lines.clone()));
    write_json(&path, &summary);
    let mut out = Vec::new();
    assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut out).unwrap());
    let cmd = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
    assert!(cmd.contains(" --compiler g++=/opt/g++ --allow-not-compiled icc"), "{cmd}");
    assert!(String::from_utf8(out).unwrap().contains("[NOT COMPILED: 2 commands, icc]"));
    let result = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
    assert_eq!(result.get("not_compiled"), Some(&lines));
    let history = fs::read_to_string(history_path(&fx.repo, "mini")).unwrap();
    let last = json::parse(history.lines().last().unwrap().as_bytes()).unwrap();
    assert_eq!(last.get("not_compiled"), Some(&lines));
    // Status 5 is the stronger one, and the result has both lists.
    fs::write(fx.stage.join("migrate-exit"), "5").unwrap();
    assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()).is_err());
    args.extend(strs(&["--publish-unconfirmed", "/src/m.cpp"]));
    assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()).is_err(), "not named");
    let named = Value::Array(vec![Value::Str("NOT CONFIRMED: 1 commands, /src/m.cpp".into())]);
    let Value::Object(fields) = &mut summary else { unreachable!() };
    fields.push(("not_confirmed".into(), named.clone()));
    write_json(&path, &summary);
    assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()).unwrap());
    let result = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
    assert_eq!(result.get("not_compiled"), Some(&lines));
    assert_eq!(result.get("not_confirmed"), Some(&named));
}

/// The same for a compiler that stood in for another, and for commands that do
/// not say what they read.
#[test]
fn wp713_a_run_with_another_compiler_or_an_unknown_command_is_recorded_as_such() {
    for (status, option, name, line) in [
        (
            "4",
            "--compiler",
            "compiled_by_another",
            "COMPILED BY ANOTHER: 2 commands, c++ by g++ (1)",
        ),
        ("5", "--allow-not-asked", "not_confirmed", "NOT CONFIRMED: 2 commands, nasm, which"),
    ] {
        let fx = target_fixture();
        let path = fx.stage.join("summary.json");
        let mut args = fixture_args(&fx, "1");
        fs::write(fx.stage.join("migrate-exit"), status).unwrap();
        let lines = Value::Array(vec![Value::Str(line.into())]);
        let mut summary = read_json(&path);
        let plain = summary.clone();
        let Value::Object(fields) = &mut summary else { unreachable!() };
        fields.push((name.into(), lines.clone()));
        write_json(&path, &summary);
        assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()).is_err(), "{option}");
        args.extend(strs(&[option, "c++=/opt/c++"]));
        assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()).unwrap(), "{option}");
        let cmd = fs::read_to_string(fx.stage.join("slip-args")).unwrap();
        assert!(cmd.contains(&format!(" {option} c++=/opt/c++")), "{cmd}");
        let result = read_json(&result_path(&fx.repo, "mini", "legacy", "acme"));
        assert_eq!(result.get(name), Some(&lines), "{option}");
        write_json(&path, &plain);
        assert!(migrate::run(&fx.repo, &args, &fx.env(), &mut Vec::new()).is_err(), "not named");
    }
}
